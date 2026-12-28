#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! C1 (Primitive 1): First-Class Procedural Intersection Curves (`ImplicitArc`),
//! Monotone Implicit Charts (`ImplicitChart`), Free `y'`/`y''` Derivatives, and
//! Three-Tier Edge Representation.
//!
//! Implements §I.2.3 and §II.2 (C1) of `docs/CONSTRUCTIVE_CLOSURE_BUILD_SPEC.md`
//! (Rev 1) directly on top of C0's [`SurfaceDag`] and M8's [`MonotoneAxis`] /
//! [`ArcChart`]:
//!
//! - **Structural pcurve / 3-D agreement:** Every point on an [`ImplicitArc`] is
//!   the root `q(t) = (u_0, v_0, u_1, v_1)` of `F(q) = S_0(u_0, v_0) - S_1(u_1, v_1) = 0`
//!   with one free monotone coordinate `q[free_axis] = t` and complementary
//!   `3 × 3` Jacobian `F_y`. Left pcurve `(u_0, v_0)`, right pcurve `(u_1, v_1)`,
//!   and spatial edge `S_0(u_0, v_0)` are projections of the SAME root, eliminating
//!   E1 pcurve disagreements by construction.
//! - **Free implicit 1st and 2nd derivatives:** Reusing the SAME column-equilibrated
//!   `3 × 3` LU factorization of `F_y`:
//!   `y' = -F_y^{-1} F_t`, `y'' = -F_y^{-1} (F_{tt} + 2 F_{ty} y' + F_{yy}[y', y'])`.
//! - **Three-tier representation:**
//!   1. Authoritative procedural chart chain (`Vec<ImplicitChart>`) + `ArcId` +
//!      `EndpointUses` (native closed loops without synthetic seam vertices),
//!   2. Derived cached evaluation samples (`Vec<ArcSample>`),
//!   3. Derived adaptive polyline for display/export (`sample_polyline`).
//! - **Domain containment & shadow comparison:** Validates `[[e]] ⊆ [[f]]` on both
//!   faces and shadow-compares discrete UV chords against authoritative procedural
//!   pullbacks to retire post-hoc `trace_reconcile.rs` welds safely.

use truck_epistemics::P2Grade;

use super::float_march::{ArcChart, MonotoneAxis};
use super::proc_geom::{DomainBox, ProcGeomRefusal, SurfaceDag, SurfaceId};
use super::result_table::{add, cross, dot, norm, scale, sub};
use super::witness;

// ---------------------------------------------------------------------------
// Identity, endpoints, and errors
// ---------------------------------------------------------------------------

/// Canonical shared identifier for one procedural intersection branch across
/// both incident face domains.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ArcId(pub u64);

/// Topological endpoint structure of an [`ImplicitArc`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndpointUses {
    /// Open curve bounded by optional canonical vertex IDs at `s = 0` and `s = 1`.
    Open {
        /// Canonical vertex ID at the start of the arc (`s = 0`).
        start_vertex: Option<u64>,
        /// Canonical vertex ID at the end of the arc (`s = 1`).
        end_vertex: Option<u64>,
    },
    /// Native closed intersection loop (`q(1) == q(0)` up to periodicity);
    /// requires no synthetic split vertex.
    ClosedLoop,
}

/// Typed refusal reasons for C1 procedural intersection curves.
#[derive(Clone, Debug, PartialEq)]
pub enum ImplicitArcError {
    /// Underlying procedural surface evaluation failed.
    Surface(ProcGeomRefusal),
    /// Complementary `3 × 3` Jacobian `F_y` is singular or ill-conditioned
    /// (rank drop / tangency — hand off to C2 `relative_contact`).
    SingularJacobian,
    /// Conditioned `3 × 3` Newton corrector did not converge within tolerance.
    NewtonNonConvergent {
        /// Final spatial gap `||S_0 - S_1||`.
        residual: f64,
    },
    /// Query parameter lies outside the arc's domain.
    ParameterOutOfRange,
    /// Chart chain is empty or invalid.
    EmptyArc,
    /// Procedural arc exits a declared face domain (`[[e]] ⊄ [[f]]`).
    DomainContainmentViolation {
        /// Which side (`0` = left, `1` = right) exited its domain.
        side: u8,
        /// Violating `(u, v)` coordinates.
        uv: [f64; 2],
    },
}

impl From<ProcGeomRefusal> for ImplicitArcError {
    fn from(value: ProcGeomRefusal) -> Self {
        Self::Surface(value)
    }
}

// ---------------------------------------------------------------------------
// Column-equilibrated 3x3 LU solver & 4-D cofactor tangent
// ---------------------------------------------------------------------------

/// Column-equilibrated `3 × 3` LU factorization reused across Newton correction,
/// `y' = -F_y^{-1} F_t`, and `y'' = -F_y^{-1} rhs`.
#[derive(Clone, Copy, Debug)]
pub struct Lu3x3 {
    lu: [[f64; 3]; 3],
    perm: [usize; 3],
    col_scale: [f64; 3],
    /// Estimated condition proxy: minimum scaled pivot magnitude.
    pub min_pivot: f64,
}

impl Lu3x3 {
    /// Factors a `3 × 3` matrix given by its three columns `[c0, c1, c2]`.
    pub fn factor(cols: [[f64; 3]; 3]) -> Option<Self> {
        let col_scale = [norm(cols[0]), norm(cols[1]), norm(cols[2])];
        if !col_scale.iter().all(|s| s.is_finite() && *s > 1.0e-30) {
            return None;
        }
        let mut a = [
            [
                cols[0][0] / col_scale[0],
                cols[1][0] / col_scale[1],
                cols[2][0] / col_scale[2],
            ],
            [
                cols[0][1] / col_scale[0],
                cols[1][1] / col_scale[1],
                cols[2][1] / col_scale[2],
            ],
            [
                cols[0][2] / col_scale[0],
                cols[1][2] / col_scale[1],
                cols[2][2] / col_scale[2],
            ],
        ];
        let mut perm = [0usize, 1, 2];
        let mut min_pivot = f64::INFINITY;
        for k in 0..3 {
            let mut piv_row = k;
            let mut piv_val = a[k][k].abs();
            for (r, row) in a.iter().enumerate().skip(k + 1) {
                let v = row[k].abs();
                if v > piv_val {
                    piv_val = v;
                    piv_row = r;
                }
            }
            if !(piv_val.is_finite() && piv_val > 1.0e-12) {
                return None;
            }
            min_pivot = min_pivot.min(piv_val);
            if piv_row != k {
                a.swap(k, piv_row);
                perm.swap(k, piv_row);
            }
            let diag = a[k][k];
            for r in (k + 1)..3 {
                let mult = a[r][k] / diag;
                a[r][k] = mult;
                for c in (k + 1)..3 {
                    a[r][c] -= mult * a[k][c];
                }
            }
        }
        Some(Self {
            lu: a,
            perm,
            col_scale,
            min_pivot,
        })
    }

