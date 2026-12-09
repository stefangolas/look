#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! C2 (Primitive 2): Unified Geometric Contact Oracle (`relative_contact`).
//!
//! Implements §I.3.1 and §II.2 (C2) of `docs/CONSTRUCTIVE_CLOSURE_BUILD_SPEC.md`
//! (Rev 1) and the Stage 0 reconciliation contract:
//!
//! - **Strict separation of geometric contact from occupancy:** This module
//!   decides local surface-to-surface tangency geometry (`g = h_1 - h_2` in a
//!   certified common graph chart) and NEVER decides Boolean material occupancy
//!   `f(b^-) != f(b^+)`.
//! - **Exact Zero Relation honesty:** Small `|g(x*, y*)|` NEVER proves exact
//!   contact (generic tangency of independent surfaces is structurally unstable).
//!   Callers supply an explicit [`ZeroRelationWitness`]; when absent, the oracle
//!   returns [`RelativeContactOutcome::UnresolvedContact`] rather than silently
//!   promoting proximity to incidence.
//! - **Isolated Morse `A_1` contact:** Solves `∇g(x, y) = 0` (`det H_g != 0`):
//!   - Definite `H_g` (`det H_g > 0`) => [`RelativeContactOutcome::MorseTouch`]
//!     (isolated touch, 0 outgoing intersection branches, definite sidedness).
//!   - Indefinite `H_g` (`det H_g < 0`) => [`RelativeContactOutcome::MorseSaddle`]
//!     with 4 certified outgoing asymptotic half-branches along `v^T H_g v = 0`,
//!     producing ready-to-march 4-D parameter seeds for C1 [`crate::boolean::implicit_arc`].
//! - **Rank-1 rolling tangency (no dedicated 5×4 tangency tracer):**
//!   In local coordinates `(s, w)` aligned with the null / principal curvature
//!   directions of `H_g` (`g = σ W² + r(s)`), traces the **regular** 1-D
//!   stationary ridge `g_w(s, w) = 0` (smooth by IFT whenever `|g_ww| > 0`),
//!   verifies `r(s) ≡ 0` via [`ZeroRelationWitness`] (returning honest
//!   `UnresolvedContact` when unprovable), and reads sidedness directly from
//!   `sgn(g_ww)`.

use truck_certified::quadric_classifier::{
    classify_plane_quadric, classify_quadric_intersection, has_tangency_singularity,
    PlaneQuadricRelation, QsicMorphology, QuadricClassification, QuadricSurface,
};

use super::constrained_solve::{solve_linear_n, SolveError};
use super::contact_witness::Sidedness;
use super::proc_geom::{orthonormal_basis, ProcGeomRefusal, SurfaceDag, SurfaceId};
use super::result_table::{add, dot, normalize, scale, sub};
use super::witness;

// ---------------------------------------------------------------------------
// Zero-relation witness & contact outcomes
// ---------------------------------------------------------------------------

/// Explicit justification establishing that `g ≡ 0` (exact contact) rather than
/// mere numerical proximity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZeroRelationWitness {
    /// Contact is structurally guaranteed by construction provenance (e.g., an
    /// authored blend spring curve against its support face).
    Provenance,
    /// Contact is established by an exact closed-form analytic relation (e.g.,
    /// coaxial equal-radius sphere-in-cylinder or plane-on-cylinder ruling).
    AnalyticIdentity,
    /// Contact is established by an exact algebraic/Bernstein coefficient identity.
    AlgebraicZero,
    /// No independent proof of exact zero contact exists: small `|g|` must
    /// return [`RelativeContactOutcome::UnresolvedContact`].
    None,
}

impl ZeroRelationWitness {
    /// True iff an authoritative exact-zero justification is present.
    pub const fn is_certified(self) -> bool {
        !matches!(self, Self::None)
    }
}

/// One outgoing half-branch exit seed from a Morse `A_1` saddle (`det H_g < 0`),
/// ready to hand off to C1 regular 1-D continuation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SaddleExitSeed {
    /// Outgoing unit spatial tangent direction at the saddle.
    pub direction_3d: [f64; 3],
    /// Local graph-chart exit coordinates `(x, y)` at radius `exit_step`.
    pub graph_xy: [f64; 2],
    /// Initial 4-D surface parameters `[u_0, v_0, u_1, v_1]` on the branch.
    pub seed_q: [f64; 4],
}

/// One station along a regular 1-D stationary ridge `g_w(s, w) = 0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RidgeStation {
    /// Local ridge coordinates `(s, w)` in the common graph chart.
    pub sw: [f64; 2],
    /// 4-D parameters `[u_0, v_0, u_1, v_1]` of the two surfaces at this station.
    pub q: [f64; 4],
    /// Spatial contact point `0.5 * (S_0 + S_1)`.
    pub point: [f64; 3],
    /// Measured normal residual `r(s) = g(s, φ(s))`.
    pub residual_r: f64,
    /// Transverse second derivative `g_ww(s, φ(s))` (sign gives sidedness).
    pub g_ww: f64,
}

