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

use std::collections::BTreeSet;

use super::distance_oracle::{
    aabb_of_points, BallCellDecision, DistanceOracle, DistancePiece, PieceGeom,
};
use super::nary::{
    CarrierClass, ConstructionGrade, LeafBoundary, LeafFaceInput, RationalNet, StageOutput,
};
use super::result_table::{
    add, cross, dot, neg, norm, normalize, scale, sub, FaceCarrier, FaceId, ResultTable,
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
            // is R_n = rho / cos(alpha).
            let mut min_rho = f64::INFINITY;
            for &p in face_verts {
                let rel = sub(p, *apex);
                let h = dot(rel, *axis);
                let rad = sub(rel, scale(*axis, h));
                min_rho = min_rho.min(norm(rad));
            }
            if !min_rho.is_finite() || min_rho <= 1.0e-12 {
                return Ok(FocalHomotopyReport {
                    min_factor_1: 0.0,
                    min_factor_2: 1.0,
                    min_j_tau: 0.0,
                    focal_free: false,
                });
            }
            let r_n = min_rho / cos_a;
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
            if !(n_len > 1.0e-12 && n_len.is_finite()) {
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
            Ok(FaceCarrier::Sphere {
                center: *center,
                radius: new_r,
                outward_radial: *outward_radial,
                net: None,
            })
        }
        FaceCarrier::Cone {
            apex,
            axis,
            half_angle,
            outward_radial,
            ..
        } => {
            let s = if *outward_radial { 1.0 } else { -1.0 };
            let shift = -s * t / half_angle.sin();
            Ok(FaceCarrier::Cone {
                apex: add(*apex, scale(*axis, shift)),
                axis: *axis,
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
            ..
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
                net: None,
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
    let (out_table, report) = shell_result_table(table, thickness, open_faces)?;
    let grade = report.grade.clone();
    let residuals = report.residuals.clone();
    Ok(StageOutput::new((out_table, report), grade, residuals))
}

/// Track D-A Local Analytic Shelling on a [`ResultTable`] (§I.6).
///
/// - `thickness < 0.0`: inward hollowing `reg(M \ M_t)`.
/// - `thickness > 0.0`: outward wall `reg(M_t \ M)`.
/// - `open_faces`: optional planar faces held at zero offset (`t = 0`), whose
///   opening rims are reconstructed by exact intersection (v1 contract §I.6:
///   curved openings refuse typed).
///
/// Atomic: returns `Err(ShellRefusal)` with zero mutation if any face violates
/// focal homotopy, any vertex fails to solve, any edge reverses/collapses, any
/// local star fails embeddedness, or offset walls collide non-locally.
pub fn shell_result_table(
    table: &ResultTable,
    thickness: f64,
    open_faces: &[FaceId],
) -> Result<(ResultTable, ShellReport), ShellRefusal> {
    if !thickness.is_finite() || thickness.abs() <= 1.0e-12 {
        return Err(ShellRefusal::InvalidInput(
            "shell thickness must be finite and non-zero".into(),
        ));
    }
    let src_faces = table.faces();
    let src_verts = table.vertices();
    if src_faces.is_empty() || src_verts.is_empty() {
        return Err(ShellRefusal::InvalidInput("empty ResultTable".into()));
    }

    let open_set: BTreeSet<FaceId> = open_faces.iter().copied().collect();
    // Validate opening faces exist and are strictly planar (v1 contract §I.6).
    for &oid in &open_set {
        let Some(f) = src_faces.iter().find(|f| f.id == oid) else {
            return Err(ShellRefusal::InvalidInput(format!(
                "opening face {:?} not found",
                oid
            )));
        };
        if !matches!(f.carrier, FaceCarrier::Plane { .. }) {
            return Err(ShellRefusal::CurvedOpeningUnsupported { face: oid });
        }
    }

    // 1. Compute exact offset carrier for every face (0 offset for opening faces)
    //    and audit Theorem 6.1 signed focal homotopy.
    let mut offset_carriers: Vec<FaceCarrier> = Vec::with_capacity(src_faces.len());
    let mut min_focal_factor = f64::INFINITY;
    for f in src_faces {
        let fverts: Vec<[f64; 3]> = f
            .outer
            .iter()
            .filter_map(|&vi| src_verts.get(vi).map(|v| v.point))
            .collect();
        if open_set.contains(&f.id) {
            offset_carriers.push(f.carrier.clone());
            min_focal_factor = min_focal_factor.min(1.0);
        } else {
            let focal = check_analytic_focal_homotopy(&f.carrier, &fverts, thickness)?;
            if !focal.focal_free {
                return Err(ShellRefusal::FocalCollapse {
                    face: f.id,
                    min_factor: focal
                        .min_factor_1
                        .min(focal.min_factor_2)
                        .min(focal.min_j_tau),
                });
            }
            min_focal_factor = min_focal_factor.min(focal.min_factor_1.min(focal.min_factor_2));
            let off_c = offset_analytic_carrier(f.id, &f.carrier, &fverts, thickness)?;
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
    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals: Vec<String> = Vec::new();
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
            .filter_map(|&fi| src_faces[fi].carrier.outward_normal_at(v.point))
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
        let solved = solve_offset_vertex(v.point, &inc_carriers)
            .ok_or(ShellRefusal::OffsetVertexUnsolved { vertex: vi })?;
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
            if src_len <= 1.0e-12 {
                continue;
            }
            let ratio = off_len / src_len;
            min_edge_ratio = min_edge_ratio.min(ratio);
            if off_len <= 1.0e-7 * src_len || dot(src_e, off_e) <= 0.0 {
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
        if lb <= 1.0e-6 {
            return Err(ShellRefusal::NonLocalCollision { clearance: lb });
        }
        // Also check that the offset centroid stayed on the intended side of source planes:
        // for inward hollowing (t < 0), every offset face must stay strictly inside opposing planes.
        if let FaceCarrier::Plane {
            origin: o_src,
            normal: n_src,
            ..
        } = f.carrier
        {
            let signed_move = dot(sub(c, o_src), n_src);
            if (thickness < 0.0 && signed_move >= 0.0) || (thickness > 0.0 && signed_move <= 0.0) {
                return Err(ShellRefusal::NonLocalCollision { clearance: 0.0 });
            }
        }
    }

    // 5. Assemble the closed oriented shell boundary!
    //    Vertices: [0..N) = source vertices, [N..2N) = offset vertices.
    //    - If thickness < 0 (inward hollowing reg(M \ M_t)):
    //        outer wall = non-open source faces (original orientation)
    //        inner wall = non-open offset faces (REVERSED orientation)
    //        rim faces  = for each planar opening face, outer = source loop, hole = reversed offset loop!
    //    - If thickness > 0 (outward wall reg(M_t \ M)):
    //        outer wall = non-open offset faces (original orientation)
    //        inner wall = non-open source faces (REVERSED orientation)
    //        rim faces  = for each planar opening face, outer = offset loop, hole = reversed source loop!
    let n_v = src_verts.len();
    let mut all_verts: Vec<[f64; 3]> = Vec::with_capacity(2 * n_v);
    for v in src_verts {
        all_verts.push(v.point);
    }
    for &p in &offset_pts {
        all_verts.push(p);
    }

    let mut face_inputs: Vec<LeafFaceInput> = Vec::new();
    let inward = thickness < 0.0;

    let build_planar_net = |loop_idx: &[usize], verts: &[[f64; 3]]| -> Option<RationalNet> {
        if loop_idx.len() < 3 {
            return None;
        }
        let pts: Vec<[f64; 3]> = loop_idx.iter().map(|&i| verts[i]).collect();
        let origin = pts[0];
        let mut normal = [0.0_f64; 3];
        for i in 0..pts.len() {
            let a = pts[i];
            let b = pts[(i + 1) % pts.len()];
            normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
            normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
            normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
        }
        let n_hat = normalize(normal)?;
        let ref_ax = if n_hat[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let u_ax = normalize(cross(n_hat, ref_ax))?;
        let v_ax = cross(n_hat, u_ax);
        let mut u_min = f64::INFINITY;
        let mut u_max = f64::NEG_INFINITY;
        let mut v_min = f64::INFINITY;
        let mut v_max = f64::NEG_INFINITY;
        for &p in &pts {
            let rel = sub(p, origin);
            let pu = dot(rel, u_ax);
            let pv = dot(rel, v_ax);
            u_min = u_min.min(pu);
            u_max = u_max.max(pu);
            v_min = v_min.min(pv);
            v_max = v_max.max(pv);
        }
        let du = (u_max - u_min).max(1.0e-6);
        let dv = (v_max - v_min).max(1.0e-6);
        let p00 = add(origin, add(scale(u_ax, u_min), scale(v_ax, v_min)));
        let p10 = add(origin, add(scale(u_ax, u_min + du), scale(v_ax, v_min)));
        let p01 = add(origin, add(scale(u_ax, u_min), scale(v_ax, v_min + dv)));
        let p11 = add(
            origin,
            add(scale(u_ax, u_min + du), scale(v_ax, v_min + dv)),
        );
        let loop_uv: Vec<[f64; 2]> = pts
            .iter()
            .map(|&p| {
                let rel = sub(p, origin);
                [
                    ((dot(rel, u_ax) - u_min) / du).clamp(0.0, 1.0),
                    ((dot(rel, v_ax) - v_min) / dv).clamp(0.0, 1.0),
                ]
            })
            .collect();
        RationalNet::from_parts(
            1,
            1,
            vec![0.0, 0.0, 1.0, 1.0],
            vec![0.0, 0.0, 1.0, 1.0],
            vec![p00, p10, p01, p11],
            vec![1.0; 4],
            loop_uv,
        )
    };

    let project_holes_uv =
        |net: &Option<RationalNet>, hole_loops: &[Vec<usize>]| -> Vec<Vec<[f64; 2]>> {
            let Some(pnet) = net.as_ref() else {
                return Vec::new();
            };
            let p00 = pnet.points()[0];
            let p10 = pnet.points()[1];
            let p01 = pnet.points()[2];
            let eu = sub(p10, p00);
            let ev = sub(p01, p00);
            let eu2 = dot(eu, eu).max(1.0e-18);
            let ev2 = dot(ev, ev).max(1.0e-18);
            hole_loops
                .iter()
                .map(|h| {
                    h.iter()
                        .map(|&vi| {
                            let rel = sub(all_verts[vi], p00);
                            [
                                (dot(rel, eu) / eu2).clamp(0.0, 1.0),
                                (dot(rel, ev) / ev2).clamp(0.0, 1.0),
                            ]
                        })
                        .collect()
                })
                .collect()
        };

    let mut curved_wall_fallbacks = 0usize;
    for (fi, f) in src_faces.iter().enumerate() {
        let src_loop = f.outer.clone();
        let off_loop: Vec<usize> = f.outer.iter().map(|&vi| vi + n_v).collect();
        if !matches!(f.carrier, FaceCarrier::Plane { .. }) {
            curved_wall_fallbacks += 1;
            super::witness::event("shell", "curved_wall_planar_fallback"); // @witness(shell.curved_wall_planar_fallback)
            super::dlog::record("R6", "shell_curved_wall_planar_fallback")
                .outcome("downgraded")
                .text(|| format!("shell face {:?} curved carrier emitted as planar net", f.id))
                .emit();
            grade.join(&truck_epistemics::P2Grade::FloatDecided, 0.0);
            residuals.push(format!("shell.curved_wall_planar_fallback:face={}", f.id.0));
        }
        let src_holes: Vec<Vec<usize>> = f.holes.clone();
        let off_holes: Vec<Vec<usize>> = f
            .holes
            .iter()
            .map(|h| h.iter().map(|&vi| vi + n_v).collect())
            .collect();
        if open_set.contains(&f.id) {
            if !src_holes.is_empty() {
                return Err(ShellRefusal::AssemblyInvalid(
                    "opening face with interior holes requires multi-rim assembly".into(),
                ));
            }
            // Annular planar rim face in the zero-offset opening plane!
            let (outer_l, inner_l) = if inward {
                (src_loop, off_loop)
            } else {
                (off_loop, src_loop)
            };
            // Reverse the inner loop so the annular face has outward normal matching the opening face.
            let hole_l: Vec<usize> = inner_l.into_iter().rev().collect();
            let net = build_planar_net(&outer_l, &all_verts);
            let outer_uv = net
                .as_ref()
                .map(|n| n.loop_uv().to_vec())
                .unwrap_or_default();
            let holes_vec = vec![hole_l];
            let hole_uv = project_holes_uv(&net, &holes_vec);
            let hole_carriers: Vec<Vec<CarrierClass>> = holes_vec
                .iter()
                .map(|h| vec![CarrierClass::Line; h.len()])
                .collect();
            face_inputs.push(LeafFaceInput {
                carriers: vec![CarrierClass::Line; outer_l.len()],
                loop_: outer_l,
                holes: holes_vec,
                hole_carriers,
                net,
                outer_uv,
                hole_uvs: hole_uv,
                carrier_id: None,
                span_uv_domain: None,
            });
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

            // Outer wall face (preserving interior holes).
            let net_out = build_planar_net(&outer_l, &all_verts);
            let uv_out = net_out
                .as_ref()
                .map(|n| n.loop_uv().to_vec())
                .unwrap_or_default();
            let out_hole_uvs = project_holes_uv(&net_out, &outer_holes);
            let out_hole_carriers: Vec<Vec<CarrierClass>> = outer_holes
                .iter()
                .map(|h| vec![CarrierClass::Line; h.len()])
                .collect();
            face_inputs.push(LeafFaceInput {
                carriers: vec![CarrierClass::Line; outer_l.len()],
                loop_: outer_l,
                holes: outer_holes,
                hole_carriers: out_hole_carriers,
                net: net_out,
                outer_uv: uv_out,
                hole_uvs: out_hole_uvs,
                carrier_id: None,
                span_uv_domain: None,
            });

            // Inner wall face (reversed orientation, preserving interior holes).
            let net_in = build_planar_net(&rev_inner, &all_verts);
            let uv_in = net_in
                .as_ref()
                .map(|n| n.loop_uv().to_vec())
                .unwrap_or_default();
            let in_hole_uvs = project_holes_uv(&net_in, &rev_inner_holes);
            let in_hole_carriers: Vec<Vec<CarrierClass>> = rev_inner_holes
                .iter()
                .map(|h| vec![CarrierClass::Line; h.len()])
                .collect();
            face_inputs.push(LeafFaceInput {
                carriers: vec![CarrierClass::Line; rev_inner.len()],
                loop_: rev_inner,
                holes: rev_inner_holes,
                hole_carriers: in_hole_carriers,
                net: net_in,
                outer_uv: uv_in,
                hole_uvs: in_hole_uvs,
                carrier_id: None,
                span_uv_domain: None,
            });
            let _ = fi;
        }
    }

    let boundary = LeafBoundary::from_face_inputs(all_verts, face_inputs).ok_or_else(|| {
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

/// Solves the offset vertex position where `carriers` meet, using exact
/// closed-form 3-plane intersection when 3 independent planes exist, or damped
/// Gauss-Newton on exact analytic signed distances otherwise.
fn solve_offset_vertex(hint: [f64; 3], carriers: &[&FaceCarrier]) -> Option<[f64; 3]> {
    // Extract unique plane equations first for exact closed-form 3x3 solve.
    let mut planes: Vec<([f64; 3], f64)> = Vec::new();
    for c in carriers {
        if let FaceCarrier::Plane { origin, normal, .. } = **c {
            let dup = planes
                .iter()
                .any(|(pn, _)| dot(*pn, normal).abs() > 1.0 - 1.0e-9);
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

    // General Gauss-Newton on signed distance residuals F_i(p) = sd_i(p) = 0.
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
        if max_res <= 1.0e-12 {
            return Some(p);
        }
        // Tiny Tikhonov damping for over/under-constrained vertices (e.g. valence >= 4).
        for k in 0..3 {
            ata[k][k] += 1.0e-14;
        }
        let dp = solve_3x3(ata[0], ata[1], ata[2], atb)?;
        p = add(p, dp);
        if norm(dp) <= 1.0e-13 {
            break;
        }
    }
    // Verify residual across all incident carriers.
    for c in carriers {
        let (sd, _) = analytic_signed_distance_and_grad(c, p)?;
        if sd.abs() > 1.0e-6 {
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
            if r <= 1.0e-15 {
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
            if r <= 1.0e-15 {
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
            if rho <= 1.0e-15 {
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
            if rho <= 1.0e-15 {
                return None;
            }
            let r_hat = scale(rad, 1.0 / rho);
            let tube_center = add(center, scale(r_hat, major_radius));
            let d = sub(p, tube_center);
            let dist = norm(d);
            if dist <= 1.0e-15 {
                return None;
            }
            let n = scale(d, 1.0 / dist);
            if outward_radial {
                Some((dist - minor_radius, n))
            } else {
                Some((minor_radius - dist, neg(n)))
            }
        }
        FaceCarrier::Rational { .. } | FaceCarrier::Faceted => None,
    }
}

fn solve_3x3(r0: [f64; 3], r1: [f64; 3], r2: [f64; 3], rhs: [f64; 3]) -> Option<[f64; 3]> {
    let c0 = cross(r1, r2);
    let det = dot(r0, c0);
    if !det.is_finite() || det.abs() <= 1.0e-18 {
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
        if !(n_len > 1.0e-12 && n_len.is_finite()) {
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
    let cap = max_grid.clamp(4, 25);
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
        if max_val <= 1.0e-15 {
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
    join: super::candidate_arrange::ShellJoinStyle,
) -> Result<(ResultTable, MorphReport), super::candidate_arrange::ArrangementError> {
    use super::candidate_arrange::{
        global_shell_solid_with_join, ArrangementError, ShellRegionMode,
    };
    if !(radius.is_finite() && radius > 1.0e-9) {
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
    join: super::candidate_arrange::ShellJoinStyle,
) -> Result<(ResultTable, MorphReport), super::candidate_arrange::ArrangementError> {
    use super::candidate_arrange::{
        global_shell_solid_with_join, ArrangementError, ShellRegionMode,
    };
    if !(radius.is_finite() && radius > 1.0e-9) {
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
            .find(|f| f.centroid[2] > hz - 1.0e-3)
            .expect("top cap")
            .id;

        let stage_out = shell_result_table_stage(&table, -0.25, &[top_id])
            .expect("build-first shelling succeeds on curved cylinder walls");
        let (_, ref rep) = stage_out.value;
        assert_eq!(rep.curved_wall_fallbacks, 4);
        assert!(
            stage_out.grade.is_float_decided(),
            "curved_wall_planar_fallback must downgrade grade to FloatDecided"
        );
        assert!(!stage_out.is_certified());
        assert!(
            stage_out
                .residuals
                .iter()
                .any(|r| r.contains("curved_wall_planar_fallback")),
            "residuals must record curved_wall_planar_fallback: {:?}",
            stage_out.residuals
        );
    }
}