    /// Solves `A x = rhs` using the cached column-equilibrated LU factorization.
    pub fn solve(&self, rhs: [f64; 3]) -> Option<[f64; 3]> {
        let mut y = [rhs[self.perm[0]], rhs[self.perm[1]], rhs[self.perm[2]]];
        for r in 1..3 {
            for c in 0..r {
                y[r] -= self.lu[r][c] * y[c];
            }
        }
        let mut x = [0.0_f64; 3];
        for r in (0..3).rev() {
            let mut acc = y[r];
            for c in (r + 1)..3 {
                acc -= self.lu[r][c] * x[c];
            }
            let val = acc / self.lu[r][r];
            if !val.is_finite() {
                return None;
            }
            x[r] = val;
        }
        for i in 0..3 {
            x[i] /= self.col_scale[i];
            if !x[i].is_finite() {
                return None;
            }
        }
        Some(x)
    }
}

/// Computes the 4-D cofactor tangent `T_i = (-1)^{i+1} det(DF_{\hat{i}})` and
/// picks the maximally well-conditioned monotone coordinate `k = argmax_i |T_i| / ||col_i||`
/// (Theorem 4.6 / §I.2.3).
pub fn select_monotone_axis(
    du0: [f64; 3],
    dv0: [f64; 3],
    du1: [f64; 3],
    dv1: [f64; 3],
) -> Option<([f64; 4], MonotoneAxis)> {
    let cols = [du0, dv0, scale(du1, -1.0), scale(dv1, -1.0)];
    let det3 = |a: [f64; 3], b: [f64; 3], c: [f64; 3]| dot(a, cross(b, c));
    let t = [
        det3(cols[1], cols[2], cols[3]),
        -det3(cols[0], cols[2], cols[3]),
        det3(cols[0], cols[1], cols[3]),
        -det3(cols[0], cols[1], cols[2]),
    ];
    let t_norm = (t[0] * t[0] + t[1] * t[1] + t[2] * t[2] + t[3] * t[3]).sqrt();
    if !(t_norm > 1.0e-18 && t_norm.is_finite()) {
        return None;
    }
    let unit_t = [t[0] / t_norm, t[1] / t_norm, t[2] / t_norm, t[3] / t_norm];
    // Scale-invariant conditioning score: |T_i| * ||col_i|| (proportional to det of column-normalized F_y).
    let mut best_axis = MonotoneAxis::U0;
    let mut best_score = -1.0_f64;
    for axis in MonotoneAxis::ALL {
        let idx = axis.index();
        let score = t[idx].abs() * norm(cols[idx]).max(1.0e-12);
        if score > best_score {
            best_score = score;
            best_axis = axis;
        }
    }
    Some((unit_t, best_axis))
}

// ---------------------------------------------------------------------------
// Core Newton + implicit 1st/2nd derivative evaluation on SurfaceDag
// ---------------------------------------------------------------------------

/// Converged 4-D root and exact 1st-order implicit derivative on `(S_0, S_1)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImplicitEval1 {
    /// Converged 4-D parameter root `[u_0, v_0, u_1, v_1]`.
    pub q: [f64; 4],
    /// Spatial point `S_0(u_0, v_0)`.
    pub point: [f64; 3],
    /// Exact gap `||S_0(u_0, v_0) - S_1(u_1, v_1)||`.
    pub residual: f64,
    /// Exact implicit derivative `dq/dt` (`deriv_q[free_axis] == 1.0`).
    pub deriv_q: [f64; 4],
    /// Exact spatial tangent `dP/dt = S_0,u u'_0 + S_0,v v'_0`.
    pub tangent: [f64; 3],
    /// Minimum scaled pivot of `F_y` at convergence.
    pub min_pivot: f64,
}

/// Converged 4-D root plus exact 1st and 2nd implicit derivatives (`y'`, `y''`)
/// computed from ONE shared `3 × 3` LU factorization of `F_y` (§I.2.3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImplicitEval2 {
    /// Embedded 1st-order evaluation.
    pub eval1: ImplicitEval1,
    /// Exact 2nd implicit derivative `d²q/dt²` (`deriv2_q[free_axis] == 0.0`).
    pub deriv2_q: [f64; 4],
    /// Exact spatial 2nd derivative `d²P/dt²`.
    pub accel: [f64; 3],
}