/// Outcome of the unified C2 geometric contact oracle.
#[derive(Clone, Debug, PartialEq)]
pub enum RelativeContactOutcome {
    /// Isolated Morse `A_1` touch (`det H_g > 0`): 0 outgoing branches.
    MorseTouch {
        /// Exact contact point in `ℝ³`.
        point: [f64; 3],
        /// Converged 4-D parameters `[u_0, v_0, u_1, v_1]`.
        q: [f64; 4],
        /// Proven sidedness (`Sidedness::Touching`).
        sidedness: Sidedness,
        /// Sign of `g = h_1 - h_2` away from the touch (`+1.0` or `-1.0`).
        side_sign: f64,
        /// Residual `|g(x*, y*)|`.
        residual: f64,
        /// Witness justifying exact zero contact.
        zero_witness: ZeroRelationWitness,
    },
    /// Isolated Morse `A_1` saddle (`det H_g < 0`): 4 outgoing half-branches
    /// along the asymptotic cone `v^T H_g v = 0`.
    MorseSaddle {
        /// Exact saddle point in `ℝ³`.
        point: [f64; 3],
        /// Converged 4-D parameters `[u_0, v_0, u_1, v_1]`.
        q: [f64; 4],
        /// Proven sidedness (`Sidedness::Crossing`).
        sidedness: Sidedness,
        /// Four outgoing half-branch exit seeds for C1 continuation.
        exits: [SaddleExitSeed; 4],
        /// Residual `|g(x*, y*)|`.
        residual: f64,
        /// Witness justifying exact zero contact.
        zero_witness: ZeroRelationWitness,
    },
    /// Rank-1 rolling tangency ridge (`g = σ W² + r(s)`, `r ≡ 0` certified).
    RollingRidge {
        /// Ordered regular stations along `g_w(s, w) = 0`.
        stations: Vec<RidgeStation>,
        /// Proven sidedness (`Sidedness::Touching`).
        sidedness: Sidedness,
        /// Sign of `g_ww` along the ridge (`+1.0` or `-1.0`).
        side_sign: f64,
        /// Largest observed `|r(s)|` along the traced interval.
        max_residual_r: f64,
        /// Witness justifying exact `r(s) ≡ 0`.
        zero_witness: ZeroRelationWitness,
    },
    /// Strictly separated near the critical point (`|g| > tol` with definite curvature).
    Disjoint {
        /// Signed separation `g(x*, y*)`.
        signed_gap: f64,
    },
    /// Near-tangency or higher-order degeneracy lacking exact zero proof —
    /// refused honestly instead of silently promoting proximity to incidence.
    UnresolvedContact {
        /// Human-readable reason for refusal.
        reason: &'static str,
        /// Measured `|g|` at the stationary point/ridge.
        measured_gap: f64,
    },
}

/// Typed errors during common graph-chart setup or evaluation.
#[derive(Clone, Debug, PartialEq)]
pub enum ContactOracleError {
    /// Underlying surface evaluation failed.
    Surface(ProcGeomRefusal),
    /// Linear solve failed.
    Solver(SolveError),
    /// Surfaces are not nearly tangent at the seed (`|n_0 · n_1|` too small).
    NotTangent {
        /// Measured `|n_0 · n_1|`.
        abs_cos_angle: f64,
    },
    /// Graph-chart projection `S_i(u, v) -> (x, y)` became singular.
    GraphChartSingular,
}

impl From<ProcGeomRefusal> for ContactOracleError {
    fn from(value: ProcGeomRefusal) -> Self {
        Self::Surface(value)
    }
}

impl From<SolveError> for ContactOracleError {
    fn from(value: SolveError) -> Self {
        Self::Solver(value)
    }
}

// ---------------------------------------------------------------------------
// Common Graph Chart: S_1: z = h_1(x, y), S_2: z = h_2(x, y), g = h_1 - h_2
// ---------------------------------------------------------------------------

/// Certified local orthonormal frame `(origin, e_x, e_y, e_z)` shared by two
/// nearly tangent surfaces `S_1, S_2`, expressing both locally as height graphs
/// `z = h_i(x, y)` so the gap function `g(x, y) = h_1(x, y) - h_2(x, y)` is
/// scalar and invariant to surface parameterizations.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CommonGraphChart {
    /// Origin on the common tangent plane.
    pub origin: [f64; 3],
    /// First tangent-plane basis vector.
    pub e_x: [f64; 3],
    /// Second tangent-plane basis vector.
    pub e_y: [f64; 3],
    /// Common unit normal `e_z = e_x × e_y`.
    pub e_z: [f64; 3],
    /// Seed parameters `[u_0, v_0]` on surface 0 at `(0, 0)`.
    pub seed_uv0: [f64; 2],
    /// Seed parameters `[u_1, v_1]` on surface 1 at `(0, 0)`.
    pub seed_uv1: [f64; 2],
}

/// Scalar 2-jet of a graph height function `h(x, y)` or gap `g(x, y)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GraphJet2 {
    /// Function value.
    pub val: f64,
    /// Gradient `[∂/∂x, ∂/∂y]`.
    pub grad: [f64; 2],
    /// Symmetric Hessian `[[h_xx, h_xy], [h_xy, h_yy]]`.
    pub hess: [[f64; 2]; 2],
    /// Converged surface parameters `[u, v]` (for single-surface height jet).
    pub uv: [f64; 2],
}

/// Combined gap jet `g = h_1 - h_2` together with both surfaces' `(u, v)` roots.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GapJet2 {
    /// Value `g(x, y) = h_1(x, y) - h_2(x, y)`.
    pub g: f64,
    /// Gradient `[g_x, g_y]`.
    pub grad: [f64; 2],
    /// Symmetric Hessian `[[g_xx, g_xy], [g_xy, g_yy]]`.
    pub hess: [[f64; 2]; 2],
    /// Converged 4-D parameters `[u_0, v_0, u_1, v_1]`.
    pub q: [f64; 4],
}

