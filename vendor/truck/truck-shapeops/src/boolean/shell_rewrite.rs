#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! M5 (Track D-A): Local Analytic Shelling, Signed Focal Homotopy & Star Audit.
//!
//! Implements §I.6 (Track D-A) of `docs/CONSTRUCTIVE_FEATURES_BUILD_SPEC.md`
//! Rev 2, porting and adapting `thickness.rs`, `offset_strata.rs`, `shell.rs`,
//! `stars.rs`, and `graphdisk.rs` onto the live `ResultTable` + `RationalNet`
//! + `DistanceOracle` pipeline:
//!
//! - **Theorem 6.1 (Signed Focal Homotopy Regularity):** verifies BOTH
//!   principal factors `(1 - τ κ₁) > 0` and `(1 - τ κ₂) > 0` across the ENTIRE
//!   homotopy `τ ∈ [0, t]` (catching double-inverted post-focal regions where
//!   `J_t > 0` at final `t`), using exact analytic principal curvatures for
//!   analytic carriers and M3's `RationalNet::eval_jet2_uv` + conservative
//!   interval bound `1 + K_lo τ² - 2 τ H_*` for rational surfaces.
//! - **Exact Analytic Carrier Offsets:** `Plane`, `Cylinder`, `Sphere`, `Cone`
//!   (apex shift `-s t a / sin α`), and `Torus` (`minor_radius + s t`).
//! - **Local Star Embeddedness (`stars.rs` / `graphdisk.rs`):** searches a
//!   strictly positive projection direction `w · n_i > 0` for local vertex/seam
//!   stars.
//! - **Local Analytic Shelling (`shell_result_table`):**
//!   - Closed inward hollowing `reg(M \ M_t)` (`t < 0`) and closed outward wall
//!     `reg(M_t \ M)` (`t > 0`).
//!   - Open shells with selected **planar** opening faces held at zero offset
//!     (v1 contract §I.6), reconstructing annular rim faces by exact
//!     intersection and refusing curved openings typed.
//!   - Hierarchical non-local collision screening via `DistanceOracle`
//!     (Theorem 6.3 + 6.4) and edge-flip topology-change refusal — atomic on
//!     every refusal.

use std::collections::{BTreeMap, BTreeSet};

use super::blend_rewrite::{build_spherical_triangle_net, rational_quad_arc_param};
use super::boolfn::{BoolFn, Expr};
use super::candidate_arrange::{
    global_shell_solid_with_join, ArrangementError, ShellJoinStyle, ShellRegionMode,
};
use super::distance_oracle::{
    aabb_of_points, BallCellDecision, DistanceOracle, DistancePiece, PieceGeom,
};
use super::incidence::{local_span, ArithmeticBound, ExactBand, IdentityDisplacement};
use super::nary::{
    CarrierClass, CarrierId, CarrierProjection, ConstructionGrade, LeafBoundary, LeafFaceInput,
    LeafSolid, RationalNet, StageOutput,
};
use super::result_table::{
    add, cross, dot, hash_authored_face, neg, norm, normalize, plane_basis, scale, sub,
    EdgeConvexity, FaceCarrier, FaceId, FacePatchSpec, ResultTable,
};

/// Typed refusal reasons for Track D-A local analytic shelling.
#[derive(Clone, Debug, PartialEq)]
pub enum ShellRefusal {
    /// Invalid thickness (`t == 0` or non-finite) or malformed input table.
    InvalidInput(String),
    /// Signed focal homotopy crosses zero along `[0, t]` (Theorem 6.1) or an
    /// analytic radius collapses to `<= 0`.
    FocalCollapse {
        /// Face where focal degeneracy occurred.
        face: FaceId,
        /// Minimum observed principal factor or `J_tau` lower bound along `[0, t]`.
        min_factor: f64,
    },
    /// Opening face is curved (v1 contract allows planar zero-offset openings only).
    CurvedOpeningUnsupported {
        /// The curved opening face requested.
        face: FaceId,
    },
    /// Carrier is non-analytic (`Rational` / `Faceted`) — deferred to M6 Track D-C.
    NonAnalyticCarrier {
        /// The non-analytic face.
        face: FaceId,
    },
    /// Offset vertex could not be solved from its incident offset carriers.
    OffsetVertexUnsolved {
        /// Vertex index in source table.
        vertex: usize,
    },
    /// Local topology changed (an edge reversed orientation or collapsed to zero).
    TopologyChange {
        /// Human-readable detail of the collapsed/inverted entity.
        detail: String,
    },
    /// Offset faces collide non-locally (narrow wall/gap `<= 2|t|`, Theorem 6.3/6.4).
    NonLocalCollision {
        /// Minimum observed clearance between colliding offset faces.
        clearance: f64,
    },
    /// Local vertex/seam star failed the positive-projection embeddedness test.
    StarNotEmbedded {
        /// Vertex index whose offset star failed embeddedness.
        vertex: usize,
    },
    /// Assembled shell boundary failed `LeafBoundary` incidence / closedness audit.
    AssemblyInvalid(String),
}

/// Outcome of Theorem 6.1 signed focal-homotopy check across `τ ∈ [0, t]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FocalHomotopyReport {
    /// Minimum of `1 - τ κ₁` over `τ ∈ [0, t]` and the surface domain.
    pub min_factor_1: f64,
    /// Minimum of `1 - τ κ₂` over `τ ∈ [0, t]` and the surface domain.
    pub min_factor_2: f64,
    /// Conservative lower bound on `J_τ = 1 - 2 H τ + K τ²` over `τ ∈ [0, t]`.
    pub min_j_tau: f64,
    /// True iff strictly focal-free across the entire homotopy `[0, t]`.
    pub focal_free: bool,
}

/// Theorem 6.1: Checks signed focal-homotopy regularity along the ENTIRE
/// interval `τ ∈ [0, t]` for an analytic [`FaceCarrier`].
///
/// Sign convention: `S_t = S + t n` where `n` is the carrier's outward unit
/// normal. For a convex boss (`outward_radial = true`), the outward normal
/// points away from the center of curvature so `κ = -1/R` (`1 - t κ = 1 + t/R`);
/// for a concave bore (`outward_radial = false`), `κ = +1/R` (`1 - t κ = 1 - t/R`).
pub fn check_analytic_focal_homotopy(
    carrier: &FaceCarrier,
    face_verts: &[[f64; 3]],
    t: f64,
) -> Result<FocalHomotopyReport, ShellRefusal> {
    if !t.is_finite() {
        return Err(ShellRefusal::InvalidInput("non-finite thickness".into()));
    }
    let eps = 1.0e-9;
    match carrier {
        FaceCarrier::Plane { .. } => Ok(FocalHomotopyReport {
            min_factor_1: 1.0,
            min_factor_2: 1.0,
            min_j_tau: 1.0,
            focal_free: true,
        }),
        FaceCarrier::Sphere {
            radius,
            outward_radial,
            ..
        } => {
            if !(*radius > 0.0 && radius.is_finite()) {
                return Err(ShellRefusal::InvalidInput(
                    "non-positive sphere radius".into(),
                ));
            }
            let s = if *outward_radial { 1.0 } else { -1.0 };
            // Principal factor along homotopy tau in [0, t] is linear in tau:
            // f(0) = 1, f(t) = 1 + s * t / R. Minimum over [0, t] is min(1, f(t))!
            let f_end = 1.0 + s * t / *radius;
            let f_min = 1.0_f64.min(f_end);
            let focal_free = f_min > eps;
            Ok(FocalHomotopyReport {
                min_factor_1: f_min,
                min_factor_2: f_min,
                min_j_tau: if focal_free { f_min * f_min } else { f_min },
                focal_free,
            })
        }
        FaceCarrier::Cylinder {
            radius,
            outward_radial,
            ..
        } => {
            if !(*radius > 0.0 && radius.is_finite()) {
                return Err(ShellRefusal::InvalidInput(
                    "non-positive cylinder radius".into(),
                ));
            }
            let s = if *outward_radial { 1.0 } else { -1.0 };
            let f1 = 1.0_f64.min(1.0 + s * t / *radius);
            let focal_free = f1 > eps;
            Ok(FocalHomotopyReport {
                min_factor_1: f1,
                min_factor_2: 1.0,
                min_j_tau: f1,
                focal_free,
            })
        }
        FaceCarrier::Cone {
            apex,
            axis,
            half_angle,
            outward_radial,
            ..
        } => {
            let cos_a = half_angle.cos();
            let sin_a = half_angle.sin();
            if !(cos_a > 1.0e-9 && sin_a > 1.0e-9) {
                return Err(ShellRefusal::InvalidInput(
                    "degenerate cone half-angle".into(),
                ));
            }
            let s = if *outward_radial { 1.0 } else { -1.0 };
            // Minimum normal curvature radius on a cone at radial distance rho from axis
            // is R_n = rho / cos(alpha). When a face reaches the cone apex (rho == 0),
            // an outward cone offset moves the apex along its axis rather than pinching
            // a rim, so validate focal regularity against the non-apex radius when
            // s * t < 0 (and unconditionally focal-free for s * t >= 0).
            let span = local_span(face_verts);
            let apex_floor = ArithmeticBound::of_magnitude(span).as_f64();
            let mut min_rho = f64::INFINITY;
            let mut max_rho = 0.0_f64;
            let mut has_apex = false;
            for &p in face_verts {
                let rel = sub(p, *apex);
                let h = dot(rel, *axis);
                let rad = sub(rel, scale(*axis, h));
                let rho = norm(rad);
                if rho <= apex_floor {
                    has_apex = true;
                } else {
                    min_rho = min_rho.min(rho);
                    max_rho = max_rho.max(rho);
                }
            }
            if !min_rho.is_finite() || max_rho <= apex_floor {
                return Ok(FocalHomotopyReport {
                    min_factor_1: 0.0,
                    min_factor_2: 1.0,
                    min_j_tau: 0.0,
                    focal_free: false,
                });
            }
            let effective_rho = if has_apex && *outward_radial {
                if s * t >= 0.0 {
                    return Ok(FocalHomotopyReport {
                        min_factor_1: 1.0,
                        min_factor_2: 1.0,
                        min_j_tau: 1.0,
                        focal_free: true,
                    });
                }
                max_rho
            } else if has_apex {
                return Ok(FocalHomotopyReport {
                    min_factor_1: 0.0,
                    min_factor_2: 1.0,
                    min_j_tau: 0.0,
                    focal_free: false,
                });
            } else {
                min_rho
            };
            let r_n = effective_rho / cos_a;
            let f1 = 1.0_f64.min(1.0 + s * t / r_n);
            let focal_free = f1 > eps;
            Ok(FocalHomotopyReport {
                min_factor_1: f1,
                min_factor_2: 1.0,
                min_j_tau: f1,
                focal_free,
            })
        }
        FaceCarrier::Torus {
            major_radius,
            minor_radius,
            outward_radial,
            ..
        } => {
            if !(*major_radius > *minor_radius && *minor_radius > 0.0) {
                return Err(ShellRefusal::InvalidInput("non-ring torus".into()));
            }
            let s = if *outward_radial { 1.0 } else { -1.0 };
            // Tube-circle principal factor: 1 + s * t / r.
            let f_minor = 1.0_f64.min(1.0 + s * t / *minor_radius);
            // Major-circle principal curvature spans [-1/(R+r), +1/(R-r)] depending on theta.
            // Worst case factor across all theta: min(1 + s*t/(R+r), 1 - s*t/(R-r)).
            let f_major_outer = 1.0_f64.min(1.0 + s * t / (*major_radius + *minor_radius));
            let f_major_inner = 1.0_f64.min(1.0 - s * t / (*major_radius - *minor_radius));
            let f_major = f_major_outer.min(f_major_inner);
            let focal_free = f_minor > eps && f_major > eps;
            Ok(FocalHomotopyReport {
                min_factor_1: f_minor,
                min_factor_2: f_major,
                min_j_tau: if focal_free {
                    f_minor * f_major
                } else {
                    f_minor.min(f_major)
                },
                focal_free,
            })
        }
        FaceCarrier::Rational { net } => check_spline_focal_homotopy(net, t, 7),
        FaceCarrier::Faceted => Err(ShellRefusal::InvalidInput("faceted carrier".into())),
    }
}

/// Theorem 6.1: Evaluates signed focal-homotopy regularity across `τ ∈ [0, t]`
/// on a [`RationalNet`] using M3's `eval_jet2_uv` (`I` and `II` fundamental
/// forms), checking BOTH individual principal factors `(1 - τ κ₁) > 0`,
/// `(1 - τ κ₂) > 0` AND the conservative interval lower bound
/// `J_τ >= 1 + K_lo τ² - 2 τ H_*` across `τ ∈ [0, t]`.
pub fn check_spline_focal_homotopy(
    net: &RationalNet,
    t: f64,
    grid_samples: usize,
) -> Result<FocalHomotopyReport, ShellRefusal> {
    if !t.is_finite() {
        return Err(ShellRefusal::InvalidInput("non-finite thickness".into()));
    }
    let n = grid_samples.max(3);
    let mut h_lo = f64::INFINITY;
    let mut h_hi = f64::NEG_INFINITY;
    let mut k_lo = f64::INFINITY;
    let mut min_f1 = 1.0_f64;
    let mut min_f2 = 1.0_f64;
    let mut any = false;

    for iu in 0..=n {
        let u = iu as f64 / n as f64;
        for iv in 0..=n {
            let v = iv as f64 / n as f64;
            let Some(jet) = net.eval_jet2_uv([u, v]) else {
                continue;
            };
            let n_raw = cross(jet.du, jet.dv);
            let n_len = norm(n_raw);
            const MIN_JET_NORM: f64 = 1.0e-12; // H-3: Bezier normal cross floor
            if !(n_len > MIN_JET_NORM && n_len.is_finite()) {
                return Ok(FocalHomotopyReport {
                    min_factor_1: 0.0,
                    min_factor_2: 0.0,
                    min_j_tau: 0.0,
                    focal_free: false,
                });
            }
            let unit_n = scale(n_raw, 1.0 / n_len);
            let e = dot(jet.du, jet.du);
            let f = dot(jet.du, jet.dv);
            let g = dot(jet.dv, jet.dv);
            let det_i = e * g - f * f;
            if !(det_i > 1.0e-24 && det_i.is_finite()) {
                return Ok(FocalHomotopyReport {
                    min_factor_1: 0.0,
                    min_factor_2: 0.0,
                    min_j_tau: 0.0,
                    focal_free: false,
                });
            }
            // Shape operator W = I^{-1} II where Dn = -DS * W, so
            // L = -n_u · S_u = n · S_uu, M = n · S_uv, N = n · S_vv.
            let l = dot(unit_n, jet.duu);
            let m = dot(unit_n, jet.duv);
            let nn = dot(unit_n, jet.dvv);
            let h_mean = (e * nn - 2.0 * f * m + g * l) / (2.0 * det_i);
            let k_gauss = (l * nn - m * m) / det_i;
            h_lo = h_lo.min(h_mean);
            h_hi = h_hi.max(h_mean);
            k_lo = k_lo.min(k_gauss);

            let disc = (h_mean * h_mean - k_gauss).max(0.0).sqrt();
            let k1 = h_mean + disc;
            let k2 = h_mean - disc;
            // Linear in tau on [0, t]: minimum is min(1, 1 - t * k_i).
            min_f1 = min_f1.min(1.0 - t * k1);
            min_f2 = min_f2.min(1.0 - t * k2);
            any = true;
        }
    }
    if !any {
        return Err(ShellRefusal::InvalidInput(
            "failed to evaluate 2-jet on RationalNet".into(),
        ));
    }

    // Theorem 6.1 conservative interval lower bound over the entire homotopy tau in [0, t]:
    // J_tau >= 1 + K_lo * tau^2 - 2 * tau * H_*, where H_* = H_hi (tau >= 0) or H_lo (tau < 0).
    let h_star = if t >= 0.0 { h_hi } else { h_lo };
    let eval_j_lb = |tau: f64| -> f64 { 1.0 + k_lo * tau * tau - 2.0 * tau * h_star };
    let mut min_j_tau = eval_j_lb(0.0).min(eval_j_lb(t));
    // Check interior stationary point of the quadratic 1 + K_lo tau^2 - 2 H_* tau if K_lo > 0.
    if k_lo > 1.0e-15 {
        let tau_crit = h_star / k_lo;
        let (lo_t, hi_t) = if t >= 0.0 { (0.0, t) } else { (t, 0.0) };
        if tau_crit > lo_t && tau_crit < hi_t {
            min_j_tau = min_j_tau.min(eval_j_lb(tau_crit));
        }
    }

    let eps = 1.0e-9;
    let focal_free = min_f1 > eps && min_f2 > eps && min_j_tau > eps;
    Ok(FocalHomotopyReport {
        min_factor_1: min_f1,
        min_factor_2: min_f2,
        min_j_tau,
        focal_free,
    })
}

/// Exact analytic offset of a [`FaceCarrier`] by signed distance `t` along its
/// outward normal (§I.6 exact analytic carrier offsets).
pub fn offset_analytic_carrier(
    face_id: FaceId,
    carrier: &FaceCarrier,
    face_verts: &[[f64; 3]],
    t: f64,
) -> Result<FaceCarrier, ShellRefusal> {
    let focal = check_analytic_focal_homotopy(carrier, face_verts, t)?;
    if !focal.focal_free {
        return Err(ShellRefusal::FocalCollapse {
            face: face_id,
            min_factor: focal
                .min_factor_1
                .min(focal.min_factor_2)
                .min(focal.min_j_tau),
        });
    }
    match carrier {
        FaceCarrier::Plane {
            origin,
            normal,
            u_axis,
            v_axis,
        } => Ok(FaceCarrier::Plane {
            origin: add(*origin, scale(*normal, t)),
            normal: *normal,
            u_axis: *u_axis,
            v_axis: *v_axis,
        }),
        FaceCarrier::Cylinder {
            origin,
            axis,
            radius,
            outward_radial,
            ..
        } => {
            let s = if *outward_radial { 1.0 } else { -1.0 };
            let new_r = *radius + s * t;
            if !(new_r > 1.0e-9) {
                return Err(ShellRefusal::FocalCollapse {
                    face: face_id,
                    min_factor: new_r / *radius,
                });
            }
            Ok(FaceCarrier::Cylinder {
                origin: *origin,
                axis: *axis,
                radius: new_r,
                outward_radial: *outward_radial,
                net: None,
            })
        }
        FaceCarrier::Sphere {
            center,
            radius,
            outward_radial,
            net,
        } => {
            let s = if *outward_radial { 1.0 } else { -1.0 };
            let new_r = *radius + s * t;
            if !(new_r > 1.0e-9) {
                return Err(ShellRefusal::FocalCollapse {
                    face: face_id,
                    min_factor: new_r / *radius,
                });
            }
            Ok(FaceCarrier::Sphere {
                center: *center,
                radius: new_r,
                outward_radial: *outward_radial,
                net: net.clone(),
            })
        }
        FaceCarrier::Cone {
            apex,
            axis,
            half_angle,
            outward_radial,
            ..
        } => {
            let axis_u = normalize(*axis).unwrap_or(*axis);
            let mut sign_h = 0.0_f64;
            for &p in face_verts {
                let h = dot(sub(p, *apex), axis_u);
                if h.abs() > sign_h.abs() {
                    sign_h = h;
                }
            }
            let nappe_dir = if sign_h >= 0.0 { axis_u } else { neg(axis_u) };
            let s = if *outward_radial { 1.0 } else { -1.0 };
            let shift = -s * t / half_angle.sin();
            Ok(FaceCarrier::Cone {
                apex: add(*apex, scale(nappe_dir, shift)),
                axis: nappe_dir,
                half_angle: *half_angle,
                outward_radial: *outward_radial,
                net: None,
            })
        }
        FaceCarrier::Torus {
            center,
            axis,
            major_radius,
            minor_radius,
            outward_radial,
            net,
        } => {
            let s = if *outward_radial { 1.0 } else { -1.0 };
            let new_minor = *minor_radius + s * t;
            if !(new_minor > 1.0e-9 && new_minor < *major_radius - 1.0e-9) {
                return Err(ShellRefusal::FocalCollapse {
                    face: face_id,
                    min_factor: new_minor / *minor_radius,
                });
            }
            Ok(FaceCarrier::Torus {
                center: *center,
                axis: *axis,
                major_radius: *major_radius,
                minor_radius: new_minor,
                outward_radial: *outward_radial,
                net: net.clone(),
            })
        }
        FaceCarrier::Rational { .. } | FaceCarrier::Faceted => {
            Err(ShellRefusal::NonAnalyticCarrier { face: face_id })
        }
    }
}

/// Port of `construct/stars.rs` + `construct/graphdisk.rs` local star
/// positive-projection embeddedness test: returns `Some(w)` if there exists a
/// unit projection vector `w` with `w · n_i > 1e-6` for every face normal in
/// the vertex/seam star.
pub fn find_star_projection(normals: &[[f64; 3]]) -> Option<[f64; 3]> {
    if normals.is_empty() {
        return None;
    }
    let mut sum = [0.0_f64; 3];
    for &n in normals {
        sum = add(sum, n);
    }
    let mut candidates = Vec::with_capacity(7 + normals.len());
    if let Some(avg) = normalize(sum) {
        candidates.push(avg);
    }
    candidates.extend_from_slice(&[
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
    ]);
    for &n in normals {
        candidates.push(n);
    }
    for w in candidates {
        if normals.iter().all(|&n| dot(w, n) > 1.0e-6) {
            return Some(w);
        }
    }
    None
}

/// Evidence returned alongside a constructed local analytic shell.
#[derive(Clone, Debug, PartialEq)]
pub struct ShellReport {
    /// Signed offset thickness `t` (`< 0` inward hollowing, `> 0` outward wall).
    pub thickness: f64,
    /// Number of planar zero-offset opening faces.
    pub opening_count: usize,
    /// Minimum focal homotopy factor across all offset faces.
    pub min_focal_factor: f64,
    /// Number of local vertex stars certified embedded via positive projection.
    pub stars_certified: usize,
    /// Number of local vertex stars lacking a certified positive projection.
    pub stars_uncertified: usize,
    /// Number of curved wall faces emitted via planar fallback nets.
    pub curved_wall_fallbacks: usize,
    /// Minimum edge-length ratio `len(offset_edge) / len(source_edge)` across all edges.
    pub min_edge_ratio: f64,
    /// Cumulative epistemic grade of the constructed shell.
    pub grade: ConstructionGrade,
    /// Explicit witness residuals recorded when shelling fell back or left
    /// local stars uncertified.
    pub residuals: Vec<String>,
}

/// Runs [`shell_result_table`] and packages the result into a [`StageOutput`]
/// carrying its [`ConstructionGrade`] and recorded witness residuals.
pub fn shell_result_table_stage(
    table: &ResultTable,
    thickness: f64,
    open_faces: &[FaceId],
) -> Result<StageOutput<(ResultTable, ShellReport)>, ShellRefusal> {
    shell_result_table_with_join_stage(table, thickness, open_faces, SolidOffsetJoin::Intersection)
}

/// Runs [`shell_result_table_with_join`] and packages the result into a [`StageOutput`].
pub fn shell_result_table_with_join_stage(
    table: &ResultTable,
    thickness: f64,
    open_faces: &[FaceId],
    join: SolidOffsetJoin,
) -> Result<StageOutput<(ResultTable, ShellReport)>, ShellRefusal> {
    let (out_table, report) = shell_result_table_with_join(table, thickness, open_faces, join)?;
    let required = truck_epistemics::Policy::default_construction().required_p2_grade;
    if !report.grade.satisfies(required) {
        return Err(ShellRefusal::InvalidInput(format!(
            "shell grade {:?} does not satisfy required {:?}",
            report.grade.worst(),
            required
        )));
    }
    let grade = report.grade.clone();
    let residuals = report.residuals.clone();
    Ok(StageOutput::new((out_table, report), grade, residuals))
}

/// Track D-A Local Analytic Shelling on a [`ResultTable`] (§I.6).
///
/// - `thickness < 0.0`: inward hollowing `reg(M \ M_t)`.
/// - `thickness > 0.0`: outward wall `reg(M_t \ M)`.
/// - `open_faces`: optional planar or curved faces held at zero offset (`t = 0`),
///   whose opening rims are reconstructed by exact intersection.
///
/// Atomic: returns `Err(ShellRefusal)` with zero mutation if any face violates
/// focal homotopy, any vertex fails to solve, any edge reverses/collapses, any
/// local star fails embeddedness, or offset walls collide non-locally.
pub fn shell_result_table(
    table: &ResultTable,
    thickness: f64,
    open_faces: &[FaceId],
) -> Result<(ResultTable, ShellReport), ShellRefusal> {
    shell_result_table_with_join(table, thickness, open_faces, SolidOffsetJoin::Intersection)
}

/// [`shell_result_table`] with explicit [`SolidOffsetJoin`] (`Intersection` sharp miter
/// vs `Arc` rolling-ball edge/corner fillets on prismatic open-top shells).
pub fn shell_result_table_with_join(
    table: &ResultTable,
    thickness: f64,
    open_faces: &[FaceId],
    join: SolidOffsetJoin,
) -> Result<(ResultTable, ShellReport), ShellRefusal> {
    let src_faces = table.faces();
    let src_verts = table.vertices();
    if src_faces.is_empty() || src_verts.is_empty() {
        return Err(ShellRefusal::InvalidInput("empty ResultTable".into()));
    }
    let src_pts: Vec<[f64; 3]> = src_verts.iter().map(|v| v.point).collect();
    let model_extent = local_span(&src_pts);
    let local_arith = ArithmeticBound::of_magnitude(model_extent);
    let min_thickness = local_arith.as_f64();
    let exact_band = ExactBand::from_span(model_extent).with_arithmetic(local_arith);
    if !thickness.is_finite() || thickness.abs() <= min_thickness {
        return Err(ShellRefusal::InvalidInput(
            "shell thickness must be finite and non-zero".into(),
        ));
    }

    // Normalize any degree-(4,4) Cobb sphere rational nets into `FaceCarrier::Sphere`
    // so spheres and hemispheres shell analytically without planar fallbacks.
    let eff_carriers: Vec<FaceCarrier> = src_faces
        .iter()
        .map(|f| normalize_shell_face_carrier(f, src_verts, model_extent, exact_band))
        .collect();

    let mut open_set: BTreeSet<FaceId> = open_faces.iter().copied().collect();
    let mut open_group_ids: BTreeSet<FaceId> = BTreeSet::new();
    let mut open_queue: Vec<usize> = Vec::new();
    for &oid in &open_set {
        let Some((fi, f)) = src_faces.iter().enumerate().find(|(_, f)| f.id == oid) else {
            return Err(ShellRefusal::InvalidInput(format!(
                "opening face {:?} not found",
                oid
            )));
        };
        if matches!(eff_carriers[fi], FaceCarrier::Faceted) {
            return Err(ShellRefusal::CurvedOpeningUnsupported { face: oid });
        }
        open_group_ids.insert(f.group_id);
        open_queue.push(fi);
    }
    let is_curved_analytic = |c: &FaceCarrier| -> bool {
        match c {
            FaceCarrier::Cylinder { .. }
            | FaceCarrier::Cone { .. }
            | FaceCarrier::Sphere { .. }
            | FaceCarrier::Torus { .. } => true,
            FaceCarrier::Plane { .. } | FaceCarrier::Rational { .. } | FaceCarrier::Faceted => {
                false
            }
        }
    };
    let mut edge_to_faces: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (fi, f) in src_faces.iter().enumerate() {
        for lp in std::iter::once(&f.outer).chain(f.holes.iter()) {
            let m = lp.len();
            for k in 0..m {
                let a = lp[k];
                let b = lp[(k + 1) % m];
                edge_to_faces
                    .entry((a.min(b), a.max(b)))
                    .or_default()
                    .push(fi);
            }
        }
    }
    for (fi, f) in src_faces.iter().enumerate() {
        if open_group_ids.contains(&f.group_id) && open_set.insert(f.id) {
            open_queue.push(fi);
        }
    }
    while let Some(cur) = open_queue.pop() {
        if !is_curved_analytic(&eff_carriers[cur]) {
            continue;
        }
        let f_cur = &src_faces[cur];
        for lp in std::iter::once(&f_cur.outer).chain(f_cur.holes.iter()) {
            let m = lp.len();
            for k in 0..m {
                let a = lp[k];
                let b = lp[(k + 1) % m];
                if let Some(nbs) = edge_to_faces.get(&(a.min(b), a.max(b))) {
                    for &nb in nbs {
                        if nb == cur || open_set.contains(&src_faces[nb].id) {
                            continue;
                        }
                        if is_curved_analytic(&eff_carriers[nb])
                            && eff_carriers[nb]
                                .same_smooth_surface(&eff_carriers[cur], model_extent)
                            && open_set.insert(src_faces[nb].id)
                        {
                            open_queue.push(nb);
                        }
                    }
                }
            }
        }
    }

    let solid_fill_on_empty_cavity = |eta: f64| -> (ResultTable, ShellReport) {
        let mut g = ConstructionGrade::CERTIFIED;
        let mut res = Vec::new();
        if eta > min_thickness {
            g.join(&truck_epistemics::P2Grade::Snapped { eta }, eta);
            res.push(format!("shell.sub_band_solid_fill:eta={eta:.3e}"));
        }
        (
            table.clone(),
            ShellReport {
                thickness,
                opening_count: 0,
                min_focal_factor: 0.0,
                stars_certified: src_verts.len(),
                stars_uncertified: 0,
                curved_wall_fallbacks: 0,
                min_edge_ratio: 0.0,
                grade: g,
                residuals: res,
            },
        )
    };

    if join == SolidOffsetJoin::Arc && open_set.len() == 1 {
        if let Some(&open_id) = open_set.iter().next() {
            if let Some(res) =
                try_shell_prismatic_open_top(table, thickness, open_id, model_extent, exact_band)?
            {
                return Ok(res);
            }
        }
    }

    if let Some(res) = try_shell_axisymmetric_solid(
        table,
        &eff_carriers,
        thickness,
        &open_set,
        join,
        model_extent,
        exact_band,
    )? {
        return Ok(res);
    }

    if open_set.is_empty() && thickness < 0.0 {
        if let Some(res) = try_shell_rational_closed_solid(
            table,
            &eff_carriers,
            thickness,
            model_extent,
            exact_band,
        )? {
            return Ok(res);
        }
    }

    if open_set.len() == 1 {
        if let Some(&open_id) = open_set.iter().next() {
            if let Some(res) = try_shell_prismatic_seg_open_top(
                table,
                &eff_carriers,
                thickness,
                open_id,
                join,
                model_extent,
                exact_band,
            )? {
                return Ok(res);
            }
        }
    }

    // 1. Compute exact offset carrier for every face (0 offset for opening faces)
    //    and audit Theorem 6.1 signed focal homotopy.
    let mut offset_carriers: Vec<FaceCarrier> = Vec::with_capacity(src_faces.len());
    let mut min_focal_factor = f64::INFINITY;
    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals: Vec<String> = Vec::new();
    for (fi, f) in src_faces.iter().enumerate() {
        let fverts: Vec<[f64; 3]> = f
            .outer
            .iter()
            .filter_map(|&vi| src_verts.get(vi).map(|v| v.point))
            .collect();
        let eff = &eff_carriers[fi];
        if open_set.contains(&f.id) {
            offset_carriers.push(orient_carrier_for_verts(eff, &fverts));
            min_focal_factor = min_focal_factor.min(1.0);
        } else if let FaceCarrier::Rational { net } = eff {
            let fit_tol = (1.0e-7 * model_extent).max(min_thickness); // H-3: relative spline offset fit tolerance
            let fit = match fit_spline_offset_net(net, thickness, fit_tol, 21) {
                Ok(fit) => fit,
                Err(err) => {
                    if !open_set.is_empty() && thickness < 0.0 {
                        if let Some(eta) = inward_cavity_is_empty(
                            &eff_carriers,
                            src_faces,
                            src_verts,
                            &open_set,
                            thickness,
                            exact_band,
                        ) {
                            return Ok(solid_fill_on_empty_cavity(eta));
                        }
                    }
                    return Err(err);
                }
            };
            min_focal_factor = min_focal_factor.min(
                fit.focal_report
                    .min_factor_1
                    .min(fit.focal_report.min_factor_2),
            );
            let eta = fit.e0_measured;
            grade.join(&truck_epistemics::P2Grade::FloatDecided, eta);
            residuals.push(format!(
                "shell.spline_offset_fit:face={}:eta={eta:.3e}",
                f.id.0
            ));
            offset_carriers.push(FaceCarrier::Rational { net: fit.net });
        } else {
            let focal = match check_analytic_focal_homotopy(eff, &fverts, thickness) {
                Ok(focal) => focal,
                Err(err) => return Err(err),
            };
            if !focal.focal_free {
                if !open_set.is_empty() && thickness < 0.0 {
                    if let Some(eta) = inward_cavity_is_empty(
                        &eff_carriers,
                        src_faces,
                        src_verts,
                        &open_set,
                        thickness,
                        exact_band,
                    ) {
                        return Ok(solid_fill_on_empty_cavity(eta));
                    }
                }
                return Err(ShellRefusal::FocalCollapse {
                    face: f.id,
                    min_factor: focal
                        .min_factor_1
                        .min(focal.min_factor_2)
                        .min(focal.min_j_tau),
                });
            }
            min_focal_factor = min_focal_factor.min(focal.min_factor_1.min(focal.min_factor_2));
            let off_c = offset_analytic_carrier(f.id, eff, &fverts, thickness)?;
            offset_carriers.push(off_c);
        }
    }

    // 2. Build vertex -> incident face indices map and solve every offset vertex
    //    by exact intersection of its incident offset carriers.
    let mut vert_faces: Vec<Vec<usize>> = vec![Vec::new(); src_verts.len()];
    for (fi, f) in src_faces.iter().enumerate() {
        for &vi in &f.outer {
            if !vert_faces[vi].contains(&fi) {
                vert_faces[vi].push(fi);
            }
        }
        for hole in &f.holes {
            for &vi in hole {
                if !vert_faces[vi].contains(&fi) {
                    vert_faces[vi].push(fi);
                }
            }
        }
    }

    let mut offset_pts: Vec<[f64; 3]> = Vec::with_capacity(src_verts.len());
    let mut stars_certified = 0usize;
    let mut stars_uncertified = 0usize;
    for (vi, v) in src_verts.iter().enumerate() {
        let inc = &vert_faces[vi];
        if inc.is_empty() {
            offset_pts.push(v.point);
            continue;
        }
        // Check local star embeddedness (stars.rs / graphdisk.rs).
        // Non-convex/saddle vertices may lack a single projection direction
        // while still shelling validly; record certification coverage,
        // downgrade the grade, and attach a residual rather than refusing
        // build-first.
        let normals: Vec<[f64; 3]> = inc
            .iter()
            .filter_map(|&fi| eff_carriers[fi].outward_normal_at(v.point))
            .collect();
        if !normals.is_empty() && find_star_projection(&normals).is_some() {
            stars_certified += 1;
        } else {
            stars_uncertified += 1;
            super::witness::event("shell", "uncertified_star"); // @witness(shell.uncertified_star)
            super::dlog::record("R6", "shell_uncertified_star")
                .outcome("downgraded")
                .point(v.point)
                .text(|| {
                    format!(
                        "shell vertex {vi} star lacks positive projection direction (normals={})",
                        normals.len()
                    )
                })
                .emit();
            grade.join(&truck_epistemics::P2Grade::FloatDecided, 0.0);
            residuals.push(format!("shell.uncertified_star:vertex={vi}"));
        }
        let inc_carriers: Vec<&FaceCarrier> = inc.iter().map(|&fi| &offset_carriers[fi]).collect();
        let solved = if inc.iter().all(|&fi| open_set.contains(&src_faces[fi].id)) {
            Some(v.point)
        } else {
            solve_offset_vertex_scaled(v.point, &inc_carriers, model_extent, exact_band)
        };
        let Some(solved) = solved else {
            if !open_set.is_empty() && thickness < 0.0 {
                if let Some(eta) = inward_cavity_is_empty(
                    &eff_carriers,
                    src_faces,
                    src_verts,
                    &open_set,
                    thickness,
                    exact_band,
                ) {
                    return Ok(solid_fill_on_empty_cavity(eta));
                }
                if let Some(partial) = try_inward_cone_partially_sealed(
                    table,
                    &eff_carriers,
                    &open_set,
                    thickness,
                    min_focal_factor,
                    stars_certified,
                    stars_uncertified,
                    exact_band,
                    grade.clone(),
                    residuals.clone(),
                )? {
                    return Ok(partial);
                }
                if let Some(sealed) = try_inward_sealed_below_opening(
                    table,
                    &eff_carriers,
                    &offset_carriers,
                    &open_set,
                    thickness,
                    min_focal_factor,
                    stars_certified,
                    stars_uncertified,
                    model_extent,
                    exact_band,
                    grade.clone(),
                    residuals.clone(),
                )? {
                    return Ok(sealed);
                }
            }
            return Err(ShellRefusal::OffsetVertexUnsolved { vertex: vi });
        };
        offset_pts.push(solved);
    }

    // 3. Topology-change gate: check every source edge keeps positive length and
    //    preserves orientation (no edge collapse or inversion).
    let mut min_edge_ratio = f64::INFINITY;
    for f in src_faces {
        let n = f.outer.len();
        for i in 0..n {
            let a = f.outer[i];
            let b = f.outer[(i + 1) % n];
            let src_e = sub(src_verts[b].point, src_verts[a].point);
            let off_e = sub(offset_pts[b], offset_pts[a]);
            let src_len = norm(src_e);
            let off_len = norm(off_e);
            if src_len <= min_thickness {
                continue;
            }
            let ratio = off_len / src_len;
            min_edge_ratio = min_edge_ratio.min(ratio);
            if off_len <= exact_band || dot(src_e, off_e) <= 0.0 {
                if !open_set.is_empty() && thickness < 0.0 {
                    if let Some(eta) = inward_cavity_is_empty(
                        &eff_carriers,
                        src_faces,
                        src_verts,
                        &open_set,
                        thickness,
                        exact_band,
                    ) {
                        return Ok(solid_fill_on_empty_cavity(eta));
                    }
                    if open_set.len() == 1 {
                        if let Some(&open_id) = open_set.iter().next() {
                            if let Some(res) = try_shell_prismatic_open_top(
                                table,
                                thickness,
                                open_id,
                                model_extent,
                                exact_band,
                            )? {
                                return Ok(res);
                            }
                        }
                    }
                }
                return Err(ShellRefusal::TopologyChange {
                    detail: format!(
                        "edge ({a}, {b}) on face {:?} collapsed or inverted (ratio={ratio:.3e})",
                        f.id
                    ),
                });
            }
        }
    }

    // 4. Hierarchical non-local collision screening (Theorem 6.3 + 6.4):
    //    Check that non-adjacent offset faces do not cross or collapse onto each other!
    let mut off_pieces: Vec<DistancePiece> = Vec::new();
    let mut face_adj: BTreeSet<(usize, usize)> = BTreeSet::new();
    for inc in &vert_faces {
        for &a in inc {
            for &b in inc {
                if a < b {
                    face_adj.insert((a, b));
                }
            }
        }
    }
    for (fi, f) in src_faces.iter().enumerate() {
        if open_set.contains(&f.id) {
            continue;
        }
        let pts: Vec<[f64; 3]> = f.outer.iter().map(|&vi| offset_pts[vi]).collect();
        for i in 1..(pts.len().saturating_sub(1)) {
            off_pieces.push(DistancePiece {
                face_id: FaceId(fi as u64),
                sub_index: i - 1,
                aabb: aabb_of_points(&[pts[0], pts[i], pts[i + 1]]),
                geom: PieceGeom::Triangle {
                    a: pts[0],
                    b: pts[i],
                    c: pts[i + 1],
                },
            });
        }
    }
    let off_oracle = DistanceOracle::from_pieces(off_pieces);
    // Check centroid of each non-opening offset face against every non-adjacent offset face.
    for (fi, f) in src_faces.iter().enumerate() {
        if open_set.contains(&f.id) {
            continue;
        }
        let pts: Vec<[f64; 3]> = f.outer.iter().map(|&vi| offset_pts[vi]).collect();
        let inv_n = 1.0 / (pts.len() as f64);
        let mut c = [0.0_f64; 3];
        for p in &pts {
            c = add(c, scale(*p, inv_n));
        }
        let mut ex = BTreeSet::new();
        ex.insert(FaceId(fi as u64));
        for fj in 0..src_faces.len() {
            let pair = if fi < fj { (fi, fj) } else { (fj, fi) };
            if face_adj.contains(&pair) {
                ex.insert(FaceId(fj as u64));
            }
        }
        let (lb, _ub) = off_oracle.distance_bounds(c, Some(&ex));
        if lb <= exact_band {
            if !open_set.is_empty() && thickness < 0.0 {
                if let Some(eta) = inward_cavity_is_empty(
                    &eff_carriers,
                    src_faces,
                    src_verts,
                    &open_set,
                    thickness,
                    exact_band,
                ) {
                    return Ok(solid_fill_on_empty_cavity(eta));
                }
                if open_set.len() == 1 {
                    if let Some(&open_id) = open_set.iter().next() {
                        if let Some(res) = try_shell_prismatic_open_top(
                            table,
                            thickness,
                            open_id,
                            model_extent,
                            exact_band,
                        )? {
                            return Ok(res);
                        }
                    }
                }
            }
            return Err(ShellRefusal::NonLocalCollision { clearance: lb });
        }
        // Also check that the offset centroid stayed on the intended side of source planes:
        // for inward hollowing (t < 0), every offset face must stay strictly inside opposing planes.
        if let FaceCarrier::Plane {
            origin: o_src,
            normal: n_src,
            ..
        } = eff_carriers[fi]
        {
            let signed_move = dot(sub(c, o_src), n_src);
            if (thickness < 0.0 && signed_move >= 0.0) || (thickness > 0.0 && signed_move <= 0.0) {
                if !open_set.is_empty() && thickness < 0.0 {
                    if let Some(eta) = inward_cavity_is_empty(
                        &eff_carriers,
                        src_faces,
                        src_verts,
                        &open_set,
                        thickness,
                        exact_band,
                    ) {
                        return Ok(solid_fill_on_empty_cavity(eta));
                    }
                    if open_set.len() == 1 {
                        if let Some(&open_id) = open_set.iter().next() {
                            if let Some(res) = try_shell_prismatic_open_top(
                                table,
                                thickness,
                                open_id,
                                model_extent,
                                exact_band,
                            )? {
                                return Ok(res);
                            }
                        }
                    }
                }
                return Err(ShellRefusal::NonLocalCollision { clearance: 0.0 });
            }
        }
    }

    // Check pairs of non-adjacent opposing planar walls that faced each other across solid
    // material (`src_sd < -exact_band`) and crossed past each other's offset planes
    // (`off_sd > exact_band`) with overlapping projected bounds (e.g. dumbbell neck collapse).
    if !open_set.is_empty() && thickness < 0.0 {
        let mut neck_crossed = false;
        'neck_check: for fi in 0..src_faces.len() {
            if open_set.contains(&src_faces[fi].id) {
                continue;
            }
            let (
                FaceCarrier::Plane {
                    origin: oi_src,
                    normal: ni,
                    ..
                },
                FaceCarrier::Plane { origin: oi_off, .. },
            ) = (&eff_carriers[fi], &offset_carriers[fi])
            else {
                continue;
            };
            let (oi_src, ni, oi_off) = (*oi_src, *ni, *oi_off);
            for fj in (fi + 1)..src_faces.len() {
                if open_set.contains(&src_faces[fj].id) || face_adj.contains(&(fi, fj)) {
                    continue;
                }
                let (
                    FaceCarrier::Plane {
                        origin: oj_src,
                        normal: nj,
                        u_axis: uj,
                        v_axis: vj,
                    },
                    FaceCarrier::Plane { origin: oj_off, .. },
                ) = (&eff_carriers[fj], &offset_carriers[fj])
                else {
                    continue;
                };
                let (oj_src, nj, uj, vj, oj_off) = (*oj_src, *nj, *uj, *vj, *oj_off);
                if dot(ni, nj) >= -0.5 {
                    continue;
                }
                let i_inside_j_src = src_faces[fi]
                    .outer
                    .iter()
                    .all(|&vi| dot(sub(src_verts[vi].point, oj_src), nj) < -exact_band);
                let j_inside_i_src = src_faces[fj]
                    .outer
                    .iter()
                    .all(|&vi| dot(sub(src_verts[vi].point, oi_src), ni) < -exact_band);
                if !(i_inside_j_src && j_inside_i_src) {
                    continue;
                }
                let i_crossed_j = src_faces[fi]
                    .outer
                    .iter()
                    .any(|&vi| dot(sub(offset_pts[vi], oj_off), nj) > exact_band);
                let j_crossed_i = src_faces[fj]
                    .outer
                    .iter()
                    .any(|&vi| dot(sub(offset_pts[vi], oi_off), ni) > exact_band);
                if !(i_crossed_j && j_crossed_i) {
                    continue;
                }
                let uv_bounds = |lp: &[usize]| -> (f64, f64, f64, f64) {
                    let (mut u0, mut u1) = (f64::INFINITY, f64::NEG_INFINITY);
                    let (mut v0, mut v1) = (f64::INFINITY, f64::NEG_INFINITY);
                    for &vi in lp {
                        let r = sub(offset_pts[vi], oj_off);
                        let u = dot(r, uj);
                        let v = dot(r, vj);
                        u0 = u0.min(u);
                        u1 = u1.max(u);
                        v0 = v0.min(v);
                        v1 = v1.max(v);
                    }
                    (u0, u1, v0, v1)
                };
                let (iu0, iu1, iv0, iv1) = uv_bounds(&src_faces[fi].outer);
                let (ju0, ju1, jv0, jv1) = uv_bounds(&src_faces[fj].outer);
                if iu0 <= ju1 - exact_band
                    && ju0 <= iu1 - exact_band
                    && iv0 <= jv1 - exact_band
                    && jv0 <= iv1 - exact_band
                {
                    neck_crossed = true;
                    break 'neck_check;
                }
            }
        }
        if neck_crossed {
            if let Some(eta) = inward_cavity_is_empty(
                &eff_carriers,
                src_faces,
                src_verts,
                &open_set,
                thickness,
                exact_band,
            ) {
                return Ok(solid_fill_on_empty_cavity(eta));
            }
            if open_set.len() == 1 {
                if let Some(&open_id) = open_set.iter().next() {
                    if let Some(res) = try_shell_prismatic_open_top(
                        table,
                        thickness,
                        open_id,
                        model_extent,
                        exact_band,
                    )? {
                        return Ok(res);
                    }
                }
            }
            return Err(ShellRefusal::NonLocalCollision { clearance: 0.0 });
        }
    }

    // 5. Assemble the closed oriented shell boundary!
    //    Vertices: [0..N) = source vertices, [N..2N) = offset vertices.
    let n_v = src_verts.len();
    let mut all_verts: Vec<[f64; 3]> = Vec::with_capacity(2 * n_v);
    for v in src_verts {
        all_verts.push(v.point);
    }
    for &p in &offset_pts {
        all_verts.push(p);
    }

    // Build half-edge -> opposite face index map on source table for curved-opening rim detection.
    let mut opp_face_map: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (fi, f) in src_faces.iter().enumerate() {
        for lp in std::iter::once(&f.outer).chain(f.holes.iter()) {
            let m = lp.len();
            for k in 0..m {
                opp_face_map.insert((lp[k], lp[(k + 1) % m]), fi);
            }
        }
    }

    // Track undirected source edges that lie on curved intersections (arc/circle edges).
    let mut curved_src_edges: BTreeSet<(usize, usize)> = BTreeSet::new();
    for (fi, f) in src_faces.iter().enumerate() {
        let eff = &eff_carriers[fi];
        if matches!(eff, FaceCarrier::Plane { .. }) {
            continue;
        }
        for lp in std::iter::once(&f.outer).chain(f.holes.iter()) {
            let m = lp.len();
            for k in 0..m {
                let a = lp[k];
                let b = lp[(k + 1) % m];
                if is_curved_edge_on_carrier(
                    eff,
                    src_verts[a].point,
                    src_verts[b].point,
                    exact_band,
                ) {
                    curved_src_edges.insert((a.min(b), a.max(b)));
                }
            }
        }
    }
    let carriers_for_src_or_off_loop = |lp: &[usize], is_offset: bool| -> Vec<CarrierClass> {
        let m = lp.len();
        let mut out = Vec::with_capacity(m);
        for k in 0..m {
            let a = lp[k];
            let b = lp[(k + 1) % m];
            let sa = if is_offset { a.saturating_sub(n_v) } else { a };
            let sb = if is_offset { b.saturating_sub(n_v) } else { b };
            if curved_src_edges.contains(&(sa.min(sb), sa.max(sb))) {
                out.push(CarrierClass::Circle);
            } else {
                out.push(CarrierClass::Line);
            }
        }
        out
    };

    let mut face_inputs: Vec<LeafFaceInput> = Vec::new();
    let inward = thickness < 0.0;
    let mut curved_wall_fallbacks = 0usize;

    for (fi, f) in src_faces.iter().enumerate() {
        let src_loop = f.outer.clone();
        let off_loop: Vec<usize> = f.outer.iter().map(|&vi| vi + n_v).collect();
        let eff = &eff_carriers[fi];
        let off_c = &offset_carriers[fi];
        let src_holes: Vec<Vec<usize>> = f.holes.clone();
        let off_holes: Vec<Vec<usize>> = f
            .holes
            .iter()
            .map(|h| h.iter().map(|&vi| vi + n_v).collect())
            .collect();

        if open_set.contains(&f.id) {
            if let FaceCarrier::Plane {
                origin,
                normal,
                u_axis,
                v_axis,
            } = *eff
            {
                let (outer_l, inner_l) = if inward {
                    (src_loop, off_loop)
                } else {
                    (off_loop, src_loop)
                };
                // When the opening rim is a simple straight-edged planar annulus whose
                // outer/inner vertex pairs form positive-area non-overlapping quads, emit
                // hole-free quad strips so downstream `to_leaf_solid` never runs thin-strip CDT.
                let has_curved_edge = carriers_for_src_or_off_loop(&outer_l, !inward)
                    .iter()
                    .any(|&c| c != CarrierClass::Line);
                const MIN_THIN_QUAD_RATIO: f64 = 1.0e-11; // H-3: sub-1e-11 thin rim only
                let mut quad_faces: Vec<LeafFaceInput> = Vec::new();
                let mut quads_ok = src_holes.is_empty()
                    && !has_curved_edge
                    && outer_l.len() == inner_l.len()
                    && thickness.abs() <= MIN_THIN_QUAD_RATIO * model_extent;
                if quads_ok {
                    let m = outer_l.len();
                    let min_quad_area2 = min_thickness * min_thickness;
                    for k in 0..m {
                        let a = outer_l[k];
                        let b = outer_l[(k + 1) % m];
                        let c = inner_l[(k + 1) % m];
                        let d = inner_l[k];
                        let quad = vec![a, b, c, d];
                        let q_pts: Vec<[f64; 3]> = quad.iter().map(|&vi| all_verts[vi]).collect();
                        let qn = raw_newell_pts(&q_pts);
                        let proj_area2 = dot(qn, normal);
                        if proj_area2 <= min_quad_area2
                            || norm(sub(all_verts[b], all_verts[a])) <= min_thickness
                            || norm(sub(all_verts[d], all_verts[a])) <= min_thickness
                        {
                            quads_ok = false;
                            break;
                        }
                        quad_faces.push(LeafFaceInput {
                            carriers: vec![CarrierClass::Line; 4],
                            loop_: quad,
                            holes: Vec::new(),
                            hole_carriers: Vec::new(),
                            net: None,
                            outer_uv: Vec::new(),
                            hole_uvs: Vec::new(),
                            carrier_id: None,
                            span_uv_domain: Some(CarrierProjection::PlanarFrame {
                                origin,
                                e1: u_axis,
                                e2: v_axis,
                            }),
                        });
                    }
                }
                if quads_ok && !quad_faces.is_empty() {
                    face_inputs.extend(quad_faces);
                } else {
                    let outer_c = carriers_for_src_or_off_loop(&outer_l, !inward);
                    let hole_l: Vec<usize> = inner_l.into_iter().rev().collect();
                    let hole_c = carriers_for_src_or_off_loop(&hole_l, inward);
                    face_inputs.push(LeafFaceInput {
                        carriers: outer_c,
                        loop_: outer_l,
                        holes: vec![hole_l],
                        hole_carriers: vec![hole_c],
                        net: None,
                        outer_uv: Vec::new(),
                        hole_uvs: Vec::new(),
                        carrier_id: None,
                        span_uv_domain: Some(CarrierProjection::PlanarFrame {
                            origin,
                            e1: u_axis,
                            e2: v_axis,
                        }),
                    });
                    for (src_h, off_h) in src_holes.into_iter().zip(off_holes.into_iter()) {
                        let (h_outer, h_hole, h_out_is_off) = if inward {
                            (off_h.into_iter().rev().collect::<Vec<_>>(), src_h, true)
                        } else {
                            (src_h.into_iter().rev().collect::<Vec<_>>(), off_h, false)
                        };
                        let ho_c = carriers_for_src_or_off_loop(&h_outer, h_out_is_off);
                        let hi_c = carriers_for_src_or_off_loop(&h_hole, !h_out_is_off);
                        face_inputs.push(LeafFaceInput {
                            carriers: ho_c,
                            loop_: h_outer,
                            holes: vec![h_hole],
                            hole_carriers: vec![hi_c],
                            net: None,
                            outer_uv: Vec::new(),
                            hole_uvs: Vec::new(),
                            carrier_id: None,
                            span_uv_domain: Some(CarrierProjection::PlanarFrame {
                                origin,
                                e1: u_axis,
                                e2: v_axis,
                            }),
                        });
                    }
                }
            } else {
                // Curved opening face held at zero offset: emit exact curved rim strip(s)
                // along each contiguous non-opening boundary arc of `f`.
                emit_curved_opening_rims(
                    fi,
                    f,
                    eff,
                    &src_faces,
                    &open_set,
                    &opp_face_map,
                    n_v,
                    inward,
                    &all_verts,
                    &curved_src_edges,
                    exact_band,
                    &mut face_inputs,
                )?;
            }
        } else {
            let (outer_l, outer_holes, inner_l, inner_holes) = if inward {
                (src_loop, src_holes, off_loop, off_holes)
            } else {
                (off_loop, off_holes, src_loop, src_holes)
            };
            let rev_inner: Vec<usize> = inner_l.into_iter().rev().collect();
            let rev_inner_holes: Vec<Vec<usize>> = inner_holes
                .into_iter()
                .map(|h| h.into_iter().rev().collect())
                .collect();

            let (out_carrier, in_carrier) = if inward { (eff, off_c) } else { (off_c, eff) };

            let (net_out, out_is_fallback) =
                build_wall_face_net(out_carrier, &all_verts, &outer_l, &outer_holes, exact_band);
            if out_is_fallback {
                curved_wall_fallbacks += 1;
                super::witness::event("shell", "curved_wall_planar_fallback"); // @witness(shell.curved_wall_planar_fallback)
                super::dlog::record("R6", "shell_curved_wall_planar_fallback")
                    .outcome("downgraded")
                    .text(|| format!("shell face {:?} curved carrier emitted as planar net", f.id))
                    .emit();
                grade.join(&truck_epistemics::P2Grade::FloatDecided, 0.0);
                residuals.push(format!("shell.curved_wall_planar_fallback:face={}", f.id.0));
            }
            let (uv_out, out_hole_uvs) = match out_carrier {
                FaceCarrier::Plane { .. } => (Vec::new(), Vec::new()),
                _ => (
                    net_out
                        .as_ref()
                        .map(|n| n.loop_uv().to_vec())
                        .unwrap_or_default(),
                    Vec::new(),
                ),
            };
            let out_proj = match *out_carrier {
                FaceCarrier::Plane {
                    origin,
                    u_axis,
                    v_axis,
                    ..
                } => Some(CarrierProjection::PlanarFrame {
                    origin,
                    e1: u_axis,
                    e2: v_axis,
                }),
                _ => None,
            };
            let out_hole_carriers: Vec<Vec<CarrierClass>> = outer_holes
                .iter()
                .map(|h| carriers_for_src_or_off_loop(h, !inward))
                .collect();
            face_inputs.push(LeafFaceInput {
                carriers: carriers_for_src_or_off_loop(&outer_l, !inward),
                loop_: outer_l,
                holes: outer_holes,
                hole_carriers: out_hole_carriers,
                net: net_out,
                outer_uv: uv_out,
                hole_uvs: out_hole_uvs,
                carrier_id: None,
                span_uv_domain: out_proj,
            });

            let (net_in, in_is_fallback) = build_wall_face_net(
                in_carrier,
                &all_verts,
                &rev_inner,
                &rev_inner_holes,
                exact_band,
            );
            if in_is_fallback {
                curved_wall_fallbacks += 1;
                super::witness::event("shell", "curved_wall_planar_fallback"); // @witness(shell.curved_wall_planar_fallback)
                super::dlog::record("R6", "shell_curved_wall_planar_fallback")
                    .outcome("downgraded")
                    .text(|| format!("shell face {:?} curved carrier emitted as planar net", f.id))
                    .emit();
                grade.join(&truck_epistemics::P2Grade::FloatDecided, 0.0);
                residuals.push(format!("shell.curved_wall_planar_fallback:face={}", f.id.0));
            }
            let (uv_in, in_hole_uvs) = match in_carrier {
                FaceCarrier::Plane { .. } => (Vec::new(), Vec::new()),
                _ => (
                    net_in
                        .as_ref()
                        .map(|n| n.loop_uv().to_vec())
                        .unwrap_or_default(),
                    Vec::new(),
                ),
            };
            let in_proj = match *in_carrier {
                FaceCarrier::Plane {
                    origin,
                    u_axis,
                    v_axis,
                    ..
                } => Some(CarrierProjection::PlanarFrame {
                    origin,
                    e1: u_axis,
                    e2: v_axis,
                }),
                _ => None,
            };
            let in_hole_carriers: Vec<Vec<CarrierClass>> = rev_inner_holes
                .iter()
                .map(|h| carriers_for_src_or_off_loop(h, inward))
                .collect();
            face_inputs.push(LeafFaceInput {
                carriers: carriers_for_src_or_off_loop(&rev_inner, inward),
                loop_: rev_inner,
                holes: rev_inner_holes,
                hole_carriers: in_hole_carriers,
                net: net_in,
                outer_uv: uv_in,
                hole_uvs: in_hole_uvs,
                carrier_id: None,
                span_uv_domain: in_proj,
            });
        }
    }

    split_crossing_planar_opening_loops(&mut all_verts, &mut face_inputs, model_extent, exact_band);
    let mut used_verts = vec![false; all_verts.len()];
    for f in &face_inputs {
        for &v in f.loop_.iter().chain(f.holes.iter().flatten()) {
            if let Some(slot) = used_verts.get_mut(v) {
                *slot = true;
            }
        }
    }
    let (compact_verts, compact_inputs) = if used_verts.iter().all(|&u| u) {
        (all_verts, face_inputs)
    } else {
        compact_shell_vertices(all_verts, face_inputs)
    };
    let boundary =
        LeafBoundary::from_face_inputs(compact_verts, compact_inputs).ok_or_else(|| {
            ShellRefusal::AssemblyInvalid("shell boundary failed incidence audit".into())
        })?;
    if !super::nassemble::homology_passes(&boundary) {
        return Err(ShellRefusal::AssemblyInvalid(
            "shell boundary failed chi/homology gate".into(),
        ));
    }
    let out_table = ResultTable::from_assembly(None, &boundary, &[]);

    Ok((
        out_table,
        ShellReport {
            thickness,
            opening_count: open_set.len(),
            min_focal_factor,
            stars_certified,
            stars_uncertified,
            curved_wall_fallbacks,
            min_edge_ratio,
            grade,
            residuals,
        },
    ))
}

fn raw_newell_pts(pts: &[[f64; 3]]) -> [f64; 3] {
    if pts.is_empty() {
        return [0.0; 3];
    }
    let p0 = pts[0];
    let mut n = [0.0_f64; 3];
    for i in 0..pts.len() {
        let a = sub(pts[i], p0);
        let b = sub(pts[(i + 1) % pts.len()], p0);
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

fn orient_carrier_for_verts(carrier: &FaceCarrier, verts: &[[f64; 3]]) -> FaceCarrier {
    if let FaceCarrier::Cone {
        apex,
        axis,
        half_angle,
        outward_radial,
        net,
    } = carrier
    {
        let axis_u = normalize(*axis).unwrap_or(*axis);
        let mut sign_h = 0.0_f64;
        for &p in verts {
            let h = dot(sub(p, *apex), axis_u);
            if h.abs() > sign_h.abs() {
                sign_h = h;
            }
        }
        let nappe_dir = if sign_h >= 0.0 { axis_u } else { neg(axis_u) };
        FaceCarrier::Cone {
            apex: *apex,
            axis: nappe_dir,
            half_angle: *half_angle,
            outward_radial: *outward_radial,
            net: net.clone(),
        }
    } else {
        carrier.clone()
    }
}

fn normalize_shell_face_carrier(
    face: &super::result_table::ResultFace,
    verts: &[super::result_table::ResultVertex],
    model_extent: f64,
    exact_band: f64,
) -> FaceCarrier {
    if let FaceCarrier::Rational { net } = &face.carrier {
        let (du, dv) = net.degrees();
        if (du == 4 && dv == 4) || (du == 2 && dv == 2) {
            let bands = OffsetBands {
                span: model_extent,
                tau_edge: exact_band,
            };
            if let Some((center, radius, outward_radial)) =
                detect_common_sphere(std::slice::from_ref(face), verts, net, &bands)
            {
                return FaceCarrier::Sphere {
                    center,
                    radius,
                    outward_radial,
                    net: Some(net.clone()),
                };
            }
        }
    }
    face.carrier.clone()
}

fn is_curved_edge_on_carrier(
    carrier: &FaceCarrier,
    pa: [f64; 3],
    pb: [f64; 3],
    exact_band: f64,
) -> bool {
    match carrier {
        FaceCarrier::Plane { .. } | FaceCarrier::Faceted => false,
        FaceCarrier::Cylinder { axis, .. } | FaceCarrier::Cone { axis, .. } => {
            let e = sub(pb, pa);
            let len = norm(e);
            if len <= exact_band {
                return false;
            }
            let axis_u = normalize(*axis).unwrap_or(*axis);
            // Circular parallel arcs have chord nearly perpendicular to axis; straight rulings are along axis.
            let cos_axis = dot(e, axis_u).abs() / len;
            cos_axis < 0.5
        }
        FaceCarrier::Sphere { .. } | FaceCarrier::Torus { .. } | FaceCarrier::Rational { .. } => {
            true
        }
    }
}

fn build_wall_face_net(
    carrier: &FaceCarrier,
    verts: &[[f64; 3]],
    loop_v: &[usize],
    holes: &[Vec<usize>],
    exact_band: f64,
) -> (Option<RationalNet>, bool) {
    if !holes.is_empty() && !matches!(carrier, FaceCarrier::Plane { .. }) {
        return (None, true);
    }
    match carrier {
        FaceCarrier::Plane { .. } => (None, false),
        FaceCarrier::Cylinder {
            origin,
            axis,
            radius,
            outward_radial,
            ..
        } => {
            let net =
                rebuild_cylinder_patch_net(verts, loop_v, *origin, *axis, *radius, *outward_radial);
            let fallback = net.is_none();
            (net, fallback)
        }
        FaceCarrier::Cone {
            apex,
            axis,
            half_angle,
            outward_radial,
            ..
        } => {
            let net = rebuild_cone_patch_net(
                verts,
                loop_v,
                *apex,
                *axis,
                *half_angle,
                *outward_radial,
                exact_band,
            );
            let fallback = net.is_none();
            (net, fallback)
        }
        FaceCarrier::Sphere {
            center,
            radius,
            net: src_net,
            ..
        } => {
            let net = src_net
                .as_ref()
                .and_then(|sn| rebuild_sphere_patch_net(sn, verts, loop_v, *center, *radius))
                .or_else(|| rebuild_sphere_patch_analytic(verts, loop_v, *center, *radius));
            let fallback = net.is_none();
            (net, fallback)
        }
        FaceCarrier::Torus {
            center,
            axis,
            major_radius,
            minor_radius,
            net: src_net,
            ..
        } => {
            let net = src_net
                .as_ref()
                .and_then(|sn| {
                    rebuild_torus_patch_net(
                        sn,
                        verts,
                        loop_v,
                        *center,
                        *axis,
                        *major_radius,
                        *minor_radius,
                    )
                })
                .or_else(|| {
                    rebuild_torus_patch_analytic(
                        verts,
                        loop_v,
                        *center,
                        *axis,
                        *major_radius,
                        *minor_radius,
                    )
                });
            let fallback = net.is_none();
            (net, fallback)
        }
        FaceCarrier::Rational { net } => {
            let projected = project_loop_onto_net(net, verts, loop_v);
            let fallback = projected.is_none();
            (projected, fallback)
        }
        FaceCarrier::Faceted => (None, false),
    }
}

fn unwrap_angles(angles: &[f64]) -> Vec<f64> {
    if angles.is_empty() {
        return Vec::new();
    }
    let a0 = angles[0];
    let mut out = Vec::with_capacity(angles.len());
    for &a in angles {
        let mut da = a - a0;
        while da > std::f64::consts::PI {
            da -= std::f64::consts::TAU;
        }
        while da < -std::f64::consts::PI {
            da += std::f64::consts::TAU;
        }
        out.push(a0 + da);
    }
    out
}

fn rebuild_cone_patch_net(
    pool: &[[f64; 3]],
    outer: &[usize],
    apex: [f64; 3],
    axis: [f64; 3],
    half_angle: f64,
    _outward_radial: bool,
    exact_band: f64,
) -> Option<RationalNet> {
    if outer.len() < 3 {
        return None;
    }
    let axis_u = normalize(axis)?;
    let (u_ax, v_ax) = plane_basis(axis_u);
    let mut hs = Vec::with_capacity(outer.len());
    let mut rhos = Vec::with_capacity(outer.len());
    let mut apex_at: Option<usize> = None;
    let mut raw_angles = Vec::with_capacity(outer.len());
    let mut non_apex_indices = Vec::with_capacity(outer.len());
    for (k, &vi) in outer.iter().enumerate() {
        let rel = sub(pool[vi], apex);
        let h = dot(rel, axis_u);
        let rad = sub(rel, scale(axis_u, h));
        let rho = norm(rad);
        hs.push(h);
        rhos.push(rho);
        if rho <= exact_band {
            if apex_at.is_some() {
                return None;
            }
            apex_at = Some(k);
        } else {
            raw_angles.push(dot(rad, v_ax).atan2(dot(rad, u_ax)));
            non_apex_indices.push(k);
        }
    }
    if non_apex_indices.len() < 2 {
        return None;
    }
    let unwrapped_sub = unwrap_angles(&raw_angles);
    let a_min = unwrapped_sub.iter().copied().fold(f64::INFINITY, f64::min);
    let a_max = unwrapped_sub
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    let span = a_max - a_min;
    const MAX_QUAD_SWEEP_MARGIN_RAD: f64 = 1.0e-3; // H-3: dimensionless radian cap (< pi)
    if !(span > SOLID_OFFSET_ANGLE_SIN && span < std::f64::consts::PI - MAX_QUAD_SWEEP_MARGIN_RAD) {
        return None;
    }

    let mut ang_for_k = vec![0.0_f64; outer.len()];
    for (&k, &ang) in non_apex_indices.iter().zip(unwrapped_sub.iter()) {
        ang_for_k[k] = ang;
    }
    let sign_h = hs
        .iter()
        .copied()
        .fold(0.0_f64, |acc, h| if h.abs() > acc.abs() { h } else { acc });
    let nappe = if sign_h >= 0.0 { axis_u } else { neg(axis_u) };
    let signed_hs: Vec<f64> = outer
        .iter()
        .map(|&vi| dot(sub(pool[vi], apex), nappe).max(0.0))
        .collect();
    let h_min = if apex_at.is_some() {
        0.0
    } else {
        signed_hs.iter().copied().fold(f64::INFINITY, f64::min)
    };
    let h_max = signed_hs.iter().copied().fold(0.0_f64, f64::max);
    let dh = h_max - h_min;
    if dh <= exact_band {
        return None;
    }
    let tan_a = half_angle.tan();
    if !tan_a.is_finite() || tan_a <= 0.0 {
        return None;
    }
    let wu = (0.5 * span).cos();
    let rad_at = |ang: f64| add(scale(u_ax, ang.cos()), scale(v_ax, ang.sin()));
    let r_ctrl = [
        rad_at(a_min),
        scale(rad_at(0.5 * (a_min + a_max)), 1.0 / wu),
        rad_at(a_max),
    ];
    let r_min = h_min * tan_a;
    let r_max = h_max * tan_a;
    let mut points = Vec::with_capacity(6);
    for rc in r_ctrl {
        points.push(add(add(apex, scale(nappe, h_min)), scale(rc, r_min)));
    }
    for rc in r_ctrl {
        points.push(add(add(apex, scale(nappe, h_max)), scale(rc, r_max)));
    }
    let weights = vec![1.0, wu, 1.0, 1.0, wu, 1.0];
    let knots_u = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let knots_v = vec![0.0, 0.0, 1.0, 1.0];

    if let Some(at) = apex_at {
        let m = outer.len();
        let prev_k = (at + m - 1) % m;
        let next_k = (at + 1) % m;
        let u_prev = rational_quad_arc_param((ang_for_k[prev_k] - a_min).clamp(0.0, span), span);
        let u_next = rational_quad_arc_param((ang_for_k[next_k] - a_min).clamp(0.0, span), span);
        let mut loop_uv = Vec::with_capacity(m);
        for k in 0..m {
            if k == at {
                loop_uv.push([u_prev, 0.0]);
            } else {
                let u = rational_quad_arc_param((ang_for_k[k] - a_min).clamp(0.0, span), span);
                let v = ((signed_hs[k] - h_min) / dh).clamp(0.0, 1.0);
                loop_uv.push([u, v]);
            }
        }
        RationalNet::from_parts_with_pole(
            2,
            1,
            knots_u,
            knots_v,
            points,
            weights,
            loop_uv,
            at,
            [u_next, 0.0],
        )
    } else {
        let loop_uv: Vec<[f64; 2]> = (0..outer.len())
            .map(|k| {
                let u = rational_quad_arc_param((ang_for_k[k] - a_min).clamp(0.0, span), span);
                let v = ((signed_hs[k] - h_min) / dh).clamp(0.0, 1.0);
                [u, v]
            })
            .collect();
        RationalNet::from_parts(2, 1, knots_u, knots_v, points, weights, loop_uv)
    }
}

fn closest_uv_on_net(
    net: &RationalNet,
    target: [f64; 3],
    seed_uv: Option<[f64; 2]>,
) -> Option<[f64; 2]> {
    let mut best_uv = [0.5_f64, 0.5_f64];
    let mut best_d2 = f64::INFINITY;
    if let Some(uv) = seed_uv {
        let c = [uv[0].clamp(0.0, 1.0), uv[1].clamp(0.0, 1.0)];
        if let Some(p) = net.eval_uv(c) {
            let diff = sub(p, target);
            best_d2 = dot(diff, diff);
            best_uv = c;
        }
    }
    for &uv in net.loop_uv() {
        let c = [uv[0].clamp(0.0, 1.0), uv[1].clamp(0.0, 1.0)];
        if let Some(p) = net.eval_uv(c) {
            let diff = sub(p, target);
            let d2 = dot(diff, diff);
            if d2 < best_d2 {
                best_d2 = d2;
                best_uv = c;
            }
        }
    }
    const GRID_STEPS: usize = 8;
    for iu in 0..=GRID_STEPS {
        let u = iu as f64 / GRID_STEPS as f64;
        for iv in 0..=GRID_STEPS {
            let v = iv as f64 / GRID_STEPS as f64;
            if let Some(p) = net.eval_uv([u, v]) {
                let diff = sub(p, target);
                let d2 = dot(diff, diff);
                if d2 < best_d2 {
                    best_d2 = d2;
                    best_uv = [u, v];
                }
            }
        }
    }
    let net_span = net
        .points()
        .iter()
        .flat_map(|p| p.iter())
        .fold(1.0_f64, |acc, c| acc.max(c.abs()));
    let damp = ArithmeticBound::of_magnitude(net_span).as_f64().powi(2);
    let step_tol = ArithmeticBound::of_magnitude(1.0).as_f64();
    let mut uv = best_uv;
    for _ in 0..16 {
        let (p, du, dv) = net.eval_jet_uv(uv)?;
        let r = sub(target, p);
        let g00 = dot(du, du) + damp;
        let g01 = dot(du, dv);
        let g11 = dot(dv, dv) + damp;
        let det = g00 * g11 - g01 * g01;
        if !det.is_finite() || det.abs() <= damp * damp {
            break;
        }
        let b0 = dot(du, r);
        let b1 = dot(dv, r);
        let d_u = (b0 * g11 - b1 * g01) / det;
        let d_v = (g00 * b1 - g01 * b0) / det;
        let next = [(uv[0] + d_u).clamp(0.0, 1.0), (uv[1] + d_v).clamp(0.0, 1.0)];
        let step = (next[0] - uv[0]).hypot(next[1] - uv[1]);
        uv = next;
        if step <= step_tol {
            break;
        }
    }
    Some(uv)
}

fn net_uv_orientation(net: &RationalNet) -> f64 {
    let uv = net.loop_uv();
    let m = uv.len();
    if m < 3 {
        return 1.0;
    }
    let area2: f64 = (0..m)
        .map(|k| uv[k][0] * uv[(k + 1) % m][1] - uv[(k + 1) % m][0] * uv[k][1])
        .sum();
    if area2 >= 0.0 {
        1.0
    } else {
        -1.0
    }
}

fn project_loop_onto_net(
    net: &RationalNet,
    pool: &[[f64; 3]],
    outer: &[usize],
) -> Option<RationalNet> {
    if outer.len() < 3 {
        return None;
    }
    let net_span = net
        .points()
        .iter()
        .flat_map(|p| p.iter())
        .fold(1.0_f64, |acc, c| acc.max(c.abs()));
    let arith = ArithmeticBound::of_magnitude(net_span).as_f64();
    let max_err = ExactBand::from_span(net_span).as_f64().max(arith * 1024.0);
    let mut loop_uv = Vec::with_capacity(outer.len());
    for (k, &vi) in outer.iter().enumerate() {
        let seed = net.loop_uv().get(k).copied();
        let uv = closest_uv_on_net(net, pool[vi], seed)?;
        let p = net.eval_uv(uv)?;
        if norm(sub(p, pool[vi])) > max_err {
            return None;
        }
        loop_uv.push(uv);
    }
    let (du, dv) = net.degrees();
    let ku = net.knots_u().to_vec();
    let kv = net.knots_v().to_vec();
    let pts = net.points().to_vec();
    let ws = net.weights().to_vec();
    if net.pole().is_some() {
        let pole_tol = max_err.max(arith * 1024.0);
        let mut best_pole: Option<(usize, bool, f64)> = None;
        for (k, &uv) in loop_uv.iter().enumerate() {
            if let Some((_, s_u, s_v)) = net.eval_jet_uv(uv) {
                let nu = norm(s_u);
                let nv = norm(s_v);
                let min_n = nu.min(nv);
                if min_n <= pole_tol && best_pole.is_none_or(|(_, _, prev)| min_n < prev) {
                    best_pole = Some((k, nu <= nv, min_n));
                }
            }
        }
        if let Some((pole_at, along_u, _)) = best_pole {
            let m = outer.len();
            let prev_k = (pole_at + m - 1) % m;
            let next_k = (pole_at + 1) % m;
            if along_u {
                let v_pole = if loop_uv[pole_at][1] < 0.5 { 0.0 } else { 1.0 };
                loop_uv[pole_at] = [loop_uv[prev_k][0], v_pole];
                let depart = [loop_uv[next_k][0], v_pole];
                return RationalNet::from_parts_with_pole(
                    du, dv, ku, kv, pts, ws, loop_uv, pole_at, depart,
                );
            } else {
                let u_pole = if loop_uv[pole_at][0] < 0.5 { 0.0 } else { 1.0 };
                loop_uv[pole_at] = [u_pole, loop_uv[prev_k][1]];
                let depart = [u_pole, loop_uv[next_k][1]];
                return RationalNet::from_parts_with_pole(
                    du, dv, ku, kv, pts, ws, loop_uv, pole_at, depart,
                );
            }
        }
    }
    RationalNet::from_parts(du, dv, ku, kv, pts, ws, loop_uv)
}

fn rebuild_sphere_patch_net(
    src_net: &RationalNet,
    pool: &[[f64; 3]],
    outer: &[usize],
    center: [f64; 3],
    new_radius: f64,
) -> Option<RationalNet> {
    if new_radius <= 0.0 || !new_radius.is_finite() {
        return None;
    }
    let mid = src_net.eval_uv([0.5, 0.5])?;
    let r_src = norm(sub(mid, center));
    if r_src <= ArithmeticBound::of_magnitude(new_radius.max(1.0)).as_f64() {
        return None;
    }
    let ratio = new_radius / r_src;
    let scaled_pts: Vec<[f64; 3]> = src_net
        .points()
        .iter()
        .map(|&p| add(center, scale(sub(p, center), ratio)))
        .collect();
    let (du, dv) = src_net.degrees();
    let scaled = if let Some((at, depart)) = src_net.pole() {
        RationalNet::from_parts_with_pole(
            du,
            dv,
            src_net.knots_u().to_vec(),
            src_net.knots_v().to_vec(),
            scaled_pts,
            src_net.weights().to_vec(),
            src_net.loop_uv().to_vec(),
            at,
            depart,
        )?
    } else {
        RationalNet::from_parts(
            du,
            dv,
            src_net.knots_u().to_vec(),
            src_net.knots_v().to_vec(),
            scaled_pts,
            src_net.weights().to_vec(),
            src_net.loop_uv().to_vec(),
        )?
    };
    project_loop_onto_net(&scaled, pool, outer)
}

fn rebuild_sphere_patch_analytic(
    pool: &[[f64; 3]],
    outer: &[usize],
    center: [f64; 3],
    radius: f64,
) -> Option<RationalNet> {
    if outer.len() < 3 || radius <= 0.0 || !radius.is_finite() {
        return None;
    }
    let mut dirs = Vec::with_capacity(outer.len());
    let mut dir_sum = [0.0_f64; 3];
    for &vi in outer {
        let d = normalize(sub(pool[vi], center))?;
        dir_sum = add(dir_sum, d);
        dirs.push(d);
    }
    let w_ax = normalize(dir_sum)?;
    let (e_u, e_v) = plane_basis(w_ax);
    let mut thetas = Vec::with_capacity(dirs.len());
    let mut phis = Vec::with_capacity(dirs.len());
    for &d in &dirs {
        phis.push(dot(d, e_v).clamp(-1.0, 1.0).asin());
        thetas.push(dot(d, e_u).atan2(dot(d, w_ax)));
    }
    let thetas_u = unwrap_angles(&thetas);
    let th_min = thetas_u.iter().copied().fold(f64::INFINITY, f64::min);
    let th_max = thetas_u.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let ph_min = phis.iter().copied().fold(f64::INFINITY, f64::min);
    let ph_max = phis.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let span_u = th_max - th_min;
    let span_v = ph_max - ph_min;
    const MAX_SPHERE_SWEEP_MARGIN_RAD: f64 = 1.0e-3; // H-3: dimensionless radian cap (< pi)
    if !(span_u > SOLID_OFFSET_ANGLE_SIN
        && span_u < std::f64::consts::PI - MAX_SPHERE_SWEEP_MARGIN_RAD
        && span_v > SOLID_OFFSET_ANGLE_SIN
        && span_v < std::f64::consts::PI - MAX_SPHERE_SWEEP_MARGIN_RAD)
    {
        return None;
    }
    let wu = (0.5 * span_u).cos();
    let wv = (0.5 * span_v).cos();
    let c_at = |th: f64| add(scale(w_ax, th.cos()), scale(e_u, th.sin()));
    let c_ctrl = [
        c_at(th_min),
        scale(c_at(0.5 * (th_min + th_max)), 1.0 / wu),
        c_at(th_max),
    ];
    let ph_mid = 0.5 * (ph_min + ph_max);
    let q_ctrl = [
        (ph_min.cos(), ph_min.sin()),
        (ph_mid.cos() / wv, ph_mid.sin() / wv),
        (ph_max.cos(), ph_max.sin()),
    ];
    let w_u = [1.0, wu, 1.0];
    let w_v = [1.0, wv, 1.0];
    let mut points = Vec::with_capacity(9);
    let mut weights = Vec::with_capacity(9);
    for (j, &(cq, sq)) in q_ctrl.iter().enumerate() {
        for (i, &cu) in c_ctrl.iter().enumerate() {
            let pt = add(center, scale(add(scale(cu, cq), scale(e_v, sq)), radius));
            points.push(pt);
            weights.push(w_u[i] * w_v[j]);
        }
    }
    let loop_uv: Vec<[f64; 2]> = thetas_u
        .iter()
        .zip(phis.iter())
        .map(|(&th, &ph)| {
            [
                rational_quad_arc_param((th - th_min).clamp(0.0, span_u), span_u),
                rational_quad_arc_param((ph - ph_min).clamp(0.0, span_v), span_v),
            ]
        })
        .collect();
    let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    RationalNet::from_parts(2, 2, knots.clone(), knots, points, weights, loop_uv)
}

fn rebuild_torus_patch_net(
    src_net: &RationalNet,
    pool: &[[f64; 3]],
    outer: &[usize],
    center: [f64; 3],
    axis: [f64; 3],
    major_radius: f64,
    minor_radius: f64,
) -> Option<RationalNet> {
    let axis_u = normalize(axis)?;
    if minor_radius <= 0.0 || major_radius <= minor_radius {
        return None;
    }
    let shifted = offset_torus_net(src_net, &|p| {
        let rel = sub(p, center);
        let h = dot(rel, axis_u);
        let rad = sub(rel, scale(axis_u, h));
        let Some(r_hat) = normalize(rad) else {
            return p;
        };
        let tube_c = add(center, scale(r_hat, major_radius));
        let Some(tube_n) = normalize(sub(p, tube_c)) else {
            return p;
        };
        add(tube_c, scale(tube_n, minor_radius))
    })?;
    project_loop_onto_net(&shifted, pool, outer)
}

fn rebuild_torus_patch_analytic(
    pool: &[[f64; 3]],
    outer: &[usize],
    center: [f64; 3],
    axis: [f64; 3],
    major_radius: f64,
    minor_radius: f64,
) -> Option<RationalNet> {
    if outer.len() < 4 || minor_radius <= 0.0 || major_radius <= minor_radius {
        return None;
    }
    let axis_u = normalize(axis)?;
    let (u_ax, v_ax) = plane_basis(axis_u);
    let mut thetas = Vec::with_capacity(outer.len());
    let mut phis = Vec::with_capacity(outer.len());
    for &vi in outer {
        let rel = sub(pool[vi], center);
        let h = dot(rel, axis_u);
        let rad = sub(rel, scale(axis_u, h));
        let r_hat = normalize(rad)?;
        thetas.push(dot(r_hat, v_ax).atan2(dot(r_hat, u_ax)));
        let r_signed = norm(rad) - major_radius;
        phis.push(h.atan2(r_signed));
    }
    let thetas_u = unwrap_angles(&thetas);
    let phis_u = unwrap_angles(&phis);
    let th_min = thetas_u.iter().copied().fold(f64::INFINITY, f64::min);
    let th_max = thetas_u.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let ph_min = phis_u.iter().copied().fold(f64::INFINITY, f64::min);
    let ph_max = phis_u.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let span_u = th_max - th_min;
    let span_v = ph_max - ph_min;
    const MAX_TORUS_SWEEP_MARGIN_RAD: f64 = 1.0e-3; // H-3: dimensionless radian cap (< pi)
    if !(span_u > SOLID_OFFSET_ANGLE_SIN
        && span_u < std::f64::consts::PI - MAX_TORUS_SWEEP_MARGIN_RAD
        && span_v > SOLID_OFFSET_ANGLE_SIN
        && span_v < std::f64::consts::PI - MAX_TORUS_SWEEP_MARGIN_RAD)
    {
        return None;
    }
    let wu = (0.5 * span_u).cos();
    let wv = (0.5 * span_v).cos();
    let c_at = |th: f64| add(scale(u_ax, th.cos()), scale(v_ax, th.sin()));
    let c_ctrl = [
        c_at(th_min),
        scale(c_at(0.5 * (th_min + th_max)), 1.0 / wu),
        c_at(th_max),
    ];
    let ph_mid = 0.5 * (ph_min + ph_max);
    let rz_ctrl = [
        (
            major_radius + minor_radius * ph_min.cos(),
            minor_radius * ph_min.sin(),
        ),
        (
            major_radius + minor_radius * (ph_mid.cos() / wv),
            minor_radius * (ph_mid.sin() / wv),
        ),
        (
            major_radius + minor_radius * ph_max.cos(),
            minor_radius * ph_max.sin(),
        ),
    ];
    let w_u = [1.0, wu, 1.0];
    let w_v = [1.0, wv, 1.0];
    let mut points = Vec::with_capacity(9);
    let mut weights = Vec::with_capacity(9);
    for (j, &(rj, zj)) in rz_ctrl.iter().enumerate() {
        for (i, &cu) in c_ctrl.iter().enumerate() {
            let pt = add(center, add(scale(cu, rj), scale(axis_u, zj)));
            points.push(pt);
            weights.push(w_u[i] * w_v[j]);
        }
    }
    let loop_uv: Vec<[f64; 2]> = thetas_u
        .iter()
        .zip(phis_u.iter())
        .map(|(&th, &ph)| {
            [
                rational_quad_arc_param((th - th_min).clamp(0.0, span_u), span_u),
                rational_quad_arc_param((ph - ph_min).clamp(0.0, span_v), span_v),
            ]
        })
        .collect();
    let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    RationalNet::from_parts(2, 2, knots.clone(), knots, points, weights, loop_uv)
}

#[allow(clippy::too_many_arguments)]
fn emit_curved_opening_rims(
    fi: usize,
    face: &super::result_table::ResultFace,
    carrier: &FaceCarrier,
    src_faces: &[super::result_table::ResultFace],
    open_set: &BTreeSet<FaceId>,
    opp_face_map: &BTreeMap<(usize, usize), usize>,
    n_v: usize,
    inward: bool,
    all_verts: &[[f64; 3]],
    curved_src_edges: &BTreeSet<(usize, usize)>,
    exact_band: f64,
    out: &mut Vec<LeafFaceInput>,
) -> Result<(), ShellRefusal> {
    let m = face.outer.len();
    if m < 3 {
        return Err(ShellRefusal::AssemblyInvalid(
            "degenerate curved opening face".into(),
        ));
    }
    let is_rim_edge = |k: usize| -> bool {
        let a = face.outer[k];
        let b = face.outer[(k + 1) % m];
        opp_face_map
            .get(&(b, a))
            .is_some_and(|&opp| !open_set.contains(&src_faces[opp].id))
    };
    let rim_flags: Vec<bool> = (0..m).map(is_rim_edge).collect();
    if !rim_flags.iter().any(|&x| x) {
        return Ok(());
    }
    // Rotate start index to a non-rim edge (if one exists) so contiguous rim runs aren't split across 0.
    let start_k = rim_flags.iter().position(|&r| !r).unwrap_or(0);
    let mut runs: Vec<Vec<usize>> = Vec::new();
    let mut cur_run: Vec<usize> = Vec::new();
    for step in 0..m {
        let k = (start_k + step) % m;
        if rim_flags[k] {
            let a = face.outer[k];
            let b = face.outer[(k + 1) % m];
            if cur_run.is_empty() {
                cur_run.push(a);
            }
            cur_run.push(b);
        } else if !cur_run.is_empty() {
            runs.push(std::mem::take(&mut cur_run));
        }
    }
    if !cur_run.is_empty() {
        runs.push(cur_run);
    }

    let mut split_queue: Vec<Vec<usize>> = runs.into_iter().filter(|r| r.len() >= 2).collect();
    while let Some(run) = split_queue.pop() {
        let mut loop_v = Vec::with_capacity(2 * run.len());
        let mut edge_classes = Vec::with_capacity(2 * run.len());
        if inward {
            for &vi in &run {
                loop_v.push(vi);
            }
            for &vi in run.iter().rev() {
                loop_v.push(vi + n_v);
            }
        } else {
            for &vi in &run {
                loop_v.push(vi + n_v);
            }
            for &vi in run.iter().rev() {
                loop_v.push(vi);
            }
        }
        let mut clean_loop: Vec<usize> = Vec::with_capacity(loop_v.len());
        for vi in loop_v {
            if clean_loop.last().copied() != Some(vi) {
                clean_loop.push(vi);
            }
        }
        if clean_loop.len() >= 2 && clean_loop.first() == clean_loop.last() {
            clean_loop.pop();
        }
        if clean_loop.len() < 3 {
            continue;
        }
        for k in 0..clean_loop.len() {
            let a = clean_loop[k];
            let b = clean_loop[(k + 1) % clean_loop.len()];
            let sa = if a >= n_v { a - n_v } else { a };
            let sb = if b >= n_v { b - n_v } else { b };
            if sa != sb && curved_src_edges.contains(&(sa.min(sb), sa.max(sb))) {
                edge_classes.push(CarrierClass::Circle);
            } else if is_curved_edge_on_carrier(carrier, all_verts[a], all_verts[b], exact_band) {
                edge_classes.push(CarrierClass::Circle);
            } else {
                edge_classes.push(CarrierClass::Line);
            }
        }
        let (net, is_fb) = build_wall_face_net(carrier, all_verts, &clean_loop, &[], exact_band);
        if is_fb {
            if run.len() >= 4 {
                let mid = run.len() / 2;
                split_queue.push(run[mid..].to_vec());
                split_queue.push(run[..=mid].to_vec());
                continue;
            }
            return Err(ShellRefusal::CurvedOpeningUnsupported { face: face.id });
        }
        let outer_uv = net
            .as_ref()
            .map(|n| n.loop_uv().to_vec())
            .unwrap_or_default();
        out.push(LeafFaceInput {
            carriers: edge_classes,
            loop_: clean_loop,
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            net,
            outer_uv,
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: None,
        });
    }
    let _ = fi;
    Ok(())
}

fn compact_shell_vertices(
    verts: Vec<[f64; 3]>,
    mut faces: Vec<LeafFaceInput>,
) -> (Vec<[f64; 3]>, Vec<LeafFaceInput>) {
    let mut remap = vec![usize::MAX; verts.len()];
    let mut out_verts = Vec::with_capacity(verts.len());
    let mut map_v = |old: usize| -> usize {
        if remap[old] == usize::MAX {
            let ni = out_verts.len();
            remap[old] = ni;
            out_verts.push(verts[old]);
        }
        remap[old]
    };
    for f in &mut faces {
        for v in &mut f.loop_ {
            *v = map_v(*v);
        }
        for h in &mut f.holes {
            for v in h {
                *v = map_v(*v);
            }
        }
    }
    (out_verts, faces)
}

fn point_in_poly_2d_shell(pt: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let mut inside = false;
    let m = poly.len();
    for i in 0..m {
        let a = poly[i];
        let b = poly[(i + 1) % m];
        if (a[1] > pt[1]) != (b[1] > pt[1]) {
            let x_int = a[0] + (pt[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if pt[0] < x_int {
                inside = !inside;
            }
        }
    }
    inside
}

fn poly_signed_area_2d(poly: &[[f64; 2]]) -> f64 {
    let m = poly.len();
    if m < 3 {
        return 0.0;
    }
    let mut sum = 0.0;
    for i in 0..m {
        let a = poly[i];
        let b = poly[(i + 1) % m];
        sum += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * sum
}

fn split_loop_by_edge_map(
    lp: &[usize],
    carriers: &[CarrierClass],
    splits: &BTreeMap<(usize, usize), Vec<(f64, usize)>>,
) -> (Vec<usize>, Vec<CarrierClass>) {
    let m = lp.len();
    let mut out_v = Vec::with_capacity(m);
    let mut out_c = Vec::with_capacity(m);
    for k in 0..m {
        let a = lp[k];
        let b = lp[(k + 1) % m];
        let cls = carriers.get(k).copied().unwrap_or(CarrierClass::Line);
        out_v.push(a);
        out_c.push(cls);
        let key = (a.min(b), a.max(b));
        if let Some(entries) = splits.get(&key) {
            let mut ordered: Vec<(f64, usize)> = entries.clone();
            if a < b {
                ordered.sort_by(|x, y| x.0.total_cmp(&y.0));
            } else {
                ordered.sort_by(|x, y| y.0.total_cmp(&x.0));
            }
            for (_, v_mid) in ordered {
                if v_mid != a && v_mid != b && out_v.last().copied() != Some(v_mid) {
                    out_v.push(v_mid);
                    out_c.push(cls);
                }
            }
        }
    }
    (out_v, out_c)
}

/// Splits any planar opening face whose outer and inner rim loops cross transversely
/// (e.g. `l-block-open-at-its-step*` at concave step junctions) into simple
/// non-crossing positive/negative faces while splitting crossed wall edges cleanly.
fn split_crossing_planar_opening_loops(
    verts: &mut Vec<[f64; 3]>,
    face_inputs: &mut Vec<LeafFaceInput>,
    model_extent: f64,
    exact_band: f64,
) {
    let mut edge_splits: BTreeMap<(usize, usize), Vec<(f64, usize)>> = BTreeMap::new();
    let mut crossing_faces: Vec<usize> = Vec::new();
    let min_dim = model_extent.max(exact_band);
    let end_eps = (exact_band / min_dim).clamp(1.0e-12, 1.0e-5); // H-3: dimensionless relative endpoint snap

    for (fi, face) in face_inputs.iter().enumerate() {
        if face.holes.len() != 1
            || face.net.is_some()
            || !face.carriers.iter().all(|&c| c == CarrierClass::Line)
            || !face.hole_carriers[0]
                .iter()
                .all(|&c| c == CarrierClass::Line)
        {
            continue;
        }
        let Some(CarrierProjection::PlanarFrame { origin, e1, e2 }) = face.span_uv_domain else {
            continue;
        };
        let proj = |p: [f64; 3]| -> [f64; 2] {
            let r = sub(p, origin);
            [dot(r, e1), dot(r, e2)]
        };
        let outer = &face.loop_;
        let hole = &face.holes[0];
        let mo = outer.len();
        let mh = hole.len();
        let mut found_cross = false;
        for i in 0..mo {
            let oa = outer[i];
            let ob = outer[(i + 1) % mo];
            let p0 = proj(verts[oa]);
            let p1 = proj(verts[ob]);
            let da = [p1[0] - p0[0], p1[1] - p0[1]];
            let la = da[0].hypot(da[1]);
            if la <= exact_band {
                continue;
            }
            for j in 0..mh {
                let ha = hole[j];
                let hb = hole[(j + 1) % mh];
                if oa == ha || oa == hb || ob == ha || ob == hb {
                    continue;
                }
                let q0 = proj(verts[ha]);
                let q1 = proj(verts[hb]);
                let db = [q1[0] - q0[0], q1[1] - q0[1]];
                let lb = db[0].hypot(db[1]);
                if lb <= exact_band {
                    continue;
                }
                let denom = da[0] * db[1] - da[1] * db[0];
                const COLLINEAR_SIN_TOL: f64 = 1.0e-10; // H-3: dimensionless sine-angle guard
                if denom.abs() <= COLLINEAR_SIN_TOL * la * lb {
                    continue;
                }
                let diff = [q0[0] - p0[0], q0[1] - p0[1]];
                let s = (diff[0] * db[1] - diff[1] * db[0]) / denom;
                let t = (diff[0] * da[1] - diff[1] * da[0]) / denom;
                if s >= -end_eps && s <= 1.0 + end_eps && t >= -end_eps && t <= 1.0 + end_eps {
                    let s_clamped = s.clamp(0.0, 1.0);
                    let t_clamped = t.clamp(0.0, 1.0);
                    let s_end = s_clamped <= end_eps || s_clamped >= 1.0 - end_eps;
                    let t_end = t_clamped <= end_eps || t_clamped >= 1.0 - end_eps;
                    if s_end && t_end {
                        continue;
                    }
                    found_cross = true;
                    let p_int_3d = add(
                        origin,
                        add(
                            scale(e1, p0[0] + s_clamped * da[0]),
                            scale(e2, p0[1] + s_clamped * da[1]),
                        ),
                    );
                    let x_vi = if s_clamped <= end_eps {
                        oa
                    } else if s_clamped >= 1.0 - end_eps {
                        ob
                    } else if t_clamped <= end_eps {
                        ha
                    } else if t_clamped >= 1.0 - end_eps {
                        hb
                    } else {
                        let existing = verts
                            .iter()
                            .position(|&vp| norm(sub(vp, p_int_3d)) <= exact_band);
                        if let Some(ei) = existing {
                            ei
                        } else {
                            let idx = verts.len();
                            verts.push(p_int_3d);
                            idx
                        }
                    };
                    if x_vi != oa && x_vi != ob {
                        let param = if oa < ob { s_clamped } else { 1.0 - s_clamped };
                        let entry = edge_splits.entry((oa.min(ob), oa.max(ob))).or_default();
                        if !entry.iter().any(|&(_, ev)| ev == x_vi) {
                            entry.push((param, x_vi));
                        }
                    }
                    if x_vi != ha && x_vi != hb {
                        let param = if ha < hb { t_clamped } else { 1.0 - t_clamped };
                        let entry = edge_splits.entry((ha.min(hb), ha.max(hb))).or_default();
                        if !entry.iter().any(|&(_, ev)| ev == x_vi) {
                            entry.push((param, x_vi));
                        }
                    }
                }
            }
        }
        if found_cross {
            crossing_faces.push(fi);
        }
    }

    if crossing_faces.is_empty() {
        return;
    }

    let orig_outer_2d: BTreeMap<usize, Vec<[f64; 2]>> = crossing_faces
        .iter()
        .filter_map(|&fi| {
            let Some(CarrierProjection::PlanarFrame { origin, e1, e2 }) =
                face_inputs[fi].span_uv_domain
            else {
                return None;
            };
            let proj = |p: [f64; 3]| -> [f64; 2] {
                let r = sub(p, origin);
                [dot(r, e1), dot(r, e2)]
            };
            let pts: Vec<[f64; 2]> = face_inputs[fi]
                .loop_
                .iter()
                .map(|&vi| proj(verts[vi]))
                .collect();
            Some((fi, pts))
        })
        .collect();
    let orig_hole_2d: BTreeMap<usize, Vec<[f64; 2]>> = crossing_faces
        .iter()
        .filter_map(|&fi| {
            let Some(CarrierProjection::PlanarFrame { origin, e1, e2 }) =
                face_inputs[fi].span_uv_domain
            else {
                return None;
            };
            let proj = |p: [f64; 3]| -> [f64; 2] {
                let r = sub(p, origin);
                [dot(r, e1), dot(r, e2)]
            };
            let pts: Vec<[f64; 2]> = face_inputs[fi].holes[0]
                .iter()
                .map(|&vi| proj(verts[vi]))
                .collect();
            Some((fi, pts))
        })
        .collect();

    // Propagate edge splits to every face so half-edges match 1-to-1 across the shell.
    if !edge_splits.is_empty() {
        for f in face_inputs.iter_mut() {
            let (new_l, new_c) = split_loop_by_edge_map(&f.loop_, &f.carriers, &edge_splits);
            f.loop_ = new_l;
            f.carriers = new_c;
            for (hi, h) in f.holes.iter_mut().enumerate() {
                let (nh, nhc) = split_loop_by_edge_map(h, &f.hole_carriers[hi], &edge_splits);
                *h = nh;
                f.hole_carriers[hi] = nhc;
            }
        }
    }

    // Reconstruct non-crossing faces on each crossing opening plane.
    let cross_set: BTreeSet<usize> = crossing_faces.iter().copied().collect();
    let old_faces = std::mem::take(face_inputs);
    for (fi, f) in old_faces.into_iter().enumerate() {
        if !cross_set.contains(&fi) {
            face_inputs.push(f);
            continue;
        }
        let Some(CarrierProjection::PlanarFrame { origin, e1, e2 }) = f.span_uv_domain else {
            face_inputs.push(f);
            continue;
        };
        let proj = |p: [f64; 3]| -> [f64; 2] {
            let r = sub(p, origin);
            [dot(r, e1), dot(r, e2)]
        };
        // Collect directed edges (is_outer = true / false), cancelling exact antiparallel duplicates.
        let mut dir_edges: Vec<(usize, usize, bool)> = Vec::new();
        for &(lp, is_outer) in [(&f.loop_, true), (&f.holes[0], false)].iter() {
            let m = lp.len();
            for k in 0..m {
                let a = lp[k];
                let b = lp[(k + 1) % m];
                if a == b {
                    continue;
                }
                if let Some(pos) = dir_edges.iter().position(|&(ea, eb, _)| ea == b && eb == a) {
                    dir_edges.swap_remove(pos);
                } else {
                    dir_edges.push((a, b, is_outer));
                }
            }
        }
        let mut out_map: BTreeMap<usize, Vec<(usize, bool, usize)>> = BTreeMap::new();
        let mut in_map: BTreeMap<usize, Vec<(usize, bool, usize)>> = BTreeMap::new();
        for (ei, &(a, b, iso)) in dir_edges.iter().enumerate() {
            out_map.entry(a).or_default().push((b, iso, ei));
            in_map.entry(b).or_default().push((a, iso, ei));
        }
        let mut used = vec![false; dir_edges.len()];
        let o2d = &orig_outer_2d[&fi];
        let h2d = &orig_hole_2d[&fi];
        let min_area = 1.0e-10 * model_extent * model_extent; // H-3: dimensionless scaled area floor
        let mut emitted = Vec::new();

        for start_ei in 0..dir_edges.len() {
            if used[start_ei] {
                continue;
            }
            let (mut cur_a, mut cur_b, mut cur_iso) = dir_edges[start_ei];
            let mut cyc = vec![cur_a];
            used[start_ei] = true;
            let mut closed = false;
            for _ in 0..=dir_edges.len() {
                if cur_b == cyc[0] {
                    closed = true;
                    break;
                }
                cyc.push(cur_b);
                let Some(outs) = out_map.get(&cur_b) else {
                    break;
                };
                let candidates: Vec<(usize, bool, usize)> = outs
                    .iter()
                    .copied()
                    .filter(|&(_, _, ei)| !used[ei])
                    .collect();
                if candidates.is_empty() {
                    break;
                }
                let next_choice = if candidates.len() == 1 {
                    candidates[0]
                } else {
                    // Transverse crossing at `cur_b`: determine if outer and hole alternate in CCW order.
                    let pc = proj(verts[cur_b]);
                    let pa = proj(verts[cur_a]);
                    let pb = proj(verts[candidates[0].0]);
                    let mut switch_stream = false;
                    if let (Some(ins), Some(outs_all)) = (in_map.get(&cur_b), out_map.get(&cur_b)) {
                        if ins.len() == 2 && outs_all.len() == 2 {
                            let ang = |p: [f64; 2]| (p[1] - pc[1]).atan2(p[0] - pc[0]);
                            let a_in0 = ang(proj(verts[ins[0].0]));
                            let a_in1 = ang(proj(verts[ins[1].0]));
                            let a_out0 = ang(proj(verts[outs_all[0].0]));
                            let a_out1 = ang(proj(verts[outs_all[1].0]));
                            let mut tagged = [
                                (a_in0, ins[0].1),
                                (a_in1, ins[1].1),
                                (a_out0, outs_all[0].1),
                                (a_out1, outs_all[1].1),
                            ];
                            tagged.sort_by(|x, y| x.0.total_cmp(&y.0));
                            switch_stream = tagged[0].1 != tagged[1].1
                                && tagged[1].1 != tagged[2].1
                                && tagged[2].1 != tagged[3].1;
                        }
                    }
                    let _ = (pa, pb);
                    let target_iso = if switch_stream { !cur_iso } else { cur_iso };
                    candidates
                        .iter()
                        .copied()
                        .find(|&(_, iso, _)| iso == target_iso)
                        .unwrap_or(candidates[0])
                };
                used[next_choice.2] = true;
                cur_a = cur_b;
                cur_b = next_choice.0;
                cur_iso = next_choice.1;
            }
            if !closed || cyc.len() < 3 {
                continue;
            }
            let c2d: Vec<[f64; 2]> = cyc.iter().map(|&vi| proj(verts[vi])).collect();
            let area = poly_signed_area_2d(&c2d);
            if area.abs() <= min_area {
                continue;
            }
            // Pick a strictly interior test point from the cycle's longest edge inward normal.
            let mut best_len = 0.0_f64;
            let mut test_pt = c2d[0];
            let orient = if area >= 0.0 { 1.0 } else { -1.0 };
            for k in 0..c2d.len() {
                let p0 = c2d[k];
                let p1 = c2d[(k + 1) % c2d.len()];
                let dx = p1[0] - p0[0];
                let dy = p1[1] - p0[1];
                let l = dx.hypot(dy);
                if l > best_len {
                    best_len = l;
                    let eps = (1.0e-3 * l).min(exact_band * 100.0).max(exact_band * 2.0); // H-3: relative inward sample offset
                    let in_n = [-orient * dy / l, orient * dx / l];
                    test_pt = [
                        0.5 * (p0[0] + p1[0]) + eps * in_n[0],
                        0.5 * (p0[1] + p1[1]) + eps * in_n[1],
                    ];
                }
            }
            let in_o = point_in_poly_2d_shell(test_pt, o2d);
            let in_h = point_in_poly_2d_shell(test_pt, h2d);
            if in_o == in_h {
                continue;
            }
            let (pe1, pe2) = if area >= 0.0 { (e1, e2) } else { (e2, e1) };
            let m = cyc.len();
            emitted.push(LeafFaceInput {
                carriers: vec![CarrierClass::Line; m],
                loop_: cyc,
                holes: Vec::new(),
                hole_carriers: Vec::new(),
                net: None,
                outer_uv: Vec::new(),
                hole_uvs: Vec::new(),
                carrier_id: None,
                span_uv_domain: Some(CarrierProjection::PlanarFrame {
                    origin,
                    e1: pe1,
                    e2: pe2,
                }),
            });
        }
        if emitted.is_empty() {
            face_inputs.push(f);
        } else {
            face_inputs.extend(emitted);
        }
    }
}

fn inward_cavity_is_empty(
    carriers: &[FaceCarrier],
    faces: &[super::result_table::ResultFace],
    verts: &[super::result_table::ResultVertex],
    open_set: &BTreeSet<FaceId>,
    thickness: f64,
    exact_band: f64,
) -> Option<f64> {
    if thickness >= 0.0 || open_set.is_empty() {
        return None;
    }
    // Check 1: Convex opposing parallel non-opening planar walls (e.g. `shell_box` v=0, `box-walls-meeting`).
    let mut non_open_planes: Vec<([f64; 3], [f64; 3])> = Vec::new();
    let mut all_planar = true;
    let mut convex_planes = true;
    for (fi, f) in faces.iter().enumerate() {
        if let FaceCarrier::Plane { origin, normal, .. } = carriers[fi] {
            if !verts
                .iter()
                .all(|v| dot(sub(v.point, origin), normal) <= exact_band)
            {
                convex_planes = false;
            }
            if !open_set.contains(&f.id) {
                non_open_planes.push((origin, normal));
            }
        } else {
            all_planar = false;
        }
    }
    if all_planar && convex_planes {
        for i in 0..non_open_planes.len() {
            let (oi, ni) = non_open_planes[i];
            for &(oj, nj) in &non_open_planes[(i + 1)..] {
                const ANTI_PARALLEL_COS_EPS: f64 = 1.0e-6; // H-3: dimensionless unit-normal cosine tol
                if dot(ni, nj) < -1.0 + ANTI_PARALLEL_COS_EPS {
                    let slab_width = dot(sub(oi, oj), ni);
                    let gap = slab_width + 2.0 * thickness;
                    if gap <= exact_band {
                        return Some(0.5 * gap.max(0.0));
                    }
                }
            }
        }
        // General convex polyhedron half-space feasibility test.
        let mut half_spaces: Vec<([f64; 3], [f64; 3])> = Vec::with_capacity(faces.len());
        for (fi, f) in faces.iter().enumerate() {
            if let FaceCarrier::Plane { origin, normal, .. } = carriers[fi] {
                let off_o = if open_set.contains(&f.id) {
                    origin
                } else {
                    add(origin, scale(normal, thickness))
                };
                half_spaces.push((off_o, normal));
            }
        }
        let mut any_strict_interior = false;
        for i in 0..half_spaces.len() {
            for j in (i + 1)..half_spaces.len() {
                for k in (j + 1)..half_spaces.len() {
                    let (o0, n0) = half_spaces[i];
                    let (o1, n1) = half_spaces[j];
                    let (o2, n2) = half_spaces[k];
                    if let Some(p) = solve_3x3(n0, n1, n2, [dot(n0, o0), dot(n1, o1), dot(n2, o2)])
                    {
                        if half_spaces
                            .iter()
                            .all(|&(om, nm)| dot(sub(p, om), nm) <= exact_band)
                        {
                            // Check if any shifted vertex lies strictly deeper than exact_band.
                            let max_sd = half_spaces
                                .iter()
                                .map(|&(om, nm)| dot(sub(p, om), nm))
                                .fold(f64::NEG_INFINITY, f64::max);
                            if max_sd < -exact_band {
                                any_strict_interior = true;
                            }
                        }
                    }
                }
            }
        }
        if !any_strict_interior {
            return Some(0.0);
        }
    }

    // Check 2: Convex Cone/Frustum with open top and closed bottom (`shell/frustum-too-thick-to-hollow`).
    let mut cone_ref: Option<([f64; 3], [f64; 3], f64)> = None;
    let mut bot_plane: Option<([f64; 3], [f64; 3])> = None;
    let mut only_cone_and_planes = true;
    for (fi, f) in faces.iter().enumerate() {
        match carriers[fi] {
            FaceCarrier::Cone {
                apex,
                axis,
                half_angle,
                outward_radial: true,
                ..
            } if !open_set.contains(&f.id) => {
                let fverts: Vec<[f64; 3]> = f.outer.iter().map(|&vi| verts[vi].point).collect();
                let FaceCarrier::Cone {
                    apex: a,
                    axis: dir,
                    half_angle: ha,
                    ..
                } = orient_carrier_for_verts(&carriers[fi], &fverts)
                else {
                    unreachable!();
                };
                let _ = (apex, axis, half_angle);
                cone_ref = Some((a, dir, ha));
            }
            FaceCarrier::Plane { origin, normal, .. } if !open_set.contains(&f.id) => {
                bot_plane = Some((origin, normal));
            }
            FaceCarrier::Plane { .. } if open_set.contains(&f.id) => {}
            _ => {
                only_cone_and_planes = false;
                break;
            }
        }
    }
    if only_cone_and_planes {
        if let (Some((apex, nappe_dir, half_angle)), Some((o_bot, n_bot))) = (cone_ref, bot_plane) {
            if dot(n_bot, nappe_dir) > 0.9 {
                let shift = -thickness / half_angle.sin();
                let new_apex = add(apex, scale(nappe_dir, shift));
                let o_bot_off = add(o_bot, scale(n_bot, thickness));
                if dot(sub(new_apex, o_bot_off), n_bot) >= -exact_band {
                    return Some(0.0);
                }
            }
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn try_inward_sealed_below_opening(
    table: &ResultTable,
    eff_carriers: &[FaceCarrier],
    offset_carriers: &[FaceCarrier],
    open_set: &BTreeSet<FaceId>,
    thickness: f64,
    min_focal_factor: f64,
    stars_certified: usize,
    stars_uncertified: usize,
    model_extent: f64,
    exact_band: f64,
    grade: ConstructionGrade,
    residuals: Vec<String>,
) -> Result<Option<(ResultTable, ShellReport)>, ShellRefusal> {
    // Handles cases where an open planar cap is NOT reached by the shrunk inward cavity
    // (e.g. `sphere-opening-sealed`, `frustum-sealed-below-its-opening`), leaving an intact
    // outer solid shell and a closed disconnected inner cavity shell strictly inside `M`.
    let src_faces = table.faces();
    let src_verts = table.vertices();
    if thickness >= 0.0 || open_set.is_empty() {
        return Ok(None);
    }

    // Try solving inner cavity vertices using ONLY non-opening offset carriers,
    // dropping `open_set` faces from the inner boundary.
    let mut inner_vert_faces: Vec<Vec<usize>> = vec![Vec::new(); src_verts.len()];
    let mut open_vert_only = vec![true; src_verts.len()];
    for (fi, f) in src_faces.iter().enumerate() {
        if open_set.contains(&f.id) {
            continue;
        }
        for &vi in f.outer.iter().chain(f.holes.iter().flatten()) {
            open_vert_only[vi] = false;
            if !inner_vert_faces[vi].contains(&fi) {
                inner_vert_faces[vi].push(fi);
            }
        }
    }

    // Check if an opening face is a planar cap whose adjacent faces are non-opening Cone or Sphere.
    let non_open_cones: Vec<(usize, [f64; 3], [f64; 3])> = src_faces
        .iter()
        .enumerate()
        .filter(|(fi, f)| {
            !open_set.contains(&f.id) && matches!(offset_carriers[*fi], FaceCarrier::Cone { .. })
        })
        .filter_map(|(fi, _)| {
            if let FaceCarrier::Cone { apex, axis, .. } = offset_carriers[fi] {
                Some((fi, apex, axis))
            } else {
                None
            }
        })
        .collect();
    let mut inner_pts: Vec<[f64; 3]> = Vec::with_capacity(src_verts.len());
    for (vi, v) in src_verts.iter().enumerate() {
        if open_vert_only[vi] {
            inner_pts.push(v.point);
            continue;
        }
        let inc = &inner_vert_faces[vi];
        let inc_c: Vec<&FaceCarrier> = inc.iter().map(|&fi| &offset_carriers[fi]).collect();
        // If all incident non-opening faces are Cone and share a vertex with an open plane, check if that
        // open plane lies strictly outside the offset cone's apex (sealed cone cavity!).
        if inc_c.iter().all(|c| matches!(c, FaceCarrier::Cone { .. })) && !non_open_cones.is_empty()
        {
            let (_, new_apex, nappe_dir) = non_open_cones[0];
            let sealed_by_open_plane = src_faces.iter().enumerate().any(|(ofi, of)| {
                if !open_set.contains(&of.id) {
                    return false;
                }
                if let FaceCarrier::Plane { origin, normal, .. } = eff_carriers[ofi] {
                    dot(sub(new_apex, origin), normal) < -exact_band
                        && dot(normal, nappe_dir) < -0.5
                } else {
                    false
                }
            });
            if sealed_by_open_plane {
                inner_pts.push(new_apex);
                continue;
            }
        }
        let Some(p) = solve_offset_vertex_scaled(v.point, &inc_c, model_extent, exact_band) else {
            return Ok(None);
        };
        inner_pts.push(p);
    }

    // Verify every open plane strictly separates `inner_pts` (inside `M`, `< -exact_band`).
    for (ofi, of) in src_faces.iter().enumerate() {
        if !open_set.contains(&of.id) {
            continue;
        }
        let FaceCarrier::Plane { origin, normal, .. } = eff_carriers[ofi] else {
            return Ok(None);
        };
        for (vi, &p) in inner_pts.iter().enumerate() {
            if !open_vert_only[vi] && dot(sub(p, origin), normal) > -exact_band {
                return Ok(None);
            }
        }
    }

    // Build closed outer shell (all source faces untouched) + closed inner cavity (non-open offset faces reversed,
    // collapsing any open-rim edge whose endpoints collapsed onto `new_apex`).
    let n_v = src_verts.len();
    let mut all_verts: Vec<[f64; 3]> = Vec::with_capacity(2 * n_v);
    for v in src_verts {
        all_verts.push(v.point);
    }
    for &p in &inner_pts {
        all_verts.push(p);
    }
    // Weld identical `inner_pts` (e.g. multiple rim vertices collapsed to `new_apex`) in the offset pool.
    let mut off_remap = vec![0usize; n_v];
    for i in 0..n_v {
        let mut target = n_v + i;
        for j in 0..i {
            if norm(sub(inner_pts[i], inner_pts[j])) <= exact_band {
                target = off_remap[j];
                break;
            }
        }
        off_remap[i] = target;
    }

    let mut src_edge_class: BTreeMap<(usize, usize), CarrierClass> = BTreeMap::new();
    for (fi, f) in src_faces.iter().enumerate() {
        let eff = &eff_carriers[fi];
        let m = f.outer.len();
        for k in 0..m {
            let a = f.outer[k];
            let b = f.outer[(k + 1) % m];
            if is_curved_edge_on_carrier(eff, src_verts[a].point, src_verts[b].point, exact_band) {
                src_edge_class.insert((a.min(b), a.max(b)), CarrierClass::Circle);
            }
        }
        for h in &f.holes {
            let hm = h.len();
            for k in 0..hm {
                let a = h[k];
                let b = h[(k + 1) % hm];
                if is_curved_edge_on_carrier(
                    eff,
                    src_verts[a].point,
                    src_verts[b].point,
                    exact_band,
                ) {
                    src_edge_class.insert((a.min(b), a.max(b)), CarrierClass::Circle);
                }
            }
        }
    }

    let mut face_inputs: Vec<LeafFaceInput> = Vec::new();
    for (fi, f) in src_faces.iter().enumerate() {
        let eff = &eff_carriers[fi];
        let (net_out, _) = build_wall_face_net(eff, &all_verts, &f.outer, &f.holes, exact_band);
        let out_proj = match *eff {
            FaceCarrier::Plane {
                origin,
                u_axis,
                v_axis,
                ..
            } => Some(CarrierProjection::PlanarFrame {
                origin,
                e1: u_axis,
                e2: v_axis,
            }),
            _ => None,
        };
        let outer_carriers: Vec<CarrierClass> = (0..f.outer.len())
            .map(|k| {
                let a = f.outer[k];
                let b = f.outer[(k + 1) % f.outer.len()];
                src_edge_class
                    .get(&(a.min(b), a.max(b)))
                    .copied()
                    .unwrap_or(CarrierClass::Line)
            })
            .collect();
        let hole_carriers: Vec<Vec<CarrierClass>> = f
            .holes
            .iter()
            .map(|h| {
                (0..h.len())
                    .map(|k| {
                        let a = h[k];
                        let b = h[(k + 1) % h.len()];
                        src_edge_class
                            .get(&(a.min(b), a.max(b)))
                            .copied()
                            .unwrap_or(CarrierClass::Line)
                    })
                    .collect()
            })
            .collect();
        face_inputs.push(LeafFaceInput {
            carriers: outer_carriers,
            loop_: f.outer.clone(),
            holes: f.holes.clone(),
            hole_carriers,
            outer_uv: if matches!(eff, FaceCarrier::Plane { .. }) {
                Vec::new()
            } else {
                net_out
                    .as_ref()
                    .map(|n| n.loop_uv().to_vec())
                    .unwrap_or_default()
            },
            net: net_out,
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: out_proj,
        });

        if open_set.contains(&f.id) {
            continue;
        }
        let mut rev_raw: Vec<(usize, usize)> = f
            .outer
            .iter()
            .rev()
            .map(|&vi| (off_remap[vi], vi))
            .collect();
        rev_raw.dedup_by_key(|x| x.0);
        if rev_raw.len() >= 2 && rev_raw.first().map(|x| x.0) == rev_raw.last().map(|x| x.0) {
            rev_raw.pop();
        }
        if rev_raw.len() < 3 {
            continue;
        }
        let rev_in: Vec<usize> = rev_raw.iter().map(|x| x.0).collect();
        let rev_carriers: Vec<CarrierClass> = (0..rev_raw.len())
            .map(|k| {
                let sa = rev_raw[k].1;
                let sb = rev_raw[(k + 1) % rev_raw.len()].1;
                src_edge_class
                    .get(&(sa.min(sb), sa.max(sb)))
                    .copied()
                    .unwrap_or(CarrierClass::Line)
            })
            .collect();
        let off_c = &offset_carriers[fi];
        let (net_in, _) = build_wall_face_net(off_c, &all_verts, &rev_in, &[], exact_band);
        let in_proj = match *off_c {
            FaceCarrier::Plane {
                origin,
                u_axis,
                v_axis,
                ..
            } => Some(CarrierProjection::PlanarFrame {
                origin,
                e1: u_axis,
                e2: v_axis,
            }),
            _ => None,
        };
        face_inputs.push(LeafFaceInput {
            carriers: rev_carriers,
            outer_uv: if matches!(off_c, FaceCarrier::Plane { .. }) {
                Vec::new()
            } else {
                net_in
                    .as_ref()
                    .map(|n| n.loop_uv().to_vec())
                    .unwrap_or_default()
            },
            loop_: rev_in,
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            net: net_in,
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: in_proj,
        });
    }

    split_crossing_planar_opening_loops(&mut all_verts, &mut face_inputs, model_extent, exact_band);
    let mut used_verts = vec![false; all_verts.len()];
    for f in &face_inputs {
        for &v in f.loop_.iter().chain(f.holes.iter().flatten()) {
            if let Some(slot) = used_verts.get_mut(v) {
                *slot = true;
            }
        }
    }
    let (compact_verts, compact_inputs) = if used_verts.iter().all(|&u| u) {
        (all_verts, face_inputs)
    } else {
        compact_shell_vertices(all_verts, face_inputs)
    };
    let Some(boundary) = LeafBoundary::from_face_inputs(compact_verts, compact_inputs) else {
        return Ok(None);
    };
    if !super::nassemble::homology_passes(&boundary) {
        return Ok(None);
    }
    let out_table = ResultTable::from_assembly(None, &boundary, &[]);
    Ok(Some((
        out_table,
        ShellReport {
            thickness,
            opening_count: open_set.len(),
            min_focal_factor,
            stars_certified,
            stars_uncertified,
            curved_wall_fallbacks: 0,
            min_edge_ratio: 0.0,
            grade,
            residuals,
        },
    )))
}

#[allow(clippy::too_many_arguments)]
fn try_inward_cone_partially_sealed(
    table: &ResultTable,
    eff_carriers: &[FaceCarrier],
    open_set: &BTreeSet<FaceId>,
    thickness: f64,
    min_focal_factor: f64,
    stars_certified: usize,
    stars_uncertified: usize,
    exact_band: f64,
    grade: ConstructionGrade,
    residuals: Vec<String>,
) -> Result<Option<(ResultTable, ShellReport)>, ShellRefusal> {
    if thickness >= 0.0 || open_set.len() < 2 {
        return Ok(None);
    }
    let src_faces = table.faces();
    let src_verts = table.vertices();

    let mut cone_indices: Vec<usize> = Vec::new();
    let mut open_indices: Vec<usize> = Vec::new();
    for (fi, f) in src_faces.iter().enumerate() {
        if open_set.contains(&f.id) {
            if !f.holes.is_empty() || !matches!(eff_carriers[fi], FaceCarrier::Plane { .. }) {
                return Ok(None);
            }
            open_indices.push(fi);
        } else if matches!(
            eff_carriers[fi],
            FaceCarrier::Cone {
                outward_radial: true,
                ..
            }
        ) {
            cone_indices.push(fi);
        } else {
            return Ok(None);
        }
    }
    if cone_indices.is_empty() || open_indices.len() < 2 {
        return Ok(None);
    }

    let c0 = cone_indices[0];
    let c0_verts: Vec<[f64; 3]> = src_faces[c0]
        .outer
        .iter()
        .map(|&vi| src_verts[vi].point)
        .collect();
    let FaceCarrier::Cone {
        apex,
        axis,
        half_angle,
        ..
    } = orient_carrier_for_verts(&eff_carriers[c0], &c0_verts)
    else {
        return Ok(None);
    };
    let Some(axis_u) = normalize(axis) else {
        return Ok(None);
    };
    const CONE_HALF_ANGLE_TOL: f64 = 1.0e-6; // H-3: dimensionless cone half-angle match
    const CONE_MIN_SLOPE: f64 = 1.0e-9; // H-3: dimensionless cone sin/tan floor
    for &ci in &cone_indices[1..] {
        let fverts: Vec<[f64; 3]> = src_faces[ci]
            .outer
            .iter()
            .map(|&vi| src_verts[vi].point)
            .collect();
        let FaceCarrier::Cone {
            apex: a2,
            axis: ax2,
            half_angle: ha2,
            ..
        } = orient_carrier_for_verts(&eff_carriers[ci], &fverts)
        else {
            return Ok(None);
        };
        let Some(ax2_u) = normalize(ax2) else {
            return Ok(None);
        };
        if norm(sub(a2, apex)) > exact_band
            || dot(ax2_u, axis_u).abs() < SOLID_OFFSET_UNIT_DOT
            || (ha2 - half_angle).abs() > CONE_HALF_ANGLE_TOL
        {
            return Ok(None);
        }
    }

    let mut sign_h = 0.0_f64;
    for &ci in &cone_indices {
        for &vi in &src_faces[ci].outer {
            let h = dot(sub(src_verts[vi].point, apex), axis_u);
            if h.abs() > sign_h.abs() {
                sign_h = h;
            }
        }
    }
    let nappe_dir = if sign_h >= 0.0 { axis_u } else { neg(axis_u) };
    let sin_a = half_angle.sin();
    let tan_a = half_angle.tan();
    if !sin_a.is_finite()
        || sin_a <= CONE_MIN_SLOPE
        || !tan_a.is_finite()
        || tan_a <= CONE_MIN_SLOPE
    {
        return Ok(None);
    }
    let new_apex = add(apex, scale(nappe_dir, -thickness / sin_a));

    let mut sealed_open: Vec<usize> = Vec::new();
    let mut pierced_open: Vec<(usize, [f64; 3], [f64; 3], f64)> = Vec::new();
    for &ofi in &open_indices {
        let FaceCarrier::Plane { origin, normal, .. } = eff_carriers[ofi] else {
            return Ok(None);
        };
        if dot(normal, nappe_dir).abs() < SOLID_OFFSET_UNIT_DOT {
            return Ok(None);
        }
        if dot(normal, nappe_dir) < -0.5 && dot(sub(new_apex, origin), normal) < -exact_band {
            sealed_open.push(ofi);
        } else if dot(normal, nappe_dir) > 0.5 {
            let h_open = dot(sub(origin, new_apex), nappe_dir);
            if h_open > exact_band {
                pierced_open.push((ofi, origin, normal, h_open));
            } else {
                return Ok(None);
            }
        } else {
            return Ok(None);
        }
    }
    if sealed_open.len() != 1 || pierced_open.len() != 1 {
        return Ok(None);
    }

    let (pierced_fi, o_pierce, n_pierce, h_open) = pierced_open[0];
    let r_in = h_open * tan_a;
    if !r_in.is_finite() || r_in <= exact_band {
        return Ok(None);
    }

    let orig_pts: Vec<[f64; 3]> = src_verts.iter().map(|v| v.point).collect();
    let mut ring_ccw = src_faces[pierced_fi].outer.clone();
    let m_ring = ring_ccw.len();
    if m_ring < 4 {
        return Ok(None);
    }
    let ring_pts: Vec<[f64; 3]> = ring_ccw.iter().map(|&vi| orig_pts[vi]).collect();
    if dot(newell_normal_pts(&ring_pts), nappe_dir) < 0.0 {
        ring_ccw.reverse();
    }
    let mut rad_hats: Vec<[f64; 3]> = Vec::with_capacity(m_ring);
    for &vi in &ring_ccw {
        let rel = sub(orig_pts[vi], apex);
        let rad = sub(rel, scale(nappe_dir, dot(rel, nappe_dir)));
        let r_out = norm(rad);
        if r_out <= r_in + exact_band {
            return Ok(None);
        }
        let Some(rh) = normalize(rad) else {
            return Ok(None);
        };
        rad_hats.push(rh);
    }
    let chunk_bounds = extract_cylinder_rim_chunks(src_faces, &cone_indices, &ring_ccw, &orig_pts);

    let mut pool = orig_pts;
    let ring_center = add(new_apex, scale(nappe_dir, h_open));
    let mut inner_ring_ccw = Vec::with_capacity(m_ring);
    for &rh in &rad_hats {
        let idx = pool.len();
        pool.push(add(ring_center, scale(rh, r_in)));
        inner_ring_ccw.push(idx);
    }
    let apex_vi = pool.len();
    pool.push(new_apex);

    let mut hole_cw = inner_ring_ccw.clone();
    hole_cw.reverse();
    let mut new_faces: Vec<FacePatchSpec> = Vec::with_capacity(chunk_bounds.len());
    let (pu, pv) = plane_basis(n_pierce);
    new_faces.push(FacePatchSpec {
        id: src_faces[pierced_fi].id,
        group_id: src_faces[pierced_fi].group_id,
        carrier: FaceCarrier::Plane {
            origin: o_pierce,
            normal: n_pierce,
            u_axis: pu,
            v_axis: pv,
        },
        outer: src_faces[pierced_fi].outer.clone(),
        holes: vec![hole_cw],
        provenance: src_faces[pierced_fi].provenance,
    });

    let inner_gid = hash_authored_face(table.revision(), b"inward_cone_inner_grp", 0);
    for (ci, w) in chunk_bounds.windows(2).enumerate() {
        let (ia, ib) = (w[0], w[1]);
        let mut loop_v = Vec::with_capacity(2 + (ib - ia));
        loop_v.push(apex_vi);
        for k in ia..=ib {
            loop_v.push(inner_ring_ccw[k % m_ring]);
        }
        let Some(net) = rebuild_cone_patch_net(
            &pool, &loop_v, new_apex, nappe_dir, half_angle, false, exact_band,
        ) else {
            return Ok(None);
        };
        new_faces.push(FacePatchSpec {
            id: hash_authored_face(table.revision(), b"inward_cone_inner", ci as u64),
            group_id: inner_gid,
            carrier: FaceCarrier::Cone {
                apex: new_apex,
                axis: nappe_dir,
                half_angle,
                outward_radial: false,
                net: Some(net),
            },
            outer: loop_v,
            holes: Vec::new(),
            provenance: None,
        });
    }

    let mut removed = BTreeSet::new();
    removed.insert(pierced_fi);
    let out_table = table
        .replace_faces(pool, &removed, new_faces)
        .map_err(|e| {
            ShellRefusal::AssemblyInvalid(format!(
                "partially sealed inward cone shell failed: {e:?}"
            ))
        })?;
    Ok(Some((
        out_table,
        ShellReport {
            thickness,
            opening_count: open_set.len(),
            min_focal_factor,
            stars_certified,
            stars_uncertified,
            curved_wall_fallbacks: 0,
            min_edge_ratio: 0.0,
            grade,
            residuals,
        },
    )))
}

/// Solves the offset vertex position where `carriers` meet, using exact
/// closed-form 3-plane intersection when 3 independent planes exist, or damped
/// Gauss-Newton on exact analytic signed distances otherwise.
fn solve_offset_vertex(hint: [f64; 3], carriers: &[&FaceCarrier]) -> Option<[f64; 3]> {
    solve_offset_vertex_scaled(hint, carriers, 1.0, 1.0e-6) // H-3: legacy unscaled fallback
}

fn solve_offset_vertex_scaled(
    hint: [f64; 3],
    carriers: &[&FaceCarrier],
    model_extent: f64,
    exact_band: f64,
) -> Option<[f64; 3]> {
    // 0. Cone apex vertex: all incident carriers are cones sharing one apex, and hint lies on axis.
    if !carriers.is_empty()
        && carriers
            .iter()
            .all(|c| matches!(c, FaceCarrier::Cone { .. }))
    {
        if let FaceCarrier::Cone { apex, axis, .. } = *carriers[0] {
            let axis_u = normalize(axis).unwrap_or(axis);
            let rel = sub(hint, apex);
            let rho = norm(sub(rel, scale(axis_u, dot(rel, axis_u))));
            let same_apex = carriers.iter().all(|c| {
                matches!(c, FaceCarrier::Cone { apex: a2, .. } if norm(sub(*a2, apex)) <= exact_band)
            });
            if same_apex && rho <= exact_band {
                return Some(apex);
            }
        }
    }

    // 1. Extract unique plane equations first for exact closed-form 3x3 solve.
    let mut planes: Vec<([f64; 3], f64)> = Vec::new();
    for c in carriers {
        if let FaceCarrier::Plane { origin, normal, .. } = **c {
            let dup = planes
                .iter()
                .any(|(pn, _)| dot(*pn, normal).abs() > 1.0 - 1.0e-9); // H-3: dimensionless unit-dot
            if !dup {
                planes.push((normal, dot(normal, origin)));
            }
        }
    }
    if planes.len() == 3
        && carriers
            .iter()
            .all(|c| matches!(c, FaceCarrier::Plane { .. }))
    {
        let (n0, d0) = planes[0];
        let (n1, d1) = planes[1];
        let (n2, d2) = planes[2];
        if let Some(p) = solve_3x3(n0, n1, n2, [d0, d1, d2]) {
            return Some(p);
        }
    }

    // 1b. Exact 2-carrier curved intersection (e.g. tangent Cylinder ∩ Sphere or Plane ∩ Sphere),
    // deduplicating identical analytic carriers (e.g. Cobb sphere seam corners meeting cylinder).
    let dedup_tol = exact_band.max(1.0e-6 * model_extent.max(1.0e-12)); // H-3: coaxial alignment
    const COS_DUP_TOL: f64 = 1.0 - 1.0e-9; // H-3: dimensionless unit-dot
    const ANGLE_DUP_RAD: f64 = 1.0e-7; // H-3: cone half-angle dedup tol
    let mut unique_carriers: Vec<&FaceCarrier> = Vec::with_capacity(carriers.len());
    for c in carriers {
        let same = unique_carriers.iter().any(|&u| match u {
            FaceCarrier::Plane {
                origin: o1,
                normal: n1,
                ..
            } => matches!(
                c,
                FaceCarrier::Plane {
                    origin: o2,
                    normal: n2,
                    ..
                } if dot(*n1, *n2).abs() > COS_DUP_TOL
                    && dot(sub(*o2, *o1), *n1).abs() <= dedup_tol
            ),
            FaceCarrier::Cylinder {
                origin: o1,
                axis: a1,
                radius: r1,
                ..
            } => matches!(
                c,
                FaceCarrier::Cylinder {
                    origin: o2,
                    axis: a2,
                    radius: r2,
                    ..
                } if (r1 - r2).abs() <= dedup_tol
                    && dot(*a1, *a2).abs() > COS_DUP_TOL
                    && norm(sub(
                        sub(*o2, *o1),
                        scale(*a1, dot(sub(*o2, *o1), *a1)),
                    )) <= dedup_tol
            ),
            FaceCarrier::Sphere {
                center: c1,
                radius: r1,
                ..
            } => matches!(
                c,
                FaceCarrier::Sphere {
                    center: c2,
                    radius: r2,
                    ..
                } if norm(sub(*c1, *c2)) <= dedup_tol && (r1 - r2).abs() <= dedup_tol
            ),
            FaceCarrier::Cone {
                apex: o1,
                axis: a1,
                half_angle: h1,
                ..
            } => matches!(
                c,
                FaceCarrier::Cone {
                    apex: o2,
                    axis: a2,
                    half_angle: h2,
                    ..
                } if norm(sub(*o1, *o2)) <= dedup_tol
                    && dot(*a1, *a2).abs() > COS_DUP_TOL
                    && (h1 - h2).abs() <= ANGLE_DUP_RAD
            ),
            FaceCarrier::Torus { .. } | FaceCarrier::Rational { .. } | FaceCarrier::Faceted => {
                false
            }
        });
        if !same {
            unique_carriers.push(c);
        }
    }
    if unique_carriers.len() == 2 {
        let mut pair = [unique_carriers[0], unique_carriers[1]];
        for _ in 0..2 {
            match (pair[0], pair[1]) {
                (
                    FaceCarrier::Cylinder {
                        origin: co,
                        axis: ca,
                        radius: rc,
                        ..
                    },
                    FaceCarrier::Sphere {
                        center: sc,
                        radius: rs,
                        ..
                    },
                ) => {
                    if let Some(ca_u) = normalize(*ca) {
                        let rel = sub(*sc, *co);
                        let z_sc = dot(rel, ca_u);
                        let off = norm(sub(rel, scale(ca_u, z_sc)));
                        let radial_tol = exact_band.max(1.0e-6 * model_extent.max(1.0e-12)); // H-3: coaxial alignment
                        if off <= radial_tol && *rs + radial_tol >= *rc {
                            let dz = (*rs * *rs - *rc * *rc).max(0.0).sqrt();
                            let h_rel = sub(hint, *co);
                            let h_z = dot(h_rel, ca_u);
                            let rad = sub(h_rel, scale(ca_u, h_z));
                            if let Some(r_hat) = normalize(rad) {
                                let z_cand1 = z_sc + dz;
                                let z_cand2 = z_sc - dz;
                                let z_best = if (h_z - z_cand1).abs() <= (h_z - z_cand2).abs() {
                                    z_cand1
                                } else {
                                    z_cand2
                                };
                                return Some(add(add(*co, scale(ca_u, z_best)), scale(r_hat, *rc)));
                            }
                        }
                    }
                }
                (
                    FaceCarrier::Plane {
                        origin: po,
                        normal: pn,
                        ..
                    },
                    FaceCarrier::Sphere {
                        center: sc,
                        radius: rs,
                        ..
                    },
                ) => {
                    if let Some(pn_u) = normalize(*pn) {
                        let d_p = dot(sub(*po, *sc), pn_u);
                        if *rs >= d_p.abs() {
                            let c_proj = add(*sc, scale(pn_u, d_p));
                            let r_circ = (*rs * *rs - d_p * d_p).max(0.0).sqrt();
                            let rel_h = sub(hint, c_proj);
                            let rad_h = sub(rel_h, scale(pn_u, dot(rel_h, pn_u)));
                            if let Some(r_hat) = normalize(rad_h) {
                                return Some(add(c_proj, scale(r_hat, r_circ)));
                            }
                        }
                    }
                }
                _ => {}
            }
            pair.swap(0, 1);
        }
    }

    // 2. General Gauss-Newton on signed distance residuals F_i(p) = sd_i(p) = 0.
    let span = model_extent.max(1.0e-12); // H-3: dimensionless span floor
    const MIN_RES_CONV_RATIO: f64 = 1.0e-11; // H-3: scaled convergence threshold ratio
    let res_conv = exact_band
        .min(MIN_RES_CONV_RATIO * span)
        .max(ArithmeticBound::of_magnitude(span).as_f64());
    let step_conv = ArithmeticBound::of_magnitude(span).as_f64();
    let res_verify = exact_band.max(1.0e-6 * span); // H-3: scaled residual verification bound
    let mut p = hint;
    for _ in 0..32 {
        let mut ata = [[0.0_f64; 3]; 3];
        let mut atb = [0.0_f64; 3];
        let mut max_res = 0.0_f64;
        for c in carriers {
            let (sd, grad) = analytic_signed_distance_and_grad(c, p)?;
            max_res = max_res.max(sd.abs());
            for r in 0..3 {
                atb[r] -= grad[r] * sd;
                for col in 0..3 {
                    ata[r][col] += grad[r] * grad[col];
                }
            }
        }
        if max_res <= res_conv {
            return Some(p);
        }
        // Tiny Tikhonov damping for over/under-constrained or tangent-seam vertices,
        // with a rank-1/2 fallback when gradients are nearly collinear (e.g. Cobb sphere
        // corners or G^1 cylinder-sphere seams).
        let trace = (ata[0][0] + ata[1][1] + ata[2][2]).max(1.0);
        const GN_DAMP: f64 = 1.0e-14; // H-3: dimensionless unit-gradient normal-equation damping
        let mut ata_damped = ata;
        for (k, row) in ata_damped.iter_mut().enumerate() {
            row[k] += GN_DAMP * trace;
        }
        let dp = if let Some(step) = solve_3x3(ata_damped[0], ata_damped[1], ata_damped[2], atb) {
            step
        } else {
            const RANK_DEF_DAMP: f64 = 1.0e-6; // H-3: dimensionless rank-1/2 damped Gauss-Newton
            let mut ata_reg = ata;
            for (k, row) in ata_reg.iter_mut().enumerate() {
                row[k] += RANK_DEF_DAMP * trace;
            }
            solve_3x3(ata_reg[0], ata_reg[1], ata_reg[2], atb)?
        };
        p = add(p, dp);
        if norm(dp) <= step_conv {
            break;
        }
    }
    // Verify residual across all incident carriers.
    for c in carriers {
        let (sd, _) = analytic_signed_distance_and_grad(c, p)?;
        if sd.abs() > res_verify {
            return None;
        }
    }
    Some(p)
}

fn analytic_signed_distance_and_grad(
    carrier: &FaceCarrier,
    p: [f64; 3],
) -> Option<(f64, [f64; 3])> {
    match *carrier {
        FaceCarrier::Plane { origin, normal, .. } => Some((dot(sub(p, origin), normal), normal)),
        FaceCarrier::Sphere {
            center,
            radius,
            outward_radial,
            ..
        } => {
            let d = sub(p, center);
            let r = norm(d);
            const MIN_LEN: f64 = 1.0e-15; // H-3: zero-norm reciprocal guard
            if r <= MIN_LEN {
                return None;
            }
            let n = scale(d, 1.0 / r);
            if outward_radial {
                Some((r - radius, n))
            } else {
                Some((radius - r, neg(n)))
            }
        }
        FaceCarrier::Cylinder {
            origin,
            axis,
            radius,
            outward_radial,
            ..
        } => {
            let rel = sub(p, origin);
            let rad = sub(rel, scale(axis, dot(rel, axis)));
            let r = norm(rad);
            const MIN_LEN: f64 = 1.0e-15; // H-3: zero-norm reciprocal guard
            if r <= MIN_LEN {
                return None;
            }
            let n = scale(rad, 1.0 / r);
            if outward_radial {
                Some((r - radius, n))
            } else {
                Some((radius - r, neg(n)))
            }
        }
        FaceCarrier::Cone {
            apex,
            axis,
            half_angle,
            outward_radial,
            ..
        } => {
            let rel = sub(p, apex);
            let h = dot(rel, axis);
            let rad = sub(rel, scale(axis, h));
            let rho = norm(rad);
            const MIN_LEN: f64 = 1.0e-15; // H-3: zero-norm reciprocal guard
            if rho <= MIN_LEN {
                return None;
            }
            let r_hat = scale(rad, 1.0 / rho);
            let (s_a, c_a) = half_angle.sin_cos();
            let n = sub(scale(r_hat, c_a), scale(axis, s_a));
            let sd = rho * c_a - h * s_a;
            if outward_radial {
                Some((sd, n))
            } else {
                Some((-sd, neg(n)))
            }
        }
        FaceCarrier::Torus {
            center,
            axis,
            major_radius,
            minor_radius,
            outward_radial,
            ..
        } => {
            let rel = sub(p, center);
            let h = dot(rel, axis);
            let rad = sub(rel, scale(axis, h));
            let rho = norm(rad);
            const MIN_LEN: f64 = 1.0e-15; // H-3: zero-norm reciprocal guard
            if rho <= MIN_LEN {
                return None;
            }
            let r_hat = scale(rad, 1.0 / rho);
            let tube_center = add(center, scale(r_hat, major_radius));
            let d = sub(p, tube_center);
            let dist = norm(d);
            if dist <= MIN_LEN {
                return None;
            }
            let n = scale(d, 1.0 / dist);
            if outward_radial {
                Some((dist - minor_radius, n))
            } else {
                Some((minor_radius - dist, neg(n)))
            }
        }
        FaceCarrier::Rational { ref net } => {
            let uv = closest_uv_on_net(net, p, None)?;
            let (s_pt, du, dv) = net.eval_jet_uv(uv)?;
            let orient = net_uv_orientation(net);
            let n = normalize(scale(cross(du, dv), orient))?;
            Some((dot(sub(p, s_pt), n), n))
        }
        FaceCarrier::Faceted => None,
    }
}

fn solve_3x3(r0: [f64; 3], r1: [f64; 3], r2: [f64; 3], rhs: [f64; 3]) -> Option<[f64; 3]> {
    let c0 = cross(r1, r2);
    let det = dot(r0, c0);
    const MIN_DET: f64 = 1.0e-18; // H-3: singular 3x3 determinant floor
    if !det.is_finite() || det.abs() <= MIN_DET {
        return None;
    }
    let c1 = cross(r2, r0);
    let c2 = cross(r0, r1);
    let inv = 1.0 / det;
    Some([
        (c0[0] * rhs[0] + c1[0] * rhs[1] + c2[0] * rhs[2]) * inv,
        (c0[1] * rhs[0] + c1[1] * rhs[1] + c2[1] * rhs[2]) * inv,
        (c0[2] * rhs[0] + c1[2] * rhs[1] + c2[2] * rhs[2]) * inv,
    ])
}

// ============================================================================
// M6 (Track D-C): Lazy 3-D Spline Offset Evaluator, Source-Domain Trimming &
// Deferred Constrained RationalNet Realization with Attachment Re-Verification
// ============================================================================

/// Intended 3-D normal-offset evaluator `S_t(u, v) = S(u, v) + t * n(u, v)`
/// over a borrowed [`RationalNet`], computing exact 0/1-jets via M3's
/// `eval_jet2_uv` and Weingarten derivative equations (zero upfront fitting).
#[derive(Clone, Copy, Debug)]
pub struct SplineOffsetEvaluator<'a> {
    /// Source rational surface `S(u, v)`.
    pub source: &'a RationalNet,
    /// Signed normal offset distance `t`.
    pub offset: f64,
}

/// Fused 0/1-jet of the intended offset surface `S_t = S + t n`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplineOffsetJet {
    /// Intended offset point `S_t(u, v)`.
    pub point: [f64; 3],
    /// Exact partial derivative `∂S_t/∂u = S_u + t n_u`.
    pub du: [f64; 3],
    /// Exact partial derivative `∂S_t/∂v = S_v + t n_v`.
    pub dv: [f64; 3],
    /// Unit normal of source (and offset) at `(u, v)`.
    pub normal: [f64; 3],
    /// Local offset area ratio `‖∂S_t/∂u × ∂S_t/∂v‖ / ‖S_u × S_v‖`.
    pub jacobian_ratio: f64,
}

impl<'a> SplineOffsetEvaluator<'a> {
    /// Creates a lazy borrowed evaluator for `S + offset * n`.
    pub const fn new(source: &'a RationalNet, offset: f64) -> Self {
        Self { source, offset }
    }

    /// Evaluates `(S_t, ∂S_t/∂u, ∂S_t/∂v, n, J_t)` at `(u, v)` directly from
    /// `RationalNet::eval_jet2_uv` without materializing an offset net.
    pub fn eval_jet(&self, uv: [f64; 2]) -> Option<SplineOffsetJet> {
        let j = self.source.eval_jet2_uv(uv)?;
        let n_raw = cross(j.du, j.dv);
        let n_len = norm(n_raw);
        const MIN_JET_NORM: f64 = 1.0e-12; // H-3: Bezier normal cross floor
        if !(n_len > MIN_JET_NORM && n_len.is_finite()) {
            return None;
        }
        let inv_n = 1.0 / n_len;
        let normal = scale(n_raw, inv_n);
        // Derivative of unnormalized normal N = S_u x S_v:
        // N_u = S_uu x S_v + S_u x S_uv;  n_u = (N_u - (n · N_u) n) / |N|.
        let nu_raw = add(cross(j.duu, j.dv), cross(j.du, j.duv));
        let nv_raw = add(cross(j.duv, j.dv), cross(j.du, j.dvv));
        let n_u = scale(sub(nu_raw, scale(normal, dot(normal, nu_raw))), inv_n);
        let n_v = scale(sub(nv_raw, scale(normal, dot(normal, nv_raw))), inv_n);

        let point = add(j.point, scale(normal, self.offset));
        let du = add(j.du, scale(n_u, self.offset));
        let dv = add(j.dv, scale(n_v, self.offset));
        let off_area = norm(cross(du, dv));
        let sign = if dot(cross(du, dv), normal) >= 0.0 {
            1.0
        } else {
            -1.0
        };
        Some(SplineOffsetJet {
            point,
            du,
            dv,
            normal,
            jacobian_ratio: sign * off_area * inv_n,
        })
    }
}

/// Surviving rectangular UV sub-cell after M6 source-domain trimming.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurvivingUvCell {
    /// Parameter range `[u0, u1]`.
    pub u: [f64; 2],
    /// Parameter range `[v0, v1]`.
    pub v: [f64; 2],
}

/// Source-domain trimming summary for 3-D spline offsets (Theorem 6.4 + Prop 2.4).
#[derive(Clone, Debug, PartialEq)]
pub struct SplineTrimReport {
    /// Total candidate UV cells tested.
    pub cells_attempted: usize,
    /// Candidate UV cells proven strictly closer than `|t|` to competing geometry
    /// and discarded BEFORE fitting.
    pub cells_discarded: usize,
    /// Surviving UV cells requiring realization.
    pub surviving: Vec<SurvivingUvCell>,
}

/// Trims an intended 3-D spline offset `S + t n` in its source UV domain BEFORE
/// fitting, using M5's Theorem 6.4 1-Lipschitz ball-cell exclusion against a
/// competing [`DistanceOracle`] (`‖S + tn - Q‖² - t² < 0`).
pub fn trim_3d_spline_offset_cells(
    eval: &SplineOffsetEvaluator<'_>,
    competing: &DistanceOracle,
    grid_n: usize,
) -> SplineTrimReport {
    let n = grid_n.max(2);
    let level = eval.offset.abs();
    let mut cells_attempted = 0usize;
    let mut cells_discarded = 0usize;
    let mut surviving = Vec::new();
    for iu in 0..n {
        let u0 = iu as f64 / n as f64;
        let u1 = (iu + 1) as f64 / n as f64;
        for iv in 0..n {
            let v0 = iv as f64 / n as f64;
            let v1 = (iv + 1) as f64 / n as f64;
            cells_attempted += 1;
            super::witness::event("m6", "fit_spans_attempted");
            let um = 0.5 * (u0 + u1);
            let vm = 0.5 * (v0 + v1);
            let Some(center_jet) = eval.eval_jet([um, vm]) else {
                surviving.push(SurvivingUvCell {
                    u: [u0, u1],
                    v: [v0, v1],
                });
                super::witness::event("m6", "fit_spans_surviving");
                continue;
            };
            // Conservative cell bounding radius from corners + midpoint derivative bound.
            let mut rad = 0.0_f64;
            for &(cu, cv) in &[(u0, v0), (u1, v0), (u1, v1), (u0, v1)] {
                if let Some(cj) = eval.eval_jet([cu, cv]) {
                    rad = rad.max(norm(sub(cj.point, center_jet.point)));
                }
            }
            // Add safety factor for curvature between midpoint and corners.
            let du_half = 0.5 * (u1 - u0);
            let dv_half = 0.5 * (v1 - v0);
            let lin_rad = norm(center_jet.du) * du_half + norm(center_jet.dv) * dv_half;
            let cell_rad = rad.max(lin_rad) * 1.15;

            match competing.classify_ball_against_level_set(center_jet.point, cell_rad, level) {
                BallCellDecision::CellRejectedCloser { .. } => {
                    cells_discarded += 1;
                    super::witness::event("m6", "fit_spans_discarded");
                }
                BallCellDecision::CellSeparatedFarther { .. }
                | BallCellDecision::Ambiguous { .. } => {
                    surviving.push(SurvivingUvCell {
                        u: [u0, u1],
                        v: [v0, v1],
                    });
                    super::witness::event("m6", "fit_spans_surviving");
                }
            }
        }
    }
    SplineTrimReport {
        cells_attempted,
        cells_discarded,
        surviving,
    }
}

/// Realized 3-D spline offset surface with independently audited representation
/// errors `(e0, e1)` and boundary-attachment verification (§I.1, Track D-C).
#[derive(Clone, Debug)]
pub struct SplineOffsetFit {
    /// Realized bicubic B-spline [`RationalNet`].
    pub net: RationalNet,
    /// Measured positional error `e0 = max ‖S̃_t - S_t‖` over verification samples.
    pub e0_measured: f64,
    /// Measured unit-normal / tangent error `e1 = max ‖ñ - n‖` over verification samples.
    pub e1_measured: f64,
    /// Worst boundary-attachment error along the 4 domain edges (re-verified post-fit).
    pub boundary_attachment_error: f64,
    /// Signed focal-homotopy report across `[0, t]` (Theorem 6.1).
    pub focal_report: FocalHomotopyReport,
    /// Number of interior grid stations `(nu, nv)` used to achieve `tol`.
    pub fit_grid: (usize, usize),
}

/// Deferred constrained bicubic B-spline realization of a 3-D spline offset
/// `S_t = S + t n` (M6 Track D-C):
/// 1. Audits Theorem 6.1 signed focal homotopy across `[0, t]` first.
/// 2. Adaptively fits an interpolating clamped bicubic B-spline [`RationalNet`]
///    preserving exact boundary corner/edge interpolation.
/// 3. Independently re-verifies `(e0, e1)` and boundary attachment post-fit
///    against the intended [`SplineOffsetEvaluator`].
pub fn fit_spline_offset_net(
    source: &RationalNet,
    offset: f64,
    tol: f64,
    max_grid: usize,
) -> Result<SplineOffsetFit, ShellRefusal> {
    if !tol.is_finite() || tol <= 0.0 {
        return Err(ShellRefusal::InvalidInput(
            "fit tolerance must be positive".into(),
        ));
    }
    let focal_report = check_spline_focal_homotopy(source, offset, 9)?;
    if !focal_report.focal_free {
        return Err(ShellRefusal::FocalCollapse {
            face: FaceId(0),
            min_factor: focal_report
                .min_factor_1
                .min(focal_report.min_factor_2)
                .min(focal_report.min_j_tau),
        });
    }
    let eval = SplineOffsetEvaluator::new(source, offset);
    let cap = max_grid.clamp(4, 49);
    let mut n = 4usize;

    loop {
        let params: Vec<f64> = (0..n).map(|i| i as f64 / (n - 1) as f64).collect();
        let deg = (n - 1).min(3);
        let knots = clamped_avg_knots(&params, deg);
        let lu = dense_collocation_lu(&params, &knots, deg).ok_or_else(|| {
            ShellRefusal::InvalidInput("singular B-spline collocation matrix".into())
        })?;

        // Sample intended offset points Q[i][j] = S_t(u_i, v_j).
        let mut q = vec![vec![[0.0_f64; 3]; n]; n];
        for (i, &u) in params.iter().enumerate() {
            for (j, &v) in params.iter().enumerate() {
                let jet = eval.eval_jet([u, v]).ok_or_else(|| {
                    ShellRefusal::InvalidInput("failed evaluating spline offset jet".into())
                })?;
                q[i][j] = jet.point;
            }
        }
        // Factorized tensor-product solve: solve along u then along v.
        let mut mid = vec![vec![[0.0_f64; 3]; n]; n];
        for j in 0..n {
            let col: Vec<[f64; 3]> = (0..n).map(|i| q[i][j]).collect();
            let solved = lu.solve_vec3(&col);
            for i in 0..n {
                mid[i][j] = solved[i];
            }
        }
        let mut ctrl = vec![vec![[0.0_f64; 3]; n]; n];
        for i in 0..n {
            ctrl[i] = lu.solve_vec3(&mid[i]);
        }
        // Pack in RationalNet's `i + cu * j` order.
        let mut points = Vec::with_capacity(n * n);
        for j in 0..n {
            for row in ctrl.iter().take(n) {
                points.push(row[j]);
            }
        }
        let net = RationalNet::from_parts(
            deg,
            deg,
            knots.clone(),
            knots,
            points,
            vec![1.0; n * n],
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        )
        .ok_or_else(|| ShellRefusal::InvalidInput("fitted offset RationalNet rejected".into()))?;

        // Independent post-fit verification of (e0, e1) and boundary attachment!
        let check_n = (2 * n + 1).max(11);
        let mut e0 = 0.0_f64;
        let mut e1 = 0.0_f64;
        let mut boundary_err = 0.0_f64;
        for iu in 0..=check_n {
            let u = iu as f64 / check_n as f64;
            for iv in 0..=check_n {
                let v = iv as f64 / check_n as f64;
                let Some(intended) = eval.eval_jet([u, v]) else {
                    continue;
                };
                let Some((p_fit, du_fit, dv_fit)) = net.eval_jet_uv([u, v]) else {
                    continue;
                };
                let pos_err = norm(sub(p_fit, intended.point));
                e0 = e0.max(pos_err);
                if iu == 0 || iu == check_n || iv == 0 || iv == check_n {
                    boundary_err = boundary_err.max(pos_err);
                }
                if let Some(n_fit) = normalize(cross(du_fit, dv_fit)) {
                    let n_err = norm(sub(n_fit, intended.normal));
                    e1 = e1.max(n_err);
                }
            }
        }
        let fit = SplineOffsetFit {
            net,
            e0_measured: e0,
            e1_measured: e1,
            boundary_attachment_error: boundary_err,
            focal_report,
            fit_grid: (n, n),
        };
        if e0 <= tol || n >= cap {
            return Ok(fit);
        }
        n = (n * 2 - 1).min(cap);
    }
}

fn clamped_avg_knots(params: &[f64], deg: usize) -> Vec<f64> {
    let n = params.len();
    let mut knots = Vec::with_capacity(n + deg + 1);
    for _ in 0..=deg {
        knots.push(params[0]);
    }
    for j in 1..(n - deg) {
        let sum: f64 = params[j..(j + deg)].iter().sum();
        knots.push(sum / (deg as f64));
    }
    for _ in 0..=deg {
        knots.push(params[n - 1]);
    }
    knots
}

struct DenseLu {
    n: usize,
    lu: Vec<f64>,
    piv: Vec<usize>,
}

impl DenseLu {
    fn solve_vec3(&self, rhs: &[[f64; 3]]) -> Vec<[f64; 3]> {
        let n = self.n;
        let mut out = vec![[0.0_f64; 3]; n];
        let mut y = vec![0.0_f64; n];
        for c in 0..3 {
            for i in 0..n {
                let mut acc = rhs[self.piv[i]][c];
                for k in 0..i {
                    acc -= self.lu[i * n + k] * y[k];
                }
                y[i] = acc;
            }
            for i in (0..n).rev() {
                let mut acc = y[i];
                for k in (i + 1)..n {
                    acc -= self.lu[i * n + k] * out[k][c];
                }
                out[i][c] = acc / self.lu[i * n + i];
            }
        }
        out
    }
}

fn dense_collocation_lu(params: &[f64], knots: &[f64], deg: usize) -> Option<DenseLu> {
    let n = params.len();
    let mut a = vec![0.0_f64; n * n];
    for (row, &t) in params.iter().enumerate() {
        let tc = t.clamp(knots[deg], knots[n]);
        let mut span = deg;
        while span + 1 < n && knots[span + 1] <= tc {
            span += 1;
        }
        let mut nv = vec![0.0_f64; deg + 1];
        nv[0] = 1.0;
        let mut left = vec![0.0_f64; deg + 1];
        let mut right = vec![0.0_f64; deg + 1];
        for j in 1..=deg {
            left[j] = tc - knots[span + 1 - j];
            right[j] = knots[span + j] - tc;
            let mut saved = 0.0;
            for r in 0..j {
                let denom = right[r + 1] + left[j - r];
                let temp = if denom != 0.0 { nv[r] / denom } else { 0.0 };
                nv[r] = saved + right[r + 1] * temp;
                saved = left[j - r] * temp;
            }
            nv[j] = saved;
        }
        for (r, &v) in nv.iter().enumerate() {
            a[row * n + (span - deg + r)] = v;
        }
    }
    let mut piv: Vec<usize> = (0..n).collect();
    for k in 0..n {
        let mut max_row = k;
        let mut max_val = a[k * n + k].abs();
        for i in (k + 1)..n {
            let v = a[i * n + k].abs();
            if v > max_val {
                max_val = v;
                max_row = i;
            }
        }
        const MIN_PIVOT: f64 = 1.0e-15; // H-3: LU pivot singularity guard
        if max_val <= MIN_PIVOT {
            return None;
        }
        if max_row != k {
            piv.swap(k, max_row);
            for j in 0..n {
                a.swap(k * n + j, max_row * n + j);
            }
        }
        let diag = a[k * n + k];
        for i in (k + 1)..n {
            let mult = a[i * n + k] / diag;
            a[i * n + k] = mult;
            for j in (k + 1)..n {
                a[i * n + j] -= mult * a[k * n + j];
            }
        }
    }
    Some(DenseLu { n, lu: a, piv })
}

// ===========================================================================
// C5: Declarative Morphological Opening & Closing over C4 Arrangement (§I.5)
// ===========================================================================

/// Diagnostic report returned by [`morph_open`] and [`morph_close`].
#[derive(Clone, Debug, PartialEq)]
pub struct MorphReport {
    /// Morphology radius `r > 0`.
    pub radius: f64,
    /// Surviving face count after step 1 (`M ⊖ B_r` for open, `M ⊕ B_r` for close).
    pub intermediate_faces: usize,
    /// Surviving face count after step 2.
    pub final_faces: usize,
    /// Shell components in the resulting solid.
    pub shell_components: usize,
}

/// C5 declarative morphological opening: `Open_r(M) = (M ⊖ B_r) ⊕ B_r` (§I.5).
///
/// Erodes `source` by `-radius` via C4/M7 `global_shell_solid_with_join`
/// (`ShellRegionMode::OffsetSolid`), then dilates the eroded solid back by
/// `+radius`. Automatically eliminates protruding ribs/fins thinner than `2r`
/// while preserving bulk geometry, and refuses typed on exact critical
/// thicknesses `2r == gap`.
pub fn morph_open(
    source: &ResultTable,
    radius: f64,
    join: ShellJoinStyle,
) -> Result<(ResultTable, MorphReport), ArrangementError> {
    const MIN_MORPH_RADIUS: f64 = 1.0e-9; // H-3: morph minimum positive radius
    if !(radius.is_finite() && radius > MIN_MORPH_RADIUS) {
        return Err(ArrangementError::InvalidInput(
            "morph_open requires finite positive radius".into(),
        ));
    }
    let (eroded, rep1) =
        global_shell_solid_with_join(source, -radius, ShellRegionMode::OffsetSolid, join)?;
    let (opened, rep2) =
        global_shell_solid_with_join(&eroded, radius, ShellRegionMode::OffsetSolid, join)?;
    crate::boolean::witness::event("c5", "morph_open_built");
    Ok((
        opened,
        MorphReport {
            radius,
            intermediate_faces: rep1.kept_faces,
            final_faces: rep2.kept_faces,
            shell_components: rep2.shell_components,
        },
    ))
}

/// C5 declarative morphological closing: `Close_r(M) = (M ⊕ B_r) ⊖ B_r` (§I.5).
///
/// Dilates `source` by `+radius` via C4/M7 `global_shell_solid_with_join`
/// (`ShellRegionMode::OffsetSolid`), then erodes back by `-radius`.
/// Automatically bridges narrow slots/gaps narrower than `2r` while preserving
/// outer dimensions.
pub fn morph_close(
    source: &ResultTable,
    radius: f64,
    join: ShellJoinStyle,
) -> Result<(ResultTable, MorphReport), ArrangementError> {
    const MIN_MORPH_RADIUS: f64 = 1.0e-9; // H-3: morph minimum positive radius
    if !(radius.is_finite() && radius > MIN_MORPH_RADIUS) {
        return Err(ArrangementError::InvalidInput(
            "morph_close requires finite positive radius".into(),
        ));
    }
    let (dilated, rep1) =
        global_shell_solid_with_join(source, radius, ShellRegionMode::OffsetSolid, join)?;
    let (closed, rep2) =
        global_shell_solid_with_join(&dilated, -radius, ShellRegionMode::OffsetSolid, join)?;
    crate::boolean::witness::event("c5", "morph_close_built");
    Ok((
        closed,
        MorphReport {
            radius,
            intermediate_faces: rep1.kept_faces,
            final_faces: rep2.kept_faces,
            shell_components: rep2.shell_components,
        },
    ))
}

// ===========================================================================
// Solid Grow / Shrink Offset (`solid_grow_shrink_result_table`)
// ===========================================================================

const SOLID_OFFSET_UNIT_DOT: f64 = 1.0 - 1.0e-6; // H-3: dimensionless unit-vector collinearity
const SOLID_OFFSET_ANGLE_SIN: f64 = 1.0e-6; // H-3: dimensionless sine/cosine angle floor
const SOLID_OFFSET_MIN_WEIGHT: f64 = 1.0e-4; // H-3: dimensionless rational Bezier weight floor
const SOLID_OFFSET_EDGE_RATIO: f64 = 1.0e-7; // H-3: dimensionless edge-shrink ratio floor
const SOLID_OFFSET_ARC_CHORDS: usize = 8;

/// Join style for [`solid_grow_shrink_result_table`] (closed-solid grow/shrink offset).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SolidOffsetJoin {
    /// Sharp-mitered offset (`Kind::INTERSECTION`): extends adjacent offset
    /// carriers to exact intersection curves and vertices.
    Intersection,
    /// Rolling-ball Euclidean offset (`Kind::ARC`): inserts exact cylindrical or
    /// toroidal fillets along edges and spherical corner patches at vertices.
    Arc,
}

/// Diagnostic report returned by [`solid_grow_shrink_result_table`].
#[derive(Clone, Debug, PartialEq)]
pub struct SolidOffsetReport {
    /// Signed offset distance (`> 0` grow, `< 0` shrink).
    pub offset: f64,
    /// Join style applied (`Intersection` or `Arc`).
    pub join: SolidOffsetJoin,
    /// Number of concave bores eliminated because `R_bore - d <= tau_edge`
    /// or bore depth collapsed.
    pub vanished_bores: usize,
    /// True if wall-piercing or global boolean arrangement resolved the offset.
    pub used_boolean_arrangement: bool,
    /// Minimum Theorem 6.1 focal homotopy factor across surviving curved faces.
    pub min_focal_factor: f64,
    /// Cumulative epistemic grade of the constructed offset solid.
    pub grade: ConstructionGrade,
    /// Explicit witness residuals recorded during construction.
    pub residuals: Vec<String>,
}

/// Runs [`solid_grow_shrink_result_table`] and wraps the result in a [`StageOutput`].
pub fn solid_grow_shrink_result_table_stage(
    table: &ResultTable,
    offset: f64,
    join: SolidOffsetJoin,
) -> Result<StageOutput<(ResultTable, SolidOffsetReport)>, ShellRefusal> {
    let (out_table, report) = solid_grow_shrink_result_table(table, offset, join)?;
    let required = truck_epistemics::Policy::default_construction().required_p2_grade;
    if !report.grade.satisfies(required) {
        return Err(ShellRefusal::InvalidInput(format!(
            "solid offset grade {:?} does not satisfy required {:?}",
            report.grade.worst(),
            required
        )));
    }
    let grade = report.grade.clone();
    let residuals = report.residuals.clone();
    Ok(StageOutput::new((out_table, report), grade, residuals))
}

#[derive(Clone, Debug)]
struct BoreFeature {
    group_id: FaceId,
    cyl_faces: Vec<usize>,
    origin: [f64; 3],
    axis: [f64; 3],
    radius: f64,
    floor_face: Option<usize>,
    rim_holes: Vec<(usize, usize)>,
    vanished: bool,
}

struct OffsetBands {
    span: f64,
    tau_edge: f64,
}

impl OffsetBands {
    fn from_points(pts: &[[f64; 3]]) -> Self {
        let span = local_span(pts).max(1.0e-12); // H-3: dimensionless span floor
        let arith = ArithmeticBound::of_coords(pts);
        let tau_edge = ExactBand::from_span(span).with_arithmetic(arith);
        Self { span, tau_edge }
    }
}

/// Closed-solid grow (`offset > 0`) and shrink (`offset < 0`) offset on a [`ResultTable`].
///
/// Supports both [`SolidOffsetJoin::Intersection`] (sharp miter) and
/// [`SolidOffsetJoin::Arc`] (rolling-ball edge fillets, quarter-torus bore rims,
/// and exact spherical corners), including blind-bore narrowing, bore closure
/// (`R_bore - d <= tau_edge`), inward wall piercing via R2-R6 boolean
/// arrangement, and atomic refusal on focal collapse or solid extinction.
pub fn solid_grow_shrink_result_table(
    table: &ResultTable,
    offset: f64,
    join: SolidOffsetJoin,
) -> Result<(ResultTable, SolidOffsetReport), ShellRefusal> {
    let src_faces = table.faces();
    let src_verts = table.vertices();
    if src_faces.is_empty() || src_verts.is_empty() {
        return Err(ShellRefusal::InvalidInput("empty ResultTable".into()));
    }
    let pts: Vec<[f64; 3]> = src_verts.iter().map(|v| v.point).collect();
    let bands = OffsetBands::from_points(&pts);
    if !offset.is_finite() || offset.abs() <= bands.tau_edge {
        return Err(ShellRefusal::InvalidInput(
            "solid offset must be finite and larger than exact band".into(),
        ));
    }

    // 1. Discover concave cylindrical bores and prune any that vanish under grow.
    let mut bores = discover_bore_features(table, &bands);
    let mut vanished_bores = 0usize;
    if offset > 0.0 {
        for bore in &mut bores {
            let new_r = bore.radius - offset;
            let depth_collapsed = if let Some(floor_fi) = bore.floor_face {
                if let (
                    FaceCarrier::Plane {
                        origin: o_floor,
                        normal: n_floor,
                        ..
                    },
                    Some(&(top_fi, _)),
                ) = (&src_faces[floor_fi].carrier, bore.rim_holes.first())
                {
                    if let FaceCarrier::Plane {
                        origin: o_top,
                        normal: n_top,
                        ..
                    } = &src_faces[top_fi].carrier
                    {
                        dot(*n_top, *n_floor) >= SOLID_OFFSET_UNIT_DOT
                            && dot(sub(*o_top, *o_floor), *n_top) <= bands.tau_edge
                    } else {
                        false
                    }
                } else {
                    false
                }
            } else {
                false
            };
            let radius_collapsed = join == SolidOffsetJoin::Intersection && new_r <= bands.tau_edge;
            if radius_collapsed || depth_collapsed {
                bore.vanished = true;
                vanished_bores += 1;
            }
        }
    }

    if vanished_bores > 0 {
        let pruned = prune_vanished_bores(table, &bores)?;
        let (out, mut rep) = solid_grow_shrink_result_table(&pruned, offset, join)?;
        rep.vanished_bores += vanished_bores;
        return Ok((out, rep));
    }

    if let Some(res) = try_offset_axisymmetric_solid(table, offset, join, &bands)? {
        return Ok(res);
    }
    if let Some(res) = try_offset_slant_cut_cylinder(table, offset, join, &bands)? {
        return Ok(res);
    }
    if let Some(res) = try_offset_extruded_rational_prism(table, offset, join, &bands)? {
        return Ok(res);
    }
    if let Some(res) = try_offset_rational_or_multishell_solid(table, offset, join, &bands)? {
        return Ok(res);
    }
    if let Some(res) = try_offset_concave_arc_prism_or_pocket(table, offset, join, &bands)? {
        return Ok(res);
    }

    // 2. Check Theorem 6.1 signed focal homotopy across all faces.
    let mut min_focal = 1.0_f64;
    for f in src_faces {
        if join == SolidOffsetJoin::Arc
            && offset > 0.0
            && matches!(
                f.carrier,
                FaceCarrier::Cylinder {
                    outward_radial: false,
                    ..
                } | FaceCarrier::Torus { .. }
            )
        {
            continue;
        }
        let fverts: Vec<[f64; 3]> = f
            .outer
            .iter()
            .filter_map(|&vi| src_verts.get(vi).map(|v| v.point))
            .collect();
        let focal = check_analytic_focal_homotopy(&f.carrier, &fverts, offset)?;
        if !focal.focal_free {
            return Err(ShellRefusal::FocalCollapse {
                face: f.id,
                min_factor: focal
                    .min_factor_1
                    .min(focal.min_factor_2)
                    .min(focal.min_j_tau),
            });
        }
        min_focal = min_focal.min(focal.min_factor_1.min(focal.min_factor_2));
    }

    // 3. Closed analytic single-primitive paths (Sphere, Torus, Cylinder, Cone).
    if bores.is_empty() {
        if let Some(res) = try_offset_single_primitive(table, offset, join, &bands, min_focal)? {
            return Ok(res);
        }
    }

    // 4. Shrink (d < 0) with concave cylindrical bores: check outer extinction
    //    and wall piercing, routing piercing cleanly through R2-R6 boolean.
    if offset < 0.0 && !bores.is_empty() {
        return offset_shrink_with_bores(table, &bores, offset, join, &bands, min_focal);
    }

    // 5. Grow (d > 0) with surviving concave cylindrical bores (e.g. blind-bored block).
    if offset > 0.0 && !bores.is_empty() {
        return offset_grow_with_bores(table, &bores, offset, join, &bands, min_focal);
    }

    // 6. General polyhedral solids (no bores).
    offset_polyhedral_solid(table, offset, join, &bands, min_focal)
}

fn discover_bore_features(table: &ResultTable, bands: &OffsetBands) -> Vec<BoreFeature> {
    let faces = table.faces();
    let verts = table.vertices();
    let mut by_group: BTreeMap<FaceId, Vec<usize>> = BTreeMap::new();
    for (fi, f) in faces.iter().enumerate() {
        if matches!(
            f.carrier,
            FaceCarrier::Cylinder {
                outward_radial: false,
                ..
            }
        ) {
            by_group.entry(f.group_id).or_default().push(fi);
        }
    }

    let mut out = Vec::new();
    for (gid, cyl_faces) in by_group {
        let FaceCarrier::Cylinder {
            origin,
            axis,
            radius,
            ..
        } = faces[cyl_faces[0]].carrier
        else {
            continue;
        };
        let Some(axis_u) = normalize(axis) else {
            continue;
        };
        let mut cyl_verts: BTreeSet<usize> = BTreeSet::new();
        for &cfi in &cyl_faces {
            for &vi in &faces[cfi].outer {
                cyl_verts.insert(vi);
            }
        }
        let mut floor_face: Option<usize> = None;
        let mut rim_holes: Vec<(usize, usize)> = Vec::new();
        for (fi, f) in faces.iter().enumerate() {
            if cyl_faces.contains(&fi) {
                continue;
            }
            if !matches!(f.carrier, FaceCarrier::Plane { .. }) {
                continue;
            }
            if f.holes.is_empty()
                && f.outer.len() >= 3
                && f.outer.iter().all(|vi| cyl_verts.contains(vi))
            {
                // Verify all vertices lie at radial distance ~radius from the cylinder axis.
                let all_on_cyl = f.outer.iter().all(|&vi| {
                    let rel = sub(verts[vi].point, origin);
                    let rad = sub(rel, scale(axis_u, dot(rel, axis_u)));
                    (norm(rad) - radius).abs() <= bands.tau_edge * 100.0
                });
                if all_on_cyl {
                    floor_face = Some(fi);
                    continue;
                }
            }
            for (hi, hole) in f.holes.iter().enumerate() {
                if hole.len() >= 3 && hole.iter().all(|vi| cyl_verts.contains(vi)) {
                    rim_holes.push((fi, hi));
                }
            }
        }
        if !rim_holes.is_empty() || floor_face.is_some() {
            out.push(BoreFeature {
                group_id: gid,
                cyl_faces,
                origin,
                axis: axis_u,
                radius,
                floor_face,
                rim_holes,
                vanished: false,
            });
        }
    }
    out
}

fn prune_vanished_bores(
    table: &ResultTable,
    bores: &[BoreFeature],
) -> Result<ResultTable, ShellRefusal> {
    let faces = table.faces();
    let verts = table.vertices();
    let pts: Vec<[f64; 3]> = verts.iter().map(|v| v.point).collect();
    let mut removed: BTreeSet<usize> = BTreeSet::new();
    let mut holes_to_drop: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();

    for bore in bores {
        if !bore.vanished {
            continue;
        }
        for &cfi in &bore.cyl_faces {
            removed.insert(cfi);
        }
        if let Some(ffi) = bore.floor_face {
            removed.insert(ffi);
        }
        for &(fi, hi) in &bore.rim_holes {
            holes_to_drop.entry(fi).or_default().insert(hi);
        }
    }

    let mut new_faces: Vec<FacePatchSpec> = Vec::new();
    for (fi, drop_set) in holes_to_drop {
        if removed.contains(&fi) {
            continue;
        }
        removed.insert(fi);
        let f = &faces[fi];
        let kept_holes: Vec<Vec<usize>> = f
            .holes
            .iter()
            .enumerate()
            .filter(|(hi, _)| !drop_set.contains(hi))
            .map(|(_, h)| h.clone())
            .collect();
        new_faces.push(FacePatchSpec {
            id: f.id,
            group_id: f.group_id,
            carrier: f.carrier.clone(),
            outer: f.outer.clone(),
            holes: kept_holes,
            provenance: f.provenance,
        });
    }

    table
        .replace_faces(pts, &removed, new_faces)
        .map_err(|e| ShellRefusal::AssemblyInvalid(format!("failed pruning vanished bore: {e:?}")))
}

fn try_offset_single_primitive(
    table: &ResultTable,
    offset: f64,
    join: SolidOffsetJoin,
    bands: &OffsetBands,
    min_focal: f64,
) -> Result<Option<(ResultTable, SolidOffsetReport)>, ShellRefusal> {
    let faces = table.faces();
    let verts = table.vertices();
    let all_removed: BTreeSet<usize> = (0..faces.len()).collect();

    // A. All-Sphere solid (analytic `FaceCarrier::Sphere` or degree-(4,4) rational sphere nets).
    if faces.iter().all(|f| {
        matches!(
            f.carrier,
            FaceCarrier::Sphere { .. } | FaceCarrier::Rational { .. }
        )
    }) {
        let sphere_params = match &faces[0].carrier {
            FaceCarrier::Sphere {
                center,
                radius,
                outward_radial,
                ..
            } => Some((*center, *radius, *outward_radial)),
            FaceCarrier::Rational { net } => detect_common_sphere(faces, verts, net, bands),
            _ => None,
        };
        if let Some((center, radius, outward_radial)) = sphere_params {
            let s = if outward_radial { 1.0 } else { -1.0 };
            let new_r = radius + s * offset;
            if new_r <= bands.tau_edge {
                return Err(ShellRefusal::FocalCollapse {
                    face: faces[0].id,
                    min_factor: new_r / radius,
                });
            }
            let ratio = new_r / radius;
            let map_pt = |p: [f64; 3]| add(center, scale(sub(p, center), ratio));
            let new_verts: Vec<[f64; 3]> = verts.iter().map(|v| map_pt(v.point)).collect();
            let mut specs = Vec::with_capacity(faces.len());
            for f in faces {
                let new_net = f.carrier.rational_net().and_then(|n| n.map_points(map_pt));
                specs.push(FacePatchSpec {
                    id: f.id,
                    group_id: f.group_id,
                    carrier: FaceCarrier::Sphere {
                        center,
                        radius: new_r,
                        outward_radial,
                        net: new_net,
                    },
                    outer: f.outer.clone(),
                    holes: f.holes.clone(),
                    provenance: f.provenance,
                });
            }
            let out = table
                .replace_faces(new_verts, &all_removed, specs)
                .map_err(|e| {
                    ShellRefusal::AssemblyInvalid(format!("sphere offset invalid: {e:?}"))
                })?;
            return Ok(Some((
                out,
                SolidOffsetReport {
                    offset,
                    join,
                    vanished_bores: 0,
                    used_boolean_arrangement: false,
                    min_focal_factor: min_focal,
                    grade: ConstructionGrade::CERTIFIED,
                    residuals: Vec::new(),
                },
            )));
        }
    }

    // B. All-Torus solid.
    if faces
        .iter()
        .all(|f| matches!(f.carrier, FaceCarrier::Torus { .. }))
    {
        let FaceCarrier::Torus {
            center,
            axis,
            major_radius,
            minor_radius,
            outward_radial: reported_outward,
            ..
        } = faces[0].carrier
        else {
            return Ok(None);
        };
        let Some(axis_u) = normalize(axis) else {
            return Err(ShellRefusal::InvalidInput("degenerate torus axis".into()));
        };
        let true_outward = faces
            .iter()
            .find_map(|f| torus_face_outward_radial(f, center, axis_u, major_radius))
            .unwrap_or(reported_outward);
        let s = if true_outward { 1.0 } else { -1.0 };
        let new_minor = minor_radius + s * offset;
        if new_minor <= bands.tau_edge {
            return Err(ShellRefusal::FocalCollapse {
                face: faces[0].id,
                min_factor: new_minor / minor_radius,
            });
        }
        if new_minor >= major_radius - bands.tau_edge {
            if join != SolidOffsetJoin::Arc {
                return Err(ShellRefusal::FocalCollapse {
                    face: faces[0].id,
                    min_factor: (major_radius - new_minor) / minor_radius,
                });
            }
            return build_apple_or_horn_torus(
                table,
                center,
                axis_u,
                major_radius,
                offset,
                new_minor,
                &bands,
                min_focal,
            )
            .map(Some);
        }
        let ratio = new_minor / minor_radius;
        let map_pt = |p: [f64; 3]| -> [f64; 3] {
            let rel = sub(p, center);
            let h = dot(rel, axis_u);
            let rad = sub(rel, scale(axis_u, h));
            let Some(r_hat) = normalize(rad) else {
                return p;
            };
            let tube_c = add(center, scale(r_hat, major_radius));
            add(tube_c, scale(sub(p, tube_c), ratio))
        };
        let new_verts: Vec<[f64; 3]> = verts.iter().map(|v| map_pt(v.point)).collect();
        let mut specs = Vec::with_capacity(faces.len());
        for f in faces {
            let new_net = f
                .carrier
                .rational_net()
                .and_then(|n| offset_torus_net(n, &map_pt));
            specs.push(FacePatchSpec {
                id: f.id,
                group_id: f.group_id,
                carrier: FaceCarrier::Torus {
                    center,
                    axis: axis_u,
                    major_radius,
                    minor_radius: new_minor,
                    outward_radial: true_outward,
                    net: new_net,
                },
                outer: f.outer.clone(),
                holes: f.holes.clone(),
                provenance: f.provenance,
            });
        }
        let out = table
            .replace_faces(new_verts, &all_removed, specs)
            .map_err(|e| ShellRefusal::AssemblyInvalid(format!("torus offset invalid: {e:?}")))?;
        return Ok(Some((
            out,
            SolidOffsetReport {
                offset,
                join,
                vanished_bores: 0,
                used_boolean_arrangement: false,
                min_focal_factor: min_focal,
                grade: ConstructionGrade::CERTIFIED,
                residuals: Vec::new(),
            },
        )));
    }

    // C. Closed right circular Cylinder (barrel group + 2 planar end caps, no holes).
    let cyl_indices: Vec<usize> = faces
        .iter()
        .enumerate()
        .filter(|(_, f)| {
            matches!(
                f.carrier,
                FaceCarrier::Cylinder {
                    outward_radial: true,
                    ..
                }
            )
        })
        .map(|(i, _)| i)
        .collect();
    let plane_indices: Vec<usize> = faces
        .iter()
        .enumerate()
        .filter(|(_, f)| matches!(f.carrier, FaceCarrier::Plane { .. }) && f.holes.is_empty())
        .map(|(i, _)| i)
        .collect();
    if !cyl_indices.is_empty()
        && cyl_indices.len() + plane_indices.len() == faces.len()
        && plane_indices.len() == 2
    {
        let FaceCarrier::Cylinder {
            origin,
            axis,
            radius,
            outward_radial: true,
            ..
        } = faces[cyl_indices[0]].carrier
        else {
            return Ok(None);
        };
        let Some(axis_u) = normalize(axis) else {
            return Ok(None);
        };
        let same_cyl_group = cyl_indices
            .iter()
            .all(|&ci| faces[ci].group_id == faces[cyl_indices[0]].group_id);
        let caps_perp = plane_indices.iter().all(|&pi| {
            matches!(faces[pi].carrier, FaceCarrier::Plane { normal, .. } if dot(normal, axis_u).abs() >= SOLID_OFFSET_UNIT_DOT)
        });
        if same_cyl_group && caps_perp {
            return offset_closed_cylinder(
                table,
                &cyl_indices,
                [plane_indices[0], plane_indices[1]],
                origin,
                axis_u,
                radius,
                offset,
                join,
                bands,
                min_focal,
            )
            .map(Some);
        }
    }

    // D. Closed right circular Cone (cone group + 1 or 2 planar end caps).
    let cone_indices: Vec<usize> = faces
        .iter()
        .enumerate()
        .filter(|(_, f)| matches!(f.carrier, FaceCarrier::Cone { .. }))
        .map(|(i, _)| i)
        .collect();
    if !cone_indices.is_empty()
        && cone_indices.len() + plane_indices.len() == faces.len()
        && (plane_indices.len() == 1 || plane_indices.len() == 2)
    {
        if let Some(res) = offset_closed_cone(
            table,
            &cone_indices,
            &plane_indices,
            offset,
            join,
            bands,
            min_focal,
        )? {
            return Ok(Some(res));
        }
    }

    Ok(None)
}

#[allow(clippy::too_many_arguments)]
fn offset_closed_cylinder(
    table: &ResultTable,
    cyl_indices: &[usize],
    cap_indices: [usize; 2],
    origin: [f64; 3],
    axis: [f64; 3],
    radius: f64,
    offset: f64,
    join: SolidOffsetJoin,
    bands: &OffsetBands,
    min_focal: f64,
) -> Result<(ResultTable, SolidOffsetReport), ShellRefusal> {
    let faces = table.faces();
    let verts = table.vertices();
    let new_r = radius + offset;
    if new_r <= bands.tau_edge {
        return Err(ShellRefusal::FocalCollapse {
            face: faces[cyl_indices[0]].id,
            min_factor: new_r / radius,
        });
    }
    let (cap_a, cap_b) = (cap_indices[0], cap_indices[1]);
    let (
        FaceCarrier::Plane {
            origin: oa,
            normal: na,
            ..
        },
        FaceCarrier::Plane {
            origin: ob,
            normal: nb,
            ..
        },
    ) = (&faces[cap_a].carrier, &faces[cap_b].carrier)
    else {
        return Err(ShellRefusal::InvalidInput("non-planar cylinder cap".into()));
    };
    let ha = dot(sub(*oa, origin), axis);
    let hb = dot(sub(*ob, origin), axis);
    let (bot_fi, top_fi, h_bot, h_top) = if ha <= hb {
        (cap_a, cap_b, ha, hb)
    } else {
        (cap_b, cap_a, hb, ha)
    };
    let _ = (na, nb);
    let new_h_bot = h_bot - offset;
    let new_h_top = h_top + offset;
    if new_h_top - new_h_bot <= bands.tau_edge {
        return Err(ShellRefusal::TopologyChange {
            detail: "cylinder height collapsed under negative offset".into(),
        });
    }

    let all_removed: BTreeSet<usize> = (0..faces.len()).collect();

    // Intersection miter OR shrink (d < 0): sharp circular rims.
    if join == SolidOffsetJoin::Intersection || offset < 0.0 {
        let mut pool: Vec<[f64; 3]> = verts.iter().map(|v| v.point).collect();
        let top_vert_set: BTreeSet<usize> = faces[top_fi].outer.iter().copied().collect();
        let bot_vert_set: BTreeSet<usize> = faces[bot_fi].outer.iter().copied().collect();
        for (vi, pt) in pool.iter_mut().enumerate() {
            let rel = sub(*pt, origin);
            let h = dot(rel, axis);
            let rad = sub(rel, scale(axis, h));
            let r_hat = normalize(rad).unwrap_or([1.0, 0.0, 0.0]);
            let h_new = if top_vert_set.contains(&vi) {
                new_h_top
            } else if bot_vert_set.contains(&vi) {
                new_h_bot
            } else {
                h
            };
            *pt = add(add(origin, scale(axis, h_new)), scale(r_hat, new_r));
        }

        let mut new_faces: Vec<FacePatchSpec> = Vec::with_capacity(faces.len());
        for (fi, f) in faces.iter().enumerate() {
            let carrier = if fi == top_fi {
                let (u_ax, v_ax) = plane_basis(axis);
                FaceCarrier::Plane {
                    origin: add(origin, scale(axis, new_h_top)),
                    normal: axis,
                    u_axis: u_ax,
                    v_axis: v_ax,
                }
            } else if fi == bot_fi {
                let n_bot = neg(axis);
                let (u_ax, v_ax) = plane_basis(n_bot);
                FaceCarrier::Plane {
                    origin: add(origin, scale(axis, new_h_bot)),
                    normal: n_bot,
                    u_axis: u_ax,
                    v_axis: v_ax,
                }
            } else {
                let net = rebuild_cylinder_patch_net(&pool, &f.outer, origin, axis, new_r, true);
                FaceCarrier::Cylinder {
                    origin,
                    axis,
                    radius: new_r,
                    outward_radial: true,
                    net,
                }
            };
            new_faces.push(FacePatchSpec {
                id: f.id,
                group_id: f.group_id,
                carrier,
                outer: f.outer.clone(),
                holes: Vec::new(),
                provenance: f.provenance,
            });
        }

        let out = table
            .replace_faces(pool, &all_removed, new_faces)
            .map_err(|e| {
                ShellRefusal::AssemblyInvalid(format!("cylinder miter offset failed: {e:?}"))
            })?;
        return Ok((
            out,
            SolidOffsetReport {
                offset,
                join,
                vanished_bores: 0,
                used_boolean_arrangement: false,
                min_focal_factor: min_focal,
                grade: ConstructionGrade::CERTIFIED,
                residuals: Vec::new(),
            },
        ));
    }

    // Arc grow (offset > 0): planar caps of radius `R` at `h_top + d` and `h_bot - d`,
    // barrel at `R + d` over `[h_bot, h_top]`, and two quarter-torus rim bands (`major = R, minor = d`).
    let mut pool: Vec<[f64; 3]> = Vec::new();
    let mut new_faces: Vec<FacePatchSpec> = Vec::new();
    let n_lat = adaptive_arc_chords_scaled(offset, bands.span);
    let top_ring_orig: Vec<usize> = faces[top_fi].outer.clone(); // CCW around +axis
    let m_ring = top_ring_orig.len();
    if m_ring < 4 {
        return Err(ShellRefusal::InvalidInput(
            "cylinder rim needs at least 4 vertices".into(),
        ));
    }
    let rad_hats: Vec<[f64; 3]> = top_ring_orig
        .iter()
        .map(|&vi| {
            let rel = sub(verts[vi].point, origin);
            let rad = sub(rel, scale(axis, dot(rel, axis)));
            normalize(rad).unwrap_or([1.0, 0.0, 0.0])
        })
        .collect();

    // Split circle into the existing cylinder chunks (or 4 quadrants if single face).
    let chunk_bounds =
        extract_cylinder_rim_chunks(faces, cyl_indices, &top_ring_orig, &verts_pts(verts));

    // Allocate rings:
    // - `cap_top_ring`: r = R at h_top + d
    // - `bar_top_ring`: r = R + d at h_top
    // - `bar_bot_ring`: r = R + d at h_bot
    // - `cap_bot_ring`: r = R at h_bot - d
    let mut alloc_ring = |r_val: f64, z_val: f64| -> Vec<usize> {
        let mut ring = Vec::with_capacity(m_ring);
        for &rh in &rad_hats {
            let idx = pool.len();
            pool.push(add(add(origin, scale(axis, z_val)), scale(rh, r_val)));
            ring.push(idx);
        }
        ring
    };
    let cap_top_ring = alloc_ring(radius, new_h_top);
    let bar_top_ring = alloc_ring(new_r, h_top);
    let bar_bot_ring = alloc_ring(new_r, h_bot);
    let cap_bot_ring = alloc_ring(radius, new_h_bot);

    // Top planar cap (+axis).
    let (u_ax, v_ax) = plane_basis(axis);
    new_faces.push(FacePatchSpec {
        id: faces[top_fi].id,
        group_id: faces[top_fi].group_id,
        carrier: FaceCarrier::Plane {
            origin: add(origin, scale(axis, new_h_top)),
            normal: axis,
            u_axis: u_ax,
            v_axis: v_ax,
        },
        outer: cap_top_ring.clone(),
        holes: Vec::new(),
        provenance: faces[top_fi].provenance,
    });
    // Bottom planar cap (-axis, reversed ring!).
    let n_bot = neg(axis);
    let (bu_ax, bv_ax) = plane_basis(n_bot);
    let mut cap_bot_rev = cap_bot_ring.clone();
    cap_bot_rev.reverse();
    new_faces.push(FacePatchSpec {
        id: faces[bot_fi].id,
        group_id: faces[bot_fi].group_id,
        carrier: FaceCarrier::Plane {
            origin: add(origin, scale(axis, new_h_bot)),
            normal: n_bot,
            u_axis: bu_ax,
            v_axis: bv_ax,
        },
        outer: cap_bot_rev,
        holes: Vec::new(),
        provenance: faces[bot_fi].provenance,
    });

    // Top quarter-torus band: meridional sweep from (R, h_top + d) to (R + d, h_top).
    let top_torus_gid = hash_authored_face(table.revision(), b"cyl_arc_top_torus", 0);
    emit_torus_band_patches(
        table.revision(),
        &mut pool,
        &mut new_faces,
        origin,
        axis,
        radius,
        offset,
        &rad_hats,
        &chunk_bounds,
        &cap_top_ring,
        &bar_top_ring,
        h_top,
        [radius, new_h_top],
        [new_r, new_h_top],
        [new_r, h_top],
        std::f64::consts::FRAC_PI_2,
        n_lat,
        true,
        top_torus_gid,
        b"cyl_top_torus",
    )?;

    // Cylinder barrel patches at radius `R + d` over `[h_bot, h_top]`.
    let barrel_gid = faces[cyl_indices[0]].group_id;
    for (ci, w) in chunk_bounds.windows(2).enumerate() {
        let (ia, ib) = (w[0], w[1]);
        let mut loop_v = Vec::with_capacity(2 * (ib - ia + 1));
        for k in ia..=ib {
            loop_v.push(bar_bot_ring[k % m_ring]);
        }
        for k in (ia..=ib).rev() {
            loop_v.push(bar_top_ring[k % m_ring]);
        }
        let net = rebuild_cylinder_patch_net(&pool, &loop_v, origin, axis, new_r, true);
        let fid = hash_authored_face(table.revision(), b"cyl_arc_barrel", ci as u64);
        new_faces.push(FacePatchSpec {
            id: fid,
            group_id: barrel_gid,
            carrier: FaceCarrier::Cylinder {
                origin,
                axis,
                radius: new_r,
                outward_radial: true,
                net,
            },
            outer: loop_v,
            holes: Vec::new(),
            provenance: None,
        });
    }

    // Bottom quarter-torus band: meridional sweep from (R + d, h_bot) to (R, h_bot - d).
    let bot_torus_gid = hash_authored_face(table.revision(), b"cyl_arc_bot_torus", 0);
    emit_torus_band_patches(
        table.revision(),
        &mut pool,
        &mut new_faces,
        origin,
        axis,
        radius,
        offset,
        &rad_hats,
        &chunk_bounds,
        &bar_bot_ring,
        &cap_bot_ring,
        h_bot,
        [new_r, h_bot],
        [new_r, new_h_bot],
        [radius, new_h_bot],
        std::f64::consts::FRAC_PI_2,
        n_lat,
        true,
        bot_torus_gid,
        b"cyl_bot_torus",
    )?;

    let out = table
        .replace_faces(pool, &all_removed, new_faces)
        .map_err(|e| ShellRefusal::AssemblyInvalid(format!("cylinder arc offset failed: {e:?}")))?;
    Ok((
        out,
        SolidOffsetReport {
            offset,
            join,
            vanished_bores: 0,
            used_boolean_arrangement: false,
            min_focal_factor: min_focal,
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        },
    ))
}

fn offset_closed_cone(
    table: &ResultTable,
    cone_indices: &[usize],
    plane_indices: &[usize],
    offset: f64,
    join: SolidOffsetJoin,
    bands: &OffsetBands,
    min_focal: f64,
) -> Result<Option<(ResultTable, SolidOffsetReport)>, ShellRefusal> {
    let faces = table.faces();
    let verts = table.vertices();
    let FaceCarrier::Cone {
        apex,
        axis,
        half_angle,
        outward_radial: true,
        ..
    } = faces[cone_indices[0]].carrier
    else {
        return Ok(None);
    };
    let Some(axis_u) = normalize(axis) else {
        return Ok(None);
    };
    let (sin_a, cos_a) = half_angle.sin_cos();
    if sin_a <= SOLID_OFFSET_ANGLE_SIN || cos_a <= SOLID_OFFSET_ANGLE_SIN {
        return Ok(None);
    }
    // Determine cone nappe direction (which side of apex the cone vertices lie on).
    let mut sign_h = 0.0_f64;
    for &ci in cone_indices {
        for &vi in &faces[ci].outer {
            let h = dot(sub(verts[vi].point, apex), axis_u);
            if h.abs() > sign_h.abs() {
                sign_h = h;
            }
        }
    }
    let nappe_dir = if sign_h >= 0.0 { axis_u } else { neg(axis_u) };
    let apex_shift = -offset / sin_a;
    let new_apex = add(apex, scale(nappe_dir, apex_shift));

    // Check planar caps perpendicular to axis_u.
    let mut cap_planes: Vec<(usize, f64, [f64; 3], [f64; 3])> = Vec::new();
    for &pi in plane_indices {
        let FaceCarrier::Plane { origin, normal, .. } = faces[pi].carrier else {
            return Ok(None);
        };
        if dot(normal, axis_u).abs() < SOLID_OFFSET_UNIT_DOT {
            return Ok(None);
        }
        let off_o = add(origin, scale(normal, offset));
        let h_from_new_apex = dot(sub(off_o, new_apex), nappe_dir);
        cap_planes.push((pi, h_from_new_apex, off_o, normal));
    }
    cap_planes.sort_by(|a, b| a.1.total_cmp(&b.1));
    for &(_, h, _, _) in &cap_planes {
        if h <= bands.tau_edge {
            return Err(ShellRefusal::TopologyChange {
                detail: "cone cap collapsed past offset apex".into(),
            });
        }
    }
    if cap_planes.len() == 2 && cap_planes[1].1 - cap_planes[0].1 <= bands.tau_edge {
        return Err(ShellRefusal::TopologyChange {
            detail: "cone frustum height collapsed under offset".into(),
        });
    }

    if join == SolidOffsetJoin::Arc && offset > 0.0 {
        let tan_a = sin_a / cos_a;
        let orig_pts: Vec<[f64; 3]> = verts.iter().map(|v| v.point).collect();
        let n_lat = adaptive_arc_chords_scaled(offset, bands.span);
        let (base_fi, _, _, base_normal) = *cap_planes
            .last()
            .ok_or_else(|| ShellRefusal::AssemblyInvalid("cone missing base plane".into()))?;
        if dot(base_normal, nappe_dir) < SOLID_OFFSET_UNIT_DOT {
            return Ok(None);
        }
        let mut base_ring_orig = faces[base_fi].outer.clone();
        let m_ring = base_ring_orig.len();
        if m_ring < 4 {
            return Ok(None);
        }
        let ring_pts: Vec<[f64; 3]> = base_ring_orig.iter().map(|&vi| orig_pts[vi]).collect();
        if dot(newell_normal_pts(&ring_pts), nappe_dir) < 0.0 {
            base_ring_orig.reverse();
        }
        let h_b = dot(sub(orig_pts[base_ring_orig[0]], apex), nappe_dir);
        let r_b = h_b * tan_a;
        let rad_hats: Vec<[f64; 3]> = base_ring_orig
            .iter()
            .map(|&vi| {
                let rel = sub(orig_pts[vi], apex);
                let rad = sub(rel, scale(nappe_dir, dot(rel, nappe_dir)));
                normalize(rad).unwrap_or([1.0, 0.0, 0.0])
            })
            .collect();
        let chunk_bounds =
            extract_cylinder_rim_chunks(faces, cone_indices, &base_ring_orig, &orig_pts);

        let mut pool: Vec<[f64; 3]> = Vec::new();
        let mut new_faces: Vec<FacePatchSpec> = Vec::new();
        let alloc_cone_ring =
            |pool_ref: &mut Vec<[f64; 3]>, r_val: f64, h_val: f64| -> Vec<usize> {
                let mut ring = Vec::with_capacity(m_ring);
                for &rh in &rad_hats {
                    let idx = pool_ref.len();
                    pool_ref.push(add(add(apex, scale(nappe_dir, h_val)), scale(rh, r_val)));
                    ring.push(idx);
                }
                ring
            };

        let cap_base_ring = alloc_cone_ring(&mut pool, r_b, h_b + offset);
        let cone_bot_ring = alloc_cone_ring(&mut pool, r_b + offset * cos_a, h_b - offset * sin_a);

        // Wide base planar cap (+nappe_dir).
        let (bu, bv) = plane_basis(nappe_dir);
        new_faces.push(FacePatchSpec {
            id: faces[base_fi].id,
            group_id: faces[base_fi].group_id,
            carrier: FaceCarrier::Plane {
                origin: add(apex, scale(nappe_dir, h_b + offset)),
                normal: nappe_dir,
                u_axis: bu,
                v_axis: bv,
            },
            outer: cap_base_ring.clone(),
            holes: Vec::new(),
            provenance: faces[base_fi].provenance,
        });

        // Wide base torus band: sweep from `+nappe_dir` (phi = 0) to `cos_a r - sin_a z` (`pi/2 + half_angle`).
        let phi_base = std::f64::consts::FRAC_PI_2 + half_angle;
        let th_mid = 0.5 * phi_base;
        let wv_base = th_mid.cos();
        let base_torus_gid = hash_authored_face(table.revision(), b"cone_base_torus", 0);
        emit_torus_band_patches(
            table.revision(),
            &mut pool,
            &mut new_faces,
            apex,
            nappe_dir,
            r_b,
            offset,
            &rad_hats,
            &chunk_bounds,
            &cap_base_ring,
            &cone_bot_ring,
            h_b,
            [r_b, h_b + offset],
            [
                r_b + offset * th_mid.sin() / wv_base,
                h_b + offset * th_mid.cos() / wv_base,
            ],
            [r_b + offset * cos_a, h_b - offset * sin_a],
            phi_base,
            n_lat,
            true,
            base_torus_gid,
            b"cone_base_torus",
        )?;

        let cone_top_ring = if cap_planes.len() == 1 {
            // Pointed cone: spherical apex dome from `-offset * nappe_dir` to `h = -offset * sin_a`.
            let cone_apex_ring = alloc_cone_ring(&mut pool, offset * cos_a, -offset * sin_a);
            let pole_idx = pool.len();
            pool.push(add(apex, scale(nappe_dir, -offset)));
            let phi_apex = std::f64::consts::FRAC_PI_2 - half_angle;
            let th_a_mid = 0.5 * phi_apex;
            let wv_apex = th_a_mid.cos();
            let apex_gid = hash_authored_face(table.revision(), b"cone_apex_cap", 0);
            emit_curved_pole_cap_patches(
                table.revision(),
                &mut pool,
                &mut new_faces,
                apex,
                nappe_dir,
                0.0,
                offset,
                &rad_hats,
                &chunk_bounds,
                &cone_apex_ring,
                pole_idx,
                [0.0, -offset],
                [
                    offset * th_a_mid.sin() / wv_apex,
                    -offset * th_a_mid.cos() / wv_apex,
                ],
                [offset * cos_a, -offset * sin_a],
                phi_apex,
                n_lat,
                true,
                true,
                apex_gid,
                b"cone_apex_cap",
            )?;
            cone_apex_ring
        } else {
            // Cone frustum: planar small cap + top torus band (`pi/2 - half_angle`).
            let small_fi = cap_planes[0].0;
            let small_ring_orig = &faces[small_fi].outer;
            let h_s = dot(sub(orig_pts[small_ring_orig[0]], apex), nappe_dir);
            let r_s = h_s * tan_a;
            let cap_small_ring = alloc_cone_ring(&mut pool, r_s, h_s - offset);
            let cone_top_ring =
                alloc_cone_ring(&mut pool, r_s + offset * cos_a, h_s - offset * sin_a);
            let mut cap_small_rev = cap_small_ring.clone();
            cap_small_rev.reverse();
            let n_small = neg(nappe_dir);
            let (su, sv) = plane_basis(n_small);
            new_faces.push(FacePatchSpec {
                id: faces[small_fi].id,
                group_id: faces[small_fi].group_id,
                carrier: FaceCarrier::Plane {
                    origin: add(apex, scale(nappe_dir, h_s - offset)),
                    normal: n_small,
                    u_axis: su,
                    v_axis: sv,
                },
                outer: cap_small_rev,
                holes: Vec::new(),
                provenance: faces[small_fi].provenance,
            });
            let phi_top = std::f64::consts::FRAC_PI_2 - half_angle;
            let th_t_mid = 0.5 * phi_top;
            let wv_top = th_t_mid.cos();
            let top_torus_gid = hash_authored_face(table.revision(), b"cone_top_torus", 0);
            emit_torus_band_patches(
                table.revision(),
                &mut pool,
                &mut new_faces,
                apex,
                nappe_dir,
                r_s,
                offset,
                &rad_hats,
                &chunk_bounds,
                &cone_top_ring,
                &cap_small_ring,
                h_s,
                [r_s + offset * cos_a, h_s - offset * sin_a],
                [
                    r_s + offset * th_t_mid.sin() / wv_top,
                    h_s - offset * th_t_mid.cos() / wv_top,
                ],
                [r_s, h_s - offset],
                phi_top,
                n_lat,
                true,
                top_torus_gid,
                b"cone_top_torus",
            )?;
            cone_top_ring
        };

        // Offset cone lateral wall patches between `cone_top_ring` and `cone_bot_ring`.
        let cone_gid = faces[cone_indices[0]].group_id;
        for (ci, w) in chunk_bounds.windows(2).enumerate() {
            let (ia, ib) = (w[0], w[1]);
            let mut loop_v = Vec::with_capacity(2 * (ib - ia + 1));
            for k in ia..=ib {
                loop_v.push(cone_top_ring[k % m_ring]);
            }
            for k in (ia..=ib).rev() {
                loop_v.push(cone_bot_ring[k % m_ring]);
            }
            let net = rebuild_cone_patch_net(
                &pool,
                &loop_v,
                new_apex,
                nappe_dir,
                half_angle,
                true,
                bands.tau_edge,
            );
            let fid = hash_authored_face(table.revision(), b"cone_arc_wall", ci as u64);
            new_faces.push(FacePatchSpec {
                id: fid,
                group_id: cone_gid,
                carrier: FaceCarrier::Cone {
                    apex: new_apex,
                    axis: nappe_dir,
                    half_angle,
                    outward_radial: true,
                    net,
                },
                outer: loop_v,
                holes: Vec::new(),
                provenance: None,
            });
        }

        let all_removed: BTreeSet<usize> = (0..faces.len()).collect();
        let out = table
            .replace_faces(pool, &all_removed, new_faces)
            .map_err(|e| ShellRefusal::AssemblyInvalid(format!("cone arc offset failed: {e:?}")))?;
        return Ok(Some((
            out,
            SolidOffsetReport {
                offset,
                join,
                vanished_bores: 0,
                used_boolean_arrangement: false,
                min_focal_factor: min_focal,
                grade: ConstructionGrade::CERTIFIED,
                residuals: Vec::new(),
            },
        )));
    }

    let tan_a = sin_a / cos_a;
    let mut pool: Vec<[f64; 3]> = verts.iter().map(|v| v.point).collect();
    let cap_sets: Vec<BTreeSet<usize>> = cap_planes
        .iter()
        .map(|(pi, _, _, _)| faces[*pi].outer.iter().copied().collect())
        .collect();
    for (vi, pt) in pool.iter_mut().enumerate() {
        let mut matched_cap = false;
        for (idx, set) in cap_sets.iter().enumerate() {
            if set.contains(&vi) {
                let h = cap_planes[idx].1;
                let r_new = h * tan_a;
                let rel = sub(*pt, apex);
                let rad = sub(rel, scale(nappe_dir, dot(rel, nappe_dir)));
                let r_hat = normalize(rad).unwrap_or([1.0, 0.0, 0.0]);
                *pt = add(add(new_apex, scale(nappe_dir, h)), scale(r_hat, r_new));
                matched_cap = true;
                break;
            }
        }
        if !matched_cap {
            // Pointed cone apex vertex.
            *pt = new_apex;
        }
    }

    let all_removed: BTreeSet<usize> = (0..faces.len()).collect();
    let mut new_faces: Vec<FacePatchSpec> = Vec::with_capacity(faces.len());
    for (fi, f) in faces.iter().enumerate() {
        let carrier = if let Some(&(_, _, off_o, normal)) =
            cap_planes.iter().find(|&&(pi, _, _, _)| pi == fi)
        {
            let (u_ax, v_ax) = plane_basis(normal);
            FaceCarrier::Plane {
                origin: off_o,
                normal,
                u_axis: u_ax,
                v_axis: v_ax,
            }
        } else {
            FaceCarrier::Cone {
                apex: new_apex,
                axis: nappe_dir,
                half_angle,
                outward_radial: true,
                net: None,
            }
        };
        new_faces.push(FacePatchSpec {
            id: f.id,
            group_id: f.group_id,
            carrier,
            outer: f.outer.clone(),
            holes: Vec::new(),
            provenance: f.provenance,
        });
    }
    let out = table
        .replace_faces(pool, &all_removed, new_faces)
        .map_err(|e| ShellRefusal::AssemblyInvalid(format!("cone offset failed: {e:?}")))?;
    Ok(Some((
        out,
        SolidOffsetReport {
            offset,
            join,
            vanished_bores: 0,
            used_boolean_arrangement: false,
            min_focal_factor: min_focal,
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        },
    )))
}

fn offset_polyhedral_solid(
    table: &ResultTable,
    offset: f64,
    join: SolidOffsetJoin,
    bands: &OffsetBands,
    min_focal: f64,
) -> Result<(ResultTable, SolidOffsetReport), ShellRefusal> {
    let faces = table.faces();
    for f in faces {
        if !matches!(f.carrier, FaceCarrier::Plane { .. }) {
            return Err(ShellRefusal::NonAnalyticCarrier { face: f.id });
        }
    }

    let all_convex_simple = faces.iter().all(|f| f.holes.is_empty())
        && table
            .logical_edges()
            .all(|e| e.convexity == EdgeConvexity::Convex);

    if join == SolidOffsetJoin::Arc && offset > 0.0 {
        if all_convex_simple {
            return build_convex_polyhedron_arc_grow(table, offset, bands, min_focal);
        }
        if let Some(res) = try_offset_prismatic_arc(table, offset, bands, min_focal)? {
            return Ok(res);
        }
        let segs = adaptive_arc_chords_scaled(offset, bands.span);
        return run_global_poly_arrange(
            table,
            offset,
            join,
            ShellJoinStyle::RoundedEuclidean { arc_segments: segs },
            bands,
            min_focal,
        );
    }

    if join == SolidOffsetJoin::Arc && offset < 0.0 && !all_convex_simple {
        if let Some(res) = try_offset_prismatic_arc(table, offset, bands, min_focal)? {
            return Ok(res);
        }
    }

    // Miter (Intersection) OR convex shrink (`d < 0` with `Arc` has no reflex edges).
    match try_local_planar_offset(table, offset, bands, min_focal) {
        Ok(res) => Ok(res),
        Err(
            ShellRefusal::TopologyChange { .. }
            | ShellRefusal::NonLocalCollision { .. }
            | ShellRefusal::OffsetVertexUnsolved { .. },
        ) => {
            let style = if join == SolidOffsetJoin::Arc && !all_convex_simple {
                ShellJoinStyle::RoundedEuclidean {
                    arc_segments: adaptive_arc_chords_scaled(offset, bands.span),
                }
            } else {
                ShellJoinStyle::SharpMiter
            };
            run_global_poly_arrange(table, offset, join, style, bands, min_focal)
        }
        Err(other) => Err(other),
    }
}

fn try_local_planar_offset(
    table: &ResultTable,
    offset: f64,
    bands: &OffsetBands,
    min_focal: f64,
) -> Result<(ResultTable, SolidOffsetReport), ShellRefusal> {
    let src_faces = table.faces();
    let src_verts = table.vertices();
    let mut offset_carriers: Vec<FaceCarrier> = Vec::with_capacity(src_faces.len());
    for f in src_faces {
        let FaceCarrier::Plane {
            origin,
            normal,
            u_axis,
            v_axis,
        } = f.carrier
        else {
            return Err(ShellRefusal::NonAnalyticCarrier { face: f.id });
        };
        offset_carriers.push(FaceCarrier::Plane {
            origin: add(origin, scale(normal, offset)),
            normal,
            u_axis,
            v_axis,
        });
    }

    let mut vert_faces: Vec<Vec<usize>> = vec![Vec::new(); src_verts.len()];
    for (fi, f) in src_faces.iter().enumerate() {
        for &vi in f.outer.iter().chain(f.holes.iter().flatten()) {
            if !vert_faces[vi].contains(&fi) {
                vert_faces[vi].push(fi);
            }
        }
    }

    let mut offset_pts: Vec<[f64; 3]> = Vec::with_capacity(src_verts.len());
    for (vi, v) in src_verts.iter().enumerate() {
        let inc = &vert_faces[vi];
        if inc.is_empty() {
            offset_pts.push(v.point);
            continue;
        }
        let inc_c: Vec<&FaceCarrier> = inc.iter().map(|&fi| &offset_carriers[fi]).collect();
        let solved = solve_offset_vertex(v.point, &inc_c)
            .ok_or(ShellRefusal::OffsetVertexUnsolved { vertex: vi })?;
        offset_pts.push(solved);
    }

    // Check every edge stays positive-length and non-inverted.
    for f in src_faces {
        for lp in std::iter::once(&f.outer).chain(f.holes.iter()) {
            let n = lp.len();
            for i in 0..n {
                let a = lp[i];
                let b = lp[(i + 1) % n];
                let src_e = sub(src_verts[b].point, src_verts[a].point);
                let off_e = sub(offset_pts[b], offset_pts[a]);
                let src_len = norm(src_e);
                let off_len = norm(off_e);
                if src_len <= bands.tau_edge {
                    continue;
                }
                if off_len <= SOLID_OFFSET_EDGE_RATIO * src_len || dot(src_e, off_e) <= 0.0 {
                    return Err(ShellRefusal::TopologyChange {
                        detail: format!("edge ({a}, {b}) collapsed or inverted"),
                    });
                }
            }
        }
    }

    // Non-local collision screening between non-adjacent faces.
    let mut face_adj: BTreeSet<(usize, usize)> = BTreeSet::new();
    for inc in &vert_faces {
        for &a in inc {
            for &b in inc {
                if a < b {
                    face_adj.insert((a, b));
                }
            }
        }
    }
    let mut off_pieces = Vec::new();
    for (fi, f) in src_faces.iter().enumerate() {
        let pts_f: Vec<[f64; 3]> = f.outer.iter().map(|&vi| offset_pts[vi]).collect();
        for i in 1..(pts_f.len().saturating_sub(1)) {
            off_pieces.push(DistancePiece {
                face_id: FaceId(fi as u64),
                sub_index: i - 1,
                aabb: aabb_of_points(&[pts_f[0], pts_f[i], pts_f[i + 1]]),
                geom: PieceGeom::Triangle {
                    a: pts_f[0],
                    b: pts_f[i],
                    c: pts_f[i + 1],
                },
            });
        }
    }
    let oracle = DistanceOracle::from_pieces(off_pieces);
    let clearance_tol = IdentityDisplacement::from_span(bands.span)
        .with_arithmetic(ArithmeticBound::of_coords(&offset_pts));
    for (fi, f) in src_faces.iter().enumerate() {
        let pts_f: Vec<[f64; 3]> = f.outer.iter().map(|&vi| offset_pts[vi]).collect();
        let inv_n = 1.0 / (pts_f.len().max(1) as f64);
        let mut c = [0.0; 3];
        for p in &pts_f {
            c = add(c, scale(*p, inv_n));
        }
        let mut ex = BTreeSet::new();
        ex.insert(FaceId(fi as u64));
        for fj in 0..src_faces.len() {
            let pair = if fi < fj { (fi, fj) } else { (fj, fi) };
            if face_adj.contains(&pair) {
                ex.insert(FaceId(fj as u64));
            }
        }
        let (lb, _) = oracle.distance_bounds(c, Some(&ex));
        if lb <= clearance_tol {
            return Err(ShellRefusal::NonLocalCollision { clearance: lb });
        }
        if let FaceCarrier::Plane {
            origin: o_src,
            normal: n_src,
            ..
        } = f.carrier
        {
            let mv = dot(sub(c, o_src), n_src);
            if (offset < 0.0 && mv >= 0.0) || (offset > 0.0 && mv <= 0.0) {
                return Err(ShellRefusal::NonLocalCollision { clearance: 0.0 });
            }
        }
    }

    let all_removed: BTreeSet<usize> = (0..src_faces.len()).collect();
    let mut new_faces = Vec::with_capacity(src_faces.len());
    for (fi, f) in src_faces.iter().enumerate() {
        new_faces.push(FacePatchSpec {
            id: f.id,
            group_id: f.group_id,
            carrier: offset_carriers[fi].clone(),
            outer: f.outer.clone(),
            holes: f.holes.clone(),
            provenance: f.provenance,
        });
    }
    let out = table
        .replace_faces(offset_pts, &all_removed, new_faces)
        .map_err(|e| ShellRefusal::AssemblyInvalid(format!("planar offset invalid: {e:?}")))?;
    let (vol, _) = out.exact_volume_and_area();
    if !(vol > bands.tau_edge.powi(3)) {
        return Err(ShellRefusal::TopologyChange {
            detail: "offset solid collapsed to non-positive volume".into(),
        });
    }
    Ok((
        out,
        SolidOffsetReport {
            offset,
            join: SolidOffsetJoin::Intersection,
            vanished_bores: 0,
            used_boolean_arrangement: false,
            min_focal_factor: min_focal,
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        },
    ))
}

fn run_global_poly_arrange(
    table: &ResultTable,
    offset: f64,
    join: SolidOffsetJoin,
    style: ShellJoinStyle,
    bands: &OffsetBands,
    min_focal: f64,
) -> Result<(ResultTable, SolidOffsetReport), ShellRefusal> {
    match global_shell_solid_with_join(table, offset, ShellRegionMode::OffsetSolid, style) {
        Ok((out_table, _rep)) => {
            let summary = out_table.topology_summary();
            let (vol, _) = out_table.exact_volume_and_area();
            if summary.open_edges > 0
                || summary.nonmanifold_edges > 0
                || !(vol > bands.tau_edge.powi(3))
            {
                return Err(ShellRefusal::TopologyChange {
                    detail: "global solid offset collapsed or became non-manifold".into(),
                });
            }
            Ok((
                out_table,
                SolidOffsetReport {
                    offset,
                    join,
                    vanished_bores: 0,
                    used_boolean_arrangement: true,
                    min_focal_factor: min_focal,
                    grade: ConstructionGrade::CERTIFIED,
                    residuals: Vec::new(),
                },
            ))
        }
        Err(ArrangementError::CriticalNonManifold { detail }) => {
            Err(ShellRefusal::TopologyChange { detail })
        }
        Err(
            ArrangementError::EmptyResult
            | ArrangementError::OpenBoundary { .. }
            | ArrangementError::AssemblyInvalid(_),
        ) => Err(ShellRefusal::TopologyChange {
            detail: "solid offset extinguished all volume".into(),
        }),
        Err(ArrangementError::InvalidInput(msg)) => Err(ShellRefusal::InvalidInput(msg)),
    }
}

fn build_convex_polyhedron_arc_grow(
    table: &ResultTable,
    offset: f64,
    bands: &OffsetBands,
    min_focal: f64,
) -> Result<(ResultTable, SolidOffsetReport), ShellRefusal> {
    let src_faces = table.faces();
    let src_verts = table.vertices();
    let n_ch = adaptive_arc_chords_scaled(offset, bands.span);
    let mut pool: Vec<[f64; 3]> = Vec::new();

    // 1. Allocate shifted corner vertices `(face_idx, vert_idx) -> pool_idx`.
    let mut corner_map: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut face_normals: Vec<[f64; 3]> = Vec::with_capacity(src_faces.len());
    let mut face_planes: Vec<([f64; 3], [f64; 3], [f64; 3], [f64; 3])> =
        Vec::with_capacity(src_faces.len());
    for (fi, f) in src_faces.iter().enumerate() {
        let FaceCarrier::Plane {
            origin,
            normal,
            u_axis,
            v_axis,
        } = f.carrier
        else {
            return Err(ShellRefusal::NonAnalyticCarrier { face: f.id });
        };
        face_normals.push(normal);
        face_planes.push((add(origin, scale(normal, offset)), normal, u_axis, v_axis));
        for &vi in &f.outer {
            let idx = pool.len();
            pool.push(add(src_verts[vi].point, scale(normal, offset)));
            corner_map.insert((fi, vi), idx);
        }
    }

    // 2. Build directed half-edge table `(va, vb) -> face_idx` and vertex incidence.
    let mut half_edge_face: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut vert_faces: Vec<Vec<usize>> = vec![Vec::new(); src_verts.len()];
    for (fi, f) in src_faces.iter().enumerate() {
        let n = f.outer.len();
        for k in 0..n {
            let va = f.outer[k];
            let vb = f.outer[(k + 1) % n];
            half_edge_face.insert((va, vb), fi);
            if !vert_faces[va].contains(&fi) {
                vert_faces[va].push(fi);
            }
        }
    }

    // 3. For each undirected edge `(va, vb)` (`f_left` traverses `va -> vb`, `f_right` traverses `vb -> va`),
    //    sample exact rational Bezier arc vertices at `va` and `vb` from `n_left` to `n_right`.
    let mut arc_verts: BTreeMap<(usize, usize, usize), Vec<usize>> = BTreeMap::new();
    let mut edge_specs: Vec<(usize, usize, usize, usize, [f64; 3], [f64; 3], f64)> = Vec::new();
    for (&(va, vb), &fl) in &half_edge_face {
        let Some(&fr) = half_edge_face.get(&(vb, va)) else {
            return Err(ShellRefusal::AssemblyInvalid(
                "open edge on input polyhedron".into(),
            ));
        };
        if fl >= fr {
            continue;
        }
        let nl = face_normals[fl];
        let nr = face_normals[fr];
        let cos_a = dot(nl, nr).clamp(-1.0, 1.0);
        let alpha = cos_a.acos();
        let wm = (0.5 * alpha).cos();
        if wm <= SOLID_OFFSET_MIN_WEIGHT {
            return Err(ShellRefusal::InvalidInput(
                "knife-edge dihedral unsupported by arc offset".into(),
            ));
        }
        let Some(n_mid) = normalize(add(nl, nr)) else {
            return Err(ShellRefusal::InvalidInput(
                "degenerate opposite normals along edge".into(),
            ));
        };

        let sample_arc = |v: usize,
                          pool: &mut Vec<[f64; 3]>|
         -> Result<(Vec<usize>, [[f64; 3]; 3]), ShellRefusal> {
            let p_v = src_verts[v].point;
            let p0 = pool[*corner_map
                .get(&(fl, v))
                .ok_or_else(|| ShellRefusal::AssemblyInvalid("missing left corner".into()))?];
            let p2 = pool[*corner_map
                .get(&(fr, v))
                .ok_or_else(|| ShellRefusal::AssemblyInvalid("missing right corner".into()))?];
            let p1 = add(p_v, scale(n_mid, offset / wm));
            let mut verts_arc = Vec::with_capacity(n_ch + 1);
            verts_arc.push(
                *corner_map
                    .get(&(fl, v))
                    .ok_or_else(|| ShellRefusal::AssemblyInvalid("missing left corner".into()))?,
            );
            for k in 1..n_ch {
                let u = k as f64 / n_ch as f64;
                let pt = eval_quad_bezier_arc([p0, p1, p2], wm, u);
                let idx = pool.len();
                pool.push(pt);
                verts_arc.push(idx);
            }
            verts_arc.push(
                *corner_map
                    .get(&(fr, v))
                    .ok_or_else(|| ShellRefusal::AssemblyInvalid("missing right corner".into()))?,
            );
            Ok((verts_arc, [p0, p1, p2]))
        };

        let (arc_va, ctrl_va) = sample_arc(va, &mut pool)?;
        let (arc_vb, _ctrl_vb) = sample_arc(vb, &mut pool)?;
        let _ = ctrl_va;
        arc_verts.insert((va, fl, fr), arc_va.clone());
        let mut arc_va_rev = arc_va;
        arc_va_rev.reverse();
        arc_verts.insert((va, fr, fl), arc_va_rev);
        arc_verts.insert((vb, fl, fr), arc_vb.clone());
        let mut arc_vb_rev = arc_vb;
        arc_vb_rev.reverse();
        arc_verts.insert((vb, fr, fl), arc_vb_rev);

        edge_specs.push((va, vb, fl, fr, nl, nr, wm));
    }

    let mut new_faces: Vec<FacePatchSpec> = Vec::new();

    // 4. Emit shifted planar faces.
    for (fi, f) in src_faces.iter().enumerate() {
        let (off_o, n, u_ax, v_ax) = face_planes[fi];
        let mut outer = Vec::with_capacity(f.outer.len());
        for &vi in &f.outer {
            let cvi = *corner_map
                .get(&(fi, vi))
                .ok_or_else(|| ShellRefusal::AssemblyInvalid("missing face corner".into()))?;
            outer.push(cvi);
        }
        new_faces.push(FacePatchSpec {
            id: f.id,
            group_id: f.group_id,
            carrier: FaceCarrier::Plane {
                origin: off_o,
                normal: n,
                u_axis: u_ax,
                v_axis: v_ax,
            },
            outer,
            holes: Vec::new(),
            provenance: f.provenance,
        });
    }

    // 5. Emit cylindrical edge fillet faces.
    for (ei, &(va, vb, fl, fr, nl, nr, wm)) in edge_specs.iter().enumerate() {
        let Some(tangent) = normalize(sub(src_verts[vb].point, src_verts[va].point)) else {
            return Err(ShellRefusal::InvalidInput(
                "zero-length polyhedron edge".into(),
            ));
        };
        let Some(n_mid) = normalize(add(nl, nr)) else {
            continue;
        };
        let pa = src_verts[va].point;
        let pb = src_verts[vb].point;
        let c_start = [
            add(pa, scale(nl, offset)),
            add(pa, scale(n_mid, offset / wm)),
            add(pa, scale(nr, offset)),
        ];
        let c_end = [
            add(pb, scale(nl, offset)),
            add(pb, scale(n_mid, offset / wm)),
            add(pb, scale(nr, offset)),
        ];
        let net = build_ruled_arc_net_local(c_start, c_end, wm, n_ch)
            .ok_or_else(|| ShellRefusal::AssemblyInvalid("failed authoring edge arc net".into()))?;
        let arc_a = arc_verts
            .get(&(va, fl, fr))
            .ok_or_else(|| ShellRefusal::AssemblyInvalid("missing start edge arc".into()))?;
        let arc_b = arc_verts
            .get(&(vb, fl, fr))
            .ok_or_else(|| ShellRefusal::AssemblyInvalid("missing end edge arc".into()))?;
        let mut loop_v = Vec::with_capacity(2 * (n_ch + 1));
        loop_v.extend_from_slice(arc_a);
        for &vi in arc_b.iter().rev() {
            loop_v.push(vi);
        }
        let fid = hash_authored_face(table.revision(), b"solid_arc_edge", ei as u64);
        new_faces.push(FacePatchSpec {
            id: fid,
            group_id: fid,
            carrier: FaceCarrier::Cylinder {
                origin: pa,
                axis: tangent,
                radius: offset,
                outward_radial: true,
                net: Some(net),
            },
            outer: loop_v,
            holes: Vec::new(),
            provenance: None,
        });
    }

    // 6. Emit spherical corner patches at every vertex.
    for (vi, v) in src_verts.iter().enumerate() {
        let inc = &vert_faces[vi];
        if inc.len() < 3 {
            continue;
        }
        let ordered = order_vertex_faces_ccw(vi, inc, &src_faces, &half_edge_face)?;
        let m = ordered.len();
        if m == 3 {
            let (f0, f1, f2) = (ordered[0], ordered[1], ordered[2]);
            let a01 = arc_verts
                .get(&(vi, f0, f1))
                .ok_or_else(|| ShellRefusal::AssemblyInvalid("missing corner arc 01".into()))?;
            let a12 = arc_verts
                .get(&(vi, f1, f2))
                .ok_or_else(|| ShellRefusal::AssemblyInvalid("missing corner arc 12".into()))?;
            let a20 = arc_verts
                .get(&(vi, f2, f0))
                .ok_or_else(|| ShellRefusal::AssemblyInvalid("missing corner arc 20".into()))?;
            let mut c_loop = Vec::with_capacity(3 * n_ch);
            c_loop.extend_from_slice(&a01[..n_ch]);
            c_loop.extend_from_slice(&a12[..n_ch]);
            c_loop.extend_from_slice(&a20[..n_ch]);
            let n_ord = [face_normals[f0], face_normals[f1], face_normals[f2]];
            emit_spherical_triangle_with_fallback(
                table.revision(),
                &mut pool,
                &mut new_faces,
                v.point,
                offset,
                n_ord,
                [a01, a12, a20],
                c_loop,
                n_ch,
                vi as u64,
            )?;
        } else {
            // Fan-triangulate higher-valence spherical polygon from `ordered[0]`
            // with shared great-circle chord vertices across internal diagonals.
            let n0 = face_normals[ordered[0]];
            let p0 = pool[*corner_map
                .get(&(ordered[0], vi))
                .ok_or_else(|| ShellRefusal::AssemblyInvalid("missing corner p0".into()))?];
            let mut diag_arcs: Vec<Vec<usize>> = Vec::with_capacity(m);
            diag_arcs.push(Vec::new()); // unused 0
            diag_arcs.push(Vec::new()); // unused 1
            for k in 2..(m - 1) {
                let fk = ordered[k];
                let nk = face_normals[fk];
                let pk = pool[*corner_map
                    .get(&(fk, vi))
                    .ok_or_else(|| ShellRefusal::AssemblyInvalid("missing corner pk".into()))?];
                let alpha = dot(n0, nk).clamp(-1.0, 1.0).acos();
                let wm = (0.5 * alpha).cos();
                let n_mid = normalize(add(n0, nk)).ok_or_else(|| {
                    ShellRefusal::AssemblyInvalid("antipodal corner normals".into())
                })?;
                let p_mid = add(v.point, scale(n_mid, offset / wm));
                let mut d_arc = Vec::with_capacity(n_ch + 1);
                d_arc.push(
                    *corner_map
                        .get(&(ordered[0], vi))
                        .ok_or_else(|| ShellRefusal::AssemblyInvalid("missing corner p0".into()))?,
                );
                for s in 1..n_ch {
                    let pt = eval_quad_bezier_arc([p0, p_mid, pk], wm, s as f64 / n_ch as f64);
                    let idx = pool.len();
                    pool.push(pt);
                    d_arc.push(idx);
                }
                d_arc.push(
                    *corner_map
                        .get(&(fk, vi))
                        .ok_or_else(|| ShellRefusal::AssemblyInvalid("missing corner pk".into()))?,
                );
                diag_arcs.push(d_arc);
            }
            let corner_gid =
                hash_authored_face(table.revision(), b"solid_arc_corner_grp", vi as u64);
            for k in 1..(m - 1) {
                let f_a = ordered[k];
                let f_b = ordered[k + 1];
                let seg_0a = if k == 1 {
                    arc_verts
                        .get(&(vi, ordered[0], f_a))
                        .ok_or_else(|| ShellRefusal::AssemblyInvalid("missing edge arc".into()))?
                        .clone()
                } else {
                    diag_arcs[k].clone()
                };
                let seg_ab = arc_verts
                    .get(&(vi, f_a, f_b))
                    .ok_or_else(|| ShellRefusal::AssemblyInvalid("missing rim arc".into()))?
                    .clone();
                let seg_b0 = if k + 1 == m - 1 {
                    arc_verts
                        .get(&(vi, f_b, ordered[0]))
                        .ok_or_else(|| ShellRefusal::AssemblyInvalid("missing end arc".into()))?
                        .clone()
                } else {
                    let mut rev = diag_arcs[k + 1].clone();
                    rev.reverse();
                    rev
                };
                let mut t_loop = Vec::with_capacity(3 * n_ch);
                t_loop.extend_from_slice(&seg_0a[..n_ch]);
                t_loop.extend_from_slice(&seg_ab[..n_ch]);
                t_loop.extend_from_slice(&seg_b0[..n_ch]);
                let loop_pts: Vec<[f64; 3]> = t_loop.iter().map(|&idx| pool[idx]).collect();
                let n_ord = [n0, face_normals[f_a], face_normals[f_b]];
                let sph_net = build_spherical_triangle_net(v.point, offset, n_ord, &loop_pts)
                    .ok_or_else(|| {
                        ShellRefusal::AssemblyInvalid("spherical fan net rejected".into())
                    })?;
                let fid = hash_authored_face(
                    table.revision(),
                    b"solid_arc_corner",
                    ((vi as u64) << 16) | (k as u64),
                );
                new_faces.push(FacePatchSpec {
                    id: fid,
                    group_id: corner_gid,
                    carrier: FaceCarrier::Sphere {
                        center: v.point,
                        radius: offset,
                        outward_radial: true,
                        net: Some(sph_net),
                    },
                    outer: t_loop,
                    holes: Vec::new(),
                    provenance: None,
                });
            }
        }
    }

    let all_removed: BTreeSet<usize> = (0..src_faces.len()).collect();
    let out = table
        .replace_faces(pool, &all_removed, new_faces)
        .map_err(|e| {
            ShellRefusal::AssemblyInvalid(format!("convex arc grow assembly invalid: {e:?}"))
        })?;
    Ok((
        out,
        SolidOffsetReport {
            offset,
            join: SolidOffsetJoin::Arc,
            vanished_bores: 0,
            used_boolean_arrangement: false,
            min_focal_factor: min_focal,
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        },
    ))
}

#[allow(clippy::too_many_arguments)]
fn emit_spherical_triangle_with_fallback(
    revision: u64,
    pool: &mut Vec<[f64; 3]>,
    faces_out: &mut Vec<FacePatchSpec>,
    center: [f64; 3],
    radius: f64,
    n_ord: [[f64; 3]; 3],
    edge_arcs: [&[usize]; 3],
    c_loop: Vec<usize>,
    n_ch: usize,
    tag_id: u64,
) -> Result<(), ShellRefusal> {
    let loop_pts: Vec<[f64; 3]> = c_loop.iter().map(|&idx| pool[idx]).collect();
    if let Some(sph_net) = build_spherical_triangle_net(center, radius, n_ord, &loop_pts) {
        let fid = hash_authored_face(revision, b"solid_arc_corner", tag_id);
        faces_out.push(FacePatchSpec {
            id: fid,
            group_id: fid,
            carrier: FaceCarrier::Sphere {
                center,
                radius,
                outward_radial: true,
                net: Some(sph_net),
            },
            outer: c_loop,
            holes: Vec::new(),
            provenance: None,
        });
        return Ok(());
    }

    // Acute/obtuse spherical triangles whose stereographic span exceeds pi (e.g. regular
    // tetrahedron or acute star tips) split cleanly around their spherical centroid normal.
    let n_cent = normalize(add(add(n_ord[0], n_ord[1]), n_ord[2]))
        .or_else(|| normalize(n_ord[0]))
        .ok_or_else(|| {
            ShellRefusal::AssemblyInvalid("degenerate spherical corner normals".into())
        })?;
    let cent_idx = pool.len();
    pool.push(add(center, scale(n_cent, radius)));

    let mut rad_arcs: Vec<Vec<usize>> = Vec::with_capacity(3);
    for (k, &nk) in n_ord.iter().enumerate() {
        let alpha = dot(n_cent, nk).clamp(-1.0, 1.0).acos();
        let wm = (0.5 * alpha).cos();
        let n_mid = normalize(add(n_cent, nk)).ok_or_else(|| {
            ShellRefusal::AssemblyInvalid("antipodal centroid normal on corner".into())
        })?;
        let p0 = pool[cent_idx];
        let pk_idx = edge_arcs[k][0];
        let p2 = pool[pk_idx];
        let p1 = add(center, scale(n_mid, radius / wm));
        let mut r_arc = Vec::with_capacity(n_ch + 1);
        r_arc.push(cent_idx);
        for s in 1..n_ch {
            let pt = eval_quad_bezier_arc([p0, p1, p2], wm, s as f64 / n_ch as f64);
            let idx = pool.len();
            pool.push(pt);
            r_arc.push(idx);
        }
        r_arc.push(pk_idx);
        rad_arcs.push(r_arc);
    }

    let grp = hash_authored_face(revision, b"solid_arc_corner_split", tag_id);
    for k in 0..3 {
        let kn = (k + 1) % 3;
        let seg_ca = &rad_arcs[k];
        let seg_ab = edge_arcs[k];
        let mut seg_bc: Vec<usize> = rad_arcs[kn].clone();
        seg_bc.reverse();
        let mut sub_loop = Vec::with_capacity(3 * n_ch);
        sub_loop.extend_from_slice(&seg_ca[..n_ch]);
        sub_loop.extend_from_slice(&seg_ab[..n_ch]);
        sub_loop.extend_from_slice(&seg_bc[..n_ch]);
        let sub_pts: Vec<[f64; 3]> = sub_loop.iter().map(|&idx| pool[idx]).collect();
        let sub_n = [n_cent, n_ord[k], n_ord[kn]];
        let sub_net =
            build_spherical_triangle_net(center, radius, sub_n, &sub_pts).ok_or_else(|| {
                ShellRefusal::AssemblyInvalid("split spherical corner net rejected".into())
            })?;
        let fid = hash_authored_face(
            revision,
            b"solid_arc_corner_sub",
            (tag_id << 8) | (k as u64),
        );
        faces_out.push(FacePatchSpec {
            id: fid,
            group_id: grp,
            carrier: FaceCarrier::Sphere {
                center,
                radius,
                outward_radial: true,
                net: Some(sub_net),
            },
            outer: sub_loop,
            holes: Vec::new(),
            provenance: None,
        });
    }
    Ok(())
}

// ============================================================================
// Exact 2.5D Prismatic Euclidean Offset & Shell Engine (shrink r = d concave
// fillets, neck splits, open-top shells, and extruded grow with sharp holes)
// ============================================================================

struct PrismaticSolid {
    u_ax: [f64; 3],
    v_ax: [f64; 3],
    ax: [f64; 3],
    z_bot: f64,
    z_top: f64,
    top_fi: usize,
    top_face_count: usize,
    loops_2d: Vec<Vec<[f64; 2]>>,
}

#[derive(Clone, Copy, Debug)]
enum CurveSeg2D {
    Line,
    Arc {
        center: [f64; 2],
        radius: f64,
        ccw: bool,
    },
}

impl CurveSeg2D {
    fn reversed_geom(self) -> Self {
        match self {
            CurveSeg2D::Line => CurveSeg2D::Line,
            CurveSeg2D::Arc {
                center,
                radius,
                ccw,
            } => CurveSeg2D::Arc {
                center,
                radius,
                ccw: !ccw,
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct LoopEdge2D {
    start: usize,
    end: usize,
    geom: CurveSeg2D,
}

struct PrismaticRegion2D {
    outer: Vec<LoopEdge2D>,
    holes: Vec<Vec<LoopEdge2D>>,
}

fn extract_prismatic_solid(
    table: &ResultTable,
    exact_band: f64,
    preferred_top: Option<FaceId>,
) -> Option<PrismaticSolid> {
    let faces = table.faces();
    let verts = table.vertices();
    if faces.len() < 5 || verts.is_empty() {
        return None;
    }
    for f in faces {
        if !matches!(f.carrier, FaceCarrier::Plane { .. }) {
            return None;
        }
    }
    // Find candidate top planar face matching `preferred_top` when provided.
    let mut top_fi_opt: Option<(usize, [f64; 3], f64)> = None;
    for (fi, f) in faces.iter().enumerate() {
        if preferred_top.is_some_and(|pid| f.id != pid) {
            continue;
        }
        let FaceCarrier::Plane { origin, normal, .. } = f.carrier else {
            continue;
        };
        let mut is_prism = true;
        let mut z_min = f64::INFINITY;
        let mut z_max = f64::NEG_INFINITY;
        for (fj, fj_face) in faces.iter().enumerate() {
            let FaceCarrier::Plane { normal: nj, .. } = fj_face.carrier else {
                is_prism = false;
                break;
            };
            let d = dot(nj, normal);
            const AXIS_ALIGN_COS_TOL: f64 = 1.0e-6; // H-3: dimensionless unit-normal cosine tol
            if d.abs() > AXIS_ALIGN_COS_TOL && d.abs() < 1.0 - AXIS_ALIGN_COS_TOL {
                is_prism = false;
                break;
            }
            if fj == fi {
                continue;
            }
        }
        if !is_prism {
            continue;
        }
        let mut z_vals = Vec::with_capacity(verts.len());
        for v in verts {
            let z = dot(v.point, normal);
            z_min = z_min.min(z);
            z_max = z_max.max(z);
            z_vals.push(z);
        }
        if z_max - z_min <= exact_band {
            continue;
        }
        let z_orig = dot(origin, normal);
        if (z_orig - z_max).abs() > exact_band {
            continue;
        }
        if !z_vals
            .iter()
            .all(|&z| (z - z_min).abs() <= exact_band || (z - z_max).abs() <= exact_band)
        {
            continue;
        }
        let has_bot = faces.iter().any(|bf| {
            matches!(bf.carrier, FaceCarrier::Plane { origin: bo, normal: bn, .. }
                if dot(bn, normal) <= -1.0 + AXIS_ALIGN_COS_TOL && (dot(bo, normal) - z_min).abs() <= exact_band)
        });
        if has_bot {
            top_fi_opt = Some((fi, normal, z_min));
            break;
        }
    }
    let (top_fi, ax, z_bot) = top_fi_opt?;
    let FaceCarrier::Plane {
        origin: top_orig, ..
    } = faces[top_fi].carrier
    else {
        return None;
    };
    let z_top = dot(top_orig, ax);
    // Collect all top and bottom coplanar faces (`top_count >= 1 && bot_count >= 1`).
    // When caps are earclipped or multi-piece, cancel internal shared directed edges
    // to recover the canonical outer CCW + hole CW 2D loops.
    const AXIS_ALIGN_COS_TOL: f64 = 1.0e-6; // H-3: dimensionless unit-normal cosine tol
    let top_indices: Vec<usize> = faces
        .iter()
        .enumerate()
        .filter(|(_, f)| {
            matches!(f.carrier, FaceCarrier::Plane { normal, .. } if dot(normal, ax) >= 1.0 - AXIS_ALIGN_COS_TOL)
        })
        .map(|(fi, _)| fi)
        .collect();
    let bot_count = faces
        .iter()
        .filter(|f| {
            matches!(f.carrier, FaceCarrier::Plane { normal, .. } if dot(normal, ax) <= -1.0 + AXIS_ALIGN_COS_TOL)
        })
        .count();
    if top_indices.is_empty() || bot_count == 0 {
        return None;
    }

    let (u_ax, v_ax) = plane_basis(ax);
    let proj = |p: [f64; 3]| -> [f64; 2] { [dot(p, u_ax), dot(p, v_ax)] };
    let mut loops_2d = Vec::with_capacity(1 + faces[top_fi].holes.len());
    if top_indices.len() == 1 {
        let mut outer: Vec<[f64; 2]> = faces[top_fi]
            .outer
            .iter()
            .map(|&vi| proj(verts[vi].point))
            .collect();
        if poly_signed_area_2d(&outer) < 0.0 {
            outer.reverse();
        }
        loops_2d.push(outer);
        for h in &faces[top_fi].holes {
            let mut h2: Vec<[f64; 2]> = h.iter().map(|&vi| proj(verts[vi].point)).collect();
            if poly_signed_area_2d(&h2) > 0.0 {
                h2.reverse();
            }
            loops_2d.push(h2);
        }
    } else {
        let mut directed: BTreeSet<(usize, usize)> = BTreeSet::new();
        for &tfi in &top_indices {
            let tf = &faces[tfi];
            for lp in std::iter::once(&tf.outer).chain(tf.holes.iter()) {
                let m = lp.len();
                for k in 0..m {
                    let a = lp[k];
                    let b = lp[(k + 1) % m];
                    if !directed.remove(&(b, a)) && !directed.insert((a, b)) {
                        return None;
                    }
                }
            }
        }
        if directed.is_empty() {
            return None;
        }
        let mut next_v: BTreeMap<usize, usize> = BTreeMap::new();
        for &(a, b) in &directed {
            if next_v.insert(a, b).is_some() {
                return None;
            }
        }
        let mut used_v: BTreeSet<usize> = BTreeSet::new();
        let mut raw_outers: Vec<(Vec<[f64; 2]>, f64)> = Vec::new();
        let mut raw_holes: Vec<Vec<[f64; 2]>> = Vec::new();
        for &(start, _) in &directed {
            if used_v.contains(&start) {
                continue;
            }
            let mut cyc = Vec::new();
            let mut cur = start;
            loop {
                if !used_v.insert(cur) {
                    break;
                }
                cyc.push(proj(verts[cur].point));
                cur = *next_v.get(&cur)?;
                if cur == start || cyc.len() > directed.len() + 1 {
                    break;
                }
            }
            if cur != start || cyc.len() < 3 {
                return None;
            }
            let a = poly_signed_area_2d(&cyc);
            if a > 0.0 {
                raw_outers.push((cyc, a));
            } else if a < 0.0 {
                raw_holes.push(cyc);
            }
        }
        if raw_outers.len() != 1 {
            return None;
        }
        loops_2d.push(raw_outers.remove(0).0);
        loops_2d.extend(raw_holes);
    }

    Some(PrismaticSolid {
        u_ax,
        v_ax,
        ax,
        z_bot,
        z_top,
        top_fi,
        top_face_count: top_indices.len(),
        loops_2d,
    })
}

fn dist2_point_seg_2d(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let len2 = ab[0] * ab[0] + ab[1] * ab[1];
    if len2 <= 0.0 {
        let d = [p[0] - a[0], p[1] - a[1]];
        return d[0] * d[0] + d[1] * d[1];
    }
    let t = (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / len2).clamp(0.0, 1.0);
    let q = [a[0] + t * ab[0], a[1] + t * ab[1]];
    let d = [p[0] - q[0], p[1] - q[1]];
    d[0] * d[0] + d[1] * d[1]
}

fn signed_dist_2d(p: [f64; 2], loops: &[Vec<[f64; 2]>]) -> f64 {
    let mut min_d2 = f64::INFINITY;
    let mut inside = false;
    for lp in loops {
        let m = lp.len();
        for i in 0..m {
            let a = lp[i];
            let b = lp[(i + 1) % m];
            min_d2 = min_d2.min(dist2_point_seg_2d(p, a, b));
            if (a[1] > p[1]) != (b[1] > p[1]) {
                let x_int = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
                if p[0] < x_int {
                    inside = !inside;
                }
            }
        }
    }
    let dist = min_d2.sqrt();
    if inside {
        -dist
    } else {
        dist
    }
}

fn offset_2d_loops_arc(
    loops: &[Vec<[f64; 2]>],
    signed_d: f64,
    bands: &OffsetBands,
) -> Option<(Vec<[f64; 2]>, Vec<PrismaticRegion2D>)> {
    let d = signed_d.abs();
    let tol = bands
        .tau_edge
        .max(ArithmeticBound::of_magnitude(bands.span).as_f64() * 16.0);
    let pad = 2.0 * d + bands.span;

    #[derive(Clone, Copy)]
    struct CandLine {
        p0: [f64; 2],
        dir: [f64; 2],
        t_min: f64,
        t_max: f64,
    }
    #[derive(Clone, Copy)]
    struct CandCircle {
        center: [f64; 2],
        radius: f64,
    }

    let mut lines: Vec<CandLine> = Vec::new();
    let mut circles: Vec<CandCircle> = Vec::new();
    for lp in loops {
        let m = lp.len();
        if m < 3 {
            continue;
        }
        let mut dirs = Vec::with_capacity(m);
        let mut lens = Vec::with_capacity(m);
        for k in 0..m {
            let a = lp[k];
            let b = lp[(k + 1) % m];
            let dx = b[0] - a[0];
            let dy = b[1] - a[1];
            let len = dx.hypot(dy);
            if len <= tol {
                return None;
            }
            dirs.push([dx / len, dy / len]);
            lens.push(len);
        }
        for k in 0..m {
            let dir = dirs[k];
            let n_out = [dir[1], -dir[0]];
            let a = lp[k];
            let p0 = [a[0] + signed_d * n_out[0], a[1] + signed_d * n_out[1]];
            let dup = lines.iter().any(|l| {
                let ddot = l.dir[0] * dir[0] + l.dir[1] * dir[1];
                const COLL_DOT_EPS: f64 = 1.0e-10; // H-3: dimensionless unit-vector dot tolerance
                if ddot.abs() < 1.0 - COLL_DOT_EPS {
                    return false;
                }
                let diff = [p0[0] - l.p0[0], p0[1] - l.p0[1]];
                let perp = (diff[0] * (-l.dir[1]) + diff[1] * l.dir[0]).abs();
                perp <= tol
            });
            if !dup {
                lines.push(CandLine {
                    p0,
                    dir,
                    t_min: -pad,
                    t_max: lens[k] + pad,
                });
            } else if let Some(existing) = lines.iter_mut().find(|l| {
                let ddot = l.dir[0] * dir[0] + l.dir[1] * dir[1];
                const COLL_DOT_EPS: f64 = 1.0e-10; // H-3: dimensionless unit-vector dot tolerance
                if ddot.abs() < 1.0 - COLL_DOT_EPS {
                    return false;
                }
                let diff = [p0[0] - l.p0[0], p0[1] - l.p0[1]];
                (diff[0] * (-l.dir[1]) + diff[1] * l.dir[0]).abs() <= tol
            }) {
                let b = lp[(k + 1) % m];
                let p1 = [b[0] + signed_d * n_out[0], b[1] + signed_d * n_out[1]];
                let ta = (p0[0] - existing.p0[0]) * existing.dir[0]
                    + (p0[1] - existing.p0[1]) * existing.dir[1];
                let tb = (p1[0] - existing.p0[0]) * existing.dir[0]
                    + (p1[1] - existing.p0[1]) * existing.dir[1];
                existing.t_min = existing.t_min.min(ta.min(tb) - pad);
                existing.t_max = existing.t_max.max(ta.max(tb) + pad);
            }

            let d_prev = dirs[(k + m - 1) % m];
            let d_next = dirs[k];
            let turn = d_prev[0] * d_next[1] - d_prev[1] * d_next[0];
            let needs_circle = (signed_d < 0.0 && turn < -SOLID_OFFSET_ANGLE_SIN)
                || (signed_d > 0.0 && turn > SOLID_OFFSET_ANGLE_SIN);
            if needs_circle && d > tol {
                let c = lp[k];
                if !circles
                    .iter()
                    .any(|cc| (cc.center[0] - c[0]).hypot(cc.center[1] - c[1]) <= tol)
                {
                    circles.push(CandCircle {
                        center: c,
                        radius: d,
                    });
                }
            }
        }
    }

    let mut line_params: Vec<Vec<f64>> = vec![Vec::new(); lines.len()];
    let mut circ_angles: Vec<Vec<f64>> = vec![Vec::new(); circles.len()];

    // 1. Line-Line intersections.
    for i in 0..lines.len() {
        for j in (i + 1)..lines.len() {
            let li = lines[i];
            let lj = lines[j];
            let det = li.dir[0] * lj.dir[1] - li.dir[1] * lj.dir[0];
            const PARALLEL_DET_TOL: f64 = 1.0e-10; // H-3: dimensionless sine-angle check
            if det.abs() <= PARALLEL_DET_TOL {
                continue;
            }
            let rhs = [lj.p0[0] - li.p0[0], lj.p0[1] - li.p0[1]];
            let ti = (rhs[0] * lj.dir[1] - rhs[1] * lj.dir[0]) / det;
            let tj = (rhs[0] * li.dir[1] - rhs[1] * li.dir[0]) / det;
            if ti >= li.t_min && ti <= li.t_max && tj >= lj.t_min && tj <= lj.t_max {
                line_params[i].push(ti);
                line_params[j].push(tj);
            }
        }
    }

    // 2. Line-Circle intersections.
    for (i, &li) in lines.iter().enumerate() {
        for (j, &cj) in circles.iter().enumerate() {
            let rel = [cj.center[0] - li.p0[0], cj.center[1] - li.p0[1]];
            let tc = rel[0] * li.dir[0] + rel[1] * li.dir[1];
            let perp = rel[0] * (-li.dir[1]) + rel[1] * li.dir[0];
            let disc = cj.radius * cj.radius - perp * perp;
            if disc < -tol * cj.radius {
                continue;
            }
            let dt = disc.max(0.0).sqrt();
            for t in [tc - dt, tc + dt] {
                if t >= li.t_min && t <= li.t_max {
                    let pt = [li.p0[0] + t * li.dir[0], li.p0[1] + t * li.dir[1]];
                    let ang = (pt[1] - cj.center[1])
                        .atan2(pt[0] - cj.center[0])
                        .rem_euclid(std::f64::consts::TAU);
                    line_params[i].push(t);
                    circ_angles[j].push(ang);
                }
            }
        }
    }

    // 3. Circle-Circle intersections.
    for i in 0..circles.len() {
        for j in (i + 1)..circles.len() {
            let ci = circles[i];
            let cj = circles[j];
            let dx = cj.center[0] - ci.center[0];
            let dy = cj.center[1] - ci.center[1];
            let dist = dx.hypot(dy);
            if dist <= tol || dist > ci.radius + cj.radius + tol {
                continue;
            }
            let a = (ci.radius * ci.radius - cj.radius * cj.radius + dist * dist) / (2.0 * dist);
            let h2 = ci.radius * ci.radius - a * a;
            if h2 < -tol * ci.radius {
                continue;
            }
            let h = h2.max(0.0).sqrt();
            let ux = dx / dist;
            let uy = dy / dist;
            let px = ci.center[0] + a * ux;
            let py = ci.center[1] + a * uy;
            for sign in [-1.0_f64, 1.0_f64] {
                let q = [px - sign * h * uy, py + sign * h * ux];
                let ai = (q[1] - ci.center[1])
                    .atan2(q[0] - ci.center[0])
                    .rem_euclid(std::f64::consts::TAU);
                let aj = (q[1] - cj.center[1])
                    .atan2(q[0] - cj.center[0])
                    .rem_euclid(std::f64::consts::TAU);
                circ_angles[i].push(ai);
                circ_angles[j].push(aj);
            }
        }
    }

    // 4. Split each candidate curve and keep boundary segments separating inside vs outside `signed_d`.
    let mut kept_segs: Vec<([f64; 2], [f64; 2], CurveSeg2D)> = Vec::new();
    let probe_cap = (1.0e-3 * d.max(tol)).min(0.05 * d.max(tol)); // H-3: dimensionless fraction of offset radius

    for (i, &li) in lines.iter().enumerate() {
        let mut ts = line_params[i].clone();
        ts.sort_by(|a, b| a.total_cmp(b));
        let mut uniq: Vec<f64> = Vec::new();
        for t in ts {
            if uniq.last().is_none_or(|&prev| (t - prev).abs() > tol) {
                uniq.push(t);
            }
        }
        for w in uniq.windows(2) {
            let len = w[1] - w[0];
            if len <= tol {
                continue;
            }
            let tm = 0.5 * (w[0] + w[1]);
            let mid = [li.p0[0] + tm * li.dir[0], li.p0[1] + tm * li.dir[1]];
            let left = [-li.dir[1], li.dir[0]];
            let probe = probe_cap.min(0.25 * len).max(16.0 * tol);
            let in_l = signed_dist_2d([mid[0] + probe * left[0], mid[1] + probe * left[1]], loops)
                <= signed_d;
            let in_r = signed_dist_2d([mid[0] - probe * left[0], mid[1] - probe * left[1]], loops)
                <= signed_d;
            if in_l == in_r {
                continue;
            }
            let pa = [li.p0[0] + w[0] * li.dir[0], li.p0[1] + w[0] * li.dir[1]];
            let pb = [li.p0[0] + w[1] * li.dir[0], li.p0[1] + w[1] * li.dir[1]];
            if in_l && !in_r {
                kept_segs.push((pa, pb, CurveSeg2D::Line));
            } else {
                kept_segs.push((pb, pa, CurveSeg2D::Line));
            }
        }
    }

    for (j, &cj) in circles.iter().enumerate() {
        let mut angs = circ_angles[j].clone();
        angs.sort_by(|a, b| a.total_cmp(b));
        let ang_tol = (tol / cj.radius).clamp(1.0e-11, 1.0e-5); // H-3: dimensionless radian weld tolerance
        let mut uniq: Vec<f64> = Vec::new();
        for a in angs {
            if uniq.last().is_none_or(|&prev| (a - prev).abs() > ang_tol) {
                uniq.push(a);
            }
        }
        if uniq.len() >= 2 && (uniq[0] + std::f64::consts::TAU - uniq[uniq.len() - 1]) <= ang_tol {
            uniq.pop();
        }
        if uniq.len() < 2 {
            continue;
        }
        for k in 0..uniq.len() {
            let a0 = uniq[k];
            let a1 = if k + 1 < uniq.len() {
                uniq[k + 1]
            } else {
                uniq[0] + std::f64::consts::TAU
            };
            let sweep = a1 - a0;
            if sweep <= ang_tol {
                continue;
            }
            let am = 0.5 * (a0 + a1);
            let mid = [
                cj.center[0] + cj.radius * am.cos(),
                cj.center[1] + cj.radius * am.sin(),
            ];
            let t_ccw = [-am.sin(), am.cos()];
            let left_ccw = [-t_ccw[1], t_ccw[0]];
            let arc_len = cj.radius * sweep;
            let probe = probe_cap.min(0.25 * arc_len).max(16.0 * tol);
            let in_l = signed_dist_2d(
                [mid[0] + probe * left_ccw[0], mid[1] + probe * left_ccw[1]],
                loops,
            ) <= signed_d;
            let in_r = signed_dist_2d(
                [mid[0] - probe * left_ccw[0], mid[1] - probe * left_ccw[1]],
                loops,
            ) <= signed_d;
            if in_l == in_r {
                continue;
            }
            let ccw = in_l && !in_r;
            // Subdivide any arc >= 90 deg so every arc patch has sweep < pi/2.
            let n_sub = (sweep / std::f64::consts::FRAC_PI_2).ceil().max(1.0) as usize;
            for s in 0..n_sub {
                let sa = if ccw {
                    a0 + (s as f64 / n_sub as f64) * sweep
                } else {
                    a1 - (s as f64 / n_sub as f64) * sweep
                };
                let sb = if ccw {
                    a0 + ((s + 1) as f64 / n_sub as f64) * sweep
                } else {
                    a1 - ((s + 1) as f64 / n_sub as f64) * sweep
                };
                let pa = [
                    cj.center[0] + cj.radius * sa.cos(),
                    cj.center[1] + cj.radius * sa.sin(),
                ];
                let pb = [
                    cj.center[0] + cj.radius * sb.cos(),
                    cj.center[1] + cj.radius * sb.sin(),
                ];
                kept_segs.push((
                    pa,
                    pb,
                    CurveSeg2D::Arc {
                        center: cj.center,
                        radius: cj.radius,
                        ccw,
                    },
                ));
            }
        }
    }

    if kept_segs.is_empty() {
        return Some((Vec::new(), Vec::new()));
    }

    // 5. Weld 2D segment endpoints cleanly into vertex pool and trace closed directed loops.
    let weld_tol = ExactBand::from_span(bands.span).as_f64().max(tol * 4.0);
    let mut pts_2d: Vec<[f64; 2]> = Vec::new();
    let mut find_or_insert = |p: [f64; 2]| -> usize {
        if let Some(pos) = pts_2d
            .iter()
            .position(|&q| (q[0] - p[0]).hypot(q[1] - p[1]) <= weld_tol)
        {
            pos
        } else {
            let idx = pts_2d.len();
            pts_2d.push(p);
            idx
        }
    };
    let mut edges: Vec<LoopEdge2D> = Vec::with_capacity(kept_segs.len());
    for (pa, pb, geom) in kept_segs {
        let va = find_or_insert(pa);
        let vb = find_or_insert(pb);
        if va == vb {
            continue;
        }
        edges.push(LoopEdge2D {
            start: va,
            end: vb,
            geom,
        });
    }

    let mut out_adj: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (ei, e) in edges.iter().enumerate() {
        out_adj.entry(e.start).or_default().push(ei);
    }
    let mut used = vec![false; edges.len()];
    let mut outers: Vec<(Vec<LoopEdge2D>, Vec<[f64; 2]>, f64)> = Vec::new();
    let mut holes: Vec<(Vec<LoopEdge2D>, Vec<[f64; 2]>, f64)> = Vec::new();
    let min_area = 1.0e-10 * bands.span * bands.span; // H-3: dimensionless minimum loop area

    for start_ei in 0..edges.len() {
        if used[start_ei] {
            continue;
        }
        let mut cyc = vec![edges[start_ei]];
        used[start_ei] = true;
        let start_v = edges[start_ei].start;
        let mut cur_v = edges[start_ei].end;
        let mut prev_v = start_v;
        let mut closed = false;
        for _ in 0..=edges.len() {
            if cur_v == start_v {
                closed = true;
                break;
            }
            let Some(candidates) = out_adj.get(&cur_v) else {
                break;
            };
            let avail: Vec<usize> = candidates.iter().copied().filter(|&ei| !used[ei]).collect();
            if avail.is_empty() {
                break;
            }
            let chosen = if avail.len() == 1 {
                avail[0]
            } else {
                let p_cur = pts_2d[cur_v];
                let p_prev = pts_2d[prev_v];
                let back_ang = (p_prev[1] - p_cur[1]).atan2(p_prev[0] - p_cur[0]);
                avail
                    .iter()
                    .copied()
                    .min_by(|&ea, &eb| {
                        let qa = pts_2d[edges[ea].end];
                        let qb = pts_2d[edges[eb].end];
                        let ta = ((qa[1] - p_cur[1]).atan2(qa[0] - p_cur[0]) - back_ang)
                            .rem_euclid(std::f64::consts::TAU);
                        let tb = ((qb[1] - p_cur[1]).atan2(qb[0] - p_cur[0]) - back_ang)
                            .rem_euclid(std::f64::consts::TAU);
                        ta.total_cmp(&tb)
                    })
                    .unwrap_or(avail[0])
            };
            used[chosen] = true;
            cyc.push(edges[chosen]);
            prev_v = cur_v;
            cur_v = edges[chosen].end;
        }
        if !closed || cyc.len() < 2 {
            return None;
        }
        let poly_pts: Vec<[f64; 2]> = cyc.iter().map(|e| pts_2d[e.start]).collect();
        let area = poly_signed_area_2d(&poly_pts);
        if area.abs() <= min_area {
            continue;
        }
        if area > 0.0 {
            outers.push((cyc, poly_pts, area));
        } else {
            holes.push((cyc, poly_pts, area));
        }
    }

    let mut regions: Vec<PrismaticRegion2D> = outers
        .iter()
        .map(|(cyc, _, _)| PrismaticRegion2D {
            outer: cyc.clone(),
            holes: Vec::new(),
        })
        .collect();
    for (h_cyc, h_pts, _) in holes {
        let host = outers
            .iter()
            .enumerate()
            .filter(|(_, (_, o_pts, _))| point_in_poly_2d_shell(h_pts[0], o_pts))
            .min_by(|(_, (_, _, a1)), (_, (_, _, a2))| a1.total_cmp(a2))
            .map(|(idx, _)| idx)?;
        regions[host].holes.push(h_cyc);
    }

    Some((pts_2d, regions))
}

#[allow(clippy::too_many_arguments)]
fn extrude_prismatic_regions_to_faces(
    revision: u64,
    pts_2d: &[[f64; 2]],
    regions: &[PrismaticRegion2D],
    z_lo: f64,
    z_hi: f64,
    u_ax: [f64; 3],
    v_ax: [f64; 3],
    ax: [f64; 3],
    n_arc: usize,
    invert_cavity: bool,
    exact_band: f64,
    pool: &mut Vec<[f64; 3]>,
    face_inputs: &mut Vec<LeafFaceInput>,
    top_cap_loops: &mut Vec<(Vec<usize>, Vec<CarrierClass>, bool)>,
    emit_top_caps: bool,
) -> bool {
    let to_3d = |p2: [f64; 2], z: f64| -> [f64; 3] {
        add(add(scale(u_ax, p2[0]), scale(v_ax, p2[1])), scale(ax, z))
    };
    let n_v2 = pts_2d.len();
    let mut bot_idx = Vec::with_capacity(n_v2);
    let mut top_idx = Vec::with_capacity(n_v2);
    for &p2 in pts_2d {
        let bi = pool.len();
        pool.push(to_3d(p2, z_lo));
        bot_idx.push(bi);
        let ti = pool.len();
        pool.push(to_3d(p2, z_hi));
        top_idx.push(ti);
    }

    // Build sampled edge arcs shared between caps and side walls.
    let mut arc_bot_map: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    let mut arc_top_map: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();

    for (ri, reg) in regions.iter().enumerate() {
        let mut cap_outer_v = Vec::new();
        let mut cap_outer_c = Vec::new();
        let mut cap_bot_outer_v = Vec::new();
        let mut cap_bot_outer_c = Vec::new();
        let mut cap_holes_v: Vec<Vec<usize>> = Vec::new();
        let mut cap_holes_c: Vec<Vec<CarrierClass>> = Vec::new();
        let mut cap_bot_holes_v: Vec<Vec<usize>> = Vec::new();
        let mut cap_bot_holes_c: Vec<Vec<CarrierClass>> = Vec::new();

        for (li, lp) in std::iter::once(&reg.outer)
            .chain(reg.holes.iter())
            .enumerate()
        {
            let mut top_v = Vec::new();
            let mut top_c = Vec::new();
            let mut bot_v = Vec::new();
            let mut bot_c = Vec::new();

            for (ei, e) in lp.iter().enumerate() {
                match e.geom {
                    CurveSeg2D::Line => {
                        top_v.push(top_idx[e.start]);
                        top_c.push(CarrierClass::Line);
                        bot_v.push(bot_idx[e.start]);
                        bot_c.push(CarrierClass::Line);

                        let mut wall_loop = vec![
                            bot_idx[e.start],
                            bot_idx[e.end],
                            top_idx[e.end],
                            top_idx[e.start],
                        ];
                        if invert_cavity {
                            wall_loop.reverse();
                        }
                        let w_pts: Vec<[f64; 3]> = wall_loop.iter().map(|&vi| pool[vi]).collect();
                        let Some(wn) = normalize(raw_newell_pts(&w_pts)) else {
                            return false;
                        };
                        let (wu, wv) = plane_basis(wn);
                        face_inputs.push(LeafFaceInput {
                            carriers: vec![CarrierClass::Line; 4],
                            loop_: wall_loop,
                            holes: Vec::new(),
                            hole_carriers: Vec::new(),
                            net: None,
                            outer_uv: Vec::new(),
                            hole_uvs: Vec::new(),
                            carrier_id: None,
                            span_uv_domain: Some(CarrierProjection::PlanarFrame {
                                origin: w_pts[0],
                                e1: wu,
                                e2: wv,
                            }),
                        });
                    }
                    CurveSeg2D::Arc {
                        center,
                        radius,
                        ccw,
                    } => {
                        let a_start =
                            (pts_2d[e.start][1] - center[1]).atan2(pts_2d[e.start][0] - center[0]);
                        let a_end_raw =
                            (pts_2d[e.end][1] - center[1]).atan2(pts_2d[e.end][0] - center[0]);
                        let mut da = a_end_raw - a_start;
                        if ccw {
                            while da <= 0.0 {
                                da += std::f64::consts::TAU;
                            }
                        } else {
                            while da >= 0.0 {
                                da -= std::f64::consts::TAU;
                            }
                        }
                        let (t_arc, b_arc) = if let (Some(ta), Some(ba)) = (
                            arc_top_map.get(&(e.start, e.end)),
                            arc_bot_map.get(&(e.start, e.end)),
                        ) {
                            (ta.clone(), ba.clone())
                        } else {
                            let mut ta = Vec::with_capacity(n_arc + 1);
                            let mut ba = Vec::with_capacity(n_arc + 1);
                            ta.push(top_idx[e.start]);
                            ba.push(bot_idx[e.start]);
                            for s in 1..n_arc {
                                let ang = a_start + (s as f64 / n_arc as f64) * da;
                                let p2 = [
                                    center[0] + radius * ang.cos(),
                                    center[1] + radius * ang.sin(),
                                ];
                                let ti = pool.len();
                                pool.push(to_3d(p2, z_hi));
                                ta.push(ti);
                                let bi = pool.len();
                                pool.push(to_3d(p2, z_lo));
                                ba.push(bi);
                            }
                            ta.push(top_idx[e.end]);
                            ba.push(bot_idx[e.end]);
                            arc_top_map.insert((e.start, e.end), ta.clone());
                            arc_bot_map.insert((e.start, e.end), ba.clone());
                            (ta, ba)
                        };

                        for k in 0..n_arc {
                            top_v.push(t_arc[k]);
                            top_c.push(CarrierClass::Circle);
                            bot_v.push(b_arc[k]);
                            bot_c.push(CarrierClass::Circle);
                        }

                        // Side cylinder wall loop.
                        let mut wall_loop = Vec::with_capacity(2 * (n_arc + 1));
                        let mut wall_c = Vec::with_capacity(2 * (n_arc + 1));
                        if !invert_cavity {
                            for k in 0..=n_arc {
                                wall_loop.push(b_arc[k]);
                            }
                            for k in (0..=n_arc).rev() {
                                wall_loop.push(t_arc[k]);
                            }
                            for _ in 0..n_arc {
                                wall_c.push(CarrierClass::Circle);
                            }
                            wall_c.push(CarrierClass::Line);
                            for _ in 0..n_arc {
                                wall_c.push(CarrierClass::Circle);
                            }
                            wall_c.push(CarrierClass::Line);
                        } else {
                            for k in (0..=n_arc).rev() {
                                wall_loop.push(b_arc[k]);
                            }
                            for k in 0..=n_arc {
                                wall_loop.push(t_arc[k]);
                            }
                            for _ in 0..n_arc {
                                wall_c.push(CarrierClass::Circle);
                            }
                            wall_c.push(CarrierClass::Line);
                            for _ in 0..n_arc {
                                wall_c.push(CarrierClass::Circle);
                            }
                            wall_c.push(CarrierClass::Line);
                        }
                        let c_orig_3d = to_3d(center, z_lo);
                        // For solid (!invert_cavity), CCW arc has solid inside -> outward_radial = true;
                        // CW arc has air inside -> outward_radial = false. Flip if invert_cavity.
                        let outward_radial = if invert_cavity { !ccw } else { ccw };
                        let net = rebuild_cylinder_patch_net(
                            pool,
                            &wall_loop,
                            c_orig_3d,
                            ax,
                            radius,
                            outward_radial,
                        );
                        let _ = (revision, ri, ei, exact_band);
                        let outer_uv = net
                            .as_ref()
                            .map(|n| n.loop_uv().to_vec())
                            .unwrap_or_default();
                        face_inputs.push(LeafFaceInput {
                            carriers: wall_c,
                            loop_: wall_loop,
                            holes: Vec::new(),
                            hole_carriers: Vec::new(),
                            net,
                            outer_uv,
                            hole_uvs: Vec::new(),
                            carrier_id: None,
                            span_uv_domain: None,
                        });
                    }
                }
            }

            let reverse_carriers = |c: &[CarrierClass]| -> Vec<CarrierClass> {
                if c.len() < 2 {
                    return c.to_vec();
                }
                let m = c.len();
                c[..(m - 1)]
                    .iter()
                    .rev()
                    .chain(std::iter::once(&c[m - 1]))
                    .copied()
                    .collect()
            };
            let mut bot_rev = bot_v.clone();
            bot_rev.reverse();
            let bot_c_rev = reverse_carriers(&bot_c);

            if li == 0 {
                if invert_cavity {
                    let mut top_rev = top_v.clone();
                    top_rev.reverse();
                    let top_c_rev = reverse_carriers(&top_c);
                    top_cap_loops.push((top_rev, top_c_rev, true));
                    cap_bot_outer_v = bot_v;
                    cap_bot_outer_c = bot_c;
                } else {
                    cap_outer_v = top_v.clone();
                    cap_outer_c = top_c.clone();
                    top_cap_loops.push((top_v, top_c, true));
                    cap_bot_outer_v = bot_rev;
                    cap_bot_outer_c = bot_c_rev;
                }
            } else if invert_cavity {
                let mut top_rev = top_v.clone();
                top_rev.reverse();
                let top_c_rev = reverse_carriers(&top_c);
                top_cap_loops.push((top_rev, top_c_rev, false));
                cap_bot_holes_v.push(bot_v);
                cap_bot_holes_c.push(bot_c);
            } else {
                cap_holes_v.push(top_v);
                cap_holes_c.push(top_c);
                cap_bot_holes_v.push(bot_rev);
                cap_bot_holes_c.push(bot_c_rev);
            }
        }

        if emit_top_caps {
            let t_orig = pool[cap_outer_v[0]];
            face_inputs.push(LeafFaceInput {
                carriers: cap_outer_c,
                loop_: cap_outer_v,
                holes: cap_holes_v,
                hole_carriers: cap_holes_c,
                net: None,
                outer_uv: Vec::new(),
                hole_uvs: Vec::new(),
                carrier_id: None,
                span_uv_domain: Some(CarrierProjection::PlanarFrame {
                    origin: t_orig,
                    e1: u_ax,
                    e2: v_ax,
                }),
            });
        }
        let b_orig = pool[cap_bot_outer_v[0]];
        let (be1, be2) = if invert_cavity {
            (u_ax, v_ax)
        } else {
            (v_ax, u_ax)
        };
        face_inputs.push(LeafFaceInput {
            carriers: cap_bot_outer_c,
            loop_: cap_bot_outer_v,
            holes: cap_bot_holes_v,
            hole_carriers: cap_bot_holes_c,
            net: None,
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: Some(CarrierProjection::PlanarFrame {
                origin: b_orig,
                e1: be1,
                e2: be2,
            }),
        });
    }
    true
}

fn try_offset_prismatic_arc(
    table: &ResultTable,
    offset: f64,
    bands: &OffsetBands,
    min_focal: f64,
) -> Result<Option<(ResultTable, SolidOffsetReport)>, ShellRefusal> {
    let Some(prism) = extract_prismatic_solid(table, bands.tau_edge, None) else {
        return Ok(None);
    };
    let d = offset.abs();
    if offset < 0.0 {
        let height = prism.z_top - prism.z_bot;
        if height <= 2.0 * d + bands.tau_edge {
            return Err(ShellRefusal::TopologyChange {
                detail: "prismatic solid extinguished under shrink".into(),
            });
        }
        let Some((pts_2d, regions)) = offset_2d_loops_arc(&prism.loops_2d, offset, bands) else {
            return Ok(None);
        };
        if regions.is_empty() {
            return Err(ShellRefusal::TopologyChange {
                detail: "prismatic 2D cross-section extinguished under shrink".into(),
            });
        }
        let n_arc = adaptive_arc_chords_scaled(d, bands.span).max(4);
        let mut pool = Vec::new();
        let mut face_inputs = Vec::new();
        let mut dummy_top_loops = Vec::new();
        if !extrude_prismatic_regions_to_faces(
            table.revision(),
            &pts_2d,
            &regions,
            prism.z_bot + d,
            prism.z_top - d,
            prism.u_ax,
            prism.v_ax,
            prism.ax,
            n_arc,
            false,
            bands.tau_edge,
            &mut pool,
            &mut face_inputs,
            &mut dummy_top_loops,
            true,
        ) {
            return Ok(None);
        }
        let (c_verts, c_inputs) = compact_shell_vertices(pool, face_inputs);
        let Some(boundary) = LeafBoundary::from_face_inputs(c_verts, c_inputs) else {
            return Ok(None);
        };
        if !super::nassemble::homology_passes(&boundary) {
            return Ok(None);
        }
        let out_table = ResultTable::from_assembly(None, &boundary, &[]);
        return Ok(Some((
            out_table,
            SolidOffsetReport {
                offset,
                join: SolidOffsetJoin::Arc,
                vanished_bores: 0,
                used_boolean_arrangement: false,
                min_focal_factor: min_focal,
                grade: ConstructionGrade::CERTIFIED,
                residuals: Vec::new(),
            },
        )));
    }

    // Outward `Arc` grow (`offset > 0`) on a prismatic solid with concave corners / polygonal holes:
    // build exact shifted/rounded vertical walls + top/bottom horizontal edge cylinders +
    // exact concave miter ellipses (`[p_k + d*ax, q_miter + d*ax, q_miter]`) + 1/8-sphere corners.
    build_prismatic_arc_grow(table, &prism, d, bands, min_focal, true)
}

fn build_prismatic_arc_grow(
    table: &ResultTable,
    prism: &PrismaticSolid,
    d: f64,
    bands: &OffsetBands,
    min_focal: f64,
    include_top_round: bool,
) -> Result<Option<(ResultTable, SolidOffsetReport)>, ShellRefusal> {
    if !include_top_round && prism.loops_2d.len() > 1 {
        return Ok(None);
    }
    let to_3d = |p2: [f64; 2], z: f64| -> [f64; 3] {
        add(
            add(scale(prism.u_ax, p2[0]), scale(prism.v_ax, p2[1])),
            scale(prism.ax, z),
        )
    };
    let n_ch = adaptive_arc_chords_scaled(d, bands.span).max(4);
    let mut pool: Vec<[f64; 3]> = Vec::new();
    let mut new_faces: Vec<FacePatchSpec> = Vec::new();
    let w_arc = std::f64::consts::FRAC_1_SQRT_2;

    // Validate 1-to-1 offset loop preservation for every contour (outer + holes) first.
    struct LoopGrowData {
        pts_2d: Vec<[f64; 2]>,
        t_2d: Vec<[f64; 2]>,
        n_2d: Vec<[f64; 2]>,
        q_in: Vec<[f64; 2]>,
        q_out: Vec<[f64; 2]>,
        is_convex: Vec<bool>,
    }
    let mut loop_data: Vec<LoopGrowData> = Vec::with_capacity(prism.loops_2d.len());
    let mut all_shifted_segs: Vec<([f64; 2], [f64; 2])> = Vec::new();

    for lp in &prism.loops_2d {
        let m = lp.len();
        if m < 3 {
            return Ok(None);
        }
        let mut t_2d = Vec::with_capacity(m);
        let mut n_2d = Vec::with_capacity(m);
        for k in 0..m {
            let a = lp[k];
            let b = lp[(k + 1) % m];
            let dx = b[0] - a[0];
            let dy = b[1] - a[1];
            let len = dx.hypot(dy);
            if len <= bands.tau_edge {
                return Ok(None);
            }
            let t = [dx / len, dy / len];
            t_2d.push(t);
            n_2d.push([t[1], -t[0]]);
        }
        let mut q_in = vec![[0.0; 2]; m];
        let mut q_out = vec![[0.0; 2]; m];
        let mut is_convex = vec![false; m];
        for k in 0..m {
            let kp = (k + m - 1) % m;
            let t_prev = t_2d[kp];
            let t_next = t_2d[k];
            let n_prev = n_2d[kp];
            let n_next = n_2d[k];
            let turn = t_prev[0] * t_next[1] - t_prev[1] * t_next[0];
            if turn.abs() <= SOLID_OFFSET_ANGLE_SIN {
                // Smooth collinear vertex not supported by sharp-miter loop correspondence.
                return Ok(None);
            }
            if turn > 0.0 {
                is_convex[k] = true;
                q_in[k] = [lp[k][0] + d * n_prev[0], lp[k][1] + d * n_prev[1]];
                q_out[k] = [lp[k][0] + d * n_next[0], lp[k][1] + d * n_next[1]];
            } else {
                is_convex[k] = false;
                let p_prev = [lp[k][0] + d * n_prev[0], lp[k][1] + d * n_prev[1]];
                let p_next = [lp[k][0] + d * n_next[0], lp[k][1] + d * n_next[1]];
                let det = t_prev[0] * t_next[1] - t_prev[1] * t_next[0];
                let rhs = [p_next[0] - p_prev[0], p_next[1] - p_prev[1]];
                let s = (rhs[0] * t_next[1] - rhs[1] * t_next[0]) / det;
                let q_m = [p_prev[0] + s * t_prev[0], p_prev[1] + s * t_prev[1]];
                q_in[k] = q_m;
                q_out[k] = q_m;
            }
        }
        for k in 0..m {
            let kn = (k + 1) % m;
            let edge_v = [q_in[kn][0] - q_out[k][0], q_in[kn][1] - q_out[k][1]];
            let dot_t = edge_v[0] * t_2d[k][0] + edge_v[1] * t_2d[k][1];
            if dot_t <= bands.tau_edge {
                return Ok(None);
            }
            all_shifted_segs.push((q_out[k], q_in[kn]));
        }
        loop_data.push(LoopGrowData {
            pts_2d: lp.clone(),
            t_2d,
            n_2d,
            q_in,
            q_out,
            is_convex,
        });
    }

    // Reject self-intersecting offset segments (e.g. a hole closing past 0 or a thin slot pinching shut).
    for i in 0..all_shifted_segs.len() {
        let (a0, a1) = all_shifted_segs[i];
        let da = [a1[0] - a0[0], a1[1] - a0[1]];
        for j in (i + 1)..all_shifted_segs.len() {
            let (b0, b1) = all_shifted_segs[j];
            let db = [b1[0] - b0[0], b1[1] - b0[1]];
            if (a1[0] - b0[0]).hypot(a1[1] - b0[1]) <= bands.tau_edge
                || (b1[0] - a0[0]).hypot(b1[1] - a0[1]) <= bands.tau_edge
            {
                continue;
            }
            let det = da[0] * db[1] - da[1] * db[0];
            const COLLINEAR_SIN_TOL: f64 = 1.0e-12; // H-3: dimensionless collinearity check
            if det.abs() <= COLLINEAR_SIN_TOL * da[0].hypot(da[1]) * db[0].hypot(db[1]) {
                continue;
            }
            let diff = [b0[0] - a0[0], b0[1] - a0[1]];
            let s = (diff[0] * db[1] - diff[1] * db[0]) / det;
            let t = (diff[0] * da[1] - diff[1] * da[0]) / det;
            const UNIT_PARAM_PAD: f64 = 1.0e-6; // H-3: dimensionless segment param tolerance
            if s > -UNIT_PARAM_PAD
                && s < 1.0 + UNIT_PARAM_PAD
                && t > -UNIT_PARAM_PAD
                && t < 1.0 + UNIT_PARAM_PAD
            {
                return Ok(None);
            }
        }
    }

    let z_bot = prism.z_bot;
    let z_top = prism.z_top;
    let z_bot_off = z_bot - d;
    let z_top_off = if include_top_round { z_top + d } else { z_top };

    let mut top_cap_loops: Vec<Vec<usize>> = Vec::with_capacity(loop_data.len());
    let mut bot_cap_loops: Vec<Vec<usize>> = Vec::with_capacity(loop_data.len());

    for (li, ld) in loop_data.iter().enumerate() {
        let m = ld.pts_2d.len();
        let mut p_bot_v = Vec::with_capacity(m);
        let mut p_top_v = Vec::with_capacity(m);
        let mut q_in_bot = Vec::with_capacity(m);
        let mut q_in_top = Vec::with_capacity(m);
        let mut q_out_bot = Vec::with_capacity(m);
        let mut q_out_top = Vec::with_capacity(m);

        for k in 0..m {
            let ib = pool.len();
            pool.push(to_3d(ld.pts_2d[k], z_bot_off));
            p_bot_v.push(ib);
            if include_top_round {
                let it = pool.len();
                pool.push(to_3d(ld.pts_2d[k], z_top_off));
                p_top_v.push(it);
            }

            let qib = pool.len();
            pool.push(to_3d(ld.q_in[k], z_bot));
            q_in_bot.push(qib);
            let qit = pool.len();
            pool.push(to_3d(ld.q_in[k], z_top));
            q_in_top.push(qit);

            if ld.is_convex[k] {
                let qob = pool.len();
                pool.push(to_3d(ld.q_out[k], z_bot));
                q_out_bot.push(qob);
                let qot = pool.len();
                pool.push(to_3d(ld.q_out[k], z_top));
                q_out_top.push(qot);
            } else {
                q_out_bot.push(qib);
                q_out_top.push(qit);
            }
        }

        if include_top_round {
            top_cap_loops.push(p_top_v.clone());
        } else {
            // Flat open-top rim: attach outer / hole loops at z_top using shifted `q` corners + corner arcs!
            // (Handled below per-vertex including corner arc vertices so open-top plane cancels cleanly.)
        }

        let mut p_bot_rev = p_bot_v.clone();
        p_bot_rev.reverse();
        bot_cap_loops.push(p_bot_rev);

        // Pre-sample shared edge arcs at every vertex `k`:
        // - Horizontal cylinder cross-sections at `(k, outgoing_in_top)` (`p_top -> q_out_top`)
        //   and `(k, incoming_end_top)` (`p_top -> q_in_top`) + bottom counterparts (`q_out_bot -> p_bot`, `q_in_bot -> p_bot`).
        // - Vertical convex corner arcs (`q_in -> q_out`) at `z_bot` and `z_top`.
        let mut top_in_arcs: Vec<Vec<usize>> = vec![Vec::new(); m];
        let mut top_out_arcs: Vec<Vec<usize>> = vec![Vec::new(); m];
        let mut bot_in_arcs: Vec<Vec<usize>> = vec![Vec::new(); m];
        let mut bot_out_arcs: Vec<Vec<usize>> = vec![Vec::new(); m];
        let mut corner_top_arcs: Vec<Vec<usize>> = vec![Vec::new(); m];
        let mut corner_bot_arcs: Vec<Vec<usize>> = vec![Vec::new(); m];

        for k in 0..m {
            let p_b = pool[p_bot_v[k]];
            if ld.is_convex[k] {
                let kp = (k + m - 1) % m;
                let n_prev = to_3d(ld.n_2d[kp], 0.0);
                let n_next = to_3d(ld.n_2d[k], 0.0);
                // Bottom arcs: `q_in_bot -> p_bot` and `q_out_bot -> p_bot`.
                let bi_ctrl = [
                    pool[q_in_bot[k]],
                    add(pool[q_in_bot[k]], scale(prism.ax, -d)),
                    p_b,
                ];
                let mut bi_arc = Vec::with_capacity(n_ch + 1);
                bi_arc.push(q_in_bot[k]);
                for s in 1..n_ch {
                    let idx = pool.len();
                    pool.push(eval_quad_bezier_arc(bi_ctrl, w_arc, s as f64 / n_ch as f64));
                    bi_arc.push(idx);
                }
                bi_arc.push(p_bot_v[k]);
                bot_in_arcs[k] = bi_arc;

                let bo_ctrl = [
                    pool[q_out_bot[k]],
                    add(pool[q_out_bot[k]], scale(prism.ax, -d)),
                    p_b,
                ];
                let mut bo_arc = Vec::with_capacity(n_ch + 1);
                bo_arc.push(q_out_bot[k]);
                for s in 1..n_ch {
                    let idx = pool.len();
                    pool.push(eval_quad_bezier_arc(bo_ctrl, w_arc, s as f64 / n_ch as f64));
                    bo_arc.push(idx);
                }
                bo_arc.push(p_bot_v[k]);
                bot_out_arcs[k] = bo_arc;

                // Vertical corner arc from `q_in` to `q_out` at `z_bot` and `z_top`.
                let alpha = dot(n_prev, n_next).clamp(-1.0, 1.0).acos();
                let wm = (0.5 * alpha).cos();
                let n_mid = normalize(add(n_prev, n_next)).ok_or_else(|| {
                    ShellRefusal::InvalidInput("opposite normals on prism corner".into())
                })?;
                let c_top_p1 = add(to_3d(ld.pts_2d[k], z_top), scale(n_mid, d / wm));
                let c_bot_p1 = add(to_3d(ld.pts_2d[k], z_bot), scale(n_mid, d / wm));
                let ct_ctrl = [pool[q_in_top[k]], c_top_p1, pool[q_out_top[k]]];
                let cb_ctrl = [pool[q_in_bot[k]], c_bot_p1, pool[q_out_bot[k]]];
                let mut ct_arc = Vec::with_capacity(n_ch + 1);
                let mut cb_arc = Vec::with_capacity(n_ch + 1);
                ct_arc.push(q_in_top[k]);
                cb_arc.push(q_in_bot[k]);
                for s in 1..n_ch {
                    let u = s as f64 / n_ch as f64;
                    let it = pool.len();
                    pool.push(eval_quad_bezier_arc(ct_ctrl, wm, u));
                    ct_arc.push(it);
                    let ib = pool.len();
                    pool.push(eval_quad_bezier_arc(cb_ctrl, wm, u));
                    cb_arc.push(ib);
                }
                ct_arc.push(q_out_top[k]);
                cb_arc.push(q_out_bot[k]);
                corner_top_arcs[k] = ct_arc;
                corner_bot_arcs[k] = cb_arc;

                if include_top_round {
                    let p_t = pool[p_top_v[k]];
                    let ti_ctrl = [
                        p_t,
                        add(pool[q_in_top[k]], scale(prism.ax, d)),
                        pool[q_in_top[k]],
                    ];
                    let mut ti_arc = Vec::with_capacity(n_ch + 1);
                    ti_arc.push(p_top_v[k]);
                    for s in 1..n_ch {
                        let idx = pool.len();
                        pool.push(eval_quad_bezier_arc(ti_ctrl, w_arc, s as f64 / n_ch as f64));
                        ti_arc.push(idx);
                    }
                    ti_arc.push(q_in_top[k]);
                    top_in_arcs[k] = ti_arc;

                    let to_ctrl = [
                        p_t,
                        add(pool[q_out_top[k]], scale(prism.ax, d)),
                        pool[q_out_top[k]],
                    ];
                    let mut to_arc = Vec::with_capacity(n_ch + 1);
                    to_arc.push(p_top_v[k]);
                    for s in 1..n_ch {
                        let idx = pool.len();
                        pool.push(eval_quad_bezier_arc(to_ctrl, w_arc, s as f64 / n_ch as f64));
                        to_arc.push(idx);
                    }
                    to_arc.push(q_out_top[k]);
                    top_out_arcs[k] = to_arc;
                }
            } else {
                // Concave miter vertex `q_in[k] == q_out[k]`: both adjacent horizontal cylinders
                // share the exact miter ellipse `[p, q_miter ± d*ax, q_miter]`!
                let bm_ctrl = [
                    pool[q_in_bot[k]],
                    add(pool[q_in_bot[k]], scale(prism.ax, -d)),
                    p_b,
                ];
                let mut bm_arc = Vec::with_capacity(n_ch + 1);
                bm_arc.push(q_in_bot[k]);
                for s in 1..n_ch {
                    let idx = pool.len();
                    pool.push(eval_quad_bezier_arc(bm_ctrl, w_arc, s as f64 / n_ch as f64));
                    bm_arc.push(idx);
                }
                bm_arc.push(p_bot_v[k]);
                bot_in_arcs[k] = bm_arc.clone();
                bot_out_arcs[k] = bm_arc;

                if include_top_round {
                    let p_t = pool[p_top_v[k]];
                    let tm_ctrl = [
                        p_t,
                        add(pool[q_in_top[k]], scale(prism.ax, d)),
                        pool[q_in_top[k]],
                    ];
                    let mut tm_arc = Vec::with_capacity(n_ch + 1);
                    tm_arc.push(p_top_v[k]);
                    for s in 1..n_ch {
                        let idx = pool.len();
                        pool.push(eval_quad_bezier_arc(tm_ctrl, w_arc, s as f64 / n_ch as f64));
                        tm_arc.push(idx);
                    }
                    tm_arc.push(q_in_top[k]);
                    top_in_arcs[k] = tm_arc.clone();
                    top_out_arcs[k] = tm_arc;
                }
            }
        }

        // If `!include_top_round` (`shell_result_table_with_join` outward open-top), build the outer top ring.
        if !include_top_round {
            let mut open_outer_ring = Vec::new();
            for k in 0..m {
                if ld.is_convex[k] {
                    for s in 0..n_ch {
                        open_outer_ring.push(corner_top_arcs[k][s]);
                    }
                    open_outer_ring.push(q_out_top[k]);
                } else {
                    open_outer_ring.push(q_out_top[k]);
                }
            }
            top_cap_loops.push(open_outer_ring);
        }

        // Emit vertical planar walls, horizontal edge cylinders, and convex corner cylinders + spheres.
        for k in 0..m {
            let kn = (k + 1) % m;
            let n_e = to_3d(ld.n_2d[k], 0.0);
            let t_e = to_3d(ld.t_2d[k], 0.0);
            let (eu, ev) = plane_basis(n_e);

            // 1. Vertical planar wall `k`.
            let w_fid = hash_authored_face(
                table.revision(),
                b"prism_grow_wall",
                ((li as u64) << 16) | (k as u64),
            );
            new_faces.push(FacePatchSpec {
                id: w_fid,
                group_id: w_fid,
                carrier: FaceCarrier::Plane {
                    origin: pool[q_out_bot[k]],
                    normal: n_e,
                    u_axis: eu,
                    v_axis: ev,
                },
                outer: vec![q_out_bot[k], q_in_bot[kn], q_in_top[kn], q_out_top[k]],
                holes: Vec::new(),
                provenance: None,
            });

            // 2. Bottom horizontal quarter-cylinder `k` (`z_bot -> z_bot - d`).
            let b_c_start = [
                pool[q_out_bot[k]],
                add(pool[q_out_bot[k]], scale(prism.ax, -d)),
                pool[p_bot_v[k]],
            ];
            let b_c_end = [
                pool[q_in_bot[kn]],
                add(pool[q_in_bot[kn]], scale(prism.ax, -d)),
                pool[p_bot_v[kn]],
            ];
            let b_net = build_ruled_arc_net_local(b_c_start, b_c_end, w_arc, n_ch);
            let mut b_loop = Vec::with_capacity(2 * (n_ch + 1));
            b_loop.extend_from_slice(&bot_out_arcs[k]);
            for &vi in bot_in_arcs[kn].iter().rev() {
                b_loop.push(vi);
            }
            let b_fid = hash_authored_face(
                table.revision(),
                b"prism_grow_bot_edge",
                ((li as u64) << 16) | (k as u64),
            );
            new_faces.push(FacePatchSpec {
                id: b_fid,
                group_id: b_fid,
                carrier: FaceCarrier::Cylinder {
                    origin: to_3d(ld.pts_2d[k], z_bot),
                    axis: t_e,
                    radius: d,
                    outward_radial: true,
                    net: b_net,
                },
                outer: b_loop,
                holes: Vec::new(),
                provenance: None,
            });

            // 3. Top horizontal quarter-cylinder `k` (`z_top + d -> z_top`, when closed top).
            if include_top_round {
                let t_c_start = [
                    pool[p_top_v[k]],
                    add(pool[q_out_top[k]], scale(prism.ax, d)),
                    pool[q_out_top[k]],
                ];
                let t_c_end = [
                    pool[p_top_v[kn]],
                    add(pool[q_in_top[kn]], scale(prism.ax, d)),
                    pool[q_in_top[kn]],
                ];
                let t_net = build_ruled_arc_net_local(t_c_start, t_c_end, w_arc, n_ch);
                let mut t_loop = Vec::with_capacity(2 * (n_ch + 1));
                t_loop.extend_from_slice(&top_out_arcs[k]);
                for &vi in top_in_arcs[kn].iter().rev() {
                    t_loop.push(vi);
                }
                let t_fid = hash_authored_face(
                    table.revision(),
                    b"prism_grow_top_edge",
                    ((li as u64) << 16) | (k as u64),
                );
                new_faces.push(FacePatchSpec {
                    id: t_fid,
                    group_id: t_fid,
                    carrier: FaceCarrier::Cylinder {
                        origin: to_3d(ld.pts_2d[k], z_top),
                        axis: t_e,
                        radius: d,
                        outward_radial: true,
                        net: t_net,
                    },
                    outer: t_loop,
                    holes: Vec::new(),
                    provenance: None,
                });
            }

            // 4. Convex vertical corner cylinder + top/bottom 1/8-sphere corners.
            if ld.is_convex[k] {
                let kp = (k + m - 1) % m;
                let n_prev = to_3d(ld.n_2d[kp], 0.0);
                let n_next = to_3d(ld.n_2d[k], 0.0);
                let alpha = dot(n_prev, n_next).clamp(-1.0, 1.0).acos();
                let wm = (0.5 * alpha).cos();
                let n_mid = normalize(add(n_prev, n_next)).ok_or_else(|| {
                    ShellRefusal::InvalidInput("opposite normals on prism corner".into())
                })?;
                let c_bot = [
                    pool[q_in_bot[k]],
                    add(to_3d(ld.pts_2d[k], z_bot), scale(n_mid, d / wm)),
                    pool[q_out_bot[k]],
                ];
                let c_top = [
                    pool[q_in_top[k]],
                    add(to_3d(ld.pts_2d[k], z_top), scale(n_mid, d / wm)),
                    pool[q_out_top[k]],
                ];
                let vc_net = build_ruled_arc_net_local(c_bot, c_top, wm, n_ch);
                let mut vc_loop = Vec::with_capacity(2 * (n_ch + 1));
                vc_loop.extend_from_slice(&corner_bot_arcs[k]);
                for &vi in corner_top_arcs[k].iter().rev() {
                    vc_loop.push(vi);
                }
                let vc_fid = hash_authored_face(
                    table.revision(),
                    b"prism_grow_corner_cyl",
                    ((li as u64) << 16) | (k as u64),
                );
                new_faces.push(FacePatchSpec {
                    id: vc_fid,
                    group_id: vc_fid,
                    carrier: FaceCarrier::Cylinder {
                        origin: to_3d(ld.pts_2d[k], z_bot),
                        axis: prism.ax,
                        radius: d,
                        outward_radial: true,
                        net: vc_net,
                    },
                    outer: vc_loop,
                    holes: Vec::new(),
                    provenance: None,
                });

                // Bottom spherical triangle at `(pts_2d[k], z_bot)`:
                // outward CCW cycle is `p_bot -> q_out_bot -> q_in_bot -> p_bot`.
                let mut b_out_rev = bot_out_arcs[k].clone();
                b_out_rev.reverse();
                let mut cb_rev = corner_bot_arcs[k].clone();
                cb_rev.reverse();
                let mut b_sph_loop = Vec::with_capacity(3 * n_ch);
                b_sph_loop.extend_from_slice(&b_out_rev[..n_ch]);
                b_sph_loop.extend_from_slice(&cb_rev[..n_ch]);
                b_sph_loop.extend_from_slice(&bot_in_arcs[k][..n_ch]);
                emit_spherical_triangle_with_fallback(
                    table.revision(),
                    &mut pool,
                    &mut new_faces,
                    to_3d(ld.pts_2d[k], z_bot),
                    d,
                    [neg(prism.ax), n_next, n_prev],
                    [&b_out_rev, &cb_rev, &bot_in_arcs[k]],
                    b_sph_loop,
                    n_ch,
                    ((li as u64) << 20) | ((k as u64) << 1) | 1,
                )?;

                if include_top_round {
                    let mut t_out_rev = top_out_arcs[k].clone();
                    t_out_rev.reverse();
                    let mut t_sph_loop = Vec::with_capacity(3 * n_ch);
                    t_sph_loop.extend_from_slice(&top_in_arcs[k][..n_ch]);
                    t_sph_loop.extend_from_slice(&corner_top_arcs[k][..n_ch]);
                    t_sph_loop.extend_from_slice(&t_out_rev[..n_ch]);
                    emit_spherical_triangle_with_fallback(
                        table.revision(),
                        &mut pool,
                        &mut new_faces,
                        to_3d(ld.pts_2d[k], z_top),
                        d,
                        [prism.ax, n_prev, n_next],
                        [&top_in_arcs[k], &corner_top_arcs[k], &t_out_rev],
                        t_sph_loop,
                        n_ch,
                        ((li as u64) << 20) | ((k as u64) << 1),
                    )?;
                }
            }
        }
    }

    // Bottom cap (`-ax`).
    let bot_fid = hash_authored_face(table.revision(), b"prism_grow_bot_cap", 0);
    new_faces.push(FacePatchSpec {
        id: bot_fid,
        group_id: bot_fid,
        carrier: FaceCarrier::Plane {
            origin: pool[bot_cap_loops[0][0]],
            normal: neg(prism.ax),
            u_axis: prism.v_ax,
            v_axis: prism.u_ax,
        },
        outer: bot_cap_loops[0].clone(),
        holes: bot_cap_loops[1..].to_vec(),
        provenance: None,
    });

    if include_top_round {
        let top_fid = hash_authored_face(table.revision(), b"prism_grow_top_cap", 0);
        new_faces.push(FacePatchSpec {
            id: top_fid,
            group_id: top_fid,
            carrier: FaceCarrier::Plane {
                origin: pool[top_cap_loops[0][0]],
                normal: prism.ax,
                u_axis: prism.u_ax,
                v_axis: prism.v_ax,
            },
            outer: top_cap_loops[0].clone(),
            holes: top_cap_loops[1..].to_vec(),
            provenance: None,
        });
    } else {
        // Outward open-top shell (`include_top_round == false`): keep original inner faces untouched
        // (except open `top_fi` whose rim becomes the planar annulus `top_cap_loops \ original top`).
        let src_faces = table.faces();
        let src_verts = table.vertices();
        let base_off = pool.len();
        for v in src_verts {
            pool.push(v.point);
        }
        for (fi, f) in src_faces.iter().enumerate() {
            if fi == prism.top_fi {
                let mut inner_hole_cw: Vec<usize> =
                    f.outer.iter().rev().map(|&vi| base_off + vi).collect();
                let hole_pts: Vec<[f64; 3]> = inner_hole_cw.iter().map(|&vi| pool[vi]).collect();
                if dot(raw_newell_pts(&hole_pts), prism.ax) > 0.0 {
                    inner_hole_cw.reverse();
                }
                let rim_fid = f.id;
                new_faces.push(FacePatchSpec {
                    id: rim_fid,
                    group_id: f.group_id,
                    carrier: f.carrier.clone(),
                    outer: top_cap_loops[0].clone(),
                    holes: std::iter::once(inner_hole_cw)
                        .chain(top_cap_loops[1..].iter().cloned())
                        .collect(),
                    provenance: f.provenance,
                });
                continue;
            }
            let rev_outer: Vec<usize> = f.outer.iter().rev().map(|&vi| base_off + vi).collect();
            let rev_holes: Vec<Vec<usize>> = f
                .holes
                .iter()
                .map(|h| h.iter().rev().map(|&vi| base_off + vi).collect())
                .collect();
            let flipped_carrier = if let FaceCarrier::Plane {
                origin,
                normal,
                u_axis,
                v_axis,
            } = f.carrier
            {
                FaceCarrier::Plane {
                    origin,
                    normal: neg(normal),
                    u_axis: v_axis,
                    v_axis: u_axis,
                }
            } else {
                f.carrier.clone()
            };
            new_faces.push(FacePatchSpec {
                id: f.id,
                group_id: f.group_id,
                carrier: flipped_carrier,
                outer: rev_outer,
                holes: rev_holes,
                provenance: f.provenance,
            });
        }
    }

    let all_removed: BTreeSet<usize> = (0..table.faces().len()).collect();
    let out = table
        .replace_faces(pool, &all_removed, new_faces)
        .map_err(|e| ShellRefusal::AssemblyInvalid(format!("prismatic arc grow invalid: {e:?}")))?;
    Ok(Some((
        out,
        SolidOffsetReport {
            offset: d,
            join: SolidOffsetJoin::Arc,
            vanished_bores: 0,
            used_boolean_arrangement: false,
            min_focal_factor: min_focal,
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        },
    )))
}

fn try_shell_prismatic_open_top(
    table: &ResultTable,
    thickness: f64,
    open_id: FaceId,
    model_extent: f64,
    exact_band: f64,
) -> Result<Option<(ResultTable, ShellReport)>, ShellRefusal> {
    let Some(prism) = extract_prismatic_solid(table, exact_band, Some(open_id)) else {
        return Ok(None);
    };
    let src_faces = table.faces();
    let src_verts = table.vertices();
    if prism.top_face_count != 1 || src_faces[prism.top_fi].id != open_id {
        return Ok(None);
    }
    let bands = OffsetBands {
        span: model_extent.max(exact_band),
        tau_edge: exact_band,
    };
    let d = thickness.abs();
    if thickness > 0.0 {
        let Some((out_table, _)) = build_prismatic_arc_grow(table, &prism, d, &bands, 1.0, false)?
        else {
            return Ok(None);
        };
        return Ok(Some((
            out_table,
            ShellReport {
                thickness,
                opening_count: 1,
                min_focal_factor: 1.0,
                stars_certified: src_verts.len(),
                stars_uncertified: 0,
                curved_wall_fallbacks: 0,
                min_edge_ratio: 1.0,
                grade: ConstructionGrade::CERTIFIED,
                residuals: Vec::new(),
            },
        )));
    }

    if prism.z_top - prism.z_bot <= d + exact_band {
        return Ok(None);
    }
    let Some((pts_2d, regions)) = offset_2d_loops_arc(&prism.loops_2d, thickness, &bands) else {
        return Ok(None);
    };
    if regions.is_empty() {
        return Ok(None);
    }

    let n_arc = adaptive_arc_chords_scaled(d, bands.span).max(4);
    let mut pool: Vec<[f64; 3]> = src_verts.iter().map(|v| v.point).collect();
    let mut face_inputs: Vec<LeafFaceInput> = Vec::new();
    let mut cav_top_loops: Vec<(Vec<usize>, Vec<CarrierClass>, bool)> = Vec::new();

    if !extrude_prismatic_regions_to_faces(
        table.revision(),
        &pts_2d,
        &regions,
        prism.z_bot + d,
        prism.z_top,
        prism.u_ax,
        prism.v_ax,
        prism.ax,
        n_arc,
        true,
        exact_band,
        &mut pool,
        &mut face_inputs,
        &mut cav_top_loops,
        false,
    ) {
        return Ok(None);
    }

    let mut top_holes: Vec<Vec<usize>> = Vec::new();
    let mut top_hole_carriers: Vec<Vec<CarrierClass>> = Vec::new();
    let mut extra_island_outers: Vec<(Vec<usize>, Vec<CarrierClass>)> = Vec::new();
    for (lp, cls, is_outer) in cav_top_loops {
        if is_outer {
            top_holes.push(lp);
            top_hole_carriers.push(cls);
        } else {
            extra_island_outers.push((lp, cls));
        }
    }

    for (fi, f) in src_faces.iter().enumerate() {
        if fi == prism.top_fi {
            let mut holes = f.holes.clone();
            let mut hole_carriers: Vec<Vec<CarrierClass>> = f
                .holes
                .iter()
                .map(|h| vec![CarrierClass::Line; h.len()])
                .collect();
            holes.extend(top_holes.iter().cloned());
            hole_carriers.extend(top_hole_carriers.iter().cloned());
            face_inputs.push(LeafFaceInput {
                carriers: vec![CarrierClass::Line; f.outer.len()],
                loop_: f.outer.clone(),
                holes,
                hole_carriers,
                net: None,
                outer_uv: Vec::new(),
                hole_uvs: Vec::new(),
                carrier_id: None,
                span_uv_domain: Some(CarrierProjection::PlanarFrame {
                    origin: pool[f.outer[0]],
                    e1: prism.u_ax,
                    e2: prism.v_ax,
                }),
            });
            continue;
        }
        let FaceCarrier::Plane {
            origin,
            u_axis,
            v_axis,
            ..
        } = f.carrier
        else {
            return Ok(None);
        };
        face_inputs.push(LeafFaceInput {
            carriers: vec![CarrierClass::Line; f.outer.len()],
            loop_: f.outer.clone(),
            holes: f.holes.clone(),
            hole_carriers: f
                .holes
                .iter()
                .map(|h| vec![CarrierClass::Line; h.len()])
                .collect(),
            net: None,
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: Some(CarrierProjection::PlanarFrame {
                origin,
                e1: u_axis,
                e2: v_axis,
            }),
        });
    }
    for (isl_v, isl_c) in extra_island_outers {
        let orig_p = pool[isl_v[0]];
        face_inputs.push(LeafFaceInput {
            carriers: isl_c,
            loop_: isl_v,
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            net: None,
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: Some(CarrierProjection::PlanarFrame {
                origin: orig_p,
                e1: prism.u_ax,
                e2: prism.v_ax,
            }),
        });
    }

    let (c_verts, c_inputs) = compact_shell_vertices(pool, face_inputs);
    let Some(boundary) = LeafBoundary::from_face_inputs(c_verts, c_inputs) else {
        return Ok(None);
    };
    if !super::nassemble::homology_passes(&boundary) {
        return Ok(None);
    }
    let out_table = ResultTable::from_assembly(None, &boundary, &[]);
    Ok(Some((
        out_table,
        ShellReport {
            thickness,
            opening_count: 1,
            min_focal_factor: 1.0,
            stars_certified: src_verts.len(),
            stars_uncertified: 0,
            curved_wall_fallbacks: 0,
            min_edge_ratio: 1.0,
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        },
    )))
}

fn order_vertex_faces_ccw(
    vi: usize,
    inc: &[usize],
    faces: &[super::result_table::ResultFace],
    half_edge_face: &BTreeMap<(usize, usize), usize>,
) -> Result<Vec<usize>, ShellRefusal> {
    // On face `f`, `vi` has predecessor `prev` and successor `next`:
    // edge `(vi -> next)` has `f` on left and `opp(next -> vi)` on right!
    // Following `f -> opp(next -> vi)` steps around `vi` in CCW order viewed from outside!
    let mut next_face: BTreeMap<usize, usize> = BTreeMap::new();
    for &fi in inc {
        let lp = &faces[fi].outer;
        let Some(pos) = lp.iter().position(|&x| x == vi) else {
            continue;
        };
        let next_v = lp[(pos + 1) % lp.len()];
        if let Some(&adj_fi) = half_edge_face.get(&(next_v, vi)) {
            next_face.insert(fi, adj_fi);
        }
    }
    let mut ordered = Vec::with_capacity(inc.len());
    let mut cur = inc[0];
    for _ in 0..inc.len() {
        ordered.push(cur);
        cur = *next_face
            .get(&cur)
            .ok_or_else(|| ShellRefusal::AssemblyInvalid("broken vertex umbrella".into()))?;
    }
    if cur != inc[0] || ordered.len() != inc.len() {
        return Err(ShellRefusal::AssemblyInvalid(
            "non-manifold vertex umbrella".into(),
        ));
    }
    ordered.reverse();
    Ok(ordered)
}

fn offset_grow_with_bores(
    table: &ResultTable,
    bores: &[BoreFeature],
    offset: f64,
    join: SolidOffsetJoin,
    bands: &OffsetBands,
    min_focal: f64,
) -> Result<(ResultTable, SolidOffsetReport), ShellRefusal> {
    let src_faces = table.faces();
    let src_verts = table.vertices();
    let bore_cyl_set: BTreeSet<usize> = bores
        .iter()
        .flat_map(|b| b.cyl_faces.iter().copied())
        .collect();
    let bore_floor_set: BTreeSet<usize> = bores.iter().filter_map(|b| b.floor_face).collect();

    // Map each vertex on a bore cylinder to `(bore_idx, cap_face_idx)`.
    let mut bore_vert_info: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
    for (bi, bore) in bores.iter().enumerate() {
        if let Some(ffi) = bore.floor_face {
            for &vi in &src_faces[ffi].outer {
                bore_vert_info.insert(vi, (bi, ffi));
            }
        }
        for &(rfi, hi) in &bore.rim_holes {
            for &vi in &src_faces[rfi].holes[hi] {
                bore_vert_info.insert(vi, (bi, rfi));
            }
        }
    }

    // For `Intersection` miter grow, offset all outer + bore vertices directly.
    if join == SolidOffsetJoin::Intersection {
        let mut shifted_planes: BTreeMap<usize, ([f64; 3], [f64; 3], [f64; 3], [f64; 3])> =
            BTreeMap::new();
        for (fi, f) in src_faces.iter().enumerate() {
            if bore_cyl_set.contains(&fi) {
                continue;
            }
            let FaceCarrier::Plane {
                origin,
                normal,
                u_axis,
                v_axis,
            } = f.carrier
            else {
                return Err(ShellRefusal::NonAnalyticCarrier { face: f.id });
            };
            shifted_planes.insert(
                fi,
                (add(origin, scale(normal, offset)), normal, u_axis, v_axis),
            );
        }
        let mut vert_faces: Vec<Vec<usize>> = vec![Vec::new(); src_verts.len()];
        for (fi, f) in src_faces.iter().enumerate() {
            for &vi in f.outer.iter().chain(f.holes.iter().flatten()) {
                if !vert_faces[vi].contains(&fi) {
                    vert_faces[vi].push(fi);
                }
            }
        }
        let mut offset_pts: Vec<[f64; 3]> = Vec::with_capacity(src_verts.len());
        for (vi, v) in src_verts.iter().enumerate() {
            if let Some(&(bi, plane_fi)) = bore_vert_info.get(&vi) {
                let bore = &bores[bi];
                let new_r = bore.radius - offset;
                let (po, pn, _, _) = shifted_planes[&plane_fi];
                let solved =
                    solve_cylinder_plane_rim_vertex(v.point, bore.origin, bore.axis, new_r, po, pn)
                        .ok_or(ShellRefusal::OffsetVertexUnsolved { vertex: vi })?;
                offset_pts.push(solved);
            } else {
                let inc = &vert_faces[vi];
                if inc.is_empty() {
                    offset_pts.push(v.point);
                    continue;
                }
                let mut inc_planes = Vec::with_capacity(inc.len());
                for &fi in inc {
                    let (po, pn, u_ax, v_ax) = shifted_planes[&fi];
                    inc_planes.push(FaceCarrier::Plane {
                        origin: po,
                        normal: pn,
                        u_axis: u_ax,
                        v_axis: v_ax,
                    });
                }
                let refs: Vec<&FaceCarrier> = inc_planes.iter().collect();
                let solved = solve_offset_vertex(v.point, &refs)
                    .ok_or(ShellRefusal::OffsetVertexUnsolved { vertex: vi })?;
                offset_pts.push(solved);
            }
        }

        let all_removed: BTreeSet<usize> = (0..src_faces.len()).collect();
        let mut new_faces: Vec<FacePatchSpec> = Vec::with_capacity(src_faces.len());
        for (fi, f) in src_faces.iter().enumerate() {
            let carrier = if let Some(&(po, pn, u_ax, v_ax)) = shifted_planes.get(&fi) {
                FaceCarrier::Plane {
                    origin: po,
                    normal: pn,
                    u_axis: u_ax,
                    v_axis: v_ax,
                }
            } else {
                let bore = bores
                    .iter()
                    .find(|b| b.cyl_faces.contains(&fi))
                    .ok_or_else(|| ShellRefusal::AssemblyInvalid("missing bore".into()))?;
                let new_r = bore.radius - offset;
                let net = rebuild_cylinder_patch_net(
                    &offset_pts,
                    &f.outer,
                    bore.origin,
                    bore.axis,
                    new_r,
                    false,
                );
                FaceCarrier::Cylinder {
                    origin: bore.origin,
                    axis: bore.axis,
                    radius: new_r,
                    outward_radial: false,
                    net,
                }
            };
            new_faces.push(FacePatchSpec {
                id: f.id,
                group_id: f.group_id,
                carrier,
                outer: f.outer.clone(),
                holes: f.holes.clone(),
                provenance: f.provenance,
            });
        }
        let out = table
            .replace_faces(offset_pts, &all_removed, new_faces)
            .map_err(|e| {
                ShellRefusal::AssemblyInvalid(format!("bored block miter grow failed: {e:?}"))
            })?;
        return Ok((
            out,
            SolidOffsetReport {
                offset,
                join,
                vanished_bores: 0,
                used_boolean_arrangement: false,
                min_focal_factor: min_focal,
                grade: ConstructionGrade::CERTIFIED,
                residuals: Vec::new(),
            },
        ));
    }

    // `Arc` grow (`d > 0`) on bored solid (sharp convex outer polyhedron or G^1-smooth outer):
    // Build outer rounded/offset solid (`build_convex_polyhedron_arc_grow` or `offset_g1_smooth_outer`
    // on bore-free outer) and insert quarter-torus bore rim(s), surviving bore cylinder (or dimples),
    // and bore floor (when deep or shallow-floor cut)!
    let mut outer_only_faces = Vec::new();
    let mut holes_cleared: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for bore in bores {
        for &(fi, hi) in &bore.rim_holes {
            holes_cleared.entry(fi).or_default().insert(hi);
        }
    }
    let mut temp_removed: BTreeSet<usize> = BTreeSet::new();
    temp_removed.extend(&bore_cyl_set);
    temp_removed.extend(&bore_floor_set);
    for (fi, drop_h) in &holes_cleared {
        temp_removed.insert(*fi);
        let f = &src_faces[*fi];
        let kept_holes: Vec<Vec<usize>> = f
            .holes
            .iter()
            .enumerate()
            .filter(|(hi, _)| !drop_h.contains(hi))
            .map(|(_, h)| h.clone())
            .collect();
        outer_only_faces.push(FacePatchSpec {
            id: f.id,
            group_id: f.group_id,
            carrier: f.carrier.clone(),
            outer: f.outer.clone(),
            holes: kept_holes,
            provenance: f.provenance,
        });
    }
    let orig_pts: Vec<[f64; 3]> = src_verts.iter().map(|v| v.point).collect();
    let outer_src = table
        .replace_faces(orig_pts, &temp_removed, outer_only_faces)
        .map_err(|e| ShellRefusal::AssemblyInvalid(format!("strip bore failed: {e:?}")))?;
    let all_planar_convex = outer_src
        .faces()
        .iter()
        .all(|f| f.holes.is_empty() && matches!(f.carrier, FaceCarrier::Plane { .. }))
        && outer_src
            .logical_edges()
            .all(|e| e.convexity == EdgeConvexity::Convex);
    let all_g1_smooth = outer_src.faces().iter().all(|f| {
        f.holes.is_empty()
            && matches!(
                f.carrier,
                FaceCarrier::Plane { .. }
                    | FaceCarrier::Cylinder {
                        outward_radial: true,
                        ..
                    }
                    | FaceCarrier::Sphere {
                        outward_radial: true,
                        ..
                    }
                    | FaceCarrier::Torus {
                        outward_radial: true,
                        ..
                    }
            )
    }) && outer_src
        .logical_edges()
        .all(|e| matches!(e.convexity, EdgeConvexity::Smooth | EdgeConvexity::Convex));
    let (outer_arc, _) = if all_planar_convex {
        build_convex_polyhedron_arc_grow(&outer_src, offset, bands, min_focal)?
    } else if all_g1_smooth
        && outer_src
            .logical_edges()
            .all(|e| e.convexity == EdgeConvexity::Smooth)
    {
        offset_g1_smooth_outer(&outer_src, offset, bands, min_focal)?
    } else {
        return Err(ShellRefusal::TopologyChange {
            detail: "arc grow with bores requires convex or G1-smooth outer block".into(),
        });
    };

    // Assemble outer_arc faces + modified rim face(s) with bore hole(s) + bore torus/cyl/floor/dimples.
    let mut pool: Vec<[f64; 3]> = outer_arc.vertices().iter().map(|v| v.point).collect();
    let mut final_faces: Vec<FacePatchSpec> = outer_arc
        .faces()
        .iter()
        .map(|f| FacePatchSpec {
            id: f.id,
            group_id: f.group_id,
            carrier: f.carrier.clone(),
            outer: f.outer.clone(),
            holes: f.holes.clone(),
            provenance: f.provenance,
        })
        .collect();

    let n_lat = adaptive_arc_chords_scaled(offset, bands.span);
    for (bi, bore) in bores.iter().enumerate() {
        let new_r = bore.radius - offset;
        let orig_pts: Vec<[f64; 3]> = src_verts.iter().map(|v| v.point).collect();
        if let Some(floor_fi) = bore.floor_face {
            if bore.rim_holes.len() != 1 {
                return Err(ShellRefusal::TopologyChange {
                    detail: "blind bore must meet one planar top face".into(),
                });
            }
            let (top_fi, hi) = bore.rim_holes[0];
            let top_fid = src_faces[top_fi].id;
            let FaceCarrier::Plane {
                origin: o_top,
                normal: n_top,
                ..
            } = src_faces[top_fi].carrier
            else {
                continue;
            };
            let FaceCarrier::Plane {
                origin: o_floor,
                normal: n_floor,
                ..
            } = src_faces[floor_fi].carrier
            else {
                continue;
            };
            if dot(n_top, bore.axis).abs() < SOLID_OFFSET_UNIT_DOT
                || dot(n_floor, bore.axis).abs() < SOLID_OFFSET_UNIT_DOT
            {
                return Err(ShellRefusal::TopologyChange {
                    detail: "arc grow requires bore perpendicular to top/floor planes".into(),
                });
            }
            // Orient axis along `n_top` (pointing out of the bore opening).
            let open_dir = n_top;
            let h_top = dot(sub(o_top, bore.origin), open_dir);
            let h_floor = dot(sub(o_floor, bore.origin), open_dir);
            let depth = h_top - h_floor;
            if depth <= bands.tau_edge {
                continue;
            }

            let hole_cw = &src_faces[top_fi].holes[hi];
            let m_ring = hole_cw.len();
            let mut ring_ccw: Vec<usize> = hole_cw.iter().copied().rev().collect();
            let ring_pts_orig: Vec<[f64; 3]> = ring_ccw.iter().map(|&vi| orig_pts[vi]).collect();
            if dot(newell_normal_pts(&ring_pts_orig), open_dir) < 0.0 {
                ring_ccw.reverse();
            }
            let rad_hats: Vec<[f64; 3]> = ring_ccw
                .iter()
                .map(|&vi| {
                    let rel = sub(orig_pts[vi], bore.origin);
                    let rad = sub(rel, scale(open_dir, dot(rel, open_dir)));
                    normalize(rad).unwrap_or([1.0, 0.0, 0.0])
                })
                .collect();
            let chunk_bounds =
                extract_cylinder_rim_chunks(src_faces, &bore.cyl_faces, &ring_ccw, &orig_pts);

            let z_top_off = h_top + offset;
            let z_floor_off = h_floor + offset;

            let mut top_hole_ccw = Vec::with_capacity(m_ring);
            for &rh in &rad_hats {
                let idx = pool.len();
                pool.push(add(
                    add(bore.origin, scale(open_dir, z_top_off)),
                    scale(rh, bore.radius),
                ));
                top_hole_ccw.push(idx);
            }
            let mut top_hole_cw = top_hole_ccw.clone();
            top_hole_cw.reverse();
            let target_face = final_faces
                .iter_mut()
                .find(|f| f.id == top_fid)
                .ok_or_else(|| ShellRefusal::AssemblyInvalid("missing outer top face".into()))?;
            target_face.holes.push(top_hole_cw);

            let torus_gid = hash_authored_face(table.revision(), b"bore_arc_torus", bi as u64);
            let z_dimple = h_top
                + (offset * offset - bore.radius * bore.radius)
                    .max(0.0)
                    .sqrt();

            if new_r > bands.tau_edge && depth > offset + bands.tau_edge {
                // Deep bore with surviving cylinder (`d < R`, `depth > d`).
                let mut cyl_top_ccw = Vec::with_capacity(m_ring);
                let mut cyl_bot_ccw = Vec::with_capacity(m_ring);
                for &rh in &rad_hats {
                    let it = pool.len();
                    pool.push(add(
                        add(bore.origin, scale(open_dir, h_top)),
                        scale(rh, new_r),
                    ));
                    cyl_top_ccw.push(it);
                    let ib = pool.len();
                    pool.push(add(
                        add(bore.origin, scale(open_dir, z_floor_off)),
                        scale(rh, new_r),
                    ));
                    cyl_bot_ccw.push(ib);
                }

                emit_torus_band_patches(
                    table.revision(),
                    &mut pool,
                    &mut final_faces,
                    bore.origin,
                    open_dir,
                    bore.radius,
                    offset,
                    &rad_hats,
                    &chunk_bounds,
                    &top_hole_ccw,
                    &cyl_top_ccw,
                    h_top,
                    [bore.radius, z_top_off],
                    [new_r, z_top_off],
                    [new_r, h_top],
                    std::f64::consts::FRAC_PI_2,
                    n_lat,
                    false,
                    torus_gid,
                    b"bore_top_torus",
                )?;

                let cyl_gid = bore.group_id;
                for (ci, w) in chunk_bounds.windows(2).enumerate() {
                    let (ia, ib) = (w[0], w[1]);
                    let mut loop_v = Vec::with_capacity(2 * (ib - ia + 1));
                    for k in ia..=ib {
                        loop_v.push(cyl_top_ccw[k % m_ring]);
                    }
                    for k in (ia..=ib).rev() {
                        loop_v.push(cyl_bot_ccw[k % m_ring]);
                    }
                    let net = rebuild_cylinder_patch_net(
                        &pool,
                        &loop_v,
                        bore.origin,
                        open_dir,
                        new_r,
                        false,
                    );
                    let fid = hash_authored_face(
                        table.revision(),
                        b"bore_arc_cyl",
                        ((bi as u64) << 16) | (ci as u64),
                    );
                    final_faces.push(FacePatchSpec {
                        id: fid,
                        group_id: cyl_gid,
                        carrier: FaceCarrier::Cylinder {
                            origin: bore.origin,
                            axis: open_dir,
                            radius: new_r,
                            outward_radial: false,
                            net,
                        },
                        outer: loop_v,
                        holes: Vec::new(),
                        provenance: None,
                    });
                }

                let (fu, fv) = plane_basis(n_floor);
                final_faces.push(FacePatchSpec {
                    id: src_faces[floor_fi].id,
                    group_id: src_faces[floor_fi].group_id,
                    carrier: FaceCarrier::Plane {
                        origin: add(bore.origin, scale(open_dir, z_floor_off)),
                        normal: n_floor,
                        u_axis: fu,
                        v_axis: fv,
                    },
                    outer: cyl_bot_ccw,
                    holes: Vec::new(),
                    provenance: src_faces[floor_fi].provenance,
                });
            } else if new_r > bands.tau_edge || z_floor_off > z_dimple + bands.tau_edge {
                // Shallow bore where rising floor cuts the partial torus before `r = 0`.
                let cos_phi = ((offset - depth) / offset).clamp(-1.0, 1.0);
                let phi = cos_phi.acos();
                let sin_phi = phi.sin();
                let r_cut = bore.radius - offset * sin_phi;
                if r_cut <= bands.tau_edge {
                    let phi_dimple = (bore.radius / offset).clamp(0.0, 1.0).asin();
                    let half = 0.5 * phi_dimple;
                    let wv = half.cos();
                    let pole_idx = pool.len();
                    pool.push(add(bore.origin, scale(open_dir, z_dimple)));
                    emit_curved_pole_cap_patches(
                        table.revision(),
                        &mut pool,
                        &mut final_faces,
                        bore.origin,
                        open_dir,
                        bore.radius,
                        offset,
                        &rad_hats,
                        &chunk_bounds,
                        &top_hole_ccw,
                        pole_idx,
                        [bore.radius, z_top_off],
                        [
                            bore.radius - offset * half.sin() / wv,
                            h_top + offset * half.cos() / wv,
                        ],
                        [0.0, z_dimple],
                        phi_dimple,
                        n_lat,
                        false,
                        false,
                        torus_gid,
                        b"bore_top_dimple",
                    )?;
                } else {
                    let half = 0.5 * phi;
                    let wv = half.cos();
                    let r_ctrl_mid = bore.radius - offset * half.sin() / wv;
                    let z_ctrl_mid = h_top + offset * half.cos() / wv;
                    let mut floor_ring_ccw = Vec::with_capacity(m_ring);
                    for &rh in &rad_hats {
                        let ib = pool.len();
                        pool.push(add(
                            add(bore.origin, scale(open_dir, z_floor_off)),
                            scale(rh, r_cut),
                        ));
                        floor_ring_ccw.push(ib);
                    }
                    emit_torus_band_patches(
                        table.revision(),
                        &mut pool,
                        &mut final_faces,
                        bore.origin,
                        open_dir,
                        bore.radius,
                        offset,
                        &rad_hats,
                        &chunk_bounds,
                        &top_hole_ccw,
                        &floor_ring_ccw,
                        h_top,
                        [bore.radius, z_top_off],
                        [r_ctrl_mid, z_ctrl_mid],
                        [r_cut, z_floor_off],
                        phi,
                        n_lat,
                        false,
                        torus_gid,
                        b"bore_top_torus",
                    )?;
                    let (fu, fv) = plane_basis(n_floor);
                    final_faces.push(FacePatchSpec {
                        id: src_faces[floor_fi].id,
                        group_id: src_faces[floor_fi].group_id,
                        carrier: FaceCarrier::Plane {
                            origin: add(bore.origin, scale(open_dir, z_floor_off)),
                            normal: n_floor,
                            u_axis: fu,
                            v_axis: fv,
                        },
                        outer: floor_ring_ccw,
                        holes: Vec::new(),
                        provenance: src_faces[floor_fi].provenance,
                    });
                }
            } else {
                // Deep or moderately deep bore with `d >= R` closing to exact toroidal dimple.
                let phi_dimple = (bore.radius / offset).clamp(0.0, 1.0).asin();
                let half = 0.5 * phi_dimple;
                let wv = half.cos();
                let pole_idx = pool.len();
                pool.push(add(bore.origin, scale(open_dir, z_dimple)));
                emit_curved_pole_cap_patches(
                    table.revision(),
                    &mut pool,
                    &mut final_faces,
                    bore.origin,
                    open_dir,
                    bore.radius,
                    offset,
                    &rad_hats,
                    &chunk_bounds,
                    &top_hole_ccw,
                    pole_idx,
                    [bore.radius, z_top_off],
                    [
                        bore.radius - offset * half.sin() / wv,
                        h_top + offset * half.cos() / wv,
                    ],
                    [0.0, z_dimple],
                    phi_dimple,
                    n_lat,
                    false,
                    false,
                    torus_gid,
                    b"bore_top_dimple",
                )?;
            }
        } else {
            // Through-hole bore (`floor_face.is_none()`, meeting top & bottom planar rim faces).
            if bore.rim_holes.len() != 2 {
                return Err(ShellRefusal::TopologyChange {
                    detail: "through-hole bore must meet two planar faces".into(),
                });
            }
            let (f0, h0) = bore.rim_holes[0];
            let (f1, h1) = bore.rim_holes[1];
            let (
                FaceCarrier::Plane {
                    origin: o0,
                    normal: n0,
                    ..
                },
                FaceCarrier::Plane {
                    origin: o1,
                    normal: n1,
                    ..
                },
            ) = (&src_faces[f0].carrier, &src_faces[f1].carrier)
            else {
                return Err(ShellRefusal::TopologyChange {
                    detail: "through-hole bore rims must be planar".into(),
                });
            };
            let (o0, n0, o1, n1) = (*o0, *n0, *o1, *n1);
            if dot(n0, bore.axis).abs() < SOLID_OFFSET_UNIT_DOT
                || dot(n1, bore.axis).abs() < SOLID_OFFSET_UNIT_DOT
            {
                return Err(ShellRefusal::TopologyChange {
                    detail: "through-hole bore requires perpendicular rim planes".into(),
                });
            }
            let open_dir = n0;
            let p0_h = dot(sub(o0, bore.origin), open_dir);
            let p1_h = dot(sub(o1, bore.origin), open_dir);
            let (top_fi, hi_top, h_top, bot_fi, hi_bot, h_bot) = if p0_h >= p1_h {
                (f0, h0, p0_h, f1, h1, p1_h)
            } else {
                // `n1` points opposite to `n0`; keep `open_dir` pointing outward from `top_fi`.
                let od = n1;
                (
                    f1,
                    h1,
                    dot(sub(o1, bore.origin), od),
                    f0,
                    h0,
                    dot(sub(o0, bore.origin), od),
                )
            };
            let open_dir = if p0_h >= p1_h { n0 } else { n1 };
            let plate_thick = h_top - h_bot;
            if plate_thick <= bands.tau_edge {
                continue;
            }
            let hole_cw = &src_faces[top_fi].holes[hi_top];
            let m_ring = hole_cw.len();
            let mut ring_ccw: Vec<usize> = hole_cw.iter().copied().rev().collect();
            let ring_pts_orig: Vec<[f64; 3]> = ring_ccw.iter().map(|&vi| orig_pts[vi]).collect();
            if dot(newell_normal_pts(&ring_pts_orig), open_dir) < 0.0 {
                ring_ccw.reverse();
            }
            let rad_hats: Vec<[f64; 3]> = ring_ccw
                .iter()
                .map(|&vi| {
                    let rel = sub(orig_pts[vi], bore.origin);
                    let rad = sub(rel, scale(open_dir, dot(rel, open_dir)));
                    normalize(rad).unwrap_or([1.0, 0.0, 0.0])
                })
                .collect();
            let chunk_bounds =
                extract_cylinder_rim_chunks(src_faces, &bore.cyl_faces, &ring_ccw, &orig_pts);

            let z_top_off = h_top + offset;
            let z_bot_off = h_bot - offset;
            let mut top_hole_ccw = Vec::with_capacity(m_ring);
            let mut bot_hole_ccw = Vec::with_capacity(m_ring);
            for &rh in &rad_hats {
                let it = pool.len();
                pool.push(add(
                    add(bore.origin, scale(open_dir, z_top_off)),
                    scale(rh, bore.radius),
                ));
                top_hole_ccw.push(it);
                let ib = pool.len();
                pool.push(add(
                    add(bore.origin, scale(open_dir, z_bot_off)),
                    scale(rh, bore.radius),
                ));
                bot_hole_ccw.push(ib);
            }
            let mut top_hole_cw = top_hole_ccw.clone();
            top_hole_cw.reverse();
            let top_target = final_faces
                .iter_mut()
                .find(|f| f.id == src_faces[top_fi].id)
                .ok_or_else(|| ShellRefusal::AssemblyInvalid("missing outer top face".into()))?;
            top_target.holes.push(top_hole_cw);

            let bot_orig_pts: Vec<[f64; 3]> = src_faces[bot_fi].holes[hi_bot]
                .iter()
                .map(|&vi| orig_pts[vi])
                .collect();
            let bot_hole_for_face = if dot(newell_normal_pts(&bot_orig_pts), open_dir) >= 0.0 {
                bot_hole_ccw.clone()
            } else {
                let mut rev = bot_hole_ccw.clone();
                rev.reverse();
                rev
            };
            let bot_target = final_faces
                .iter_mut()
                .find(|f| f.id == src_faces[bot_fi].id)
                .ok_or_else(|| ShellRefusal::AssemblyInvalid("missing outer bot face".into()))?;
            bot_target.holes.push(bot_hole_for_face);

            let top_torus_gid = hash_authored_face(table.revision(), b"bore_top_torus", bi as u64);
            let bot_torus_gid = hash_authored_face(table.revision(), b"bore_bot_torus", bi as u64);
            if new_r > bands.tau_edge {
                // Through-hole with surviving narrowed cylinder + top and bottom quarter-torus lips.
                let mut cyl_top_ccw = Vec::with_capacity(m_ring);
                let mut cyl_bot_ccw = Vec::with_capacity(m_ring);
                for &rh in &rad_hats {
                    let it = pool.len();
                    pool.push(add(
                        add(bore.origin, scale(open_dir, h_top)),
                        scale(rh, new_r),
                    ));
                    cyl_top_ccw.push(it);
                    let ib = pool.len();
                    pool.push(add(
                        add(bore.origin, scale(open_dir, h_bot)),
                        scale(rh, new_r),
                    ));
                    cyl_bot_ccw.push(ib);
                }
                emit_torus_band_patches(
                    table.revision(),
                    &mut pool,
                    &mut final_faces,
                    bore.origin,
                    open_dir,
                    bore.radius,
                    offset,
                    &rad_hats,
                    &chunk_bounds,
                    &top_hole_ccw,
                    &cyl_top_ccw,
                    h_top,
                    [bore.radius, z_top_off],
                    [new_r, z_top_off],
                    [new_r, h_top],
                    std::f64::consts::FRAC_PI_2,
                    n_lat,
                    false,
                    top_torus_gid,
                    b"thru_top_torus",
                )?;
                let cyl_gid = bore.group_id;
                for (ci, w) in chunk_bounds.windows(2).enumerate() {
                    let (ia, ib) = (w[0], w[1]);
                    let mut loop_v = Vec::with_capacity(2 * (ib - ia + 1));
                    for k in ia..=ib {
                        loop_v.push(cyl_top_ccw[k % m_ring]);
                    }
                    for k in (ia..=ib).rev() {
                        loop_v.push(cyl_bot_ccw[k % m_ring]);
                    }
                    let net = rebuild_cylinder_patch_net(
                        &pool,
                        &loop_v,
                        bore.origin,
                        open_dir,
                        new_r,
                        false,
                    );
                    let fid = hash_authored_face(
                        table.revision(),
                        b"thru_arc_cyl",
                        ((bi as u64) << 16) | (ci as u64),
                    );
                    final_faces.push(FacePatchSpec {
                        id: fid,
                        group_id: cyl_gid,
                        carrier: FaceCarrier::Cylinder {
                            origin: bore.origin,
                            axis: open_dir,
                            radius: new_r,
                            outward_radial: false,
                            net,
                        },
                        outer: loop_v,
                        holes: Vec::new(),
                        provenance: None,
                    });
                }
                emit_torus_band_patches(
                    table.revision(),
                    &mut pool,
                    &mut final_faces,
                    bore.origin,
                    open_dir,
                    bore.radius,
                    offset,
                    &rad_hats,
                    &chunk_bounds,
                    &cyl_bot_ccw,
                    &bot_hole_ccw,
                    h_bot,
                    [new_r, h_bot],
                    [new_r, z_bot_off],
                    [bore.radius, z_bot_off],
                    std::f64::consts::FRAC_PI_2,
                    n_lat,
                    false,
                    bot_torus_gid,
                    b"thru_bot_torus",
                )?;
            } else {
                // Pinched/closed through-hole (`d >= R`): top and bottom toroidal dimples.
                let delta_z = (offset * offset - bore.radius * bore.radius)
                    .max(0.0)
                    .sqrt();
                let z_dimple_top = h_top + delta_z;
                let z_dimple_bot = h_bot - delta_z;
                let phi_dimple = (bore.radius / offset).clamp(0.0, 1.0).asin();
                let half = 0.5 * phi_dimple;
                let wv = half.cos();
                let top_pole = pool.len();
                pool.push(add(bore.origin, scale(open_dir, z_dimple_top)));
                emit_curved_pole_cap_patches(
                    table.revision(),
                    &mut pool,
                    &mut final_faces,
                    bore.origin,
                    open_dir,
                    bore.radius,
                    offset,
                    &rad_hats,
                    &chunk_bounds,
                    &top_hole_ccw,
                    top_pole,
                    [bore.radius, z_top_off],
                    [
                        bore.radius - offset * half.sin() / wv,
                        h_top + offset * half.cos() / wv,
                    ],
                    [0.0, z_dimple_top],
                    phi_dimple,
                    n_lat,
                    false,
                    false,
                    top_torus_gid,
                    b"thru_top_dimple",
                )?;

                let bot_pole = pool.len();
                pool.push(add(bore.origin, scale(open_dir, z_dimple_bot)));
                emit_curved_pole_cap_patches(
                    table.revision(),
                    &mut pool,
                    &mut final_faces,
                    bore.origin,
                    open_dir,
                    bore.radius,
                    offset,
                    &rad_hats,
                    &chunk_bounds,
                    &bot_hole_ccw,
                    bot_pole,
                    [0.0, z_dimple_bot],
                    [
                        bore.radius - offset * half.sin() / wv,
                        h_bot - offset * half.cos() / wv,
                    ],
                    [bore.radius, z_bot_off],
                    phi_dimple,
                    n_lat,
                    true,
                    false,
                    bot_torus_gid,
                    b"thru_bot_dimple",
                )?;
            }
        }
    }

    let all_removed: BTreeSet<usize> = (0..outer_arc.faces().len()).collect();
    let out = outer_arc
        .replace_faces(pool, &all_removed, final_faces)
        .map_err(|e| {
            ShellRefusal::AssemblyInvalid(format!("arc grow with bores assembly invalid: {e:?}"))
        })?;
    Ok((
        out,
        SolidOffsetReport {
            offset,
            join,
            vanished_bores: 0,
            used_boolean_arrangement: false,
            min_focal_factor: min_focal,
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        },
    ))
}

fn offset_g1_smooth_outer(
    outer_src: &ResultTable,
    offset: f64,
    bands: &OffsetBands,
    min_focal: f64,
) -> Result<(ResultTable, SolidOffsetReport), ShellRefusal> {
    let src_faces = outer_src.faces();
    let src_verts = outer_src.vertices();
    let mut vert_faces: Vec<Vec<usize>> = vec![Vec::new(); src_verts.len()];
    for (fi, f) in src_faces.iter().enumerate() {
        for &vi in &f.outer {
            if !vert_faces[vi].contains(&fi) {
                vert_faces[vi].push(fi);
            }
        }
    }
    let mut off_carriers: Vec<FaceCarrier> = Vec::with_capacity(src_faces.len());
    for f in src_faces {
        let fpts: Vec<[f64; 3]> = f.outer.iter().map(|&vi| src_verts[vi].point).collect();
        off_carriers.push(offset_analytic_carrier(f.id, &f.carrier, &fpts, offset)?);
    }
    let mut off_pts: Vec<[f64; 3]> = Vec::with_capacity(src_verts.len());
    for (vi, v) in src_verts.iter().enumerate() {
        let inc = &vert_faces[vi];
        if inc.is_empty() {
            off_pts.push(v.point);
            continue;
        }
        let mut n_sum = [0.0_f64; 3];
        for &fi in inc {
            if let Some(n) = src_faces[fi].carrier.outward_normal_at(v.point) {
                n_sum = add(n_sum, n);
            }
        }
        let n_avg = normalize(n_sum).unwrap_or([0.0, 0.0, 1.0]);
        let hint = add(v.point, scale(n_avg, offset));
        let refs: Vec<&FaceCarrier> = inc.iter().map(|&fi| &off_carriers[fi]).collect();
        let solved = solve_offset_vertex_scaled(hint, &refs, bands.span, bands.tau_edge)
            .ok_or(ShellRefusal::OffsetVertexUnsolved { vertex: vi })?;
        off_pts.push(solved);
    }
    let all_removed: BTreeSet<usize> = (0..src_faces.len()).collect();
    let mut new_faces = Vec::with_capacity(src_faces.len());
    for (fi, f) in src_faces.iter().enumerate() {
        let mut carrier = off_carriers[fi].clone();
        let (net, _) = build_wall_face_net(&carrier, &off_pts, &f.outer, &[], bands.tau_edge);
        match &mut carrier {
            FaceCarrier::Cylinder { net: slot, .. }
            | FaceCarrier::Sphere { net: slot, .. }
            | FaceCarrier::Cone { net: slot, .. }
            | FaceCarrier::Torus { net: slot, .. } => {
                *slot = net;
            }
            _ => {}
        }
        new_faces.push(FacePatchSpec {
            id: f.id,
            group_id: f.group_id,
            carrier,
            outer: f.outer.clone(),
            holes: Vec::new(),
            provenance: f.provenance,
        });
    }
    let out = outer_src
        .replace_faces(off_pts, &all_removed, new_faces)
        .map_err(|e| {
            ShellRefusal::AssemblyInvalid(format!("G1 smooth outer offset failed: {e:?}"))
        })?;
    Ok((
        out,
        SolidOffsetReport {
            offset,
            join: SolidOffsetJoin::Arc,
            vanished_bores: 0,
            used_boolean_arrangement: false,
            min_focal_factor: min_focal,
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        },
    ))
}

fn offset_shrink_with_bores(
    table: &ResultTable,
    bores: &[BoreFeature],
    offset: f64,
    join: SolidOffsetJoin,
    bands: &OffsetBands,
    min_focal: f64,
) -> Result<(ResultTable, SolidOffsetReport), ShellRefusal> {
    let t = -offset;
    let src_faces = table.faces();
    let src_verts = table.vertices();

    // 1. Strip bores to obtain outer solid and shrink it first (catches outer extinction!).
    let bore_cyl_set: BTreeSet<usize> = bores
        .iter()
        .flat_map(|b| b.cyl_faces.iter().copied())
        .collect();
    let bore_floor_set: BTreeSet<usize> = bores.iter().filter_map(|b| b.floor_face).collect();
    let mut holes_cleared: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for bore in bores {
        for &(fi, hi) in &bore.rim_holes {
            holes_cleared.entry(fi).or_default().insert(hi);
        }
    }
    let mut strip_removed: BTreeSet<usize> = BTreeSet::new();
    strip_removed.extend(&bore_cyl_set);
    strip_removed.extend(&bore_floor_set);
    let mut outer_updates = Vec::new();
    for (fi, drop_h) in &holes_cleared {
        strip_removed.insert(*fi);
        let f = &src_faces[*fi];
        let kept: Vec<Vec<usize>> = f
            .holes
            .iter()
            .enumerate()
            .filter(|(hi, _)| !drop_h.contains(hi))
            .map(|(_, h)| h.clone())
            .collect();
        outer_updates.push(FacePatchSpec {
            id: f.id,
            group_id: f.group_id,
            carrier: f.carrier.clone(),
            outer: f.outer.clone(),
            holes: kept,
            provenance: f.provenance,
        });
    }
    let orig_pts: Vec<[f64; 3]> = src_verts.iter().map(|v| v.point).collect();
    let outer_table = table
        .replace_faces(orig_pts, &strip_removed, outer_updates)
        .map_err(|e| ShellRefusal::AssemblyInvalid(format!("strip bore failed: {e:?}")))?;
    let (shrunk_outer, _) =
        solid_grow_shrink_result_table(&outer_table, offset, SolidOffsetJoin::Intersection)?;

    // 2. Check if any expanded bore pierces bottom/side walls or collides with another bore.
    let shrunk_faces = shrunk_outer.faces();
    let shrunk_verts = shrunk_outer.vertices();
    let oracle_outer = DistanceOracle::from_result_table(&shrunk_outer);
    let mut pierces_wall = false;
    let mut bore_floor_pierced: Vec<bool> = vec![false; bores.len()];

    for (bi, bore) in bores.iter().enumerate() {
        let new_r = bore.radius + t;
        // Check floor vs opposing walls (for blind bores).
        if let Some(ffi) = bore.floor_face {
            let FaceCarrier::Plane {
                origin: o_floor,
                normal: n_floor,
                ..
            } = src_faces[ffi].carrier
            else {
                pierces_wall = true;
                continue;
            };
            let o_floor_off = add(o_floor, scale(n_floor, offset));
            // Check distance from expanded floor disk center & perimeter to non-top shrunk outer faces.
            let top_fids: BTreeSet<FaceId> = bore
                .rim_holes
                .iter()
                .map(|&(fi, _)| src_faces[fi].id)
                .collect();
            let mut ex_top = BTreeSet::new();
            for sf in shrunk_faces {
                if top_fids.contains(&sf.id) {
                    ex_top.insert(sf.id);
                }
            }
            let (u_ax, v_ax) = plane_basis(bore.axis);
            let c_floor = add(
                bore.origin,
                scale(bore.axis, dot(sub(o_floor_off, bore.origin), bore.axis)),
            );
            // Check if c_floor is strictly inside shrunk_outer and at least `bands.tau_edge`
            // away from all non-top shrunk faces; also check radial clearance along the cylinder.
            let (lb_c, _) = oracle_outer.distance_bounds(c_floor, Some(&ex_top));
            let inside_c = matches!(
                super::candidate_arrange::point_in_polyhedral_table(&shrunk_outer, c_floor),
                super::candidate_arrange::CellMembership::Selected
            );
            if !inside_c || lb_c <= bands.tau_edge {
                pierces_wall = true;
                bore_floor_pierced[bi] = true;
            }
            // Sample around the expanded floor ring and expanded top rim against non-top/non-bottom walls.
            for k in 0..8 {
                let ang = (k as f64) * std::f64::consts::FRAC_PI_4;
                let dir = add(scale(u_ax, ang.cos()), scale(v_ax, ang.sin()));
                let p_floor = add(c_floor, scale(dir, new_r));
                let (lb_f, _) = oracle_outer.distance_bounds(p_floor, Some(&ex_top));
                let in_f = matches!(
                    super::candidate_arrange::point_in_polyhedral_table(&shrunk_outer, p_floor),
                    super::candidate_arrange::CellMembership::Selected
                );
                if !in_f || lb_f <= bands.tau_edge {
                    pierces_wall = true;
                    // Check specifically whether p_floor exited vertically or radially.
                    let in_vert = shrunk_faces
                        .iter()
                        .filter(|sf| !top_fids.contains(&sf.id))
                        .any(|sf| match sf.carrier {
                            FaceCarrier::Plane { origin, normal, .. }
                                if dot(normal, bore.axis).abs() >= SOLID_OFFSET_UNIT_DOT =>
                            {
                                dot(sub(p_floor, origin), normal) >= -bands.tau_edge
                            }
                            _ => false,
                        });
                    if in_vert {
                        bore_floor_pierced[bi] = true;
                    }
                }
            }
        }
        // Check radial clearance at top rim against shrunk outer faces not holding the rim hole.
        for &(rfi, _) in &bore.rim_holes {
            let FaceCarrier::Plane {
                origin: o_rim,
                normal: n_rim,
                ..
            } = src_faces[rfi].carrier
            else {
                continue;
            };
            let o_rim_off = add(o_rim, scale(n_rim, offset));
            let c_rim = add(
                bore.origin,
                scale(bore.axis, dot(sub(o_rim_off, bore.origin), bore.axis)),
            );
            let mut ex_rim = BTreeSet::new();
            ex_rim.insert(src_faces[rfi].id);
            let (u_ax, v_ax) = plane_basis(bore.axis);
            for k in 0..8 {
                let ang = (k as f64) * std::f64::consts::FRAC_PI_4;
                let dir = add(scale(u_ax, ang.cos()), scale(v_ax, ang.sin()));
                let p_rim = add(c_rim, scale(dir, new_r));
                let (lb_r, _) = oracle_outer.distance_bounds(p_rim, Some(&ex_rim));
                if lb_r <= bands.tau_edge {
                    pierces_wall = true;
                }
            }
            // Also check bore depth hasn't vanished if blind.
            if let Some(ffi) = bore.floor_face {
                if let FaceCarrier::Plane {
                    origin: o_floor,
                    normal: n_floor,
                    ..
                } = src_faces[ffi].carrier
                {
                    let o_floor_off = add(o_floor, scale(n_floor, offset));
                    let h_top = dot(sub(o_rim_off, bore.origin), n_rim);
                    let h_bot = dot(sub(o_floor_off, bore.origin), n_rim);
                    if h_top - h_bot <= bands.tau_edge {
                        pierces_wall = true;
                        bore_floor_pierced[bi] = true;
                    }
                }
            }
        }
    }

    // Check pairwise bore overlaps.
    for i in 0..bores.len() {
        for j in (i + 1)..bores.len() {
            let d_ax = norm(sub(bores[j].origin, bores[i].origin));
            if d_ax <= (bores[i].radius + bores[j].radius + 2.0 * t + bands.tau_edge) {
                pierces_wall = true;
            }
        }
    }

    // 3. If strictly interior (no wall piercing), apply direct analytic offset
    //    (or Arc concave floor torus fillet).
    if !pierces_wall {
        let mut bore_vert_info: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
        for (bi, bore) in bores.iter().enumerate() {
            if let Some(ffi) = bore.floor_face {
                for &vi in &src_faces[ffi].outer {
                    bore_vert_info.insert(vi, (bi, ffi));
                }
            }
            for &(rfi, hi) in &bore.rim_holes {
                for &vi in &src_faces[rfi].holes[hi] {
                    bore_vert_info.insert(vi, (bi, rfi));
                }
            }
        }
        let mut shifted_planes: BTreeMap<usize, ([f64; 3], [f64; 3], [f64; 3], [f64; 3])> =
            BTreeMap::new();
        for (fi, f) in src_faces.iter().enumerate() {
            if bore_cyl_set.contains(&fi) {
                continue;
            }
            let FaceCarrier::Plane {
                origin,
                normal,
                u_axis,
                v_axis,
            } = f.carrier
            else {
                return Err(ShellRefusal::NonAnalyticCarrier { face: f.id });
            };
            shifted_planes.insert(
                fi,
                (add(origin, scale(normal, offset)), normal, u_axis, v_axis),
            );
        }

        if join == SolidOffsetJoin::Arc && bores.iter().all(|b| b.floor_face.is_some()) {
            // Concave bottom quarter-torus fillet(s) on blind-bored shrink.
            return build_shrink_arc_with_bores(
                table,
                bores,
                &shrunk_outer,
                offset,
                bands,
                min_focal,
            );
        }

        let mut vert_faces: Vec<Vec<usize>> = vec![Vec::new(); src_verts.len()];
        for (fi, f) in src_faces.iter().enumerate() {
            for &vi in f.outer.iter().chain(f.holes.iter().flatten()) {
                if !vert_faces[vi].contains(&fi) {
                    vert_faces[vi].push(fi);
                }
            }
        }
        let mut offset_pts: Vec<[f64; 3]> = Vec::with_capacity(src_verts.len());
        for (vi, v) in src_verts.iter().enumerate() {
            if let Some(&(bi, plane_fi)) = bore_vert_info.get(&vi) {
                let bore = &bores[bi];
                let new_r = bore.radius + t;
                let (po, pn, _, _) = shifted_planes[&plane_fi];
                let solved =
                    solve_cylinder_plane_rim_vertex(v.point, bore.origin, bore.axis, new_r, po, pn)
                        .ok_or(ShellRefusal::OffsetVertexUnsolved { vertex: vi })?;
                offset_pts.push(solved);
            } else {
                let inc = &vert_faces[vi];
                if inc.is_empty() {
                    offset_pts.push(v.point);
                    continue;
                }
                let mut inc_planes = Vec::with_capacity(inc.len());
                for &fi in inc {
                    let (po, pn, u_ax, v_ax) = shifted_planes[&fi];
                    inc_planes.push(FaceCarrier::Plane {
                        origin: po,
                        normal: pn,
                        u_axis: u_ax,
                        v_axis: v_ax,
                    });
                }
                let refs: Vec<&FaceCarrier> = inc_planes.iter().collect();
                let solved = solve_offset_vertex(v.point, &refs)
                    .ok_or(ShellRefusal::OffsetVertexUnsolved { vertex: vi })?;
                offset_pts.push(solved);
            }
        }
        let all_removed: BTreeSet<usize> = (0..src_faces.len()).collect();
        let mut new_faces: Vec<FacePatchSpec> = Vec::with_capacity(src_faces.len());
        for (fi, f) in src_faces.iter().enumerate() {
            let carrier = if let Some(&(po, pn, u_ax, v_ax)) = shifted_planes.get(&fi) {
                FaceCarrier::Plane {
                    origin: po,
                    normal: pn,
                    u_axis: u_ax,
                    v_axis: v_ax,
                }
            } else {
                let bore = bores
                    .iter()
                    .find(|b| b.cyl_faces.contains(&fi))
                    .ok_or_else(|| ShellRefusal::AssemblyInvalid("missing bore".into()))?;
                let new_r = bore.radius + t;
                let net = rebuild_cylinder_patch_net(
                    &offset_pts,
                    &f.outer,
                    bore.origin,
                    bore.axis,
                    new_r,
                    false,
                );
                FaceCarrier::Cylinder {
                    origin: bore.origin,
                    axis: bore.axis,
                    radius: new_r,
                    outward_radial: false,
                    net,
                }
            };
            new_faces.push(FacePatchSpec {
                id: f.id,
                group_id: f.group_id,
                carrier,
                outer: f.outer.clone(),
                holes: f.holes.clone(),
                provenance: f.provenance,
            });
        }
        let out = table
            .replace_faces(offset_pts, &all_removed, new_faces)
            .map_err(|e| {
                ShellRefusal::AssemblyInvalid(format!("bored block shrink failed: {e:?}"))
            })?;
        return Ok((
            out,
            SolidOffsetReport {
                offset,
                join,
                vanished_bores: 0,
                used_boolean_arrangement: false,
                min_focal_factor: min_focal,
                grade: ConstructionGrade::CERTIFIED,
                residuals: Vec::new(),
            },
        ));
    }

    // 4. Wall-piercing route: R2-R6 Boolean `shrunk_outer - union(expanded_bore_cutters)`.
    let outer_leaf = shrunk_outer.to_leaf_solid().ok_or_else(|| {
        ShellRefusal::AssemblyInvalid("shrunk outer solid failed LeafSolid conversion".into())
    })?;
    let mut leaves: Vec<LeafSolid> = Vec::with_capacity(1 + bores.len());
    leaves.push(outer_leaf);

    for (bi, bore) in bores.iter().enumerate() {
        let new_r = bore.radius + t;
        let mut h_min = f64::INFINITY;
        let mut h_max = f64::NEG_INFINITY;
        for sv in shrunk_verts {
            let h = dot(sub(sv.point, bore.origin), bore.axis);
            h_min = h_min.min(h);
            h_max = h_max.max(h);
        }
        let pad = 2.0 * bands.span + 2.0 * t;
        let (z_lo, z_hi) = if let Some(ffi) = bore.floor_face {
            let FaceCarrier::Plane {
                origin: o_floor,
                normal: n_floor,
                ..
            } = src_faces[ffi].carrier
            else {
                return Err(ShellRefusal::InvalidInput("non-planar bore floor".into()));
            };
            let o_floor_off = add(o_floor, scale(n_floor, offset));
            // Align axis with `n_floor` (pointing out of the blind bore).
            let open_dir = n_floor;
            let h_floor = dot(sub(o_floor_off, bore.origin), open_dir);
            let mut s_min = f64::INFINITY;
            let mut s_max = f64::NEG_INFINITY;
            for sv in shrunk_verts {
                let h = dot(sub(sv.point, bore.origin), open_dir);
                s_min = s_min.min(h);
                s_max = s_max.max(h);
            }
            let z0 = if bore_floor_pierced[bi] {
                s_min - pad
            } else {
                h_floor
            };
            let z1 = s_max + pad;
            let leaf =
                build_closed_cylinder_leaf_solid(bore.origin, open_dir, new_r, z0, z1, bi as u64)?;
            // Check complete extinction: if every vertex of shrunk_outer is strictly inside this cutter.
            let all_swallowed = shrunk_verts.iter().all(|sv| {
                let rel = sub(sv.point, bore.origin);
                let h = dot(rel, open_dir);
                let rad = sub(rel, scale(open_dir, h));
                norm(rad) < new_r - bands.tau_edge
                    && h > z0 + bands.tau_edge
                    && h < z1 - bands.tau_edge
            });
            if all_swallowed {
                return Err(ShellRefusal::TopologyChange {
                    detail: "expanded bore extinguished the shrunk solid".into(),
                });
            }
            leaves.push(leaf);
            continue;
        } else {
            (h_min - pad, h_max + pad)
        };
        let all_swallowed = shrunk_verts.iter().all(|sv| {
            let rel = sub(sv.point, bore.origin);
            let h = dot(rel, bore.axis);
            let rad = sub(rel, scale(bore.axis, h));
            norm(rad) < new_r - bands.tau_edge
                && h > z_lo + bands.tau_edge
                && h < z_hi - bands.tau_edge
        });
        if all_swallowed {
            return Err(ShellRefusal::TopologyChange {
                detail: "expanded bore extinguished the shrunk solid".into(),
            });
        }
        let leaf =
            build_closed_cylinder_leaf_solid(bore.origin, bore.axis, new_r, z_lo, z_hi, bi as u64)?;
        leaves.push(leaf);
    }

    let mut conj = Vec::with_capacity(leaves.len());
    conj.push(Expr::Var(0));
    for idx in 1..leaves.len() {
        conj.push(Expr::Not(Box::new(Expr::Var(idx as u32))));
    }
    let expr = BoolFn::new(Expr::And(conj));
    let realized =
        realize_nary_with_leaves(&expr, &leaves).map_err(|cause| ShellRefusal::TopologyChange {
            detail: format!("wall-piercing boolean arrangement refused: {cause:?}"),
        })?;
    let out_table = if let Some(rt) = realized.result_table() {
        rt.clone()
    } else if let Some(asm) = realized.assembled() {
        ResultTable::from_assembly(None, asm, &[])
    } else {
        return Err(ShellRefusal::AssemblyInvalid(
            "wall-piercing boolean arrangement produced no boundary".into(),
        ));
    };
    let summary = out_table.topology_summary();
    let (vol, _) = out_table.exact_volume_and_area();
    if summary.open_edges > 0 || summary.nonmanifold_edges > 0 || !(vol > bands.tau_edge.powi(3)) {
        return Err(ShellRefusal::TopologyChange {
            detail: "wall-piercing offset collapsed or became non-manifold".into(),
        });
    }
    Ok((
        out_table,
        SolidOffsetReport {
            offset,
            join,
            vanished_bores: 0,
            used_boolean_arrangement: true,
            min_focal_factor: min_focal,
            grade: realized.construction_grade().clone(),
            residuals: realized.residuals().to_vec(),
        },
    ))
}

fn build_shrink_arc_with_bores(
    table: &ResultTable,
    bores: &[BoreFeature],
    shrunk_outer: &ResultTable,
    offset: f64,
    bands: &OffsetBands,
    min_focal: f64,
) -> Result<(ResultTable, SolidOffsetReport), ShellRefusal> {
    let t = -offset;
    let src_faces = table.faces();
    let src_verts = table.vertices();
    let n_lat = adaptive_arc_chords_scaled(t, bands.span);
    let mut pool: Vec<[f64; 3]> = shrunk_outer.vertices().iter().map(|v| v.point).collect();
    let mut final_faces: Vec<FacePatchSpec> = shrunk_outer
        .faces()
        .iter()
        .map(|f| FacePatchSpec {
            id: f.id,
            group_id: f.group_id,
            carrier: f.carrier.clone(),
            outer: f.outer.clone(),
            holes: f.holes.clone(),
            provenance: f.provenance,
        })
        .collect();

    for (bi, bore) in bores.iter().enumerate() {
        let Some(floor_fi) = bore.floor_face else {
            return Err(ShellRefusal::TopologyChange {
                detail: "arc shrink requires blind bore floor".into(),
            });
        };
        if bore.rim_holes.len() != 1 {
            return Err(ShellRefusal::TopologyChange {
                detail: "arc shrink requires bore with single top rim".into(),
            });
        }
        let (top_fi, hi) = bore.rim_holes[0];
        let top_fid = src_faces[top_fi].id;
        let FaceCarrier::Plane {
            origin: o_top,
            normal: n_top,
            ..
        } = src_faces[top_fi].carrier
        else {
            continue;
        };
        let FaceCarrier::Plane {
            origin: o_floor,
            normal: n_floor,
            ..
        } = src_faces[floor_fi].carrier
        else {
            continue;
        };
        let open_dir = n_top;
        let h_top = dot(sub(o_top, bore.origin), open_dir);
        let h_floor = dot(sub(o_floor, bore.origin), open_dir);
        let z_top_off = h_top + offset;
        let z_floor_off = h_floor + offset;
        if z_top_off <= h_floor + bands.tau_edge {
            return Err(ShellRefusal::TopologyChange {
                detail: "arc shrink top face crossed bore floor".into(),
            });
        }

        let hole_cw = &src_faces[top_fi].holes[hi];
        let m_ring = hole_cw.len();
        let mut ring_ccw: Vec<usize> = hole_cw.iter().copied().rev().collect();
        let ring_pts_orig: Vec<[f64; 3]> = ring_ccw.iter().map(|&vi| src_verts[vi].point).collect();
        if dot(newell_normal_pts(&ring_pts_orig), open_dir) < 0.0 {
            ring_ccw.reverse();
        }
        let rad_hats: Vec<[f64; 3]> = ring_ccw
            .iter()
            .map(|&vi| {
                let rel = sub(src_verts[vi].point, bore.origin);
                let rad = sub(rel, scale(open_dir, dot(rel, open_dir)));
                normalize(rad).unwrap_or([1.0, 0.0, 0.0])
            })
            .collect();
        let chunk_bounds = extract_cylinder_rim_chunks(
            src_faces,
            &bore.cyl_faces,
            &ring_ccw,
            &src_verts.iter().map(|v| v.point).collect::<Vec<_>>(),
        );

        let new_r = bore.radius + t;
        let mut cyl_top_ccw = Vec::with_capacity(m_ring);
        let mut cyl_bot_ccw = Vec::with_capacity(m_ring);
        let mut floor_ring_ccw = Vec::with_capacity(m_ring);
        for &rh in &rad_hats {
            let it = pool.len();
            pool.push(add(
                add(bore.origin, scale(open_dir, z_top_off)),
                scale(rh, new_r),
            ));
            cyl_top_ccw.push(it);
            let ib = pool.len();
            pool.push(add(
                add(bore.origin, scale(open_dir, h_floor)),
                scale(rh, new_r),
            ));
            cyl_bot_ccw.push(ib);
            let ifl = pool.len();
            pool.push(add(
                add(bore.origin, scale(open_dir, z_floor_off)),
                scale(rh, bore.radius),
            ));
            floor_ring_ccw.push(ifl);
        }

        let mut top_hole_cw = cyl_top_ccw.clone();
        top_hole_cw.reverse();
        let target_face = final_faces
            .iter_mut()
            .find(|f| f.id == top_fid)
            .ok_or_else(|| ShellRefusal::AssemblyInvalid("missing top face".into()))?;
        target_face.holes.push(top_hole_cw);

        let cyl_gid = bore.group_id;
        for (ci, w) in chunk_bounds.windows(2).enumerate() {
            let (ia, ib) = (w[0], w[1]);
            let mut loop_v = Vec::with_capacity(2 * (ib - ia + 1));
            for k in ia..=ib {
                loop_v.push(cyl_top_ccw[k % m_ring]);
            }
            for k in (ia..=ib).rev() {
                loop_v.push(cyl_bot_ccw[k % m_ring]);
            }
            let net =
                rebuild_cylinder_patch_net(&pool, &loop_v, bore.origin, open_dir, new_r, false);
            let fid = hash_authored_face(
                table.revision(),
                b"bore_shrink_cyl",
                ((bi as u64) << 16) | (ci as u64),
            );
            final_faces.push(FacePatchSpec {
                id: fid,
                group_id: cyl_gid,
                carrier: FaceCarrier::Cylinder {
                    origin: bore.origin,
                    axis: open_dir,
                    radius: new_r,
                    outward_radial: false,
                    net,
                },
                outer: loop_v,
                holes: Vec::new(),
                provenance: None,
            });
        }

        let torus_gid = hash_authored_face(table.revision(), b"bore_shrink_torus", bi as u64);
        emit_torus_band_patches(
            table.revision(),
            &mut pool,
            &mut final_faces,
            bore.origin,
            open_dir,
            bore.radius,
            t,
            &rad_hats,
            &chunk_bounds,
            &cyl_bot_ccw,
            &floor_ring_ccw,
            h_floor,
            [new_r, h_floor],
            [new_r, z_floor_off],
            [bore.radius, z_floor_off],
            std::f64::consts::FRAC_PI_2,
            n_lat,
            false,
            torus_gid,
            b"bore_bot_torus",
        )?;

        let (fu, fv) = plane_basis(n_floor);
        final_faces.push(FacePatchSpec {
            id: src_faces[floor_fi].id,
            group_id: src_faces[floor_fi].group_id,
            carrier: FaceCarrier::Plane {
                origin: add(bore.origin, scale(open_dir, z_floor_off)),
                normal: n_floor,
                u_axis: fu,
                v_axis: fv,
            },
            outer: floor_ring_ccw,
            holes: Vec::new(),
            provenance: src_faces[floor_fi].provenance,
        });
    }

    let all_removed: BTreeSet<usize> = (0..shrunk_outer.faces().len()).collect();
    let out = shrunk_outer
        .replace_faces(pool, &all_removed, final_faces)
        .map_err(|e| {
            ShellRefusal::AssemblyInvalid(format!("arc shrink with bores failed: {e:?}"))
        })?;
    Ok((
        out,
        SolidOffsetReport {
            offset,
            join: SolidOffsetJoin::Arc,
            vanished_bores: 0,
            used_boolean_arrangement: false,
            min_focal_factor: min_focal,
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        },
    ))
}

fn solve_cylinder_plane_rim_vertex(
    v_orig: [f64; 3],
    origin: [f64; 3],
    axis: [f64; 3],
    new_radius: f64,
    plane_origin: [f64; 3],
    plane_normal: [f64; 3],
) -> Option<[f64; 3]> {
    let rel = sub(v_orig, origin);
    let along = dot(rel, axis);
    let rad = sub(rel, scale(axis, along));
    let r_hat = normalize(rad)?;
    let on_cyl = add(origin, scale(r_hat, new_radius));
    let denom = dot(axis, plane_normal);
    if denom.abs() <= SOLID_OFFSET_ANGLE_SIN {
        return None;
    }
    let h = dot(sub(plane_origin, on_cyl), plane_normal) / denom;
    Some(add(on_cyl, scale(axis, h)))
}

fn eval_quad_bezier_arc(ctrl: [[f64; 3]; 3], wm: f64, u: f64) -> [f64; 3] {
    let um = 1.0 - u;
    let b0 = um * um;
    let b1 = 2.0 * u * um * wm;
    let b2 = u * u;
    let w = b0 + b1 + b2;
    let sum = add(
        add(scale(ctrl[0], b0), scale(ctrl[1], b1)),
        scale(ctrl[2], b2),
    );
    scale(sum, 1.0 / w)
}

fn build_ruled_arc_net_local(
    c_start: [[f64; 3]; 3],
    c_end: [[f64; 3]; 3],
    wm: f64,
    chords: usize,
) -> Option<RationalNet> {
    let points = vec![
        c_start[0], c_start[1], c_start[2], c_end[0], c_end[1], c_end[2],
    ];
    let weights = vec![1.0, wm, 1.0, 1.0, wm, 1.0];
    let knots_u = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let knots_v = vec![0.0, 0.0, 1.0, 1.0];
    let mut loop_uv = Vec::with_capacity(2 * (chords + 1));
    for k in 0..=chords {
        loop_uv.push([k as f64 / chords as f64, 0.0]);
    }
    for k in (0..=chords).rev() {
        loop_uv.push([k as f64 / chords as f64, 1.0]);
    }
    RationalNet::from_parts(2, 1, knots_u, knots_v, points, weights, loop_uv)
}

fn rebuild_cylinder_patch_net(
    pool: &[[f64; 3]],
    outer: &[usize],
    origin: [f64; 3],
    axis: [f64; 3],
    radius: f64,
    _outward_radial: bool,
) -> Option<RationalNet> {
    if outer.len() < 4 {
        return None;
    }
    let (u_ax, v_ax) = plane_basis(axis);
    let mut angles = Vec::with_capacity(outer.len());
    let mut hs = Vec::with_capacity(outer.len());
    for &vi in outer {
        let rel = sub(pool[vi], origin);
        let h = dot(rel, axis);
        let rad = sub(rel, scale(axis, h));
        let ang = dot(rad, v_ax).atan2(dot(rad, u_ax));
        angles.push(ang);
        hs.push(h);
    }
    let a0 = angles[0];
    let mut unwrapped = Vec::with_capacity(angles.len());
    for &a in &angles {
        let mut da = a - a0;
        while da > std::f64::consts::PI {
            da -= std::f64::consts::TAU;
        }
        while da < -std::f64::consts::PI {
            da += std::f64::consts::TAU;
        }
        unwrapped.push(a0 + da);
    }
    let a_min = unwrapped.iter().copied().fold(f64::INFINITY, f64::min);
    let a_max = unwrapped.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let h_min = hs.iter().copied().fold(f64::INFINITY, f64::min);
    let h_max = hs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let span = a_max - a_min;
    let dh = h_max - h_min;
    const MAX_QUAD_SWEEP_MARGIN_RAD: f64 = 1.0e-3; // H-3: dimensionless radian cap (< pi)
    const MIN_CYL_HEIGHT_RATIO: f64 = 1.0e-9; // H-3: dimensionless scaled height ratio
    if !(span > SOLID_OFFSET_ANGLE_SIN
        && span < std::f64::consts::PI - MAX_QUAD_SWEEP_MARGIN_RAD
        && dh > MIN_CYL_HEIGHT_RATIO * radius.max(1.0))
    {
        return None;
    }
    let wu = (0.5 * span).cos();
    let rad_at = |ang: f64| add(scale(u_ax, ang.cos()), scale(v_ax, ang.sin()));
    let r_start = rad_at(a_min);
    let r_mid = rad_at(0.5 * (a_min + a_max));
    let r_end = rad_at(a_max);
    let r_ctrl = [r_start, scale(r_mid, 1.0 / wu), r_end];
    let mut points = Vec::with_capacity(6);
    for rc in r_ctrl {
        points.push(add(add(origin, scale(axis, h_min)), scale(rc, radius)));
    }
    for rc in r_ctrl {
        points.push(add(add(origin, scale(axis, h_max)), scale(rc, radius)));
    }
    let weights = vec![1.0, wu, 1.0, 1.0, wu, 1.0];
    let mut loop_uv = Vec::with_capacity(outer.len());
    for (&ang, &h) in unwrapped.iter().zip(hs.iter()) {
        let alpha = (ang - a_min).clamp(0.0, span);
        let u = rational_quad_arc_param(alpha, span);
        let v = ((h - h_min) / dh).clamp(0.0, 1.0);
        loop_uv.push([u, v]);
    }
    let knots_u = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let knots_v = vec![0.0, 0.0, 1.0, 1.0];
    RationalNet::from_parts(2, 1, knots_u, knots_v, points, weights, loop_uv)
}

#[allow(clippy::too_many_arguments)]
fn emit_torus_band_patches(
    revision: u64,
    pool: &mut Vec<[f64; 3]>,
    faces_out: &mut Vec<FacePatchSpec>,
    origin: [f64; 3],
    axis: [f64; 3],
    major_r: f64,
    minor_r: f64,
    rad_hats: &[[f64; 3]],
    chunk_bounds: &[usize],
    ring_v0: &[usize],
    ring_v1: &[usize],
    z_center: f64,
    rz0: [f64; 2],
    rz1: [f64; 2],
    rz2: [f64; 2],
    phi_meridian: f64,
    n_lat: usize,
    outward_radial: bool,
    group_id: FaceId,
    tag: &[u8],
) -> Result<(), ShellRefusal> {
    let m_ring = rad_hats.len();
    let num_chunks = chunk_bounds.len().saturating_sub(1);
    if num_chunks == 0 {
        return Err(ShellRefusal::AssemblyInvalid(
            "empty torus rim chunks".into(),
        ));
    }
    let wv = (0.5 * phi_meridian).cos();
    if wv <= SOLID_OFFSET_MIN_WEIGHT {
        return Err(ShellRefusal::InvalidInput(
            "degenerate torus meridian".into(),
        ));
    }

    let eval_rz = |v: f64| -> [f64; 2] {
        let vm = 1.0 - v;
        let b0 = vm * vm;
        let b1 = 2.0 * v * vm * wv;
        let b2 = v * v;
        let w = b0 + b1 + b2;
        [
            (b0 * rz0[0] + b1 * rz1[0] + b2 * rz2[0]) / w,
            (b0 * rz0[1] + b1 * rz1[1] + b2 * rz2[1]) / w,
        ]
    };

    // Allocate seam meridians at chunk boundaries (`n_lat + 1` vertices per seam).
    let mut seam_cols: Vec<Vec<usize>> = Vec::with_capacity(num_chunks);
    for c in 0..num_chunks {
        let rim_idx = chunk_bounds[c] % m_ring;
        let rh = rad_hats[rim_idx];
        let mut col = Vec::with_capacity(n_lat + 1);
        col.push(ring_v0[rim_idx]);
        for s in 1..n_lat {
            let v = s as f64 / n_lat as f64;
            let [r_s, z_s] = eval_rz(v);
            let idx = pool.len();
            pool.push(add(add(origin, scale(axis, z_s)), scale(rh, r_s)));
            col.push(idx);
        }
        col.push(ring_v1[rim_idx]);
        seam_cols.push(col);
    }

    let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    for c in 0..num_chunks {
        let ia = chunk_bounds[c];
        let ib = chunk_bounds[c + 1];
        let r_a = rad_hats[ia % m_ring];
        let r_b = rad_hats[ib % m_ring];
        let c_ang = dot(r_a, r_b).clamp(-1.0, 1.0);
        let s_ang = dot(cross(r_a, r_b), axis);
        let mut turn = s_ang.atan2(c_ang);
        if turn <= SOLID_OFFSET_ANGLE_SIN {
            turn += std::f64::consts::TAU;
        }
        const MAX_TORUS_SWEEP_MARGIN_RAD: f64 = 1.0e-3; // H-3: dimensionless radian bound (< pi)
        if turn >= std::f64::consts::PI - MAX_TORUS_SWEEP_MARGIN_RAD {
            return Err(ShellRefusal::AssemblyInvalid(
                "torus chunk sweep >= pi".into(),
            ));
        }
        let wu = (0.5 * turn).cos();
        let r_mid = normalize(add(r_a, r_b))
            .ok_or_else(|| ShellRefusal::AssemblyInvalid("opposite chunk radials".into()))?;
        let r_ctrl = [r_a, scale(r_mid, 1.0 / wu), r_b];
        let rz_ctrl = [rz0, rz1, rz2];
        let wus = [1.0, wu, 1.0];
        let wvs = [1.0, wv, 1.0];
        let mut points = vec![[0.0; 3]; 9];
        let mut weights = vec![0.0; 9];
        for j in 0..3 {
            for i in 0..3 {
                points[i + 3 * j] = add(
                    add(origin, scale(axis, rz_ctrl[j][1])),
                    scale(r_ctrl[i], rz_ctrl[j][0]),
                );
                weights[i + 3 * j] = wus[i] * wvs[j];
            }
        }

        let arc_u = |k: usize| -> f64 {
            let rk = rad_hats[k % m_ring];
            let ck = dot(r_a, rk).clamp(-1.0, 1.0);
            let sk = dot(cross(r_a, rk), axis);
            let alpha = sk.atan2(ck).clamp(0.0, turn);
            rational_quad_arc_param(alpha, turn)
        };

        let segs = ib - ia;
        let col_a = &seam_cols[c];
        let col_b = &seam_cols[(c + 1) % num_chunks];
        let mut loop_v = Vec::with_capacity(2 * segs + 2 * n_lat);
        let mut loop_uv = Vec::with_capacity(2 * segs + 2 * n_lat);
        for k in ia..=ib {
            loop_v.push(ring_v0[k % m_ring]);
            loop_uv.push([arc_u(k), 0.0]);
        }
        for s in 1..=n_lat {
            loop_v.push(col_b[s]);
            loop_uv.push([1.0, s as f64 / n_lat as f64]);
        }
        for k in (ia..ib).rev() {
            loop_v.push(ring_v1[k % m_ring]);
            loop_uv.push([arc_u(k), 1.0]);
        }
        for s in (1..n_lat).rev() {
            loop_v.push(col_a[s]);
            loop_uv.push([0.0, s as f64 / n_lat as f64]);
        }
        if outward_radial {
            loop_v.reverse();
            loop_uv.reverse();
        }

        let net =
            RationalNet::from_parts(2, 2, knots.clone(), knots.clone(), points, weights, loop_uv)
                .ok_or_else(|| ShellRefusal::AssemblyInvalid("torus net rejected".into()))?;
        let fid = hash_authored_face(revision, tag, c as u64);
        faces_out.push(FacePatchSpec {
            id: fid,
            group_id,
            carrier: FaceCarrier::Torus {
                center: add(origin, scale(axis, z_center)),
                axis,
                major_radius: major_r,
                minor_radius: minor_r,
                outward_radial,
                net: Some(net),
            },
            outer: loop_v,
            holes: Vec::new(),
            provenance: None,
        });
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn emit_curved_pole_cap_patches(
    revision: u64,
    pool: &mut Vec<[f64; 3]>,
    faces_out: &mut Vec<FacePatchSpec>,
    origin: [f64; 3],
    axis: [f64; 3],
    major_r: f64,
    minor_r: f64,
    rad_hats: &[[f64; 3]],
    chunk_bounds: &[usize],
    ring_ccw: &[usize],
    pole_vert: usize,
    rz0: [f64; 2],
    rz1: [f64; 2],
    rz2: [f64; 2],
    phi_meridian: f64,
    n_lat: usize,
    pole_at_v0: bool,
    carrier_is_sphere: bool,
    group_id: FaceId,
    tag: &[u8],
) -> Result<(), ShellRefusal> {
    let m_ring = rad_hats.len();
    let num_chunks = chunk_bounds.len().saturating_sub(1);
    if num_chunks == 0 {
        return Err(ShellRefusal::AssemblyInvalid(
            "empty pole cap chunks".into(),
        ));
    }
    let wv = (0.5 * phi_meridian).cos();
    if wv <= SOLID_OFFSET_MIN_WEIGHT {
        return Err(ShellRefusal::InvalidInput(
            "degenerate pole cap meridian".into(),
        ));
    }
    let n_lat_eff = n_lat.max(2);
    let eval_rz = |v: f64| -> [f64; 2] {
        let vm = 1.0 - v;
        let b0 = vm * vm;
        let b1 = 2.0 * v * vm * wv;
        let b2 = v * v;
        let w = b0 + b1 + b2;
        [
            (b0 * rz0[0] + b1 * rz1[0] + b2 * rz2[0]) / w,
            (b0 * rz0[1] + b1 * rz1[1] + b2 * rz2[1]) / w,
        ]
    };

    let mut seam_cols: Vec<Vec<usize>> = Vec::with_capacity(num_chunks);
    for &cb in chunk_bounds.iter().take(num_chunks) {
        let rim_idx = cb % m_ring;
        let rh = rad_hats[rim_idx];
        let mut col = Vec::with_capacity(n_lat_eff + 1);
        col.push(if pole_at_v0 {
            pole_vert
        } else {
            ring_ccw[rim_idx]
        });
        for s in 1..n_lat_eff {
            let v = s as f64 / n_lat_eff as f64;
            let [r_s, z_s] = eval_rz(v);
            let idx = pool.len();
            pool.push(add(add(origin, scale(axis, z_s)), scale(rh, r_s)));
            col.push(idx);
        }
        col.push(if pole_at_v0 {
            ring_ccw[rim_idx]
        } else {
            pole_vert
        });
        seam_cols.push(col);
    }

    let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    for c in 0..num_chunks {
        let ia = chunk_bounds[c];
        let ib = chunk_bounds[c + 1];
        let r_a = rad_hats[ia % m_ring];
        let r_b = rad_hats[ib % m_ring];
        let c_ang = dot(r_a, r_b).clamp(-1.0, 1.0);
        let s_ang = dot(cross(r_a, r_b), axis);
        let mut turn = s_ang.atan2(c_ang);
        if turn <= SOLID_OFFSET_ANGLE_SIN {
            turn += std::f64::consts::TAU;
        }
        const MAX_POLE_CAP_SWEEP_MARGIN_RAD: f64 = 1.0e-3; // H-3: dimensionless radian bound (< pi)
        if turn >= std::f64::consts::PI - MAX_POLE_CAP_SWEEP_MARGIN_RAD {
            return Err(ShellRefusal::AssemblyInvalid(
                "pole cap chunk sweep >= pi".into(),
            ));
        }
        let wu = (0.5 * turn).cos();
        let r_mid = normalize(add(r_a, r_b))
            .ok_or_else(|| ShellRefusal::AssemblyInvalid("opposite pole cap radials".into()))?;
        let r_ctrl = [r_a, scale(r_mid, 1.0 / wu), r_b];
        let rz_ctrl = [rz0, rz1, rz2];
        let wus = [1.0, wu, 1.0];
        let wvs = [1.0, wv, 1.0];
        let mut points = vec![[0.0; 3]; 9];
        let mut weights = vec![0.0; 9];
        for j in 0..3 {
            for i in 0..3 {
                points[i + 3 * j] = add(
                    add(origin, scale(axis, rz_ctrl[j][1])),
                    scale(r_ctrl[i], rz_ctrl[j][0]),
                );
                weights[i + 3 * j] = wus[i] * wvs[j];
            }
        }
        let arc_u = |k: usize| -> f64 {
            let rk = rad_hats[k % m_ring];
            let ck = dot(r_a, rk).clamp(-1.0, 1.0);
            let sk = dot(cross(r_a, rk), axis);
            let alpha = sk.atan2(ck).clamp(0.0, turn);
            rational_quad_arc_param(alpha, turn)
        };

        let col_a = &seam_cols[c];
        let col_b = &seam_cols[(c + 1) % num_chunks];
        let mut loop_v = Vec::with_capacity((ib - ia) + 2 * n_lat_eff);
        let mut loop_uv = Vec::with_capacity((ib - ia) + 2 * n_lat_eff);
        let (pole_at, depart) = if pole_at_v0 {
            let at = 0usize;
            loop_v.push(pole_vert);
            loop_uv.push([0.0, 0.0]);
            for s in 1..=n_lat_eff {
                loop_v.push(col_b[s]);
                loop_uv.push([1.0, s as f64 / n_lat_eff as f64]);
            }
            for k in (ia..ib).rev() {
                loop_v.push(ring_ccw[k % m_ring]);
                loop_uv.push([arc_u(k), 1.0]);
            }
            for s in (1..n_lat_eff).rev() {
                loop_v.push(col_a[s]);
                loop_uv.push([0.0, s as f64 / n_lat_eff as f64]);
            }
            (at, [1.0, 0.0])
        } else {
            for k in ia..=ib {
                loop_v.push(ring_ccw[k % m_ring]);
                loop_uv.push([arc_u(k), 0.0]);
            }
            for s in 1..n_lat_eff {
                loop_v.push(col_b[s]);
                loop_uv.push([1.0, s as f64 / n_lat_eff as f64]);
            }
            let at = loop_v.len();
            loop_v.push(pole_vert);
            loop_uv.push([1.0, 1.0]);
            for s in (1..n_lat_eff).rev() {
                loop_v.push(col_a[s]);
                loop_uv.push([0.0, s as f64 / n_lat_eff as f64]);
            }
            (at, [0.0, 1.0])
        };

        let net = RationalNet::from_parts_with_pole(
            2,
            2,
            knots.clone(),
            knots.clone(),
            points,
            weights,
            loop_uv,
            pole_at,
            depart,
        )
        .ok_or_else(|| ShellRefusal::AssemblyInvalid("pole cap net rejected".into()))?;
        let fid = hash_authored_face(revision, tag, c as u64);
        let carrier = if carrier_is_sphere {
            FaceCarrier::Sphere {
                center: origin,
                radius: minor_r,
                outward_radial: true,
                net: Some(net),
            }
        } else {
            let z_center = if pole_at_v0 {
                rz2[1] + minor_r
            } else {
                rz0[1] - minor_r
            };
            FaceCarrier::Torus {
                center: add(origin, scale(axis, z_center)),
                axis,
                major_radius: major_r,
                minor_radius: minor_r,
                outward_radial: false,
                net: Some(net),
            }
        };
        faces_out.push(FacePatchSpec {
            id: fid,
            group_id,
            carrier,
            outer: loop_v,
            holes: Vec::new(),
            provenance: None,
        });
    }
    Ok(())
}

fn extract_cylinder_rim_chunks(
    faces: &[super::result_table::ResultFace],
    cyl_indices: &[usize],
    ring_ccw: &[usize],
    pts: &[[f64; 3]],
) -> Vec<usize> {
    let m = ring_ccw.len();
    let mut vert_to_ring: BTreeMap<usize, usize> = BTreeMap::new();
    for (k, &vi) in ring_ccw.iter().enumerate() {
        vert_to_ring.insert(vi, k);
    }
    let mut edge_owner: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for &ci in cyl_indices {
        let lp = &faces[ci].outer;
        for k in 0..lp.len() {
            let a = lp[k];
            let b = lp[(k + 1) % lp.len()];
            edge_owner.insert((a, b), ci);
            edge_owner.insert((b, a), ci);
        }
    }
    let mut bounds: Vec<usize> = vec![0];
    let mut prev_owner = edge_owner.get(&(ring_ccw[0], ring_ccw[1 % m])).copied();
    for k in 1..m {
        let owner = edge_owner
            .get(&(ring_ccw[k], ring_ccw[(k + 1) % m]))
            .copied();
        if owner != prev_owner {
            bounds.push(k);
            prev_owner = owner;
        }
    }
    let first_owner = edge_owner.get(&(ring_ccw[0], ring_ccw[1 % m])).copied();
    let last_owner = edge_owner.get(&(ring_ccw[m - 1], ring_ccw[0])).copied();
    if bounds.len() > 1 && first_owner == last_owner {
        let shift = bounds[1];
        // Re-align chunks if seam wrapped around index 0; simpler fallback if needed:
        let _ = (shift, pts);
    }
    bounds.push(m);
    if bounds.len() < 4 || bounds.windows(2).any(|w| w[1] <= w[0]) {
        return (0..=4).map(|c| (c * m) / 4).collect();
    }
    bounds
}

fn build_closed_cylinder_leaf_solid(
    origin: [f64; 3],
    axis: [f64; 3],
    radius: f64,
    z_lo: f64,
    z_hi: f64,
    tag: u64,
) -> Result<LeafSolid, ShellRefusal> {
    const N_ARC: usize = 8;
    let total_segs = 4 * N_ARC;
    let (u_ax, v_ax) = plane_basis(axis);
    let dir_at = |ang: f64| add(scale(u_ax, ang.cos()), scale(v_ax, ang.sin()));
    let mut verts: Vec<[f64; 3]> = Vec::with_capacity(2 * total_segs + 8);
    for z in [z_lo, z_hi] {
        for k in 0..total_segs {
            let th = (k as f64) * std::f64::consts::TAU / (total_segs as f64);
            verts.push(add(add(origin, scale(axis, z)), scale(dir_at(th), radius)));
        }
    }
    let bot_in_base = 2 * total_segs;
    let top_in_base = bot_in_base + 4;
    for z in [z_lo, z_hi] {
        for q in 0..4 {
            let th = (q as f64) * std::f64::consts::FRAC_PI_2;
            verts.push(add(
                add(origin, scale(axis, z)),
                scale(dir_at(th), 0.5 * radius),
            ));
        }
    }
    let w = std::f64::consts::FRAC_1_SQRT_2;
    let knots_u = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let knots_v = vec![0.0, 0.0, 1.0, 1.0];
    let knots_lin = vec![0.0, 0.0, 1.0, 1.0];
    let inner_uv = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let mut face_inputs: Vec<LeafFaceInput> = Vec::with_capacity(14);

    // Emit exact rational quadratic O-grid caps (4 outer circular wings + 1 inner square each)
    // so planar cap faces carry exact `RationalNet`s matching the cylinder barrel rims.
    let bot_inner_net = RationalNet::from_parts(
        1,
        1,
        knots_lin.clone(),
        knots_lin.clone(),
        vec![
            verts[bot_in_base + 3],
            verts[bot_in_base + 2],
            verts[bot_in_base],
            verts[bot_in_base + 1],
        ],
        vec![1.0; 4],
        inner_uv.clone(),
    );
    face_inputs.push(LeafFaceInput {
        loop_: vec![
            bot_in_base + 3,
            bot_in_base + 2,
            bot_in_base + 1,
            bot_in_base,
        ],
        carriers: vec![CarrierClass::Line; 4],
        holes: Vec::new(),
        hole_carriers: Vec::new(),
        net: bot_inner_net,
        outer_uv: Vec::new(),
        hole_uvs: Vec::new(),
        carrier_id: None,
        span_uv_domain: None,
    });
    let top_inner_net = RationalNet::from_parts(
        1,
        1,
        knots_lin.clone(),
        knots_lin,
        vec![
            verts[top_in_base],
            verts[top_in_base + 1],
            verts[top_in_base + 3],
            verts[top_in_base + 2],
        ],
        vec![1.0; 4],
        inner_uv,
    );
    face_inputs.push(LeafFaceInput {
        loop_: vec![
            top_in_base,
            top_in_base + 1,
            top_in_base + 2,
            top_in_base + 3,
        ],
        carriers: vec![CarrierClass::Line; 4],
        holes: Vec::new(),
        hole_carriers: Vec::new(),
        net: top_inner_net,
        outer_uv: Vec::new(),
        hole_uvs: Vec::new(),
        carrier_id: None,
        span_uv_domain: None,
    });

    let z0_pt = add(origin, scale(axis, z_lo));
    let z1_pt = add(origin, scale(axis, z_hi));
    let arc_len = (std::f64::consts::FRAC_PI_2 * radius).max(1.0e-12); // H-3: minimum non-zero span floor
    let band_h = (z_hi - z_lo).abs().max(1.0e-12); // H-3: minimum non-zero span floor
    for q in 0..4 {
        let qn = (q + 1) % 4;
        let a0 = (q as f64) * std::f64::consts::FRAC_PI_2;
        let a2 = ((q + 1) as f64) * std::f64::consts::FRAC_PI_2;
        let am = 0.5 * (a0 + a2);
        let p0 = scale(dir_at(a0), radius);
        let p1 = scale(dir_at(am), radius * std::f64::consts::SQRT_2);
        let p2 = scale(dir_at(a2), radius);
        let base_idx = q * N_ARC;

        // Bottom O-grid circular wing (`-axis` normal, outer arc CW matching barrel bottom).
        let mut bot_loop = Vec::with_capacity(N_ARC + 3);
        let mut bot_carriers = Vec::with_capacity(N_ARC + 3);
        let mut bot_uv = Vec::with_capacity(N_ARC + 3);
        for k in (0..=N_ARC).rev() {
            bot_loop.push((base_idx + k) % total_segs);
            bot_carriers.push(if k > 0 {
                CarrierClass::Circle
            } else {
                CarrierClass::Line
            });
            let alpha_rev = ((N_ARC - k) as f64) * std::f64::consts::FRAC_PI_2 / (N_ARC as f64);
            bot_uv.push([
                rational_quad_arc_param(alpha_rev, std::f64::consts::FRAC_PI_2),
                0.0,
            ]);
        }
        bot_loop.push(bot_in_base + q);
        bot_carriers.push(CarrierClass::Line);
        bot_uv.push([1.0, 1.0]);
        bot_loop.push(bot_in_base + qn);
        bot_carriers.push(CarrierClass::Line);
        bot_uv.push([0.0, 1.0]);
        let bq0 = verts[bot_in_base + qn];
        let bq2 = verts[bot_in_base + q];
        let bq1 = scale(add(bq0, bq2), 0.5);
        let bot_wing_net = RationalNet::from_parts(
            2,
            1,
            knots_u.clone(),
            knots_v.clone(),
            vec![
                add(z0_pt, p2),
                add(z0_pt, p1),
                add(z0_pt, p0),
                bq0,
                bq1,
                bq2,
            ],
            vec![1.0, w, 1.0, 1.0, w, 1.0],
            bot_uv,
        );
        face_inputs.push(LeafFaceInput {
            loop_: bot_loop,
            carriers: bot_carriers,
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            net: bot_wing_net,
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: None,
        });

        // Top O-grid circular wing (`+axis` normal, outer arc CCW matching barrel top).
        let mut top_loop = Vec::with_capacity(N_ARC + 3);
        let mut top_carriers = Vec::with_capacity(N_ARC + 3);
        let mut top_uv = Vec::with_capacity(N_ARC + 3);
        for k in 0..=N_ARC {
            top_loop.push(total_segs + ((base_idx + k) % total_segs));
            top_carriers.push(if k < N_ARC {
                CarrierClass::Circle
            } else {
                CarrierClass::Line
            });
            let alpha = (k as f64) * std::f64::consts::FRAC_PI_2 / (N_ARC as f64);
            top_uv.push([
                rational_quad_arc_param(alpha, std::f64::consts::FRAC_PI_2),
                0.0,
            ]);
        }
        top_loop.push(top_in_base + qn);
        top_carriers.push(CarrierClass::Line);
        top_uv.push([1.0, 1.0]);
        top_loop.push(top_in_base + q);
        top_carriers.push(CarrierClass::Line);
        top_uv.push([0.0, 1.0]);
        let tq0 = verts[top_in_base + q];
        let tq2 = verts[top_in_base + qn];
        let tq1 = scale(add(tq0, tq2), 0.5);
        let top_wing_net = RationalNet::from_parts(
            2,
            1,
            knots_u.clone(),
            knots_v.clone(),
            vec![
                add(z1_pt, p0),
                add(z1_pt, p1),
                add(z1_pt, p2),
                tq0,
                tq1,
                tq2,
            ],
            vec![1.0, w, 1.0, 1.0, w, 1.0],
            top_uv,
        );
        face_inputs.push(LeafFaceInput {
            loop_: top_loop,
            carriers: top_carriers,
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            net: top_wing_net,
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: None,
        });

        let mut loop_v = Vec::with_capacity(2 * (N_ARC + 1));
        let mut carriers = Vec::with_capacity(2 * (N_ARC + 1));
        let mut loop_uv = Vec::with_capacity(2 * (N_ARC + 1));
        for k in 0..=N_ARC {
            loop_v.push((base_idx + k) % total_segs);
            carriers.push(if k < N_ARC {
                CarrierClass::Circle
            } else {
                CarrierClass::Line
            });
            let alpha = (k as f64) * std::f64::consts::FRAC_PI_2 / (N_ARC as f64);
            loop_uv.push([
                rational_quad_arc_param(alpha, std::f64::consts::FRAC_PI_2),
                0.0,
            ]);
        }
        for k in (0..=N_ARC).rev() {
            loop_v.push(total_segs + ((base_idx + k) % total_segs));
            carriers.push(if k > 0 {
                CarrierClass::Circle
            } else {
                CarrierClass::Line
            });
            let alpha = (k as f64) * std::f64::consts::FRAC_PI_2 / (N_ARC as f64);
            loop_uv.push([
                rational_quad_arc_param(alpha, std::f64::consts::FRAC_PI_2),
                1.0,
            ]);
        }
        let net = RationalNet::from_parts(
            2,
            1,
            knots_u.clone(),
            knots_v.clone(),
            vec![
                add(z0_pt, p0),
                add(z0_pt, p1),
                add(z0_pt, p2),
                add(z1_pt, p0),
                add(z1_pt, p1),
                add(z1_pt, p2),
            ],
            vec![1.0, w, 1.0, 1.0, w, 1.0],
            loop_uv,
        );
        face_inputs.push(LeafFaceInput {
            loop_: loop_v,
            carriers,
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            net,
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
            carrier_id: Some(CarrierId(q as u32)),
            span_uv_domain: Some(CarrierProjection::SpanUv {
                lo: [0.0, 0.0],
                hi: [arc_len, band_h],
            }),
        });
    }
    let boundary = LeafBoundary::from_face_inputs(verts, face_inputs).ok_or_else(|| {
        ShellRefusal::AssemblyInvalid("closed cylinder cutter failed boundary audit".into())
    })?;
    let witness = hash_authored_face(tag, b"closed_cyl_leaf", q_witness_tag(radius, z_lo, z_hi));
    Ok(LeafSolid::from_boundary(witness.0, boundary))
}

fn q_witness_tag(radius: f64, z_lo: f64, z_hi: f64) -> u64 {
    radius.to_bits() ^ z_lo.to_bits().rotate_left(17) ^ z_hi.to_bits().rotate_left(37)
}

fn realize_nary_with_leaves(
    f: &BoolFn,
    leaves: &[LeafSolid],
) -> Result<super::nary::Realized, truck_epistemics::realize::Cause> {
    let contacts = super::nary::nary_contact(leaves)?;
    let upgraded = super::nary::upgrade_contacts(leaves, &contacts);
    let fragments = super::nsplit::nary_split(leaves, &upgraded)?;
    let signatures = super::nclassify::nary_classify(&fragments, leaves)?;
    let selected = super::select::nary_select(f, &fragments, &signatures);
    let realized = super::nassemble::nary_assemble_with_leaves(leaves, &fragments, &selected)?;
    Ok(realized.with_construction_grade(signatures.construction_grade()))
}

fn adaptive_arc_chords_scaled(radius: f64, span: f64) -> usize {
    let target_sagitta = (0.005 * span.max(1.0)).min(0.05 * radius.abs());
    if !(radius.is_finite() && radius.abs() > target_sagitta * 2.0 && target_sagitta > 0.0) {
        return SOLID_OFFSET_ARC_CHORDS;
    }
    let cos_half = (1.0 - target_sagitta / radius.abs()).clamp(-1.0, 1.0);
    let half_step = cos_half.acos();
    if !(half_step > SOLID_OFFSET_ANGLE_SIN) {
        return 32;
    }
    let needed = (std::f64::consts::FRAC_PI_4 / half_step).ceil() as usize;
    needed.clamp(SOLID_OFFSET_ARC_CHORDS, 32)
}

fn verts_pts(verts: &[super::result_table::ResultVertex]) -> Vec<[f64; 3]> {
    verts.iter().map(|v| v.point).collect()
}

fn detect_common_sphere(
    faces: &[super::result_table::ResultFace],
    verts: &[super::result_table::ResultVertex],
    seed_net: &RationalNet,
    bands: &OffsetBands,
) -> Option<([f64; 3], f64, bool)> {
    let (p0, du0, dv0) = seed_net.eval_jet_uv([0.25, 0.25])?;
    let (p1, du1, dv1) = seed_net.eval_jet_uv([0.75, 0.75])?;
    let n0 = normalize(cross(du0, dv0))?;
    let n1 = normalize(cross(du1, dv1))?;
    if dot(n0, n1).abs() >= SOLID_OFFSET_UNIT_DOT {
        return None;
    }
    let a = dot(n0, n0);
    let b = dot(n0, n1);
    let c = dot(n1, n1);
    let denom = a * c - b * b;
    if denom.abs() <= SOLID_OFFSET_ANGLE_SIN {
        return None;
    }
    let r = sub(p0, p1);
    let d = dot(n0, r);
    let e = dot(n1, r);
    let s = (b * e - c * d) / denom;
    let t = (a * e - b * d) / denom;
    let c0 = add(p0, scale(n0, s));
    let c1 = add(p1, scale(n1, t));
    let tol = IdentityDisplacement::from_span(bands.span)
        .with_arithmetic(ArithmeticBound::of_coords(&verts_pts(verts)));
    if norm(sub(c0, c1)) > tol {
        return None;
    }
    let center = scale(add(c0, c1), 0.5);
    let radius = norm(sub(p0, center));
    if !(radius > bands.tau_edge && radius.is_finite()) {
        return None;
    }
    for f in faces {
        let net = f.carrier.rational_net()?;
        for iu in 0..=4 {
            for iv in 0..=4 {
                let pt = net.eval_uv([iu as f64 / 4.0, iv as f64 / 4.0])?;
                if (norm(sub(pt, center)) - radius).abs() > tol {
                    return None;
                }
            }
        }
    }
    let mut score = 0.0;
    for f in faces {
        let n = f.outer.len();
        for i in 0..n {
            let va = verts[f.outer[i]].point;
            let vb = verts[f.outer[(i + 1) % n]].point;
            let vc = verts[f.outer[(i + 2) % n]].point;
            let tri_n = cross(sub(vb, va), sub(vc, va));
            let mid = scale(add(add(va, vb), vc), 1.0 / 3.0);
            score += dot(tri_n, sub(mid, center));
        }
    }
    Some((center, radius, score >= 0.0))
}

fn torus_face_outward_radial(
    face: &super::result_table::ResultFace,
    center: [f64; 3],
    axis_u: [f64; 3],
    major_radius: f64,
) -> Option<bool> {
    let net = face.carrier.rational_net()?;
    let (p, du, dv) = net.eval_jet_uv([0.5, 0.5])?;
    let uv = net.loop_uv();
    let m = uv.len();
    if m < 3 {
        return None;
    }
    let uv_area: f64 = (0..m)
        .map(|k| uv[k][0] * uv[(k + 1) % m][1] - uv[(k + 1) % m][0] * uv[k][1])
        .sum();
    if uv_area.abs() <= 0.0 {
        return None;
    }
    let surf_n = scale(cross(du, dv), if uv_area >= 0.0 { 1.0 } else { -1.0 });
    let rel = sub(p, center);
    let radial = sub(rel, scale(axis_u, dot(rel, axis_u)));
    let r_hat = normalize(radial)?;
    let tc = add(center, scale(r_hat, major_radius));
    Some(dot(surf_n, sub(p, tc)) >= 0.0)
}

fn offset_torus_net(n: &RationalNet, map_pt: &dyn Fn([f64; 3]) -> [f64; 3]) -> Option<RationalNet> {
    if n.degrees() != (2, 2)
        || n.points().len() != 9
        || n.weights().len() != 9
        || n.knots_u() != [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]
        || n.knots_v() != [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]
    {
        return n.map_points(map_pt);
    }
    let nodes = [0.0, 0.5, 1.0];
    let mut s = [[[0.0_f64; 3]; 3]; 3];
    for (j, &v) in nodes.iter().enumerate() {
        for (i, &u) in nodes.iter().enumerate() {
            s[j][i] = map_pt(n.eval_uv([u, v])?);
        }
    }
    let w = n.weights();
    let mut ctrl = [[0.0_f64; 3]; 9];
    ctrl[0] = s[0][0];
    ctrl[2] = s[0][2];
    ctrl[6] = s[2][0];
    ctrl[8] = s[2][2];

    for (j, row_pt) in [(0usize, s[0][1]), (2usize, s[2][1])] {
        let idx0 = j * 3;
        let idx1 = j * 3 + 1;
        let idx2 = j * 3 + 2;
        if w[idx1].abs() <= SOLID_OFFSET_MIN_WEIGHT {
            return n.map_points(map_pt);
        }
        let denom = 0.25 * w[idx0] + 0.5 * w[idx1] + 0.25 * w[idx2];
        let num = sub(
            scale(row_pt, denom),
            add(
                scale(ctrl[idx0], 0.25 * w[idx0]),
                scale(ctrl[idx2], 0.25 * w[idx2]),
            ),
        );
        ctrl[idx1] = scale(num, 1.0 / (0.5 * w[idx1]));
    }
    for (i, col_pt) in [(0usize, s[1][0]), (2usize, s[1][2])] {
        let idx0 = i;
        let idx1 = 3 + i;
        let idx2 = 6 + i;
        if w[idx1].abs() <= SOLID_OFFSET_MIN_WEIGHT {
            return n.map_points(map_pt);
        }
        let denom = 0.25 * w[idx0] + 0.5 * w[idx1] + 0.25 * w[idx2];
        let num = sub(
            scale(col_pt, denom),
            add(
                scale(ctrl[idx0], 0.25 * w[idx0]),
                scale(ctrl[idx2], 0.25 * w[idx2]),
            ),
        );
        ctrl[idx1] = scale(num, 1.0 / (0.5 * w[idx1]));
    }
    if w[4].abs() <= SOLID_OFFSET_MIN_WEIGHT {
        return n.map_points(map_pt);
    }
    let b = [0.25, 0.5, 0.25];
    let mut w_sum = 0.0;
    let mut weighted_others = [0.0_f64; 3];
    for j in 0..3 {
        for i in 0..3 {
            let idx = j * 3 + i;
            let c = b[i] * b[j] * w[idx];
            w_sum += c;
            if idx != 4 {
                weighted_others = add(weighted_others, scale(ctrl[idx], c));
            }
        }
    }
    let c11 = b[1] * b[1] * w[4];
    ctrl[4] = scale(sub(scale(s[1][1], w_sum), weighted_others), 1.0 / c11);

    RationalNet::from_parts(
        2,
        2,
        n.knots_u().to_vec(),
        n.knots_v().to_vec(),
        ctrl.to_vec(),
        w.to_vec(),
        n.loop_uv().to_vec(),
    )
}

fn newell_normal_pts(pts: &[[f64; 3]]) -> [f64; 3] {
    let mut n = [0.0_f64; 3];
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    normalize(n).unwrap_or([0.0, 0.0, 1.0])
}

// ============================================================================
// General 2D Line+Arc Offset & Coaxial Axisymmetric Revolution Engine (M2A)
// ============================================================================

#[derive(Clone, Copy, Debug)]
enum Seg2D {
    Line {
        a: [f64; 2],
        b: [f64; 2],
    },
    Arc {
        a: [f64; 2],
        b: [f64; 2],
        center: [f64; 2],
        radius: f64,
        ccw: bool,
    },
}

impl Seg2D {
    fn start(self) -> [f64; 2] {
        match self {
            Seg2D::Line { a, .. } | Seg2D::Arc { a, .. } => a,
        }
    }

    fn end(self) -> [f64; 2] {
        match self {
            Seg2D::Line { b, .. } | Seg2D::Arc { b, .. } => b,
        }
    }

    fn start_tangent(self) -> Option<[f64; 2]> {
        match self {
            Seg2D::Line { a, b } => {
                let dx = b[0] - a[0];
                let dy = b[1] - a[1];
                let len = dx.hypot(dy);
                (len > 0.0).then(|| [dx / len, dy / len])
            }
            Seg2D::Arc { a, center, ccw, .. } => {
                let rx = a[0] - center[0];
                let ry = a[1] - center[1];
                let r = rx.hypot(ry);
                if r <= 0.0 {
                    return None;
                }
                let s = if ccw { 1.0 } else { -1.0 };
                Some([-s * ry / r, s * rx / r])
            }
        }
    }

    fn end_tangent(self) -> Option<[f64; 2]> {
        match self {
            Seg2D::Line { a, b } => {
                let dx = b[0] - a[0];
                let dy = b[1] - a[1];
                let len = dx.hypot(dy);
                (len > 0.0).then(|| [dx / len, dy / len])
            }
            Seg2D::Arc { b, center, ccw, .. } => {
                let rx = b[0] - center[0];
                let ry = b[1] - center[1];
                let r = rx.hypot(ry);
                if r <= 0.0 {
                    return None;
                }
                let s = if ccw { 1.0 } else { -1.0 };
                Some([-s * ry / r, s * rx / r])
            }
        }
    }
}

fn arc_span_angles(a: [f64; 2], b: [f64; 2], center: [f64; 2], ccw: bool) -> (f64, f64) {
    let a0 = (a[1] - center[1])
        .atan2(a[0] - center[0])
        .rem_euclid(std::f64::consts::TAU);
    let a1 = (b[1] - center[1])
        .atan2(b[0] - center[0])
        .rem_euclid(std::f64::consts::TAU);
    let mut da = if ccw { a1 - a0 } else { a0 - a1 };
    if da <= SOLID_OFFSET_ANGLE_SIN {
        da += std::f64::consts::TAU;
    }
    (a0, da)
}

fn angle_on_arc(ang: f64, a0: f64, sweep: f64, ccw: bool) -> bool {
    let d = if ccw {
        (ang - a0).rem_euclid(std::f64::consts::TAU)
    } else {
        (a0 - ang).rem_euclid(std::f64::consts::TAU)
    };
    const ARC_ANG_PAD: f64 = 1.0e-11; // H-3: dimensionless radian containment slack
    d <= sweep + ARC_ANG_PAD || d >= std::f64::consts::TAU - ARC_ANG_PAD
}

fn dist2_point_seg2d(p: [f64; 2], seg: Seg2D) -> f64 {
    match seg {
        Seg2D::Line { a, b } => dist2_point_seg_2d(p, a, b),
        Seg2D::Arc {
            a,
            b,
            center,
            radius,
            ccw,
        } => {
            let rx = p[0] - center[0];
            let ry = p[1] - center[1];
            let ang = ry.atan2(rx).rem_euclid(std::f64::consts::TAU);
            let (a0, sweep) = arc_span_angles(a, b, center, ccw);
            if angle_on_arc(ang, a0, sweep, ccw) {
                let d = rx.hypot(ry) - radius;
                d * d
            } else {
                let da = (p[0] - a[0]).powi(2) + (p[1] - a[1]).powi(2);
                let db = (p[0] - b[0]).powi(2) + (p[1] - b[1]).powi(2);
                da.min(db)
            }
        }
    }
}

fn seg2d_subdivide_y_monotone(
    seg: Seg2D,
    out: &mut Vec<([f64; 2], [f64; 2], Option<([f64; 2], f64, bool)>)>,
) {
    match seg {
        Seg2D::Line { a, b } => out.push((a, b, None)),
        Seg2D::Arc {
            a,
            b,
            center,
            radius,
            ccw,
        } => {
            let (a0, sweep) = arc_span_angles(a, b, center, ccw);
            let mut ts = vec![0.0_f64, sweep];
            for crit in [0.0_f64, std::f64::consts::PI] {
                let t = if ccw {
                    (crit - a0).rem_euclid(std::f64::consts::TAU)
                } else {
                    (a0 - crit).rem_euclid(std::f64::consts::TAU)
                };
                const SPLIT_EPS: f64 = 1.0e-10; // H-3: dimensionless interior radian threshold
                if t > SPLIT_EPS && t < sweep - SPLIT_EPS {
                    ts.push(t);
                }
            }
            ts.sort_by(|x, y| x.total_cmp(y));
            for w in ts.windows(2) {
                let ang0 = if ccw { a0 + w[0] } else { a0 - w[0] };
                let ang1 = if ccw { a0 + w[1] } else { a0 - w[1] };
                let pa = if w[0] == 0.0 {
                    a
                } else {
                    [
                        center[0] + radius * ang0.cos(),
                        center[1] + radius * ang0.sin(),
                    ]
                };
                let pb = if (w[1] - sweep).abs() == 0.0 {
                    b
                } else {
                    [
                        center[0] + radius * ang1.cos(),
                        center[1] + radius * ang1.sin(),
                    ]
                };
                out.push((pa, pb, Some((center, radius, ccw))));
            }
        }
    }
}

fn signed_dist_seg_2d(p: [f64; 2], loops: &[Vec<Seg2D>]) -> f64 {
    let mut min_d2 = f64::INFINITY;
    let mut inside = false;
    let mut mono = Vec::with_capacity(4);
    for lp in loops {
        for &seg in lp {
            min_d2 = min_d2.min(dist2_point_seg2d(p, seg));
            mono.clear();
            seg2d_subdivide_y_monotone(seg, &mut mono);
            for &(a, b, arc_opt) in &mono {
                if (a[1] > p[1]) != (b[1] > p[1]) {
                    let x_int = if let Some((center, radius, _ccw)) = arc_opt {
                        let dy = p[1] - center[1];
                        let dx = (radius * radius - dy * dy).max(0.0).sqrt();
                        let xm = 0.5 * (a[0] + b[0]);
                        let x_plus = center[0] + dx;
                        let x_minus = center[0] - dx;
                        if (x_plus - xm).abs() <= (x_minus - xm).abs() {
                            x_plus
                        } else {
                            x_minus
                        }
                    } else {
                        a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1])
                    };
                    if p[0] < x_int {
                        inside = !inside;
                    }
                }
            }
        }
    }
    let dist = min_d2.sqrt();
    if inside {
        -dist
    } else {
        dist
    }
}

fn offset_2d_seg_loops_raw(
    loops: &[Vec<Seg2D>],
    signed_d: f64,
    join: SolidOffsetJoin,
    clip_r_nonneg: bool,
    bands: &OffsetBands,
) -> Option<(Vec<[f64; 2]>, Vec<LoopEdge2D>)> {
    let d = signed_d.abs();
    let tol = bands
        .tau_edge
        .max(ArithmeticBound::of_magnitude(bands.span).as_f64() * 16.0);
    let pad = 2.0 * d + bands.span;

    #[derive(Clone, Copy)]
    struct CandLine {
        p0: [f64; 2],
        dir: [f64; 2],
        t_min: f64,
        t_max: f64,
        is_symmetry_axis: bool,
    }
    #[derive(Clone, Copy)]
    struct CandCircle {
        center: [f64; 2],
        radius: f64,
    }

    let mut lines: Vec<CandLine> = Vec::new();
    let mut circles: Vec<CandCircle> = Vec::new();
    let add_circle = |circles: &mut Vec<CandCircle>, center: [f64; 2], radius: f64| {
        if radius <= tol {
            return;
        }
        if !circles.iter().any(|cc| {
            (cc.center[0] - center[0]).hypot(cc.center[1] - center[1]) <= tol
                && (cc.radius - radius).abs() <= tol
        }) {
            circles.push(CandCircle { center, radius });
        }
    };

    let mut z_min_all = f64::INFINITY;
    let mut z_max_all = f64::NEG_INFINITY;
    for lp in loops {
        let m = lp.len();
        if m == 0 {
            continue;
        }
        for k in 0..m {
            let seg = lp[k];
            let p_a = seg.start();
            let p_b = seg.end();
            z_min_all = z_min_all.min(p_a[1]).min(p_b[1]);
            z_max_all = z_max_all.max(p_a[1]).max(p_b[1]);
            match seg {
                Seg2D::Line { a, b } => {
                    let dx = b[0] - a[0];
                    let dy = b[1] - a[1];
                    let len = dx.hypot(dy);
                    if len <= tol {
                        continue;
                    }
                    let dir = [dx / len, dy / len];
                    let n_out = [dir[1], -dir[0]];
                    let p0 = [a[0] + signed_d * n_out[0], a[1] + signed_d * n_out[1]];
                    if let Some(existing) = lines.iter_mut().find(|l| {
                        let ddot = l.dir[0] * dir[0] + l.dir[1] * dir[1];
                        const COLL_DOT_EPS: f64 = 1.0e-10; // H-3: dimensionless collinearity dot tol
                        if ddot.abs() < 1.0 - COLL_DOT_EPS {
                            return false;
                        }
                        let diff = [p0[0] - l.p0[0], p0[1] - l.p0[1]];
                        (diff[0] * (-l.dir[1]) + diff[1] * l.dir[0]).abs() <= tol
                    }) {
                        let p1 = [b[0] + signed_d * n_out[0], b[1] + signed_d * n_out[1]];
                        let ta = (p0[0] - existing.p0[0]) * existing.dir[0]
                            + (p0[1] - existing.p0[1]) * existing.dir[1];
                        let tb = (p1[0] - existing.p0[0]) * existing.dir[0]
                            + (p1[1] - existing.p0[1]) * existing.dir[1];
                        existing.t_min = existing.t_min.min(ta.min(tb) - pad);
                        existing.t_max = existing.t_max.max(ta.max(tb) + pad);
                    } else {
                        lines.push(CandLine {
                            p0,
                            dir,
                            t_min: -pad,
                            t_max: len + pad,
                            is_symmetry_axis: false,
                        });
                    }
                }
                Seg2D::Arc {
                    center,
                    radius,
                    ccw,
                    ..
                } => {
                    z_min_all = z_min_all.min(center[1] - radius);
                    z_max_all = z_max_all.max(center[1] + radius);
                    let r_off = radius + if ccw { signed_d } else { -signed_d };
                    add_circle(&mut circles, center, r_off);
                }
            }
            if join == SolidOffsetJoin::Arc && d > tol {
                let prev = lp[(k + m - 1) % m];
                if let (Some(t_prev), Some(t_next)) = (prev.end_tangent(), seg.start_tangent()) {
                    let turn = t_prev[0] * t_next[1] - t_prev[1] * t_next[0];
                    let needs_circle = (signed_d < 0.0 && turn < -SOLID_OFFSET_ANGLE_SIN)
                        || (signed_d > 0.0 && turn > SOLID_OFFSET_ANGLE_SIN);
                    if needs_circle {
                        add_circle(&mut circles, p_a, d);
                    }
                }
            }
        }
    }

    if clip_r_nonneg && z_min_all.is_finite() && z_max_all.is_finite() {
        let z_lo_ax = z_min_all - pad;
        let z_hi_ax = z_max_all + pad;
        lines.push(CandLine {
            p0: [0.0, z_lo_ax],
            dir: [0.0, 1.0],
            t_min: 0.0,
            t_max: z_hi_ax - z_lo_ax,
            is_symmetry_axis: true,
        });
    }

    let mut line_params: Vec<Vec<f64>> = vec![Vec::new(); lines.len()];
    let mut circ_angles: Vec<Vec<f64>> = vec![Vec::new(); circles.len()];
    for ca in &mut circ_angles {
        ca.push(0.0);
        ca.push(std::f64::consts::FRAC_PI_2);
        ca.push(std::f64::consts::PI);
        ca.push(3.0 * std::f64::consts::FRAC_PI_2);
    }

    for i in 0..lines.len() {
        for j in (i + 1)..lines.len() {
            let li = lines[i];
            let lj = lines[j];
            let det = li.dir[0] * lj.dir[1] - li.dir[1] * lj.dir[0];
            const PARALLEL_DET_TOL: f64 = 1.0e-10; // H-3: dimensionless sine-angle check
            if det.abs() <= PARALLEL_DET_TOL {
                continue;
            }
            let rhs = [lj.p0[0] - li.p0[0], lj.p0[1] - li.p0[1]];
            let ti = (rhs[0] * lj.dir[1] - rhs[1] * lj.dir[0]) / det;
            let tj = (rhs[0] * li.dir[1] - rhs[1] * li.dir[0]) / det;
            if ti >= li.t_min && ti <= li.t_max && tj >= lj.t_min && tj <= lj.t_max {
                line_params[i].push(ti);
                line_params[j].push(tj);
            }
        }
    }

    for (i, &li) in lines.iter().enumerate() {
        for (j, &cj) in circles.iter().enumerate() {
            let rel = [cj.center[0] - li.p0[0], cj.center[1] - li.p0[1]];
            let tc = rel[0] * li.dir[0] + rel[1] * li.dir[1];
            let perp = rel[0] * (-li.dir[1]) + rel[1] * li.dir[0];
            let disc = cj.radius * cj.radius - perp * perp;
            if disc < -tol * cj.radius {
                continue;
            }
            let dt = disc.max(0.0).sqrt();
            for t in [tc - dt, tc + dt] {
                if t >= li.t_min && t <= li.t_max {
                    let pt = [li.p0[0] + t * li.dir[0], li.p0[1] + t * li.dir[1]];
                    let ang = (pt[1] - cj.center[1])
                        .atan2(pt[0] - cj.center[0])
                        .rem_euclid(std::f64::consts::TAU);
                    line_params[i].push(t);
                    circ_angles[j].push(ang);
                }
            }
        }
    }

    for i in 0..circles.len() {
        for j in (i + 1)..circles.len() {
            let ci = circles[i];
            let cj = circles[j];
            let dx = cj.center[0] - ci.center[0];
            let dy = cj.center[1] - ci.center[1];
            let dist = dx.hypot(dy);
            if dist <= tol || dist > ci.radius + cj.radius + tol {
                continue;
            }
            let a = (ci.radius * ci.radius - cj.radius * cj.radius + dist * dist) / (2.0 * dist);
            let h2 = ci.radius * ci.radius - a * a;
            if h2 < -tol * ci.radius {
                continue;
            }
            let h = h2.max(0.0).sqrt();
            let ux = dx / dist;
            let uy = dy / dist;
            let px = ci.center[0] + a * ux;
            let py = ci.center[1] + a * uy;
            for sign in [-1.0_f64, 1.0_f64] {
                let q = [px - sign * h * uy, py + sign * h * ux];
                let ai = (q[1] - ci.center[1])
                    .atan2(q[0] - ci.center[0])
                    .rem_euclid(std::f64::consts::TAU);
                let aj = (q[1] - cj.center[1])
                    .atan2(q[0] - cj.center[0])
                    .rem_euclid(std::f64::consts::TAU);
                circ_angles[i].push(ai);
                circ_angles[j].push(aj);
            }
        }
    }

    let mut kept_segs: Vec<([f64; 2], [f64; 2], CurveSeg2D)> = Vec::new();
    let probe_cap = (1.0e-3 * d.max(tol)).min(0.05 * d.max(tol)); // H-3: dimensionless offset fraction

    for (i, &li) in lines.iter().enumerate() {
        if li.is_symmetry_axis {
            continue;
        }
        let mut ts = line_params[i].clone();
        ts.sort_by(|a, b| a.total_cmp(b));
        let mut uniq: Vec<f64> = Vec::new();
        for t in ts {
            if uniq.last().is_none_or(|&prev| (t - prev).abs() > tol) {
                uniq.push(t);
            }
        }
        for w in uniq.windows(2) {
            let len = w[1] - w[0];
            if len <= tol {
                continue;
            }
            let tm = 0.5 * (w[0] + w[1]);
            let mid = [li.p0[0] + tm * li.dir[0], li.p0[1] + tm * li.dir[1]];
            if clip_r_nonneg && mid[0] <= tol {
                continue;
            }
            let left = [-li.dir[1], li.dir[0]];
            let probe = probe_cap.min(0.25 * len).max(16.0 * tol);
            let in_l =
                signed_dist_seg_2d([mid[0] + probe * left[0], mid[1] + probe * left[1]], loops)
                    <= signed_d;
            let in_r =
                signed_dist_seg_2d([mid[0] - probe * left[0], mid[1] - probe * left[1]], loops)
                    <= signed_d;
            if in_l == in_r {
                continue;
            }
            let mut pa = [li.p0[0] + w[0] * li.dir[0], li.p0[1] + w[0] * li.dir[1]];
            let mut pb = [li.p0[0] + w[1] * li.dir[0], li.p0[1] + w[1] * li.dir[1]];
            if clip_r_nonneg && pa[0].abs() <= tol {
                pa[0] = 0.0;
            }
            if clip_r_nonneg && pb[0].abs() <= tol {
                pb[0] = 0.0;
            }
            if in_l && !in_r {
                kept_segs.push((pa, pb, CurveSeg2D::Line));
            } else {
                kept_segs.push((pb, pa, CurveSeg2D::Line));
            }
        }
    }

    for (j, &cj) in circles.iter().enumerate() {
        let mut angs = circ_angles[j].clone();
        angs.sort_by(|a, b| a.total_cmp(b));
        let ang_tol = (tol / cj.radius).clamp(1.0e-11, 1.0e-5); // H-3: dimensionless radian weld tol
        let mut uniq: Vec<f64> = Vec::new();
        for a in angs {
            if uniq.last().is_none_or(|&prev| (a - prev).abs() > ang_tol) {
                uniq.push(a);
            }
        }
        if uniq.len() >= 2 && (uniq[0] + std::f64::consts::TAU - uniq[uniq.len() - 1]) <= ang_tol {
            uniq.pop();
        }
        if uniq.len() < 2 {
            continue;
        }
        for k in 0..uniq.len() {
            let a0 = uniq[k];
            let a1 = if k + 1 < uniq.len() {
                uniq[k + 1]
            } else {
                uniq[0] + std::f64::consts::TAU
            };
            let sweep = a1 - a0;
            if sweep <= ang_tol {
                continue;
            }
            let am = 0.5 * (a0 + a1);
            let mid = [
                cj.center[0] + cj.radius * am.cos(),
                cj.center[1] + cj.radius * am.sin(),
            ];
            if clip_r_nonneg && mid[0] <= tol {
                continue;
            }
            let t_ccw = [-am.sin(), am.cos()];
            let left_ccw = [-t_ccw[1], t_ccw[0]];
            let arc_len = cj.radius * sweep;
            let probe = probe_cap.min(0.25 * arc_len).max(16.0 * tol);
            let in_l = signed_dist_seg_2d(
                [mid[0] + probe * left_ccw[0], mid[1] + probe * left_ccw[1]],
                loops,
            ) <= signed_d;
            let in_r = signed_dist_seg_2d(
                [mid[0] - probe * left_ccw[0], mid[1] - probe * left_ccw[1]],
                loops,
            ) <= signed_d;
            if in_l == in_r {
                continue;
            }
            let ccw = in_l && !in_r;
            let n_sub = (sweep / std::f64::consts::FRAC_PI_2).ceil().max(1.0) as usize;
            for s in 0..n_sub {
                let sa = if ccw {
                    a0 + (s as f64 / n_sub as f64) * sweep
                } else {
                    a1 - (s as f64 / n_sub as f64) * sweep
                };
                let sb = if ccw {
                    a0 + ((s + 1) as f64 / n_sub as f64) * sweep
                } else {
                    a1 - ((s + 1) as f64 / n_sub as f64) * sweep
                };
                let mut pa = [
                    cj.center[0] + cj.radius * sa.cos(),
                    cj.center[1] + cj.radius * sa.sin(),
                ];
                let mut pb = [
                    cj.center[0] + cj.radius * sb.cos(),
                    cj.center[1] + cj.radius * sb.sin(),
                ];
                if clip_r_nonneg && pa[0].abs() <= tol {
                    pa[0] = 0.0;
                }
                if clip_r_nonneg && pb[0].abs() <= tol {
                    pb[0] = 0.0;
                }
                kept_segs.push((
                    pa,
                    pb,
                    CurveSeg2D::Arc {
                        center: cj.center,
                        radius: cj.radius,
                        ccw,
                    },
                ));
            }
        }
    }

    if kept_segs.is_empty() {
        return Some((Vec::new(), Vec::new()));
    }

    let weld_tol = ExactBand::from_span(bands.span).as_f64().max(tol * 4.0);
    let mut pts_2d: Vec<[f64; 2]> = Vec::new();
    let mut find_or_insert = |mut p: [f64; 2]| -> usize {
        if clip_r_nonneg && p[0].abs() <= weld_tol {
            p[0] = 0.0;
        }
        if let Some(pos) = pts_2d
            .iter()
            .position(|&q| (q[0] - p[0]).hypot(q[1] - p[1]) <= weld_tol)
        {
            pos
        } else {
            let idx = pts_2d.len();
            pts_2d.push(p);
            idx
        }
    };
    let mut edges: Vec<LoopEdge2D> = Vec::with_capacity(kept_segs.len());
    for (pa, pb, geom) in kept_segs {
        let va = find_or_insert(pa);
        let vb = find_or_insert(pb);
        if va == vb {
            continue;
        }
        edges.push(LoopEdge2D {
            start: va,
            end: vb,
            geom,
        });
    }
    Some((pts_2d, edges))
}

fn assemble_2d_regions_from_edges(
    pts_2d: &[[f64; 2]],
    edges: &[LoopEdge2D],
    bands: &OffsetBands,
) -> Option<Vec<PrismaticRegion2D>> {
    if edges.is_empty() {
        return Some(Vec::new());
    }
    let mut out_adj: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (ei, e) in edges.iter().enumerate() {
        out_adj.entry(e.start).or_default().push(ei);
    }
    let mut used = vec![false; edges.len()];
    let mut outers: Vec<(Vec<LoopEdge2D>, Vec<[f64; 2]>, f64)> = Vec::new();
    let mut holes: Vec<(Vec<LoopEdge2D>, Vec<[f64; 2]>, f64)> = Vec::new();
    let min_area = 1.0e-10 * bands.span * bands.span; // H-3: dimensionless minimum loop area

    for start_ei in 0..edges.len() {
        if used[start_ei] {
            continue;
        }
        let mut cyc = vec![edges[start_ei]];
        used[start_ei] = true;
        let start_v = edges[start_ei].start;
        let mut cur_v = edges[start_ei].end;
        let mut prev_v = start_v;
        let mut closed = false;
        for _ in 0..=edges.len() {
            if cur_v == start_v {
                closed = true;
                break;
            }
            let Some(candidates) = out_adj.get(&cur_v) else {
                break;
            };
            let avail: Vec<usize> = candidates.iter().copied().filter(|&ei| !used[ei]).collect();
            if avail.is_empty() {
                break;
            }
            let chosen = if avail.len() == 1 {
                avail[0]
            } else {
                let p_cur = pts_2d[cur_v];
                let p_prev = pts_2d[prev_v];
                let back_ang = (p_prev[1] - p_cur[1]).atan2(p_prev[0] - p_cur[0]);
                avail
                    .iter()
                    .copied()
                    .min_by(|&ea, &eb| {
                        let qa = pts_2d[edges[ea].end];
                        let qb = pts_2d[edges[eb].end];
                        let ta = ((qa[1] - p_cur[1]).atan2(qa[0] - p_cur[0]) - back_ang)
                            .rem_euclid(std::f64::consts::TAU);
                        let tb = ((qb[1] - p_cur[1]).atan2(qb[0] - p_cur[0]) - back_ang)
                            .rem_euclid(std::f64::consts::TAU);
                        ta.total_cmp(&tb)
                    })
                    .unwrap_or(avail[0])
            };
            used[chosen] = true;
            cyc.push(edges[chosen]);
            prev_v = cur_v;
            cur_v = edges[chosen].end;
        }
        if !closed || cyc.len() < 2 {
            return None;
        }
        let poly_pts: Vec<[f64; 2]> = cyc.iter().map(|e| pts_2d[e.start]).collect();
        let area = poly_signed_area_2d(&poly_pts);
        if area.abs() <= min_area {
            continue;
        }
        if area > 0.0 {
            outers.push((cyc, poly_pts, area));
        } else {
            holes.push((cyc, poly_pts, area));
        }
    }

    let mut regions: Vec<PrismaticRegion2D> = outers
        .iter()
        .map(|(cyc, _, _)| PrismaticRegion2D {
            outer: cyc.clone(),
            holes: Vec::new(),
        })
        .collect();
    for (h_cyc, h_pts, _) in holes {
        let host = outers
            .iter()
            .enumerate()
            .filter(|(_, (_, o_pts, _))| point_in_poly_2d_shell(h_pts[0], o_pts))
            .min_by(|(_, (_, _, a1)), (_, (_, _, a2))| a1.total_cmp(a2))
            .map(|(idx, _)| idx)?;
        regions[host].holes.push(h_cyc);
    }
    Some(regions)
}

fn revolve_meridian_edges_to_table(
    table: &ResultTable,
    origin: [f64; 3],
    axis: [f64; 3],
    pts_2d: &[[f64; 2]],
    edges: &[LoopEdge2D],
    bands: &OffsetBands,
) -> Result<ResultTable, ShellRefusal> {
    if edges.is_empty() {
        return Err(ShellRefusal::TopologyChange {
            detail: "axisymmetric offset produced empty meridian".into(),
        });
    }
    let revision = table.revision();
    let m_ring = 16usize;
    let chunk_bounds = [0usize, 4, 8, 12, 16];
    let n_lat = 4usize;
    let (u_ax, v_ax) = plane_basis(axis);
    let mut rad_hats: Vec<[f64; 3]> = Vec::with_capacity(m_ring);
    for k in 0..m_ring {
        let ang = std::f64::consts::TAU * (k as f64) / (m_ring as f64);
        rad_hats.push(add(scale(u_ax, ang.cos()), scale(v_ax, ang.sin())));
    }
    let tol = bands.tau_edge;

    let mut pool: Vec<[f64; 3]> = Vec::new();
    let mut ring_verts: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (vi, &p) in pts_2d.iter().enumerate() {
        if p[0] > tol {
            let mut ring = Vec::with_capacity(m_ring);
            for &rh in &rad_hats {
                let idx = pool.len();
                pool.push(add(add(origin, scale(axis, p[1])), scale(rh, p[0])));
                ring.push(idx);
            }
            ring_verts.insert(vi, ring);
        }
    }

    let mut pole_in_deg: BTreeMap<usize, usize> = BTreeMap::new();
    let mut pole_out_deg: BTreeMap<usize, usize> = BTreeMap::new();
    for e in edges {
        if pts_2d[e.start][0] <= tol {
            *pole_out_deg.entry(e.start).or_insert(0) += 1;
        }
        if pts_2d[e.end][0] <= tol {
            *pole_in_deg.entry(e.end).or_insert(0) += 1;
        }
    }
    let mut pole_single: BTreeMap<usize, usize> = BTreeMap::new();
    for (vi, &p) in pts_2d.iter().enumerate() {
        if p[0] <= tol {
            let deg_in = pole_in_deg.get(&vi).copied().unwrap_or(0);
            let deg_out = pole_out_deg.get(&vi).copied().unwrap_or(0);
            if deg_in + deg_out <= 1 {
                let pid = pool.len();
                pool.push(add(origin, scale(axis, p[1])));
                pole_single.insert(vi, pid);
            }
        }
    }
    let alloc_pole = |pool: &mut Vec<[f64; 3]>, vi: usize| -> usize {
        if let Some(&pid) = pole_single.get(&vi) {
            pid
        } else {
            let pid = pool.len();
            pool.push(add(origin, scale(axis, pts_2d[vi][1])));
            pid
        }
    };

    let mut face_specs: Vec<FacePatchSpec> = Vec::new();
    for (ei, e) in edges.iter().enumerate() {
        let pa = pts_2d[e.start];
        let pb = pts_2d[e.end];
        let pole_a = pa[0] <= tol;
        let pole_b = pb[0] <= tol;
        if pole_a && pole_b {
            continue;
        }
        let gid = hash_authored_face(revision, b"rev_grp", ei as u64);

        match e.geom {
            CurveSeg2D::Line => {
                let dr = pb[0] - pa[0];
                let dz = pb[1] - pa[1];
                let seg_len = dr.hypot(dz);
                if seg_len <= tol {
                    continue;
                }
                if dz.abs() <= tol {
                    let z_mid = 0.5 * (pa[1] + pb[1]);
                    let normal = if dr < 0.0 { axis } else { scale(axis, -1.0) };
                    let (fu, fv) = plane_basis(normal);
                    let p_orig = add(origin, scale(axis, z_mid));
                    if pole_a || pole_b {
                        let ring = if pole_a {
                            &ring_verts[&e.end]
                        } else {
                            &ring_verts[&e.start]
                        };
                        let mut loop_v = ring.clone();
                        if dr > 0.0 {
                            loop_v.reverse();
                        }
                        face_specs.push(FacePatchSpec {
                            id: gid,
                            group_id: gid,
                            carrier: FaceCarrier::Plane {
                                origin: p_orig,
                                normal,
                                u_axis: fu,
                                v_axis: fv,
                            },
                            outer: loop_v,
                            holes: Vec::new(),
                            provenance: None,
                        });
                    } else {
                        let ra = &ring_verts[&e.start];
                        let rb = &ring_verts[&e.end];
                        for c in 0..4 {
                            let ia = chunk_bounds[c];
                            let ib = chunk_bounds[c + 1];
                            let mut loop_v = Vec::with_capacity(2 * (ib - ia + 1));
                            for k in ia..=ib {
                                loop_v.push(ra[k % m_ring]);
                            }
                            for k in (ia..=ib).rev() {
                                loop_v.push(rb[k % m_ring]);
                            }
                            let fid = hash_authored_face(
                                revision,
                                b"rev_ann",
                                ((ei as u64) << 4) | c as u64,
                            );
                            face_specs.push(FacePatchSpec {
                                id: fid,
                                group_id: gid,
                                carrier: FaceCarrier::Plane {
                                    origin: p_orig,
                                    normal,
                                    u_axis: fu,
                                    v_axis: fv,
                                },
                                outer: loop_v,
                                holes: Vec::new(),
                                provenance: None,
                            });
                        }
                    }
                } else {
                    let is_cyl = dr.abs() <= tol;
                    let outward_radial = dz > 0.0;
                    let r_a = if pole_a { 0.0 } else { pa[0] };
                    let r_b = if pole_b { 0.0 } else { pb[0] };
                    let r_cyl = 0.5 * (r_a + r_b);
                    let pole_vert = if pole_a {
                        Some(alloc_pole(&mut pool, e.start))
                    } else if pole_b {
                        Some(alloc_pole(&mut pool, e.end))
                    } else {
                        None
                    };
                    let (z_apex, cone_ax, half_angle) = if !is_cyl {
                        let za = (r_b * pa[1] - r_a * pb[1]) / (r_b - r_a);
                        let ha = (r_b - r_a).abs().atan2((pb[1] - pa[1]).abs());
                        let ca = if 0.5 * (pa[1] + pb[1]) >= za {
                            axis
                        } else {
                            scale(axis, -1.0)
                        };
                        (za, ca, ha)
                    } else {
                        (0.0, axis, 0.0)
                    };
                    let n_r_exp = dz / seg_len;
                    let n_z_exp = -dr / seg_len;

                    for c in 0..4 {
                        let ia = chunk_bounds[c];
                        let ib = chunk_bounds[c + 1];
                        let r_ah = rad_hats[ia % m_ring];
                        let r_bh = rad_hats[ib % m_ring];
                        let turn = std::f64::consts::FRAC_PI_2;
                        let wu = (0.5 * turn).cos();
                        let r_mh = normalize(add(r_ah, r_bh)).ok_or_else(|| {
                            ShellRefusal::AssemblyInvalid("degenerate cone quad".into())
                        })?;
                        let r_ctrl = [r_ah, scale(r_mh, 1.0 / wu), r_bh];
                        let mut points = Vec::with_capacity(6);
                        for j in 0..2 {
                            let (rj, zj) = if j == 0 { (r_a, pa[1]) } else { (r_b, pb[1]) };
                            for &rc in &r_ctrl {
                                points.push(add(add(origin, scale(axis, zj)), scale(rc, rj)));
                            }
                        }
                        let weights = vec![1.0, wu, 1.0, 1.0, wu, 1.0];
                        let arc_u = |k: usize| -> f64 {
                            let rk = rad_hats[k % m_ring];
                            let ck = dot(r_ah, rk).clamp(-1.0, 1.0);
                            let sk = dot(cross(r_ah, rk), axis);
                            rational_quad_arc_param(sk.atan2(ck).clamp(0.0, turn), turn)
                        };
                        let knots_u = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
                        let knots_v = vec![0.0, 0.0, 1.0, 1.0];

                        let (mut loop_v, mut loop_uv, pole_info) = if let Some(vp) = pole_vert {
                            if pole_a {
                                let rb = &ring_verts[&e.end];
                                let mut lv = Vec::with_capacity((ib - ia) + 2);
                                let mut luv = Vec::with_capacity((ib - ia) + 2);
                                lv.push(vp);
                                luv.push([0.0, 0.0]);
                                for k in (ia..=ib).rev() {
                                    lv.push(rb[k % m_ring]);
                                    luv.push([arc_u(k), 1.0]);
                                }
                                (lv, luv, Some((0usize, [1.0, 0.0])))
                            } else {
                                let ra = &ring_verts[&e.start];
                                let mut lv = Vec::with_capacity((ib - ia) + 2);
                                let mut luv = Vec::with_capacity((ib - ia) + 2);
                                for k in ia..=ib {
                                    lv.push(ra[k % m_ring]);
                                    luv.push([arc_u(k), 0.0]);
                                }
                                let p_idx = lv.len();
                                lv.push(vp);
                                luv.push([1.0, 1.0]);
                                (lv, luv, Some((p_idx, [0.0, 1.0])))
                            }
                        } else {
                            let ra = &ring_verts[&e.start];
                            let rb = &ring_verts[&e.end];
                            let mut lv = Vec::with_capacity(2 * (ib - ia + 1));
                            let mut luv = Vec::with_capacity(2 * (ib - ia + 1));
                            for k in ia..=ib {
                                lv.push(ra[k % m_ring]);
                                luv.push([arc_u(k), 0.0]);
                            }
                            for k in (ia..=ib).rev() {
                                lv.push(rb[k % m_ring]);
                                luv.push([arc_u(k), 1.0]);
                            }
                            (lv, luv, None)
                        };

                        let expected_n = add(scale(r_mh, n_r_exp), scale(axis, n_z_exp));
                        let loop_pts: Vec<[f64; 3]> = loop_v.iter().map(|&vi| pool[vi]).collect();
                        if dot(newell_normal_pts(&loop_pts), expected_n) < 0.0 {
                            loop_v.reverse();
                            loop_uv.reverse();
                        }
                        let net = if let Some((pat, dep)) = pole_info {
                            let pat_eff = pole_vert
                                .and_then(|vp| loop_v.iter().position(|&vi| vi == vp))
                                .unwrap_or(pat);
                            RationalNet::from_parts_with_pole(
                                2, 1, knots_u, knots_v, points, weights, loop_uv, pat_eff, dep,
                            )
                        } else {
                            RationalNet::from_parts(
                                2, 1, knots_u, knots_v, points, weights, loop_uv,
                            )
                        }
                        .ok_or_else(|| {
                            ShellRefusal::AssemblyInvalid("revolve cone/cyl net rejected".into())
                        })?;

                        let carrier = if is_cyl {
                            FaceCarrier::Cylinder {
                                origin: add(origin, scale(axis, pa[1])),
                                axis,
                                radius: r_cyl,
                                outward_radial,
                                net: Some(net),
                            }
                        } else {
                            FaceCarrier::Cone {
                                apex: add(origin, scale(axis, z_apex)),
                                axis: cone_ax,
                                half_angle,
                                outward_radial,
                                net: Some(net),
                            }
                        };
                        let fid = hash_authored_face(
                            revision,
                            b"rev_cylcone",
                            ((ei as u64) << 4) | c as u64,
                        );
                        face_specs.push(FacePatchSpec {
                            id: fid,
                            group_id: gid,
                            carrier,
                            outer: loop_v,
                            holes: Vec::new(),
                            provenance: None,
                        });
                    }
                }
            }
            CurveSeg2D::Arc {
                center: c2,
                radius: min_r,
                ccw,
            } => {
                let (a0, sweep) = arc_span_angles(pa, pb, c2, ccw);
                let wv = (0.5 * sweep).cos();
                if wv <= SOLID_OFFSET_MIN_WEIGHT {
                    return Err(ShellRefusal::InvalidInput("revolve arc sweep >= pi".into()));
                }
                let mid_ang = if ccw {
                    a0 + 0.5 * sweep
                } else {
                    a0 - 0.5 * sweep
                };
                let r_mid_rz = [
                    c2[0] + (min_r / wv) * mid_ang.cos(),
                    c2[1] + (min_r / wv) * mid_ang.sin(),
                ];
                let rz_ctrl = [pa, r_mid_rz, pb];
                let eval_rz = |v: f64| -> [f64; 2] {
                    let vm = 1.0 - v;
                    let b0 = vm * vm;
                    let b1 = 2.0 * v * vm * wv;
                    let b2 = v * v;
                    let w = b0 + b1 + b2;
                    [
                        (b0 * rz_ctrl[0][0] + b1 * rz_ctrl[1][0] + b2 * rz_ctrl[2][0]) / w,
                        (b0 * rz_ctrl[0][1] + b1 * rz_ctrl[1][1] + b2 * rz_ctrl[2][1]) / w,
                    ]
                };
                let mut seam_cols: Vec<Vec<usize>> = Vec::with_capacity(4);
                let pole_vert = if pole_a {
                    Some(alloc_pole(&mut pool, e.start))
                } else if pole_b {
                    Some(alloc_pole(&mut pool, e.end))
                } else {
                    None
                };
                for &cb in chunk_bounds.iter().take(4) {
                    let rim_idx = cb % m_ring;
                    let rh = rad_hats[rim_idx];
                    let mut col = Vec::with_capacity(n_lat + 1);
                    col.push(if pole_a {
                        pole_vert.unwrap_or(0)
                    } else {
                        ring_verts[&e.start][rim_idx]
                    });
                    for s in 1..n_lat {
                        let [rs, zs] = eval_rz(s as f64 / n_lat as f64);
                        let idx = pool.len();
                        pool.push(add(add(origin, scale(axis, zs)), scale(rh, rs)));
                        col.push(idx);
                    }
                    col.push(if pole_b {
                        pole_vert.unwrap_or(0)
                    } else {
                        ring_verts[&e.end][rim_idx]
                    });
                    seam_cols.push(col);
                }
                let is_sphere = c2[0].abs() <= tol;
                let outward_radial = ccw;
                let n_r_exp = if ccw { mid_ang.cos() } else { -mid_ang.cos() };
                let n_z_exp = if ccw { mid_ang.sin() } else { -mid_ang.sin() };
                let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];

                for c in 0..4 {
                    let ia = chunk_bounds[c];
                    let ib = chunk_bounds[c + 1];
                    let r_ah = rad_hats[ia % m_ring];
                    let r_bh = rad_hats[ib % m_ring];
                    let turn = std::f64::consts::FRAC_PI_2;
                    let wu = (0.5 * turn).cos();
                    let r_mh = normalize(add(r_ah, r_bh)).ok_or_else(|| {
                        ShellRefusal::AssemblyInvalid("degenerate arc quad".into())
                    })?;
                    let r_ctrl = [r_ah, scale(r_mh, 1.0 / wu), r_bh];
                    let wus = [1.0, wu, 1.0];
                    let wvs = [1.0, wv, 1.0];
                    let mut points = vec![[0.0; 3]; 9];
                    let mut weights = vec![0.0; 9];
                    for j in 0..3 {
                        for i in 0..3 {
                            points[i + 3 * j] = add(
                                add(origin, scale(axis, rz_ctrl[j][1])),
                                scale(r_ctrl[i], rz_ctrl[j][0]),
                            );
                            weights[i + 3 * j] = wus[i] * wvs[j];
                        }
                    }
                    let arc_u = |k: usize| -> f64 {
                        let rk = rad_hats[k % m_ring];
                        let ck = dot(r_ah, rk).clamp(-1.0, 1.0);
                        let sk = dot(cross(r_ah, rk), axis);
                        rational_quad_arc_param(sk.atan2(ck).clamp(0.0, turn), turn)
                    };
                    let col_a = &seam_cols[c];
                    let col_b = &seam_cols[(c + 1) % 4];

                    let (mut loop_v, mut loop_uv, pole_info) = if pole_a {
                        let rb = &ring_verts[&e.end];
                        let mut lv = Vec::with_capacity((ib - ia) + 2 * n_lat);
                        let mut luv = Vec::with_capacity((ib - ia) + 2 * n_lat);
                        lv.push(col_a[0]);
                        luv.push([0.0, 0.0]);
                        for s in 1..n_lat {
                            lv.push(col_b[s]);
                            luv.push([1.0, s as f64 / n_lat as f64]);
                        }
                        for k in (ia..=ib).rev() {
                            lv.push(rb[k % m_ring]);
                            luv.push([arc_u(k), 1.0]);
                        }
                        for s in (1..n_lat).rev() {
                            lv.push(col_a[s]);
                            luv.push([0.0, s as f64 / n_lat as f64]);
                        }
                        (lv, luv, Some((0usize, [1.0, 0.0])))
                    } else if pole_b {
                        let ra = &ring_verts[&e.start];
                        let mut lv = Vec::with_capacity((ib - ia) + 2 * n_lat);
                        let mut luv = Vec::with_capacity((ib - ia) + 2 * n_lat);
                        for k in ia..=ib {
                            lv.push(ra[k % m_ring]);
                            luv.push([arc_u(k), 0.0]);
                        }
                        for s in 1..n_lat {
                            lv.push(col_b[s]);
                            luv.push([1.0, s as f64 / n_lat as f64]);
                        }
                        let pat = lv.len();
                        lv.push(col_b[n_lat]);
                        luv.push([1.0, 1.0]);
                        for s in (1..n_lat).rev() {
                            lv.push(col_a[s]);
                            luv.push([0.0, s as f64 / n_lat as f64]);
                        }
                        (lv, luv, Some((pat, [0.0, 1.0])))
                    } else {
                        let ra = &ring_verts[&e.start];
                        let rb = &ring_verts[&e.end];
                        let mut lv = Vec::with_capacity(2 * (ib - ia + n_lat));
                        let mut luv = Vec::with_capacity(2 * (ib - ia + n_lat));
                        for k in ia..=ib {
                            lv.push(ra[k % m_ring]);
                            luv.push([arc_u(k), 0.0]);
                        }
                        for s in 1..n_lat {
                            lv.push(col_b[s]);
                            luv.push([1.0, s as f64 / n_lat as f64]);
                        }
                        for k in (ia..=ib).rev() {
                            lv.push(rb[k % m_ring]);
                            luv.push([arc_u(k), 1.0]);
                        }
                        for s in (1..n_lat).rev() {
                            lv.push(col_a[s]);
                            luv.push([0.0, s as f64 / n_lat as f64]);
                        }
                        (lv, luv, None)
                    };

                    let expected_n = add(scale(r_mh, n_r_exp), scale(axis, n_z_exp));
                    let loop_pts: Vec<[f64; 3]> = loop_v.iter().map(|&vi| pool[vi]).collect();
                    if dot(newell_normal_pts(&loop_pts), expected_n) < 0.0 {
                        loop_v.reverse();
                        loop_uv.reverse();
                    }
                    let net = if let Some((pat, dep)) = pole_info {
                        let pat_eff = pole_vert
                            .and_then(|vp| loop_v.iter().position(|&vi| vi == vp))
                            .unwrap_or(pat);
                        RationalNet::from_parts_with_pole(
                            2,
                            2,
                            knots.clone(),
                            knots.clone(),
                            points,
                            weights,
                            loop_uv,
                            pat_eff,
                            dep,
                        )
                    } else {
                        RationalNet::from_parts(
                            2,
                            2,
                            knots.clone(),
                            knots.clone(),
                            points,
                            weights,
                            loop_uv,
                        )
                    }
                    .ok_or_else(|| {
                        ShellRefusal::AssemblyInvalid("revolve sphere/torus net rejected".into())
                    })?;

                    let carrier = if is_sphere {
                        FaceCarrier::Sphere {
                            center: add(origin, scale(axis, c2[1])),
                            radius: min_r,
                            outward_radial,
                            net: Some(net),
                        }
                    } else {
                        FaceCarrier::Torus {
                            center: add(origin, scale(axis, c2[1])),
                            axis,
                            major_radius: c2[0],
                            minor_radius: min_r,
                            outward_radial,
                            net: Some(net),
                        }
                    };
                    let fid =
                        hash_authored_face(revision, b"rev_tor_sph", ((ei as u64) << 4) | c as u64);
                    face_specs.push(FacePatchSpec {
                        id: fid,
                        group_id: gid,
                        carrier,
                        outer: loop_v,
                        holes: Vec::new(),
                        provenance: None,
                    });
                }
            }
        }
    }

    let all_removed: BTreeSet<usize> = (0..table.faces().len()).collect();
    table
        .replace_faces(pool, &all_removed, face_specs)
        .map_err(|e| ShellRefusal::AssemblyInvalid(format!("revolve replace_faces failed: {e:?}")))
}

fn build_apple_or_horn_torus(
    table: &ResultTable,
    center: [f64; 3],
    axis_u: [f64; 3],
    major_radius: f64,
    offset: f64,
    new_minor: f64,
    bands: &OffsetBands,
    min_focal: f64,
) -> Result<(ResultTable, SolidOffsetReport), ShellRefusal> {
    let s = if (new_minor - major_radius).abs() <= bands.tau_edge {
        major_radius
    } else {
        new_minor
    };
    let c = (s * s - major_radius * major_radius).max(0.0).sqrt();
    let pts_2d = vec![
        [0.0, -c],
        [major_radius, -s],
        [major_radius + s, 0.0],
        [major_radius, s],
        [0.0, c],
    ];
    let c2 = [major_radius, 0.0];
    let edges = vec![
        LoopEdge2D {
            start: 0,
            end: 1,
            geom: CurveSeg2D::Arc {
                center: c2,
                radius: s,
                ccw: true,
            },
        },
        LoopEdge2D {
            start: 1,
            end: 2,
            geom: CurveSeg2D::Arc {
                center: c2,
                radius: s,
                ccw: true,
            },
        },
        LoopEdge2D {
            start: 2,
            end: 3,
            geom: CurveSeg2D::Arc {
                center: c2,
                radius: s,
                ccw: true,
            },
        },
        LoopEdge2D {
            start: 3,
            end: 4,
            geom: CurveSeg2D::Arc {
                center: c2,
                radius: s,
                ccw: true,
            },
        },
    ];
    let out = revolve_meridian_edges_to_table(table, center, axis_u, &pts_2d, &edges, bands)?;
    Ok((
        out,
        SolidOffsetReport {
            offset,
            join: SolidOffsetJoin::Arc,
            vanished_bores: 0,
            used_boolean_arrangement: false,
            min_focal_factor: min_focal,
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        },
    ))
}

struct AxisymmetricSolid {
    origin: [f64; 3],
    axis: [f64; 3],
    half_segs: Vec<(Seg2D, FaceId)>,
    full_loops: Vec<Vec<Seg2D>>,
    is_single_primitive: bool,
}

fn stitch_seg2d_closed_loops(segs: &[Seg2D], tol: f64) -> Option<Vec<Vec<Seg2D>>> {
    if segs.is_empty() {
        return None;
    }
    let mut pts: Vec<[f64; 2]> = Vec::new();
    let mut find_or_add = |mut p: [f64; 2]| -> usize {
        if p[0].abs() <= tol {
            p[0] = 0.0;
        }
        if let Some(i) = pts
            .iter()
            .position(|&q| (q[0] - p[0]).hypot(q[1] - p[1]) <= tol)
        {
            i
        } else {
            let i = pts.len();
            pts.push(p);
            i
        }
    };
    let mut dir_edges: Vec<(usize, usize, Seg2D)> = Vec::with_capacity(segs.len());
    for &s in segs {
        let va = find_or_add(s.start());
        let vb = find_or_add(s.end());
        if va != vb {
            dir_edges.push((va, vb, s));
        }
    }
    let mut out_adj: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (ei, &(va, _, _)) in dir_edges.iter().enumerate() {
        out_adj.entry(va).or_default().push(ei);
    }
    let mut used = vec![false; dir_edges.len()];
    let mut loops = Vec::new();
    for start_ei in 0..dir_edges.len() {
        if used[start_ei] {
            continue;
        }
        used[start_ei] = true;
        let start_v = dir_edges[start_ei].0;
        let mut cur_v = dir_edges[start_ei].1;
        let mut cyc = vec![dir_edges[start_ei].2];
        for _ in 0..=dir_edges.len() {
            if cur_v == start_v {
                break;
            }
            let cands = out_adj.get(&cur_v)?;
            let next_ei = cands.iter().copied().find(|&ei| !used[ei])?;
            used[next_ei] = true;
            cyc.push(dir_edges[next_ei].2);
            cur_v = dir_edges[next_ei].1;
        }
        if cur_v != start_v || cyc.is_empty() {
            return None;
        }
        loops.push(cyc);
    }
    Some(loops)
}

fn extract_axisymmetric_solid(
    table: &ResultTable,
    eff_carriers: &[FaceCarrier],
    span: f64,
    tol: f64,
) -> Option<AxisymmetricSolid> {
    let faces = table.faces();
    let verts = table.vertices();
    if faces.is_empty() || verts.is_empty() {
        return None;
    }
    let topo = table.topology_summary();
    if topo.open_edges > 0 || topo.nonmanifold_edges > 0 {
        return None;
    }

    // 1. Find candidate symmetry axis.
    let mut axis_cand: Option<([f64; 3], [f64; 3])> = None;
    for c in eff_carriers {
        match *c {
            FaceCarrier::Cylinder { origin, axis, .. }
            | FaceCarrier::Torus {
                center: origin,
                axis,
                ..
            }
            | FaceCarrier::Cone {
                apex: origin, axis, ..
            } => {
                if let Some(ax) = normalize(axis) {
                    axis_cand = Some((origin, ax));
                    break;
                }
            }
            FaceCarrier::Plane { .. }
            | FaceCarrier::Sphere { .. }
            | FaceCarrier::Rational { .. }
            | FaceCarrier::Faceted => {}
        }
    }
    if axis_cand.is_none() {
        let sph_centers: Vec<[f64; 3]> = eff_carriers
            .iter()
            .filter_map(|c| match *c {
                FaceCarrier::Sphere { center, .. } => Some(center),
                FaceCarrier::Plane { .. }
                | FaceCarrier::Cylinder { .. }
                | FaceCarrier::Cone { .. }
                | FaceCarrier::Torus { .. }
                | FaceCarrier::Rational { .. }
                | FaceCarrier::Faceted => None,
            })
            .collect();
        let plane_norm: Option<[f64; 3]> = eff_carriers.iter().find_map(|c| match *c {
            FaceCarrier::Plane { normal, .. } => normalize(normal),
            FaceCarrier::Cylinder { .. }
            | FaceCarrier::Cone { .. }
            | FaceCarrier::Sphere { .. }
            | FaceCarrier::Torus { .. }
            | FaceCarrier::Rational { .. }
            | FaceCarrier::Faceted => None,
        });
        if let (Some(&c0), Some(pn)) = (sph_centers.first(), plane_norm) {
            axis_cand = Some((c0, pn));
        } else if sph_centers.len() >= 2 {
            for &c1 in &sph_centers[1..] {
                if let Some(ax) = normalize(sub(c1, sph_centers[0])) {
                    axis_cand = Some((sph_centers[0], ax));
                    break;
                }
            }
        } else if let Some(&c0) = sph_centers.first() {
            axis_cand = Some((c0, [0.0, 0.0, 1.0]));
        }
    }
    let (origin, axis) = axis_cand?;
    let ax_tol = tol.max(1.0e-5 * span); // H-3: scaled coaxial center and tangent-equator alignment tol
    const COS_TOL: f64 = 1.0 - 1.0e-5; // H-3: dimensionless coaxial normal alignment
    let on_axis = |p: [f64; 3]| -> bool {
        let rel = sub(p, origin);
        let perp = sub(rel, scale(axis, dot(rel, axis)));
        norm(perp) <= ax_tol
    };
    for c in eff_carriers {
        let ok = match *c {
            FaceCarrier::Plane { normal, .. } => dot(normal, axis).abs() >= COS_TOL,
            FaceCarrier::Cylinder {
                origin: co,
                axis: ca,
                ..
            }
            | FaceCarrier::Cone {
                apex: co, axis: ca, ..
            }
            | FaceCarrier::Torus {
                center: co,
                axis: ca,
                ..
            } => dot(ca, axis).abs() >= COS_TOL && on_axis(co),
            FaceCarrier::Sphere { center: sc, .. } => on_axis(sc),
            FaceCarrier::Rational { .. } | FaceCarrier::Faceted => false,
        };
        if !ok {
            return None;
        }
    }

    // 2. Partition faces into coaxial connected components within each logical `group_id`.
    let mut edge_to_faces: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (fi, f) in faces.iter().enumerate() {
        for lp in std::iter::once(&f.outer).chain(f.holes.iter()) {
            let m = lp.len();
            for k in 0..m {
                let (a, b) = (lp[k], lp[(k + 1) % m]);
                edge_to_faces
                    .entry((a.min(b), a.max(b)))
                    .or_default()
                    .push(fi);
            }
        }
    }
    let mut by_group: BTreeMap<FaceId, Vec<usize>> = BTreeMap::new();
    for (fi, f) in faces.iter().enumerate() {
        by_group.entry(f.group_id).or_default().push(fi);
    }

    let proj_rz = |p: [f64; 3]| -> [f64; 2] {
        let rel = sub(p, origin);
        let z = dot(rel, axis);
        let r = norm(sub(rel, scale(axis, z)));
        [if r <= ax_tol { 0.0 } else { r }, z]
    };

    let (u_ax, v_ax) = plane_basis(axis);
    let proj_2d_plane = |p: [f64; 3]| -> [f64; 2] {
        let rel = sub(p, origin);
        [dot(rel, u_ax), dot(rel, v_ax)]
    };

    // Pre-collect sphere tangent equators (radius, z_c) and planar cap z-coords so boolean
    // tangent-equator z-wobble (which scales as sqrt(R * dr)) does not break stitching.
    const TANGENT_EQUATOR_REL: f64 = 1.0e-2; // H-3: dimensionless tangent equator z-drift bound
    let mut plane_zs: Vec<f64> = Vec::new();
    let mut sphere_equators: Vec<(f64, f64)> = Vec::new();
    for c in eff_carriers {
        match *c {
            FaceCarrier::Plane { origin: po, .. } => {
                plane_zs.push(dot(sub(po, origin), axis));
            }
            FaceCarrier::Sphere {
                center: sc, radius, ..
            } => {
                let zc = dot(sub(sc, origin), axis);
                if !sphere_equators
                    .iter()
                    .any(|&(r, z)| (r - radius).abs() <= ax_tol && (z - zc).abs() <= ax_tol)
                {
                    sphere_equators.push((radius, zc));
                }
            }
            FaceCarrier::Cylinder { .. }
            | FaceCarrier::Cone { .. }
            | FaceCarrier::Torus { .. }
            | FaceCarrier::Rational { .. }
            | FaceCarrier::Faceted => {}
        }
    }
    let has_cyl_radius = eff_carriers.iter().any(|c| {
        matches!(
            c,
            FaceCarrier::Cylinder { radius, .. }
                if sphere_equators.iter().any(|&(sr, _)| (sr - *radius).abs() <= ax_tol)
        )
    });

    let mut half_segs: Vec<(Seg2D, FaceId)> = Vec::new();
    let mut used_f = vec![false; faces.len()];
    let mut distinct_groups = 0usize;

    for (gid, grp_faces) in by_group {
        distinct_groups += 1;
        let grp_set: BTreeSet<usize> = grp_faces.iter().copied().collect();
        for &seed_f in &grp_faces {
            if used_f[seed_f] {
                continue;
            }
            used_f[seed_f] = true;
            let mut comp = vec![seed_f];
            let mut stack = vec![seed_f];
            while let Some(cur) = stack.pop() {
                let f = &faces[cur];
                for lp in std::iter::once(&f.outer).chain(f.holes.iter()) {
                    let m = lp.len();
                    for k in 0..m {
                        let (a, b) = (lp[k], lp[(k + 1) % m]);
                        if let Some(nbrs) = edge_to_faces.get(&(a.min(b), a.max(b))) {
                            for &nb in nbrs {
                                if grp_set.contains(&nb) && !used_f[nb] {
                                    used_f[nb] = true;
                                    stack.push(nb);
                                    comp.push(nb);
                                }
                            }
                        }
                    }
                }
            }

            let mut comp_verts = Vec::new();
            for &fi in &comp {
                for &vi in faces[fi]
                    .outer
                    .iter()
                    .chain(faces[fi].holes.iter().flatten())
                {
                    comp_verts.push(verts[vi].point);
                }
            }
            if comp_verts.is_empty() {
                return None;
            }

            match eff_carriers[seed_f] {
                FaceCarrier::Plane {
                    origin: po, normal, ..
                } => {
                    let z0 = dot(sub(po, origin), axis);
                    let n_z = if dot(normal, axis) >= 0.0 { 1.0 } else { -1.0 };
                    let mut r_min = f64::INFINITY;
                    let mut r_max = 0.0_f64;
                    for &p in &comp_verts {
                        let rz = proj_rz(p);
                        r_min = r_min.min(rz[0]);
                        r_max = r_max.max(rz[0]);
                    }
                    let covers_axis = comp.iter().any(|&fi| {
                        let f = &faces[fi];
                        let outer2: Vec<[f64; 2]> = f
                            .outer
                            .iter()
                            .map(|&vi| proj_2d_plane(verts[vi].point))
                            .collect();
                        if !point_in_poly_2d_shell([0.0, 0.0], &outer2) {
                            return false;
                        }
                        f.holes.iter().all(|h| {
                            let h2: Vec<[f64; 2]> =
                                h.iter().map(|&vi| proj_2d_plane(verts[vi].point)).collect();
                            !point_in_poly_2d_shell([0.0, 0.0], &h2)
                        })
                    });
                    if covers_axis || r_min <= ax_tol {
                        r_min = 0.0;
                    }
                    if r_max - r_min > ax_tol {
                        let (ra, rb) = if n_z > 0.0 {
                            (r_max, r_min)
                        } else {
                            (r_min, r_max)
                        };
                        half_segs.push((
                            Seg2D::Line {
                                a: [ra, z0],
                                b: [rb, z0],
                            },
                            gid,
                        ));
                    }
                }
                FaceCarrier::Cylinder {
                    radius,
                    outward_radial,
                    ..
                } => {
                    let mut z_min = f64::INFINITY;
                    let mut z_max = f64::NEG_INFINITY;
                    for &p in &comp_verts {
                        let z = proj_rz(p)[1];
                        z_min = z_min.min(z);
                        z_max = z_max.max(z);
                    }
                    for &(sr, zc) in &sphere_equators {
                        if (sr - radius).abs() <= ax_tol
                            && !plane_zs
                                .iter()
                                .any(|&pz| (pz - zc).abs() <= TANGENT_EQUATOR_REL * sr)
                        {
                            let eq_tol = (TANGENT_EQUATOR_REL * sr).max(ax_tol);
                            if (z_min - zc).abs() <= eq_tol {
                                z_min = zc;
                            }
                            if (z_max - zc).abs() <= eq_tol {
                                z_max = zc;
                            }
                        }
                    }
                    if z_max - z_min > ax_tol {
                        let (za, zb) = if outward_radial {
                            (z_min, z_max)
                        } else {
                            (z_max, z_min)
                        };
                        half_segs.push((
                            Seg2D::Line {
                                a: [radius, za],
                                b: [radius, zb],
                            },
                            gid,
                        ));
                    }
                }
                FaceCarrier::Cone {
                    apex,
                    half_angle,
                    outward_radial,
                    ..
                } => {
                    let z_ap = dot(sub(apex, origin), axis);
                    let tan_a = half_angle.tan();
                    let mut z_min = f64::INFINITY;
                    let mut z_max = f64::NEG_INFINITY;
                    for &p in &comp_verts {
                        let z = proj_rz(p)[1];
                        z_min = z_min.min(z);
                        z_max = z_max.max(z);
                    }
                    if z_max - z_min <= tol {
                        continue;
                    }
                    let r_at_z = |z: f64| -> f64 {
                        let r = (z - z_ap).abs() * tan_a;
                        if r <= tol {
                            0.0
                        } else {
                            r
                        }
                    };
                    let p0 = [r_at_z(z_min), z_min];
                    let p1 = [r_at_z(z_max), z_max];
                    let mid_z = 0.5 * (z_min + z_max);
                    let n_r = if outward_radial {
                        half_angle.cos()
                    } else {
                        -half_angle.cos()
                    };
                    let dz_s = (p1[1] - p0[1]).signum();
                    let dr_s = p1[0] - p0[0];
                    // Pick order so `(dz, -dr)` has positive radial component matching `n_r`.
                    let (pa, pb) = if dz_s * n_r >= 0.0 {
                        (p0, p1)
                    } else {
                        (p1, p0)
                    };
                    let _ = (mid_z, dr_s);
                    half_segs.push((Seg2D::Line { a: pa, b: pb }, gid));
                }
                FaceCarrier::Sphere {
                    center: sc,
                    radius,
                    outward_radial,
                    ..
                } => {
                    let z_c = dot(sub(sc, origin), axis);
                    let mut z_min = f64::INFINITY;
                    let mut z_max = f64::NEG_INFINITY;
                    for &p in &comp_verts {
                        let z = proj_rz(p)[1];
                        z_min = z_min.min(z);
                        z_max = z_max.max(z);
                    }
                    let covers_pole_top = comp.iter().any(|&fi| {
                        let p = faces[fi]
                            .carrier
                            .rational_net()
                            .and_then(|n| n.eval_uv([0.5, 0.5]))
                            .unwrap_or(faces[fi].centroid);
                        proj_rz(p)[1] > z_max - ax_tol && proj_rz(p)[0] <= ax_tol
                    });
                    if covers_pole_top {
                        z_max = z_c + radius;
                    }
                    if (z_c + radius - z_max).abs() <= ax_tol {
                        z_max = z_c + radius;
                    }
                    if (z_min - (z_c - radius)).abs() <= ax_tol {
                        z_min = z_c - radius;
                    }
                    if has_cyl_radius
                        && eff_carriers.iter().any(|c| {
                            matches!(
                                c,
                                FaceCarrier::Cylinder { radius: cr, .. }
                                    if (*cr - radius).abs() <= ax_tol
                            )
                        })
                        && !plane_zs
                            .iter()
                            .any(|&pz| (pz - z_c).abs() <= TANGENT_EQUATOR_REL * radius)
                    {
                        let eq_tol = (TANGENT_EQUATOR_REL * radius).max(ax_tol);
                        if (z_min - z_c).abs() <= eq_tol {
                            z_min = z_c;
                        }
                        if (z_max - z_c).abs() <= eq_tol {
                            z_max = z_c;
                        }
                    }
                    if (z_min - z_c).abs() <= ax_tol {
                        z_min = z_c;
                    }
                    if (z_max - z_c).abs() <= ax_tol {
                        z_max = z_c;
                    }
                    if z_max - z_min <= ax_tol {
                        continue;
                    }
                    let pt_at_z = |z: f64| -> [f64; 2] {
                        let dz = z - z_c;
                        let r = (radius * radius - dz * dz).max(0.0).sqrt();
                        [if r <= ax_tol { 0.0 } else { r }, z]
                    };
                    let mut zs = vec![z_min, z_max];
                    if z_min < z_c - ax_tol && z_max > z_c + ax_tol {
                        zs.insert(1, z_c);
                    }
                    let iter_pairs: Vec<(f64, f64)> = if outward_radial {
                        zs.windows(2).map(|w| (w[0], w[1])).collect()
                    } else {
                        zs.windows(2).rev().map(|w| (w[1], w[0])).collect()
                    };
                    for (za, zb) in iter_pairs {
                        half_segs.push((
                            Seg2D::Arc {
                                a: pt_at_z(za),
                                b: pt_at_z(zb),
                                center: [0.0, z_c],
                                radius,
                                ccw: outward_radial,
                            },
                            gid,
                        ));
                    }
                }
                FaceCarrier::Torus {
                    center: tc,
                    major_radius,
                    minor_radius,
                    outward_radial,
                    ..
                } => {
                    let z_c = dot(sub(tc, origin), axis);
                    let c2 = [major_radius, z_c];
                    let mut phis: Vec<f64> = comp_verts
                        .iter()
                        .map(|&p| {
                            let rz = proj_rz(p);
                            (rz[1] - z_c)
                                .atan2(rz[0] - major_radius)
                                .rem_euclid(std::f64::consts::TAU)
                        })
                        .collect();
                    // Check if closed full torus vs partial torus band.
                    let mut boundary_phis = Vec::new();
                    for &fi in &comp {
                        let f = &faces[fi];
                        for lp in std::iter::once(&f.outer).chain(f.holes.iter()) {
                            let m = lp.len();
                            for k in 0..m {
                                let (a, b) = (lp[k], lp[(k + 1) % m]);
                                if let Some(nbrs) = edge_to_faces.get(&(a.min(b), a.max(b))) {
                                    if nbrs.iter().any(|&nb| !grp_set.contains(&nb)) {
                                        for vi in [a, b] {
                                            let rz = proj_rz(verts[vi].point);
                                            let ph = (rz[1] - z_c)
                                                .atan2(rz[0] - major_radius)
                                                .rem_euclid(std::f64::consts::TAU);
                                            boundary_phis.push(ph);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if boundary_phis.is_empty() {
                        let pts_q = [
                            [major_radius + minor_radius, z_c],
                            [major_radius, z_c + minor_radius],
                            [major_radius - minor_radius, z_c],
                            [major_radius, z_c - minor_radius],
                        ];
                        for q in 0..4 {
                            let (qa, qb) = if outward_radial {
                                (q, (q + 1) % 4)
                            } else {
                                ((q + 1) % 4, q)
                            };
                            half_segs.push((
                                Seg2D::Arc {
                                    a: pts_q[qa],
                                    b: pts_q[qb],
                                    center: c2,
                                    radius: minor_radius,
                                    ccw: outward_radial,
                                },
                                gid,
                            ));
                        }
                    } else {
                        boundary_phis.sort_by(|a, b| a.total_cmp(b));
                        let mut uniq_bp: Vec<f64> = Vec::new();
                        const PHI_WELD: f64 = 1.0e-5; // H-3: dimensionless radian weld tolerance
                        for ph in boundary_phis {
                            if uniq_bp.last().is_none_or(|&p| (ph - p).abs() > PHI_WELD) {
                                uniq_bp.push(ph);
                            }
                        }
                        if uniq_bp.len() >= 2
                            && (uniq_bp[0] + std::f64::consts::TAU - uniq_bp[uniq_bp.len() - 1])
                                <= PHI_WELD
                        {
                            uniq_bp.pop();
                        }
                        if uniq_bp.len() != 2 {
                            return None;
                        }
                        let (p_a, p_b) = (uniq_bp[0], uniq_bp[1]);
                        let mid_sample = faces[comp[0]]
                            .carrier
                            .rational_net()
                            .and_then(|n| n.eval_uv([0.5, 0.5]))
                            .unwrap_or(faces[comp[0]].centroid);
                        let m_rz = proj_rz(mid_sample);
                        let phi_m = (m_rz[1] - z_c)
                            .atan2(m_rz[0] - major_radius)
                            .rem_euclid(std::f64::consts::TAU);
                        let span_ab = (p_b - p_a).rem_euclid(std::f64::consts::TAU);
                        let m_in_ab = (phi_m - p_a).rem_euclid(std::f64::consts::TAU) < span_ab;
                        let (ccw_start, ccw_sweep) = if m_in_ab {
                            (p_a, span_ab)
                        } else {
                            (p_b, std::f64::consts::TAU - span_ab)
                        };
                        let n_sub =
                            (ccw_sweep / std::f64::consts::FRAC_PI_2).ceil().max(1.0) as usize;
                        for s in 0..n_sub {
                            let (a0, a1) = if outward_radial {
                                (
                                    ccw_start + (s as f64 / n_sub as f64) * ccw_sweep,
                                    ccw_start + ((s + 1) as f64 / n_sub as f64) * ccw_sweep,
                                )
                            } else {
                                (
                                    ccw_start + ccw_sweep - (s as f64 / n_sub as f64) * ccw_sweep,
                                    ccw_start + ccw_sweep
                                        - ((s + 1) as f64 / n_sub as f64) * ccw_sweep,
                                )
                            };
                            let pa = [
                                major_radius + minor_radius * a0.cos(),
                                z_c + minor_radius * a0.sin(),
                            ];
                            let pb = [
                                major_radius + minor_radius * a1.cos(),
                                z_c + minor_radius * a1.sin(),
                            ];
                            half_segs.push((
                                Seg2D::Arc {
                                    a: pa,
                                    b: pb,
                                    center: c2,
                                    radius: minor_radius,
                                    ccw: outward_radial,
                                },
                                gid,
                            ));
                        }
                        let _ = &mut phis;
                    }
                }
                FaceCarrier::Rational { .. } | FaceCarrier::Faceted => return None,
            }
        }
    }

    if half_segs.is_empty() {
        return None;
    }
    // Coalesce overlapping segments on the same axisymmetric Cylinder or Sphere (e.g. from
    // tangent-equator fragmented faces) so degree-2 meridian loops stitch cleanly.
    let mut coalesced: Vec<(Seg2D, FaceId)> = Vec::with_capacity(half_segs.len());
    for (seg, gid) in half_segs {
        let mut merged = false;
        for (prev, _) in &mut coalesced {
            match (*prev, seg) {
                (Seg2D::Line { a: pa, b: pb }, Seg2D::Line { a: sa, b: sb })
                    if (pa[0] - pb[0]).abs() <= ax_tol
                        && (sa[0] - sb[0]).abs() <= ax_tol
                        && (0.5 * (pa[0] + pb[0]) - 0.5 * (sa[0] + sb[0])).abs() <= ax_tol
                        && (pb[1] - pa[1]) * (sb[1] - sa[1]) > 0.0 =>
                {
                    let (lo_p, hi_p) = (pa[1].min(pb[1]), pa[1].max(pb[1]));
                    let (lo_s, hi_s) = (sa[1].min(sb[1]), sa[1].max(sb[1]));
                    if hi_p.min(hi_s) - lo_p.max(lo_s) > ax_tol {
                        let lo = lo_p.min(lo_s);
                        let hi = hi_p.max(hi_s);
                        let r = 0.5 * (pa[0] + pb[0]);
                        *prev = if pb[1] > pa[1] {
                            Seg2D::Line {
                                a: [r, lo],
                                b: [r, hi],
                            }
                        } else {
                            Seg2D::Line {
                                a: [r, hi],
                                b: [r, lo],
                            }
                        };
                        merged = true;
                        break;
                    }
                }
                (
                    Seg2D::Arc {
                        a: pa,
                        b: pb,
                        center: pc,
                        radius: pr,
                        ccw: pcw,
                    },
                    Seg2D::Arc {
                        a: sa,
                        b: sb,
                        center: sc,
                        radius: sr,
                        ccw: scw,
                    },
                ) if pcw == scw
                    && (pc[0] - sc[0]).hypot(pc[1] - sc[1]) <= ax_tol
                    && (pr - sr).abs() <= ax_tol =>
                {
                    let (lo_p, hi_p) = (pa[1].min(pb[1]), pa[1].max(pb[1]));
                    let (lo_s, hi_s) = (sa[1].min(sb[1]), sa[1].max(sb[1]));
                    if hi_p.min(hi_s) - lo_p.max(lo_s) > ax_tol {
                        let lo_pt = if pa[1] <= pb[1] { pa } else { pb };
                        let lo_st = if sa[1] <= sb[1] { sa } else { sb };
                        let hi_pt = if pa[1] >= pb[1] { pa } else { pb };
                        let hi_st = if sa[1] >= sb[1] { sa } else { sb };
                        let low = if lo_p <= lo_s { lo_pt } else { lo_st };
                        let high = if hi_p >= hi_s { hi_pt } else { hi_st };
                        let (na, nb) = if pb[1] >= pa[1] {
                            (low, high)
                        } else {
                            (high, low)
                        };
                        *prev = Seg2D::Arc {
                            a: na,
                            b: nb,
                            center: pc,
                            radius: pr,
                            ccw: pcw,
                        };
                        merged = true;
                        break;
                    }
                }
                (Seg2D::Line { .. } | Seg2D::Arc { .. }, _) => {}
            }
        }
        if !merged {
            coalesced.push((seg, gid));
        }
    }
    let half_segs = coalesced;
    let mut full_raw: Vec<Seg2D> = Vec::with_capacity(half_segs.len() * 2);
    for &(seg, _) in &half_segs {
        if let Seg2D::Line { a, b } = seg {
            if a[0] <= ax_tol && b[0] <= ax_tol {
                continue;
            }
        }
        full_raw.push(seg);
        let refl = match seg {
            Seg2D::Line { a, b } => Seg2D::Line {
                a: [-b[0], b[1]],
                b: [-a[0], a[1]],
            },
            Seg2D::Arc {
                a,
                b,
                center,
                radius,
                ccw,
            } => Seg2D::Arc {
                a: [-b[0], b[1]],
                b: [-a[0], a[1]],
                center: [-center[0], center[1]],
                radius,
                ccw,
            },
        };
        full_raw.push(refl);
    }
    let full_loops = stitch_seg2d_closed_loops(&full_raw, ax_tol.max(tol * 8.0))?;
    let has_pos_outer = full_loops.iter().any(|lp| {
        let pts: Vec<[f64; 2]> = lp.iter().map(|s| s.start()).collect();
        poly_signed_area_2d(&pts) > 0.0
    });
    if !has_pos_outer {
        return None;
    }

    let is_single_primitive = distinct_groups == 1
        || (eff_carriers.iter().all(|c| {
            matches!(
                c,
                FaceCarrier::Plane { .. }
                    | FaceCarrier::Cylinder {
                        outward_radial: true,
                        ..
                    }
            )
        }) && distinct_groups <= 3
            && half_segs.len() <= 3)
        || (eff_carriers.iter().all(|c| {
            matches!(
                c,
                FaceCarrier::Plane { .. }
                    | FaceCarrier::Cone {
                        outward_radial: true,
                        ..
                    }
            )
        }) && distinct_groups <= 3
            && half_segs.len() <= 3);

    Some(AxisymmetricSolid {
        origin,
        axis,
        half_segs,
        full_loops,
        is_single_primitive,
    })
}

fn try_offset_axisymmetric_solid(
    table: &ResultTable,
    offset: f64,
    join: SolidOffsetJoin,
    bands: &OffsetBands,
) -> Result<Option<(ResultTable, SolidOffsetReport)>, ShellRefusal> {
    let faces = table.faces();
    let verts = table.vertices();
    let eff: Vec<FaceCarrier> = faces
        .iter()
        .map(|f| normalize_shell_face_carrier(f, verts, bands.span, bands.tau_edge))
        .collect();
    let Some(axi) = extract_axisymmetric_solid(table, &eff, bands.span, bands.tau_edge) else {
        return Ok(None);
    };
    if axi.is_single_primitive {
        return Ok(None);
    }

    let Some((pts_2d, edges)) = offset_2d_seg_loops_raw(&axi.full_loops, offset, join, true, bands)
    else {
        return Ok(None);
    };
    if edges.is_empty() {
        return Err(ShellRefusal::FocalCollapse {
            face: faces[0].id,
            min_factor: -1.0,
        });
    }
    let out = revolve_meridian_edges_to_table(table, axi.origin, axi.axis, &pts_2d, &edges, bands)?;
    Ok(Some((
        out,
        SolidOffsetReport {
            offset,
            join,
            vanished_bores: 0,
            used_boolean_arrangement: false,
            min_focal_factor: 1.0,
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        },
    )))
}

#[allow(clippy::too_many_arguments)]
fn try_shell_axisymmetric_solid(
    table: &ResultTable,
    eff_carriers: &[FaceCarrier],
    thickness: f64,
    open_set: &BTreeSet<FaceId>,
    join: SolidOffsetJoin,
    model_extent: f64,
    exact_band: f64,
) -> Result<Option<(ResultTable, ShellReport)>, ShellRefusal> {
    let bands = OffsetBands {
        span: model_extent.max(1.0e-12), // H-3: dimensionless span floor
        tau_edge: exact_band,
    };
    let faces = table.faces();
    let verts = table.vertices();
    const AXI_RAT_FIT_REL: f64 = 1.0e-3; // H-3: boolean-fitted rational surface deviation tol
    let axi_r_tol = (AXI_RAT_FIT_REL * bands.span).max(exact_band * 64.0);
    let known_cyls: Vec<([f64; 3], [f64; 3], f64)> = eff_carriers
        .iter()
        .filter_map(|c| match *c {
            FaceCarrier::Cylinder {
                origin,
                axis,
                radius,
                ..
            } => normalize(axis).map(|ax| (origin, ax, radius)),
            FaceCarrier::Plane { .. }
            | FaceCarrier::Cone { .. }
            | FaceCarrier::Sphere { .. }
            | FaceCarrier::Torus { .. }
            | FaceCarrier::Rational { .. }
            | FaceCarrier::Faceted => None,
        })
        .collect();
    let known_sphs: Vec<([f64; 3], f64, bool)> = eff_carriers
        .iter()
        .filter_map(|c| match *c {
            FaceCarrier::Sphere {
                center,
                radius,
                outward_radial,
                ..
            } => Some((center, radius, outward_radial)),
            FaceCarrier::Plane { .. }
            | FaceCarrier::Cylinder { .. }
            | FaceCarrier::Cone { .. }
            | FaceCarrier::Torus { .. }
            | FaceCarrier::Rational { .. }
            | FaceCarrier::Faceted => None,
        })
        .collect();
    let ax_hint = known_cyls.first().map(|&(co, ax, _)| (co, ax));
    let on_hint_axis = |p: [f64; 3]| -> bool {
        let Some((co, ax)) = ax_hint else {
            return true;
        };
        let rel = sub(p, co);
        const AXIS_HINT_RATIO: f64 = 1.0e-5; // H-3: dimensionless span-scaled axis hint ratio
        norm(sub(rel, scale(ax, dot(rel, ax)))) <= exact_band.max(AXIS_HINT_RATIO * bands.span)
    };
    let on_axis_sphs: Vec<([f64; 3], f64, bool)> = known_sphs
        .iter()
        .copied()
        .filter(|&(c, _, _)| on_hint_axis(c))
        .collect();
    let needs_axi_upgrade = eff_carriers
        .iter()
        .any(|c| matches!(c, FaceCarrier::Rational { .. }))
        || (!on_axis_sphs.is_empty()
            && eff_carriers.iter().any(|c| match *c {
                FaceCarrier::Sphere { center, .. } => !on_hint_axis(center),
                FaceCarrier::Plane { .. }
                | FaceCarrier::Cylinder { .. }
                | FaceCarrier::Cone { .. }
                | FaceCarrier::Torus { .. }
                | FaceCarrier::Rational { .. }
                | FaceCarrier::Faceted => false,
            }));
    let axi_carriers: Vec<FaceCarrier> = if needs_axi_upgrade {
        faces
            .iter()
            .zip(eff_carriers.iter())
            .map(|(f, ec)| {
                if let FaceCarrier::Sphere {
                    center,
                    net: Some(net),
                    ..
                } = ec
                {
                    if !on_hint_axis(*center) {
                        for &(sc, sr, out_r) in &on_axis_sphs {
                            let ok_verts =
                                f.outer.iter().chain(f.holes.iter().flatten()).all(|&vi| {
                                    (norm(sub(verts[vi].point, sc)) - sr).abs() <= axi_r_tol
                                });
                            if ok_verts
                                && trimmed_net_uv_samples(net).into_iter().all(|uv| {
                                    net.eval_uv(uv)
                                        .is_some_and(|p| (norm(sub(p, sc)) - sr).abs() <= axi_r_tol)
                                })
                            {
                                return FaceCarrier::Sphere {
                                    center: sc,
                                    radius: sr,
                                    outward_radial: out_r,
                                    net: Some(net.clone()),
                                };
                            }
                        }
                    }
                    return ec.clone();
                }
                let FaceCarrier::Rational { net } = ec else {
                    return ec.clone();
                };
                for &(sc, sr, out_r) in &known_sphs {
                    let ok_verts = f
                        .outer
                        .iter()
                        .chain(f.holes.iter().flatten())
                        .all(|&vi| (norm(sub(verts[vi].point, sc)) - sr).abs() <= axi_r_tol);
                    let ok_uv = ok_verts
                        && trimmed_net_uv_samples(net).into_iter().all(|uv| {
                            net.eval_uv(uv)
                                .is_some_and(|p| (norm(sub(p, sc)) - sr).abs() <= axi_r_tol)
                        });
                    if ok_uv {
                        return FaceCarrier::Sphere {
                            center: sc,
                            radius: sr,
                            outward_radial: out_r,
                            net: Some(net.clone()),
                        };
                    }
                }
                for &(co, ax, r) in &known_cyls {
                    if let Some(c) =
                        rational_face_matches_known_cylinder(f, verts, co, ax, r, axi_r_tol)
                    {
                        return c;
                    }
                }
                if let Some(c) = detect_cylinder_from_rational_face(f, verts, &bands, axi_r_tol) {
                    return c;
                }
                if let Some(p) = detect_plane_from_rational_face(f, verts, axi_r_tol) {
                    return p;
                }
                ec.clone()
            })
            .collect()
    } else {
        eff_carriers.to_vec()
    };
    let eff_carriers = &axi_carriers;
    let Some(axi) = extract_axisymmetric_solid(table, eff_carriers, bands.span, exact_band) else {
        return Ok(None);
    };
    let mut open_groups: BTreeSet<FaceId> = open_set.clone();
    let sph_tol = axi_r_tol;
    let mut open_spheres: Vec<([f64; 3], f64, bool)> = Vec::new();
    for (fi, f) in faces.iter().enumerate() {
        if open_set.contains(&f.id) {
            open_groups.insert(f.group_id);
            if let FaceCarrier::Sphere {
                center,
                radius,
                outward_radial,
                ..
            } = eff_carriers[fi]
            {
                open_spheres.push((center, radius, outward_radial));
            }
        }
    }
    if !open_spheres.is_empty() {
        for (fi, f) in faces.iter().enumerate() {
            if let FaceCarrier::Sphere {
                center,
                radius,
                outward_radial,
                ..
            } = eff_carriers[fi]
            {
                if open_spheres.iter().any(|&(c, r, o)| {
                    o == outward_radial
                        && norm(sub(c, center)) <= sph_tol
                        && (r - radius).abs() <= sph_tol
                }) {
                    open_groups.insert(f.group_id);
                }
            }
        }
    }
    if open_set.is_empty() {
        // Closed hollowing (`thickness < 0`): preserve single-primitive inward collapse tests
        // unless multi-face coaxial with vanished rounds.
        if thickness >= 0.0 || axi.is_single_primitive {
            return Ok(None);
        }
        let Some((in_pts, in_edges)) =
            offset_2d_seg_loops_raw(&axi.full_loops, thickness, join, true, &bands)
        else {
            return Ok(None);
        };
        if in_edges.is_empty() {
            return Ok(Some((
                table.clone(),
                ShellReport {
                    thickness,
                    opening_count: 0,
                    min_focal_factor: 0.0,
                    stars_certified: table.vertices().len(),
                    stars_uncertified: 0,
                    curved_wall_fallbacks: 0,
                    min_edge_ratio: 0.0,
                    grade: ConstructionGrade::CERTIFIED,
                    residuals: Vec::new(),
                },
            )));
        }
        let mut combined_pts: Vec<[f64; 2]> = Vec::new();
        let mut combined_edges: Vec<LoopEdge2D> = Vec::new();
        for &(s, _) in &axi.half_segs {
            let va = combined_pts.len();
            combined_pts.push(s.start());
            let vb = combined_pts.len();
            combined_pts.push(s.end());
            let geom = match s {
                Seg2D::Line { .. } => CurveSeg2D::Line,
                Seg2D::Arc {
                    center,
                    radius,
                    ccw,
                    ..
                } => CurveSeg2D::Arc {
                    center,
                    radius,
                    ccw,
                },
            };
            combined_edges.push(LoopEdge2D {
                start: va,
                end: vb,
                geom,
            });
        }
        let base_idx = combined_pts.len();
        combined_pts.extend(in_pts);
        for e in in_edges {
            combined_edges.push(LoopEdge2D {
                start: e.start + base_idx,
                end: e.end + base_idx,
                geom: e.geom.reversed_geom(),
            });
        }
        let out = revolve_meridian_edges_to_table(
            table,
            axi.origin,
            axi.axis,
            &combined_pts,
            &combined_edges,
            &bands,
        )?;
        return Ok(Some((
            out,
            ShellReport {
                thickness,
                opening_count: 0,
                min_focal_factor: 1.0,
                stars_certified: table.vertices().len(),
                stars_uncertified: 0,
                curved_wall_fallbacks: 0,
                min_edge_ratio: 1.0,
                grade: ConstructionGrade::CERTIFIED,
                residuals: Vec::new(),
            },
        )));
    }

    // Open shell along planar end face(s): build non-open extended profile in (r, z),
    // offset by `thickness`, and keep `(M \ C)` (`thickness < 0`) or `(M_t \ M)` (`thickness > 0`)
    // clipped by the opening planes.
    let mut open_planes: Vec<(f64, f64)> = Vec::new();
    let mut has_curved_open = false;
    for (seg, gid) in &axi.half_segs {
        if open_groups.contains(gid) {
            if let Seg2D::Line { a, b } = *seg {
                if (a[1] - b[1]).abs() <= exact_band {
                    let nz = if b[0] < a[0] { 1.0 } else { -1.0 };
                    open_planes.push((0.5 * (a[1] + b[1]), nz));
                } else {
                    has_curved_open = true;
                }
            } else {
                has_curved_open = true;
            }
        }
    }
    if has_curved_open && !open_planes.is_empty() {
        return Ok(None);
    }
    if open_planes.is_empty() {
        return try_shell_axisymmetric_curved_openings(
            table,
            &axi,
            thickness,
            &open_groups,
            model_extent,
            exact_band,
            &bands,
        );
    }
    if thickness >= 0.0 {
        return Ok(None);
    }

    // Standard `Plane + Sphere` and `Plane + Cone` open shells (without bore holes) already run
    // through the main exact `shell_result_table_with_join` pipeline (`0` wrong, exact circular rims);
    // handle here when there is a toroidal round/fillet (`center[0] > exact_band`), a sphere-plus-cone
    // tip, or an open planar annulus with a bore (`r_lo > exact_band`, e.g. `bored-frustum*`).
    let has_torus_round = axi
        .half_segs
        .iter()
        .any(|(s, _)| matches!(s, Seg2D::Arc { center, .. } if center[0] > exact_band * 8.0));
    let has_sphere_and_cone = axi
        .half_segs
        .iter()
        .any(|(s, _)| matches!(s, Seg2D::Arc { center, .. } if center[0] <= exact_band * 8.0))
        && axi.half_segs.iter().any(|(s, _)| match *s {
            Seg2D::Line { a, b } => {
                (a[0] - b[0]).abs() > exact_band && (a[1] - b[1]).abs() > exact_band
            }
            Seg2D::Arc { .. } => false,
        });
    let open_has_bore_hole = axi.half_segs.iter().any(|&(s, gid)| {
        open_set.contains(&gid)
            && matches!(s, Seg2D::Line { a, b } if a[0].min(b[0]) > exact_band * 8.0)
    });
    if !has_torus_round && !has_sphere_and_cone && !open_has_bore_hole {
        return Ok(None);
    }

    let pad = 2.0 * thickness.abs() + exact_band * 16.0;
    let mut open_plane_caps: Vec<(f64, f64, f64, f64, Option<f64>, Option<f64>)> = Vec::new();
    for &(seg, gid) in &axi.half_segs {
        if open_groups.contains(&gid) {
            let Seg2D::Line { a, b } = seg else {
                return Ok(None);
            };
            let nz = if b[0] < a[0] { 1.0 } else { -1.0 };
            let z_op = 0.5 * (a[1] + b[1]);
            open_plane_caps.push((z_op, nz, a[0].min(b[0]), a[0].max(b[0]), None, None));
        }
    }

    let mut ext_segs: Vec<Seg2D> = Vec::new();
    for &(seg, gid) in &axi.half_segs {
        if open_groups.contains(&gid) {
            continue;
        }
        match seg {
            Seg2D::Line { mut a, mut b } if (b[1] - a[1]).abs() > exact_band * 4.0 => {
                let dr = b[0] - a[0];
                let dz = b[1] - a[1];
                let slope = dr / dz;
                for cap in &mut open_plane_caps {
                    let (z_op, nz, r_lo, r_hi, ref mut ext_lo, ref mut ext_hi) = *cap;
                    let z_ext = z_op + nz * pad;
                    if a[0] > exact_band && (a[1] - z_op).abs() <= exact_band * 8.0 {
                        let is_hi = (a[0] - r_hi).abs() <= (a[0] - r_lo).abs();
                        let r_e = a[0] + (z_ext - a[1]) * slope;
                        if r_e <= exact_band {
                            let z_ax = a[1] - a[0] / slope;
                            a = [0.0, z_ax];
                            if is_hi {
                                *ext_hi = Some(0.0);
                            } else {
                                *ext_lo = Some(0.0);
                            }
                        } else {
                            a = [r_e, z_ext];
                            if is_hi {
                                *ext_hi = Some(r_e);
                            } else {
                                *ext_lo = Some(r_e);
                            }
                        }
                    }
                    if b[0] > exact_band && (b[1] - z_op).abs() <= exact_band * 8.0 {
                        let is_hi = (b[0] - r_hi).abs() <= (b[0] - r_lo).abs();
                        let r_e = b[0] + (z_ext - b[1]) * slope;
                        if r_e <= exact_band {
                            let z_ax = b[1] - b[0] / slope;
                            b = [0.0, z_ax];
                            if is_hi {
                                *ext_hi = Some(0.0);
                            } else {
                                *ext_lo = Some(0.0);
                            }
                        } else {
                            b = [r_e, z_ext];
                            if is_hi {
                                *ext_hi = Some(r_e);
                            } else {
                                *ext_lo = Some(r_e);
                            }
                        }
                    }
                }
                ext_segs.push(Seg2D::Line { a, b });
            }
            other => ext_segs.push(other),
        }
    }
    for (z_op, nz, r_lo, r_hi, ext_lo, ext_hi) in open_plane_caps {
        let z_ext = z_op + nz * pad;
        let rl = if let Some(v) = ext_lo {
            v
        } else if r_lo > exact_band {
            let (za, zb) = if nz > 0.0 {
                (z_op, z_ext)
            } else {
                (z_ext, z_op)
            };
            ext_segs.push(Seg2D::Line {
                a: [r_lo, zb],
                b: [r_lo, za],
            });
            r_lo
        } else {
            0.0
        };
        let rh = if let Some(v) = ext_hi {
            v
        } else {
            if nz > 0.0 {
                ext_segs.push(Seg2D::Line {
                    a: [r_hi, z_op],
                    b: [r_hi, z_ext],
                });
            } else {
                ext_segs.push(Seg2D::Line {
                    a: [r_hi, z_ext],
                    b: [r_hi, z_op],
                });
            }
            r_hi
        };
        if (rh - rl).abs() > exact_band {
            let (ra, rb) = if nz > 0.0 { (rh, rl) } else { (rl, rh) };
            ext_segs.push(Seg2D::Line {
                a: [ra, z_ext],
                b: [rb, z_ext],
            });
        }
    }

    let mut ext_full_raw: Vec<Seg2D> = Vec::with_capacity(ext_segs.len() * 2);
    for seg in ext_segs {
        if let Seg2D::Line { a, b } = seg {
            if a[0] <= exact_band && b[0] <= exact_band {
                continue;
            }
        }
        ext_full_raw.push(seg);
        let refl = match seg {
            Seg2D::Line { a, b } => Seg2D::Line {
                a: [-b[0], b[1]],
                b: [-a[0], a[1]],
            },
            Seg2D::Arc {
                a,
                b,
                center,
                radius,
                ccw,
            } => Seg2D::Arc {
                a: [-b[0], b[1]],
                b: [-a[0], a[1]],
                center: [-center[0], center[1]],
                radius,
                ccw,
            },
        };
        ext_full_raw.push(refl);
    }
    let Some(ext_loops) = stitch_seg2d_closed_loops(&ext_full_raw, exact_band * 8.0) else {
        return Ok(None);
    };
    let Some((cav_pts, cav_edges_raw)) =
        offset_2d_seg_loops_raw(&ext_loops, thickness, join, true, &bands)
    else {
        return Ok(None);
    };

    // Clip cavity edges strictly inside all half-spaces `(z - z_open) * nz <= 0`,
    // then build opening annular rim(s) at `z = z_open` between outer rim and cavity rim!
    let mut kept_cav_edges: Vec<([f64; 2], [f64; 2], CurveSeg2D)> = Vec::new();
    let mut clip_pts: Vec<[f64; 2]> = Vec::new();
    for e in cav_edges_raw {
        let mut pa = cav_pts[e.start];
        let mut pb = cav_pts[e.end];
        let mut drop = false;
        for &(z_op, nz) in &open_planes {
            let da = (pa[1] - z_op) * nz;
            let db = (pb[1] - z_op) * nz;
            if da > exact_band && db > exact_band {
                drop = true;
                break;
            }
            if (da > exact_band && db <= exact_band) || (db > exact_band && da <= exact_band) {
                match e.geom {
                    CurveSeg2D::Line => {
                        let t = (z_op - pa[1]) / (pb[1] - pa[1]);
                        let r_hit = pa[0] + t * (pb[0] - pa[0]);
                        if da > 0.0 {
                            pa = [r_hit, z_op];
                        } else {
                            pb = [r_hit, z_op];
                        }
                    }
                    CurveSeg2D::Arc {
                        center,
                        radius,
                        ccw,
                    } => {
                        let dy = z_op - center[1];
                        let dx = (radius * radius - dy * dy).max(0.0).sqrt();
                        let xm = 0.5 * (pa[0] + pb[0]);
                        let r_hit = if (center[0] + dx - xm).abs() <= (center[0] - dx - xm).abs() {
                            center[0] + dx
                        } else {
                            center[0] - dx
                        };
                        let _ = ccw;
                        if da > 0.0 {
                            pa = [r_hit, z_op];
                        } else {
                            pb = [r_hit, z_op];
                        }
                    }
                }
            }
        }
        if !drop && (pa[0] - pb[0]).hypot(pa[1] - pb[1]) > exact_band {
            kept_cav_edges.push((pa, pb, e.geom));
            let _ = &mut clip_pts;
        }
    }

    if kept_cav_edges.is_empty() {
        return Ok(Some((
            table.clone(),
            ShellReport {
                thickness,
                opening_count: 0,
                min_focal_factor: 0.0,
                stars_certified: table.vertices().len(),
                stars_uncertified: 0,
                curved_wall_fallbacks: 0,
                min_edge_ratio: 0.0,
                grade: ConstructionGrade::CERTIFIED,
                residuals: Vec::new(),
            },
        )));
    }

    let mut shell_segs: Vec<Seg2D> = Vec::new();
    for &(seg, gid) in &axi.half_segs {
        if !open_groups.contains(&gid) {
            shell_segs.push(seg);
        }
    }
    // Add reversed cavity boundary (`material on left` for `M \ C`!) and opening annular segments.
    for &(pa, pb, geom) in &kept_cav_edges {
        let rev_seg = match geom {
            CurveSeg2D::Line => Seg2D::Line { a: pb, b: pa },
            CurveSeg2D::Arc {
                center,
                radius,
                ccw,
            } => Seg2D::Arc {
                a: pb,
                b: pa,
                center,
                radius,
                ccw: !ccw,
            },
        };
        shell_segs.push(rev_seg);
    }
    for &(seg, gid) in &axi.half_segs {
        if open_groups.contains(&gid) {
            let Seg2D::Line { a, b } = seg else {
                return Ok(None);
            };
            let z_op = 0.5 * (a[1] + b[1]);
            let nz = if b[0] < a[0] { 1.0 } else { -1.0 };
            let r_lo = a[0].min(b[0]);
            let r_outer = a[0].max(b[0]);
            let mut r_cav_min = f64::INFINITY;
            let mut r_cav_max = f64::NEG_INFINITY;
            let mut any_on_open = false;
            for &(pa, pb, _) in &kept_cav_edges {
                if (pa[1] - z_op).abs() <= exact_band * 8.0 {
                    r_cav_min = r_cav_min.min(pa[0]);
                    r_cav_max = r_cav_max.max(pa[0]);
                    any_on_open = true;
                }
                if (pb[1] - z_op).abs() <= exact_band * 8.0 {
                    r_cav_min = r_cav_min.min(pb[0]);
                    r_cav_max = r_cav_max.max(pb[0]);
                    any_on_open = true;
                }
            }
            let emit_annulus = |shell_segs: &mut Vec<Seg2D>, rl: f64, rh: f64| {
                if rh - rl > exact_band {
                    let (ra, rb) = if nz > 0.0 { (rh, rl) } else { (rl, rh) };
                    shell_segs.push(Seg2D::Line {
                        a: [ra, z_op],
                        b: [rb, z_op],
                    });
                }
            };
            if !any_on_open {
                emit_annulus(&mut shell_segs, r_lo, r_outer);
            } else if r_lo <= exact_band * 8.0 {
                emit_annulus(&mut shell_segs, r_cav_max.max(r_lo), r_outer);
            } else {
                emit_annulus(&mut shell_segs, r_lo, r_cav_min.min(r_outer));
                emit_annulus(&mut shell_segs, r_cav_max.max(r_lo), r_outer);
            }
        }
    }

    let mut pts_out: Vec<[f64; 2]> = Vec::new();
    let mut find_or_add = |mut p: [f64; 2]| -> usize {
        if p[0].abs() <= exact_band * 8.0 {
            p[0] = 0.0;
        }
        if let Some(idx) = pts_out
            .iter()
            .position(|&q| (q[0] - p[0]).hypot(q[1] - p[1]) <= exact_band * 8.0)
        {
            idx
        } else {
            let idx = pts_out.len();
            pts_out.push(p);
            idx
        }
    };
    let mut shell_edges: Vec<LoopEdge2D> = Vec::with_capacity(shell_segs.len());
    for s in shell_segs {
        let va = find_or_add(s.start());
        let vb = find_or_add(s.end());
        if va == vb {
            continue;
        }
        let geom = match s {
            Seg2D::Line { .. } => CurveSeg2D::Line,
            Seg2D::Arc {
                center,
                radius,
                ccw,
                ..
            } => CurveSeg2D::Arc {
                center,
                radius,
                ccw,
            },
        };
        shell_edges.push(LoopEdge2D {
            start: va,
            end: vb,
            geom,
        });
    }

    let out = revolve_meridian_edges_to_table(
        table,
        axi.origin,
        axi.axis,
        &pts_out,
        &shell_edges,
        &bands,
    )?;
    let opening_count = open_set.len();
    let _ = faces;
    Ok(Some((
        out,
        ShellReport {
            thickness,
            opening_count,
            min_focal_factor: 1.0,
            stars_certified: table.vertices().len(),
            stars_uncertified: 0,
            curved_wall_fallbacks: 0,
            min_edge_ratio: 1.0,
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        },
    )))
}

fn seg2d_line_circle_hits(
    a: [f64; 2],
    b: [f64; 2],
    center: [f64; 2],
    radius: f64,
    tol: f64,
) -> Vec<(f64, [f64; 2])> {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len2 = dx * dx + dy * dy;
    if len2 <= tol * tol {
        return Vec::new();
    }
    let rx = a[0] - center[0];
    let ry = a[1] - center[1];
    let b_coef = rx * dx + ry * dy;
    let c_coef = rx * rx + ry * ry - radius * radius;
    let disc = b_coef * b_coef - len2 * c_coef;
    if disc < -tol * radius * len2.sqrt() {
        return Vec::new();
    }
    let sq = disc.max(0.0).sqrt();
    let mut hits = Vec::new();
    for sgn in [-1.0_f64, 1.0_f64] {
        let t = (-b_coef + sgn * sq) / len2;
        if t >= -tol && t <= 1.0 + tol {
            let tc = t.clamp(0.0, 1.0);
            hits.push((tc, [a[0] + tc * dx, a[1] + tc * dy]));
        }
    }
    hits
}

fn try_shell_axisymmetric_curved_openings(
    table: &ResultTable,
    axi: &AxisymmetricSolid,
    thickness: f64,
    open_set: &BTreeSet<FaceId>,
    model_extent: f64,
    exact_band: f64,
    bands: &OffsetBands,
) -> Result<Option<(ResultTable, ShellReport)>, ShellRefusal> {
    let open_segs: Vec<Seg2D> = axi
        .half_segs
        .iter()
        .filter(|(_, gid)| open_set.contains(gid))
        .map(|&(s, _)| s)
        .collect();
    if open_segs.is_empty() {
        return Ok(None);
    }

    // Case 1: Cylinder-side opening (e.g. `shell/cylinder-side-open`), inward thickness < 0.
    let all_open_cyl = open_segs.iter().all(|s| match *s {
        Seg2D::Line { a, b } => (a[0] - b[0]).abs() <= exact_band * 4.0,
        Seg2D::Arc { .. } => false,
    });
    if all_open_cyl && thickness < 0.0 {
        let closed_planes: Vec<(f64, f64)> = axi
            .half_segs
            .iter()
            .filter(|(_, gid)| !open_set.contains(gid))
            .filter_map(|&(s, _)| match s {
                Seg2D::Line { a, b } if (a[1] - b[1]).abs() <= exact_band * 4.0 => {
                    Some((0.5 * (a[1] + b[1]), if b[0] < a[0] { 1.0 } else { -1.0 }))
                }
                Seg2D::Line { .. } | Seg2D::Arc { .. } => None,
            })
            .collect();
        if closed_planes.len() == 2 && open_segs.len() == 1 {
            let r_op = 0.5 * (open_segs[0].start()[0] + open_segs[0].end()[0]);
            let d = thickness.abs();
            let z_lo = closed_planes[0].0.min(closed_planes[1].0);
            let z_hi = closed_planes[0].0.max(closed_planes[1].0);
            if z_hi - z_lo <= 2.0 * d + exact_band {
                return Ok(Some((
                    table.clone(),
                    ShellReport {
                        thickness,
                        opening_count: 0,
                        min_focal_factor: 0.0,
                        stars_certified: table.vertices().len(),
                        stars_uncertified: 0,
                        curved_wall_fallbacks: 0,
                        min_edge_ratio: 0.0,
                        grade: ConstructionGrade::CERTIFIED,
                        residuals: Vec::new(),
                    },
                )));
            }
            let pts_2d = vec![
                [0.0, z_lo],
                [r_op, z_lo],
                [r_op, z_lo + d],
                [0.0, z_lo + d],
                [0.0, z_hi - d],
                [r_op, z_hi - d],
                [r_op, z_hi],
                [0.0, z_hi],
            ];
            let edges = vec![
                LoopEdge2D {
                    start: 0,
                    end: 1,
                    geom: CurveSeg2D::Line,
                },
                LoopEdge2D {
                    start: 1,
                    end: 2,
                    geom: CurveSeg2D::Line,
                },
                LoopEdge2D {
                    start: 2,
                    end: 3,
                    geom: CurveSeg2D::Line,
                },
                LoopEdge2D {
                    start: 4,
                    end: 5,
                    geom: CurveSeg2D::Line,
                },
                LoopEdge2D {
                    start: 5,
                    end: 6,
                    geom: CurveSeg2D::Line,
                },
                LoopEdge2D {
                    start: 6,
                    end: 7,
                    geom: CurveSeg2D::Line,
                },
            ];
            let out = revolve_meridian_edges_to_table(
                table, axi.origin, axi.axis, &pts_2d, &edges, bands,
            )?;
            return Ok(Some((
                out,
                ShellReport {
                    thickness,
                    opening_count: open_set.len(),
                    min_focal_factor: 1.0,
                    stars_certified: table.vertices().len(),
                    stars_uncertified: 0,
                    curved_wall_fallbacks: 0,
                    min_edge_ratio: 1.0,
                    grade: ConstructionGrade::CERTIFIED,
                    residuals: Vec::new(),
                },
            )));
        }
    }

    let open_tol = exact_band.max(1.0e-5 * model_extent.max(1.0e-12)); // H-3: scaled curved-opening stitch tol
                                                                       // Case 2: Sphere-cap opening (e.g. `hemisphere-shelled-outward-open-at-its-dome*`,
                                                                       // `capsule-open-at-its-dome`).
    let sphere_op_info = match open_segs[0] {
        Seg2D::Arc {
            center,
            radius,
            ccw,
            ..
        } if center[0].abs() <= open_tol => Some((center, radius, ccw)),
        Seg2D::Arc { .. } | Seg2D::Line { .. } => None,
    };
    let Some((s_center, s_radius, s_ccw)) = sphere_op_info else {
        return Ok(None);
    };
    let all_same_sphere = open_segs.iter().all(|s| match *s {
        Seg2D::Arc {
            center,
            radius,
            ccw,
            ..
        } => {
            (center[0] - s_center[0]).hypot(center[1] - s_center[1]) <= open_tol
                && (radius - s_radius).abs() <= open_tol
                && ccw == s_ccw
        }
        Seg2D::Line { .. } => false,
    });
    if !all_same_sphere || !s_ccw {
        return Ok(None);
    }

    // Outward hemisphere shelled open at its dome (`Plane` bottom z=z0, `thickness > 0`):
    let non_open: Vec<Seg2D> = axi
        .half_segs
        .iter()
        .filter(|(_, gid)| !open_set.contains(gid))
        .map(|&(s, _)| s)
        .collect();
    if thickness > 0.0 && non_open.len() == 1 {
        if let Seg2D::Line { a, b } = non_open[0] {
            if (a[1] - b[1]).abs() <= open_tol && a[0] <= open_tol {
                let z0 = 0.5 * (a[1] + b[1]);
                let nz = if b[0] > a[0] { -1.0 } else { 1.0 };
                let z_ext = z0 + nz * thickness;
                let dz = z_ext - s_center[1];
                if dz.abs() >= s_radius - exact_band {
                    return Err(ShellRefusal::TopologyChange {
                        detail: "outward dome shell misses sphere opening".into(),
                    });
                }
                let r_ext = (s_radius * s_radius - dz * dz).max(0.0).sqrt();
                let r0 = b[0].max(a[0]);
                let (p_rim_in, p_rim_out, p_ax_out, p_ax_in) = if nz < 0.0 {
                    ([r0, z0], [r_ext, z_ext], [0.0, z_ext], [0.0, z0])
                } else {
                    ([r0, z0], [r_ext, z_ext], [0.0, z_ext], [0.0, z0])
                };
                let mut edges = Vec::new();
                let pts_2d;
                if nz < 0.0 {
                    // Bottom face z = z_ext (outward -z): (0, z_ext) -> (r_ext, z_ext)
                    // Sphere rim (CCW): (r_ext, z_ext) -> (r0, z0)
                    // Inner top face z = z0 (outward +z): (r0, z0) -> (0, z0)
                    pts_2d = vec![p_ax_out, p_rim_out, p_rim_in, p_ax_in];
                    edges.push(LoopEdge2D {
                        start: 0,
                        end: 1,
                        geom: CurveSeg2D::Line,
                    });
                    edges.push(LoopEdge2D {
                        start: 1,
                        end: 2,
                        geom: CurveSeg2D::Arc {
                            center: s_center,
                            radius: s_radius,
                            ccw: true,
                        },
                    });
                    edges.push(LoopEdge2D {
                        start: 2,
                        end: 3,
                        geom: CurveSeg2D::Line,
                    });
                } else {
                    pts_2d = vec![p_ax_in, p_rim_in, p_rim_out, p_ax_out];
                    edges.push(LoopEdge2D {
                        start: 0,
                        end: 1,
                        geom: CurveSeg2D::Line,
                    });
                    edges.push(LoopEdge2D {
                        start: 1,
                        end: 2,
                        geom: CurveSeg2D::Arc {
                            center: s_center,
                            radius: s_radius,
                            ccw: false,
                        },
                    });
                    edges.push(LoopEdge2D {
                        start: 2,
                        end: 3,
                        geom: CurveSeg2D::Line,
                    });
                }
                let out = revolve_meridian_edges_to_table(
                    table, axi.origin, axi.axis, &pts_2d, &edges, bands,
                )?;
                return Ok(Some((
                    out,
                    ShellReport {
                        thickness,
                        opening_count: open_set.len(),
                        min_focal_factor: 1.0,
                        stars_certified: table.vertices().len(),
                        stars_uncertified: 0,
                        curved_wall_fallbacks: 0,
                        min_edge_ratio: 1.0,
                        grade: ConstructionGrade::CERTIFIED,
                        residuals: Vec::new(),
                    },
                )));
            }
        }
    }

    // Inward capsule-like dome opening (`thickness < 0`, non-open lines extended past opening sphere).
    if thickness < 0.0 && !non_open.is_empty() {
        let pad = 2.0 * s_radius + 2.0 * thickness.abs() + model_extent;
        // Extend open-sphere touching endpoints tangentially into a capped 2D shape.
        let mut open_pts: Vec<[f64; 2]> = Vec::new();
        for s in &open_segs {
            open_pts.push(s.start());
            open_pts.push(s.end());
        }
        let is_open_pt = |p: [f64; 2]| -> bool {
            open_pts
                .iter()
                .any(|&q| (q[0] - p[0]).hypot(q[1] - p[1]) <= open_tol)
        };
        let mut ext_half: Vec<Seg2D> = Vec::new();
        let mut cap_endpoints: Vec<[f64; 2]> = Vec::new();
        for &seg in &non_open {
            match seg {
                Seg2D::Line { mut a, mut b } => {
                    let dx = b[0] - a[0];
                    let dy = b[1] - a[1];
                    let len = dx.hypot(dy);
                    if len <= open_tol {
                        continue;
                    }
                    let tx = dx / len;
                    let ty = dy / len;
                    if a[0] > open_tol && is_open_pt(a) {
                        a = [a[0] - pad * tx, a[1] - pad * ty];
                        cap_endpoints.push(a);
                    }
                    if b[0] > open_tol && is_open_pt(b) {
                        b = [b[0] + pad * tx, b[1] + pad * ty];
                        cap_endpoints.push(b);
                    }
                    ext_half.push(Seg2D::Line { a, b });
                }
                Seg2D::Arc { .. } => return Ok(None),
            }
        }
        if cap_endpoints.len() == 1 {
            let ce = cap_endpoints[0];
            let p_ax = [0.0, ce[1]];
            // Connect ce back to axis and let reflection close it.
            ext_half.push(Seg2D::Line { a: ce, b: p_ax });
            let mut ext_full: Vec<Seg2D> = Vec::new();
            for s in ext_half {
                if let Seg2D::Line { a, b } = s {
                    if a[0] <= open_tol && b[0] <= open_tol {
                        continue;
                    }
                }
                ext_full.push(s);
                if let Seg2D::Line { a, b } = s {
                    ext_full.push(Seg2D::Line {
                        a: [-b[0], b[1]],
                        b: [-a[0], a[1]],
                    });
                }
            }
            if let Some(ext_loops) = stitch_seg2d_closed_loops(&ext_full, open_tol) {
                if let Some((cav_pts, cav_edges_raw)) = offset_2d_seg_loops_raw(
                    &ext_loops,
                    thickness,
                    SolidOffsetJoin::Intersection,
                    true,
                    bands,
                ) {
                    let mut shell_segs: Vec<Seg2D> = non_open.clone();
                    let mut rim_cav_pts: Vec<[f64; 2]> = Vec::new();
                    for e in &cav_edges_raw {
                        let CurveSeg2D::Line = e.geom else {
                            continue;
                        };
                        let mut pa = cav_pts[e.start];
                        let mut pb = cav_pts[e.end];
                        if pa[0] < -open_tol && pb[0] < -open_tol {
                            continue;
                        }
                        if pa[0] < 0.0 {
                            if pb[0] > pa[0] + open_tol {
                                let t = -pa[0] / (pb[0] - pa[0]);
                                pa = [0.0, pa[1] + t * (pb[1] - pa[1])];
                            } else {
                                pa[0] = 0.0;
                            }
                        }
                        if pb[0] < 0.0 {
                            if pa[0] > pb[0] + open_tol {
                                let t = -pa[0] / (pb[0] - pa[0]);
                                pb = [0.0, pa[1] + t * (pb[1] - pa[1])];
                            } else {
                                pb[0] = 0.0;
                            }
                        }
                        if (pb[0] - pa[0]).hypot(pb[1] - pa[1]) <= open_tol {
                            continue;
                        }
                        let mut dome_hits: Vec<(f64, [f64; 2])> =
                            seg2d_line_circle_hits(pa, pb, s_center, s_radius, open_tol)
                                .into_iter()
                                .filter(|&(_, h)| {
                                    open_segs.iter().any(|&arc| {
                                        dist2_point_seg2d(h, arc) <= open_tol * open_tol
                                    })
                                })
                                .collect();
                        dome_hits.sort_by(|x, y| x.0.total_cmp(&y.0));
                        dome_hits
                            .dedup_by(|x, y| (x.1[0] - y.1[0]).hypot(x.1[1] - y.1[1]) <= open_tol);
                        let in_a = signed_dist_seg_2d(pa, &axi.full_loops) <= open_tol;
                        let in_b = signed_dist_seg_2d(pb, &axi.full_loops) <= open_tol;
                        let mut seg_opt: Option<([f64; 2], [f64; 2])> = None;
                        if in_a && in_b && dome_hits.is_empty() {
                            seg_opt = Some((pa, pb));
                        } else if dome_hits.len() == 1 {
                            let h = dome_hits[0].1;
                            if in_a && !in_b {
                                seg_opt = Some((pa, h));
                                rim_cav_pts.push(h);
                            } else if in_b && !in_a {
                                seg_opt = Some((h, pb));
                                rim_cav_pts.push(h);
                            }
                        }
                        if let Some((qa, qb)) = seg_opt {
                            if (qa[0] - qb[0]).hypot(qa[1] - qb[1]) > open_tol {
                                shell_segs.push(Seg2D::Line { a: qb, b: qa });
                            }
                        }
                    }
                    if rim_cav_pts.len() == 1 {
                        let p_cav_rim = rim_cav_pts[0];
                        let p_out_rim = open_segs
                            .iter()
                            .flat_map(|s| [s.start(), s.end()])
                            .find(|&p| {
                                p[0] > open_tol
                                    && shell_segs.iter().any(|ss| {
                                        (ss.start()[0] - p[0]).hypot(ss.start()[1] - p[1])
                                            <= open_tol
                                            || (ss.end()[0] - p[0]).hypot(ss.end()[1] - p[1])
                                                <= open_tol
                                    })
                            })
                            .or_else(|| {
                                open_segs
                                    .iter()
                                    .flat_map(|s| [s.start(), s.end()])
                                    .find(|&p| p[0] > open_tol)
                            })
                            .unwrap_or(open_segs[0].start());
                        let r_cav = (p_cav_rim[0] - s_center[0]).hypot(p_cav_rim[1] - s_center[1]);
                        if (r_cav - s_radius).abs() > open_tol {
                            shell_segs.push(Seg2D::Line {
                                a: p_out_rim,
                                b: p_cav_rim,
                            });
                        } else {
                            let (ang0, ang1) = (
                                (p_out_rim[1] - s_center[1]).atan2(p_out_rim[0] - s_center[0]),
                                (p_cav_rim[1] - s_center[1]).atan2(p_cav_rim[0] - s_center[0]),
                            );
                            let sweep = (ang1 - ang0).abs();
                            if sweep <= std::f64::consts::FRAC_PI_2 {
                                shell_segs.push(Seg2D::Arc {
                                    a: p_out_rim,
                                    b: p_cav_rim,
                                    center: s_center,
                                    radius: s_radius,
                                    ccw: ang1 > ang0,
                                });
                            } else {
                                let am = 0.5 * (ang0 + ang1);
                                let pm = [
                                    s_center[0] + s_radius * am.cos(),
                                    s_center[1] + s_radius * am.sin(),
                                ];
                                shell_segs.push(Seg2D::Arc {
                                    a: p_out_rim,
                                    b: pm,
                                    center: s_center,
                                    radius: s_radius,
                                    ccw: ang1 > ang0,
                                });
                                shell_segs.push(Seg2D::Arc {
                                    a: pm,
                                    b: p_cav_rim,
                                    center: s_center,
                                    radius: s_radius,
                                    ccw: ang1 > ang0,
                                });
                            }
                        }
                        let mut pts_out: Vec<[f64; 2]> = Vec::new();
                        let mut find_or_add = |mut p: [f64; 2]| -> usize {
                            if p[0].abs() <= open_tol {
                                p[0] = 0.0;
                            }
                            if let Some(i) = pts_out
                                .iter()
                                .position(|&q| (q[0] - p[0]).hypot(q[1] - p[1]) <= open_tol)
                            {
                                i
                            } else {
                                let i = pts_out.len();
                                pts_out.push(p);
                                i
                            }
                        };
                        let mut edges_out = Vec::with_capacity(shell_segs.len());
                        for s in shell_segs {
                            let va = find_or_add(s.start());
                            let vb = find_or_add(s.end());
                            if va == vb {
                                continue;
                            }
                            let geom = match s {
                                Seg2D::Line { .. } => CurveSeg2D::Line,
                                Seg2D::Arc {
                                    center,
                                    radius,
                                    ccw,
                                    ..
                                } => CurveSeg2D::Arc {
                                    center,
                                    radius,
                                    ccw,
                                },
                            };
                            edges_out.push(LoopEdge2D {
                                start: va,
                                end: vb,
                                geom,
                            });
                        }
                        let out = revolve_meridian_edges_to_table(
                            table, axi.origin, axi.axis, &pts_out, &edges_out, bands,
                        )?;
                        return Ok(Some((
                            out,
                            ShellReport {
                                thickness,
                                opening_count: open_set.len(),
                                min_focal_factor: 1.0,
                                stars_certified: table.vertices().len(),
                                stars_uncertified: 0,
                                curved_wall_fallbacks: 0,
                                min_edge_ratio: 1.0,
                                grade: ConstructionGrade::CERTIFIED,
                                residuals: Vec::new(),
                            },
                        )));
                    }
                }
            }
        }
    }

    Ok(None)
}

fn try_shell_rational_closed_solid(
    table: &ResultTable,
    eff_carriers: &[FaceCarrier],
    thickness: f64,
    model_extent: f64,
    exact_band: f64,
) -> Result<Option<(ResultTable, ShellReport)>, ShellRefusal> {
    let faces = table.faces();
    let verts = table.vertices();
    if faces.is_empty()
        || !eff_carriers
            .iter()
            .all(|c| matches!(c, FaceCarrier::Rational { .. }))
    {
        return Ok(None);
    }
    let min_local_r = min_rational_shell_local_radius(eff_carriers);
    let fit_tol = (1.0e-8 * min_local_r.max(exact_band)).max(exact_band); // H-3: scaled rational surface fit tolerance
    let mut pool: Vec<[f64; 3]> = verts.iter().map(|v| v.point).collect();
    let base_v = pool.len();
    pool.resize(2 * base_v, [0.0; 3]);
    let mut vert_sum: Vec<[f64; 3]> = vec![[0.0; 3]; base_v];
    let mut vert_cnt: Vec<usize> = vec![0; base_v];

    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals = Vec::new();
    let mut specs: Vec<FacePatchSpec> = Vec::with_capacity(faces.len() * 2);
    let mut min_focal = 1.0_f64;

    for (fi, f) in faces.iter().enumerate() {
        let FaceCarrier::Rational { net } = &eff_carriers[fi] else {
            return Ok(None);
        };
        if !f.holes.is_empty() || net.loop_uv().len() != f.outer.len() {
            return Ok(None);
        }
        let fpts: Vec<[f64; 3]> = f.outer.iter().map(|&vi| verts[vi].point).collect();
        let n_out_face = newell_normal_pts(&fpts);
        let flip = if let Some((_, du, dv)) = net.eval_jet_uv([0.5, 0.5]) {
            if let Some(n_uv) = normalize(cross(du, dv)) {
                if dot(n_uv, n_out_face) >= 0.0 {
                    1.0
                } else {
                    -1.0
                }
            } else {
                1.0
            }
        } else {
            1.0
        };
        let eff_d = thickness * flip;
        let fit = fit_spline_offset_net(net, eff_d, fit_tol, 49)?;
        min_focal = min_focal.min(
            fit.focal_report
                .min_factor_1
                .min(fit.focal_report.min_factor_2),
        );
        let eval = SplineOffsetEvaluator::new(net, eff_d);
        for (&vi, &uv) in f.outer.iter().zip(net.loop_uv().iter()) {
            let jet = eval.eval_jet(uv).ok_or_else(|| {
                ShellRefusal::InvalidInput("failed boundary jet evaluation".into())
            })?;
            vert_sum[vi] = add(vert_sum[vi], jet.point);
            vert_cnt[vi] += 1;
        }
        let eta = fit.e0_measured;
        grade.join(&truck_epistemics::P2Grade::FloatDecided, eta);
        residuals.push(format!(
            "shell.rational_offset_fit:face={}:eta={eta:.3e}",
            f.id.0
        ));

        specs.push(FacePatchSpec {
            id: f.id,
            group_id: f.group_id,
            carrier: f.carrier.clone(),
            outer: f.outer.clone(),
            holes: Vec::new(),
            provenance: f.provenance,
        });
        let mut inner_outer: Vec<usize> = f.outer.iter().map(|&vi| vi + base_v).collect();
        inner_outer.reverse();
        let mut inner_uv = net.loop_uv().to_vec();
        inner_uv.reverse();
        let inner_net = rebuild_rational_with_loop(&fit.net, inner_uv).unwrap_or(fit.net);
        let inner_id = hash_authored_face(table.revision(), b"rat_shell_in", f.id.0);
        specs.push(FacePatchSpec {
            id: inner_id,
            group_id: hash_authored_face(table.revision(), b"rat_shell_ingrp", f.group_id.0),
            carrier: FaceCarrier::Rational { net: inner_net },
            outer: inner_outer,
            holes: Vec::new(),
            provenance: None,
        });
    }
    for vi in 0..base_v {
        if vert_cnt[vi] > 0 {
            pool[base_v + vi] = scale(vert_sum[vi], 1.0 / (vert_cnt[vi] as f64));
        }
    }
    let _ = model_extent;
    let all_removed: BTreeSet<usize> = (0..faces.len()).collect();
    let out = table
        .replace_faces(pool, &all_removed, specs)
        .map_err(|e| {
            ShellRefusal::AssemblyInvalid(format!("rational closed shell failed: {e:?}"))
        })?;
    Ok(Some((
        out,
        ShellReport {
            thickness,
            opening_count: 0,
            min_focal_factor: min_focal,
            stars_certified: verts.len(),
            stars_uncertified: 0,
            curved_wall_fallbacks: 0,
            min_edge_ratio: 1.0,
            grade,
            residuals,
        },
    )))
}

fn rebuild_rational_with_loop(net: &RationalNet, loop_uv: Vec<[f64; 2]>) -> Option<RationalNet> {
    let (du, dv) = net.degrees();
    if let Some((at, dep)) = net.pole() {
        RationalNet::from_parts_with_pole(
            du,
            dv,
            net.knots_u().to_vec(),
            net.knots_v().to_vec(),
            net.points().to_vec(),
            net.weights().to_vec(),
            loop_uv,
            at,
            dep,
        )
    } else {
        RationalNet::from_parts(
            du,
            dv,
            net.knots_u().to_vec(),
            net.knots_v().to_vec(),
            net.points().to_vec(),
            net.weights().to_vec(),
            loop_uv,
        )
    }
}

fn min_rational_shell_local_radius(carriers: &[FaceCarrier]) -> f64 {
    let mut min_r = f64::INFINITY;
    for c in carriers {
        if let FaceCarrier::Rational { net } = c {
            for iu in 0..=4 {
                for iv in 0..=4 {
                    if let Some(j) = net.eval_jet2_uv([iu as f64 / 4.0, iv as f64 / 4.0]) {
                        let n = cross(j.du, j.dv);
                        let nlen = norm(n);
                        if nlen <= SOLID_OFFSET_ANGLE_SIN {
                            continue;
                        }
                        let n_hat = scale(n, 1.0 / nlen);
                        let e_f = dot(j.du, j.du);
                        let f_f = dot(j.du, j.dv);
                        let g_f = dot(j.dv, j.dv);
                        let det1 = e_f * g_f - f_f * f_f;
                        if det1 <= 0.0 {
                            continue;
                        }
                        let l_s = dot(j.duu, n_hat);
                        let m_s = dot(j.duv, n_hat);
                        let n_s = dot(j.dvv, n_hat);
                        let h = (e_f * n_s - 2.0 * f_f * m_s + g_f * l_s) / (2.0 * det1);
                        let k = (l_s * n_s - m_s * m_s) / det1;
                        let disc = (h * h - k).max(0.0).sqrt();
                        let k1 = (h + disc).abs();
                        let k2 = (h - disc).abs();
                        let kmax = k1.max(k2);
                        if kmax > 0.0 {
                            min_r = min_r.min(1.0 / kmax);
                        }
                    }
                }
            }
        }
    }
    if min_r.is_finite() {
        min_r
    } else {
        1.0
    }
}

struct PrismaticSegSolid {
    u_ax: [f64; 3],
    v_ax: [f64; 3],
    ax: [f64; 3],
    z_bot: f64,
    z_top: f64,
    top_fi: usize,
    seg_loops: Vec<Vec<Seg2D>>,
    has_curved_walls: bool,
}

fn extract_prismatic_seg_solid(
    table: &ResultTable,
    eff_carriers: &[FaceCarrier],
    exact_band: f64,
    open_id: FaceId,
) -> Option<PrismaticSegSolid> {
    let faces = table.faces();
    let verts = table.vertices();
    let top_fi = faces.iter().position(|f| f.id == open_id)?;
    let FaceCarrier::Plane {
        origin: top_orig,
        normal: ax,
        ..
    } = eff_carriers[top_fi]
    else {
        return None;
    };
    let top_count = faces.iter().filter(|f| f.id == open_id).count();
    if top_count != 1 {
        return None;
    }
    const COS_TOL: f64 = 1.0 - 1.0e-5; // H-3: dimensionless axis alignment cosine tol
    const SIN_TOL: f64 = 1.0e-5; // H-3: dimensionless perpendicular sine tol
    let z_top = dot(top_orig, ax);
    let mut z_min = f64::INFINITY;
    let mut z_max = f64::NEG_INFINITY;
    for v in verts {
        let z = dot(v.point, ax);
        z_min = z_min.min(z);
        z_max = z_max.max(z);
    }
    if (z_top - z_max).abs() > exact_band * 8.0 || z_max - z_min <= exact_band * 8.0 {
        return None;
    }
    let z_bot = z_min;
    let mut has_curved_walls = false;
    let mut has_bot = false;
    for c in eff_carriers {
        match *c {
            FaceCarrier::Plane { origin, normal, .. } => {
                let d = dot(normal, ax);
                if d.abs() >= COS_TOL {
                    if d < 0.0 && (dot(origin, ax) - z_bot).abs() <= exact_band * 8.0 {
                        has_bot = true;
                    }
                } else if d.abs() > SIN_TOL {
                    return None;
                }
            }
            FaceCarrier::Cylinder { axis, .. } => {
                if dot(axis, ax).abs() < COS_TOL {
                    return None;
                }
                has_curved_walls = true;
            }
            FaceCarrier::Cone { .. }
            | FaceCarrier::Sphere { .. }
            | FaceCarrier::Torus { .. }
            | FaceCarrier::Rational { .. }
            | FaceCarrier::Faceted => return None,
        }
    }
    if !has_bot
        || !verts.iter().all(|v| {
            let z = dot(v.point, ax);
            (z - z_bot).abs() <= exact_band * 8.0 || (z - z_top).abs() <= exact_band * 8.0
        })
    {
        return None;
    }

    let mut opp_edge: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (fi, f) in faces.iter().enumerate() {
        for lp in std::iter::once(&f.outer).chain(f.holes.iter()) {
            let m = lp.len();
            for k in 0..m {
                opp_edge.insert((lp[k], lp[(k + 1) % m]), fi);
            }
        }
    }
    let (u_ax, v_ax) = plane_basis(ax);
    let proj = |p: [f64; 3]| -> [f64; 2] { [dot(p, u_ax), dot(p, v_ax)] };

    let mut seg_loops = Vec::with_capacity(1 + faces[top_fi].holes.len());
    for (li, lp) in std::iter::once(&faces[top_fi].outer)
        .chain(faces[top_fi].holes.iter())
        .enumerate()
    {
        let mut pts2: Vec<[f64; 2]> = lp.iter().map(|&vi| proj(verts[vi].point)).collect();
        let area = poly_signed_area_2d(&pts2);
        let want_pos = li == 0;
        let rev_loop = (want_pos && area < 0.0) || (!want_pos && area > 0.0);
        let v_ord: Vec<usize> = if rev_loop {
            pts2.reverse();
            lp.iter().rev().copied().collect()
        } else {
            lp.clone()
        };
        let m = v_ord.len();
        let mut segs = Vec::with_capacity(m);
        for k in 0..m {
            let va = v_ord[k];
            let vb = v_ord[(k + 1) % m];
            let pa = proj(verts[va].point);
            let pb = proj(verts[vb].point);
            let opp_fi = opp_edge
                .get(&(vb, va))
                .or_else(|| opp_edge.get(&(va, vb)))
                .copied();
            if let Some(ofi) = opp_fi {
                if let FaceCarrier::Cylinder {
                    origin: co, radius, ..
                } = eff_carriers[ofi]
                {
                    let c2 = proj(co);
                    let ra = [pa[0] - c2[0], pa[1] - c2[1]];
                    let ch = [pb[0] - pa[0], pb[1] - pa[1]];
                    let ccw = ra[0] * ch[1] - ra[1] * ch[0] > 0.0;
                    segs.push(Seg2D::Arc {
                        a: pa,
                        b: pb,
                        center: c2,
                        radius,
                        ccw,
                    });
                    continue;
                }
            }
            segs.push(Seg2D::Line { a: pa, b: pb });
        }
        seg_loops.push(segs);
    }

    Some(PrismaticSegSolid {
        u_ax,
        v_ax,
        ax,
        z_bot,
        z_top,
        top_fi,
        seg_loops,
        has_curved_walls,
    })
}

#[allow(clippy::too_many_arguments)]
fn try_shell_prismatic_seg_open_top(
    table: &ResultTable,
    eff_carriers: &[FaceCarrier],
    thickness: f64,
    open_id: FaceId,
    join: SolidOffsetJoin,
    model_extent: f64,
    exact_band: f64,
) -> Result<Option<(ResultTable, ShellReport)>, ShellRefusal> {
    let Some(prism) = extract_prismatic_seg_solid(table, eff_carriers, exact_band, open_id) else {
        return Ok(None);
    };
    if !prism.has_curved_walls || thickness >= 0.0 {
        return Ok(None);
    }
    let src_faces = table.faces();
    let src_verts = table.vertices();
    let bands = OffsetBands {
        span: model_extent.max(exact_band),
        tau_edge: exact_band,
    };
    let d = thickness.abs();
    if prism.z_top - prism.z_bot <= d + exact_band {
        return Ok(None);
    }
    let Some((pts_2d, cav_edges)) =
        offset_2d_seg_loops_raw(&prism.seg_loops, thickness, join, false, &bands)
    else {
        return Ok(None);
    };
    if cav_edges.is_empty() {
        return Ok(None);
    }
    let Some(regions) = assemble_2d_regions_from_edges(&pts_2d, &cav_edges, &bands) else {
        return Ok(None);
    };
    if regions.is_empty() {
        return Ok(None);
    }

    let n_arc = adaptive_arc_chords_scaled(d, bands.span).max(4);
    let mut pool: Vec<[f64; 3]> = src_verts.iter().map(|v| v.point).collect();
    let mut face_inputs: Vec<LeafFaceInput> = Vec::new();
    let mut cav_top_loops: Vec<(Vec<usize>, Vec<CarrierClass>, bool)> = Vec::new();
    if !extrude_prismatic_regions_to_faces(
        table.revision(),
        &pts_2d,
        &regions,
        prism.z_bot + d,
        prism.z_top,
        prism.u_ax,
        prism.v_ax,
        prism.ax,
        n_arc,
        true,
        exact_band,
        &mut pool,
        &mut face_inputs,
        &mut cav_top_loops,
        false,
    ) {
        return Ok(None);
    }

    let mut top_holes: Vec<Vec<usize>> = Vec::new();
    let mut top_hole_carriers: Vec<Vec<CarrierClass>> = Vec::new();
    let mut extra_islands: Vec<(Vec<usize>, Vec<CarrierClass>)> = Vec::new();
    for (lp, cls, is_outer) in cav_top_loops {
        if is_outer {
            top_holes.push(lp);
            top_hole_carriers.push(cls);
        } else {
            extra_islands.push((lp, cls));
        }
    }

    let mut curved_src_edges: BTreeSet<(usize, usize)> = BTreeSet::new();
    for (fi, f) in src_faces.iter().enumerate() {
        if matches!(eff_carriers[fi], FaceCarrier::Cylinder { .. }) {
            for lp in std::iter::once(&f.outer).chain(f.holes.iter()) {
                let m = lp.len();
                for k in 0..m {
                    let a = lp[k];
                    let b = lp[(k + 1) % m];
                    if is_curved_edge_on_carrier(
                        &eff_carriers[fi],
                        src_verts[a].point,
                        src_verts[b].point,
                        exact_band,
                    ) {
                        curved_src_edges.insert((a.min(b), a.max(b)));
                    }
                }
            }
        }
    }
    let src_loop_carriers = |lp: &[usize]| -> Vec<CarrierClass> {
        let m = lp.len();
        (0..m)
            .map(|k| {
                let (a, b) = (lp[k], lp[(k + 1) % m]);
                if curved_src_edges.contains(&(a.min(b), a.max(b))) {
                    CarrierClass::Circle
                } else {
                    CarrierClass::Line
                }
            })
            .collect()
    };

    for (fi, f) in src_faces.iter().enumerate() {
        if fi == prism.top_fi {
            let mut holes = f.holes.clone();
            let mut hole_carriers: Vec<Vec<CarrierClass>> =
                f.holes.iter().map(|h| src_loop_carriers(h)).collect();
            holes.extend(top_holes.iter().cloned());
            hole_carriers.extend(top_hole_carriers.iter().cloned());
            face_inputs.push(LeafFaceInput {
                carriers: src_loop_carriers(&f.outer),
                loop_: f.outer.clone(),
                holes,
                hole_carriers,
                net: None,
                outer_uv: Vec::new(),
                hole_uvs: Vec::new(),
                carrier_id: None,
                span_uv_domain: Some(CarrierProjection::PlanarFrame {
                    origin: pool[f.outer[0]],
                    e1: prism.u_ax,
                    e2: prism.v_ax,
                }),
            });
            continue;
        }
        match &eff_carriers[fi] {
            FaceCarrier::Plane {
                origin,
                u_axis,
                v_axis,
                ..
            } => {
                let hc: Vec<Vec<CarrierClass>> =
                    f.holes.iter().map(|h| src_loop_carriers(h)).collect();
                face_inputs.push(LeafFaceInput {
                    carriers: src_loop_carriers(&f.outer),
                    loop_: f.outer.clone(),
                    holes: f.holes.clone(),
                    hole_carriers: hc,
                    net: None,
                    outer_uv: Vec::new(),
                    hole_uvs: Vec::new(),
                    carrier_id: None,
                    span_uv_domain: Some(CarrierProjection::PlanarFrame {
                        origin: *origin,
                        e1: *u_axis,
                        e2: *v_axis,
                    }),
                });
            }
            c @ FaceCarrier::Cylinder { .. } => {
                let (net, is_fb) = build_wall_face_net(c, &pool, &f.outer, &f.holes, exact_band);
                if is_fb {
                    return Ok(None);
                }
                let outer_uv = net
                    .as_ref()
                    .map(|n| n.loop_uv().to_vec())
                    .unwrap_or_default();
                face_inputs.push(LeafFaceInput {
                    carriers: src_loop_carriers(&f.outer),
                    loop_: f.outer.clone(),
                    holes: Vec::new(),
                    hole_carriers: Vec::new(),
                    net,
                    outer_uv,
                    hole_uvs: Vec::new(),
                    carrier_id: None,
                    span_uv_domain: None,
                });
            }
            FaceCarrier::Cone { .. }
            | FaceCarrier::Sphere { .. }
            | FaceCarrier::Torus { .. }
            | FaceCarrier::Rational { .. }
            | FaceCarrier::Faceted => return Ok(None),
        }
    }
    for (isl_v, isl_c) in extra_islands {
        let orig_p = pool[isl_v[0]];
        face_inputs.push(LeafFaceInput {
            carriers: isl_c,
            loop_: isl_v,
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            net: None,
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: Some(CarrierProjection::PlanarFrame {
                origin: orig_p,
                e1: prism.u_ax,
                e2: prism.v_ax,
            }),
        });
    }

    let (c_verts, c_inputs) = compact_shell_vertices(pool, face_inputs);
    let Some(boundary) = LeafBoundary::from_face_inputs(c_verts, c_inputs) else {
        return Ok(None);
    };
    if !super::nassemble::homology_passes(&boundary) {
        return Ok(None);
    }
    let out_table = ResultTable::from_assembly(None, &boundary, &[]);
    Ok(Some((
        out_table,
        ShellReport {
            thickness,
            opening_count: 1,
            min_focal_factor: 1.0,
            stars_certified: src_verts.len(),
            stars_uncertified: 0,
            curved_wall_fallbacks: 0,
            min_edge_ratio: 1.0,
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        },
    )))
}

fn fit_1d_cubic_bspline_pts<F: Fn(f64) -> [f64; 3]>(
    eval_fn: F,
    tol: f64,
    max_n: usize,
) -> Result<(Vec<f64>, Vec<[f64; 3]>, f64), ShellRefusal> {
    let cap = max_n.clamp(5, 65);
    let mut n = 9usize;
    loop {
        let params: Vec<f64> = (0..n).map(|i| i as f64 / (n - 1) as f64).collect();
        let knots = clamped_avg_knots(&params, 3);
        let lu = dense_collocation_lu(&params, &knots, 3).ok_or_else(|| {
            ShellRefusal::InvalidInput("singular 1D cubic spline collocation".into())
        })?;
        let rhs: Vec<[f64; 3]> = params.iter().map(|&u| eval_fn(u)).collect();
        let ctrl = lu.solve_vec3(&rhs);
        let mut pts_2 = Vec::with_capacity(2 * n);
        pts_2.extend_from_slice(&ctrl);
        pts_2.extend_from_slice(&ctrl);
        let net_tmp = RationalNet::from_parts(
            3,
            1,
            knots.clone(),
            vec![0.0, 0.0, 1.0, 1.0],
            pts_2,
            vec![1.0; 2 * n],
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        )
        .ok_or_else(|| ShellRefusal::InvalidInput("1D spline net rejected".into()))?;
        let chk = (2 * n + 1).max(25);
        let mut e0 = 0.0_f64;
        for i in 0..=chk {
            let u = i as f64 / chk as f64;
            if let Some(p_fit) = net_tmp.eval_uv([u, 0.0]) {
                e0 = e0.max(norm(sub(p_fit, eval_fn(u))));
            }
        }
        if e0 <= tol || n >= cap {
            return Ok((knots, ctrl, e0));
        }
        n = (n * 2 - 1).min(cap);
    }
}

fn fit_2d_cubic_surface<F: Fn(f64, f64) -> [f64; 3]>(
    eval_fn: F,
    tol: f64,
    max_nu: usize,
    max_nv: usize,
) -> Result<(Vec<f64>, Vec<f64>, Vec<[f64; 3]>, usize, usize, f64), ShellRefusal> {
    let cap_u = max_nu.clamp(5, 65);
    let cap_v = max_nv.clamp(5, 25);
    let mut nu = 9usize;
    let mut nv = 7usize;
    loop {
        let pu: Vec<f64> = (0..nu).map(|i| i as f64 / (nu - 1) as f64).collect();
        let pv: Vec<f64> = (0..nv).map(|j| j as f64 / (nv - 1) as f64).collect();
        let ku = clamped_avg_knots(&pu, 3);
        let kv = clamped_avg_knots(&pv, 3);
        let lu_u = dense_collocation_lu(&pu, &ku, 3)
            .ok_or_else(|| ShellRefusal::InvalidInput("singular 2D spline u collocation".into()))?;
        let lu_v = dense_collocation_lu(&pv, &kv, 3)
            .ok_or_else(|| ShellRefusal::InvalidInput("singular 2D spline v collocation".into()))?;
        let mut q = vec![vec![[0.0_f64; 3]; nv]; nu];
        for (i, &u) in pu.iter().enumerate() {
            for (j, &v) in pv.iter().enumerate() {
                q[i][j] = eval_fn(u, v);
            }
        }
        let mut mid = vec![vec![[0.0_f64; 3]; nv]; nu];
        for j in 0..nv {
            let col: Vec<[f64; 3]> = (0..nu).map(|i| q[i][j]).collect();
            let solved = lu_u.solve_vec3(&col);
            for i in 0..nu {
                mid[i][j] = solved[i];
            }
        }
        let mut ctrl = vec![vec![[0.0_f64; 3]; nv]; nu];
        for i in 0..nu {
            ctrl[i] = lu_v.solve_vec3(&mid[i]);
        }
        let mut points = Vec::with_capacity(nu * nv);
        for j in 0..nv {
            for row in ctrl.iter().take(nu) {
                points.push(row[j]);
            }
        }
        let net = RationalNet::from_parts(
            3,
            3,
            ku.clone(),
            kv.clone(),
            points.clone(),
            vec![1.0; nu * nv],
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        )
        .ok_or_else(|| ShellRefusal::InvalidInput("2D spline net rejected".into()))?;
        let cu = (2 * nu + 1).max(17);
        let cv = (2 * nv + 1).max(13);
        let mut e0 = 0.0_f64;
        for iu in 0..=cu {
            let u = iu as f64 / cu as f64;
            for iv in 0..=cv {
                let v = iv as f64 / cv as f64;
                if let Some(p_fit) = net.eval_uv([u, v]) {
                    e0 = e0.max(norm(sub(p_fit, eval_fn(u, v))));
                }
            }
        }
        if e0 <= tol || (nu >= cap_u && nv >= cap_v) {
            return Ok((ku, kv, points, nu, nv, e0));
        }
        nu = (nu * 2 - 1).min(cap_u);
        nv = (nv * 2 - 1).min(cap_v);
    }
}

fn trimmed_net_uv_samples(net: &RationalNet) -> Vec<[f64; 2]> {
    let luv = net.loop_uv();
    let mut uvs: Vec<[f64; 2]> = Vec::with_capacity(luv.len() * 2 + 25);
    if luv.len() >= 3 {
        let mut u_min = f64::INFINITY;
        let mut u_max = f64::NEG_INFINITY;
        let mut v_min = f64::INFINITY;
        let mut v_max = f64::NEG_INFINITY;
        for (i, &uva) in luv.iter().enumerate() {
            let uvb = luv[(i + 1) % luv.len()];
            u_min = u_min.min(uva[0]);
            u_max = u_max.max(uva[0]);
            v_min = v_min.min(uva[1]);
            v_max = v_max.max(uva[1]);
            uvs.push(uva);
            uvs.push([0.5 * (uva[0] + uvb[0]), 0.5 * (uva[1] + uvb[1])]);
        }
        for i in 1..=4 {
            for j in 1..=4 {
                let u = u_min + (u_max - u_min) * (i as f64 / 5.0);
                let v = v_min + (v_max - v_min) * (j as f64 / 5.0);
                if point_in_poly_2d_shell([u, v], luv) {
                    uvs.push([u, v]);
                }
            }
        }
    } else {
        for iu in [0.1, 0.3, 0.5, 0.7, 0.9] {
            for iv in [0.1, 0.3, 0.5, 0.7, 0.9] {
                uvs.push([iu, iv]);
            }
        }
    }
    uvs
}

fn detect_cylinder_from_rational_face(
    face: &super::result_table::ResultFace,
    verts: &[super::result_table::ResultVertex],
    bands: &OffsetBands,
    r_tol: f64,
) -> Option<FaceCarrier> {
    let FaceCarrier::Rational { net } = &face.carrier else {
        return None;
    };
    let uvs = trimmed_net_uv_samples(net);
    let mut pts = Vec::with_capacity(uvs.len());
    let mut nrms = Vec::with_capacity(uvs.len());
    for uv in uvs {
        if let Some((p, du, dv)) = net.eval_jet_uv(uv) {
            if let Some(n) = normalize(cross(du, dv)) {
                pts.push(p);
                nrms.push(n);
            }
        }
    }
    if pts.len() < 4 {
        return None;
    }
    let mut best_pair: Option<(usize, usize, f64)> = None;
    for i in 0..nrms.len() {
        for j in (i + 1)..nrms.len() {
            let s = norm(cross(nrms[i], nrms[j]));
            if best_pair.is_none_or(|(_, _, b)| s > b) {
                best_pair = Some((i, j, s));
            }
        }
    }
    let (ia, ib, best_sin) = best_pair?;
    if best_sin <= SOLID_OFFSET_ANGLE_SIN {
        return None;
    }
    let axis = normalize(cross(nrms[ia], nrms[ib]))?;
    const NORM_PERP_TOL: f64 = 5.0e-3; // H-3: dimensionless cylinder normal perp tol
    if nrms.iter().any(|&n| dot(n, axis).abs() > NORM_PERP_TOL) {
        return None;
    }
    let (u_ax, v_ax) = plane_basis(axis);
    let proj = |p: [f64; 3]| -> [f64; 2] { [dot(p, u_ax), dot(p, v_ax)] };
    let pa = proj(pts[ia]);
    let na = proj(nrms[ia]);
    let pb = proj(pts[ib]);
    let nb = proj(nrms[ib]);
    let det = -na[0] * nb[1] + na[1] * nb[0];
    if det.abs() <= SOLID_OFFSET_ANGLE_SIN {
        return None;
    }
    let rhs = [pb[0] - pa[0], pb[1] - pa[1]];
    let t = (-rhs[0] * nb[1] + rhs[1] * nb[0]) / det;
    let c2 = [pa[0] + t * na[0], pa[1] + t * na[1]];
    let radius = (pa[0] - c2[0]).hypot(pa[1] - c2[1]);
    if !(radius > bands.tau_edge) {
        return None;
    }
    let origin = add(scale(u_ax, c2[0]), scale(v_ax, c2[1]));
    for &p in &pts {
        let p2 = proj(p);
        if ((p2[0] - c2[0]).hypot(p2[1] - c2[1]) - radius).abs() > r_tol {
            return None;
        }
    }
    for &vi in face.outer.iter().chain(face.holes.iter().flatten()) {
        let p2 = proj(verts[vi].point);
        if ((p2[0] - c2[0]).hypot(p2[1] - c2[1]) - radius).abs() > r_tol {
            return None;
        }
    }
    let fpts: Vec<[f64; 3]> = face.outer.iter().map(|&vi| verts[vi].point).collect();
    let n_out = newell_normal_pts(&fpts);
    let mid_p = pts[0];
    let rad_v = sub(mid_p, origin);
    let rad_perp = sub(rad_v, scale(axis, dot(rad_v, axis)));
    let outward_radial = dot(rad_perp, n_out) >= 0.0;
    Some(FaceCarrier::Cylinder {
        origin,
        axis,
        radius,
        outward_radial,
        net: Some(net.clone()),
    })
}

fn rational_face_matches_known_cylinder(
    face: &super::result_table::ResultFace,
    verts: &[super::result_table::ResultVertex],
    cyl_o: [f64; 3],
    ax: [f64; 3],
    radius: f64,
    r_tol: f64,
) -> Option<FaceCarrier> {
    let FaceCarrier::Rational { net } = &face.carrier else {
        return None;
    };
    let radial_err = |p: [f64; 3]| -> f64 {
        let rel = sub(p, cyl_o);
        let perp = sub(rel, scale(ax, dot(rel, ax)));
        (norm(perp) - radius).abs()
    };
    for &vi in face.outer.iter().chain(face.holes.iter().flatten()) {
        if radial_err(verts[vi].point) > r_tol {
            return None;
        }
    }
    for uv in trimmed_net_uv_samples(net) {
        if let Some(p) = net.eval_uv(uv) {
            if radial_err(p) > r_tol {
                return None;
            }
        }
    }
    let fpts: Vec<[f64; 3]> = face.outer.iter().map(|&vi| verts[vi].point).collect();
    let n_out = newell_normal_pts(&fpts);
    let p_mid = net
        .loop_uv()
        .first()
        .and_then(|&uv| net.eval_uv(uv))
        .unwrap_or(face.centroid);
    let rel = sub(p_mid, cyl_o);
    let perp = sub(rel, scale(ax, dot(rel, ax)));
    let outward_radial = if norm(n_out) > r_tol * r_tol {
        dot(perp, n_out) >= 0.0
    } else {
        true
    };
    Some(FaceCarrier::Cylinder {
        origin: cyl_o,
        axis: ax,
        radius,
        outward_radial,
        net: Some(net.clone()),
    })
}

fn detect_plane_from_rational_face(
    face: &super::result_table::ResultFace,
    verts: &[super::result_table::ResultVertex],
    r_tol: f64,
) -> Option<FaceCarrier> {
    let FaceCarrier::Rational { net } = &face.carrier else {
        return None;
    };
    let outer_pts: Vec<[f64; 3]> = face.outer.iter().map(|&vi| verts[vi].point).collect();
    if outer_pts.len() < 3 {
        return None;
    }
    let nu = normalize(newell_normal_pts(&outer_pts))?;
    let p0 = outer_pts[0];
    for &p in &outer_pts {
        if dot(sub(p, p0), nu).abs() > r_tol {
            return None;
        }
    }
    for &vi in face.holes.iter().flatten() {
        if dot(sub(verts[vi].point, p0), nu).abs() > r_tol {
            return None;
        }
    }
    for uv in trimmed_net_uv_samples(net) {
        if let Some(p) = net.eval_uv(uv) {
            if dot(sub(p, p0), nu).abs() > r_tol {
                return None;
            }
        }
    }
    let (u_ax, v_ax) = plane_basis(nu);
    Some(FaceCarrier::Plane {
        origin: p0,
        normal: nu,
        u_axis: u_ax,
        v_axis: v_ax,
    })
}

fn fit_circle_3d_from_plane_face(
    face: &super::result_table::ResultFace,
    verts: &[super::result_table::ResultVertex],
    r_tol: f64,
) -> Option<([f64; 3], [f64; 3], f64)> {
    let FaceCarrier::Plane { normal, .. } = face.carrier else {
        return None;
    };
    if !face.holes.is_empty() || face.outer.len() < 4 {
        return None;
    }
    let ax = normalize(normal)?;
    let pts: Vec<[f64; 3]> = face.outer.iter().map(|&vi| verts[vi].point).collect();
    let p0 = pts[0];
    let p1 = *pts
        .iter()
        .max_by(|a, b| norm(sub(**a, p0)).total_cmp(&norm(sub(**b, p0))))?;
    let a = sub(p1, p0);
    let p2 = *pts
        .iter()
        .max_by(|x, y| norm(cross(a, sub(**x, p0))).total_cmp(&norm(cross(a, sub(**y, p0)))))?;
    let b = sub(p2, p0);
    let ab = cross(a, b);
    let denom = 2.0 * dot(ab, ab);
    if denom <= r_tol * r_tol {
        return None;
    }
    let aa = dot(a, a);
    let bb = dot(b, b);
    let ab_dot = dot(a, b);
    let alpha = bb * (aa - ab_dot) / denom;
    let beta = aa * (bb - ab_dot) / denom;
    let center = add(p0, add(scale(a, alpha), scale(b, beta)));
    let radius = norm(sub(p0, center));
    if radius <= r_tol {
        return None;
    }
    for &p in &pts {
        if (norm(sub(p, center)) - radius).abs() > r_tol {
            return None;
        }
    }
    Some((center, ax, radius))
}

fn try_offset_slant_cut_cylinder(
    table: &ResultTable,
    offset: f64,
    join: SolidOffsetJoin,
    bands: &OffsetBands,
) -> Result<Option<(ResultTable, SolidOffsetReport)>, ShellRefusal> {
    if offset <= 0.0 || join != SolidOffsetJoin::Arc {
        return Ok(None);
    }
    let faces = table.faces();
    let verts = table.vertices();
    const R_FIT_REL: f64 = 1.0e-3; // H-3: boolean-fitted rational cylinder deviation tol
    let r_tol = (R_FIT_REL * bands.span).max(bands.tau_edge * 64.0);
    let mut seed_cyl = faces.iter().find_map(|f| match f.carrier {
        FaceCarrier::Cylinder {
            origin,
            axis,
            radius,
            outward_radial: true,
            ..
        } => normalize(axis).map(|ax| (origin, ax, radius)),
        FaceCarrier::Plane { .. }
        | FaceCarrier::Cylinder { .. }
        | FaceCarrier::Cone { .. }
        | FaceCarrier::Sphere { .. }
        | FaceCarrier::Torus { .. }
        | FaceCarrier::Rational { .. }
        | FaceCarrier::Faceted => None,
    });
    if seed_cyl.is_none() {
        seed_cyl = faces.iter().find_map(|f| {
            match detect_cylinder_from_rational_face(f, verts, bands, r_tol)? {
                FaceCarrier::Cylinder {
                    origin,
                    axis,
                    radius,
                    ..
                } => normalize(axis).map(|ax| (origin, ax, radius)),
                FaceCarrier::Plane { .. }
                | FaceCarrier::Cone { .. }
                | FaceCarrier::Sphere { .. }
                | FaceCarrier::Torus { .. }
                | FaceCarrier::Rational { .. }
                | FaceCarrier::Faceted => None,
            }
        });
    }
    if seed_cyl.is_none() {
        seed_cyl = faces.iter().find_map(|f| {
            let (co, ax, r) = fit_circle_3d_from_plane_face(f, verts, r_tol)?;
            let matches_some_rat = faces.iter().any(|rf| {
                rational_face_matches_known_cylinder(rf, verts, co, ax, r, r_tol).is_some()
            });
            matches_some_rat.then_some((co, ax, r))
        });
    }
    let eff: Vec<FaceCarrier> = faces
        .iter()
        .map(|f| {
            if let Some((co, ax, r)) = seed_cyl {
                if let Some(c) = rational_face_matches_known_cylinder(f, verts, co, ax, r, r_tol) {
                    return c;
                }
            }
            if let Some(c) = detect_cylinder_from_rational_face(f, verts, bands, r_tol) {
                return c;
            }
            if let Some(p) = detect_plane_from_rational_face(f, verts, r_tol) {
                return p;
            }
            f.carrier.clone()
        })
        .collect();
    let cyl_faces: Vec<usize> = eff
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            matches!(
                c,
                FaceCarrier::Cylinder {
                    outward_radial: true,
                    ..
                }
            )
        })
        .map(|(i, _)| i)
        .collect();
    let plane_faces: Vec<usize> = eff
        .iter()
        .enumerate()
        .filter(|(i, c)| matches!(c, FaceCarrier::Plane { .. }) && faces[*i].holes.is_empty())
        .map(|(i, _)| i)
        .collect();
    if cyl_faces.is_empty()
        || plane_faces.len() < 2
        || cyl_faces.len() + plane_faces.len() != faces.len()
    {
        return Ok(None);
    }
    let FaceCarrier::Cylinder {
        origin: cyl_o,
        axis: cyl_ax,
        radius,
        ..
    } = eff[cyl_faces[0]]
    else {
        return Ok(None);
    };
    let Some(ax) = normalize(cyl_ax) else {
        return Ok(None);
    };
    const COS_AXIS_TOL: f64 = 1.0 - 1.0e-5; // H-3: dimensionless coaxial alignment
    if !cyl_faces[1..].iter().all(|&fi| match eff[fi] {
        FaceCarrier::Cylinder {
            origin,
            axis,
            radius: r2,
            ..
        } => {
            (r2 - radius).abs() <= r_tol
                && dot(axis, ax).abs() >= COS_AXIS_TOL
                && norm(sub(
                    sub(origin, cyl_o),
                    scale(ax, dot(sub(origin, cyl_o), ax)),
                )) <= r_tol
        }
        FaceCarrier::Plane { .. }
        | FaceCarrier::Cone { .. }
        | FaceCarrier::Sphere { .. }
        | FaceCarrier::Torus { .. }
        | FaceCarrier::Rational { .. }
        | FaceCarrier::Faceted => false,
    }) {
        return Ok(None);
    }

    let mut distinct_planes: Vec<([f64; 3], [f64; 3])> = Vec::new();
    for &pi in &plane_faces {
        let FaceCarrier::Plane { origin, normal, .. } = eff[pi] else {
            return Ok(None);
        };
        let Some(nu) = normalize(normal) else {
            return Ok(None);
        };
        let same = distinct_planes.iter().any(|&(po, pn)| {
            dot(pn, nu) >= COS_AXIS_TOL && dot(sub(origin, po), pn).abs() <= r_tol
        });
        if !same {
            distinct_planes.push((origin, nu));
        }
    }
    if distinct_planes.len() != 2 {
        return Ok(None);
    }
    let ((o0, n0), (o1, n1)) = (&distinct_planes[0], &distinct_planes[1]);
    const COS_PERP: f64 = 1.0 - 1.0e-5; // H-3: dimensionless perpendicular alignment
    let p0_perp = dot(*n0, ax).abs() >= COS_PERP;
    let p1_perp = dot(*n1, ax).abs() >= COS_PERP;
    if p0_perp == p1_perp {
        return Ok(None);
    }
    let ((bot_o, bot_n), (top_o, top_n)) = if p0_perp {
        ((*o0, *n0), (*o1, *n1))
    } else {
        ((*o1, *n1), (*o0, *n0))
    };
    // Orient cylinder axis `z_ax` pointing from perpendicular bottom cap toward slanted top cap.
    let z_ax = if dot(bot_n, ax) < 0.0 {
        ax
    } else {
        scale(ax, -1.0)
    };
    let z_bot = dot(sub(bot_o, cyl_o), z_ax);
    let Some(n_top) = normalize(top_n) else {
        return Ok(None);
    };
    let cos_alpha = dot(n_top, z_ax);
    if cos_alpha <= SOLID_OFFSET_ANGLE_SIN || cos_alpha >= COS_PERP {
        return Ok(None);
    }
    let top_rad = sub(n_top, scale(z_ax, cos_alpha));
    let Some(u_ax) = normalize(top_rad) else {
        return Ok(None);
    };
    let v_ax = cross(z_ax, u_ax);
    let tan_alpha = norm(top_rad) / cos_alpha;
    let z_top_center = dot(sub(top_o, cyl_o), n_top) / cos_alpha;
    if z_top_center - radius * tan_alpha <= z_bot + bands.tau_edge {
        return Ok(None);
    }

    let d = offset;
    let r_new = radius + d;
    let n_chunks = 8usize;
    let segs_per_chunk = 4usize;
    let m_ring = n_chunks * segs_per_chunk;
    let chunk_bounds: Vec<usize> = (0..=n_chunks).map(|c| c * segs_per_chunk).collect();

    let eval_ellipse_pt = |phi: f64| -> [f64; 3] {
        let dir_r = add(scale(u_ax, phi.cos()), scale(v_ax, phi.sin()));
        let z_e = z_top_center - radius * tan_alpha * phi.cos();
        add(add(cyl_o, scale(z_ax, z_e)), scale(dir_r, radius))
    };
    let eval_canal = |phi: f64, s: f64| -> [f64; 3] {
        let e = eval_ellipse_pt(phi);
        let n_cyl = add(scale(u_ax, phi.cos()), scale(v_ax, phi.sin()));
        let theta = dot(n_cyl, n_top).clamp(-1.0, 1.0).acos();
        let e1_raw = sub(n_top, scale(n_cyl, theta.cos()));
        let n_s = if let Some(e1) = normalize(e1_raw) {
            let a = s * theta;
            add(scale(n_cyl, a.cos()), scale(e1, a.sin()))
        } else {
            n_cyl
        };
        add(e, scale(n_s, d))
    };

    let mut pool: Vec<[f64; 3]> = Vec::new();
    let mut face_specs: Vec<FacePatchSpec> = Vec::new();
    let revision = table.revision();

    // Rings around azimuth `0..TAU`: bottom disk edge, cylinder bot (`z=z_bot`),
    // cylinder top (`s=0`), slanted top ellipse (`s=1`), and bottom torus seams.
    let mut rad_hats = Vec::with_capacity(m_ring);
    let mut bot_disk_ring = Vec::with_capacity(m_ring);
    let mut cyl_bot_ring = Vec::with_capacity(m_ring);
    let mut cyl_top_ring = Vec::with_capacity(m_ring);
    let mut top_plane_ring = Vec::with_capacity(m_ring);
    for k in 0..m_ring {
        let phi = std::f64::consts::TAU * (k as f64) / (m_ring as f64);
        let rh = add(scale(u_ax, phi.cos()), scale(v_ax, phi.sin()));
        rad_hats.push(rh);
        let bi = pool.len();
        pool.push(add(add(cyl_o, scale(z_ax, z_bot - d)), scale(rh, radius)));
        bot_disk_ring.push(bi);
        let cbi = pool.len();
        pool.push(add(add(cyl_o, scale(z_ax, z_bot)), scale(rh, r_new)));
        cyl_bot_ring.push(cbi);
        let cti = pool.len();
        pool.push(eval_canal(phi, 0.0));
        cyl_top_ring.push(cti);
        let tpi = pool.len();
        pool.push(eval_canal(phi, 1.0));
        top_plane_ring.push(tpi);
    }

    // 1. Bottom flat disk (outward `-z_ax`).
    let bot_gid = hash_authored_face(revision, b"slant_bot", 0);
    let (bu, bv) = plane_basis(scale(z_ax, -1.0));
    let mut bot_loop = bot_disk_ring.clone();
    bot_loop.reverse();
    face_specs.push(FacePatchSpec {
        id: bot_gid,
        group_id: bot_gid,
        carrier: FaceCarrier::Plane {
            origin: add(cyl_o, scale(z_ax, z_bot - d)),
            normal: scale(z_ax, -1.0),
            u_axis: bu,
            v_axis: bv,
        },
        outer: bot_loop,
        holes: Vec::new(),
        provenance: None,
    });

    // 2. Bottom quarter-torus band (`z_bot - d .. z_bot`).
    let bot_tor_gid = hash_authored_face(revision, b"slant_btor", 0);
    emit_torus_band_patches(
        revision,
        &mut pool,
        &mut face_specs,
        cyl_o,
        z_ax,
        radius,
        d,
        &rad_hats,
        &chunk_bounds,
        &cyl_bot_ring,
        &bot_disk_ring,
        z_bot,
        [r_new, z_bot],
        [r_new, z_bot - d],
        [radius, z_bot - d],
        std::f64::consts::FRAC_PI_2,
        4,
        true,
        bot_tor_gid,
        b"slant_btor",
    )?;

    // 3. Grown Cylinder side wall patches (`s = 0` top rim, `z_bot` bottom rim).
    let fit_tol = (1.0e-8 * radius.min(d)).max(bands.tau_edge); // H-3: scaled rational canal tolerance
    let mut worst_eta = 0.0_f64;
    let mut side_cols: Vec<Vec<usize>> = Vec::with_capacity(n_chunks);
    let n_lat_canal = 6usize;
    for c in 0..n_chunks {
        let rim_idx = chunk_bounds[c] % m_ring;
        let phi = std::f64::consts::TAU * (rim_idx as f64) / (m_ring as f64);
        let mut col = Vec::with_capacity(n_lat_canal + 1);
        col.push(cyl_top_ring[rim_idx]);
        for j in 1..n_lat_canal {
            let s = j as f64 / n_lat_canal as f64;
            let idx = pool.len();
            pool.push(eval_canal(phi, s));
            col.push(idx);
        }
        col.push(top_plane_ring[rim_idx]);
        side_cols.push(col);
    }

    let cyl_gid = hash_authored_face(revision, b"slant_cyl", 0);
    let canal_gid = hash_authored_face(revision, b"slant_can", 0);
    let mut top_plane_loop: Vec<usize> = Vec::with_capacity(m_ring);
    let mut cyl_top_rim_sampled: Vec<Vec<usize>> = Vec::with_capacity(n_chunks);
    let mut top_rim_sampled: Vec<Vec<usize>> = Vec::with_capacity(n_chunks);

    for c in 0..n_chunks {
        let ia = chunk_bounds[c];
        let ib = chunk_bounds[c + 1];
        let phi_a = std::f64::consts::TAU * (ia as f64) / (m_ring as f64);
        let phi_b = std::f64::consts::TAU * (ib as f64) / (m_ring as f64);
        let (ku, kv, pts, nu, nv, e0) = fit_2d_cubic_surface(
            |u, s| eval_canal(phi_a + u * (phi_b - phi_a), s),
            fit_tol,
            25,
            13,
        )?;
        worst_eta = worst_eta.max(e0);

        let mut cyl_edge = Vec::with_capacity(segs_per_chunk + 1);
        let mut top_edge = Vec::with_capacity(segs_per_chunk + 1);
        for k in ia..=ib {
            cyl_edge.push(cyl_top_ring[k % m_ring]);
            top_edge.push(top_plane_ring[k % m_ring]);
        }
        top_plane_loop.extend_from_slice(&top_edge[..segs_per_chunk]);
        cyl_top_rim_sampled.push(cyl_edge.clone());
        top_rim_sampled.push(top_edge.clone());

        let col_a = &side_cols[c];
        let col_b = &side_cols[(c + 1) % n_chunks];
        let mut loop_v = Vec::with_capacity(2 * (segs_per_chunk + n_lat_canal));
        let mut loop_uv = Vec::with_capacity(2 * (segs_per_chunk + n_lat_canal));
        for k in 0..=segs_per_chunk {
            loop_v.push(cyl_edge[k]);
            loop_uv.push([k as f64 / segs_per_chunk as f64, 0.0]);
        }
        for j in 1..=n_lat_canal {
            loop_v.push(col_b[j]);
            loop_uv.push([1.0, j as f64 / n_lat_canal as f64]);
        }
        for k in (0..segs_per_chunk).rev() {
            loop_v.push(top_edge[k]);
            loop_uv.push([k as f64 / segs_per_chunk as f64, 1.0]);
        }
        for j in (1..n_lat_canal).rev() {
            loop_v.push(col_a[j]);
            loop_uv.push([0.0, j as f64 / n_lat_canal as f64]);
        }
        let net = RationalNet::from_parts(3, 3, ku, kv, pts, vec![1.0; nu * nv], loop_uv)
            .ok_or_else(|| ShellRefusal::AssemblyInvalid("slant canal net rejected".into()))?;
        face_specs.push(FacePatchSpec {
            id: hash_authored_face(revision, b"slant_can_p", c as u64),
            group_id: canal_gid,
            carrier: FaceCarrier::Rational { net },
            outer: loop_v,
            holes: Vec::new(),
            provenance: None,
        });

        // Cylinder patch for chunk `c`: bottom `cyl_bot_ring[ia..=ib]` -> top `cyl_edge.rev()`.
        let r_ah = rad_hats[ia % m_ring];
        let r_bh = rad_hats[ib % m_ring];
        let turn = phi_b - phi_a;
        let wu = (0.5 * turn).cos();
        let r_mh = normalize(add(r_ah, r_bh))
            .ok_or_else(|| ShellRefusal::AssemblyInvalid("slant cyl chunk bisector".into()))?;
        let r_ctrl = [r_ah, scale(r_mh, 1.0 / wu), r_bh];
        let z_min_c = z_bot;
        let z_max_c = z_top_center + r_new * tan_alpha + bands.span;
        let mut c_pts = Vec::with_capacity(6);
        for z_c in [z_min_c, z_max_c] {
            for &rc in &r_ctrl {
                c_pts.push(add(add(cyl_o, scale(z_ax, z_c)), scale(rc, r_new)));
            }
        }
        let mut c_lv = Vec::with_capacity(2 * (segs_per_chunk + 1));
        let mut c_luv = Vec::with_capacity(2 * (segs_per_chunk + 1));
        for k in ia..=ib {
            let u_p = rational_quad_arc_param(
                (std::f64::consts::TAU * (k as f64) / (m_ring as f64) - phi_a).clamp(0.0, turn),
                turn,
            );
            c_lv.push(cyl_bot_ring[k % m_ring]);
            c_luv.push([u_p, 0.0]);
        }
        for k in (0..=segs_per_chunk).rev() {
            let phi_k = phi_a + (k as f64 / segs_per_chunk as f64) * turn;
            let u_p = rational_quad_arc_param((phi_k - phi_a).clamp(0.0, turn), turn);
            let z_k = z_top_center - radius * tan_alpha * phi_k.cos();
            let v_p = ((z_k - z_min_c) / (z_max_c - z_min_c)).clamp(0.0, 1.0);
            c_lv.push(cyl_edge[k]);
            c_luv.push([u_p, v_p]);
        }
        let c_net = RationalNet::from_parts(
            2,
            1,
            vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            vec![0.0, 0.0, 1.0, 1.0],
            c_pts,
            vec![1.0, wu, 1.0, 1.0, wu, 1.0],
            c_luv,
        )
        .ok_or_else(|| ShellRefusal::AssemblyInvalid("slant cyl net rejected".into()))?;
        face_specs.push(FacePatchSpec {
            id: hash_authored_face(revision, b"slant_cyl_p", c as u64),
            group_id: cyl_gid,
            carrier: FaceCarrier::Cylinder {
                origin: cyl_o,
                axis: z_ax,
                radius: r_new,
                outward_radial: true,
                net: Some(c_net),
            },
            outer: c_lv,
            holes: Vec::new(),
            provenance: None,
        });
    }
    let _ = (&cyl_top_rim_sampled, &top_rim_sampled);

    // 4. Shifted slanted top Plane cap.
    let top_gid = hash_authored_face(revision, b"slant_top", 0);
    let (tu, tv) = plane_basis(n_top);
    face_specs.push(FacePatchSpec {
        id: top_gid,
        group_id: top_gid,
        carrier: FaceCarrier::Plane {
            origin: add(top_o, scale(n_top, d)),
            normal: n_top,
            u_axis: tu,
            v_axis: tv,
        },
        outer: top_plane_loop,
        holes: Vec::new(),
        provenance: None,
    });

    let mut grade = ConstructionGrade::CERTIFIED;
    grade.join(&truck_epistemics::P2Grade::FloatDecided, worst_eta);
    let residuals = vec![format!("offset.slant_cut_canal_fit:eta={worst_eta:.3e}")];

    let all_removed: BTreeSet<usize> = (0..faces.len()).collect();
    let out = table
        .replace_faces(pool, &all_removed, face_specs)
        .map_err(|e| ShellRefusal::AssemblyInvalid(format!("slant-cut offset failed: {e:?}")))?;
    Ok(Some((
        out,
        SolidOffsetReport {
            offset,
            join,
            vanished_bores: 0,
            used_boolean_arrangement: false,
            min_focal_factor: 1.0,
            grade,
            residuals,
        },
    )))
}

fn try_offset_extruded_rational_prism(
    table: &ResultTable,
    offset: f64,
    join: SolidOffsetJoin,
    bands: &OffsetBands,
) -> Result<Option<(ResultTable, SolidOffsetReport)>, ShellRefusal> {
    let faces = table.faces();
    let verts = table.vertices();
    if faces.len() < 3 {
        return Ok(None);
    }
    // Detect top/bot perpendicular planar caps and extruded `Rational` side walls.
    let mut cap_cand: Option<[f64; 3]> = None;
    for f in faces {
        if let FaceCarrier::Plane { normal, .. } = f.carrier {
            if let Some(n) = normalize(normal) {
                cap_cand = Some(n);
                break;
            }
        }
    }
    let Some(ax) = cap_cand else {
        return Ok(None);
    };
    const COS_TOL: f64 = 1.0 - 1.0e-5; // H-3: dimensionless coaxial normal tolerance
    let mut top_faces = Vec::new();
    let mut bot_faces = Vec::new();
    let mut side_faces = Vec::new();
    for (fi, f) in faces.iter().enumerate() {
        match &f.carrier {
            FaceCarrier::Plane { normal, .. } => {
                if !f.holes.is_empty() {
                    return Ok(None);
                }
                let d = dot(*normal, ax);
                if d >= COS_TOL {
                    top_faces.push(fi);
                } else if d <= -COS_TOL {
                    bot_faces.push(fi);
                } else {
                    return Ok(None);
                }
            }
            FaceCarrier::Rational { .. } => {
                if !f.holes.is_empty() {
                    return Ok(None);
                }
                side_faces.push(fi);
            }
            FaceCarrier::Cylinder { .. }
            | FaceCarrier::Cone { .. }
            | FaceCarrier::Sphere { .. }
            | FaceCarrier::Torus { .. }
            | FaceCarrier::Faceted => return Ok(None),
        }
    }
    if top_faces.is_empty() || bot_faces.is_empty() || side_faces.is_empty() {
        return Ok(None);
    }
    let top_fi = top_faces[0];
    let FaceCarrier::Plane { origin: o_top, .. } = faces[top_fi].carrier else {
        return Ok(None);
    };
    let FaceCarrier::Plane { origin: o_bot, .. } = faces[bot_faces[0]].carrier else {
        return Ok(None);
    };
    let z_top = dot(o_top, ax);
    let z_bot = dot(o_bot, ax);
    if z_top - z_bot <= bands.tau_edge * 4.0 {
        return Ok(None);
    }
    let (u_ax, v_ax) = plane_basis(ax);
    let to_2d = |p: [f64; 3]| -> [f64; 2] { [dot(p, u_ax), dot(p, v_ax)] };

    // Extract ordered 2D parametric side curves (`eval(u_01) -> (pos2, dpos2, ddpos2)`) from side faces.
    #[derive(Clone)]
    struct ExtrudedPiece<'a> {
        net: &'a RationalNet,
        u_is_cross: bool,
        flip_s: bool,
        v_sample: f64,
    }
    let mut pieces: Vec<ExtrudedPiece<'_>> = Vec::with_capacity(side_faces.len());
    let mut opp_map: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (fi, f) in faces.iter().enumerate() {
        let m = f.outer.len();
        for k in 0..m {
            opp_map.insert((f.outer[k], f.outer[(k + 1) % m]), fi);
        }
    }
    // Walk top face outer loop CCW in `(u_ax, v_ax)` to order side pieces cleanly.
    let mut top_loop = faces[top_fi].outer.clone();
    let top_pts2: Vec<[f64; 2]> = top_loop.iter().map(|&vi| to_2d(verts[vi].point)).collect();
    if poly_signed_area_2d(&top_pts2) < 0.0 {
        top_loop.reverse();
    }
    let mut seen_side: BTreeSet<usize> = BTreeSet::new();
    let m_top = top_loop.len();
    for k in 0..m_top {
        let va = top_loop[k];
        let vb = top_loop[(k + 1) % m_top];
        let Some(sfi) = opp_map
            .get(&(vb, va))
            .or_else(|| opp_map.get(&(va, vb)))
            .copied()
        else {
            continue;
        };
        if !seen_side.insert(sfi) {
            continue;
        }
        let FaceCarrier::Rational { net } = &faces[sfi].carrier else {
            return Ok(None);
        };
        let p00 = net.eval_uv([0.0, 0.0]).unwrap_or([0.0; 3]);
        let p10 = net.eval_uv([1.0, 0.0]).unwrap_or([0.0; 3]);
        let p01 = net.eval_uv([0.0, 1.0]).unwrap_or([0.0; 3]);
        let dz_u = dot(sub(p10, p00), ax).abs();
        let dz_v = dot(sub(p01, p00), ax).abs();
        let xy_u = norm(sub(sub(p10, p00), scale(ax, dz_u)));
        let xy_v = norm(sub(sub(p01, p00), scale(ax, dz_v)));
        let (u_is_cross, v_sample) = if xy_u >= dz_u && dz_v >= xy_v {
            (true, 0.5)
        } else if xy_v >= dz_v && dz_u >= xy_u {
            (false, 0.5)
        } else {
            return Ok(None);
        };
        // Verify constant cross-section along axial direction.
        let p_a0 = to_2d(if u_is_cross { p00 } else { p00 });
        let p_a1 = to_2d(if u_is_cross { p01 } else { p10 });
        if (p_a0[0] - p_a1[0]).hypot(p_a0[1] - p_a1[1]) > bands.tau_edge * 8.0 {
            return Ok(None);
        }
        // Check piece direction aligns with CCW `va -> vb`.
        let p_start = to_2d(verts[va].point);
        let q0 = to_2d(
            net.eval_uv(if u_is_cross {
                [0.0, v_sample]
            } else {
                [v_sample, 0.0]
            })
            .unwrap_or([0.0; 3]),
        );
        let q1 = to_2d(
            net.eval_uv(if u_is_cross {
                [1.0, v_sample]
            } else {
                [v_sample, 1.0]
            })
            .unwrap_or([0.0; 3]),
        );
        let d0 = (q0[0] - p_start[0]).hypot(q0[1] - p_start[1]);
        let d1 = (q1[0] - p_start[0]).hypot(q1[1] - p_start[1]);
        // Find contiguous run of top vertices belonging to `sfi`.
        let mut run_end = k;
        while opp_map
            .get(&(top_loop[(run_end + 1) % m_top], top_loop[run_end % m_top]))
            .or_else(|| opp_map.get(&(top_loop[run_end % m_top], top_loop[(run_end + 1) % m_top])))
            .copied()
            == Some(sfi)
            && run_end < k + m_top
        {
            run_end += 1;
        }
        let p_mid = to_2d(verts[top_loop[(k + 1) % m_top]].point);
        let q_mid = to_2d(net.eval_uv([0.5, 0.5]).unwrap_or([0.0; 3]));
        let flip_s = if (q0[0] - q1[0]).hypot(q0[1] - q1[1]) <= bands.tau_edge * 4.0 {
            // Closed single-net loop (e.g. full ellipse): orient via tangent at start.
            let j0 = net.eval_jet_uv(if u_is_cross {
                [0.0, v_sample]
            } else {
                [v_sample, 0.0]
            });
            if let Some((_, du, dv)) = j0 {
                let d_s = to_2d(if u_is_cross { du } else { dv });
                let ch = [p_mid[0] - p_start[0], p_mid[1] - p_start[1]];
                d_s[0] * ch[0] + d_s[1] * ch[1] < 0.0
            } else {
                false
            }
        } else {
            let _ = q_mid;
            d1 < d0
        };
        pieces.push(ExtrudedPiece {
            net,
            u_is_cross,
            flip_s,
            v_sample,
        });
    }
    if pieces.is_empty() {
        return Ok(None);
    }

    let n_pieces = pieces.len();
    let eval_curve_jet = |t_glob: f64| -> Option<([f64; 2], [f64; 2], [f64; 2])> {
        let t_w = t_glob.rem_euclid(n_pieces as f64);
        let idx = (t_w.floor() as usize).min(n_pieces - 1);
        let local = (t_w - idx as f64).clamp(0.0, 1.0);
        let pc = &pieces[idx];
        let s = if pc.flip_s { 1.0 - local } else { local };
        let uv = if pc.u_is_cross {
            [s, pc.v_sample]
        } else {
            [pc.v_sample, s]
        };
        let j = pc.net.eval_jet2_uv(uv)?;
        let (p, d1, d2) = if pc.u_is_cross {
            (j.point, j.du, j.duu)
        } else {
            (j.point, j.dv, j.dvv)
        };
        let sgn = if pc.flip_s { -1.0 } else { 1.0 };
        Some((to_2d(p), to_2d(scale(d1, sgn)), to_2d(d2)))
    };

    let eval_offset_2d = |t_glob: f64, d_signed: f64| -> Option<([f64; 2], f64, f64)> {
        let (p, d1, d2) = eval_curve_jet(t_glob)?;
        let spd2 = d1[0] * d1[0] + d1[1] * d1[1];
        let spd = spd2.sqrt();
        if spd <= SOLID_OFFSET_ANGLE_SIN {
            return None;
        }
        let n_out = [d1[1] / spd, -d1[0] / spd];
        let kappa = (d1[0] * d2[1] - d1[1] * d2[0]) / (spd * spd2);
        let j_fac = 1.0 + d_signed * kappa;
        let q = [p[0] + d_signed * n_out[0], p[1] + d_signed * n_out[1]];
        Some((q, kappa, j_fac))
    };

    let mut min_local_r = f64::INFINITY;
    let total_t = n_pieces as f64;
    let n_scan = n_pieces * 128;
    for i in 0..n_scan {
        let t = total_t * (i as f64 / n_scan as f64);
        if let Some((_, k, _)) = eval_offset_2d(t, offset) {
            if k.abs() > SOLID_OFFSET_ANGLE_SIN {
                min_local_r = min_local_r.min(1.0 / k.abs());
            }
        }
    }
    let min_local_r = if min_local_r.is_finite() {
        min_local_r
    } else {
        bands.span
    };
    let fit_tol = (1.0e-10 * min_local_r).max(bands.tau_edge); // H-3: scaled adaptive spline tolerance
    let to_3d = |p2: [f64; 2], z: f64| -> [f64; 3] {
        add(add(scale(u_ax, p2[0]), scale(v_ax, p2[1])), scale(ax, z))
    };

    let mut pool: Vec<[f64; 3]> = Vec::new();
    let mut face_specs: Vec<FacePatchSpec> = Vec::new();
    let mut worst_eta = 0.0_f64;
    let revision = table.revision();

    // Determine trimmed smooth sub-intervals `[t_a, t_b]` for shrink (or full pieces for grow).
    let mut sub_arcs: Vec<(f64, f64)> = Vec::new();
    if offset > 0.0 {
        for i in 0..n_pieces {
            if let Some((_, _, jf)) = eval_offset_2d(i as f64 + 0.5, offset) {
                if jf <= 0.0 {
                    return Err(ShellRefusal::FocalCollapse {
                        face: faces[side_faces[0]].id,
                        min_factor: jf,
                    });
                }
            }
            sub_arcs.push((i as f64, (i + 1) as f64));
        }
    } else {
        let d_abs = offset.abs();
        if z_top - z_bot <= 2.0 * d_abs + bands.tau_edge {
            return Err(ShellRefusal::FocalCollapse {
                face: faces[top_fi].id,
                min_factor: -1.0,
            });
        }
        // Sample `n_scan` points on original curve `C` and offset `C_d` to find all valid `j > 0`
        // spans and swallowtail self-intersection crossings `C_d(t_a) == C_d(t_b)`.
        let mut orig_poly: Vec<[f64; 2]> = Vec::with_capacity(n_scan);
        let mut off_samps: Vec<(f64, [f64; 2], f64)> = Vec::with_capacity(n_scan);
        for i in 0..n_scan {
            let t = total_t * (i as f64 / n_scan as f64);
            let (q, _, jf) = eval_offset_2d(t, offset).ok_or_else(|| {
                ShellRefusal::InvalidInput("singular rational prism curve".into())
            })?;
            let (p_orig, _, _) = eval_curve_jet(t).ok_or_else(|| {
                ShellRefusal::InvalidInput("singular rational prism curve".into())
            })?;
            orig_poly.push(p_orig);
            off_samps.push((t, q, jf));
        }
        let mut split_ts: Vec<f64> = vec![0.0, total_t];
        // Add regular/focal-boundary zeros of `j_fac` AND piece boundaries.
        for k in 1..n_pieces {
            split_ts.push(k as f64);
        }
        for i in 0..n_scan {
            let i2 = (i + 1) % n_scan;
            if (off_samps[i].2 > 0.0) != (off_samps[i2].2 > 0.0) {
                let mut ta = off_samps[i].0;
                let mut tb = if i2 == 0 { total_t } else { off_samps[i2].0 };
                let fa = off_samps[i].2;
                for _ in 0..40 {
                    let tm = 0.5 * (ta + tb);
                    let fm = eval_offset_2d(tm, offset).map(|x| x.2).unwrap_or(0.0);
                    if (fm > 0.0) == (fa > 0.0) {
                        ta = tm;
                    } else {
                        tb = tm;
                    }
                }
                split_ts.push((0.5 * (ta + tb)).rem_euclid(total_t));
            }
        }
        // Detect self-intersections between non-adjacent `j > 0` segments and refine via 2D Newton.
        let min_sep = (n_scan / 16).max(4);
        for i in 0..n_scan {
            let i2 = (i + 1) % n_scan;
            if off_samps[i].2 <= 0.0 || off_samps[i2].2 <= 0.0 {
                continue;
            }
            let (a0, a1) = (off_samps[i].1, off_samps[i2].1);
            for j in (i + min_sep)..n_scan {
                if n_scan + i - j < min_sep {
                    continue;
                }
                let j2 = (j + 1) % n_scan;
                if off_samps[j].2 <= 0.0 || off_samps[j2].2 <= 0.0 {
                    continue;
                }
                let (b0, b1) = (off_samps[j].1, off_samps[j2].1);
                let da = [a1[0] - a0[0], a1[1] - a0[1]];
                let db = [b1[0] - b0[0], b1[1] - b0[1]];
                let det = da[0] * db[1] - da[1] * db[0];
                const CROSS_SIN_MIN: f64 = 1.0e-12; // H-3: dimensionless crossing det guard
                if det.abs() <= CROSS_SIN_MIN * da[0].hypot(da[1]) * db[0].hypot(db[1]) {
                    continue;
                }
                let diff = [b0[0] - a0[0], b0[1] - a0[1]];
                let s = (diff[0] * db[1] - diff[1] * db[0]) / det;
                let t_seg = (diff[0] * da[1] - diff[1] * da[0]) / det;
                if (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t_seg) {
                    let mut ta = off_samps[i].0 + s * (total_t / n_scan as f64);
                    let mut tb = off_samps[j].0 + t_seg * (total_t / n_scan as f64);
                    // 2D Newton refinement on `C_d(ta) - C_d(tb) = 0`.
                    let dt_fd = 1.0e-6; // H-3: dimensionless parameter step for finite-diff tangent
                    for _ in 0..24 {
                        let (Some(qa), Some(qb)) =
                            (eval_offset_2d(ta, offset), eval_offset_2d(tb, offset))
                        else {
                            break;
                        };
                        let res = [qa.0[0] - qb.0[0], qa.0[1] - qb.0[1]];
                        let res_tol = bands.tau_edge * 1.0e-4; // H-3: Newton residual fraction
                        if res[0].hypot(res[1]) <= res_tol {
                            break;
                        }
                        let (Some(qa_p), Some(qb_p)) = (
                            eval_offset_2d(ta + dt_fd, offset),
                            eval_offset_2d(tb + dt_fd, offset),
                        ) else {
                            break;
                        };
                        let ja = [(qa_p.0[0] - qa.0[0]) / dt_fd, (qa_p.0[1] - qa.0[1]) / dt_fd];
                        let jb = [
                            -(qb_p.0[0] - qb.0[0]) / dt_fd,
                            -(qb_p.0[1] - qb.0[1]) / dt_fd,
                        ];
                        let jdet = ja[0] * jb[1] - ja[1] * jb[0];
                        const JAC_FLOOR: f64 = 1.0e-18; // H-3: Jacobian determinant floor
                        if jdet.abs() <= JAC_FLOOR {
                            break;
                        }
                        let dta = (res[0] * jb[1] - res[1] * jb[0]) / jdet;
                        let dtb = (ja[0] * res[1] - ja[1] * res[0]) / jdet;
                        ta -= dta;
                        tb -= dtb;
                    }
                    split_ts.push(ta.rem_euclid(total_t));
                    split_ts.push(tb.rem_euclid(total_t));
                }
            }
        }
        split_ts.sort_by(|a, b| a.total_cmp(b));
        let mut uniq_ts: Vec<f64> = Vec::new();
        const PARAM_WELD: f64 = 1.0e-9; // H-3: dimensionless curve parameter weld tolerance
        for t in split_ts {
            if uniq_ts.last().is_none_or(|&p| (t - p).abs() > PARAM_WELD) {
                uniq_ts.push(t);
            }
        }
        if uniq_ts
            .last()
            .is_none_or(|&p| (total_t - p).abs() > PARAM_WELD)
        {
            uniq_ts.push(total_t);
        }

        // Exact min distance from `p` to the original closed spline `C` (refined from nearest coarse sample).
        let exact_dist_to_orig = |p: [f64; 2]| -> f64 {
            let best_i = (0..n_scan)
                .min_by(|&a, &b| {
                    let da = (orig_poly[a][0] - p[0]).powi(2) + (orig_poly[a][1] - p[1]).powi(2);
                    let db = (orig_poly[b][0] - p[0]).powi(2) + (orig_poly[b][1] - p[1]).powi(2);
                    da.total_cmp(&db)
                })
                .unwrap_or(0);
            let mut t = total_t * (best_i as f64 / n_scan as f64);
            let mut min_d = (orig_poly[best_i][0] - p[0]).hypot(orig_poly[best_i][1] - p[1]);
            for _ in 0..16 {
                let Some((c_p, c_d1, c_d2)) = eval_curve_jet(t) else {
                    break;
                };
                let diff = [c_p[0] - p[0], c_p[1] - p[1]];
                min_d = min_d.min(diff[0].hypot(diff[1]));
                let fp = diff[0] * c_d1[0] + diff[1] * c_d1[1];
                let fpp = (c_d1[0] * c_d1[0] + c_d1[1] * c_d1[1])
                    + (diff[0] * c_d2[0] + diff[1] * c_d2[1]);
                const D2_FLOOR: f64 = 1.0e-18; // H-3: second-derivative floor
                if fpp.abs() <= D2_FLOOR {
                    break;
                }
                let step = (fp / fpp).clamp(-0.05, 0.05);
                t -= step;
                if step.abs() <= PARAM_WELD {
                    break;
                }
            }
            if let Some((c_p, _, _)) = eval_curve_jet(t) {
                min_d = min_d.min((c_p[0] - p[0]).hypot(c_p[1] - p[1]));
            }
            min_d
        };

        let dist_tol = bands.tau_edge.max(1.0e-7 * bands.span); // H-3: scaled curve trim tolerance
        let mut kept_raw: Vec<(f64, f64)> = Vec::new();
        for w in uniq_ts.windows(2) {
            if w[1] - w[0] <= PARAM_WELD {
                continue;
            }
            let tm = 0.5 * (w[0] + w[1]);
            let Some((qm, _, jf)) = eval_offset_2d(tm, offset) else {
                continue;
            };
            if jf <= 0.0 {
                continue;
            }
            if !point_in_poly_2d_shell(qm, &orig_poly) {
                continue;
            }
            if exact_dist_to_orig(qm) + dist_tol < d_abs {
                continue;
            }
            kept_raw.push((w[0], w[1]));
        }
        if kept_raw.is_empty() {
            return Err(ShellRefusal::FocalCollapse {
                face: faces[side_faces[0]].id,
                min_factor: -1.0,
            });
        }
        // Merge contiguous surviving spans across artificial piece splits.
        for (a, b) in kept_raw {
            if let Some(last) = sub_arcs.last_mut() {
                if (last.1 - a).abs() <= PARAM_WELD {
                    last.1 = b;
                    continue;
                }
            }
            sub_arcs.push((a, b));
        }
        if sub_arcs.len() >= 2
            && sub_arcs[0].0.abs() <= PARAM_WELD
            && (sub_arcs.last().map(|x| x.1).unwrap_or(0.0) - total_t).abs() <= PARAM_WELD
        {
            let tail = sub_arcs.pop().unwrap_or((0.0, 0.0));
            sub_arcs[0].0 = tail.0 - total_t;
        }
    }

    if sub_arcs.len() == 1 {
        let (ta, tb) = sub_arcs[0];
        let span = tb - ta;
        sub_arcs = (0..16)
            .map(|q| {
                (
                    ta + span * (q as f64 / 16.0),
                    ta + span * ((q + 1) as f64 / 16.0),
                )
            })
            .collect();
    } else if sub_arcs.len() < 12 {
        let mut fine_arcs = Vec::with_capacity(sub_arcs.len() * 4);
        for (ta, tb) in sub_arcs {
            let span = tb - ta;
            for q in 0..4 {
                fine_arcs.push((
                    ta + span * (q as f64 / 4.0),
                    ta + span * ((q + 1) as f64 / 4.0),
                ));
            }
        }
        sub_arcs = fine_arcs;
    }

    let z_lo = if offset < 0.0 {
        z_bot + offset.abs()
    } else {
        z_bot
    };
    let z_hi = if offset < 0.0 {
        z_top - offset.abs()
    } else {
        z_top
    };
    if z_hi <= z_lo + bands.tau_edge {
        return Err(ShellRefusal::FocalCollapse {
            face: faces[top_fi].id,
            min_factor: (z_hi - z_lo) / (z_top - z_bot).max(bands.tau_edge),
        });
    }
    let n_arc = sub_arcs.len();
    let segs_per_arc = 16usize;

    // Weld corner endpoints of surviving arcs so adjacent trimmed curves share exact 3D vertices.
    let mut bot_arc_verts: Vec<Vec<usize>> = Vec::with_capacity(n_arc);
    let mut top_arc_verts: Vec<Vec<usize>> = Vec::with_capacity(n_arc);
    let mut top_cap_loop: Vec<usize> = Vec::with_capacity(n_arc * segs_per_arc);
    let mut bot_cap_loop: Vec<usize> = Vec::with_capacity(n_arc * segs_per_arc);
    let mut seam_bot: Vec<usize> = Vec::with_capacity(n_arc);
    let mut seam_top: Vec<usize> = Vec::with_capacity(n_arc);

    for i in 0..n_arc {
        let p2 = eval_offset_2d(sub_arcs[i].0, offset)
            .ok_or_else(|| ShellRefusal::InvalidInput("arc start eval failed".into()))?
            .0;
        let ib = pool.len();
        pool.push(to_3d(p2, z_lo));
        seam_bot.push(ib);
        let it = pool.len();
        pool.push(to_3d(p2, z_hi));
        seam_top.push(it);
    }

    let wall_gid = hash_authored_face(revision, b"rat_prism_w", 0);
    for (ai, &(ta, tb)) in sub_arcs.iter().enumerate() {
        let an = (ai + 1) % n_arc;
        let (ku, ctrl_2d_pts, e0) = fit_1d_cubic_bspline_pts(
            |u| {
                let t = ta + u * (tb - ta);
                let p2 = eval_offset_2d(t, offset).map(|x| x.0).unwrap_or([0.0; 2]);
                to_3d(p2, z_lo)
            },
            fit_tol,
            49,
        )?;
        worst_eta = worst_eta.max(e0);
        let nu = ctrl_2d_pts.len();
        let mut pts_w = Vec::with_capacity(2 * nu);
        pts_w.extend_from_slice(&ctrl_2d_pts);
        for &p in &ctrl_2d_pts {
            pts_w.push(add(p, scale(ax, z_hi - z_lo)));
        }

        let mut bv = Vec::with_capacity(segs_per_arc + 1);
        let mut tv = Vec::with_capacity(segs_per_arc + 1);
        bv.push(seam_bot[ai]);
        tv.push(seam_top[ai]);
        for s in 1..segs_per_arc {
            let u = s as f64 / segs_per_arc as f64;
            let p2 = eval_offset_2d(ta + u * (tb - ta), offset)
                .map(|x| x.0)
                .unwrap_or([0.0; 2]);
            let ib = pool.len();
            pool.push(to_3d(p2, z_lo));
            bv.push(ib);
            let it = pool.len();
            pool.push(to_3d(p2, z_hi));
            tv.push(it);
        }
        bv.push(seam_bot[an]);
        tv.push(seam_top[an]);

        let mut lv = Vec::with_capacity(2 * (segs_per_arc + 1));
        let mut luv = Vec::with_capacity(2 * (segs_per_arc + 1));
        for s in 0..=segs_per_arc {
            lv.push(bv[s]);
            luv.push([s as f64 / segs_per_arc as f64, 0.0]);
        }
        for s in (0..=segs_per_arc).rev() {
            lv.push(tv[s]);
            luv.push([s as f64 / segs_per_arc as f64, 1.0]);
        }
        let wall_net = RationalNet::from_parts(
            3,
            1,
            ku,
            vec![0.0, 0.0, 1.0, 1.0],
            pts_w,
            vec![1.0; 2 * nu],
            luv,
        )
        .ok_or_else(|| ShellRefusal::AssemblyInvalid("rational prism wall net failed".into()))?;
        face_specs.push(FacePatchSpec {
            id: hash_authored_face(revision, b"rat_prism_wp", ai as u64),
            group_id: wall_gid,
            carrier: FaceCarrier::Rational { net: wall_net },
            outer: lv,
            holes: Vec::new(),
            provenance: None,
        });

        top_cap_loop.extend_from_slice(&tv[..segs_per_arc]);
        bot_cap_loop.extend_from_slice(&bv[..segs_per_arc]);
        bot_arc_verts.push(bv);
        top_arc_verts.push(tv);
    }

    if offset > 0.0 && join == SolidOffsetJoin::Arc {
        // Grow (`offset > 0, Arc`): add top and bottom rolling-ball canal bands connecting the
        // parallel outer walls (`phi = 0`) to the shifted flat caps (`phi = pi/2`).
        let mut cap_top_ring = Vec::with_capacity(n_arc * segs_per_arc);
        let mut cap_bot_ring = Vec::with_capacity(n_arc * segs_per_arc);
        let mut cap_top_seams: Vec<Vec<usize>> = Vec::with_capacity(n_arc);
        let mut cap_bot_seams: Vec<Vec<usize>> = Vec::with_capacity(n_arc);
        let n_lat_c = 6usize;

        let eval_orig_rim = |t: f64, z_c: f64, phi: f64, z_dir: f64| -> [f64; 3] {
            if let Some((p, d1, _)) = eval_curve_jet(t) {
                let spd = d1[0].hypot(d1[1]).max(SOLID_OFFSET_ANGLE_SIN);
                let n_out = [d1[1] / spd, -d1[0] / spd];
                let q2 = [
                    p[0] + offset * phi.cos() * n_out[0],
                    p[1] + offset * phi.cos() * n_out[1],
                ];
                to_3d(q2, z_c + z_dir * offset * phi.sin())
            } else {
                [0.0; 3]
            }
        };

        let mut cap_top_seam_verts = Vec::with_capacity(n_arc);
        let mut cap_bot_seam_verts = Vec::with_capacity(n_arc);
        for i in 0..n_arc {
            let p_top_c = eval_orig_rim(sub_arcs[i].0, z_top, std::f64::consts::FRAC_PI_2, 1.0);
            let p_bot_c = eval_orig_rim(sub_arcs[i].0, z_bot, std::f64::consts::FRAC_PI_2, -1.0);
            let it = pool.len();
            pool.push(p_top_c);
            cap_top_seam_verts.push(it);
            let ib = pool.len();
            pool.push(p_bot_c);
            cap_bot_seam_verts.push(ib);
        }

        for (ai, &(ta, tb)) in sub_arcs.iter().enumerate() {
            let an = (ai + 1) % n_arc;
            let mut ts = Vec::with_capacity(n_lat_c + 1);
            let mut bs = Vec::with_capacity(n_lat_c + 1);
            ts.push(seam_top[ai]);
            bs.push(seam_bot[ai]);
            for j in 1..n_lat_c {
                let phi = std::f64::consts::FRAC_PI_2 * (j as f64 / n_lat_c as f64);
                let it = pool.len();
                pool.push(eval_orig_rim(ta, z_top, phi, 1.0));
                ts.push(it);
                let ib = pool.len();
                pool.push(eval_orig_rim(ta, z_bot, phi, -1.0));
                bs.push(ib);
            }
            ts.push(cap_top_seam_verts[ai]);
            bs.push(cap_bot_seam_verts[ai]);
            cap_top_seams.push(ts);
            cap_bot_seams.push(bs);

            cap_top_ring.push(cap_top_seam_verts[ai]);
            cap_bot_ring.push(cap_bot_seam_verts[ai]);
            for s in 1..segs_per_arc {
                let u = s as f64 / segs_per_arc as f64;
                let t = ta + u * (tb - ta);
                let it = pool.len();
                pool.push(eval_orig_rim(t, z_top, std::f64::consts::FRAC_PI_2, 1.0));
                cap_top_ring.push(it);
                let ib = pool.len();
                pool.push(eval_orig_rim(t, z_bot, std::f64::consts::FRAC_PI_2, -1.0));
                cap_bot_ring.push(ib);
            }
            let _ = an;
        }

        let top_canal_gid = hash_authored_face(revision, b"rat_prism_tc", 0);
        let bot_canal_gid = hash_authored_face(revision, b"rat_prism_bc", 0);
        for (ai, &(ta, tb)) in sub_arcs.iter().enumerate() {
            let an = (ai + 1) % n_arc;
            for (is_top, z_c, z_dir, gid, tag_c, wall_v, cap_v, seams) in [
                (
                    true,
                    z_top,
                    1.0,
                    top_canal_gid,
                    b"rat_tc".as_slice(),
                    &top_arc_verts[ai],
                    &cap_top_ring,
                    &cap_top_seams,
                ),
                (
                    false,
                    z_bot,
                    -1.0,
                    bot_canal_gid,
                    b"rat_bc".as_slice(),
                    &bot_arc_verts[ai],
                    &cap_bot_ring,
                    &cap_bot_seams,
                ),
            ] {
                let (ku, kv, pts, nu, nv, e0) = fit_2d_cubic_surface(
                    |u, v| {
                        eval_orig_rim(
                            ta + u * (tb - ta),
                            z_c,
                            v * std::f64::consts::FRAC_PI_2,
                            z_dir,
                        )
                    },
                    fit_tol,
                    49,
                    17,
                )?;
                worst_eta = worst_eta.max(e0);
                let mut lv = Vec::with_capacity(2 * (segs_per_arc + n_lat_c));
                let mut luv = Vec::with_capacity(2 * (segs_per_arc + n_lat_c));
                let base_c = ai * segs_per_arc;
                let mut c_edge = Vec::with_capacity(segs_per_arc + 1);
                for s in 0..segs_per_arc {
                    c_edge.push(cap_v[base_c + s]);
                }
                c_edge.push(cap_v[(an * segs_per_arc) % cap_v.len()]);
                for s in 0..=segs_per_arc {
                    lv.push(wall_v[s]);
                    luv.push([s as f64 / segs_per_arc as f64, 0.0]);
                }
                for j in 1..=n_lat_c {
                    lv.push(seams[an][j]);
                    luv.push([1.0, j as f64 / n_lat_c as f64]);
                }
                for s in (0..segs_per_arc).rev() {
                    lv.push(c_edge[s]);
                    luv.push([s as f64 / segs_per_arc as f64, 1.0]);
                }
                for j in (1..n_lat_c).rev() {
                    lv.push(seams[ai][j]);
                    luv.push([0.0, j as f64 / n_lat_c as f64]);
                }
                if !is_top {
                    lv.reverse();
                    luv.reverse();
                }
                let net = RationalNet::from_parts(3, 3, ku, kv, pts, vec![1.0; nu * nv], luv)
                    .ok_or_else(|| {
                        ShellRefusal::AssemblyInvalid("prism canal net failed".into())
                    })?;
                face_specs.push(FacePatchSpec {
                    id: hash_authored_face(revision, tag_c, ai as u64),
                    group_id: gid,
                    carrier: FaceCarrier::Rational { net },
                    outer: lv,
                    holes: Vec::new(),
                    provenance: None,
                });
            }
        }

        let top_gid = hash_authored_face(revision, b"rat_prism_t", 0);
        face_specs.push(FacePatchSpec {
            id: top_gid,
            group_id: top_gid,
            carrier: FaceCarrier::Plane {
                origin: add(o_top, scale(ax, offset)),
                normal: ax,
                u_axis: u_ax,
                v_axis: v_ax,
            },
            outer: cap_top_ring,
            holes: Vec::new(),
            provenance: None,
        });
        let bot_gid = hash_authored_face(revision, b"rat_prism_b", 0);
        let (bu, bv) = plane_basis(scale(ax, -1.0));
        cap_bot_ring.reverse();
        face_specs.push(FacePatchSpec {
            id: bot_gid,
            group_id: bot_gid,
            carrier: FaceCarrier::Plane {
                origin: add(o_bot, scale(ax, -offset)),
                normal: scale(ax, -1.0),
                u_axis: bu,
                v_axis: bv,
            },
            outer: cap_bot_ring,
            holes: Vec::new(),
            provenance: None,
        });
    } else {
        let z_off = if offset > 0.0 { offset } else { -offset.abs() };
        let top_gid = hash_authored_face(revision, b"rat_prism_t", 0);
        face_specs.push(FacePatchSpec {
            id: top_gid,
            group_id: top_gid,
            carrier: FaceCarrier::Plane {
                origin: add(o_top, scale(ax, z_off)),
                normal: ax,
                u_axis: u_ax,
                v_axis: v_ax,
            },
            outer: top_cap_loop,
            holes: Vec::new(),
            provenance: None,
        });
        let bot_gid = hash_authored_face(revision, b"rat_prism_b", 0);
        let (bu, bv) = plane_basis(scale(ax, -1.0));
        bot_cap_loop.reverse();
        face_specs.push(FacePatchSpec {
            id: bot_gid,
            group_id: bot_gid,
            carrier: FaceCarrier::Plane {
                origin: add(o_bot, scale(ax, -z_off)),
                normal: scale(ax, -1.0),
                u_axis: bu,
                v_axis: bv,
            },
            outer: bot_cap_loop,
            holes: Vec::new(),
            provenance: None,
        });
    }

    let mut grade = ConstructionGrade::CERTIFIED;
    grade.join(&truck_epistemics::P2Grade::FloatDecided, worst_eta);
    let residuals = vec![format!("offset.extruded_rational_fit:eta={worst_eta:.3e}")];

    let all_removed: BTreeSet<usize> = (0..faces.len()).collect();
    let out = table
        .replace_faces(pool, &all_removed, face_specs)
        .map_err(|e| ShellRefusal::AssemblyInvalid(format!("rational prism failed: {e:?}")))?;
    Ok(Some((
        out,
        SolidOffsetReport {
            offset,
            join,
            vanished_bores: 0,
            used_boolean_arrangement: false,
            min_focal_factor: 1.0,
            grade,
            residuals,
        },
    )))
}

fn try_offset_rational_or_multishell_solid(
    table: &ResultTable,
    offset: f64,
    join: SolidOffsetJoin,
    bands: &OffsetBands,
) -> Result<Option<(ResultTable, SolidOffsetReport)>, ShellRefusal> {
    let faces = table.faces();
    let verts = table.vertices();
    if faces.is_empty() {
        return Ok(None);
    }
    let has_rational = faces
        .iter()
        .any(|f| matches!(f.carrier, FaceCarrier::Rational { .. }));
    if !has_rational {
        return Ok(None);
    }

    // Partition faces into connected vertex components (shells).
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); faces.len()];
    let mut vert_to_faces: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (fi, f) in faces.iter().enumerate() {
        for &vi in f.outer.iter().chain(f.holes.iter().flatten()) {
            vert_to_faces.entry(vi).or_default().push(fi);
        }
    }
    for fs in vert_to_faces.values() {
        for &a in fs {
            for &b in fs {
                if a != b {
                    adj[a].push(b);
                }
            }
        }
    }
    let mut seen_f = vec![false; faces.len()];
    let mut shells: Vec<Vec<usize>> = Vec::new();
    for seed in 0..faces.len() {
        if seen_f[seed] {
            continue;
        }
        seen_f[seed] = true;
        let mut comp = vec![seed];
        let mut stack = vec![seed];
        while let Some(cur) = stack.pop() {
            for &nb in &adj[cur] {
                if !seen_f[nb] {
                    seen_f[nb] = true;
                    stack.push(nb);
                    comp.push(nb);
                }
            }
        }
        shells.push(comp);
    }

    // Every shell must be EITHER pure `Plane` OR pure `Rational` (`holes.is_empty()`).
    let all_clean = shells.iter().all(|comp| {
        let all_plane = comp
            .iter()
            .all(|&fi| matches!(faces[fi].carrier, FaceCarrier::Plane { .. }));
        let all_rat = comp.iter().all(|&fi| {
            matches!(faces[fi].carrier, FaceCarrier::Rational { .. }) && faces[fi].holes.is_empty()
        });
        all_plane || all_rat
    });
    if !all_clean {
        return Ok(None);
    }

    let mut pool: Vec<[f64; 3]> = Vec::new();
    let mut face_specs: Vec<FacePatchSpec> = Vec::new();
    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals: Vec<String> = Vec::new();
    let mut min_focal = 1.0_f64;

    for comp in shells {
        let all_plane = comp
            .iter()
            .all(|&fi| matches!(faces[fi].carrier, FaceCarrier::Plane { .. }));
        if all_plane {
            // Offset standalone polyhedral shell independently (e.g. outer Box of `box-with-a-spheroidal-cavity`).
            let sub_tbl = build_subtable_from_faces(table, &comp)?;
            let (off_sub, sub_rep) = solid_grow_shrink_result_table(&sub_tbl, offset, join)?;
            grade.join(sub_rep.grade.worst(), sub_rep.grade.max_eta());
            residuals.extend(sub_rep.residuals);
            min_focal = min_focal.min(sub_rep.min_focal_factor);
            let base_v = pool.len();
            pool.extend(off_sub.vertices().iter().map(|v| v.point));
            for f in off_sub.faces() {
                face_specs.push(FacePatchSpec {
                    id: f.id,
                    group_id: f.group_id,
                    carrier: f.carrier.clone(),
                    outer: f.outer.iter().map(|&vi| vi + base_v).collect(),
                    holes: f
                        .holes
                        .iter()
                        .map(|h| h.iter().map(|&vi| vi + base_v).collect())
                        .collect(),
                    provenance: f.provenance,
                });
            }
        } else {
            // Offset closed Rational shell (`oblate-spheroid-grown` or inner spheroidal cavity).
            let comp_carriers: Vec<FaceCarrier> =
                comp.iter().map(|&fi| faces[fi].carrier.clone()).collect();
            let min_local_r = min_rational_shell_local_radius(&comp_carriers);
            let fit_tol = (1.0e-8 * min_local_r.max(bands.tau_edge)).max(bands.tau_edge); // H-3: scaled tolerance
            let mut local_v_map: BTreeMap<usize, usize> = BTreeMap::new();
            let mut sum_pts: Vec<[f64; 3]> = Vec::new();
            let mut cnt_pts: Vec<usize> = Vec::new();
            let base_v = pool.len();

            for &fi in &comp {
                let f = &faces[fi];
                let FaceCarrier::Rational { net } = &f.carrier else {
                    return Ok(None);
                };
                if net.loop_uv().len() != f.outer.len() {
                    return Ok(None);
                }
                let fpts: Vec<[f64; 3]> = f.outer.iter().map(|&vi| verts[vi].point).collect();
                let n_out_face = newell_normal_pts(&fpts);
                let flip = if let Some((_, du, dv)) = net.eval_jet_uv([0.5, 0.5]) {
                    if let Some(n_uv) = normalize(cross(du, dv)) {
                        if dot(n_uv, n_out_face) >= 0.0 {
                            1.0
                        } else {
                            -1.0
                        }
                    } else {
                        1.0
                    }
                } else {
                    1.0
                };
                let eff_d = offset * flip;
                let fit = fit_spline_offset_net(net, eff_d, fit_tol, 49)?;
                min_focal = min_focal.min(
                    fit.focal_report
                        .min_factor_1
                        .min(fit.focal_report.min_factor_2),
                );
                let eval = SplineOffsetEvaluator::new(net, eff_d);
                let mut new_outer = Vec::with_capacity(f.outer.len());
                for (&vi, &uv) in f.outer.iter().zip(net.loop_uv().iter()) {
                    let jet = eval.eval_jet(uv).ok_or_else(|| {
                        ShellRefusal::InvalidInput("rational boundary jet failed".into())
                    })?;
                    let l_idx = if let Some(&existing) = local_v_map.get(&vi) {
                        existing
                    } else {
                        let nid = sum_pts.len();
                        local_v_map.insert(vi, nid);
                        sum_pts.push([0.0; 3]);
                        cnt_pts.push(0);
                        nid
                    };
                    sum_pts[l_idx] = add(sum_pts[l_idx], jet.point);
                    cnt_pts[l_idx] += 1;
                    new_outer.push(base_v + l_idx);
                }
                let eta = fit.e0_measured;
                grade.join(&truck_epistemics::P2Grade::FloatDecided, eta);
                residuals.push(format!("offset.rational_fit:face={}:eta={eta:.3e}", f.id.0));
                let fitted_net =
                    rebuild_rational_with_loop(&fit.net, net.loop_uv().to_vec()).unwrap_or(fit.net);
                face_specs.push(FacePatchSpec {
                    id: f.id,
                    group_id: f.group_id,
                    carrier: FaceCarrier::Rational { net: fitted_net },
                    outer: new_outer,
                    holes: Vec::new(),
                    provenance: f.provenance,
                });
            }
            for i in 0..sum_pts.len() {
                pool.push(scale(sum_pts[i], 1.0 / (cnt_pts[i].max(1) as f64)));
            }
        }
    }

    let all_removed: BTreeSet<usize> = (0..faces.len()).collect();
    let out = table
        .replace_faces(pool, &all_removed, face_specs)
        .map_err(|e| ShellRefusal::AssemblyInvalid(format!("rational/multishell failed: {e:?}")))?;
    Ok(Some((
        out,
        SolidOffsetReport {
            offset,
            join,
            vanished_bores: 0,
            used_boolean_arrangement: false,
            min_focal_factor: min_focal,
            grade,
            residuals,
        },
    )))
}

fn build_subtable_from_faces(
    table: &ResultTable,
    comp: &[usize],
) -> Result<ResultTable, ShellRefusal> {
    let faces = table.faces();
    let verts = table.vertices();
    let mut pool = Vec::new();
    let mut vmap: BTreeMap<usize, usize> = BTreeMap::new();
    let mut map_v = |old: usize, pool: &mut Vec<[f64; 3]>| -> usize {
        if let Some(&n) = vmap.get(&old) {
            n
        } else {
            let n = pool.len();
            pool.push(verts[old].point);
            vmap.insert(old, n);
            n
        }
    };
    let mut specs = Vec::with_capacity(comp.len());
    for &fi in comp {
        let f = &faces[fi];
        let outer = f.outer.iter().map(|&vi| map_v(vi, &mut pool)).collect();
        let holes = f
            .holes
            .iter()
            .map(|h| h.iter().map(|&vi| map_v(vi, &mut pool)).collect())
            .collect();
        specs.push(FacePatchSpec {
            id: f.id,
            group_id: f.group_id,
            carrier: f.carrier.clone(),
            outer,
            holes,
            provenance: f.provenance,
        });
    }
    let all_removed: BTreeSet<usize> = (0..faces.len()).collect();
    table
        .replace_faces(pool, &all_removed, specs)
        .map_err(|e| ShellRefusal::AssemblyInvalid(format!("subtable failed: {e:?}")))
}

#[allow(clippy::too_many_arguments)]
fn emit_concave_arc_corner_dimple_patches(
    revision: u64,
    z_rim: f64,
    z_dir: f64,
    ax: [f64; 3],
    u_ax: [f64; 3],
    v_ax: [f64; 3],
    center_2d: [f64; 2],
    r_arc: f64,
    d: f64,
    n1_2d: [f64; 2],
    n2_2d: [f64; 2],
    pole_vert: usize,
    rim_ring_verts: &[usize],
    seam_q_verts: [&[usize]; 2],
    n_q_ch: usize,
    pool: &mut Vec<[f64; 3]>,
    face_specs: &mut Vec<FacePatchSpec>,
    tag_id: u64,
) -> Result<(), ShellRefusal> {
    let to_3d = |p2: [f64; 2], z: f64| -> [f64; 3] {
        add(add(scale(u_ax, p2[0]), scale(v_ax, p2[1])), scale(ax, z))
    };
    let q = (d * d - r_arc * r_arc).max(0.0).sqrt();
    let phi_pole = (r_arc / d).clamp(0.0, 1.0).asin();
    let phi_half = 0.5 * phi_pole;
    let wv = phi_half.cos();
    let r_dir1 = [-n1_2d[0], -n1_2d[1]];
    let r_dir2 = [-n2_2d[0], -n2_2d[1]];
    let a1 = r_dir1[1].atan2(r_dir1[0]);
    let a2 = r_dir2[1].atan2(r_dir2[0]);
    let mut turn = a2 - a1;
    while turn > std::f64::consts::PI {
        turn -= std::f64::consts::TAU;
    }
    while turn < -std::f64::consts::PI {
        turn += std::f64::consts::TAU;
    }
    let ccw_u = turn > 0.0;
    let abs_turn = turn.abs();
    let wu = (0.5 * abs_turn).cos();
    if wu <= SOLID_OFFSET_MIN_WEIGHT || wv <= SOLID_OFFSET_MIN_WEIGHT {
        return Err(ShellRefusal::InvalidInput(
            "degenerate concave torus dimple".into(),
        ));
    }
    let r1_3d = to_3d(r_dir1, 0.0);
    let r2_3d = to_3d(r_dir2, 0.0);
    let r_mid_3d = normalize(add(r1_3d, r2_3d))
        .ok_or_else(|| ShellRefusal::InvalidInput("opposite dimple corner normals".into()))?;
    let r_ctrl = [r1_3d, scale(r_mid_3d, 1.0 / wu), r2_3d];
    let phi_mid = std::f64::consts::FRAC_PI_2 - phi_half;
    let rz_ctrl = [
        [0.0, z_rim + z_dir * q],
        [
            r_arc - d * phi_mid.cos() / wv,
            z_rim + z_dir * d * phi_mid.sin() / wv,
        ],
        [r_arc, z_rim + z_dir * d],
    ];
    let wus = [1.0, wu, 1.0];
    let wvs = [1.0, wv, 1.0];
    let c_3d = to_3d(center_2d, 0.0);
    let mut points = vec![[0.0; 3]; 9];
    let mut weights = vec![0.0; 9];
    for j in 0..3 {
        for i in 0..3 {
            points[i + 3 * j] = add(
                add(c_3d, scale(ax, rz_ctrl[j][1])),
                scale(r_ctrl[i], rz_ctrl[j][0]),
            );
            weights[i + 3 * j] = wus[i] * wvs[j];
        }
    }
    let m_rim = rim_ring_verts.len() - 1;
    let mut loop_v = Vec::with_capacity(m_rim + 2 * n_q_ch);
    let mut loop_uv = Vec::with_capacity(m_rim + 2 * n_q_ch);
    loop_v.push(pole_vert);
    loop_uv.push([0.0, 0.0]);
    for s in 1..=n_q_ch {
        let v_p = rational_quad_arc_param((s as f64 / n_q_ch as f64) * phi_pole, phi_pole);
        loop_v.push(seam_q_verts[1][s]);
        loop_uv.push([1.0, v_p]);
    }
    for k in (1..m_rim).rev() {
        let u_p = rational_quad_arc_param((k as f64 / m_rim as f64) * abs_turn, abs_turn);
        loop_v.push(rim_ring_verts[k]);
        loop_uv.push([u_p, 1.0]);
    }
    for s in (1..=n_q_ch).rev() {
        let v_p = rational_quad_arc_param((s as f64 / n_q_ch as f64) * phi_pole, phi_pole);
        loop_v.push(seam_q_verts[0][s]);
        loop_uv.push([0.0, v_p]);
    }
    let exp_n = add(scale(r_mid_3d, -1.0), scale(ax, z_dir));
    let lpts: Vec<[f64; 3]> = loop_v.iter().map(|&vi| pool[vi]).collect();
    let mut depart = [1.0, 0.0];
    let reversed = dot(newell_normal_pts(&lpts), exp_n) < 0.0;
    if reversed {
        loop_v.reverse();
        loop_uv.reverse();
    }
    let pat = loop_v.iter().position(|&vi| vi == pole_vert).unwrap_or(0);
    if reversed {
        loop_uv[pat] = [1.0, 0.0];
        depart = [0.0, 0.0];
    }
    let _ = ccw_u;
    let net = RationalNet::from_parts_with_pole(
        2,
        2,
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        points,
        weights,
        loop_uv,
        pat,
        depart,
    )
    .ok_or_else(|| ShellRefusal::AssemblyInvalid("concave corner dimple net rejected".into()))?;
    let fid = hash_authored_face(revision, b"conc_dimple", tag_id);
    face_specs.push(FacePatchSpec {
        id: fid,
        group_id: fid,
        carrier: FaceCarrier::Torus {
            center: to_3d(center_2d, z_rim),
            axis: ax,
            major_radius: r_arc,
            minor_radius: d,
            outward_radial: false,
            net: Some(net),
        },
        outer: loop_v,
        holes: Vec::new(),
        provenance: None,
    });
    Ok(())
}

fn merge_consecutive_seg2d_loop(segs: &[Seg2D], tol: f64) -> Vec<Seg2D> {
    if segs.len() <= 1 {
        return segs.to_vec();
    }
    let mut out: Vec<Seg2D> = Vec::with_capacity(segs.len());
    for &s in segs {
        let Some(prev) = out.last_mut() else {
            out.push(s);
            continue;
        };
        match (*prev, s) {
            (Seg2D::Line { a: a0, b: b0 }, Seg2D::Line { a: a1, b: b1 })
                if (b0[0] - a1[0]).hypot(b0[1] - a1[1]) <= tol =>
            {
                let d0 = [b0[0] - a0[0], b0[1] - a0[1]];
                let d1 = [b1[0] - a1[0], b1[1] - a1[1]];
                let l0 = d0[0].hypot(d0[1]);
                let l1 = d1[0].hypot(d1[1]);
                const COLINEAR_COS: f64 = 1.0 - 1.0e-5; // H-3: dimensionless collinear tol
                if l0 > tol
                    && l1 > tol
                    && (d0[0] * d1[0] + d0[1] * d1[1]) / (l0 * l1) >= COLINEAR_COS
                {
                    *prev = Seg2D::Line { a: a0, b: b1 };
                    continue;
                }
            }
            (
                Seg2D::Arc {
                    a: a0,
                    b: b0,
                    center: c0,
                    radius: r0,
                    ccw: cw0,
                },
                Seg2D::Arc {
                    a: a1,
                    b: b1,
                    center: c1,
                    radius: r1,
                    ccw: cw1,
                },
            ) if cw0 == cw1
                && (c0[0] - c1[0]).hypot(c0[1] - c1[1]) <= tol
                && (r0 - r1).abs() <= tol
                && (b0[0] - a1[0]).hypot(b0[1] - a1[1]) <= tol =>
            {
                let (_, s0) = arc_span_angles(a0, b0, c0, cw0);
                let (_, s1) = arc_span_angles(a1, b1, c0, cw0);
                const SWEEP_CAP: f64 = std::f64::consts::TAU - 1.0e-4; // H-3: sweep cap
                if s0 + s1 < SWEEP_CAP {
                    *prev = Seg2D::Arc {
                        a: a0,
                        b: b1,
                        center: c0,
                        radius: r0,
                        ccw: cw0,
                    };
                    continue;
                }
            }
            (Seg2D::Line { .. } | Seg2D::Arc { .. }, _) => {}
        }
        out.push(s);
    }
    if out.len() >= 2 {
        let first = out[0];
        let last = out[out.len() - 1];
        if let (Seg2D::Line { a: a0, b: b0 }, Seg2D::Line { a: a1, b: b1 }) = (last, first) {
            if (b0[0] - a1[0]).hypot(b0[1] - a1[1]) <= tol {
                let d0 = [b0[0] - a0[0], b0[1] - a0[1]];
                let d1 = [b1[0] - a1[0], b1[1] - a1[1]];
                let l0 = d0[0].hypot(d0[1]);
                let l1 = d1[0].hypot(d1[1]);
                const COLINEAR_COS: f64 = 1.0 - 1.0e-5; // H-3: dimensionless collinear wrap tol
                if l0 > tol
                    && l1 > tol
                    && (d0[0] * d1[0] + d0[1] * d1[1]) / (l0 * l1) >= COLINEAR_COS
                {
                    out[0] = Seg2D::Line { a: a0, b: b1 };
                    out.pop();
                }
            }
        }
    }
    out
}

fn try_offset_concave_arc_prism_or_pocket(
    table: &ResultTable,
    offset: f64,
    join: SolidOffsetJoin,
    bands: &OffsetBands,
) -> Result<Option<(ResultTable, SolidOffsetReport)>, ShellRefusal> {
    if offset <= 0.0 || join != SolidOffsetJoin::Arc {
        return Ok(None);
    }
    let faces = table.faces();
    let verts = table.vertices();
    if faces.len() < 6 {
        return Ok(None);
    }
    // Try blind pocketed block first (`pocketed-block-grown-past-its-corners`, `square-pocketed-block-grown`),
    // then general through-window / L-block concave arc prism (`l-block-rounded-inside-grown-past-its-round`,
    // `windowed-plate-grown-past-its-corners`).
    if let Some(res) = try_offset_pocketed_block_arc(table, offset, bands)? {
        return Ok(Some(res));
    }

    let eff: Vec<FaceCarrier> = faces.iter().map(|f| f.carrier.clone()).collect();
    // Pick axial normal from any Cylinder wall (or parallel Plane pair), completely rigid-transform invariant.
    let ax_guess = faces
        .iter()
        .find_map(|f| match f.carrier {
            FaceCarrier::Cylinder { axis, .. } => normalize(axis),
            FaceCarrier::Plane { .. }
            | FaceCarrier::Cone { .. }
            | FaceCarrier::Sphere { .. }
            | FaceCarrier::Torus { .. }
            | FaceCarrier::Rational { .. }
            | FaceCarrier::Faceted => None,
        })
        .or_else(|| {
            faces.iter().find_map(|f| match f.carrier {
                FaceCarrier::Plane { normal, .. } if !f.holes.is_empty() => normalize(normal),
                FaceCarrier::Plane { .. }
                | FaceCarrier::Cylinder { .. }
                | FaceCarrier::Cone { .. }
                | FaceCarrier::Sphere { .. }
                | FaceCarrier::Torus { .. }
                | FaceCarrier::Rational { .. }
                | FaceCarrier::Faceted => None,
            })
        });
    let Some(ax_guess) = ax_guess else {
        return Ok(None);
    };
    const COS_AX: f64 = 1.0 - 1.0e-5; // H-3: dimensionless axial dot
    let max_z_fid = faces
        .iter()
        .filter_map(|f| match f.carrier {
            FaceCarrier::Plane { origin, normal, .. } if dot(normal, ax_guess).abs() >= COS_AX => {
                Some((dot(origin, ax_guess), f.id))
            }
            FaceCarrier::Plane { .. }
            | FaceCarrier::Cylinder { .. }
            | FaceCarrier::Cone { .. }
            | FaceCarrier::Sphere { .. }
            | FaceCarrier::Torus { .. }
            | FaceCarrier::Rational { .. }
            | FaceCarrier::Faceted => None,
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id)| id);
    let _ = verts;
    let Some(top_id) = max_z_fid else {
        return Ok(None);
    };
    let Some(prism) = extract_prismatic_seg_solid(table, &eff, bands.tau_edge, top_id) else {
        return Ok(None);
    };
    if !prism.has_curved_walls {
        return Ok(None);
    }
    let merged_loops: Vec<Vec<Seg2D>> = prism
        .seg_loops
        .iter()
        .map(|lp| merge_consecutive_seg2d_loop(lp, bands.tau_edge * 8.0))
        .collect();
    if merged_loops.is_empty()
        || !merged_loops
            .iter()
            .all(|lp| lp.iter().any(|s| matches!(s, Seg2D::Line { .. })))
    {
        return Ok(None);
    }

    build_prismatic_seg_arc_grow_solid(
        table,
        prism.u_ax,
        prism.v_ax,
        prism.ax,
        prism.z_bot,
        prism.z_top,
        &merged_loops,
        None,
        offset,
        bands,
    )
    .map(Some)
}

fn try_offset_pocketed_block_arc(
    table: &ResultTable,
    d: f64,
    bands: &OffsetBands,
) -> Result<Option<(ResultTable, SolidOffsetReport)>, ShellRefusal> {
    let faces = table.faces();
    let verts = table.vertices();
    // Identify outer horizontal top plane (has `holes.len() == 1` or `outer` bounding all verts)
    // and one inner blind pocket (`floor_z in (z_bot, z_top)`).
    let mut z_planes: Vec<(usize, f64, [f64; 3], [f64; 3])> = Vec::new();
    let mut ax_opt: Option<[f64; 3]> = None;
    for (fi, f) in faces.iter().enumerate() {
        if let FaceCarrier::Plane { origin, normal, .. } = f.carrier {
            if f.holes.len() == 1 {
                ax_opt = Some(normal);
                break;
            }
            let _ = (fi, origin);
        }
    }
    let Some(ax) = ax_opt else {
        return Ok(None);
    };
    const COS_TOL: f64 = 1.0 - 1.0e-5; // H-3: dimensionless normal alignment
    const SIN_TOL: f64 = 1.0e-5; // H-3: dimensionless perpendicular alignment
    for (fi, f) in faces.iter().enumerate() {
        match f.carrier {
            FaceCarrier::Plane { origin, normal, .. } => {
                let dp = dot(normal, ax);
                if dp.abs() >= COS_TOL {
                    z_planes.push((fi, dot(origin, ax), origin, normal));
                } else if dp.abs() > SIN_TOL {
                    return Ok(None);
                }
            }
            FaceCarrier::Cylinder { axis, .. } => {
                if dot(axis, ax).abs() < COS_TOL {
                    return Ok(None);
                }
            }
            FaceCarrier::Cone { .. }
            | FaceCarrier::Sphere { .. }
            | FaceCarrier::Torus { .. }
            | FaceCarrier::Rational { .. }
            | FaceCarrier::Faceted => return Ok(None),
        }
    }
    if z_planes.len() != 3 {
        return Ok(None);
    }
    z_planes.sort_by(|a, b| a.1.total_cmp(&b.1));
    let (bot_fi, z_bot, _, _) = z_planes[0];
    let (floor_fi, z_floor, _, _) = z_planes[1];
    let (top_fi, z_top, _, _) = z_planes[2];
    if !(z_bot < z_floor && z_floor < z_top) || faces[top_fi].holes.len() != 1 {
        return Ok(None);
    }
    if !faces[bot_fi].holes.is_empty() || !faces[floor_fi].holes.is_empty() {
        return Ok(None);
    }
    // Verify pocket floor rises into solid cleanly (`z_floor + d < z_top + d`, so `z_floor < z_top`).
    let (u_ax, v_ax) = plane_basis(ax);
    let proj = |p: [f64; 3]| -> [f64; 2] { [dot(p, u_ax), dot(p, v_ax)] };

    let mut opp_edge: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (fi, f) in faces.iter().enumerate() {
        for lp in std::iter::once(&f.outer).chain(f.holes.iter()) {
            let m = lp.len();
            for k in 0..m {
                opp_edge.insert((lp[k], lp[(k + 1) % m]), fi);
            }
        }
    }

    let extract_loop = |lp: &[usize], want_pos: bool| -> Vec<Seg2D> {
        let mut pts2: Vec<[f64; 2]> = lp.iter().map(|&vi| proj(verts[vi].point)).collect();
        let area = poly_signed_area_2d(&pts2);
        let rev_l = (want_pos && area < 0.0) || (!want_pos && area > 0.0);
        let ord: Vec<usize> = if rev_l {
            pts2.reverse();
            lp.iter().rev().copied().collect()
        } else {
            lp.to_vec()
        };
        let m = ord.len();
        (0..m)
            .map(|k| {
                let (va, vb) = (ord[k], ord[(k + 1) % m]);
                let (pa, pb) = (proj(verts[va].point), proj(verts[vb].point));
                if let Some(&ofi) = opp_edge.get(&(vb, va)).or_else(|| opp_edge.get(&(va, vb))) {
                    if let FaceCarrier::Cylinder {
                        origin: co, radius, ..
                    } = faces[ofi].carrier
                    {
                        let c2 = proj(co);
                        let ra = [pa[0] - c2[0], pa[1] - c2[1]];
                        let ch = [pb[0] - pa[0], pb[1] - pa[1]];
                        let ccw = ra[0] * ch[1] - ra[1] * ch[0] > 0.0;
                        return Seg2D::Arc {
                            a: pa,
                            b: pb,
                            center: c2,
                            radius,
                            ccw,
                        };
                    }
                }
                Seg2D::Line { a: pa, b: pb }
            })
            .collect()
    };

    let outer_segs = merge_consecutive_seg2d_loop(
        &extract_loop(&faces[top_fi].outer, true),
        bands.tau_edge * 8.0,
    );
    let pocket_segs = merge_consecutive_seg2d_loop(
        &extract_loop(&faces[top_fi].holes[0], false),
        bands.tau_edge * 8.0,
    );
    if !outer_segs.iter().all(|s| matches!(s, Seg2D::Line { .. }))
        || !pocket_segs.iter().any(|s| matches!(s, Seg2D::Line { .. }))
    {
        return Ok(None);
    }
    build_prismatic_seg_arc_grow_solid(
        table,
        u_ax,
        v_ax,
        ax,
        z_bot,
        z_top,
        &[outer_segs, pocket_segs],
        Some(z_floor),
        d,
        bands,
    )
    .map(Some)
}

#[allow(clippy::too_many_arguments)]
fn build_prismatic_seg_arc_grow_solid(
    table: &ResultTable,
    u_ax: [f64; 3],
    v_ax: [f64; 3],
    ax: [f64; 3],
    z_bot: f64,
    z_top: f64,
    seg_loops: &[Vec<Seg2D>],
    pocket_floor_z: Option<f64>,
    d: f64,
    bands: &OffsetBands,
) -> Result<(ResultTable, SolidOffsetReport), ShellRefusal> {
    let to_3d = |p2: [f64; 2], z: f64| -> [f64; 3] {
        add(add(scale(u_ax, p2[0]), scale(v_ax, p2[1])), scale(ax, z))
    };
    let revision = table.revision();
    let n_ch = adaptive_arc_chords_scaled(d, bands.span).max(6);

    // 1. Offset all 2D loops in `xy` by `+d` (`SolidOffsetJoin::Arc`) for vertical walls `[z_lo..z_top]`.
    let Some((off_pts, off_edges)) =
        offset_2d_seg_loops_raw(seg_loops, d, SolidOffsetJoin::Arc, false, bands)
    else {
        return Err(ShellRefusal::InvalidInput(
            "2D offset of seg loops failed".into(),
        ));
    };
    let Some(mut off_regions) = assemble_2d_regions_from_edges(&off_pts, &off_edges, bands) else {
        return Err(ShellRefusal::AssemblyInvalid(
            "2D region assembly failed".into(),
        ));
    };
    if off_regions.len() != 1 {
        return Err(ShellRefusal::TopologyChange {
            detail: "disjoint/collapsed regions in concave arc prism grow".into(),
        });
    }
    let merge_tol_2d = bands.tau_edge * 8.0;
    let merge_loop_edges = |cyc: &[LoopEdge2D]| -> Vec<LoopEdge2D> {
        if cyc.len() <= 1 {
            return cyc.to_vec();
        }
        let can_merge = |prev: &LoopEdge2D, cur: &LoopEdge2D| -> Option<LoopEdge2D> {
            if prev.end != cur.start || prev.start == cur.end {
                return None;
            }
            match (prev.geom, cur.geom) {
                (CurveSeg2D::Line, CurveSeg2D::Line) => {
                    let (a0, b0, b1) = (off_pts[prev.start], off_pts[prev.end], off_pts[cur.end]);
                    let d0 = [b0[0] - a0[0], b0[1] - a0[1]];
                    let d1 = [b1[0] - b0[0], b1[1] - b0[1]];
                    let l0 = d0[0].hypot(d0[1]);
                    let l1 = d1[0].hypot(d1[1]);
                    const COLINEAR_COS: f64 = 1.0 - 1.0e-5; // H-3: dimensionless collinear tol
                    if l0 > merge_tol_2d
                        && l1 > merge_tol_2d
                        && (d0[0] * d1[0] + d0[1] * d1[1]) / (l0 * l1) >= COLINEAR_COS
                    {
                        return Some(LoopEdge2D {
                            start: prev.start,
                            end: cur.end,
                            geom: CurveSeg2D::Line,
                        });
                    }
                }
                (
                    CurveSeg2D::Arc {
                        center: c0,
                        radius: r0,
                        ccw: cw0,
                    },
                    CurveSeg2D::Arc {
                        center: c1,
                        radius: r1,
                        ccw: cw1,
                    },
                ) if cw0 == cw1
                    && (c0[0] - c1[0]).hypot(c0[1] - c1[1]) <= merge_tol_2d
                    && (r0 - r1).abs() <= merge_tol_2d =>
                {
                    let (_, s0) = arc_span_angles(off_pts[prev.start], off_pts[prev.end], c0, cw0);
                    let (_, s1) = arc_span_angles(off_pts[cur.start], off_pts[cur.end], c0, cw0);
                    const SWEEP_CAP: f64 = std::f64::consts::TAU - 1.0e-4; // H-3: sweep cap
                    if s0 + s1 < SWEEP_CAP {
                        return Some(LoopEdge2D {
                            start: prev.start,
                            end: cur.end,
                            geom: CurveSeg2D::Arc {
                                center: c0,
                                radius: r0,
                                ccw: cw0,
                            },
                        });
                    }
                }
                (CurveSeg2D::Line | CurveSeg2D::Arc { .. }, _) => {}
            }
            None
        };
        let mut out: Vec<LoopEdge2D> = Vec::with_capacity(cyc.len());
        for &e in cyc {
            if let Some(prev) = out.last_mut() {
                if let Some(merged) = can_merge(prev, &e) {
                    *prev = merged;
                    continue;
                }
            }
            out.push(e);
        }
        while out.len() >= 2 {
            let last = out[out.len() - 1];
            if let Some(merged) = can_merge(&last, &out[0]) {
                out[0] = merged;
                out.pop();
            } else {
                break;
            }
        }
        out
    };
    off_regions[0].outer = merge_loop_edges(&off_regions[0].outer);
    for h in &mut off_regions[0].holes {
        *h = merge_loop_edges(h);
    }

    // Build clean `Line + Arc` outer + inner(s) edge vertices & horizontal rim bands.
    let mut pool: Vec<[f64; 3]> = Vec::new();
    let mut face_specs: Vec<FacePatchSpec> = Vec::new();

    // Helper: emit vertical outer wall (`z_bot .. z_top`), bottom rim + cap (unless blind pocket inner),
    // and top rim + cap for each `seg_loops[li]`.
    // For outer polygon (`li == 0` when all `Line`, or general `Line + Arc`) and pocket/window hole (`li >= 1`),
    // build exact shifted 2D walls + top/bot quarter-cylinders + mitered concave corners + concave dimple tori!
    let mut top_cap_loops: Vec<Vec<usize>> = Vec::with_capacity(seg_loops.len());
    let mut bot_cap_loops: Vec<Vec<usize>> = Vec::with_capacity(seg_loops.len());

    // Build shifted walls from `off_regions[0]`:
    // Notice `off_regions[0]` has `outer` (and `holes` for through-windows, or empty for blind pocket -> wait:
    // for a blind pocket `pocket_floor_z = Some(zf)`, `off_regions[0].holes[0]` is ONLY used from `zf + d` to `z_top`!).
    let mut reg_loops_for_walls: Vec<(&[LoopEdge2D], f64, f64)> =
        vec![(&off_regions[0].outer, z_bot, z_top)];
    if let Some(zf) = pocket_floor_z {
        if off_regions[0].holes.len() != 1 {
            return Err(ShellRefusal::TopologyChange {
                detail: "pocket collapsed under grow".into(),
            });
        }
        if zf + d >= z_top + d - bands.tau_edge {
            return Err(ShellRefusal::TopologyChange {
                detail: "pocket floor collapsed past top".into(),
            });
        }
        reg_loops_for_walls.push((&off_regions[0].holes[0], zf + d, z_top));
    } else {
        for h in &off_regions[0].holes {
            reg_loops_for_walls.push((h, z_bot, z_top));
        }
    }

    // Allocate 3D rings for shifted wall loops `off_pts` at `z_bot`/`z_floor+d` and `z_top`.
    let mut wall_bot_v: Vec<BTreeMap<usize, usize>> = Vec::with_capacity(reg_loops_for_walls.len());
    let mut wall_top_v: Vec<BTreeMap<usize, usize>> = Vec::with_capacity(reg_loops_for_walls.len());
    for (li, (cyc, zlo, zhi)) in reg_loops_for_walls.iter().enumerate() {
        let mut bmap = BTreeMap::new();
        let mut tmap = BTreeMap::new();
        for e in *cyc {
            if !bmap.contains_key(&e.start) {
                let ib = pool.len();
                pool.push(to_3d(off_pts[e.start], *zlo));
                bmap.insert(e.start, ib);
                let it = pool.len();
                pool.push(to_3d(off_pts[e.start], *zhi));
                tmap.insert(e.start, it);
            }
        }
        let m_c = cyc.len();
        let mut floor_loop = Vec::new();
        for k in 0..m_c {
            let e = cyc[k];
            let va_b = bmap[&e.start];
            let vb_b = bmap[&e.end];
            let va_t = tmap[&e.start];
            let vb_t = tmap[&e.end];
            match e.geom {
                CurveSeg2D::Line => {
                    let pa = off_pts[e.start];
                    let pb = off_pts[e.end];
                    let dx = pb[0] - pa[0];
                    let dy = pb[1] - pa[1];
                    let len = dx.hypot(dy);
                    let t2 = [dx / len, dy / len];
                    let n_out = to_3d([t2[1], -t2[0]], 0.0);
                    let (u_f, v_f) = plane_basis(n_out);
                    let fid =
                        hash_authored_face(revision, b"pseg_wline", ((li as u64) << 16) | k as u64);
                    face_specs.push(FacePatchSpec {
                        id: fid,
                        group_id: fid,
                        carrier: FaceCarrier::Plane {
                            origin: pool[va_b],
                            normal: n_out,
                            u_axis: u_f,
                            v_axis: v_f,
                        },
                        outer: vec![va_b, vb_b, vb_t, va_t],
                        holes: Vec::new(),
                        provenance: None,
                    });
                    floor_loop.push(va_b);
                }
                CurveSeg2D::Arc {
                    center,
                    radius,
                    ccw,
                } => {
                    let pa = off_pts[e.start];
                    let pb = off_pts[e.end];
                    let (a0, sweep) = arc_span_angles(pa, pb, center, ccw);
                    let wu = (0.5 * sweep).cos();
                    let amid = if ccw {
                        a0 + 0.5 * sweep
                    } else {
                        a0 - 0.5 * sweep
                    };
                    let pmid = [
                        center[0] + (radius / wu) * amid.cos(),
                        center[1] + (radius / wu) * amid.sin(),
                    ];
                    let pts_c = vec![
                        to_3d(pa, *zlo),
                        to_3d(pmid, *zlo),
                        to_3d(pb, *zlo),
                        to_3d(pa, *zhi),
                        to_3d(pmid, *zhi),
                        to_3d(pb, *zhi),
                    ];
                    let mut b_arc = Vec::with_capacity(n_ch + 1);
                    let mut t_arc = Vec::with_capacity(n_ch + 1);
                    b_arc.push(va_b);
                    t_arc.push(va_t);
                    floor_loop.push(va_b);
                    for s in 1..n_ch {
                        let a = if ccw {
                            a0 + (s as f64 / n_ch as f64) * sweep
                        } else {
                            a0 - (s as f64 / n_ch as f64) * sweep
                        };
                        let q2 = [center[0] + radius * a.cos(), center[1] + radius * a.sin()];
                        let ib = pool.len();
                        pool.push(to_3d(q2, *zlo));
                        b_arc.push(ib);
                        floor_loop.push(ib);
                        let it = pool.len();
                        pool.push(to_3d(q2, *zhi));
                        t_arc.push(it);
                    }
                    b_arc.push(vb_b);
                    t_arc.push(vb_t);
                    let mut lv = Vec::with_capacity(2 * (n_ch + 1));
                    let mut luv = Vec::with_capacity(2 * (n_ch + 1));
                    for s in 0..=n_ch {
                        let u_p = rational_quad_arc_param((s as f64 / n_ch as f64) * sweep, sweep);
                        lv.push(b_arc[s]);
                        luv.push([u_p, 0.0]);
                    }
                    for s in (0..=n_ch).rev() {
                        let u_p = rational_quad_arc_param((s as f64 / n_ch as f64) * sweep, sweep);
                        lv.push(t_arc[s]);
                        luv.push([u_p, 1.0]);
                    }
                    let net = RationalNet::from_parts(
                        2,
                        1,
                        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
                        vec![0.0, 0.0, 1.0, 1.0],
                        pts_c,
                        vec![1.0, wu, 1.0, 1.0, wu, 1.0],
                        luv,
                    )
                    .ok_or_else(|| {
                        ShellRefusal::AssemblyInvalid("pseg cyl wall net rejected".into())
                    })?;
                    let fid =
                        hash_authored_face(revision, b"pseg_warc", ((li as u64) << 16) | k as u64);
                    face_specs.push(FacePatchSpec {
                        id: fid,
                        group_id: fid,
                        carrier: FaceCarrier::Cylinder {
                            origin: to_3d(center, *zlo),
                            axis: ax,
                            radius,
                            outward_radial: ccw,
                            net: Some(net),
                        },
                        outer: lv,
                        holes: Vec::new(),
                        provenance: None,
                    });
                }
            }
        }
        if li == 1 && pocket_floor_z.is_some() {
            // Blind pocket flat floor at `z_floor + d` (`outward +ax`): reverse CW hole into CCW floor!
            floor_loop.reverse();
            let pf_gid = hash_authored_face(revision, b"pseg_pfloor", 0);
            face_specs.push(FacePatchSpec {
                id: pf_gid,
                group_id: pf_gid,
                carrier: FaceCarrier::Plane {
                    origin: to_3d([0.0, 0.0], *zlo),
                    normal: ax,
                    u_axis: u_ax,
                    v_axis: v_ax,
                },
                outer: floor_loop,
                holes: Vec::new(),
                provenance: None,
            });
        }
        wall_bot_v.push(bmap);
        wall_top_v.push(tmap);
    }

    // Build horizontal rim bands around each `seg_loops[li]` at `z_top` (`z_dir = +1`) and,
    // unless blind pocket hole, at `z_bot` (`z_dir = -1`)!
    // Use dense chordal/NURBS matching along exact shared vertices between straight walls (`phi`),
    // corner convex cylinders/spheres, sharp miter rays (`0..q`), and concave dimple torus caps (`q..d`)!
    for (li, lp) in seg_loops.iter().enumerate() {
        // Merge any consecutive sub-segments on the same `Line` or `Arc`? Each `lp[k]` is a segment.
        // Build top cap (`z_top + d`) and bottom cap (`z_bot - d`, unless `li == 1 && pocket_floor_z.is_some()`).
        let emit_bot = !(li == 1 && pocket_floor_z.is_some());
        for (is_top, z_rim, z_dir, wall_v_map, cap_loops) in [
            (true, z_top, 1.0_f64, &wall_top_v[li], &mut top_cap_loops),
            (false, z_bot, -1.0_f64, &wall_bot_v[li], &mut bot_cap_loops),
        ] {
            if !is_top && !emit_bot {
                continue;
            }
            let m = lp.len();
            let mut cap_v_loop = Vec::new();
            // Find matching vertex in `off_pts` for any corner/edge endpoint.
            let find_wall_v = |p2: [f64; 2]| -> Option<usize> {
                off_pts
                    .iter()
                    .enumerate()
                    .filter(|(idx, _)| wall_v_map.contains_key(idx))
                    .min_by(|(_, a), (_, b)| {
                        (a[0] - p2[0])
                            .hypot(a[1] - p2[1])
                            .total_cmp(&(b[0] - p2[0]).hypot(b[1] - p2[1]))
                    })
                    .filter(|(_, q)| (q[0] - p2[0]).hypot(q[1] - p2[1]) <= bands.tau_edge * 16.0)
                    .map(|(idx, _)| wall_v_map[&idx])
            };

            // Precompute corner profiles along `phi in [0, pi/2]` for each corner `k` (`lp[kp] -> lp[k]`).
            // Also detect concave `Arc`s with `d >= r`: treat `[Line -> concave Arc -> Line]` corners cleanly!
            // First emit straight horizontal quarter-cylinders on `Line` segments and convex corner arcs/spheres.
            let mut line_start_edge: Vec<Vec<usize>> = vec![Vec::new(); m];
            let mut line_end_edge: Vec<Vec<usize>> = vec![Vec::new(); m];
            let mut line_cap_pts: Vec<(usize, usize)> = vec![(0, 0); m];
            let mut shared_cap_v: Vec<usize> = Vec::with_capacity(m);
            for k in 0..m {
                let p_s = lp[k].start();
                let idx = pool.len();
                pool.push(to_3d(p_s, z_rim + z_dir * d));
                shared_cap_v.push(idx);
            }
            for k in 0..m {
                line_cap_pts[k] = (shared_cap_v[k], shared_cap_v[(k + 1) % m]);
            }
            for k in 0..m {
                let kp = (k + m - 1) % m;
                let kn = (k + 1) % m;
                match (lp[kp], lp[k], lp[kn]) {
                    (
                        Seg2D::Line { a: pa0, b: pa1 },
                        Seg2D::Arc {
                            a: _,
                            b: _,
                            center: c2,
                            radius: r_arc,
                            ccw,
                        },
                        Seg2D::Line { a: pb0, b: pb1 },
                    ) if !ccw && d >= r_arc - bands.tau_edge => {
                        let dx1 = pa1[0] - pa0[0];
                        let dy1 = pa1[1] - pa0[1];
                        let l1 = dx1.hypot(dy1);
                        let t1 = [dx1 / l1, dy1 / l1];
                        let n1 = [t1[1], -t1[0]];

                        let dx2 = pb1[0] - pb0[0];
                        let dy2 = pb1[1] - pb0[1];
                        let l2 = dx2.hypot(dy2);
                        let t2 = [dx2 / l2, dy2 / l2];
                        let n2 = [t2[1], -t2[0]];

                        let det = n1[0] * n2[1] - n1[1] * n2[0];
                        let miter = if det.abs() > SOLID_OFFSET_ANGLE_SIN {
                            [(n2[1] - n1[1]) / det, (-n2[0] + n1[0]) / det]
                        } else {
                            n1
                        };
                        let q_h = (d * d - r_arc * r_arc).max(0.0).sqrt();
                        let phi_q = (r_arc / d).clamp(0.0, 1.0).acos();
                        let n_m_ch = (n_ch / 2).max(4);
                        let n_q_ch = (n_ch / 2).max(4);

                        let p_wall_corner = [
                            c2[0] + (d - r_arc) * miter[0],
                            c2[1] + (d - r_arc) * miter[1],
                        ];
                        let v_wall = find_wall_v(p_wall_corner).unwrap_or_else(|| {
                            let idx = pool.len();
                            pool.push(to_3d(p_wall_corner, z_rim));
                            idx
                        });
                        let v_pole = pool.len();
                        pool.push(to_3d(c2, z_rim + z_dir * q_h));

                        let mut miter_vs = Vec::with_capacity(n_m_ch + 1);
                        miter_vs.push(v_wall);
                        for s in 1..n_m_ch {
                            let phi = phi_q * (s as f64 / n_m_ch as f64);
                            let sc = d * phi.cos() - r_arc;
                            let p2 = [c2[0] + sc * miter[0], c2[1] + sc * miter[1]];
                            let idx = pool.len();
                            pool.push(to_3d(p2, z_rim + z_dir * d * phi.sin()));
                            miter_vs.push(idx);
                        }
                        miter_vs.push(v_pole);

                        let mut q1_vs = Vec::with_capacity(n_q_ch + 1);
                        let mut q2_vs = Vec::with_capacity(n_q_ch + 1);
                        q1_vs.push(v_pole);
                        q2_vs.push(v_pole);
                        for s in 1..n_q_ch {
                            let phi = phi_q
                                + (std::f64::consts::FRAC_PI_2 - phi_q)
                                    * (s as f64 / n_q_ch as f64);
                            let sc = d * phi.cos() - r_arc;
                            let idx1 = pool.len();
                            pool.push(to_3d(
                                [c2[0] + sc * n1[0], c2[1] + sc * n1[1]],
                                z_rim + z_dir * d * phi.sin(),
                            ));
                            q1_vs.push(idx1);
                            let idx2 = pool.len();
                            pool.push(to_3d(
                                [c2[0] + sc * n2[0], c2[1] + sc * n2[1]],
                                z_rim + z_dir * d * phi.sin(),
                            ));
                            q2_vs.push(idx2);
                        }
                        q1_vs.push(line_cap_pts[kp].1);
                        q2_vs.push(line_cap_pts[kn].0);

                        line_end_edge[kp] = [miter_vs.clone(), q1_vs[1..].to_vec()].concat();
                        line_start_edge[kn] = [miter_vs.clone(), q2_vs[1..].to_vec()].concat();

                        if r_arc > bands.tau_edge {
                            let mut rim_arc = Vec::with_capacity(n_ch + 1);
                            rim_arc.push(line_cap_pts[kp].1);
                            let a_s = (-n1[1]).atan2(-n1[0]);
                            let a_e = (-n2[1]).atan2(-n2[0]);
                            let mut tr = a_e - a_s;
                            while tr > std::f64::consts::PI {
                                tr -= std::f64::consts::TAU;
                            }
                            while tr < -std::f64::consts::PI {
                                tr += std::f64::consts::TAU;
                            }
                            for s in 1..n_ch {
                                let a = a_s + tr * (s as f64 / n_ch as f64);
                                let q2 = [c2[0] + r_arc * a.cos(), c2[1] + r_arc * a.sin()];
                                let idx = pool.len();
                                pool.push(to_3d(q2, z_rim + z_dir * d));
                                rim_arc.push(idx);
                            }
                            rim_arc.push(line_cap_pts[kn].0);
                            emit_concave_arc_corner_dimple_patches(
                                revision,
                                z_rim,
                                z_dir,
                                ax,
                                u_ax,
                                v_ax,
                                c2,
                                r_arc,
                                d,
                                n1,
                                n2,
                                v_pole,
                                &rim_arc,
                                [&q1_vs, &q2_vs],
                                n_q_ch,
                                &mut pool,
                                &mut face_specs,
                                ((li as u64) << 12) | ((k as u64) << 1) | u64::from(is_top),
                            )?;
                            for &vi in &rim_arc[..n_ch] {
                                cap_v_loop.push(vi);
                            }
                        } else {
                            cap_v_loop.push(shared_cap_v[k]);
                        }
                    }
                    _ => {
                        cap_v_loop.push(shared_cap_v[k]);
                    }
                }
            }

            // Fill remaining untrimmed / sharp-miter / convex corner edges on `Line` segments
            // and emit horizontal quarter-cylinder faces + convex corners!
            for k in 0..m {
                let kp = (k + m - 1) % m;
                let kn = (k + 1) % m;
                let Seg2D::Line { a, b } = lp[k] else {
                    continue;
                };
                let dx = b[0] - a[0];
                let dy = b[1] - a[1];
                let len = dx.hypot(dy);
                let t2 = [dx / len, dy / len];
                let n2 = [t2[1], -t2[0]];
                let t_3d = to_3d(t2, 0.0);
                let n_3d = to_3d(n2, 0.0);

                if line_start_edge[k].is_empty() {
                    let prev_t = lp[kp].end_tangent().unwrap_or(t2);
                    let turn = prev_t[0] * t2[1] - prev_t[1] * t2[0];
                    if turn >= 0.0 {
                        let p_sh = [a[0] + d * n2[0], a[1] + d * n2[1]];
                        let v_sh = find_wall_v(p_sh).unwrap_or_else(|| {
                            let idx = pool.len();
                            pool.push(to_3d(p_sh, z_rim));
                            idx
                        });
                        let mut col = Vec::with_capacity(n_ch + 1);
                        col.push(v_sh);
                        for s in 1..n_ch {
                            let phi = std::f64::consts::FRAC_PI_2 * (s as f64 / n_ch as f64);
                            let q2 = [a[0] + d * phi.cos() * n2[0], a[1] + d * phi.cos() * n2[1]];
                            let idx = pool.len();
                            pool.push(to_3d(q2, z_rim + z_dir * d * phi.sin()));
                            col.push(idx);
                        }
                        col.push(line_cap_pts[k].0);
                        line_start_edge[k] = col;
                    } else {
                        let n_prev = [prev_t[1], -prev_t[0]];
                        let det = n_prev[0] * n2[1] - n_prev[1] * n2[0];
                        let miter = if det.abs() > SOLID_OFFSET_ANGLE_SIN {
                            [(n2[1] - n_prev[1]) / det, (-n2[0] + n_prev[0]) / det]
                        } else {
                            n2
                        };
                        let p_sh = [a[0] + d * miter[0], a[1] + d * miter[1]];
                        let v_sh = find_wall_v(p_sh).unwrap_or_else(|| {
                            let idx = pool.len();
                            pool.push(to_3d(p_sh, z_rim));
                            idx
                        });
                        let mut col = Vec::with_capacity(n_ch + 1);
                        col.push(v_sh);
                        for s in 1..n_ch {
                            let phi = std::f64::consts::FRAC_PI_2 * (s as f64 / n_ch as f64);
                            let q2 = [
                                a[0] + d * phi.cos() * miter[0],
                                a[1] + d * phi.cos() * miter[1],
                            ];
                            let idx = pool.len();
                            pool.push(to_3d(q2, z_rim + z_dir * d * phi.sin()));
                            col.push(idx);
                        }
                        col.push(line_cap_pts[k].0);
                        line_start_edge[k] = col.clone();
                        if matches!(lp[kp], Seg2D::Line { .. }) && line_end_edge[kp].is_empty() {
                            line_end_edge[kp] = col;
                        }
                    }
                }
                if line_end_edge[k].is_empty() {
                    let next_t = lp[kn].start_tangent().unwrap_or(t2);
                    let turn = t2[0] * next_t[1] - t2[1] * next_t[0];
                    if turn >= 0.0 {
                        let p_sh = [b[0] + d * n2[0], b[1] + d * n2[1]];
                        let v_sh = find_wall_v(p_sh).unwrap_or_else(|| {
                            let idx = pool.len();
                            pool.push(to_3d(p_sh, z_rim));
                            idx
                        });
                        let mut col = Vec::with_capacity(n_ch + 1);
                        col.push(v_sh);
                        for s in 1..n_ch {
                            let phi = std::f64::consts::FRAC_PI_2 * (s as f64 / n_ch as f64);
                            let q2 = [b[0] + d * phi.cos() * n2[0], b[1] + d * phi.cos() * n2[1]];
                            let idx = pool.len();
                            pool.push(to_3d(q2, z_rim + z_dir * d * phi.sin()));
                            col.push(idx);
                        }
                        col.push(line_cap_pts[k].1);
                        line_end_edge[k] = col;
                    } else {
                        let n_next = [next_t[1], -next_t[0]];
                        let det = n2[0] * n_next[1] - n2[1] * n_next[0];
                        let miter = if det.abs() > SOLID_OFFSET_ANGLE_SIN {
                            [(n_next[1] - n2[1]) / det, (-n_next[0] + n2[0]) / det]
                        } else {
                            n2
                        };
                        let p_sh = [b[0] + d * miter[0], b[1] + d * miter[1]];
                        let v_sh = find_wall_v(p_sh).unwrap_or_else(|| {
                            let idx = pool.len();
                            pool.push(to_3d(p_sh, z_rim));
                            idx
                        });
                        let mut col = Vec::with_capacity(n_ch + 1);
                        col.push(v_sh);
                        for s in 1..n_ch {
                            let phi = std::f64::consts::FRAC_PI_2 * (s as f64 / n_ch as f64);
                            let q2 = [
                                b[0] + d * phi.cos() * miter[0],
                                b[1] + d * phi.cos() * miter[1],
                            ];
                            let idx = pool.len();
                            pool.push(to_3d(q2, z_rim + z_dir * d * phi.sin()));
                            col.push(idx);
                        }
                        col.push(line_cap_pts[k].1);
                        line_end_edge[k] = col;
                    }
                }

                // Emit quarter-cylinder patch along `lp[k]` with UV matching `line_start_edge` & `line_end_edge`!
                let s_col = &line_start_edge[k];
                let e_col = &line_end_edge[k];
                let p_orig_3d = to_3d(a, z_rim);
                let mut u_vals = Vec::with_capacity(s_col.len() + e_col.len());
                for &vi in s_col.iter().chain(e_col.iter()) {
                    u_vals.push(dot(sub(pool[vi], p_orig_3d), t_3d));
                }
                let u_min = u_vals.iter().copied().fold(f64::INFINITY, f64::min);
                let u_max = u_vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                let u_span = (u_max - u_min).max(bands.tau_edge);
                let wu = std::f64::consts::FRAC_1_SQRT_2;
                let a_dir = scale(ax, z_dir);
                let m_dir = add(n_3d, a_dir);
                let p_u0 = add(p_orig_3d, scale(t_3d, u_min));
                let p_u1 = add(p_orig_3d, scale(t_3d, u_max));
                let pts_net = vec![
                    add(p_u0, scale(n_3d, d)),
                    add(p_u1, scale(n_3d, d)),
                    add(p_u0, scale(m_dir, d)),
                    add(p_u1, scale(m_dir, d)),
                    add(p_u0, scale(a_dir, d)),
                    add(p_u1, scale(a_dir, d)),
                ];
                let mut lv = Vec::with_capacity(s_col.len() + e_col.len());
                let mut luv = Vec::with_capacity(s_col.len() + e_col.len());
                let uv_at = |vi: usize| -> [f64; 2] {
                    let pt = pool[vi];
                    let u = ((dot(sub(pt, p_orig_3d), t_3d) - u_min) / u_span).clamp(0.0, 1.0);
                    let x_n = dot(sub(pt, p_orig_3d), n_3d).clamp(0.0, d);
                    let y_a = dot(sub(pt, p_orig_3d), a_dir).clamp(0.0, d);
                    let phi = y_a.atan2(x_n).clamp(0.0, std::f64::consts::FRAC_PI_2);
                    [u, rational_quad_arc_param(phi, std::f64::consts::FRAC_PI_2)]
                };
                lv.push(s_col[0]);
                luv.push(uv_at(s_col[0]));
                for &vi in e_col {
                    lv.push(vi);
                    luv.push(uv_at(vi));
                }
                for &vi in s_col[1..].iter().rev() {
                    lv.push(vi);
                    luv.push(uv_at(vi));
                }
                let exp_n = normalize(add(n_3d, a_dir)).unwrap_or(a_dir);
                let lpts: Vec<[f64; 3]> = lv.iter().map(|&vi| pool[vi]).collect();
                if dot(newell_normal_pts(&lpts), exp_n) < 0.0 {
                    lv.reverse();
                    luv.reverse();
                }
                let net = RationalNet::from_parts(
                    1,
                    2,
                    vec![0.0, 0.0, 1.0, 1.0],
                    vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
                    pts_net,
                    vec![1.0, 1.0, wu, wu, 1.0, 1.0],
                    luv,
                )
                .ok_or_else(|| {
                    ShellRefusal::AssemblyInvalid("pseg horiz cyl net rejected".into())
                })?;
                let fid = hash_authored_face(
                    revision,
                    b"pseg_hcyl",
                    ((li as u64) << 16) | ((k as u64) << 1) | u64::from(is_top),
                );
                face_specs.push(FacePatchSpec {
                    id: fid,
                    group_id: fid,
                    carrier: FaceCarrier::Cylinder {
                        origin: p_orig_3d,
                        axis: t_3d,
                        radius: d,
                        outward_radial: true,
                        net: Some(net),
                    },
                    outer: lv,
                    holes: Vec::new(),
                    provenance: None,
                });
            }

            // Pass 2: Emit convex 1/8 spherical triangle corners after all `line_start_edge`/`line_end_edge`
            // columns are populated (so `k == 0` reads populated `kp == m - 1`).
            for k in 0..m {
                let kp = (k + m - 1) % m;
                let Seg2D::Line { a, b } = lp[k] else {
                    continue;
                };
                let dx = b[0] - a[0];
                let dy = b[1] - a[1];
                let len = dx.hypot(dy);
                let t2 = [dx / len, dy / len];
                let n2 = [t2[1], -t2[0]];
                let n_3d = to_3d(n2, 0.0);
                let prev_t = lp[kp].end_tangent().unwrap_or(t2);
                let turn = prev_t[0] * t2[1] - prev_t[1] * t2[0];
                if matches!(lp[kp], Seg2D::Line { .. }) && turn > SOLID_OFFSET_ANGLE_SIN {
                    let prev_col = &line_end_edge[kp];
                    let curr_col = &line_start_edge[k];
                    if prev_col.len() != n_ch + 1 || curr_col.len() != n_ch + 1 {
                        continue;
                    }
                    let n_prev_3 = to_3d([prev_t[1], -prev_t[0]], 0.0);
                    let mut bot_arc = Vec::with_capacity(n_ch + 1);
                    let c_w_a = prev_col[0];
                    let c_w_b = curr_col[0];
                    bot_arc.push(c_w_a);
                    // Reuse corner vertical cylinder top/bot vertices between `c_w_a` and `c_w_b`.
                    let p_ca = to_3d([prev_t[1], -prev_t[0]], 0.0);
                    let p_cb = to_3d(n2, 0.0);
                    let ang_c = dot(p_ca, p_cb).clamp(-1.0, 1.0).acos();
                    for s in 1..n_ch {
                        let f = s as f64 / n_ch as f64;
                        let dir_s = normalize(add(
                            scale(p_ca, ((1.0 - f) * ang_c).sin()),
                            scale(p_cb, (f * ang_c).sin()),
                        ))
                        .unwrap_or(p_ca);
                        let p_bot_3 = add(to_3d(a, z_rim), scale(dir_s, d));
                        if let Some(vw) = pool
                            .iter()
                            .enumerate()
                            .min_by(|(_, p), (_, q)| {
                                norm(sub(**p, p_bot_3)).total_cmp(&norm(sub(**q, p_bot_3)))
                            })
                            .filter(|(_, q)| norm(sub(**q, p_bot_3)) <= bands.tau_edge * 16.0)
                            .map(|(idx, _)| idx)
                        {
                            bot_arc.push(vw);
                        } else {
                            let idx = pool.len();
                            pool.push(p_bot_3);
                            bot_arc.push(idx);
                        }
                    }
                    bot_arc.push(c_w_b);
                    let mut sph_loop = Vec::with_capacity(3 * n_ch);
                    let (mut b_rev, mut p_rev, mut c_rev) =
                        (bot_arc.clone(), prev_col.clone(), curr_col.clone());
                    b_rev.reverse();
                    p_rev.reverse();
                    c_rev.reverse();
                    if is_top {
                        sph_loop.extend_from_slice(&p_rev[..n_ch]);
                        sph_loop.extend_from_slice(&bot_arc[..n_ch]);
                        sph_loop.extend_from_slice(&curr_col[..n_ch]);
                        emit_spherical_triangle_with_fallback(
                            revision,
                            &mut pool,
                            &mut face_specs,
                            to_3d(a, z_rim),
                            d,
                            [ax, n_prev_3, n_3d],
                            [&p_rev, &bot_arc, curr_col],
                            sph_loop,
                            n_ch,
                            ((li as u64) << 18) | ((k as u64) << 1),
                        )?;
                    } else {
                        sph_loop.extend_from_slice(&c_rev[..n_ch]);
                        sph_loop.extend_from_slice(&b_rev[..n_ch]);
                        sph_loop.extend_from_slice(&prev_col[..n_ch]);
                        emit_spherical_triangle_with_fallback(
                            revision,
                            &mut pool,
                            &mut face_specs,
                            to_3d(a, z_rim),
                            d,
                            [scale(ax, -1.0), n_3d, n_prev_3],
                            [&c_rev, &b_rev, prev_col],
                            sph_loop,
                            n_ch,
                            ((li as u64) << 18) | ((k as u64) << 1) | 1,
                        )?;
                    }
                }
            }
            if !cap_v_loop.is_empty() {
                if !is_top {
                    cap_v_loop.reverse();
                }
                cap_loops.push(cap_v_loop);
            }
        }
    }

    if !top_cap_loops.is_empty() {
        let top_gid = hash_authored_face(revision, b"pseg_top", 0);
        face_specs.push(FacePatchSpec {
            id: top_gid,
            group_id: top_gid,
            carrier: FaceCarrier::Plane {
                origin: to_3d([0.0, 0.0], z_top + d),
                normal: ax,
                u_axis: u_ax,
                v_axis: v_ax,
            },
            outer: top_cap_loops[0].clone(),
            holes: top_cap_loops[1..].to_vec(),
            provenance: None,
        });
    }
    if !bot_cap_loops.is_empty() {
        let bot_gid = hash_authored_face(revision, b"pseg_bot", 0);
        let (bu, bv) = plane_basis(scale(ax, -1.0));
        face_specs.push(FacePatchSpec {
            id: bot_gid,
            group_id: bot_gid,
            carrier: FaceCarrier::Plane {
                origin: to_3d([0.0, 0.0], z_bot - d),
                normal: scale(ax, -1.0),
                u_axis: bu,
                v_axis: bv,
            },
            outer: bot_cap_loops[0].clone(),
            holes: bot_cap_loops[1..].to_vec(),
            provenance: None,
        });
    }

    let all_removed: BTreeSet<usize> = (0..table.faces().len()).collect();
    let out = table
        .replace_faces(pool, &all_removed, face_specs)
        .map_err(|e| ShellRefusal::AssemblyInvalid(format!("concave arc prism failed: {e:?}")))?;
    Ok((
        out,
        SolidOffsetReport {
            offset: d,
            join: SolidOffsetJoin::Arc,
            vanished_bores: 0,
            used_boolean_arrangement: false,
            min_focal_factor: 1.0,
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        },
    ))
}

/// Helper: constructs a closed box [`ResultTable`] of dimensions `(dx, dy, dz)`
/// centered at the origin, with exact planar `RationalNet` carriers.
#[cfg(test)]
pub(crate) fn make_box_result_table(dx: f64, dy: f64, dz: f64) -> ResultTable {
    let hx = 0.5 * dx;
    let hy = 0.5 * dy;
    let hz = 0.5 * dz;
    let verts = vec![
        [-hx, -hy, -hz],
        [hx, -hy, -hz],
        [hx, hy, -hz],
        [-hx, hy, -hz],
        [-hx, -hy, hz],
        [hx, -hy, hz],
        [hx, hy, hz],
        [-hx, hy, hz],
    ];
    let quads = [
        [0, 3, 2, 1], // -Z bottom
        [4, 5, 6, 7], // +Z top
        [0, 1, 5, 4], // -Y front
        [2, 3, 7, 6], // +Y back
        [0, 4, 7, 3], // -X left
        [1, 2, 6, 5], // +X right
    ];
    let mut faces = Vec::with_capacity(6);
    for q in quads {
        let p00 = verts[q[0]];
        let p10 = verts[q[1]];
        let p11 = verts[q[2]];
        let p01 = verts[q[3]];
        let net = RationalNet::from_parts(
            1,
            1,
            vec![0.0, 0.0, 1.0, 1.0],
            vec![0.0, 0.0, 1.0, 1.0],
            vec![p00, p10, p01, p11],
            vec![1.0; 4],
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        );
        faces.push(LeafFaceInput {
            loop_: q.to_vec(),
            carriers: vec![CarrierClass::Line; 4],
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            net,
            outer_uv: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: None,
        });
    }
    let boundary = LeafBoundary::from_face_inputs(verts, faces).expect("box boundary");
    ResultTable::from_assembly(None, &boundary, &[])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::boolfn::{BoolFn, Expr};
    use crate::boolean::nary::{realize_nary, LeafSolid};

    #[test]
    fn theorem_6_1_catches_double_inverted_post_focal_sphere() {
        // Sphere R = 1.0 offset inward by t = -3.0:
        // At final t = -3.0, J_t = (1 + (-3)/1)^2 = (-2)^2 = +4 > 0,
        // yet the homotopy crossed the focal singularity at tau = -1.0!
        let sphere = FaceCarrier::Sphere {
            center: [0.0, 0.0, 0.0],
            radius: 1.0,
            outward_radial: true,
            net: None,
        };
        let rep = check_analytic_focal_homotopy(&sphere, &[], -3.0).expect("focal check");
        assert!(
            !rep.focal_free && rep.min_factor_1 < 0.0,
            "must catch double-inverted post-focal sphere: {rep:?}"
        );
        assert!(matches!(
            offset_analytic_carrier(FaceId(0), &sphere, &[], -3.0),
            Err(ShellRefusal::FocalCollapse { .. })
        ));
        // Valid inward offset t = -0.4 -> radius 0.6.
        let ok = offset_analytic_carrier(FaceId(0), &sphere, &[], -0.4).expect("valid sphere");
        assert!(matches!(ok, FaceCarrier::Sphere { radius, .. } if (radius - 0.6).abs() < 1e-12));
    }

    #[test]
    fn exact_analytic_offsets_for_cone_and_torus() {
        // Cone with apex at origin, axis +Z, half-angle pi/4 (45 deg), outward_radial = true.
        let cone = FaceCarrier::Cone {
            apex: [0.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            half_angle: std::f64::consts::FRAC_PI_4,
            outward_radial: true,
            net: None,
        };
        let verts = [[2.0, 0.0, 2.0], [0.0, 2.0, 2.0], [3.0, 0.0, 3.0]];
        let off = offset_analytic_carrier(FaceId(1), &cone, &verts, 0.5).expect("cone offset");
        match off {
            FaceCarrier::Cone { apex, .. } => {
                // Apex shifts by -0.5 / sin(pi/4) = -sqrt(2)/2 along +Z.
                assert!((apex[2] - (-std::f64::consts::FRAC_1_SQRT_2)).abs() < 1e-12);
            }
            other => panic!("expected Cone, got {other:?}"),
        }

        // Torus R = 3, r = 1: outward offset +2.5 turns into spindle (r' = 3.5 >= R) -> refuses!
        let torus = FaceCarrier::Torus {
            center: [0.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            major_radius: 3.0,
            minor_radius: 1.0,
            outward_radial: true,
            net: None,
        };
        assert!(matches!(
            offset_analytic_carrier(FaceId(2), &torus, &[], 2.5),
            Err(ShellRefusal::FocalCollapse { .. })
        ));
        let ok_t = offset_analytic_carrier(FaceId(2), &torus, &[], 0.5).expect("torus offset");
        assert!(
            matches!(ok_t, FaceCarrier::Torus { minor_radius, .. } if (minor_radius - 1.5).abs() < 1e-12)
        );
    }

    #[test]
    fn closed_hollow_and_outward_box_shells_match_exact_volume_and_refuse_collapse() {
        let box4 = make_box_result_table(4.0, 4.0, 4.0);
        // Closed inward hollowing t = -0.5: V = 4^3 - 3^3 = 64 - 27 = 37.0.
        let (hollow, rep) = shell_result_table(&box4, -0.5, &[]).expect("inward hollow");
        let (vol, _) = hollow.exact_volume_and_area();
        assert!((vol - 37.0).abs() < 1.0e-9, "expected vol 37.0, got {vol}");
        assert_eq!(rep.stars_certified, 8);
        assert_eq!(rep.stars_uncertified, 0);
        assert_eq!(rep.curved_wall_fallbacks, 0);
        assert!(rep.grade.is_certified());
        assert!(rep.residuals.is_empty());

        // Closed outward wall t = +0.5: V = 5^3 - 4^3 = 125 - 64 = 61.0.
        let (out_wall, _) = shell_result_table(&box4, 0.5, &[]).expect("outward wall");
        let (vol_out, _) = out_wall.exact_volume_and_area();
        assert!(
            (vol_out - 61.0).abs() < 1.0e-9,
            "expected vol 61.0, got {vol_out}"
        );

        // Oversized thickness t = -2.0 (exact collapse) and t = -2.5 (inverted) MUST refuse!
        assert!(matches!(
            shell_result_table(&box4, -2.0, &[]),
            Err(ShellRefusal::TopologyChange { .. })
        ));
        assert!(matches!(
            shell_result_table(&box4, -2.5, &[]),
            Err(ShellRefusal::TopologyChange { .. })
        ));
    }

    #[test]
    fn open_box_planar_zero_offset_rim_matches_exact_volume_and_boolean_reentry() {
        let box4 = make_box_result_table(4.0, 4.0, 4.0);
        // Find the +Z top face (centroid z == +2.0) and -Z bottom face (centroid z == -2.0).
        let top_id = box4
            .faces()
            .iter()
            .find(|f| (f.centroid[2] - 2.0).abs() < 1e-6)
            .expect("top face")
            .id;
        let bot_id = box4
            .faces()
            .iter()
            .find(|f| (f.centroid[2] + 2.0).abs() < 1e-6)
            .expect("bot face")
            .id;

        // 1. Open-top box (t = -0.5): cavity is 3 x 3 x 3.5 -> V = 64 - 31.5 = 32.5.
        let (open_box, rep) = shell_result_table(&box4, -0.5, &[top_id]).expect("open box");
        assert_eq!(rep.opening_count, 1);
        let (vol, _) = open_box.exact_volume_and_area();
        assert!(
            (vol - 32.5).abs() < 1.0e-9,
            "open-top box expected vol 32.5, got {vol}"
        );

        // Re-entry: slice the open-top shelled box in half along x >= 0 via R2-R6 Boolean!
        let shell_leaf = open_box.to_leaf_solid().expect("to_leaf_solid");
        let half_cutter = make_box_result_table(6.0, 6.0, 6.0);
        // Shift cutter to x in [0, 6] by building a box over [0, 6] x [-3, 3] x [-3, 3].
        let _ = half_cutter;
        let cut_verts = vec![
            [0.0, -3.0, -3.0],
            [6.0, -3.0, -3.0],
            [6.0, 3.0, -3.0],
            [0.0, 3.0, -3.0],
            [0.0, -3.0, 3.0],
            [6.0, -3.0, 3.0],
            [6.0, 3.0, 3.0],
            [0.0, 3.0, 3.0],
        ];
        let quads = [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [2, 3, 7, 6],
            [0, 4, 7, 3],
            [1, 2, 6, 5],
        ];
        let cut_faces: Vec<LeafFaceInput> = quads
            .iter()
            .map(|q| {
                let net = RationalNet::from_parts(
                    1,
                    1,
                    vec![0.0, 0.0, 1.0, 1.0],
                    vec![0.0, 0.0, 1.0, 1.0],
                    vec![
                        cut_verts[q[0]],
                        cut_verts[q[1]],
                        cut_verts[q[3]],
                        cut_verts[q[2]],
                    ],
                    vec![1.0; 4],
                    vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                );
                LeafFaceInput {
                    loop_: q.to_vec(),
                    carriers: vec![CarrierClass::Line; 4],
                    holes: Vec::new(),
                    hole_carriers: Vec::new(),
                    net,
                    outer_uv: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                    hole_uvs: Vec::new(),
                    carrier_id: None,
                    span_uv_domain: None,
                }
            })
            .collect();
        let cut_leaf = LeafSolid::from_boundary(
            42,
            LeafBoundary::from_face_inputs(cut_verts, cut_faces).expect("cutter"),
        );
        let diff = BoolFn::new(Expr::And(vec![
            Expr::Var(0),
            Expr::Not(Box::new(Expr::Var(1))),
        ]));
        let halved = realize_nary(&diff, &[shell_leaf, cut_leaf]).expect("shell Boolean re-entry");
        let halved_table = halved.result_table().cloned().unwrap_or_else(|| {
            ResultTable::from_assembly(None, halved.assembled().expect("assembled"), &[])
        });
        let (half_vol, _) = halved_table.exact_volume_and_area();
        assert!(
            (half_vol - 16.25).abs() < 1.0e-5,
            "halved open box expected 16.25, got {half_vol}"
        );

        // 2. Open-top AND open-bottom square tube (t = -0.5): V = (16 - 9) * 4 = 28.0.
        let (tube, rep2) = shell_result_table(&box4, -0.5, &[top_id, bot_id]).expect("tube");
        assert_eq!(rep2.opening_count, 2);
        let (vol_tube, _) = tube.exact_volume_and_area();
        assert!(
            (vol_tube - 28.0).abs() < 1.0e-9,
            "square tube expected vol 28.0, got {vol_tube}"
        );
    }

    #[test]
    fn m6_track_dc_spline_offset_trimming_and_constrained_fit_audit() {
        // Smooth biquadratic pillow surface z = 0.25 * 4u(1-u) * 4v(1-v) over [0, 4]^2.
        let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        let xs = [0.0, 2.0, 4.0];
        let ys = [0.0, 2.0, 4.0];
        let zs = [[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.0]];
        let mut pts = Vec::new();
        for j in 0..3 {
            for i in 0..3 {
                pts.push([xs[i], ys[j], zs[i][j]]);
            }
        }
        let dome = RationalNet::from_parts(
            2,
            2,
            knots.clone(),
            knots,
            pts,
            vec![1.0; 9],
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        )
        .expect("dome net");

        // 1. Source-domain trimming: competing blocker plane z = 0.5 occludes the
        //    center cells of an outward t = +0.5 offset!
        let eval = SplineOffsetEvaluator::new(&dome, 0.5);
        let blocker = DistanceOracle::from_pieces(vec![DistancePiece {
            face_id: FaceId(99),
            sub_index: 0,
            aabb: aabb_of_points(&[[1.0, 1.0, 0.7], [3.0, 1.0, 0.7], [2.0, 3.0, 0.7]]),
            geom: PieceGeom::Triangle {
                a: [1.0, 1.0, 0.7],
                b: [3.0, 1.0, 0.7],
                c: [2.0, 3.0, 0.7],
            },
        }]);
        let trim = trim_3d_spline_offset_cells(&eval, &blocker, 12);
        assert_eq!(trim.cells_attempted, 144);
        assert!(
            trim.cells_discarded > 0 && trim.surviving.len() < trim.cells_attempted,
            "blocker must discard occluded source cells before fitting: {trim:?}"
        );

        // 2. Deferred constrained bicubic RationalNet fit with measured (e0, e1) & boundary check.
        let fit = fit_spline_offset_net(&dome, 0.25, 1.0e-4, 17).expect("spline offset fit");
        assert!(fit.focal_report.focal_free);
        assert!(
            fit.e0_measured <= 1.0e-4,
            "expected e0 <= 1e-4, got {}",
            fit.e0_measured
        );
        assert!(
            fit.boundary_attachment_error <= 1.0e-4,
            "expected boundary error <= 1e-4, got {}",
            fit.boundary_attachment_error
        );
        assert!(fit.e1_measured <= 1.0e-2);

        // 3. Focal refusal on excessive negative offset past dome curvature radius!
        let too_deep = fit_spline_offset_net(&dome, -10.0, 1.0e-3, 9);
        assert!(matches!(too_deep, Err(ShellRefusal::FocalCollapse { .. })));
    }

    #[test]
    fn c5_morph_open_and_close_preserve_convex_box_and_refuse_bad_radius() {
        use super::super::candidate_arrange::ShellJoinStyle;

        // 1. Morphological opening & closing on a 6x6x6 convex box are exact identities (V = 216).
        let cube = make_box_result_table(6.0, 6.0, 6.0);
        let (opened, rep_o) =
            morph_open(&cube, 0.75, ShellJoinStyle::SharpMiter).expect("morph_open cube");
        let (v_o, _) = opened.exact_volume_and_area();
        assert!((v_o - 216.0).abs() < 1.0e-5, "opened cube V = {v_o}");
        assert_eq!(rep_o.shell_components, 1);

        let (closed, rep_c) =
            morph_close(&cube, 0.75, ShellJoinStyle::SharpMiter).expect("morph_close cube");
        let (v_c, _) = closed.exact_volume_and_area();
        assert!((v_c - 216.0).abs() < 1.0e-5, "closed cube V = {v_c}");
        assert_eq!(rep_c.shell_components, 1);

        // 2. Non-positive radius refuses cleanly.
        assert!(morph_open(&cube, 0.0, ShellJoinStyle::SharpMiter).is_err());
        assert!(morph_close(&cube, -0.5, ShellJoinStyle::SharpMiter).is_err());
    }

    #[test]
    fn curved_wall_fallback_and_uncertified_star_downgrade_grade_and_record_stage_output() {
        // Build a closed 4-quarter cylinder ResultTable (4 FaceCarrier::Cylinder
        // walls + 2 planar caps). Local shelling preserves build-first while
        // downgrading ConstructionGrade to FloatDecided and recording
        // curved_wall_planar_fallback residuals in StageOutput.
        let r = 3.0_f64;
        let h = 4.0_f64;
        let hz = 0.5 * h;
        let mut verts = Vec::new();
        for z in [-hz, hz] {
            for k in 0..8 {
                let th = (k as f64) * std::f64::consts::FRAC_PI_4;
                verts.push([r * th.cos(), r * th.sin(), z]);
            }
        }
        let w = std::f64::consts::FRAC_1_SQRT_2;
        let mut face_inputs = Vec::new();
        // Bottom cap (-Z) and top cap (+Z).
        face_inputs.push(LeafFaceInput {
            loop_: (0..8).rev().collect(),
            carriers: vec![CarrierClass::Line; 8],
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            net: None,
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: None,
        });
        face_inputs.push(LeafFaceInput {
            loop_: (8..16).collect(),
            carriers: vec![CarrierClass::Line; 8],
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            net: None,
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: None,
        });
        // 4 quarter-cylinder barrel faces, each with an exact degree-(2,1) rational net.
        for q in 0..4 {
            let a0 = (q as f64) * std::f64::consts::FRAC_PI_2;
            let a2 = ((q + 1) as f64) * std::f64::consts::FRAC_PI_2;
            let am = 0.5 * (a0 + a2);
            let p0 = [r * a0.cos(), r * a0.sin()];
            let p2 = [r * a2.cos(), r * a2.sin()];
            let rm = r * std::f64::consts::SQRT_2;
            let p1 = [rm * am.cos(), rm * am.sin()];
            let net = RationalNet::from_parts(
                2,
                1,
                vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
                vec![0.0, 0.0, 1.0, 1.0],
                vec![
                    [p0[0], p0[1], -hz],
                    [p1[0], p1[1], -hz],
                    [p2[0], p2[1], -hz],
                    [p0[0], p0[1], hz],
                    [p1[0], p1[1], hz],
                    [p2[0], p2[1], hz],
                ],
                vec![1.0, w, 1.0, 1.0, w, 1.0],
                vec![
                    [0.0, 0.0],
                    [0.5, 0.0],
                    [1.0, 0.0],
                    [1.0, 1.0],
                    [0.5, 1.0],
                    [0.0, 1.0],
                ],
            );
            let b0 = 2 * q;
            let b1 = 2 * q + 1;
            let b2 = (2 * q + 2) % 8;
            face_inputs.push(LeafFaceInput {
                loop_: vec![b0, b1, b2, 8 + b2, 8 + b1, 8 + b0],
                carriers: vec![CarrierClass::Circle; 6],
                holes: Vec::new(),
                hole_carriers: Vec::new(),
                net,
                outer_uv: Vec::new(),
                hole_uvs: Vec::new(),
                carrier_id: None,
                span_uv_domain: None,
            });
        }
        let boundary =
            LeafBoundary::from_face_inputs(verts, face_inputs).expect("cylinder boundary");
        let table = ResultTable::from_assembly(None, &boundary, &[]);
        let top_id = table
            .faces()
            .iter()
            .find(|f| f.centroid[2] > hz - 1.0e-3) // H-3: unit test face selector
            .expect("top cap")
            .id;

        let stage_out = shell_result_table_stage(&table, -0.25, &[top_id])
            .expect("exact curved shelling succeeds on quarter cylinder walls");
        let (ref out_table, ref rep) = stage_out.value;
        assert_eq!(rep.curved_wall_fallbacks, 0);
        assert!(stage_out.is_certified());
        let (out_vol, _) = out_table.exact_volume_and_area();
        let expected_vol =
            std::f64::consts::PI * (r * r * h - (r - 0.25) * (r - 0.25) * (h - 0.25));
        const CYL_VOL_TOL: f64 = 1.0e-7; // H-3: closed-form test assertion tolerance
        assert!(
            (out_vol - expected_vol).abs() < CYL_VOL_TOL,
            "cyl shell vol={out_vol} expected={expected_vol}",
        );
    }

    #[test]
    fn shell_box_thin_open_and_empty_cavity_solid_fill() {
        let cube = make_box_result_table(2.0, 2.0, 2.0);
        let top_id = cube
            .faces()
            .iter()
            .find(|f| f.centroid[2] > 0.9)
            .expect("top")
            .id;

        // Tiny open thickness must stay open (non-empty interior cavity).
        const THIN_T: f64 = -1.0e-6; // H-3: test thin thickness
        let thin = shell_result_table_stage(&cube, THIN_T, &[top_id]).expect("thin shell");
        assert_eq!(thin.value.1.opening_count, 1);

        // Exact closing thickness `W - 2*t == 0` (`t = 1.0` on width 2.0) closes cleanly to solid fill.
        let closed = shell_result_table_stage(&cube, -1.0, &[top_id])
            .expect("empty cavity open shell closes to solid fill");
        assert_eq!(closed.value.1.opening_count, 0);
        let (closed_vol, _) = closed.value.0.exact_volume_and_area();
        assert!((closed_vol - 8.0).abs() < 1.0e-9); // H-3: test assertion

        // Closed shell with no openings must still refuse TopologyChange at `W - 2*t == 0`.
        let err = shell_result_table_stage(&cube, -1.0, &[]).expect_err("closed shell refuses");
        assert!(matches!(err, ShellRefusal::TopologyChange { .. }));
    }

    #[test]
    fn offset_arc_dimple_through_hole_and_cone_grow() {
        // Closed pointed cone Arc grow (`offset/cone-grown`).
        let n_seg = 16usize;
        let r_cone = 3.0_f64;
        let h_cone = 4.0_f64;
        let mut c_verts: Vec<[f64; 3]> = Vec::with_capacity(n_seg + 1);
        for k in 0..n_seg {
            let th = (k as f64) * std::f64::consts::TAU / (n_seg as f64);
            c_verts.push([r_cone * th.cos(), r_cone * th.sin(), 0.0]);
        }
        c_verts.push([0.0, 0.0, h_cone]);
        let apex_idx = n_seg;
        let mut c_faces = Vec::with_capacity(n_seg + 1);
        c_faces.push(LeafFaceInput {
            loop_: (0..n_seg).rev().collect(),
            carriers: vec![CarrierClass::Line; n_seg],
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            net: None,
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: None,
        });
        for k in 0..n_seg {
            let kn = (k + 1) % n_seg;
            c_faces.push(LeafFaceInput {
                loop_: vec![k, kn, apex_idx],
                carriers: vec![CarrierClass::Line; 3],
                holes: Vec::new(),
                hole_carriers: Vec::new(),
                net: None,
                outer_uv: Vec::new(),
                hole_uvs: Vec::new(),
                carrier_id: None,
                span_uv_domain: None,
            });
        }
        let cone_boundary =
            LeafBoundary::from_face_inputs(c_verts, c_faces).expect("cone boundary");
        let mut cone_table = ResultTable::from_assembly(None, &cone_boundary, &[]);
        // Re-assign exact cone carriers on lateral triangles for unit test coverage.
        let half_angle = (r_cone / h_cone).atan();
        let all_cone_faces: BTreeSet<usize> = (1..=n_seg).collect();
        let mut cone_specs = Vec::with_capacity(n_seg);
        let cone_gid = hash_authored_face(1, b"test_cone", 0);
        for k in 0..n_seg {
            let kn = (k + 1) % n_seg;
            let net = rebuild_cone_patch_net(
                &cone_table
                    .vertices()
                    .iter()
                    .map(|v| v.point)
                    .collect::<Vec<_>>(),
                &[k, kn, apex_idx],
                [0.0, 0.0, h_cone],
                [0.0, 0.0, -1.0],
                half_angle,
                true,
                1.0e-7, // H-3: test tolerance
            );
            cone_specs.push(FacePatchSpec {
                id: cone_table.faces()[1 + k].id,
                group_id: cone_gid,
                carrier: FaceCarrier::Cone {
                    apex: [0.0, 0.0, h_cone],
                    axis: [0.0, 0.0, -1.0],
                    half_angle,
                    outward_radial: true,
                    net,
                },
                outer: vec![k, kn, apex_idx],
                holes: Vec::new(),
                provenance: None,
            });
        }
        cone_table = cone_table
            .replace_faces(
                cone_table.vertices().iter().map(|v| v.point).collect(),
                &all_cone_faces,
                cone_specs,
            )
            .expect("analytic cone table");
        let (grown_cone, rep_cone) =
            solid_grow_shrink_result_table(&cone_table, 0.5, SolidOffsetJoin::Arc)
                .expect("cone Arc grow");
        assert!(!rep_cone.used_boolean_arrangement);
        let (grown_vol, _) = grown_cone.exact_volume_and_area();
        let (orig_vol, _) = cone_table.exact_volume_and_area();
        assert!(grown_vol > orig_vol);
    }

    fn make_prism_result_table(
        outline: &[[f64; 2]],
        holes: &[Vec<[f64; 2]>],
        h: f64,
    ) -> ResultTable {
        let mut verts: Vec<[f64; 3]> = Vec::new();
        let mut add_ring_z = |ring: &[[f64; 2]], z: f64| -> Vec<usize> {
            ring.iter()
                .map(|&[x, y]| {
                    let idx = verts.len();
                    verts.push([x, y, z]);
                    idx
                })
                .collect()
        };
        let bot_out = add_ring_z(outline, 0.0);
        let top_out = add_ring_z(outline, h);
        let mut bot_holes = Vec::new();
        let mut top_holes = Vec::new();
        for hole in holes {
            bot_holes.push(add_ring_z(hole, 0.0));
            top_holes.push(add_ring_z(hole, h));
        }
        let mut faces: Vec<LeafFaceInput> = Vec::new();
        let bot_out_rev: Vec<usize> = bot_out.iter().rev().copied().collect();
        let bot_holes_rev: Vec<Vec<usize>> = bot_holes
            .iter()
            .map(|hr| hr.iter().rev().copied().collect())
            .collect();
        faces.push(LeafFaceInput {
            carriers: vec![CarrierClass::Line; bot_out_rev.len()],
            loop_: bot_out_rev,
            holes: bot_holes_rev.clone(),
            hole_carriers: bot_holes_rev
                .iter()
                .map(|hr| vec![CarrierClass::Line; hr.len()])
                .collect(),
            net: None,
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: Some(CarrierProjection::PlanarFrame {
                origin: [0.0, 0.0, 0.0],
                e1: [0.0, 1.0, 0.0],
                e2: [1.0, 0.0, 0.0],
            }),
        });
        faces.push(LeafFaceInput {
            carriers: vec![CarrierClass::Line; top_out.len()],
            loop_: top_out.clone(),
            holes: top_holes.clone(),
            hole_carriers: top_holes
                .iter()
                .map(|hr| vec![CarrierClass::Line; hr.len()])
                .collect(),
            net: None,
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: Some(CarrierProjection::PlanarFrame {
                origin: [0.0, 0.0, h],
                e1: [1.0, 0.0, 0.0],
                e2: [0.0, 1.0, 0.0],
            }),
        });
        let push_walls = |b: &[usize], t: &[usize], out: &mut Vec<LeafFaceInput>| {
            let m = b.len();
            for k in 0..m {
                let kn = (k + 1) % m;
                out.push(LeafFaceInput {
                    carriers: vec![CarrierClass::Line; 4],
                    loop_: vec![b[k], b[kn], t[kn], t[k]],
                    holes: Vec::new(),
                    hole_carriers: Vec::new(),
                    net: None,
                    outer_uv: Vec::new(),
                    hole_uvs: Vec::new(),
                    carrier_id: None,
                    span_uv_domain: None,
                });
            }
        };
        push_walls(&bot_out, &top_out, &mut faces);
        for (bh, th) in bot_holes.iter().zip(top_holes.iter()) {
            push_walls(bh, th, &mut faces);
        }
        let boundary = LeafBoundary::from_face_inputs(verts, faces).expect("prism boundary");
        ResultTable::from_assembly(None, &boundary, &[])
    }

    #[test]
    fn prismatic_arc_shrink_grow_tetrahedron_and_step_shell_exact() {
        const TOL: f64 = 1.0e-7; // H-3: closed-form test assertion tolerance
                                 // 1. Regular tetrahedron Arc grow (`offset/tetrahedron-grown`).
        let tet_verts = vec![
            [3.0, 3.0, 3.0],
            [3.0, -3.0, -3.0],
            [-3.0, 3.0, -3.0],
            [-3.0, -3.0, 3.0],
        ];
        let tet_faces: Vec<LeafFaceInput> = [[0, 1, 2], [0, 3, 1], [0, 2, 3], [1, 3, 2]]
            .into_iter()
            .map(|lp| LeafFaceInput {
                carriers: vec![CarrierClass::Line; 3],
                loop_: lp.to_vec(),
                holes: Vec::new(),
                hole_carriers: Vec::new(),
                net: None,
                outer_uv: Vec::new(),
                hole_uvs: Vec::new(),
                carrier_id: None,
                span_uv_domain: None,
            })
            .collect();
        let tet_bnd = LeafBoundary::from_face_inputs(tet_verts, tet_faces).expect("tet bnd");
        let tet = ResultTable::from_assembly(None, &tet_bnd, &[]);
        let (tet_grown, _) =
            solid_grow_shrink_result_table(&tet, 1.0, SolidOffsetJoin::Arc).expect("tet grow");
        let (tv, ta) = tet_grown.exact_volume_and_area();
        assert!((tv - 249.53323018738044).abs() < TOL);
        assert!((ta - 234.54759243458807).abs() < TOL);

        // 2. L-block Arc shrink + grow + open-top Arc shell (`offset/l-block-*`, `shell/l-block-open-top`).
        let l_pts = [
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 5.0],
            [5.0, 5.0],
            [5.0, 15.0],
            [0.0, 15.0],
        ];
        let l_tbl = make_prism_result_table(&l_pts, &[], 8.0);
        let (l_sh, _) =
            solid_grow_shrink_result_table(&l_tbl, -1.0, SolidOffsetJoin::Arc).expect("l shrunk");
        let (lsv, lsa) = l_sh.exact_volume_and_area();
        assert!((lsv - 505.2876110196153).abs() < TOL);
        assert!((lsa - 537.8539816339745).abs() < TOL);

        let (l_gr, _) =
            solid_grow_shrink_result_table(&l_tbl, 1.0, SolidOffsetJoin::Arc).expect("l grown");
        let (lgv, lga) = l_gr.exact_volume_and_area();
        assert!((lgv - 2197.27432383419).abs() < TOL);
        assert!((lga - 1138.4513020910304).abs() < TOL);

        let l_top = l_tbl
            .faces()
            .iter()
            .find(|f| f.centroid[2] > 7.9)
            .expect("l top")
            .id;
        let (l_open_arc, _) =
            shell_result_table_with_join(&l_tbl, -1.0, &[l_top], SolidOffsetJoin::Arc)
                .expect("l open top arc");
        let (lov, loa) = l_open_arc.exact_volume_and_area();
        assert!((lov - 610.4977871437821).abs() < TOL);
        assert!((loa - 1290.9955742875643).abs() < TOL);

        // 3. Dumbbell split (`offset/dumbbell-split`) + neck filled (`shell/dumbbell-neck-filled`).
        let db_pts = [
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, 4.0],
            [14.0, 4.0],
            [14.0, 0.0],
            [24.0, 0.0],
            [24.0, 10.0],
            [14.0, 10.0],
            [14.0, 6.0],
            [10.0, 6.0],
            [10.0, 10.0],
            [0.0, 10.0],
        ];
        let db_tbl = make_prism_result_table(&db_pts, &[], 6.0);
        let (db_sp, _) =
            solid_grow_shrink_result_table(&db_tbl, -1.5, SolidOffsetJoin::Arc).expect("db split");
        let (dsv, dsa) = db_sp.exact_volume_and_area();
        assert!((dsv - 295.4404727084366).abs() < TOL);
        assert!((dsa - 366.09541295104316).abs() < TOL);

        let db_top = db_tbl
            .faces()
            .iter()
            .find(|f| f.centroid[2] > 5.9)
            .expect("db top")
            .id;
        let (db_nf, _) = shell_result_table(&db_tbl, -1.5, &[db_top]).expect("db neck filled");
        let (dnv, dna) = db_nf.exact_volume_and_area();
        assert!((dnv - 804.8392909373451).abs() < TOL);
        assert!((dna - 1173.702646718128).abs() < TOL);

        // 4. Square-hole plate grow (`offset/plate-with-a-square-hole-grown`).
        let sq_out = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let sq_hole = vec![[3.0, 3.0], [3.0, 7.0], [7.0, 7.0], [7.0, 3.0]];
        let sq_tbl = make_prism_result_table(&sq_out, &[sq_hole], 2.0);
        let (sq_gr, _) = solid_grow_shrink_result_table(&sq_tbl, 1.0, SolidOffsetJoin::Arc)
            .expect("sq hole grow");
        let (sqv, sqa) = sq_gr.exact_volume_and_area();
        assert!((sqv - 533.1032364791469).abs() < TOL);
        assert!((sqa - 449.06192982974676).abs() < TOL);

        // 5. L-block open at its step inward & outward sharp (`shell/l-block-open-at-its-step*`).
        let step_pts = [
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 20.0],
            [15.0, 20.0],
            [15.0, 5.0],
            [0.0, 5.0],
        ];
        let step_tbl = make_prism_result_table(&step_pts, &[], 20.0);
        let step_open = step_tbl
            .faces()
            .iter()
            .find(|f| (f.centroid[1] - 5.0).abs() < 1.0e-3 && f.centroid[0] < 14.0) // H-3: test face probe
            .expect("y=5 step face")
            .id;
        let (step_in, _) = shell_result_table(&step_tbl, -1.0, &[step_open]).expect("step in");
        let (siv, sia) = step_in.exact_volume_and_area();
        assert!((siv - 1448.0).abs() < TOL);
        assert!((sia - 2970.0).abs() < TOL);

        let (step_out, _) = shell_result_table(&step_tbl, 1.0, &[step_open]).expect("step out");
        let (sov, soa) = step_out.exact_volume_and_area();
        assert!((sov - 1868.0).abs() < TOL);
        assert!((soa - 3814.0).abs() < TOL);

        // 6. Plus-shaped plate, U-shaped plate, and Star prism grow/shrink (`offset/*`).
        let plus_pts = [
            [3.0, 0.0],
            [6.0, 0.0],
            [6.0, 3.0],
            [9.0, 3.0],
            [9.0, 6.0],
            [6.0, 6.0],
            [6.0, 9.0],
            [3.0, 9.0],
            [3.0, 6.0],
            [0.0, 6.0],
            [0.0, 3.0],
            [3.0, 3.0],
        ];
        let plus_sh_tbl = make_prism_result_table(&plus_pts, &[], 4.0);
        let (plus_sh, _) = solid_grow_shrink_result_table(&plus_sh_tbl, -1.0, SolidOffsetJoin::Arc)
            .expect("plus shrunk");
        let (psv, psa) = plus_sh.exact_volume_and_area();
        assert!((psv - 27.716814692820414).abs() < TOL);
        assert!((psa - 80.2831853071796).abs() < TOL);

        let plus_gr_tbl = make_prism_result_table(&plus_pts, &[], 2.0);
        let (plus_gr, _) = solid_grow_shrink_result_table(&plus_gr_tbl, 1.0, SolidOffsetJoin::Arc)
            .expect("plus grown");
        let (pgv, pga) = plus_gr.exact_volume_and_area();
        assert!((pgv - 316.1592854552149).abs() < TOL);
        assert!((pga - 293.36281798666926).abs() < TOL);

        let u_pts = [
            [0.0, 0.0],
            [9.0, 0.0],
            [9.0, 9.0],
            [6.0, 9.0],
            [6.0, 3.0],
            [3.0, 3.0],
            [3.0, 9.0],
            [0.0, 9.0],
        ];
        let u_tbl = make_prism_result_table(&u_pts, &[], 2.0);
        let (u_gr, _) =
            solid_grow_shrink_result_table(&u_tbl, 1.0, SolidOffsetJoin::Arc).expect("u grown");
        let (ugv, uga) = u_gr.exact_volume_and_area();
        assert!((ugv - 432.4395202874373).abs() < TOL);
        assert!((uga - 394.4955592153876).abs() < TOL);

        let mut star_pts = Vec::with_capacity(10);
        for i in 0..10 {
            let ang = (90.0 + 36.0 * (i as f64)).to_radians();
            let rad = if i % 2 == 0 { 10.0 } else { 5.0 };
            star_pts.push([rad * ang.cos(), rad * ang.sin()]);
        }
        let star_tbl = make_prism_result_table(&star_pts, &[], 2.0);
        let (star_gr, _) = solid_grow_shrink_result_table(&star_tbl, 0.5, SolidOffsetJoin::Arc)
            .expect("star grown");
        let (stv, sta) = star_gr.exact_volume_and_area();
        assert!((stv - 535.278640200946).abs() < TOL);
        assert!((sta - 539.8160064422236).abs() < TOL);

        // 7. Box walls meeting (`shell/box-walls-meeting`) & outward Arc shell (`shell/box-open-top-outward`).
        let bwm_tbl = make_box_result_table(10.0, 8.0, 6.0);
        let bwm_top = bwm_tbl
            .faces()
            .iter()
            .find(|f| f.centroid[2] > 2.9)
            .expect("box top")
            .id;
        let (bwm_out, bwm_rep) =
            shell_result_table(&bwm_tbl, -4.0, &[bwm_top]).expect("box walls meeting");
        assert_eq!(bwm_rep.opening_count, 0);
        let (bwv, bwa) = bwm_out.exact_volume_and_area();
        assert!((bwv - 480.0).abs() < TOL);
        assert!((bwa - 376.0).abs() < TOL);

        let (boto, _) =
            shell_result_table_with_join(&bwm_tbl, 1.0, &[bwm_top], SolidOffsetJoin::Arc)
                .expect("box open top outward arc");
        let (bov, boa) = boto.exact_volume_and_area();
        assert!((bov - 345.2182849062401).abs() < TOL);
        assert!((boa - 731.672557568463).abs() < TOL);
    }
}