/// Solves `F(q) = S_0(u_0, v_0) - S_1(u_1, v_1) = 0` holding `q[free_axis]`
/// fixed via conditioned `3 × 3` Newton iteration and returns `(q, y')`.
pub fn solve_monotone_point_dag(
    dag: &SurfaceDag,
    left: SurfaceId,
    right: SurfaceId,
    free_axis: MonotoneAxis,
    q_init: [f64; 4],
    tol: f64,
) -> Result<ImplicitEval1, ImplicitArcError> {
    let mut q = q_init;
    let free_idx = free_axis.index();
    let [i0, i1, i2] = free_axis.constrained_indices();
    let max_iter = 12usize;
    let mut last_res = f64::INFINITY;

    for _ in 0..max_iter {
        let j0 = dag.eval_jet1(left, [q[0], q[1]])?;
        let j1 = dag.eval_jet1(right, [q[2], q[3]])?;
        let f = sub(j0.p, j1.p);
        let res = norm(f);
        last_res = res;
        let cols = [j0.du, j0.dv, scale(j1.du, -1.0), scale(j1.dv, -1.0)];
        let lu = Lu3x3::factor([cols[i0], cols[i1], cols[i2]])
            .ok_or(ImplicitArcError::SingularJacobian)?;

        if res <= tol {
            let y_prime = lu
                .solve(scale(cols[free_idx], -1.0))
                .ok_or(ImplicitArcError::SingularJacobian)?;
            let mut dq = [0.0_f64; 4];
            dq[free_idx] = 1.0;
            dq[i0] = y_prime[0];
            dq[i1] = y_prime[1];
            dq[i2] = y_prime[2];
            let tangent = add(scale(j0.du, dq[0]), scale(j0.dv, dq[1]));
            return Ok(ImplicitEval1 {
                q,
                point: j0.p,
                residual: res,
                deriv_q: dq,
                tangent,
                min_pivot: lu.min_pivot,
            });
        }

        let dy = lu
            .solve(scale(f, -1.0))
            .ok_or(ImplicitArcError::SingularJacobian)?;
        let step_norm = norm(dy);
        q[i0] += dy[0];
        q[i1] += dy[1];
        q[i2] += dy[2];
        if step_norm <= 1.0e-14 && res <= tol * 10.0 {
            let j0_f = dag.eval_jet1(left, [q[0], q[1]])?;
            let j1_f = dag.eval_jet1(right, [q[2], q[3]])?;
            let final_res = norm(sub(j0_f.p, j1_f.p));
            if final_res <= tol * 10.0 {
                let cols_f = [j0_f.du, j0_f.dv, scale(j1_f.du, -1.0), scale(j1_f.dv, -1.0)];
                let lu_f = Lu3x3::factor([cols_f[i0], cols_f[i1], cols_f[i2]])
                    .ok_or(ImplicitArcError::SingularJacobian)?;
                let y_prime = lu_f
                    .solve(scale(cols_f[free_idx], -1.0))
                    .ok_or(ImplicitArcError::SingularJacobian)?;
                let mut dq = [0.0_f64; 4];
                dq[free_idx] = 1.0;
                dq[i0] = y_prime[0];
                dq[i1] = y_prime[1];
                dq[i2] = y_prime[2];
                let tangent = add(scale(j0_f.du, dq[0]), scale(j0_f.dv, dq[1]));
                return Ok(ImplicitEval1 {
                    q,
                    point: j0_f.p,
                    residual: final_res,
                    deriv_q: dq,
                    tangent,
                    min_pivot: lu_f.min_pivot,
                });
            }
        }
    }

    Err(ImplicitArcError::NewtonNonConvergent { residual: last_res })
}

/// Evaluates `q`, `q' = dq/dt`, and `q'' = d²q/dt²` at a converged root using
/// the SAME `3 × 3` LU factorization of `F_y`:
/// `F_y y'' = -(D²S_0[q'_0, q'_0] - D²S_1[q'_1, q'_1])`.
pub fn eval_monotone_jet2_dag(
    dag: &SurfaceDag,
    left: SurfaceId,
    right: SurfaceId,
    free_axis: MonotoneAxis,
    q_init: [f64; 4],
    tol: f64,
) -> Result<ImplicitEval2, ImplicitArcError> {
    let eval1 = solve_monotone_point_dag(dag, left, right, free_axis, q_init, tol)?;
    let q = eval1.q;
    let dq = eval1.deriv_q;
    let j0 = dag.eval_jet2(left, [q[0], q[1]])?;
    let j1 = dag.eval_jet2(right, [q[2], q[3]])?;
    let cols = [j0.du, j0.dv, scale(j1.du, -1.0), scale(j1.dv, -1.0)];
    let [i0, i1, i2] = free_axis.constrained_indices();
    let lu =
        Lu3x3::factor([cols[i0], cols[i1], cols[i2]]).ok_or(ImplicitArcError::SingularJacobian)?;

    // Directional 2nd derivative of F = S_0 - S_1 along q':
    // d2_s0 = S_0,uu u0'^2 + 2 S_0,uv u0' v0' + S_0,vv v0'^2
    let d2_s0 = add(
        add(
            scale(j0.duu, dq[0] * dq[0]),
            scale(j0.duv, 2.0 * dq[0] * dq[1]),
        ),
        scale(j0.dvv, dq[1] * dq[1]),
    );
    let d2_s1 = add(
        add(
            scale(j1.duu, dq[2] * dq[2]),
            scale(j1.duv, 2.0 * dq[2] * dq[3]),
        ),
        scale(j1.dvv, dq[3] * dq[3]),
    );
    let rhs = scale(sub(d2_s0, d2_s1), -1.0);
    let y_dprime = lu.solve(rhs).ok_or(ImplicitArcError::SingularJacobian)?;

    let mut d2q = [0.0_f64; 4];
    d2q[free_axis.index()] = 0.0;
    d2q[i0] = y_dprime[0];
    d2q[i1] = y_dprime[1];
    d2q[i2] = y_dprime[2];

    let accel = add(d2_s0, add(scale(j0.du, d2q[0]), scale(j0.dv, d2q[1])));
    Ok(ImplicitEval2 {
        eval1,
        deriv2_q: d2q,
        accel,
    })
}

// ---------------------------------------------------------------------------
// ImplicitChart & three-tier ImplicitArc
// ---------------------------------------------------------------------------

/// One monotone implicit-function chart `q[free_axis] = t`, `F(q(t)) = 0`
/// along a procedural intersection curve.
#[derive(Clone, Debug, PartialEq)]
pub struct ImplicitChart {
    /// Coordinate held fixed as the independent chart parameter `t`.
    pub free_axis: MonotoneAxis,
    /// Ordered parameter interval `[t_start, t_end]` along `free_axis`.
    pub domain: [f64; 2],
    /// Unwrapped 4-D parameters `[u_0, v_0, u_1, v_1]` at `t_start`.
    pub start_q: [f64; 4],
    /// Unwrapped 4-D parameters `[u_0, v_0, u_1, v_1]` at `t_end`.
    pub end_q: [f64; 4],
    /// Implicit derivative `dq/dt` at `t_start`.
    pub start_deriv: [f64; 4],
    /// Implicit derivative `dq/dt` at `t_end`.
    pub end_deriv: [f64; 4],
    /// Conservative 4-D parameter box `[[min_k, max_k]; 4]` enclosing the chart.
    pub root_box: [[f64; 2]; 4],
    /// Largest observed spatial residual on this chart.
    pub max_residual: f64,
    /// Epistemic grade of the chart certificate.
    pub grade: P2Grade,
}

impl ImplicitChart {
    /// Adapts an M8 [`ArcChart`] into a C1 [`ImplicitChart`].
    pub fn from_march_chart(chart: &ArcChart, grade: P2Grade) -> Self {
        let mut root_box = [[0.0_f64; 2]; 4];
        for k in 0..4 {
            let lo = chart.start_q[k].min(chart.end_q[k]);
            let hi = chart.start_q[k].max(chart.end_q[k]);
            let pad = 0.05 * (hi - lo) + 1.0e-9;
            root_box[k] = [lo - pad, hi + pad];
        }
        Self {
            free_axis: chart.free_axis,
            domain: chart.domain,
            start_q: chart.start_q,
            end_q: chart.end_q,
            start_deriv: chart.start_deriv,
            end_deriv: chart.end_deriv,
            root_box,
            max_residual: chart.max_residual,
            grade,
        }
    }