impl CommonGraphChart {
    /// Builds a certified common graph chart around candidate tangent parameters
    /// `seed_q = [u_0, v_0, u_1, v_1]`. Refuses if the surface normals are not
    /// nearly parallel (`|n_0 · n_1| < cos_tol`).
    pub fn build(
        dag: &SurfaceDag,
        s0: SurfaceId,
        s1: SurfaceId,
        seed_q: [f64; 4],
        cos_tol: f64,
    ) -> Result<Self, ContactOracleError> {
        let j0 = dag.eval_jet1(s0, [seed_q[0], seed_q[1]])?;
        let j1 = dag.eval_jet1(s1, [seed_q[2], seed_q[3]])?;
        let abs_cos = dot(j0.normal, j1.normal).abs();
        if abs_cos < cos_tol {
            return Err(ContactOracleError::NotTangent {
                abs_cos_angle: abs_cos,
            });
        }
        let n1_aligned = if dot(j0.normal, j1.normal) >= 0.0 {
            j1.normal
        } else {
            scale(j1.normal, -1.0)
        };
        let e_z =
            normalize(add(j0.normal, n1_aligned)).ok_or(ContactOracleError::GraphChartSingular)?;
        let (e_x, e_y) = orthonormal_basis(e_z).ok_or(ContactOracleError::GraphChartSingular)?;
        let origin = scale(add(j0.p, j1.p), 0.5);
        Ok(Self {
            origin,
            e_x,
            e_y,
            e_z,
            seed_uv0: [seed_q[0], seed_q[1]],
            seed_uv1: [seed_q[2], seed_q[3]],
        })
    }

    /// Evaluates the exact height jet `(h, ∇h, H_h)` of one surface `sid` over
    /// local tangent-plane coordinates `(x, y)` by solving
    /// `[(S - origin)·e_x - x, (S - origin)·e_y - y] = 0` via 2×2 Newton and
    /// transforming `(S_u, S_v, S_uu, S_uv, S_vv)` by the exact inverse Jacobian
    /// `J^{-1} = ∂(u, v)/∂(x, y)`.
    pub fn eval_height_jet2(
        &self,
        dag: &SurfaceDag,
        sid: SurfaceId,
        xy: [f64; 2],
        uv_guess: [f64; 2],
    ) -> Result<GraphJet2, ContactOracleError> {
        let mut uv = uv_guess;
        for _ in 0..14 {
            let j1 = dag.eval_jet1(sid, uv)?;
            let rel = sub(j1.p, self.origin);
            let rx = dot(rel, self.e_x) - xy[0];
            let ry = dot(rel, self.e_y) - xy[1];
            if rx.hypot(ry) <= 1.0e-13 {
                break;
            }
            let jac = [
                [dot(j1.du, self.e_x), dot(j1.dv, self.e_x)],
                [dot(j1.du, self.e_y), dot(j1.dv, self.e_y)],
            ];
            let duv = solve_linear_n(jac, [-rx, -ry])?;
            uv[0] += duv[0];
            uv[1] += duv[1];
        }
        let j2 = dag.eval_jet2(sid, uv)?;
        let rel = sub(j2.p, self.origin);
        let rx = dot(rel, self.e_x) - xy[0];
        let ry = dot(rel, self.e_y) - xy[1];
        if rx.hypot(ry) > 1.0e-9 {
            return Err(ContactOracleError::GraphChartSingular);
        }

        // Jacobian A = ∂(x, y)/∂(u, v).
        let a00 = dot(j2.du, self.e_x);
        let a01 = dot(j2.dv, self.e_x);
        let a10 = dot(j2.du, self.e_y);
        let a11 = dot(j2.dv, self.e_y);
        let det = a00 * a11 - a01 * a10;
        if !(det.abs() > 1.0e-14 && det.is_finite()) {
            return Err(ContactOracleError::GraphChartSingular);
        }
        // B = A^{-1} = ∂(u, v)/∂(x, y): columns are [u_x, v_x] and [u_y, v_y].
        let inv_det = 1.0 / det;
        let b = [
            [a11 * inv_det, -a01 * inv_det],
            [-a10 * inv_det, a00 * inv_det],
        ];

        let z_u = dot(j2.du, self.e_z);
        let z_v = dot(j2.dv, self.e_z);
        let h_x = z_u * b[0][0] + z_v * b[1][0];
        let h_y = z_u * b[0][1] + z_v * b[1][1];

        // Chain rule for 2nd derivatives:
        // Given X(u,v) = (x,y), Z(u,v) = h(x,y):
        // h_ab = (Z_ij - h_x X_ij - h_y Y_ij) * B[i][a] * B[j][b].
        let eff = |d2: [f64; 3]| -> f64 {
            dot(d2, self.e_z) - h_x * dot(d2, self.e_x) - h_y * dot(d2, self.e_y)
        };
        let q00 = eff(j2.duu);
        let q01 = eff(j2.duv);
        let q11 = eff(j2.dvv);
        let mut hess = [[0.0_f64; 2]; 2];
        for row in 0..2 {
            for col in 0..2 {
                let u_a = b[0][row];
                let v_a = b[1][row];
                let u_b = b[0][col];
                let v_b = b[1][col];
                hess[row][col] = q00 * u_a * u_b + q01 * (u_a * v_b + v_a * u_b) + q11 * v_a * v_b;
            }
        }
        let h_xy = 0.5 * (hess[0][1] + hess[1][0]);
        hess[0][1] = h_xy;
        hess[1][0] = h_xy;

        Ok(GraphJet2 {
            val: dot(rel, self.e_z),
            grad: [h_x, h_y],
            hess,
            uv,
        })
    }

    /// Evaluates the exact gap 2-jet `g = h_0 - h_1` at `(x, y)`.
    pub fn eval_gap_jet2(
        &self,
        dag: &SurfaceDag,
        s0: SurfaceId,
        s1: SurfaceId,
        xy: [f64; 2],
        q_guess: [f64; 4],
    ) -> Result<GapJet2, ContactOracleError> {
        let h0 = self.eval_height_jet2(dag, s0, xy, [q_guess[0], q_guess[1]])?;
        let h1 = self.eval_height_jet2(dag, s1, xy, [q_guess[2], q_guess[3]])?;
        Ok(GapJet2 {
            g: h0.val - h1.val,
            grad: [h0.grad[0] - h1.grad[0], h0.grad[1] - h1.grad[1]],
            hess: [
                [h0.hess[0][0] - h1.hess[0][0], h0.hess[0][1] - h1.hess[0][1]],
                [h0.hess[1][0] - h1.hess[1][0], h0.hess[1][1] - h1.hess[1][1]],
            ],
            q: [h0.uv[0], h0.uv[1], h1.uv[0], h1.uv[1]],
        })
    }
}

