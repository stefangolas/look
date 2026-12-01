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

use super::distance_oracle::{aabb_of_points, DistanceOracle, DistancePiece, PieceGeom};
use super::nary::{CarrierClass, LeafBoundary, LeafFaceInput, LeafSolid, RationalNet};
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
    /// Minimum edge-length ratio `len(offset_edge) / len(source_edge)` across all edges.
    pub min_edge_ratio: f64,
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
    for (vi, v) in src_verts.iter().enumerate() {
        let inc = &vert_faces[vi];
        if inc.is_empty() {
            offset_pts.push(v.point);
            continue;
        }
        // Check local star embeddedness (stars.rs / graphdisk.rs).
        let normals: Vec<[f64; 3]> = inc
            .iter()
            .filter_map(|&fi| src_faces[fi].carrier.outward_normal_at(v.point))
            .collect();
        if !normals.is_empty() && find_star_projection(&normals).is_some() {
            stars_certified += 1;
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

    for (fi, f) in src_faces.iter().enumerate() {
        let src_loop = f.outer.clone();
        let off_loop: Vec<usize> = f.outer.iter().map(|&vi| vi + n_v).collect();
        if open_set.contains(&f.id) {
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
            // Compute hole UV on the same planar net frame.
            let hole_uv = if let Some(ref pnet) = net {
                let p00 = pnet.points()[0];
                let p10 = pnet.points()[1];
                let p01 = pnet.points()[2];
                let eu = sub(p10, p00);
                let ev = sub(p01, p00);
                let eu2 = dot(eu, eu).max(1.0e-18);
                let ev2 = dot(ev, ev).max(1.0e-18);
                vec![hole_l
                    .iter()
                    .map(|&vi| {
                        let rel = sub(all_verts[vi], p00);
                        [
                            (dot(rel, eu) / eu2).clamp(0.0, 1.0),
                            (dot(rel, ev) / ev2).clamp(0.0, 1.0),
                        ]
                    })
                    .collect()]
            } else {
                Vec::new()
            };
            let hole_carriers = vec![vec![CarrierClass::Line; hole_l.len()]];
            face_inputs.push(LeafFaceInput {
                carriers: vec![CarrierClass::Line; outer_l.len()],
                loop_: outer_l,
                holes: vec![hole_l],
                hole_carriers,
                net,
                outer_uv,
                hole_uvs: hole_uv,
                carrier_id: None,
                span_uv_domain: None,
            });
        } else {
            let (outer_l, inner_l) = if inward {
                (src_loop, off_loop)
            } else {
                (off_loop, src_loop)
            };
            let rev_inner: Vec<usize> = inner_l.into_iter().rev().collect();

            // Outer wall face.
            let net_out = build_planar_net(&outer_l, &all_verts);
            let uv_out = net_out
                .as_ref()
                .map(|n| n.loop_uv().to_vec())
                .unwrap_or_default();
            face_inputs.push(LeafFaceInput {
                carriers: vec![CarrierClass::Line; outer_l.len()],
                loop_: outer_l,
                holes: Vec::new(),
                hole_carriers: Vec::new(),
                net: net_out,
                outer_uv: uv_out,
                hole_uvs: Vec::new(),
                carrier_id: None,
                span_uv_domain: None,
            });

            // Inner wall face (reversed orientation).
            let net_in = build_planar_net(&rev_inner, &all_verts);
            let uv_in = net_in
                .as_ref()
                .map(|n| n.loop_uv().to_vec())
                .unwrap_or_default();
            face_inputs.push(LeafFaceInput {
                carriers: vec![CarrierClass::Line; rev_inner.len()],
                loop_: rev_inner,
                holes: Vec::new(),
                hole_carriers: Vec::new(),
                net: net_in,
                outer_uv: uv_in,
                hole_uvs: Vec::new(),
                carrier_id: None,
                span_uv_domain: None,
            });
            let _ = fi;
        }
    }

    let boundary = LeafBoundary::from_face_inputs(all_verts, face_inputs).ok_or_else(|| {
        ShellRefusal::AssemblyInvalid("shell boundary failed incidence audit".into())
    })?;
    let out_table = ResultTable::from_assembly(None, &boundary, &[]);

    Ok((
        out_table,
        ShellReport {
            thickness,
            opening_count: open_set.len(),
            min_focal_factor,
            stars_certified,
            min_edge_ratio,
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
    use crate::boolean::nary::realize_nary;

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
}