    /// Cubic Hermite predictor for `q(t)` inside `self.domain` (exact to `O(h⁴)`).
    pub fn predict_q(&self, t: f64) -> Result<[f64; 4], ImplicitArcError> {
        let dt = self.domain[1] - self.domain[0];
        if !(dt.abs() > 1.0e-15) || !t.is_finite() {
            return Err(ImplicitArcError::ParameterOutOfRange);
        }
        let s = (t - self.domain[0]) / dt;
        if !s.is_finite() || !(-1.0e-6..=1.0 + 1.0e-6).contains(&s) {
            return Err(ImplicitArcError::ParameterOutOfRange);
        }
        let s2 = s * s;
        let s3 = s2 * s;
        let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
        let h10 = s3 - 2.0 * s2 + s;
        let h01 = -2.0 * s3 + 3.0 * s2;
        let h11 = s3 - s2;
        let mut q = [0.0_f64; 4];
        for k in 0..4 {
            q[k] = h00 * self.start_q[k]
                + h10 * dt * self.start_deriv[k]
                + h01 * self.end_q[k]
                + h11 * dt * self.end_deriv[k];
        }
        q[self.free_axis.index()] = t;
        Ok(q)
    }

    /// Evaluates the authoritative implicit root `(q, P, q', P')` at `t` on
    /// `(left, right)` in `dag`.
    pub fn eval1(
        &self,
        dag: &SurfaceDag,
        left: SurfaceId,
        right: SurfaceId,
        t: f64,
        tol: f64,
    ) -> Result<ImplicitEval1, ImplicitArcError> {
        witness::event("c1", "implicit_arc_evals");
        let q_pred = self.predict_q(t)?;
        solve_monotone_point_dag(dag, left, right, self.free_axis, q_pred, tol)
    }

    /// Evaluates `(q, q', q'', P, P', P'')` at `t` from one shared `3 × 3` LU.
    pub fn eval2(
        &self,
        dag: &SurfaceDag,
        left: SurfaceId,
        right: SurfaceId,
        t: f64,
        tol: f64,
    ) -> Result<ImplicitEval2, ImplicitArcError> {
        witness::event("c1", "implicit_arc_evals");
        let q_pred = self.predict_q(t)?;
        eval_monotone_jet2_dag(dag, left, right, self.free_axis, q_pred, tol)
    }
}

/// Derived Tier-2 numerical sample cached along an [`ImplicitArc`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArcSample {
    /// Normalized global fraction `s ∈ [0, 1]` along the chart chain.
    pub fraction: f64,
    /// Exact 4-D parameters `[u_0, v_0, u_1, v_1]`.
    pub q: [f64; 4],
    /// Exact 3-D point `S_0(u_0, v_0)`.
    pub point: [f64; 3],
    /// Unit spatial tangent along arc orientation.
    pub unit_tangent: [f64; 3],
}

/// First-class three-tier procedural intersection curve (§I.2.3):
/// - **Tier 1 (authoritative):** `charts` (`Vec<ImplicitChart>`) + `id` + `endpoints`.
/// - **Tier 2 (derived accelerator):** `cached_samples` (`Vec<ArcSample>`).
/// - **Tier 3 (derived display/export):** generated on demand via [`Self::sample_polyline`].
#[derive(Clone, Debug, PartialEq)]
pub struct ImplicitArc {
    /// Single shared canonical identifier for both incident faces.
    pub id: ArcId,
    /// Procedural surfaces `(left, right)` in the owning [`SurfaceDag`].
    pub surfaces: (SurfaceId, SurfaceId),
    /// Native open or closed-loop endpoint topology.
    pub endpoints: EndpointUses,
    /// Authoritative chain of monotone implicit charts.
    pub charts: Vec<ImplicitChart>,
    /// Number of `MonotoneAxis` switches along the chain.
    pub axis_switches: usize,
    /// Tier-2 derived cached samples at chart boundaries.
    pub cached_samples: Vec<ArcSample>,
}

impl ImplicitArc {
    /// Constructs a three-tier [`ImplicitArc`] from an authoritative chain of
    /// [`ImplicitChart`]s, populating Tier-2 cached boundary samples and
    /// counting `MonotoneAxis` switches.
    pub fn from_charts(
        id: ArcId,
        surfaces: (SurfaceId, SurfaceId),
        endpoints: EndpointUses,
        charts: Vec<ImplicitChart>,
        dag: &SurfaceDag,
    ) -> Result<Self, ImplicitArcError> {
        if charts.is_empty() {
            return Err(ImplicitArcError::EmptyArc);
        }
        let mut axis_switches = 0usize;
        for w in charts.windows(2) {
            if w[0].free_axis != w[1].free_axis {
                axis_switches += 1;
            }
        }
        if axis_switches > 0 {
            witness::event_by("c1", "axis_switches", axis_switches as u64);
        }
        let n = charts.len();
        let mut cached_samples = Vec::with_capacity(n + 1);
        for (idx, chart) in charts.iter().enumerate() {
            let j0 = dag.eval_jet1(surfaces.0, [chart.start_q[0], chart.start_q[1]])?;
            let dir = add(
                scale(j0.du, chart.start_deriv[0]),
                scale(j0.dv, chart.start_deriv[1]),
            );
            let sign = if chart.domain[1] >= chart.domain[0] {
                1.0
            } else {
                -1.0
            };
            let tan_len = norm(dir);
            let unit_t = if tan_len > 1.0e-15 {
                scale(dir, sign / tan_len)
            } else {
                [0.0; 3]
            };
            cached_samples.push(ArcSample {
                fraction: idx as f64 / n as f64,
                q: chart.start_q,
                point: j0.p,
                unit_tangent: unit_t,
            });
        }
        if let Some(last) = charts.last() {
            let j0 = dag.eval_jet1(surfaces.0, [last.end_q[0], last.end_q[1]])?;
            let dir = add(
                scale(j0.du, last.end_deriv[0]),
                scale(j0.dv, last.end_deriv[1]),
            );
            let sign = if last.domain[1] >= last.domain[0] {
                1.0
            } else {
                -1.0
            };
            let tan_len = norm(dir);
            let unit_t = if tan_len > 1.0e-15 {
                scale(dir, sign / tan_len)
            } else {
                [0.0; 3]
            };
            cached_samples.push(ArcSample {
                fraction: 1.0,
                q: last.end_q,
                point: j0.p,
                unit_tangent: unit_t,
            });
        }
        Ok(Self {
            id,
            surfaces,
            endpoints,
            charts,
            axis_switches,
            cached_samples,
        })
    }