// ---------------------------------------------------------------------------
// Morse A_1 classifier (isolated touch & 4-branch saddle handoff)
// ---------------------------------------------------------------------------

/// Classifies an isolated Morse `A_1` contact by solving `∇g(x, y) = 0` in the
/// certified common graph chart (`det H_g != 0`).
///
/// - Enforces the **Exact Zero Relation**: if `|g(x*, y*)| <= gap_tol` but
///   `!zero_witness.is_certified()`, returns `UnresolvedContact` honestly.
/// - For `det H_g < 0` (Morse saddle), computes the 4 exact asymptotic exit
///   directions `v^T H_g v = 0` and evaluates ready-to-march 4-D seeds at
///   `exit_step` for C1 continuation.
#[allow(clippy::too_many_arguments)]
pub fn classify_morse_a1(
    dag: &SurfaceDag,
    s0: SurfaceId,
    s1: SurfaceId,
    seed_q: [f64; 4],
    zero_witness: ZeroRelationWitness,
    gap_tol: f64,
    exit_step: f64,
) -> Result<RelativeContactOutcome, ContactOracleError> {
    let chart = CommonGraphChart::build(dag, s0, s1, seed_q, 0.95)?;
    let mut xy = [0.0_f64; 2];
    let mut q = seed_q;
    let mut last_jet = chart.eval_gap_jet2(dag, s0, s1, xy, q)?;

    for _ in 0..16 {
        let jet = chart.eval_gap_jet2(dag, s0, s1, xy, q)?;
        q = jet.q;
        last_jet = jet;
        if jet.grad[0].hypot(jet.grad[1]) <= 1.0e-12 {
            break;
        }
        let det_h = jet.hess[0][0] * jet.hess[1][1] - jet.hess[0][1] * jet.hess[1][0];
        if det_h.abs() <= 1.0e-12 {
            return Ok(RelativeContactOutcome::UnresolvedContact {
                reason: "degenerate Hessian (det H_g ≈ 0 — try rolling ridge or higher order)",
                measured_gap: jet.g.abs(),
            });
        }
        let dxy = solve_linear_n(jet.hess, [-jet.grad[0], -jet.grad[1]])?;
        xy[0] += dxy[0];
        xy[1] += dxy[1];
    }

    let h = last_jet.hess;
    let det_h = h[0][0] * h[1][1] - h[0][1] * h[1][0];
    let trace_h = h[0][0] + h[1][1];
    if det_h.abs() <= 1.0e-12 {
        return Ok(RelativeContactOutcome::UnresolvedContact {
            reason: "Hessian non-Morse (det H_g ≈ 0)",
            measured_gap: last_jet.g.abs(),
        });
    }

    // Strict separation check when definite curvature keeps gap nonzero.
    if last_jet.g.abs() > gap_tol {
        if det_h > 0.0 && last_jet.g * trace_h > 0.0 {
            return Ok(RelativeContactOutcome::Disjoint {
                signed_gap: last_jet.g,
            });
        }
        return Ok(RelativeContactOutcome::UnresolvedContact {
            reason: "gap at stationary point exceeds tolerance",
            measured_gap: last_jet.g.abs(),
        });
    }

    // Essential Step: small |g| NEVER proves exact contact without an explicit witness!
    if !zero_witness.is_certified() {
        witness::event("c2", "unresolved_contact_honest");
        return Ok(RelativeContactOutcome::UnresolvedContact {
            reason: "small |g| lacks exact zero-relation witness",
            measured_gap: last_jet.g.abs(),
        });
    }

    let p0 = dag.eval_jet1(s0, [q[0], q[1]])?.p;
    let p1 = dag.eval_jet1(s1, [q[2], q[3]])?.p;
    let pt = scale(add(p0, p1), 0.5);

    if det_h > 0.0 {
        witness::event("c2", "morse_touch_classified");
        let side_sign = if trace_h >= 0.0 { 1.0 } else { -1.0 };
        return Ok(RelativeContactOutcome::MorseTouch {
            point: pt,
            q,
            sidedness: Sidedness::Touching,
            side_sign,
            residual: last_jet.g.abs(),
            zero_witness,
        });
    }

    // Indefinite H_g (det_h < 0): eigendecompose symmetric 2x2 Hessian to find the
    // exact 2 asymptotic lines v^T H_g v = 0 => 4 outgoing half-branches.
    let diff = 0.5 * (h[0][0] - h[1][1]);
    let disc = diff.hypot(h[0][1]);
    let lam_pos = 0.5 * trace_h + disc; // > 0
    let lam_neg = 0.5 * trace_h - disc; // < 0
    let theta = 0.5 * (2.0 * h[0][1]).atan2(h[0][0] - h[1][1]);
    let (st, ct) = theta.sin_cos();
    let v_pos = [ct, st];
    let v_neg = [-st, ct];
    let ratio = (-lam_neg / lam_pos).max(0.0).sqrt(); // v_pos * ratio ± v_neg satisfies v^T H v = 0.
    let raw_dirs = [
        [ratio * v_pos[0] + v_neg[0], ratio * v_pos[1] + v_neg[1]],
        [ratio * v_pos[0] - v_neg[0], ratio * v_pos[1] - v_neg[1]],
        [
            -(ratio * v_pos[0] + v_neg[0]),
            -(ratio * v_pos[1] + v_neg[1]),
        ],
        [
            -(ratio * v_pos[0] - v_neg[0]),
            -(ratio * v_pos[1] - v_neg[1]),
        ],
    ];

    let mut exits = [SaddleExitSeed {
        direction_3d: [0.0; 3],
        graph_xy: [0.0; 2],
        seed_q: [0.0; 4],
    }; 4];
    for (idx, d) in raw_dirs.iter().enumerate() {
        let len = d[0].hypot(d[1]).max(1.0e-15);
        let u2 = [d[0] / len, d[1] / len];
        let dir3 = add(scale(chart.e_x, u2[0]), scale(chart.e_y, u2[1]));
        let exit_xy = [xy[0] + exit_step * u2[0], xy[1] + exit_step * u2[1]];
        let exit_jet = chart.eval_gap_jet2(dag, s0, s1, exit_xy, q)?;
        exits[idx] = SaddleExitSeed {
            direction_3d: dir3,
            graph_xy: exit_xy,
            seed_q: exit_jet.q,
        };
    }

    witness::event("c2", "morse_saddle_classified");
    Ok(RelativeContactOutcome::MorseSaddle {
        point: pt,
        q,
        sidedness: Sidedness::Crossing,
        exits,
        residual: last_jet.g.abs(),
        zero_witness,
    })
}

// ---------------------------------------------------------------------------
// Rank-1 Rolling Tangency Ridge: g(s, w) = σ W² + r(s), trace g_w = 0
// ---------------------------------------------------------------------------

/// Classifies a positive-dimensional rolling tangency (`rank(H_g) = 1`) without
/// an overdetermined 5×4 tracer (§I.3.1):
/// 1. Aligns local coordinates `(s, w)` with the null (`s`) and nonzero-curvature
///    (`w`) eigenvectors of `H_g` (`|g_ww| > 0`).
/// 2. Traces the **regular** 1-D stationary ridge `g_w(s, w) = 0` across
///    `s ∈ [-half_span, +half_span]` in `steps` stations using 1-D Newton
///    `w <- w - g_w / g_ww` (guaranteed smooth by IFT whenever `g_ww != 0`).
/// 3. Measures `max |r(s)| = max |g(s, φ(s))|`; requires explicit
///    [`ZeroRelationWitness`] to certify `r ≡ 0` (otherwise returns honest
///    [`RelativeContactOutcome::UnresolvedContact`]).
/// 4. Reads sidedness directly from `sgn(g_ww)`.
#[allow(clippy::too_many_arguments)]
pub fn classify_rolling_ridge(
    dag: &SurfaceDag,
    s0: SurfaceId,
    s1: SurfaceId,
    seed_q: [f64; 4],
    half_span: f64,
    steps: usize,
    zero_witness: ZeroRelationWitness,
    gap_tol: f64,
) -> Result<RelativeContactOutcome, ContactOracleError> {
    let chart = CommonGraphChart::build(dag, s0, s1, seed_q, 0.95)?;
    let init_jet = chart.eval_gap_jet2(dag, s0, s1, [0.0, 0.0], seed_q)?;
    let h = init_jet.hess;
    let trace_h = h[0][0] + h[1][1];
    let diff = 0.5 * (h[0][0] - h[1][1]);
    let disc = diff.hypot(h[0][1]);
    let lam1 = 0.5 * trace_h + disc;
    let lam2 = 0.5 * trace_h - disc;

    // Select the principal direction with larger |λ| as `w` (transverse curvature),
    // and the near-null direction as `s` (ridge axis).
    let theta = 0.5 * (2.0 * h[0][1]).atan2(h[0][0] - h[1][1]);
    let (st, ct) = theta.sin_cos();
    let (e_w, e_s, lam_w) = if lam1.abs() >= lam2.abs() {
        ([ct, st], [-st, ct], lam1)
    } else {
        ([-st, ct], [ct, st], lam2)
    };
    if lam_w.abs() <= 1.0e-10 {
        return Ok(RelativeContactOutcome::UnresolvedContact {
            reason: "Hessian vanishes completely (higher-order flat contact)",
            measured_gap: init_jet.g.abs(),
        });
    }

    let n = steps.max(3);
    let mut stations = Vec::with_capacity(n);
    let mut max_r = 0.0_f64;
    let mut w_cur = 0.0_f64;
    let mut q_cur = init_jet.q;
    let mut sign_consistent = true;
    let expected_sign = if lam_w > 0.0 { 1.0 } else { -1.0 };

    for idx in 0..n {
        let frac = -1.0 + 2.0 * (idx as f64 / (n - 1) as f64);
        let s_val = frac * half_span;
        let mut converged_jet = None;
        for _ in 0..12 {
            let xy = [
                s_val * e_s[0] + w_cur * e_w[0],
                s_val * e_s[1] + w_cur * e_w[1],
            ];
            let jet = chart.eval_gap_jet2(dag, s0, s1, xy, q_cur)?;
            q_cur = jet.q;
            let g_w = jet.grad[0] * e_w[0] + jet.grad[1] * e_w[1];
            let g_ww = e_w[0] * (jet.hess[0][0] * e_w[0] + jet.hess[0][1] * e_w[1])
                + e_w[1] * (jet.hess[1][0] * e_w[0] + jet.hess[1][1] * e_w[1]);
            if g_ww.abs() <= 1.0e-12 {
                return Ok(RelativeContactOutcome::UnresolvedContact {
                    reason: "transverse curvature g_ww vanished along ridge",
                    measured_gap: jet.g.abs(),
                });
            }
            if g_w.abs() <= 1.0e-11 {
                converged_jet = Some((jet, g_ww));
                break;
            }
            w_cur -= g_w / g_ww;
        }
        let Some((jet, g_ww)) = converged_jet else {
            return Ok(RelativeContactOutcome::UnresolvedContact {
                reason: "regular ridge g_w = 0 Newton failed to converge",
                measured_gap: max_r,
            });
        };
        if g_ww * expected_sign <= 0.0 {
            sign_consistent = false;
        }
        max_r = max_r.max(jet.g.abs());
        let p0 = dag.eval_jet1(s0, [jet.q[0], jet.q[1]])?.p;
        let p1 = dag.eval_jet1(s1, [jet.q[2], jet.q[3]])?.p;
        stations.push(RidgeStation {
            sw: [s_val, w_cur],
            q: jet.q,
            point: scale(add(p0, p1), 0.5),
            residual_r: jet.g,
            g_ww,
        });
    }

    if !sign_consistent {
        return Ok(RelativeContactOutcome::UnresolvedContact {
            reason: "g_ww changed sign along rolling ridge",
            measured_gap: max_r,
        });
    }
    if max_r > gap_tol {
        return Ok(RelativeContactOutcome::UnresolvedContact {
            reason: "ridge residual r(s) exceeds zero tolerance",
            measured_gap: max_r,
        });
    }
    if !zero_witness.is_certified() {
        witness::event("c2", "unresolved_contact_honest");
        return Ok(RelativeContactOutcome::UnresolvedContact {
            reason: "rolling ridge r(s) ≈ 0 lacks exact zero-relation witness",
            measured_gap: max_r,
        });
    }

    witness::event("c2", "rolling_ridge_classified");
    Ok(RelativeContactOutcome::RollingRidge {
        stations,
        sidedness: Sidedness::Touching,
        side_sign: expected_sign,
        max_residual_r: max_r,
        zero_witness,
    })
}