    /// True if this arc is a native closed loop (`EndpointUses::ClosedLoop`).
    pub fn is_closed_loop(&self) -> bool {
        matches!(self.endpoints, EndpointUses::ClosedLoop)
    }

    /// Evaluates the authoritative procedural intersection curve at global
    /// fraction `s ∈ [0, 1]` (replaces linear UV midpoint guesses with exact
    /// structural root evaluation).
    pub fn eval_at_fraction(
        &self,
        dag: &SurfaceDag,
        s: f64,
        tol: f64,
    ) -> Result<ImplicitEval1, ImplicitArcError> {
        if !(0.0..=1.0).contains(&s) || self.charts.is_empty() {
            return Err(ImplicitArcError::ParameterOutOfRange);
        }
        let n = self.charts.len();
        let scaled = s * n as f64;
        let chart_idx = (scaled.floor() as usize).min(n - 1);
        let local_s = (scaled - chart_idx as f64).clamp(0.0, 1.0);
        let chart = &self.charts[chart_idx];
        let t = chart.domain[0] + local_s * (chart.domain[1] - chart.domain[0]);
        chart.eval1(dag, self.surfaces.0, self.surfaces.1, t, tol)
    }

    /// Exact structural midpoint (`s = 0.5`): left UV, right UV, and 3-D point
    /// projected from the same converged root.
    pub fn exact_midpoint(
        &self,
        dag: &SurfaceDag,
        tol: f64,
    ) -> Result<ImplicitEval1, ImplicitArcError> {
        self.eval_at_fraction(dag, 0.5, tol)
    }

    /// Evaluates exact 2nd-order implicit jet `(q, q', q'', P, P', P'')` at `s ∈ [0, 1]`.
    pub fn eval2_at_fraction(
        &self,
        dag: &SurfaceDag,
        s: f64,
        tol: f64,
    ) -> Result<ImplicitEval2, ImplicitArcError> {
        if !(0.0..=1.0).contains(&s) || self.charts.is_empty() {
            return Err(ImplicitArcError::ParameterOutOfRange);
        }
        let n = self.charts.len();
        let scaled = s * n as f64;
        let chart_idx = (scaled.floor() as usize).min(n - 1);
        let local_s = (scaled - chart_idx as f64).clamp(0.0, 1.0);
        let chart = &self.charts[chart_idx];
        let t = chart.domain[0] + local_s * (chart.domain[1] - chart.domain[0]);
        chart.eval2(dag, self.surfaces.0, self.surfaces.1, t, tol)
    }

    /// Validates `[[e]] ⊆ [[f]]` domain containment for both left and right
    /// face domains at all chart endpoints and midpoints.
    pub fn validate_containment(
        &self,
        dag: &SurfaceDag,
        left_domain: DomainBox,
        right_domain: DomainBox,
        domain_tol: f64,
        newton_tol: f64,
    ) -> Result<(), ImplicitArcError> {
        let check_uv = |side: u8, uv: [f64; 2], dom: DomainBox| -> Result<(), ImplicitArcError> {
            if uv[0] < dom.u[0] - domain_tol
                || uv[0] > dom.u[1] + domain_tol
                || uv[1] < dom.v[0] - domain_tol
                || uv[1] > dom.v[1] + domain_tol
            {
                return Err(ImplicitArcError::DomainContainmentViolation { side, uv });
            }
            Ok(())
        };
        for sample in &self.cached_samples {
            check_uv(0, [sample.q[0], sample.q[1]], left_domain)?;
            check_uv(1, [sample.q[2], sample.q[3]], right_domain)?;
        }
        for chart in &self.charts {
            let t_mid = 0.5 * (chart.domain[0] + chart.domain[1]);
            let mid = chart.eval1(dag, self.surfaces.0, self.surfaces.1, t_mid, newton_tol)?;
            check_uv(0, [mid.q[0], mid.q[1]], left_domain)?;
            check_uv(1, [mid.q[2], mid.q[3]], right_domain)?;
        }
        Ok(())
    }

    /// Tier-3 derived adaptive polyline for display/tessellation export;
    /// subdivides any chart whose midpoint deviates from its straight chord by
    /// more than `max_chord_err` without altering the authoritative charts.
    pub fn sample_polyline(
        &self,
        dag: &SurfaceDag,
        max_chord_err: f64,
        newton_tol: f64,
    ) -> Result<Vec<[f64; 3]>, ImplicitArcError> {
        let mut pts = Vec::new();
        for (idx, chart) in self.charts.iter().enumerate() {
            let p_start = dag
                .eval_jet1(self.surfaces.0, [chart.start_q[0], chart.start_q[1]])?
                .p;
            let p_end = dag
                .eval_jet1(self.surfaces.0, [chart.end_q[0], chart.end_q[1]])?
                .p;
            if idx == 0 {
                pts.push(p_start);
            }
            subdivide_chart_polyline(
                &PolylineSubdivCtx {
                    chart,
                    dag,
                    surfaces: self.surfaces,
                    max_chord_err: max_chord_err.max(1.0e-9), // H-3: chord error floor
                    newton_tol,
                },
                chart.domain[0],
                chart.domain[1],
                p_start,
                p_end,
                0,
                &mut pts,
            )?;
        }
        Ok(pts)
    }
}

struct PolylineSubdivCtx<'a> {
    chart: &'a ImplicitChart,
    dag: &'a SurfaceDag,
    surfaces: (SurfaceId, SurfaceId),
    max_chord_err: f64,
    newton_tol: f64,
}