// ---------------------------------------------------------------------------
// Quadric-pair & plane-quadric exact zero-relation witnesses (T2.7)
// ---------------------------------------------------------------------------

/// Derives an authoritative [`ZeroRelationWitness`] and full TWM quadric
/// classification for two exact rational [`QuadricSurface`]s:
/// - Exact algebraic tangency / singular contacts (`has_tangency_singularity`)
///   produce [`ZeroRelationWitness::AlgebraicZero`].
/// - Transverse (`SmoothQuartic`, `TwoConics { contact: Secant }`) and disjoint
///   (`Empty`) configurations produce [`ZeroRelationWitness::None`] so numeric
///   near-misses are never promoted to tangency.
pub fn zero_witness_for_quadrics(
    a: &QuadricSurface,
    b: &QuadricSurface,
) -> (ZeroRelationWitness, QuadricClassification) {
    let cls = classify_quadric_intersection(a, b);
    let witness = if has_tangency_singularity(&cls.morphology) {
        ZeroRelationWitness::AlgebraicZero
    } else {
        ZeroRelationWitness::None
    };
    (witness, cls)
}

/// Derives an authoritative [`ZeroRelationWitness`] for a plane
/// `n_x*x + n_y*y + n_z*z + d = 0` (`plane = [nx, ny, nz, d]`) against a
/// [`QuadricSurface`].
/// - Exact tangent point (`SinglePoint`), tangent ruling (`TangentLine`), or
///   coincident plane (`CoincidentPlane`) yield [`ZeroRelationWitness::AlgebraicZero`].
/// - Transverse (`Conic`, `TwoLines`) or disjoint (`Empty`) sections yield
///   [`ZeroRelationWitness::None`].
pub fn zero_witness_for_plane_quadric(
    plane: [f64; 4],
    quadric: &QuadricSurface,
) -> (ZeroRelationWitness, Option<PlaneQuadricRelation>) {
    let rel = classify_plane_quadric(plane, quadric);
    let witness = match rel {
        Some(
            PlaneQuadricRelation::SinglePoint
            | PlaneQuadricRelation::TangentLine
            | PlaneQuadricRelation::CoincidentPlane,
        ) => ZeroRelationWitness::AlgebraicZero,
        Some(
            PlaneQuadricRelation::Empty
            | PlaneQuadricRelation::TwoLines
            | PlaneQuadricRelation::Conic,
        )
        | None => ZeroRelationWitness::None,
    };
    (witness, rel)
}

/// Converts a sphere or circular cylinder [`AnalyticSurface`](super::proc_geom::AnalyticSurface)
/// into an exact rational [`QuadricSurface`] without transcendental functions (`N4`).
/// Returns `None` for `Plane`, `Cone`, or `Torus`.
pub fn analytic_surface_to_quadric(
    surface: &super::proc_geom::AnalyticSurface,
) -> Option<QuadricSurface> {
    match surface {
        super::proc_geom::AnalyticSurface::Sphere { center, radius, .. } => {
            QuadricSurface::sphere(*center, *radius)
        }
        super::proc_geom::AnalyticSurface::Cylinder {
            origin,
            axis,
            radius,
            ..
        } => QuadricSurface::cylinder(*origin, *axis, *radius),
        super::proc_geom::AnalyticSurface::Plane { .. }
        | super::proc_geom::AnalyticSurface::Cone { .. }
        | super::proc_geom::AnalyticSurface::Torus { .. } => None,
    }
}

/// Classifies a Morse `A_1` contact between two [`QuadricSurface`]s, short-circuiting
/// provably disjoint pencils (`Empty`) directly to [`RelativeContactOutcome::Disjoint`]
/// and supplying an authoritative [`ZeroRelationWitness::AlgebraicZero`] only when
/// TWM proves an exact tangency singularity.
#[allow(clippy::too_many_arguments)]
pub fn classify_quadric_morse_a1(
    dag: &SurfaceDag,
    s0: SurfaceId,
    s1: SurfaceId,
    qa: &QuadricSurface,
    qb: &QuadricSurface,
    seed_q: [f64; 4],
    gap_tol: f64,
    exit_step: f64,
) -> Result<(RelativeContactOutcome, QuadricClassification), ContactOracleError> {
    let (zero_witness, cls) = zero_witness_for_quadrics(qa, qb);
    if cls.morphology == QsicMorphology::Empty {
        let chart = CommonGraphChart::build(dag, s0, s1, seed_q, 0.95)?;
        let jet = chart.eval_gap_jet2(dag, s0, s1, [0.0, 0.0], seed_q)?;
        return Ok((RelativeContactOutcome::Disjoint { signed_gap: jet.g }, cls));
    }
    let outcome = classify_morse_a1(dag, s0, s1, seed_q, zero_witness, gap_tol, exit_step)?;
    Ok((outcome, cls))
}