fn subdivide_chart_polyline(
    ctx: &PolylineSubdivCtx<'_>,
    t0: f64,
    t1: f64,
    p0: [f64; 3],
    p1: [f64; 3],
    depth: usize,
    out: &mut Vec<[f64; 3]>,
) -> Result<(), ImplicitArcError> {
    let t_mid = 0.5 * (t0 + t1);
    let mid = ctx.chart.eval1(
        ctx.dag,
        ctx.surfaces.0,
        ctx.surfaces.1,
        t_mid,
        ctx.newton_tol,
    )?;
    let chord_mid = scale(add(p0, p1), 0.5);
    let sag = norm(sub(mid.point, chord_mid));
    if sag > ctx.max_chord_err && depth < 6 {
        subdivide_chart_polyline(ctx, t0, t_mid, p0, mid.point, depth + 1, out)?;
        subdivide_chart_polyline(ctx, t_mid, t1, mid.point, p1, depth + 1, out)?;
    } else {
        out.push(p1);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Procedural monotone arc marcher over SurfaceDag (open & native closed loops)
// ---------------------------------------------------------------------------

/// Configuration for [`march_procedural_arc`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProceduralMarchConfig {
    /// Target spatial step length per chart segment.
    pub step_length: f64,
    /// Maximum number of chart segments to march before stopping.
    pub max_steps: usize,
    /// Spatial Newton convergence tolerance `||S_0 - S_1|| <= tol`.
    pub newton_tol: f64,
    /// Optional domain box on the left surface (march stops at boundary exit).
    pub left_domain: Option<DomainBox>,
    /// Optional domain box on the right surface (march stops at boundary exit).
    pub right_domain: Option<DomainBox>,
}

/// Marches a regular intersection branch directly over two procedural surfaces
/// `(left, right)` in [`SurfaceDag`], dynamically switching [`MonotoneAxis`] as
/// conditioning changes and natively detecting closed loops (`EndpointUses::ClosedLoop`).
pub fn march_procedural_arc(
    id: ArcId,
    dag: &SurfaceDag,
    left: SurfaceId,
    right: SurfaceId,
    seed_q: [f64; 4],
    direction_sign: f64,
    cfg: &ProceduralMarchConfig,
) -> Result<ImplicitArc, ImplicitArcError> {
    let j0 = dag.eval_jet1(left, [seed_q[0], seed_q[1]])?;
    let j1 = dag.eval_jet1(right, [seed_q[2], seed_q[3]])?;
    let (_, init_axis) = select_monotone_axis(j0.du, j0.dv, j1.du, j1.dv)
        .ok_or(ImplicitArcError::SingularJacobian)?;

    let mut cur = solve_monotone_point_dag(dag, left, right, init_axis, seed_q, cfg.newton_tol)?;
    let start_point = cur.point;
    let mut prev_tan = if norm(cur.tangent) > 1.0e-15 {
        let s = if direction_sign >= 0.0 { 1.0 } else { -1.0 };
        scale(cur.tangent, s / norm(cur.tangent))
    } else {
        return Err(ImplicitArcError::SingularJacobian);
    };

    let mut charts = Vec::new();
    let mut closed = false;

    for step in 0..cfg.max_steps {
        let lj = dag.eval_jet1(left, [cur.q[0], cur.q[1]])?;
        let rj = dag.eval_jet1(right, [cur.q[2], cur.q[3]])?;
        let (_, axis) = select_monotone_axis(lj.du, lj.dv, rj.du, rj.dv)
            .ok_or(ImplicitArcError::SingularJacobian)?;

        // Recompute derivative along the chosen monotone axis at cur.q.
        let cur_on_axis = solve_monotone_point_dag(dag, left, right, axis, cur.q, cfg.newton_tol)?;
        let tan_speed = norm(cur_on_axis.tangent);
        if !(tan_speed > 1.0e-15 && tan_speed.is_finite()) {
            return Err(ImplicitArcError::SingularJacobian);
        }
        // Orient step along `axis` to continue consistently with `prev_tan`.
        let orient = if dot(cur_on_axis.tangent, prev_tan) >= 0.0 {
            1.0
        } else {
            -1.0
        };
        let mut dt = orient * cfg.step_length / tan_speed;

        // Clamp step if approaching a finite left/right domain boundary,
        // recording the exact `(MonotoneAxis, boundary_value)` so Newton lands
        // strictly on the boundary edge (zero UV exit gap).
        let mut hit_boundary: Option<(MonotoneAxis, f64)> = None;
        let clamp_to_box = |dt_val: &mut f64,
                            q_cur: [f64; 4],
                            dq: [f64; 4],
                            dom: DomainBox,
                            offset: usize|
         -> Option<(MonotoneAxis, f64)> {
            let mut hit = None;
            for local in 0..2 {
                let comp = offset + local;
                let lo = if local == 0 { dom.u[0] } else { dom.v[0] };
                let hi = if local == 0 { dom.u[1] } else { dom.v[1] };
                let next_val = q_cur[comp] + (*dt_val) * dq[comp];
                if next_val < lo && dq[comp].abs() > 1.0e-15 {
                    *dt_val = (lo - q_cur[comp]) / dq[comp];
                    hit = Some((MonotoneAxis::ALL[comp], lo));
                } else if next_val > hi && dq[comp].abs() > 1.0e-15 {
                    *dt_val = (hi - q_cur[comp]) / dq[comp];
                    hit = Some((MonotoneAxis::ALL[comp], hi));
                }
            }
            hit
        };
        if let Some(ld) = cfg.left_domain {
            if let Some(h) = clamp_to_box(&mut dt, cur_on_axis.q, cur_on_axis.deriv_q, ld, 0) {
                hit_boundary = Some(h);
            }
        }
        if let Some(rd) = cfg.right_domain {
            if let Some(h) = clamp_to_box(&mut dt, cur_on_axis.q, cur_on_axis.deriv_q, rd, 2) {
                hit_boundary = Some(h);
            }
        }

        // Check if we can close back onto the start point (native ClosedLoop).
        if step >= 3 {
            let to_start = sub(start_point, cur_on_axis.point);
            let dist_start = norm(to_start);
            if dist_start <= 1.25 * cfg.step_length && dot(to_start, prev_tan) > 0.0 {
                let target_dt = orient * dist_start / tan_speed;
                let mut q_close = [0.0; 4];
                for k in 0..4 {
                    q_close[k] = cur_on_axis.q[k] + target_dt * cur_on_axis.deriv_q[k];
                }
                if let Ok(close_eval) =
                    solve_monotone_point_dag(dag, left, right, axis, q_close, cfg.newton_tol)
                {
                    if norm(sub(close_eval.point, start_point)) <= cfg.step_length * 0.25 {
                        let idx = axis.index();
                        let mut root_box = [[0.0; 2]; 4];
                        for k in 0..4 {
                            let lo = cur_on_axis.q[k].min(close_eval.q[k]);
                            let hi = cur_on_axis.q[k].max(close_eval.q[k]);
                            root_box[k] = [lo - 1.0e-6, hi + 1.0e-6];
                        }
                        charts.push(ImplicitChart {
                            free_axis: axis,
                            domain: [cur_on_axis.q[idx], close_eval.q[idx]],
                            start_q: cur_on_axis.q,
                            end_q: close_eval.q,
                            start_deriv: cur_on_axis.deriv_q,
                            end_deriv: close_eval.deriv_q,
                            root_box,
                            max_residual: cur_on_axis.residual.max(close_eval.residual),
                            grade: P2Grade::FloatDecided,
                        });
                        closed = true;
                        break;
                    }
                }
            }
        }

        if dt.abs() <= 1.0e-12 {
            break;
        }

        // Attempt step with adaptive halving if Newton fails. When exiting a
        // domain boundary, hold the hit boundary coordinate fixed so the arc
        // terminates strictly on the domain edge (`0.0` UV gap).
        let mut accepted = None;
        let mut step_dt = dt;
        for _ in 0..5 {
            let mut q_pred = [0.0; 4];
            for k in 0..4 {
                q_pred[k] = cur_on_axis.q[k] + step_dt * cur_on_axis.deriv_q[k];
            }
            if let Some((b_axis, b_val)) = hit_boundary {
                q_pred[b_axis.index()] = b_val;
                if let Ok(boundary_eval) =
                    solve_monotone_point_dag(dag, left, right, b_axis, q_pred, cfg.newton_tol)
                {
                    let on_chart_axis = solve_monotone_point_dag(
                        dag,
                        left,
                        right,
                        axis,
                        boundary_eval.q,
                        cfg.newton_tol,
                    )
                    .unwrap_or(boundary_eval);
                    accepted = Some(on_chart_axis);
                    break;
                }
            } else if let Ok(next_eval) =
                solve_monotone_point_dag(dag, left, right, axis, q_pred, cfg.newton_tol)
            {
                accepted = Some(next_eval);
                break;
            }
            step_dt *= 0.5;
            hit_boundary = None;
        }
        let Some(next_eval) = accepted else {
            return Err(ImplicitArcError::NewtonNonConvergent {
                residual: f64::INFINITY,
            });
        };

        let idx = axis.index();
        let mut root_box = [[0.0; 2]; 4];
        for k in 0..4 {
            let lo = cur_on_axis.q[k].min(next_eval.q[k]);
            let hi = cur_on_axis.q[k].max(next_eval.q[k]);
            let pad = 0.05 * (hi - lo) + 1.0e-9;
            root_box[k] = [lo - pad, hi + pad];
        }
        charts.push(ImplicitChart {
            free_axis: axis,
            domain: [cur_on_axis.q[idx], next_eval.q[idx]],
            start_q: cur_on_axis.q,
            end_q: next_eval.q,
            start_deriv: cur_on_axis.deriv_q,
            end_deriv: next_eval.deriv_q,
            root_box,
            max_residual: cur_on_axis.residual.max(next_eval.residual),
            grade: P2Grade::FloatDecided,
        });

        let step_dir = sub(next_eval.point, cur_on_axis.point);
        if norm(step_dir) > 1.0e-15 {
            prev_tan = scale(step_dir, 1.0 / norm(step_dir));
        }
        cur = next_eval;
        if hit_boundary.is_some() {
            break;
        }
    }

    let endpoints = if closed {
        EndpointUses::ClosedLoop
    } else {
        EndpointUses::Open {
            start_vertex: None,
            end_vertex: None,
        }
    };
    ImplicitArc::from_charts(id, (left, right), endpoints, charts, dag)
}

// ---------------------------------------------------------------------------
// Shadow comparison report (C1 migration aid for trace_reconcile retirement)
// ---------------------------------------------------------------------------

/// Shadow-comparison telemetry comparing a legacy discrete polyline against an
/// authoritative [`ImplicitArc`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowComparison {
    /// Maximum spatial discrepancy `||S_left(uv_left) - S_right(uv_right)||` on
    /// the authoritative [`ImplicitArc`] (structural E1 agreement).
    pub max_structural_gap: f64,
    /// Maximum spatial deviation of a linear UV chord midpoint from the true
    /// procedural curve midpoint.
    pub max_linear_chord_sag: f64,
}

/// Shadow-compares straight UV chords against authoritative [`ImplicitArc`]
/// structural midpoints across every chart in `arc`.
pub fn shadow_compare_arc_midpoints(
    arc: &ImplicitArc,
    dag: &SurfaceDag,
    newton_tol: f64,
) -> Result<ShadowComparison, ImplicitArcError> {
    let mut max_gap = 0.0_f64;
    let mut max_sag = 0.0_f64;
    for chart in &arc.charts {
        let t_mid = 0.5 * (chart.domain[0] + chart.domain[1]);
        let ev = chart.eval1(dag, arc.surfaces.0, arc.surfaces.1, t_mid, newton_tol)?;
        let p_left = dag.eval_jet1(arc.surfaces.0, [ev.q[0], ev.q[1]])?.p;
        let p_right = dag.eval_jet1(arc.surfaces.1, [ev.q[2], ev.q[3]])?.p;
        max_gap = max_gap.max(norm(sub(p_left, p_right)));

        let uv_lin = [
            0.5 * (chart.start_q[0] + chart.end_q[0]),
            0.5 * (chart.start_q[1] + chart.end_q[1]),
        ];
        let p_lin = dag.eval_jet1(arc.surfaces.0, uv_lin)?.p;
        max_sag = max_sag.max(norm(sub(ev.point, p_lin)));
    }
    Ok(ShadowComparison {
        max_structural_gap: max_gap,
        max_linear_chord_sag: max_sag,
    })
}