// ---------------------------------------------------------------------------
// Unit Tests (C2 Relative Contact Oracle)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::proc_geom::AnalyticSurface;
    use crate::boolean::result_table::norm;

    #[test]
    fn morse_a1_isolated_sphere_plane_touch_and_honest_unresolved_without_witness() {
        let mut dag = SurfaceDag::new();
        // Plane z = 0 tangent to Sphere center=(0,0,5), R=5 at (0,0,0).
        let pl = dag.add_analytic(AnalyticSurface::Plane {
            origin: [0.0, 0.0, 0.0],
            normal: [0.0, 0.0, -1.0],
            u_axis: [1.0, 0.0, 0.0],
            v_axis: [0.0, 1.0, 0.0],
        });
        let sph = dag.add_analytic(AnalyticSurface::Sphere {
            center: [0.0, 0.0, 5.0],
            axis: [1.0, 0.0, 0.0], // polar axis along X so (0,0,0) is regular equatorial point!
            u_axis: [0.0, 1.0, 0.0],
            v_axis: [0.0, 0.0, -1.0],
            radius: 5.0,
            outward_radial: true,
        });
        // Seed slightly offset from exact touch (0,0,0) -> sphere u1 = pi/2, v1 = 0 gives (0, 0, 0).
        let seed_q = [0.1, -0.08, std::f64::consts::FRAC_PI_2 + 0.01, 0.02];

        // Without witness -> MUST return honest UnresolvedContact!
        let uncert = classify_morse_a1(
            &dag,
            pl,
            sph,
            seed_q,
            ZeroRelationWitness::None,
            1.0e-9,
            0.05,
        )
        .expect("oracle run");
        assert!(matches!(
            uncert,
            RelativeContactOutcome::UnresolvedContact { .. }
        ));

        // With AnalyticIdentity witness -> MorseTouch at (0,0,0)!
        let touch = classify_morse_a1(
            &dag,
            pl,
            sph,
            seed_q,
            ZeroRelationWitness::AnalyticIdentity,
            1.0e-9,
            0.05,
        )
        .expect("touch");
        match touch {
            RelativeContactOutcome::MorseTouch {
                point,
                sidedness,
                residual,
                ..
            } => {
                assert_eq!(sidedness, Sidedness::Touching);
                assert!(norm(point) < 1.0e-11);
                assert!(residual < 1.0e-12);
            }
            other => panic!("expected MorseTouch, got {other:?}"),
        }
    }

    #[test]
    fn morse_a1_saddle_produces_four_asymptotic_exit_branches() {
        let mut dag = SurfaceDag::new();
        // Plane z = 0 intersecting a torus at its inner saddle point (R=10, r=3 -> inner equator at x=7, z=0)
        // Wait: torus z = 0 at (7, 0, 0) has normal (-1, 0, 0)! Use plane x = 7 (normal +x).
        // At (7, 0, 0), torus inner equator has principal curvatures +1/3 (z-dir) and -1/7 (y-dir) => true Morse A_1 saddle!
        let pl = dag.add_analytic(AnalyticSurface::Plane {
            origin: [7.0, 0.0, 0.0],
            normal: [1.0, 0.0, 0.0],
            u_axis: [0.0, 1.0, 0.0],
            v_axis: [0.0, 0.0, 1.0],
        });
        let tor = dag.add_analytic(AnalyticSurface::Torus {
            center: [0.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            u_axis: [1.0, 0.0, 0.0],
            v_axis: [0.0, 1.0, 0.0],
            major_radius: 10.0,
            minor_radius: 3.0,
            outward_radial: true,
        });
        // Torus at u1 = 0, v1 = pi -> (10 - 3, 0, 0) = (7, 0, 0).
        let seed_q = [0.05, -0.04, 0.005, std::f64::consts::PI - 0.01];
        let res = classify_morse_a1(
            &dag,
            pl,
            tor,
            seed_q,
            ZeroRelationWitness::AnalyticIdentity,
            1.0e-9,
            0.2,
        )
        .expect("saddle");
        match res {
            RelativeContactOutcome::MorseSaddle {
                point,
                sidedness,
                exits,
                residual,
                ..
            } => {
                assert_eq!(sidedness, Sidedness::Crossing);
                assert!(norm(sub(point, [7.0, 0.0, 0.0])) < 1.0e-10);
                assert!(residual < 1.0e-12);
                // All 4 exit seeds should lie close to the true intersection (x ≈ 7).
                for exit in &exits {
                    let p_tor = dag
                        .eval_jet1(tor, [exit.seed_q[2], exit.seed_q[3]])
                        .expect("tor exit")
                        .p;
                    // On asymptotic curve at distance 0.2, |x - 7| is O(step^3) < 5e-3!
                    assert!((p_tor[0] - 7.0).abs() < 5.0e-3, "exit x={}", p_tor[0]);
                }
            }
            other => panic!("expected MorseSaddle, got {other:?}"),
        }
    }

    #[test]
    fn rolling_tangency_plane_on_cylinder_ruling_traces_regular_ridge() {
        let mut dag = SurfaceDag::new();
        // Plane x = 4 tangent along the ruling (4, 0, z) of Cylinder R = 4 along Z.
        let pl = dag.add_analytic(AnalyticSurface::Plane {
            origin: [4.0, 0.0, 0.0],
            normal: [1.0, 0.0, 0.0],
            u_axis: [0.0, 1.0, 0.0],
            v_axis: [0.0, 0.0, 1.0],
        });
        let cyl = dag.add_analytic(AnalyticSurface::Cylinder {
            origin: [0.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            u_axis: [1.0, 0.0, 0.0],
            v_axis: [0.0, 1.0, 0.0],
            radius: 4.0,
            outward_radial: true,
        });
        let seed_q = [0.0, 0.0, 0.0, 0.0];

        // Without witness -> honest UnresolvedContact!
        let uncert = classify_rolling_ridge(
            &dag,
            pl,
            cyl,
            seed_q,
            2.0,
            9,
            ZeroRelationWitness::None,
            1.0e-9,
        )
        .expect("ridge uncert");
        assert!(matches!(
            uncert,
            RelativeContactOutcome::UnresolvedContact { .. }
        ));

        // With AnalyticIdentity witness -> RollingRidge with 9 exact stations along x=4, y=0!
        let ridge = classify_rolling_ridge(
            &dag,
            pl,
            cyl,
            seed_q,
            2.0,
            9,
            ZeroRelationWitness::AnalyticIdentity,
            1.0e-9,
        )
        .expect("ridge");
        match ridge {
            RelativeContactOutcome::RollingRidge {
                stations,
                sidedness,
                max_residual_r,
                ..
            } => {
                assert_eq!(sidedness, Sidedness::Touching);
                assert_eq!(stations.len(), 9);
                assert!(max_residual_r < 1.0e-12);
                for st in &stations {
                    assert!((st.point[0] - 4.0).abs() < 1.0e-11);
                    assert!(st.point[1].abs() < 1.0e-11);
                }
            }
            other => panic!("expected RollingRidge, got {other:?}"),
        }
    }

    #[test]
    fn quadric_zero_witness_certifies_tangency_and_refuses_near_miss() {
        // Externally tangent spheres: center (0,0,5) R=5 vs center (0,0,-3) R=3 -> SinglePoint.
        let s_top = AnalyticSurface::Sphere {
            center: [0.0, 0.0, 5.0],
            axis: [1.0, 0.0, 0.0],
            u_axis: [0.0, 1.0, 0.0],
            v_axis: [0.0, 0.0, -1.0],
            radius: 5.0,
            outward_radial: true,
        };
        let s_bot = AnalyticSurface::Sphere {
            center: [0.0, 0.0, -3.0],
            axis: [1.0, 0.0, 0.0],
            u_axis: [0.0, 1.0, 0.0],
            v_axis: [0.0, 0.0, 1.0],
            radius: 3.0,
            outward_radial: true,
        };
        let q_top = analytic_surface_to_quadric(&s_top).expect("q_top");
        let q_bot = analytic_surface_to_quadric(&s_bot).expect("q_bot");
        let (w_tan, cls_tan) = zero_witness_for_quadrics(&q_top, &q_bot);
        assert_eq!(w_tan, ZeroRelationWitness::AlgebraicZero);
        assert_eq!(cls_tan.morphology, QsicMorphology::SinglePoint);

        let mut dag = SurfaceDag::new();
        let id_top = dag.add_analytic(s_top);
        let id_bot = dag.add_analytic(s_bot);
        let seed_q = [
            std::f64::consts::FRAC_PI_2 + 0.01,
            0.01,
            std::f64::consts::FRAC_PI_2 - 0.01,
            -0.01,
        ];
        let (outcome, _) =
            classify_quadric_morse_a1(&dag, id_top, id_bot, &q_top, &q_bot, seed_q, 1.0e-9, 0.05)
                .expect("tangent spheres");
        assert!(matches!(
            outcome,
            RelativeContactOutcome::MorseTouch {
                zero_witness: ZeroRelationWitness::AlgebraicZero,
                ..
            }
        ));

        // Near-miss spheres separated by 1e-12 -> Empty, ZeroRelationWitness::None -> Disjoint!
        let s_near = AnalyticSurface::Sphere {
            center: [0.0, 0.0, -3.0 - 1.0e-12],
            axis: [1.0, 0.0, 0.0],
            u_axis: [0.0, 1.0, 0.0],
            v_axis: [0.0, 0.0, 1.0],
            radius: 3.0,
            outward_radial: true,
        };
        let q_near = analytic_surface_to_quadric(&s_near).expect("q_near");
        let (w_near, cls_near) = zero_witness_for_quadrics(&q_top, &q_near);
        assert_eq!(w_near, ZeroRelationWitness::None);
        assert_eq!(cls_near.morphology, QsicMorphology::Empty);

        let id_near = dag.add_analytic(s_near);
        let (disj_out, _) = classify_quadric_morse_a1(
            &dag,
            id_top,
            id_near,
            &q_top,
            &q_near,
            [
                std::f64::consts::FRAC_PI_2,
                0.0,
                std::f64::consts::FRAC_PI_2,
                0.0,
            ],
            1.0e-9,
            0.05,
        )
        .expect("disjoint near-miss");
        assert!(matches!(disj_out, RelativeContactOutcome::Disjoint { .. }));

        // Transverse Steinmetz cylinders -> TwoConics(Secant), never promoted to AlgebraicZero!
        let cyl_z = QuadricSurface::cylinder([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 2.0).expect("cz");
        let cyl_x = QuadricSurface::cylinder([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 2.0).expect("cx");
        let (w_sec, cls_sec) = zero_witness_for_quadrics(&cyl_z, &cyl_x);
        assert_eq!(w_sec, ZeroRelationWitness::None);
        assert!(!matches!(cls_sec.morphology, QsicMorphology::Empty));

        // Plane-quadric tangent ruling -> AlgebraicZero, transverse -> None.
        let (w_pl_tan, rel_tan) = zero_witness_for_plane_quadric([1.0, 0.0, 0.0, -2.0], &cyl_z);
        assert_eq!(w_pl_tan, ZeroRelationWitness::AlgebraicZero);
        assert_eq!(rel_tan, Some(PlaneQuadricRelation::TangentLine));

        let (w_pl_sec, rel_sec) = zero_witness_for_plane_quadric([1.0, 0.0, 0.0, -1.0], &cyl_z);
        assert_eq!(w_pl_sec, ZeroRelationWitness::None);
        assert_eq!(rel_sec, Some(PlaneQuadricRelation::TwoLines));
    }
}