// ---------------------------------------------------------------------------
// Unit & Structural Agreement Tests (C1)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    trait TestExpect<T> {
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
    use super::*;
    use crate::boolean::proc_geom::AnalyticSurface;

    #[test]
    fn cylinder_sphere_intersection_native_closed_loop_and_zero_e1_disagreement() {
        let mut dag = SurfaceDag::new();
        // Vertical cylinder R = 3 centered at (1, 0, 0) intersecting sphere R = 5 at origin
        // (Viviani-like nonplanar spatial quartic loop!).
        let cyl = dag.add_analytic(AnalyticSurface::Cylinder {
            origin: [1.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            u_axis: [1.0, 0.0, 0.0],
            v_axis: [0.0, 1.0, 0.0],
            radius: 3.0,
            outward_radial: true,
        });
        let sph = dag.add_analytic(AnalyticSurface::Sphere {
            center: [0.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            u_axis: [1.0, 0.0, 0.0],
            v_axis: [0.0, 1.0, 0.0],
            radius: 5.0,
            outward_radial: true,
        });
        // Seed on upper branch at cylinder u0 = 0 => (4, 0, 3) => sphere u1 = 0, v1 = atan2(3, 4).
        let seed_q = [0.0, 3.0, 0.0, 3.0_f64.atan2(4.0)];
        let cfg = ProceduralMarchConfig {
            step_length: 0.6,
            max_steps: 64,
            newton_tol: 1.0e-12,
            left_domain: None,
            right_domain: None,
        };
        let arc = march_procedural_arc(ArcId(1), &dag, cyl, sph, seed_q, 1.0, &cfg)
            .must("march closed loop");
        assert!(arc.is_closed_loop(), "expected native ClosedLoop");

        // Structural E1 check: left and right pcurves agree to <= 1e-11 everywhere!
        let shadow = shadow_compare_arc_midpoints(&arc, &dag, 1.0e-12).must("shadow"); // H-3: unit test tol
        assert!(
            shadow.max_structural_gap < 1.0e-11,
            "E1 gap = {}",
            shadow.max_structural_gap
        );

        // Verify Tier-3 derived polyline stays within chord tolerance on sphere R=5.
        let poly = arc.sample_polyline(&dag, 0.01, 1.0e-12).must("polyline"); // H-3: unit test tol
        assert!(poly.len() > arc.charts.len());
        for p in &poly {
            assert!((norm(*p) - 5.0).abs() < 1.0e-9);
        }

        // Plane x = 3 intersecting Sphere R = 5 -> circle y² + z² = 16 where ALL
        // four coordinates [u0, v0, u1, v1] reverse twice around the loop,
        // forcing >= 4 smooth MonotoneAxis switches!
        let pl_x = dag.add_analytic(AnalyticSurface::Plane {
            origin: [3.0, 0.0, 0.0],
            normal: [1.0, 0.0, 0.0],
            u_axis: [0.0, 1.0, 0.0],
            v_axis: [0.0, 0.0, 1.0],
        });
        let seed_circle = [4.0, 0.0, 4.0_f64.atan2(3.0), 0.0];
        let circle_cfg = ProceduralMarchConfig {
            step_length: 1.0,
            max_steps: 48,
            newton_tol: 1.0e-12,
            left_domain: None,
            right_domain: None,
        };
        let circle =
            march_procedural_arc(ArcId(10), &dag, pl_x, sph, seed_circle, 1.0, &circle_cfg)
                .must("march axis-switching loop");
        assert!(circle.is_closed_loop());
        assert!(
            circle.axis_switches >= 4,
            "expected >= 4 MonotoneAxis switches around x=3 circle, got {}",
            circle.axis_switches
        );
    }

    #[test]
    fn implicit_eval2_free_second_derivative_matches_finite_differences() {
        let mut dag = SurfaceDag::new();
        let cyl = dag.add_analytic(AnalyticSurface::Cylinder {
            origin: [1.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            u_axis: [1.0, 0.0, 0.0],
            v_axis: [0.0, 1.0, 0.0],
            radius: 3.0,
            outward_radial: true,
        });
        let sph = dag.add_analytic(AnalyticSurface::Sphere {
            center: [0.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            u_axis: [1.0, 0.0, 0.0],
            v_axis: [0.0, 1.0, 0.0],
            radius: 5.0,
            outward_radial: true,
        });
        let q0 = [0.4, 3.2, 0.3, 0.7];
        let ev2 =
            eval_monotone_jet2_dag(&dag, cyl, sph, MonotoneAxis::U0, q0, 1.0e-13).must("eval2"); // H-3: unit test tol
        let h = 1.0e-5_f64;
        let mut qp = ev2.eval1.q;
        let mut qm = ev2.eval1.q;
        qp[0] += h;
        qm[0] -= h;
        let ep = solve_monotone_point_dag(&dag, cyl, sph, MonotoneAxis::U0, qp, 1.0e-13).must("ep"); // H-3: unit test tol
        let em = solve_monotone_point_dag(&dag, cyl, sph, MonotoneAxis::U0, qm, 1.0e-13).must("em"); // H-3: unit test tol
        for k in 0..4 {
            let fd = (ep.deriv_q[k] - em.deriv_q[k]) / (2.0 * h);
            assert!(
                (ev2.deriv2_q[k] - fd).abs() < 1.0e-7,
                "k={k}: exact={} fd={}",
                ev2.deriv2_q[k],
                fd
            );
        }
        let fd_acc = scale(sub(ep.tangent, em.tangent), 0.5 / h);
        assert!(norm(sub(ev2.accel, fd_acc)) < 1.0e-6);
    }

    #[test]
    fn domain_containment_validation_detects_exit() {
        let mut dag = SurfaceDag::new();
        let pl = dag.add_analytic(AnalyticSurface::Plane {
            origin: [0.0, 0.0, 2.0],
            normal: [0.0, 0.0, 1.0],
            u_axis: [1.0, 0.0, 0.0],
            v_axis: [0.0, 1.0, 0.0],
        });
        let cyl = dag.add_analytic(AnalyticSurface::Cylinder {
            origin: [0.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            u_axis: [1.0, 0.0, 0.0],
            v_axis: [0.0, 1.0, 0.0],
            radius: 3.0,
            outward_radial: true,
        });
        let dom_pl = DomainBox::new([-4.0, 4.0], [-4.0, 4.0]).must("dom");
        let dom_cyl = DomainBox::new([0.0, 1.5], [0.0, 5.0]).must("dom");
        let cfg = ProceduralMarchConfig {
            step_length: 0.5,
            max_steps: 20,
            newton_tol: 1.0e-12,
            left_domain: Some(dom_pl),
            right_domain: Some(dom_cyl),
        };
        let arc = march_procedural_arc(ArcId(2), &dag, pl, cyl, [3.0, 0.0, 0.0, 2.0], 1.0, &cfg)
            .must("march open");
        assert!(!arc.is_closed_loop());
        assert!(arc
            .validate_containment(&dag, dom_pl, dom_cyl, 1.0e-6, 1.0e-12)
            .is_ok());

        // Tighter domain must cleanly trigger DomainContainmentViolation.
        let tight_cyl = DomainBox::new([0.0, 0.5], [0.0, 5.0]).must("tight");
        assert!(matches!(
            arc.validate_containment(&dag, dom_pl, tight_cyl, 1.0e-6, 1.0e-12),
            Err(ImplicitArcError::DomainContainmentViolation { side: 1, .. })
        ));
    }
}
