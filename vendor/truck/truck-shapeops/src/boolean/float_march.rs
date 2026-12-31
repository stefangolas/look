#![deny(clippy::unwrap_used)]

//! G-2B: the exact intersection marcher.
//!
//! G-2's float cover seeds each arc from the upstream mesh SSI. Where the two
//! triangle meshes fail to cross cleanly the SSI polyline simply stops, so the
//! face arrangement is left with dangling ends. This module walks the exact
//! intersection away from such an end:
//!
//! * the tangent is `t = n0 × n1` (normalized, oriented to continue the arc);
//! * a predictor step of `h` model units is corrected by Newton on the 4×4
//!   system `S0(u, v) - S1(s, t) = 0` plus the plane constraint
//!   `(midpoint - P_pred)·t = 0` (the same formulation as truck-geometry's
//!   private `decorators::intersection_curve::double_projection`, via the
//!   public [`truck_base::newton::solve`]);
//! * `h` halves on a Newton failure or a turn above [`TURN_MAX`], grows on an
//!   easy step, and is bounded by [`H_MIN`] and [`H_MAX`].
//!
//! Every marched point carries its Newton residual (model units); a marched
//! arc is `FloatDecided` with `eta = max residual`. The mesh only seeds.

use super::geomap::{dist3, point_segment_distance};
use truck_base::cgmath64::{EuclideanSpace, InnerSpace, Matrix4, Point3, Vector3, Vector4};
use truck_base::newton::{self, CalcOutput};
use truck_geometry::prelude::{ParametricSurface, ParametricSurface3D};

/// The initial predictor step, in model units.
pub const H_INIT: f64 = 0.05;
/// The predictor-step floor: below this a failed Newton stops `StepFloor`.
pub const H_MIN: f64 = 1.0e-6;
/// The legacy fixed predictor-step cap (also the lower bound of adaptive `h_max`).
pub const H_MAX: f64 = 0.5;
/// Upper cap on adaptive predictor step length (model units).
pub const ADAPTIVE_H_MAX_CAP: f64 = 50.0;
/// Maximum fraction of a surface's UV span crossed in a single adaptive step
/// (matches OCCT `IntWalk_PWalking` `MaxStep = 0.05`).
pub const MAX_UV_STEP: f64 = 0.05;
/// Default chordal sagitta bound (model units, 10 um — 10x tighter than
/// `tau_in = 0.1 mm`) controlling adaptive step refinement (OCCT `Fleche`).
pub const DEFAULT_SAG_TOL: f64 = 1.0e-2;
/// The largest turn angle (radians) accepted on one step before halving.
pub const TURN_MAX: f64 = 0.5;
/// Minimum spatial tangent speed along a cofactor branch.
const COFACTOR_V3_MAG_MIN: f64 = 1.0e-30; // H-3: non-degenerate 3D cofactor speed floor

/// Step-size control for [`march_intersection_with`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarchStepConfig {
    /// Initial step size (model units).
    pub h_init: f64,
    /// Maximum step size (model units).
    pub h_max: f64,
    /// Optional chordal sagitta + chart-linearity bound (model units).
    /// `None` uses the legacy fixed-cap stepping (`H_MAX = 0.5`).
    pub sag_tol: Option<f64>,
    /// Parametric `(u_span, v_span)` of the primary surface.
    pub left_uv_span: [f64; 2],
    /// Parametric `(u_span, v_span)` of the partner surface.
    pub right_uv_span: [f64; 2],
    /// The march starts where the curve crosses a face's boundary. Such a
    /// curve leaves the face there, so it closes only by coming back to its
    /// start after going away from it, never by staying near it.
    pub start_on_boundary: bool,
}

impl MarchStepConfig {
    /// Legacy fixed-step configuration (`H_INIT = 0.05`, `H_MAX = 0.5`, no sagitta cap).
    pub const fn legacy() -> Self {
        Self {
            h_init: H_INIT,
            h_max: H_MAX,
            sag_tol: None,
            left_uv_span: [1.0, 1.0],
            right_uv_span: [1.0, 1.0],
            start_on_boundary: false,
        }
    }

    /// OCCT-equivalent domain-relative cap (`0.05` of smaller face diagonal and
    /// `0.05` of each surface UV span) paired with a chordal sagitta bound
    /// (`DEFAULT_SAG_TOL = 0.01 mm`).
    pub fn adaptive(
        left_diag: f64,
        right_diag: f64,
        left_uv_span: [f64; 2],
        right_uv_span: [f64; 2],
    ) -> Self {
        let pair_diag = if left_diag.is_finite() && right_diag.is_finite() {
            left_diag.min(right_diag)
        } else {
            0.0
        };
        // Scale chordal sagitta proportionally below `0.08` so micro-scale features
        // refine proportionally while macro panels avoid R6 gaps.
        let sag_tol = if pair_diag > 0.0 {
            (1.0e-4 * pair_diag).min(0.08) // H-3: dimensionless chord ratio with macro cap
        } else {
            DEFAULT_SAG_TOL
        };
        let h_max = if pair_diag > 0.0 {
            MAX_UV_STEP * pair_diag
        } else {
            H_MAX
        };
        let h_init = if pair_diag > 0.0 {
            (0.01 * pair_diag).min(h_max)
        } else {
            H_INIT
        };
        Self {
            h_init,
            h_max,
            sag_tol: Some(sag_tol),
            left_uv_span: [
                left_uv_span[0].abs().max(1.0e-12), // H-3: non-zero UV span floor
                left_uv_span[1].abs().max(1.0e-12), // H-3: non-zero UV span floor
            ],
            right_uv_span: [
                right_uv_span[0].abs().max(1.0e-12), // H-3: non-zero UV span floor
                right_uv_span[1].abs().max(1.0e-12), // H-3: non-zero UV span floor
            ],
            start_on_boundary: false,
        }
    }

    /// Scale-aware predictor step floor corresponding to this step configuration.
    pub fn h_min(&self) -> f64 {
        if let Some(sag) = self.sag_tol {
            if sag.is_finite() && sag > 0.0 {
                // Preserve the feature-proportional span floor so macro-scale sagitta
                // capping never lowers `h_min` into tangent-pinch micro-steps.
                let span_floor = 2.0e-7 * self.h_max.abs(); // H-3: dimensionless span floor
                return (1.0e-4 * sag) // H-3: dimensionless scale ratio
                    .max(span_floor)
                    .min(self.h_init.abs().max(self.h_max.abs()))
                    .max(f64::MIN_POSITIVE);
            }
        }
        H_MIN
    }
}
/// The `|n0 × n1|` bound below which the contact is tangential (`Singular`).
pub const SINGULAR_SIN: f64 = 1.0e-6;
/// The Newton trials of one corrector call.
pub const NEWTON_TRIALS: usize = 20;
/// The Newton trials of one Theorem 4.6 conditioned 3×3 monotone corrector call.
pub const MONOTONE_NEWTON_TRIALS: usize = NEWTON_TRIALS;
/// The largest number of accepted steps of one march. With the step capped
/// at [`H_MAX`] this bounds a march's length at `MAX_STEPS * H_MAX`; 2000
/// (1 m) stopped real arcs on vehicle-scale bodies (the hypercar underfloor
/// prism's 4 m plane-plane lines), so the budget is 10 m of arc. A march
/// still ends on its trim domains, a met arc or a closed loop long before.
pub const MAX_STEPS: usize = 20_000;
/// The bisection count used to clip a step at a domain boundary.
const BOUNDARY_BISECTIONS: usize = 48;

/// Why one march stopped. Every end of a march is typed; a residual is never
/// silently dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MarchStop {
    /// The march crossed the primary face's own trim boundary; the last point
    /// is clipped to the boundary by bisection on the step.
    LeftDomain,
    /// The march left the partner face's domain; the arc continues on the
    /// neighbouring pair (G-2's cross-pair chaining handles that).
    PartnerDomain,
    /// The march came within `tau_in` of another arc's point on this face.
    MetArc,
    /// The march returned to its own start point: a closed loop.
    ClosedLoop,
    /// `|n0 × n1|` fell below [`SINGULAR_SIN`]: tangential contact (G-5).
    Singular,
    /// Newton failed after the step had halved down to [`H_MIN`].
    StepFloor,
    /// The march reached [`MAX_STEPS`] without a stop condition.
    MaxSteps,
    /// The given start was farther than `tau_in` from the intersection; it is
    /// refused, never snapped.
    OffIntersection,
}

impl MarchStop {
    /// The stable machine slug.
    pub const fn label(self) -> &'static str {
        match self {
            MarchStop::LeftDomain => "left_domain",
            MarchStop::PartnerDomain => "partner_domain",
            MarchStop::MetArc => "met_arc",
            MarchStop::ClosedLoop => "closed_loop",
            MarchStop::Singular => "singular",
            MarchStop::StepFloor => "step_floor",
            MarchStop::MaxSteps => "max_steps",
            MarchStop::OffIntersection => "off_intersection",
        }
    }
}

/// One accepted marched point, with its parameter values on both surfaces and
/// its Newton residual in model units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarchPoint {
    /// The parameter on the primary (first) surface.
    pub uv0: [f64; 2],
    /// The parameter on the partner (second) surface.
    pub uv1: [f64; 2],
    /// The Newton residual at the point (model units).
    pub residual: f64,
}

/// The outcome of one march. `eta` is the largest residual of any point and
/// `length` is the consumed model-space arc length.
#[derive(Clone, Debug, PartialEq)]
pub struct MarchOutcome {
    /// The accepted points, beginning with the corrected start.
    pub points: Vec<MarchPoint>,
    /// Why the march stopped.
    pub stop: MarchStop,
    /// The largest Newton residual over the marched points.
    pub eta: f64,
    /// The marched model-space length.
    pub length: f64,
    /// The number of accepted steps.
    pub steps: usize,
}

impl MarchOutcome {
    fn refused(stop: MarchStop, eta: f64) -> Self {
        Self {
            points: Vec::new(),
            stop,
            eta,
            length: 0.0,
            steps: 0,
        }
    }
}

/// Coordinate fixed during Theorem 4.6 conditioned monotone continuation
/// (and the independent chart coordinate of an [`ArcChart`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MonotoneAxis {
    /// Primary surface `u` parameter (`q[0]`).
    U0,
    /// Primary surface `v` parameter (`q[1]`).
    V0,
    /// Partner surface `u` parameter (`q[2]`).
    U1,
    /// Partner surface `v` parameter (`q[3]`).
    V1,
}

impl MonotoneAxis {
    /// All four coordinate axes in canonical `[u0, v0, u1, v1]` order.
    pub const ALL: [Self; 4] = [Self::U0, Self::V0, Self::U1, Self::V1];

    /// Index into `[u0, v0, u1, v1]`.
    pub const fn index(self) -> usize {
        match self {
            Self::U0 => 0,
            Self::V0 => 1,
            Self::U1 => 2,
            Self::V1 => 3,
        }
    }

    /// Indices of the three constrained coordinates `y` solved by the 3×3
    /// Newton system `F_y * dy = -F`.
    pub const fn constrained_indices(self) -> [usize; 3] {
        match self {
            Self::U0 => [1, 2, 3],
            Self::V0 => [0, 2, 3],
            Self::U1 => [0, 1, 3],
            Self::V1 => [0, 1, 2],
        }
    }

    /// Stable machine label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::U0 => "u0",
            Self::V0 => "v0",
            Self::U1 => "u1",
            Self::V1 => "v1",
        }
    }
}

/// Result of one Theorem 4.6 conditioned 3×3 monotone coordinate Newton solve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MonotoneStepResult {
    /// Converged 4-D parameters `[u0, v0, u1, v1]` with `q[free_axis]` fixed.
    pub q: [f64; 4],
    /// Final model-space gap `||S0(u0, v0) - S1(u1, v1)||`.
    pub residual: f64,
    /// Exact implicit derivative `dq/dt` along `free_axis` (`deriv_4d[free_axis] == 1.0`),
    /// computed as `y' = -F_y^{-1} F_t` from the converged 3×3 factorization.
    pub deriv_4d: [f64; 4],
    /// Number of 3×3 Newton linear solves performed.
    pub iterations: usize,
}

/// One monotone implicit-function chart along a marched intersection branch
/// (M8 foundation for procedural `ImplicitArc` evaluation).
///
/// On `domain = [t_start, t_end]`, the intersection satisfies `F(q(t)) = 0`
/// with `q(t)[free_axis] = t` and non-singular complementary 3×3 Jacobian
/// `F_y`. Both UV pcurves `(q[0], q[1])`, `(q[2], q[3])` and the 3-D point
/// `S0(q[0], q[1])` are structural projections of the same implicit solution.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArcChart {
    /// Coordinate held fixed as the independent chart parameter `t`.
    pub free_axis: MonotoneAxis,
    /// Ordered parameter interval `[t_start, t_end]` along `free_axis`.
    pub domain: [f64; 2],
    /// Unwrapped 4-D parameters `[u0, v0, u1, v1]` at `t_start`.
    pub start_q: [f64; 4],
    /// Unwrapped 4-D parameters `[u0, v0, u1, v1]` at `t_end`.
    pub end_q: [f64; 4],
    /// Implicit derivative `dq/dt` at `t_start` (`start_deriv[free_axis] == 1.0`).
    pub start_deriv: [f64; 4],
    /// Implicit derivative `dq/dt` at `t_end` (`end_deriv[free_axis] == 1.0`).
    pub end_deriv: [f64; 4],
    /// Largest observed residual on the segment endpoints.
    pub max_residual: f64,
}

impl ArcChart {
    /// Evaluates the procedural implicit chart at `t` inside `self.domain`,
    /// predicting with cubic Hermite interpolation from `(start_q, start_deriv,
    /// end_q, end_deriv)` and refining via the conditioned 3×3 Newton corrector.
    pub fn eval_at<S0, S1>(
        &self,
        left: &S0,
        right: &S1,
        t: f64,
        tau_in: f64,
    ) -> Option<MonotoneStepResult>
    where
        S0: ParametricSurface3D,
        S1: ParametricSurface3D,
    {
        let dt = self.domain[1] - self.domain[0];
        const MIN_CHART_SPAN: f64 = 1.0e-15; // H-3: minimum parameter span for chart eval
        if dt.abs().is_nan() || dt.abs() <= MIN_CHART_SPAN || !t.is_finite() {
            return None;
        }
        let s = (t - self.domain[0]) / dt;
        if !s.is_finite() || !(-1.0e-6..=1.0 + 1.0e-6).contains(&s) {
            return None;
        }
        let s2 = s * s;
        let s3 = s2 * s;
        let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
        let h10 = s3 - 2.0 * s2 + s;
        let h01 = -2.0 * s3 + 3.0 * s2;
        let h11 = s3 - s2;
        let mut q_pred = [0.0_f64; 4];
        for (dst, (((&sq, &sd), &eq), &ed)) in q_pred.iter_mut().zip(
            self.start_q
                .iter()
                .zip(&self.start_deriv)
                .zip(&self.end_q)
                .zip(&self.end_deriv),
        ) {
            *dst = h00 * sq + h10 * dt * sd + h01 * eq + h11 * dt * ed;
        }
        if let Some(slot) = q_pred.get_mut(self.free_axis.index()) {
            *slot = t;
        }
        monotone_3x3_corrector_and_deriv(left, right, self.free_axis, q_pred, tau_in)
    }
}

/// Column-equilibrated 3×3 LU factorization with partial pivoting, reused for
/// both Newton correction (`F_y dy = -F`) and exact implicit derivatives
/// (`F_y y' = -F_t`).
#[derive(Clone, Copy, Debug)]
struct Factor3x3 {
    lu: [[f64; 3]; 3],
    perm: [usize; 3],
    col_scale: [f64; 3],
}

impl Factor3x3 {
    fn factor(cols: [Vector3; 3]) -> Option<Self> {
        let col_scale = [
            cols[0].magnitude(),
            cols[1].magnitude(),
            cols[2].magnitude(),
        ];
        if !col_scale.iter().all(|s| s.is_finite() && *s > 1.0e-30) {
            return None;
        }
        let mut a = [
            [
                cols[0].x / col_scale[0],
                cols[1].x / col_scale[1],
                cols[2].x / col_scale[2],
            ],
            [
                cols[0].y / col_scale[0],
                cols[1].y / col_scale[1],
                cols[2].y / col_scale[2],
            ],
            [
                cols[0].z / col_scale[0],
                cols[1].z / col_scale[1],
                cols[2].z / col_scale[2],
            ],
        ];
        let mut perm = [0usize, 1, 2];
        for k in 0..3 {
            let mut piv_row = k;
            let mut piv_val = a.get(k).and_then(|row| row.get(k))?.abs();
            for (r, row) in a.iter().enumerate().skip(k + 1) {
                let v = row.get(k)?.abs();
                if v > piv_val {
                    piv_val = v;
                    piv_row = r;
                }
            }
            if !piv_val.is_finite() || piv_val <= 1.0e-14 {
                return None;
            }
            if piv_row != k {
                a.swap(k, piv_row);
                perm.swap(k, piv_row);
            }
            let (pivot_row, lower_rows) = a.get_mut(k..).and_then(|s| s.split_first_mut())?;
            let diag = *pivot_row.get(k)?;
            let pivot_tail = pivot_row.get(k + 1..)?;
            for row_i in lower_rows {
                let col_k = row_i.get_mut(k)?;
                *col_k /= diag;
                let lik = *col_k;
                if let Some(row_tail) = row_i.get_mut(k + 1..) {
                    for (aij, &akj) in row_tail.iter_mut().zip(pivot_tail.iter()) {
                        *aij -= lik * akj;
                    }
                }
            }
        }
        Some(Self {
            lu: a,
            perm,
            col_scale,
        })
    }

    fn solve(&self, rhs: Vector3) -> Option<[f64; 3]> {
        let b = [rhs.x, rhs.y, rhs.z];
        let y0 = *b.get(self.perm[0])?;
        let y1 = *b.get(self.perm[1])? - self.lu[1][0] * y0;
        let y2 = *b.get(self.perm[2])? - self.lu[2][0] * y0 - self.lu[2][1] * y1;
        let x2 = y2 / self.lu[2][2];
        let x1 = (y1 - self.lu[1][2] * x2) / self.lu[1][1];
        let x0 = (y0 - self.lu[0][1] * x1 - self.lu[0][2] * x2) / self.lu[0][0];
        let out = [
            x0 / self.col_scale[0],
            x1 / self.col_scale[1],
            x2 / self.col_scale[2],
        ];
        if out.iter().all(|v| v.is_finite()) {
            Some(out)
        } else {
            None
        }
    }
}

/// Determinant of a 3×3 matrix with columns `[a, b, c]`.
#[inline]
fn det3(a: Vector3, b: Vector3, c: Vector3) -> f64 {
    a.dot(b.cross(c))
}

/// Evaluates surface position and first partial derivatives `(S, S_u, S_v)`
/// without slice indexing.
#[inline]
fn surface_pt_ders1<S: ParametricSurface3D>(
    surface: &S,
    u: f64,
    v: f64,
) -> (Vector3, Vector3, Vector3) {
    let ders = surface.ders(1, u, v);
    let mut rows = ders.slice_iter();
    if let (Some(&[pt, sv, ..]), Some(&[su, ..])) = (rows.next(), rows.next()) {
        (pt, su, sv)
    } else {
        (
            surface.subs(u, v).to_vec(),
            surface.uder(u, v),
            surface.vder(u, v),
        )
    }
}

/// Computes the exact Theorem 4.6 4-D parameter-space nullspace tangent `T` of
/// the 3×4 SSI Jacobian `J = [S0_u, S0_v, -S1_u, -S1_v]` via its four signed
/// 3×3 cofactor determinants `T_i = (-1)^{i+1} det(J_{\hat{i}})`, together with
/// the best-conditioned [`MonotoneAxis`] maximizing the scale-invariant
/// normalized 3×3 column volume `|T_i| * ||J_i||`.
///
/// Satisfies `J * T = 0` identically and induces the exact 3-D model-space
/// tangent `T_0 S0_u + T_1 S0_v = (S0_u × S0_v) × (S1_u × S1_v)`.
pub fn cofactor_tangent_4d(
    su0: Vector3,
    sv0: Vector3,
    su1: Vector3,
    sv1: Vector3,
) -> Option<([f64; 4], MonotoneAxis)> {
    let cols = [su0, sv0, -su1, -sv1];
    let t = [
        -det3(cols[1], cols[2], cols[3]),
        det3(cols[0], cols[2], cols[3]),
        -det3(cols[0], cols[1], cols[3]),
        det3(cols[0], cols[1], cols[2]),
    ];
    if !t.iter().all(|v| v.is_finite()) {
        return None;
    }
    let norms = [
        cols[0].magnitude(),
        cols[1].magnitude(),
        cols[2].magnitude(),
        cols[3].magnitude(),
    ];
    if !norms.iter().all(|n| n.is_finite()) {
        return None;
    }
    let mut best_axis = MonotoneAxis::U0;
    let mut best_score = 0.0_f64;
    for (axis, (&ti, &ni)) in MonotoneAxis::ALL.iter().zip(t.iter().zip(norms.iter())) {
        let score = ti.abs() * ni;
        if score > best_score {
            best_score = score;
            best_axis = *axis;
        }
    }
    const COFACTOR_SCORE_MIN: f64 = 1.0e-30; // H-3: non-degenerate cofactor axis score floor
    if best_score.is_nan() || best_score <= COFACTOR_SCORE_MIN {
        return None;
    }
    Some((t, best_axis))
}

/// Assembles the 4-D implicit derivative `dq/dt` from a converged `Factor3x3`
/// and the free column `F_t = cols[free_axis]` via `y' = -F_y^{-1} F_t`.
fn implicit_deriv_4d(
    free_axis: MonotoneAxis,
    factor: &Factor3x3,
    free_col: Vector3,
) -> Option<[f64; 4]> {
    let y_prime = factor.solve(-free_col)?;
    let [i0, i1, i2] = free_axis.constrained_indices();
    let mut deriv = [0.0_f64; 4];
    if let Some(slot) = deriv.get_mut(free_axis.index()) {
        *slot = 1.0;
    }
    for (idx, val) in [i0, i1, i2].into_iter().zip(y_prime) {
        if let Some(slot) = deriv.get_mut(idx) {
            *slot = val;
        }
    }
    Some(deriv)
}

/// Solves `S0(u0, v0) - S1(u1, v1) = 0` by conditioned 3×3 Newton iteration
/// with coordinate `free_axis` fixed at `q_pred[free_axis]`, returning the
/// converged parameters, final model-space gap, exact implicit derivative
/// `dq/dt = -F_y^{-1} F_t`, and iteration count.
pub fn monotone_3x3_corrector_and_deriv<S0, S1>(
    left: &S0,
    right: &S1,
    free_axis: MonotoneAxis,
    q_pred: [f64; 4],
    tau_in: f64,
) -> Option<MonotoneStepResult>
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
{
    monotone_3x3_solve_inner(left, right, free_axis, q_pred, tau_in, true).map(|(res, _)| res)
}

fn monotone_3x3_solve_inner<S0, S1>(
    left: &S0,
    right: &S1,
    free_axis: MonotoneAxis,
    q_pred: [f64; 4],
    tau_in: f64,
    compute_deriv: bool,
) -> Option<(MonotoneStepResult, [Vector3; 4])>
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
{
    if !q_pred.iter().all(|v| v.is_finite()) {
        return None;
    }
    let free_idx = free_axis.index();
    let [i0, i1, i2] = free_axis.constrained_indices();
    let mut q = q_pred;
    let pt_start = left.subs(q_pred[0], q_pred[1]);
    let pt_start_arr = [pt_start.x, pt_start.y, pt_start.z];
    let accept_floor = NEWTON_NOISE_RESIDUAL
        .min(super::incidence::exact_at(std::slice::from_ref(
            &pt_start_arr,
        )))
        .max(
            super::incidence::ArithmeticBound::of_coords(std::slice::from_ref(&pt_start_arr))
                .as_f64(),
        )
        .min(tau_in);
    type MonotoneBest = (f64, [f64; 4], Factor3x3, [Vector3; 4]);
    let mut best: Option<MonotoneBest> = None;

    for iter in 0..MONOTONE_NEWTON_TRIALS {
        let (pt0, su0, sv0) = surface_pt_ders1(left, q[0], q[1]);
        let (pt1, su1, sv1) = surface_pt_ders1(right, q[2], q[3]);
        let f = pt0 - pt1;
        let res = f.magnitude();
        if !res.is_finite() {
            break;
        }
        let cols = [su0, sv0, -su1, -sv1];
        let raw_ders = [su0, sv0, su1, sv1];
        let (Some(&c0), Some(&c1), Some(&c2)) = (cols.get(i0), cols.get(i1), cols.get(i2)) else {
            break;
        };
        let Some(factor) = Factor3x3::factor([c0, c1, c2]) else {
            break;
        };
        if best.is_none_or(|(b_res, _, _, _)| res < b_res) {
            best = Some((res, q, factor, raw_ders));
        }
        let Some(dy) = factor.solve(-f) else {
            break;
        };
        let dy_max = dy[0].abs().max(dy[1].abs()).max(dy[2].abs());
        for (idx, d) in [i0, i1, i2].into_iter().zip(dy) {
            if let Some(slot) = q.get_mut(idx) {
                *slot += d;
            }
        }
        if !q.iter().all(|v| v.is_finite()) {
            break;
        }
        // Require parameter-space convergence (matching truck_base::newton::solve):
        // on shallow-angle crossings (sin theta ~ 1e-4), a residual of 1e-12 can
        // still hide a ~1e-8 UV error that would break boundary edge-riding.
        if dy_max <= 1.0e-12 {
            let final_res = if res <= 1.0e-12 {
                res
            } else {
                dist3(left.subs(q[0], q[1]).into(), right.subs(q[2], q[3]).into())
            };
            if final_res.is_finite() && final_res <= accept_floor {
                let deriv_4d = if compute_deriv {
                    implicit_deriv_4d(free_axis, &factor, *cols.get(free_idx)?)?
                } else {
                    [0.0; 4]
                };
                return Some((
                    MonotoneStepResult {
                        q,
                        residual: final_res,
                        deriv_4d,
                        iterations: iter + 1,
                    },
                    raw_ders,
                ));
            }
        }
    }

    let (best_res, best_q, best_factor, best_ders) = best?;
    if best_res <= accept_floor {
        let cols = [best_ders[0], best_ders[1], -best_ders[2], -best_ders[3]];
        let deriv_4d = if compute_deriv {
            implicit_deriv_4d(free_axis, &best_factor, *cols.get(free_idx)?)?
        } else {
            [0.0; 4]
        };
        Some((
            MonotoneStepResult {
                q: best_q,
                residual: best_res,
                deriv_4d,
                iterations: MONOTONE_NEWTON_TRIALS,
            },
            best_ders,
        ))
    } else {
        None
    }
}

/// Attempts one Theorem 4.6 conditioned monotone coordinate step from `(uv0, uv1)`
/// along `tangent` of model-space length `step`, reusing cached 1st derivatives
/// from the previous converged step when available. Returns `None` on degenerate
/// charts, singular/ill-conditioned 3×3 systems, or step-sanity failure so the
/// caller falls back cleanly to the 4×4 orthogonal-plane corrector.
fn try_monotone_step<S0, S1>(
    left: &S0,
    right: &S1,
    uvs: ([f64; 2], [f64; 2]),
    step_ctx: (Point3, Vector3, f64, f64),
    cached_ders: Option<[Vector3; 4]>,
) -> Option<(Vector4, f64, [Vector3; 4])>
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
{
    let (uv0, uv1) = uvs;
    let (point, tangent, step, tau_in) = step_ctx;
    let [su0, sv0, su1, sv1] = match cached_ders {
        Some(ders) => ders,
        None => {
            if degenerate_chart_nudge(left, uv0).is_some()
                || degenerate_chart_nudge(right, uv1).is_some()
            {
                return None;
            }
            let (_, su0, sv0) = surface_pt_ders1(left, uv0[0], uv0[1]);
            let (_, su1, sv1) = surface_pt_ders1(right, uv1[0], uv1[1]);
            [su0, sv0, su1, sv1]
        }
    };
    let (mut t4, free_axis) = cofactor_tangent_4d(su0, sv0, su1, sv1)?;
    let v3 = su0 * t4[0] + sv0 * t4[1];
    let v3_mag = v3.magnitude();
    if !v3_mag.is_finite() || v3_mag <= COFACTOR_V3_MAG_MIN {
        return None;
    }
    if v3.dot(tangent) < 0.0 {
        for c in &mut t4 {
            *c = -*c;
        }
    }
    let alpha = step / v3_mag;
    let q_pred = [
        uv0[0] + alpha * t4[0],
        uv0[1] + alpha * t4[1],
        uv1[0] + alpha * t4[2],
        uv1[1] + alpha * t4[3],
    ];
    let free_idx = free_axis.index();
    let q_cur = [uv0[0], uv0[1], uv1[0], uv1[1]];
    let (Some(&qp_free), Some(&qc_free)) = (q_pred.get(free_idx), q_cur.get(free_idx)) else {
        return None;
    };
    if !q_pred.iter().all(|v| v.is_finite()) || (qp_free - qc_free).abs() <= 0.0 {
        return None;
    }
    crate::boolean::witness::event("m8", "monotone_steps_attempted"); // @witness(m8.monotone_steps_attempted)
    let (solved, next_ders) =
        monotone_3x3_solve_inner(left, right, free_axis, q_pred, tau_in, false)?;
    if !solved.residual.is_finite() || solved.residual > tau_in {
        return None;
    }
    let next_pt = left.subs(solved.q[0], solved.q[1]);
    let delta_p = next_pt - point;
    let forward = delta_p.dot(tangent);
    let chord = delta_p.magnitude();
    if !forward.is_finite()
        || !chord.is_finite()
        || forward <= 0.1 * step
        || chord > 2.5 * step + tau_in
    {
        return None;
    }
    crate::boolean::witness::event("m8", "monotone_steps_accepted"); // @witness(m8.monotone_steps_accepted)
    Some((
        Vector4::new(solved.q[0], solved.q[1], solved.q[2], solved.q[3]),
        solved.residual,
        next_ders,
    ))
}

/// Builds a chain of monotone implicit-function [`ArcChart`]s from a completed
/// [`MarchOutcome`], unwrapping periodic parameter jumps and computing exact
/// endpoint implicit derivatives `y' = -F_y^{-1} F_t` for each segment.
pub fn build_arc_charts<S0, S1>(
    left: &S0,
    right: &S1,
    outcome: &MarchOutcome,
    _tau_in: f64,
) -> Vec<ArcChart>
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
{
    let mut charts = Vec::with_capacity(outcome.points.len().saturating_sub(1));
    let axis_span = |q0: &[f64; 4], q1: &[f64; 4], axis: MonotoneAxis| -> Option<f64> {
        let (Some(&a), Some(&b)) = (q0.get(axis.index()), q1.get(axis.index())) else {
            return None;
        };
        Some((b - a).abs())
    };
    for seg in outcome.points.windows(2) {
        let &[p0, p1] = seg else {
            continue;
        };
        let d0 = unwrap_delta(left, p0.uv0, p1.uv0);
        let d1 = unwrap_delta(right, p0.uv1, p1.uv1);
        let q0 = [p0.uv0[0], p0.uv0[1], p0.uv1[0], p0.uv1[1]];
        let q1 = [q0[0] + d0[0], q0[1] + d0[1], q0[2] + d1[0], q0[3] + d1[1]];
        let q_mid = [
            0.5 * (q0[0] + q1[0]),
            0.5 * (q0[1] + q1[1]),
            0.5 * (q0[2] + q1[2]),
            0.5 * (q0[3] + q1[3]),
        ];
        let (_, dm0_u, dm0_v) = surface_pt_ders1(left, q_mid[0], q_mid[1]);
        let (_, dm1_u, dm1_v) = surface_pt_ders1(right, q_mid[2], q_mid[3]);
        let Some((_, mut free_axis)) = cofactor_tangent_4d(dm0_u, dm0_v, dm1_u, dm1_v) else {
            continue;
        };
        const MIN_AXIS_SPAN: f64 = 1.0e-12; // H-3: minimum monotone UV chart span
        if axis_span(&q0, &q1, free_axis).is_none_or(|s| s <= MIN_AXIS_SPAN) {
            let mut best = None;
            for axis in MonotoneAxis::ALL {
                if let Some(span) = axis_span(&q0, &q1, axis) {
                    if span > MIN_AXIS_SPAN && best.is_none_or(|(_, s)| span > s) {
                        best = Some((axis, span));
                    }
                }
            }
            if let Some((axis, _)) = best {
                free_axis = axis;
            } else {
                continue;
            }
        }
        let deriv_at = |q: [f64; 4]| -> Option<[f64; 4]> {
            let (_, l_u, l_v) = surface_pt_ders1(left, q[0], q[1]);
            let (_, r_u, r_v) = surface_pt_ders1(right, q[2], q[3]);
            let cols = [l_u, l_v, -r_u, -r_v];
            let [i0, i1, i2] = free_axis.constrained_indices();
            let factor = Factor3x3::factor([*cols.get(i0)?, *cols.get(i1)?, *cols.get(i2)?])?;
            implicit_deriv_4d(free_axis, &factor, *cols.get(free_axis.index())?)
        };
        let (Some(start_deriv), Some(end_deriv)) = (deriv_at(q0), deriv_at(q1)) else {
            continue;
        };
        let idx = free_axis.index();
        let (Some(&dom0), Some(&dom1)) = (q0.get(idx), q1.get(idx)) else {
            continue;
        };
        charts.push(ArcChart {
            free_axis,
            domain: [dom0, dom1],
            start_q: q0,
            end_q: q1,
            start_deriv,
            end_deriv,
            max_residual: p0.residual.max(p1.residual),
        });
    }
    charts
}

/// Wraps a parameter point through a periodic surface range.
fn wrap_periodic<S: ParametricSurface>(surface: &S, uv: [f64; 2]) -> [f64; 2] {
    let mut out = uv;
    if let Some(period) = surface.u_period() {
        if period.is_finite() && period > 0.0 {
            out[0] = out[0].rem_euclid(period);
        }
    }
    if let Some(period) = surface.v_period() {
        if period.is_finite() && period > 0.0 {
            out[1] = out[1].rem_euclid(period);
        }
    }
    out
}

/// Shortest periodic parameter displacement from `a` to `b`.
fn unwrap_delta<S: ParametricSurface>(surface: &S, a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    let mut d = [b[0] - a[0], b[1] - a[1]];
    if let Some(period) = surface.u_period() {
        if period.is_finite() && period > 0.0 {
            d[0] -= (d[0] / period).round() * period;
        }
    }
    if let Some(period) = surface.v_period() {
        if period.is_finite() && period > 0.0 {
            d[1] -= (d[1] / period).round() * period;
        }
    }
    d
}

/// The relative size `|S_u × S_v| / (|S_u| |S_v|)` at or below which the
/// two derivatives are parallel: the parametrization, not the surface, is
/// singular there (a quad patch with three collinear corners, a pole).
pub const DEGENERATE_CHART_SIN: f64 = 1.0e-9;
/// The parameter step toward the patch interior at which the limit normal
/// of a degenerate chart point is taken, and a Newton hint is moved off it.
const DEGENERATE_CHART_NUDGE: f64 = 1.0e-6;

/// `uv` moved `DEGENERATE_CHART_NUDGE` toward the centre of the unit chart
/// in each coordinate when the derivatives of `surface` are parallel there;
/// `None` at a regular point.
pub(crate) fn degenerate_chart_nudge<S: ParametricSurface3D>(
    surface: &S,
    uv: [f64; 2],
) -> Option<[f64; 2]> {
    let (u, v) = (surface.uder(uv[0], uv[1]), surface.vder(uv[0], uv[1]));
    let scale = u.magnitude() * v.magnitude();
    if !(scale > 0.0) || !(u.cross(v).magnitude() <= DEGENERATE_CHART_SIN * scale) {
        return None;
    }
    let (ur, vr) = surface.try_range_tuple();
    let u_mid = ur
        .filter(|(a, b)| a.is_finite() && b.is_finite())
        .map_or(0.5, |(a, b)| 0.5 * (a + b));
    let v_mid = vr
        .filter(|(a, b)| a.is_finite() && b.is_finite())
        .map_or(0.5, |(a, b)| 0.5 * (a + b));
    let toward = |x: f64, mid: f64| {
        if x <= mid {
            x + DEGENERATE_CHART_NUDGE
        } else {
            x - DEGENERATE_CHART_NUDGE
        }
    };
    Some([toward(uv[0], u_mid), toward(uv[1], v_mid)])
}

/// Dimensionless `(n0 / |n0|) x (n1 / |n1|)` and its sine, invariant to surface scale.
fn unit_normal_cross(n0: Vector3, n1: Vector3) -> Option<(Vector3, f64)> {
    let m0 = n0.magnitude();
    let m1 = n1.magnitude();
    if !(m0 > 0.0 && m0.is_finite() && m1 > 0.0 && m1.is_finite()) {
        return None;
    }
    let c = (n0 / m0).cross(n1 / m1);
    let sin = c.magnitude();
    sin.is_finite().then_some((c, sin))
}

/// The (unnormalized) surface normal `S_u × S_v`. At a degenerate chart
/// point (parallel derivatives) it is the limit normal from just inside the
/// patch, scaled to `|S_u| |S_v|`: airbox m000's duct cap face 0:400 has
/// three collinear corners, so at its rim vertex `S_u × S_v` is 1e-11
/// while the lip band meets it at a transverse corner (sine 0.28).
fn surface_normal<S: ParametricSurface3D>(surface: &S, uv: [f64; 2]) -> Vector3 {
    let raw = surface.uder(uv[0], uv[1]).cross(surface.vder(uv[0], uv[1]));
    let Some(inside) = degenerate_chart_nudge(surface, uv) else {
        return raw;
    };
    let limit = surface
        .uder(inside[0], inside[1])
        .cross(surface.vder(inside[0], inside[1]));
    let scale = surface.uder(uv[0], uv[1]).magnitude() * surface.vder(uv[0], uv[1]).magnitude();
    let limit_mag = limit.magnitude();
    if !limit_mag.is_finite() || limit_mag <= 0.0 {
        return raw;
    }
    let half = [0.5 * (uv[0] + inside[0]), 0.5 * (uv[1] + inside[1])];
    let limit_half = surface
        .uder(half[0], half[1])
        .cross(surface.vder(half[0], half[1]));
    let dir = if limit_half.magnitude() > 0.0 && limit_half.magnitude().is_finite() {
        let u1 = limit.normalize();
        let u2 = limit_half.normalize();
        let align_cos = 0.99; // H-3: dimensionless unit-normal alignment check
        if u1.dot(u2) > align_cos {
            // Linear Richardson extrapolation cancels O(nudge) pole tilt to O(nudge^2).
            let extrap = u2 * 2.0 - u1;
            if extrap.magnitude() > 0.0 && extrap.magnitude().is_finite() {
                extrap.normalize()
            } else {
                u2
            }
        } else {
            u1
        }
    } else {
        limit.normalize()
    };
    crate::boolean::witness::event("march", "degenerate_chart_normal"); // @witness(march.degenerate_chart_normal)
    dir * scale
}

/// Debug print (LOOK_MARCH_FLOOR): why the corrector fails at a march point.
fn floor_report<S0, S1>(
    left: &S0,
    right: &S1,
    tag: &str,
    uv0: [f64; 2],
    uv1: [f64; 2],
    plane_point: Point3,
    plane_normal: Vector3,
) where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
{
    if !crate::boolean::diag::on("LOOK_MARCH_FLOOR") {
        return;
    }
    // The two charts' corner images: a folded chart (a corner outside the
    // face's trim, Jacobian vanishing inside) shows here.
    let corners = |f: &dyn Fn(f64, f64) -> Point3| {
        [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(u, v)| {
            let p = f(u, v);
            [p.x, p.y, p.z]
        })
    };
    eprintln!(
        "MARCHFLOOR corners left={:?} right={:?}",
        corners(&|u, v| left.subs(u, v)),
        corners(&|u, v| right.subs(u, v))
    );
    let (u0, v0) = (left.uder(uv0[0], uv0[1]), left.vder(uv0[0], uv0[1]));
    let (u1, v1) = (right.uder(uv1[0], uv1[1]), right.vder(uv1[0], uv1[1]));
    let (n0, n1) = (u0.cross(v0), u1.cross(v1));
    let sine = if n0.magnitude() > 0.0 && n1.magnitude() > 0.0 {
        n0.normalize().cross(n1.normalize()).magnitude()
    } else {
        f64::NAN
    };
    let function = move |Vector4 { x, y, z, w }| {
        let (pt0, uder0, vder0) = surface_pt_ders1(left, x, y);
        let (pt1, uder1, vder1) = surface_pt_ders1(right, z, w);
        CalcOutput {
            value: (pt0 - pt1).extend(plane_normal.dot((pt0 + pt1) / 2.0 - plane_point.to_vec())),
            derivation: Matrix4::from_cols(
                uder0.extend(plane_normal.dot(uder0) / 2.0),
                vder0.extend(plane_normal.dot(vder0) / 2.0),
                (-uder1).extend(plane_normal.dot(uder1) / 2.0),
                (-vder1).extend(plane_normal.dot(vder1) / 2.0),
            ),
        }
    };
    let mut hint = Vector4::new(uv0[0], uv0[1], uv1[0], uv1[1]);
    let mut trail = Vec::new();
    for _ in 0..6 {
        let CalcOutput { value, derivation } = function(hint);
        let Some(inv) = truck_base::cgmath64::SquareMatrix::invert(&derivation) else {
            trail.push(format!(
                "degenerate det={:e}",
                truck_base::cgmath64::SquareMatrix::determinant(&derivation)
            ));
            break;
        };
        let next = hint - inv * value;
        trail.push(format!(
            "|f|={:.3e} d={:.3e}",
            value.magnitude(),
            (next - hint).magnitude()
        ));
        hint = next;
    }
    eprintln!(
        "MARCHFLOOR {tag} p={:?} uv0={uv0:?} uv1={uv1:?} u0={u0:?} v0={v0:?} u1={u1:?} v1={v1:?} |n0|={:.3e} |n1|={:.3e} |u0|={:.3e} |v0|={:.3e} |u1|={:.3e} |v1|={:.3e} |n0xn1|={:.3e} sin={:.3e} newton=[{}]",
        left.subs(uv0[0], uv0[1]),
        n0.magnitude(),
        n1.magnitude(),
        u0.magnitude(),
        v0.magnitude(),
        u1.magnitude(),
        v1.magnitude(),
        n0.cross(n1).magnitude(),
        sine,
        trail.join("; ")
    );
}

/// The model-space residual at or below which a Newton iterate that never
/// meets the `near2` parameter test (every component moving under 1e-12) is
/// on the intersection to rounding: at a shallow crossing angle the
/// ill-conditioned step amplifies 1e-13 mm of evaluation noise into ~1e-11 of
/// parameter jitter, so the iteration sits on the curve without "converging".
pub const NEWTON_NOISE_RESIDUAL: f64 = 1.0e-9;

/// Re-runs the Newton iteration that `newton::solve` gave up on and returns
/// the iterate with the smallest residual when that residual is at the
/// rounding floor (`NEWTON_NOISE_RESIDUAL`); `None` otherwise (a genuinely
/// failed or degenerate solve stays failed).
fn noise_floor_iterate(
    function: impl Fn(Vector4) -> CalcOutput<Vector4, Matrix4>,
    mut hint: Vector4,
    noise_tol: f64,
) -> Option<Vector4> {
    let mut best: Option<(f64, Vector4)> = None;
    for _ in 0..=NEWTON_TRIALS {
        let CalcOutput { value, derivation } = function(hint);
        let size = value.magnitude();
        if size.is_finite() && best.is_none_or(|(least, _)| size < least) {
            best = Some((size, hint));
        }
        let inverse = truck_base::cgmath64::SquareMatrix::invert(&derivation)?;
        let next = hint - inverse * value;
        if ![next.x, next.y, next.z, next.w]
            .iter()
            .all(|c| c.is_finite())
        {
            break;
        }
        hint = next;
    }
    let (least, iterate) = best?;
    let accepted = least <= noise_tol;
    crate::boolean::witness::event_if("march", "newton_noise_floor", accepted); // @witness(march.newton_noise_floor)
    accepted.then_some(iterate)
}

/// One Newton correction of a predicted point onto the intersection. Returns
/// the solved parameters and the larger of the surface gap and the plane
/// constraint residual (both model units).
fn corrector<S0, S1>(
    left: &S0,
    right: &S1,
    hint: Vector4,
    plane_point: Point3,
    plane_normal: Vector3,
) -> Option<(Vector4, f64)>
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
{
    corrector_with_ders(left, right, hint, plane_point, plane_normal).map(|(q, r, _)| (q, r))
}

/// Same as [`corrector`], additionally returning the last evaluated first
/// derivatives `[S0_u, S0_v, S1_u, S1_v]` so the next step's Theorem 4.6
/// 4-D cofactor predictor requires zero extra `ders` evaluations.
fn corrector_with_ders<S0, S1>(
    left: &S0,
    right: &S1,
    hint: Vector4,
    plane_point: Point3,
    plane_normal: Vector3,
) -> Option<(Vector4, f64, Option<[Vector3; 4]>)>
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
{
    let last_ders: std::cell::Cell<Option<[Vector3; 4]>> = std::cell::Cell::new(None);
    let last_ders_ref = &last_ders;
    let function = move |Vector4 { x, y, z, w }| {
        let (pt0, uder0, vder0) = surface_pt_ders1(left, x, y);
        let (pt1, uder1, vder1) = surface_pt_ders1(right, z, w);
        last_ders_ref.set(Some([uder0, vder0, uder1, vder1]));
        CalcOutput {
            value: (pt0 - pt1).extend(plane_normal.dot((pt0 + pt1) / 2.0 - plane_point.to_vec())),
            derivation: Matrix4::from_cols(
                uder0.extend(plane_normal.dot(uder0) / 2.0),
                vder0.extend(plane_normal.dot(vder0) / 2.0),
                (-uder1).extend(plane_normal.dot(uder1) / 2.0),
                (-vder1).extend(plane_normal.dot(vder1) / 2.0),
            ),
        }
    };
    // A hint on a degenerate chart point has a singular Jacobian (two
    // parallel columns); Newton starts from just inside the patch instead.
    let mut hint = hint;
    if let Some([u, v]) = degenerate_chart_nudge(left, [hint.x, hint.y]) {
        hint.x = u;
        hint.y = v;
    }
    if let Some([u, v]) = degenerate_chart_nudge(right, [hint.z, hint.w]) {
        hint.z = u;
        hint.w = v;
    }
    let pt_arr = [plane_point.x, plane_point.y, plane_point.z];
    let noise_tol = NEWTON_NOISE_RESIDUAL
        .min(super::incidence::exact_at(&[pt_arr]))
        .max(super::incidence::ArithmeticBound::of_coords(&[pt_arr]).as_f64());
    let solved = match newton::solve(function, hint, NEWTON_TRIALS) {
        Ok(solved) => solved,
        Err(_) => noise_floor_iterate(function, hint, noise_tol)?,
    };
    let Vector4 { x, y, z, w } = solved;
    let pt0 = left.subs(x, y);
    let pt1 = right.subs(z, w);
    let gap = dist3(pt0.into(), pt1.into());
    let midpoint = pt0 + (pt1 - pt0) * 0.5;
    let plane = plane_normal.dot(midpoint - plane_point).abs();
    Some((solved, gap.max(plane), last_ders.get()))
}

/// Bisects one step against a domain predicate and returns the last point that
/// is still inside. The caller uses it to clip a boundary crossing.
fn clip_step<S0, S1>(
    left: &S0,
    right: &S1,
    uv_bounds: (([f64; 2], [f64; 2]), ([f64; 2], [f64; 2])),
    points: (Point3, Point3, Vector3),
    inside: &dyn Fn([f64; 2]) -> bool,
    side_opts: (bool, f64),
) -> Option<([f64; 2], [f64; 2], f64)>
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
{
    let (previous_uv, crossed_uv) = uv_bounds;
    let (previous_point, crossed_point, direction) = points;
    let (clip_left, tau_in) = side_opts;
    let chord = crossed_point - previous_point;
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    let mut best: Option<(Vector4, f64)> = None;
    let lerp_periodic = |a: f64, b: f64, t: f64, period: Option<f64>| {
        let mut d = b - a;
        if let Some(p) = period.filter(|p| *p > 0.0 && p.is_finite()) {
            if d > 0.5 * p {
                d -= p;
            } else if d < -0.5 * p {
                d += p;
            }
        }
        a + t * d
    };
    let (lu_p, lv_p) = (left.u_period(), left.v_period());
    let (ru_p, rv_p) = (right.u_period(), right.v_period());
    for _ in 0..BOUNDARY_BISECTIONS {
        let middle = 0.5 * (lo + hi);
        let predicted = previous_point + chord * middle;
        let hint = Vector4::new(
            lerp_periodic(previous_uv.0[0], crossed_uv.0[0], middle, lu_p),
            lerp_periodic(previous_uv.0[1], crossed_uv.0[1], middle, lv_p),
            lerp_periodic(previous_uv.1[0], crossed_uv.1[0], middle, ru_p),
            lerp_periodic(previous_uv.1[1], crossed_uv.1[1], middle, rv_p),
        );
        let Some((solution, residual)) = corrector(left, right, hint, predicted, direction) else {
            hi = middle;
            continue;
        };
        if !residual.is_finite() || residual > tau_in {
            hi = middle;
            continue;
        }
        let mut uv0 = wrap_periodic(left, [solution.x, solution.y]);
        let mut uv1 = wrap_periodic(right, [solution.z, solution.w]);
        let side = if clip_left { uv0 } else { uv1 };
        // While riding an edge the inside test flips on rounding noise; the
        // same snap the march uses keeps the bisection on the true side.
        let previous = if clip_left {
            previous_uv.0
        } else {
            previous_uv.1
        };
        let inside_now = inside(side)
            || match ride_edge(
                left,
                right,
                (uv0, uv1),
                clip_left,
                inside,
                tau_in,
                Some(previous),
            ) {
                Some(snapped) => {
                    if clip_left {
                        uv0 = snapped;
                    } else {
                        uv1 = snapped;
                    }
                    true
                }
                None => false,
            };
        if inside_now {
            lo = middle;
            best = Some((Vector4::new(uv0[0], uv0[1], uv1[0], uv1[1]), residual));
        } else {
            hi = middle;
        }
    }
    best.map(|(solution, residual)| {
        (
            wrap_periodic(left, [solution.x, solution.y]),
            wrap_periodic(right, [solution.z, solution.w]),
            residual,
        )
    })
}

/// Clips a domain-exiting march step to the boundary edge crossed first and
/// updates the final point and residual before returning the exit `MarchStop`.
fn clip_domain_exit<S0, S1>(
    left: &S0,
    right: &S1,
    uv_bounds: (([f64; 2], [f64; 2]), ([f64; 2], [f64; 2])),
    step_geom: (Point3, Point3, Vector3, f64, f64, f64),
    exits: (
        bool,
        bool,
        &dyn Fn([f64; 2]) -> bool,
        &dyn Fn([f64; 2]) -> bool,
    ),
    points: &mut [MarchPoint],
    eta: &mut f64,
) -> MarchStop
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
{
    let (prev_uv, next_uv) = uv_bounds;
    let (point, next_point, tangent, step, residual, tau_in) = step_geom;
    let (left_out, right_out, inside_left, inside_right) = exits;
    let partner_first =
        left_out && right_out && !crate::boolean::diag::on("LOOK_MARCH_LEFT_EXIT_FIRST") && {
            let left_clip = clip_step(
                left,
                right,
                (prev_uv, next_uv),
                (point, next_point, tangent),
                inside_left,
                (true, tau_in),
            );
            let right_clip = clip_step(
                left,
                right,
                (prev_uv, next_uv),
                (point, next_point, tangent),
                inside_right,
                (false, tau_in),
            );
            match (left_clip, right_clip) {
                (Some(l), Some(r)) => {
                    dist3(point.into(), right.subs(r.1[0], r.1[1]).into())
                        < dist3(point.into(), left.subs(l.0[0], l.0[1]).into())
                }
                (None, Some(_)) => true,
                _ => false,
            }
        };
    if partner_first {
        crate::boolean::witness::event("march", "partner_exit_first"); // @witness(march.partner_exit_first)
    }
    let exit_left = left_out && !partner_first;
    if !exit_left && crate::boolean::diag::on("LOOK_MARCH_EXIT") {
        let gap = dist3(
            left.subs(next_uv.0[0], next_uv.0[1]).into(),
            right.subs(next_uv.1[0], next_uv.1[1]).into(),
        );
        let prev_uv1 = prev_uv.1;
        let next_uv1 = next_uv.1;
        eprintln!("MARCH exit partner prev_uv1={prev_uv1:?} next_uv1={next_uv1:?} step={step:e} residual={residual:e} gap={gap:e}");
    }
    let inside: &dyn Fn([f64; 2]) -> bool = if exit_left { inside_left } else { inside_right };
    if let Some((clipped0, clipped1, clipped_residual)) = clip_step(
        left,
        right,
        (prev_uv, next_uv),
        (point, next_point, tangent),
        inside,
        (exit_left, tau_in),
    ) {
        if let Some(last) = points.last_mut() {
            last.uv0 = clipped0;
            last.uv1 = clipped1;
            last.residual = clipped_residual;
            *eta = (*eta).max(clipped_residual);
        }
    }
    if exit_left {
        MarchStop::LeftDomain
    } else {
        MarchStop::PartnerDomain
    }
}

/// The domain-scaled snap of an out-of-domain uv on one side (`on_left`), or
/// `None` when it is not a rounding-noise straddle of a boundary edge.
fn ride_edge<S0, S1>(
    left: &S0,
    right: &S1,
    uvs: ([f64; 2], [f64; 2]),
    on_left: bool,
    inside: &(impl Fn([f64; 2]) -> bool + ?Sized),
    tau_in: f64,
    previous: Option<[f64; 2]>,
) -> Option<[f64; 2]>
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
{
    let uv = if on_left { uvs.0 } else { uvs.1 };
    let bounds_of = |r: Option<(f64, f64)>| {
        r.filter(|(a, b)| a.is_finite() && b.is_finite() && b > a)
            .map_or([0.0, 1.0], |(a, b)| [a, b])
    };
    let (u_bounds, v_bounds) = if on_left {
        let (ur, vr) = left.try_range_tuple();
        (bounds_of(ur), bounds_of(vr))
    } else {
        let (ur, vr) = right.try_range_tuple();
        (bounds_of(ur), bounds_of(vr))
    };
    let u_eps = super::incidence::exact_uv_for_range(u_bounds[0], u_bounds[1]);
    let v_eps = super::incidence::exact_uv_for_range(v_bounds[0], v_bounds[1]);
    let clamped = [
        uv[0].clamp(u_bounds[0], u_bounds[1]),
        uv[1].clamp(v_bounds[0], v_bounds[1]),
    ];
    let over_u = (clamped[0] - uv[0]).abs();
    let over_v = (clamped[1] - uv[1]).abs();
    // A point exactly on a domain side (zero overshoot), which a trim
    // polygon's strict inside test rejects, is snapped only while riding:
    // the previous point lay on the same side. A curve that merely ends on
    // a face's border is an ordinary exit.
    let on_side = |point: [f64; 2], side: usize| match side {
        0 => (point[0] - u_bounds[0]).abs() <= u_eps,
        1 => (point[0] - u_bounds[1]).abs() <= u_eps,
        2 => (point[1] - v_bounds[0]).abs() <= v_eps,
        _ => (point[1] - v_bounds[1]).abs() <= v_eps,
    };
    let riding = previous
        .is_some_and(|previous| (0..4).any(|side| on_side(uv, side) && on_side(previous, side)));
    let admissible = if over_u == 0.0 && over_v == 0.0 {
        riding
    } else {
        over_u <= u_eps && over_v <= v_eps
    };
    if !admissible {
        return None;
    }
    // A face's inside test may exclude its boundary itself, so the snap
    // steps a hair inward of the edge it straddled (never past the overshoot
    // bound).
    let inward = |value: f64, raw: f64, bounds: [f64; 2], offset: f64| {
        if raw >= bounds[1] {
            value - offset
        } else if raw <= bounds[0] {
            value + offset
        } else {
            value
        }
    };
    let snapped = [0.0, 1.0e-15, 1.0e-13, 1.0e-11]
        .into_iter()
        .map(|offset| {
            [
                inward(clamped[0], uv[0], u_bounds, offset),
                inward(clamped[1], uv[1], v_bounds, offset),
            ]
        })
        .find(|candidate| inside(*candidate))?;
    let (a, b) = if on_left {
        (snapped, uvs.1)
    } else {
        (uvs.0, snapped)
    };
    let gap = dist3(left.subs(a[0], a[1]).into(), right.subs(b[0], b[1]).into());
    if gap.is_nan() || gap > tau_in {
        return None;
    }
    crate::boolean::witness::event("march", "edge_ridden"); // @witness(march.edge_ridden)
    Some(snapped)
}

/// Starting parameter pair, tangent direction, and gap tolerance for
/// [`march_intersection`].
#[derive(Clone, Copy, Debug)]
pub struct MarchStart {
    /// Starting parameter pair `(left_uv, right_uv)`.
    pub uv: ([f64; 2], [f64; 2]),
    /// Model-space tangent vector pointing away from the arc interior.
    pub direction: Vector3,
    /// Maximum model-space gap allowed before refusing or stopping.
    pub tau_in: f64,
}

/// Walks the exact intersection of two surfaces from `start`, continuing the
/// arc in `start.direction` (a model-space vector pointing away from the arc's
/// interior).
///
/// `inside_left`/`inside_right` name each face's authored domain; `met_arc` is
/// consulted with the model point of every accepted step and returns true when
/// the point is within `start.tau_in` of another arc's point on the primary face.
/// The start is refused `OffIntersection` when its raw two-surface gap exceeds
/// `start.tau_in`; it is never snapped onto the intersection.
pub fn march_intersection<S0, S1>(
    left: &S0,
    right: &S1,
    start: MarchStart,
    inside_left: impl Fn([f64; 2]) -> bool,
    inside_right: impl Fn([f64; 2]) -> bool,
    met_arc: impl Fn(Point3) -> bool,
) -> MarchOutcome
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
{
    march_intersection_with(
        left,
        right,
        start.uv,
        start.direction,
        (inside_left, inside_right, met_arc),
        (start.tau_in, MarchStepConfig::legacy()),
    )
}

/// Continuation strategy used inside [`march_intersection_core`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MarchMode {
    /// M8 default: Theorem 4.6 4-D cofactor predictor `q_pred` feeding the
    /// exact 4×4 orthogonal-plane corrector (preserving exact stationing while
    /// giving an O(h^2) initial guess), with conditioned 3×3 monotone rescue
    /// before step halving when 4×4 fails.
    CofactorPredictor4x4,
    /// Pure Theorem 4.6 conditioned 3×3 monotone coordinate continuation
    /// (with automatic 4×4 fallback), ready for procedural `ImplicitArc`
    /// chart construction.
    Monotone3x3,
}

/// Computes the Theorem 4.6 O(h^2)-accurate 4-D parameter-space tangent
/// predictor `q_pred = q_cur + (step / ||v3||) * T` from cached (or freshly
/// evaluated) first derivatives, avoiding stale-hint Newton starts.
fn cofactor_predictor_4d(
    uv0: [f64; 2],
    uv1: [f64; 2],
    tangent: Vector3,
    step: f64,
    ders: [Vector3; 4],
) -> Option<Vector4> {
    let [su0, sv0, su1, sv1] = ders;
    let (mut t4, _) = cofactor_tangent_4d(su0, sv0, su1, sv1)?;
    let v3 = su0 * t4[0] + sv0 * t4[1];
    let v3_mag = v3.magnitude();
    if !v3_mag.is_finite() || v3_mag <= COFACTOR_V3_MAG_MIN {
        return None;
    }
    if v3.dot(tangent) < 0.0 {
        for c in &mut t4 {
            *c = -*c;
        }
    }
    let alpha = step / v3_mag;
    let pred = Vector4::new(
        uv0[0] + alpha * t4[0],
        uv0[1] + alpha * t4[1],
        uv1[0] + alpha * t4[2],
        uv1[1] + alpha * t4[3],
    );
    if [pred.x, pred.y, pred.z, pred.w]
        .iter()
        .all(|c| c.is_finite())
    {
        Some(pred)
    } else {
        None
    }
}

/// Walks the exact intersection of two surfaces with explicit step-size and
/// sagitta control ([`MarchStepConfig`]).
///
/// Uses Theorem 4.6 4-D cofactor tangent prediction feeding the orthogonal-plane
/// corrector (with conditioned 3×3 monotone rescue on difficult crossings).
pub fn march_intersection_with<S0, S1, FL, FR, FM>(
    left: &S0,
    right: &S1,
    start: ([f64; 2], [f64; 2]),
    direction: Vector3,
    predicates: (FL, FR, FM),
    step: (f64, MarchStepConfig),
) -> MarchOutcome
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
    FL: Fn([f64; 2]) -> bool,
    FR: Fn([f64; 2]) -> bool,
    FM: Fn(Point3) -> bool,
{
    let (inside_left, inside_right, met_arc) = predicates;
    let (tau_in, config) = step;
    march_intersection_core(
        left,
        right,
        start,
        direction,
        (inside_left, inside_right, met_arc),
        (tau_in, config, MarchMode::CofactorPredictor4x4),
    )
}

/// Walks the exact intersection using Theorem 4.6 conditioned 3×3 monotone
/// coordinate continuation directly (with automatic 4×4 fallback), suitable
/// for building procedural [`ArcChart`] chains.
pub fn march_intersection_monotone<S0, S1, FL, FR, FM>(
    left: &S0,
    right: &S1,
    start: ([f64; 2], [f64; 2]),
    direction: Vector3,
    predicates: (FL, FR, FM),
    step: (f64, MarchStepConfig),
) -> MarchOutcome
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
    FL: Fn([f64; 2]) -> bool,
    FR: Fn([f64; 2]) -> bool,
    FM: Fn(Point3) -> bool,
{
    let (inside_left, inside_right, met_arc) = predicates;
    let (tau_in, config) = step;
    march_intersection_core(
        left,
        right,
        start,
        direction,
        (inside_left, inside_right, met_arc),
        (tau_in, config, MarchMode::Monotone3x3),
    )
}

fn march_intersection_core<S0, S1, FL, FR, FM>(
    left: &S0,
    right: &S1,
    start: ([f64; 2], [f64; 2]),
    direction: Vector3,
    predicates: (FL, FR, FM),
    control: (f64, MarchStepConfig, MarchMode),
) -> MarchOutcome
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
    FL: Fn([f64; 2]) -> bool,
    FR: Fn([f64; 2]) -> bool,
    FM: Fn(Point3) -> bool,
{
    let (inside_left, inside_right, met_arc) = predicates;
    let (tau_in, config, mode) = control;
    crate::boolean::witness::event("m0", "general_ssi_marches"); // @witness(m0.general_ssi_marches)
    let start_uv0 = wrap_periodic(left, start.0);
    let start_uv1 = wrap_periodic(right, start.1);
    let start_point0 = left.subs(start_uv0[0], start_uv0[1]);
    let start_point1 = right.subs(start_uv1[0], start_uv1[1]);
    let finite = [
        start_point0.x,
        start_point0.y,
        start_point0.z,
        start_point1.x,
        start_point1.y,
        start_point1.z,
    ]
    .iter()
    .all(|coordinate| coordinate.is_finite());
    if !finite {
        return MarchOutcome::refused(MarchStop::OffIntersection, f64::INFINITY);
    }
    let raw = dist3(start_point0.into(), start_point1.into());
    if raw > tau_in {
        return MarchOutcome::refused(MarchStop::OffIntersection, raw);
    }
    let normal0 = surface_normal(left, start_uv0);
    let normal1 = surface_normal(right, start_uv1);
    let Some((cross, start_sin)) = unit_normal_cross(normal0, normal1) else {
        floor_report(
            left,
            right,
            "singular",
            start_uv0,
            start_uv1,
            start_point0,
            direction,
        );
        return MarchOutcome::refused(MarchStop::Singular, raw);
    };
    if start_sin < SINGULAR_SIN {
        floor_report(
            left,
            right,
            "singular",
            start_uv0,
            start_uv1,
            start_point0,
            normal0,
        );
        return MarchOutcome::refused(MarchStop::Singular, raw);
    }
    let mut orientation = if cross.dot(direction) < 0.0 {
        -1.0_f64
    } else {
        1.0_f64
    };
    let mut tangent = (cross / start_sin) * orientation;
    let start_plane = start_point0 + (start_point1 - start_point0) * 0.5;
    let hint = Vector4::new(start_uv0[0], start_uv0[1], start_uv1[0], start_uv1[1]);
    let Some((solution, start_residual, start_ders)) =
        corrector_with_ders(left, right, hint, start_plane, tangent)
    else {
        floor_report(
            left,
            right,
            "start",
            start_uv0,
            start_uv1,
            start_plane,
            tangent,
        );
        return MarchOutcome::refused(MarchStop::StepFloor, raw);
    };
    if !start_residual.is_finite() || start_residual > tau_in {
        return MarchOutcome::refused(MarchStop::OffIntersection, start_residual);
    }
    let mut uv0 = wrap_periodic(left, [solution.x, solution.y]);
    let mut uv1 = wrap_periodic(right, [solution.z, solution.w]);
    let mut point = left.subs(uv0[0], uv0[1]);
    let start_model = point;
    let mut points = vec![MarchPoint {
        uv0,
        uv1,
        residual: start_residual,
    }];
    let mut eta = start_residual;
    let mut steps = 0usize;
    let mut length = 0.0_f64;
    let h_max = if config.h_max.is_finite() && config.h_max > 0.0 {
        config.h_max
    } else {
        H_MAX
    };
    let h_min = config.h_min().min(h_max).max(f64::MIN_POSITIVE);
    let mut step = config.h_init.clamp(h_min, h_max);
    let coarse_floor = (0.1 * h_max).max(h_min);
    let mut left_start_ball = false;
    let mut farthest_from_start = 0.0f64;
    let mut cached_ders: Option<[Vector3; 4]> = start_ders;
    let stop;

    loop {
        if steps >= MAX_STEPS {
            stop = MarchStop::MaxSteps;
            break;
        }
        if step < h_min {
            floor_report(
                left,
                right,
                "step",
                uv0,
                uv1,
                point + tangent * h_min,
                tangent,
            );
            stop = MarchStop::StepFloor;
            break;
        }
        let mut step_ders: Option<[Vector3; 4]> = None;
        let solved_step = match mode {
            MarchMode::CofactorPredictor4x4 => {
                let predicted = point + tangent * step;
                let stale = Vector4::new(uv0[0], uv0[1], uv1[0], uv1[1]);
                let pred_hint =
                    cached_ders.and_then(|d| cofactor_predictor_4d(uv0, uv1, tangent, step, d));
                let primary = match pred_hint {
                    Some(q_pred) => {
                        crate::boolean::witness::event("m8", "cofactor_predictor_used"); // @witness(m8.cofactor_predictor_used)
                        corrector_with_ders(left, right, q_pred, predicted, tangent)
                            .filter(|(_, r, _)| r.is_finite() && *r <= tau_in)
                            .or_else(|| corrector_with_ders(left, right, stale, predicted, tangent))
                    }
                    None => corrector_with_ders(left, right, stale, predicted, tangent),
                };
                match primary {
                    Some((sol, res, next_ders)) => {
                        step_ders = next_ders;
                        Some((sol, res))
                    }
                    None => match try_monotone_step(
                        left,
                        right,
                        (uv0, uv1),
                        (point, tangent, step, tau_in),
                        cached_ders,
                    ) {
                        Some((sol, res, next_ders)) => {
                            step_ders = Some(next_ders);
                            Some((sol, res))
                        }
                        None => None,
                    },
                }
            }
            MarchMode::Monotone3x3 => {
                match try_monotone_step(
                    left,
                    right,
                    (uv0, uv1),
                    (point, tangent, step, tau_in),
                    cached_ders,
                ) {
                    Some((sol, res, next_ders)) => {
                        step_ders = Some(next_ders);
                        Some((sol, res))
                    }
                    None => {
                        crate::boolean::witness::event("m8", "monotone_fallbacks"); // @witness(m8.monotone_fallbacks)
                        let predicted = point + tangent * step;
                        let hint = Vector4::new(uv0[0], uv0[1], uv1[0], uv1[1]);
                        corrector(left, right, hint, predicted, tangent)
                    }
                }
            }
        };
        let (solution, residual) = match solved_step {
            Some((sol, res)) if res.is_finite() && res <= tau_in => (sol, res),
            _ => {
                step *= 0.5;
                continue;
            }
        };
        let mut next_uv0 = wrap_periodic(left, [solution.x, solution.y]);
        let mut next_uv1 = wrap_periodic(right, [solution.z, solution.w]);
        // A curve that runs along a face's boundary edge (the edge lies on
        // the other surface) straddles the edge by rounding noise; such a
        // step is not an exit. It is ridden: snapped onto the unit square
        // when the overshoot is at most EDGE_RIDE_EPS, the snapped point is
        // inside the face, and the two surfaces still meet within tau_in.
        // A transverse exit overshoots by a whole step and is unaffected.
        if !inside_left(next_uv0) {
            if let Some(snapped) = ride_edge(
                left,
                right,
                (next_uv0, next_uv1),
                true,
                &inside_left,
                tau_in,
                Some(uv0),
            ) {
                next_uv0 = snapped;
                step_ders = None;
            }
        }
        if !inside_right(next_uv1) {
            if let Some(snapped) = ride_edge(
                left,
                right,
                (next_uv0, next_uv1),
                false,
                &inside_right,
                tau_in,
                Some(uv1),
            ) {
                next_uv1 = snapped;
                step_ders = None;
            }
        }
        let next_point = left.subs(next_uv0[0], next_uv0[1]);
        let next_n0 = surface_normal(left, next_uv0);
        let next_n1 = surface_normal(right, next_uv1);
        let next_cross = unit_normal_cross(next_n0, next_n1);
        let Some((next_normal, next_sin)) = next_cross.filter(|&(_, s)| s >= SINGULAR_SIN) else {
            if config.sag_tol.is_some() && step > coarse_floor {
                step = (step * 0.5).max(coarse_floor);
                continue;
            }
            let left_out = !inside_left(next_uv0);
            let right_out = !inside_right(next_uv1);
            steps += 1;
            length += dist3(point.into(), next_point.into());
            eta = eta.max(residual);
            points.push(MarchPoint {
                uv0: next_uv0,
                uv1: next_uv1,
                residual,
            });
            stop = if left_out || right_out {
                clip_domain_exit(
                    left,
                    right,
                    ((uv0, uv1), (next_uv0, next_uv1)),
                    (point, next_point, tangent, step, residual, tau_in),
                    (left_out, right_out, &inside_left, &inside_right),
                    &mut points,
                    &mut eta,
                )
            } else {
                MarchStop::Singular
            };
            break;
        };
        // Preserve the canonical branch orientation sign of `n0 x n1`: along any
        // connected regular component of S0 ∩ S1, `orientation * (n0 x n1)` is
        // continuous and never reverses sign. A non-positive dot product means
        // either:
        //  (a) Newton jumped across a hyperbolic saddle onto an opposite branch
        //      (e.g. `r2 = r1 +- 1e-4` or `1e-6`): the midpoint between `uv` and
        //      `next_uv` lies in the saddle gap (`mid_gap >= |r1 - r2|`), so
        //      halving `step` resolves the hairpin cleanly on the true branch;
        //  (b) the curve passed straight through an exact isolated double point
        //      (e.g. Steinmetz `r1 == r2`, skew pinch `d == |r1 - r2|`): collinear
        //      continuation (`-cos_turn >= cos(TURN_MAX)`, `sec_dot >= cos(TURN_MAX)`)
        //      with `mid_gap <= 1e-6` flips `step_orientation` cleanly at normal
        //      step size without Zeno micro-steps; or
        //  (c) `step <= h_min` on a microscopic tangency oval.
        // Never mutate `orientation` until the step is accepted (after `turn`
        // and `sag_tol` checks), so rejected steps never corrupt branch state.
        let mut step_orientation = orientation;
        let mut next_tangent = (next_normal / next_sin) * orientation;
        let mut cos_turn = next_tangent.dot(tangent).clamp(-1.0, 1.0);
        if cos_turn <= 0.0 {
            let sec = next_point - point;
            let sec_len = sec.magnitude();
            let d0 = unwrap_delta(left, uv0, next_uv0);
            let d1 = unwrap_delta(right, uv1, next_uv1);
            let m0 = [uv0[0] + 0.5 * d0[0], uv0[1] + 0.5 * d0[1]];
            let m1 = [uv1[0] + 0.5 * d1[0], uv1[1] + 0.5 * d1[1]];
            let pm0 = left.subs(m0[0], m0[1]);
            let pm1 = right.subs(m1[0], m1[1]);
            let dm = pm0 - pm1;
            let nm0 = surface_normal(left, m0);
            let nm1 = surface_normal(right, m1);
            // Project the midpoint offset onto both surface normals: along a
            // true exact double-point crossing, differing rational parameter
            // speeds shift `pm0` and `pm1` tangentially (normal gap ~ O(h^4) ~ 1e-9),
            // whereas a hyperbolic saddle jump separates the surfaces normally by
            // `>= |r1 - r2|` (`1e-4` or `1e-6`).
            let mid_normal_gap = if nm0.magnitude() > 0.0 && nm1.magnitude() > 0.0 {
                dm.dot(nm0.normalize())
                    .abs()
                    .max(dm.dot(nm1.normalize()).abs())
            } else {
                dist3(pm0.into(), pm1.into())
            };
            let sec_dot = if sec_len > 0.0 {
                (sec / sec_len).dot(tangent)
            } else {
                0.0
            };
            let pair_scale = h_max / MAX_UV_STEP;
            let crossing_tol = 1.0e-8 * pair_scale; // H-3: dimensionless crossing-tangent band
            let exact_crossing = mid_normal_gap.is_finite()
                && mid_normal_gap <= crossing_tol
                && -cos_turn >= TURN_MAX.cos()
                && sec_dot >= TURN_MAX.cos();
            if !exact_crossing && step > h_min {
                step *= 0.5;
                continue;
            }
            step_orientation = -orientation;
            next_tangent = -next_tangent;
            cos_turn = next_tangent.dot(tangent).clamp(-1.0, 1.0);
            crate::boolean::witness::event("march", "branch_orientation_flipped");
            // @witness(march.branch_orientation_flipped)
        }
        let turn = cos_turn.acos();
        if turn > TURN_MAX && step > h_min {
            step *= 0.5;
            continue;
        }
        let step_len = dist3(point.into(), next_point.into());
        let mut measured_sag: Option<(f64, f64)> = None;
        if let Some(sag_tol) = config.sag_tol {
            let d0 = unwrap_delta(left, uv0, next_uv0);
            let d1 = unwrap_delta(right, uv1, next_uv1);
            if step > coarse_floor {
                let uv_too_big = d0[0].abs() > MAX_UV_STEP * config.left_uv_span[0]
                    || d0[1].abs() > MAX_UV_STEP * config.left_uv_span[1]
                    || d1[0].abs() > MAX_UV_STEP * config.right_uv_span[0]
                    || d1[1].abs() > MAX_UV_STEP * config.right_uv_span[1];
                if uv_too_big {
                    step = (step * 0.5).max(coarse_floor);
                    continue;
                }
            } else if step > h_min && turn > 0.01 {
                let uv_jump = d0[0].abs() > 0.35 * config.left_uv_span[0]
                    || d0[1].abs() > 0.35 * config.left_uv_span[1]
                    || d1[0].abs() > 0.35 * config.right_uv_span[0]
                    || d1[1].abs() > 0.35 * config.right_uv_span[1];
                if uv_jump {
                    step = (step * 0.5).max(h_min);
                    continue;
                }
            }
            // Local geometric error budget: cap absolute sagitta at `sag_tol`
            // and relative curvature sagitta `sag / R <= 3e-4` (equivalently
            // `turn <= ~0.049 rad`, ~32 steps per quarter-circle) so small
            // high-curvature intersection loops refine proportionally to their
            // own radius instead of freezing at `TURN_MAX = 0.5`.
            let eff_sag_tol = if turn > 1.0e-9 && step_len > 0.0 {
                // H-3: non-zero turn angle threshold
                let local_r = step_len / turn;
                sag_tol.min(3.0e-4 * local_r)
            } else {
                sag_tol
            };
            let sag_step_floor = (0.1 * eff_sag_tol).min(0.02 * h_max).max(h_min);
            if step > sag_step_floor {
                let sag_arc = 0.5 * step_len * (0.25 * turn).tan();
                let mid_uv0 = [uv0[0] + 0.5 * d0[0], uv0[1] + 0.5 * d0[1]];
                let mid_uv1 = [uv1[0] + 0.5 * d1[0], uv1[1] + 0.5 * d1[1]];
                let perp0 = point_segment_distance(
                    left.subs(mid_uv0[0], mid_uv0[1]).into(),
                    point.into(),
                    next_point.into(),
                );
                let perp1 = point_segment_distance(
                    right.subs(mid_uv1[0], mid_uv1[1]).into(),
                    point.into(),
                    next_point.into(),
                );
                let sag = sag_arc.max(perp0).max(perp1);
                if !sag.is_finite() || sag > eff_sag_tol {
                    step = (step * 0.5).max(sag_step_floor);
                    continue;
                }
                measured_sag = Some((sag, eff_sag_tol));
            }
        }
        let left_out = !inside_left(next_uv0);
        let right_out = !inside_right(next_uv1);
        if config.sag_tol.is_some() && step > coarse_floor && (left_out || right_out) {
            step = (step * 0.5).max(coarse_floor);
            continue;
        }
        let dist_start = dist3(next_point.into(), start_model.into());
        let close_tol = if config.sag_tol.is_some() {
            tau_in.min(step.max(h_min * 4.0))
        } else {
            tau_in
        };
        if left_start_ball
            && step > coarse_floor
            && dist_start > close_tol
            && point_segment_distance(start_model.into(), point.into(), next_point.into())
                <= close_tol
        {
            step = (step * 0.5).max(coarse_floor);
            continue;
        }
        steps += 1;
        length += step_len;
        eta = eta.max(residual);
        points.push(MarchPoint {
            uv0: next_uv0,
            uv1: next_uv1,
            residual,
        });
        // A step that leaves both domains stops at the exit it reaches
        // first: clipping only the left exit leaves the partner side outside
        // its face (drivetrain m029: the (23, 30) march clipped on face 23's
        // edge with face 30 at u = -0.0117, past the 29|30 border it had
        // crossed first, and its end was later renamed to a seed 0.07 mm
        // away on face 29).
        if left_out || right_out {
            stop = clip_domain_exit(
                left,
                right,
                ((uv0, uv1), (next_uv0, next_uv1)),
                (point, next_point, tangent, step, residual, tau_in),
                (left_out, right_out, &inside_left, &inside_right),
                &mut points,
                &mut eta,
            );
            break;
        }
        if met_arc(next_point) {
            stop = MarchStop::MetArc;
            break;
        }
        let returned = point_segment_distance(start_model.into(), point.into(), next_point.into());
        // Staying within tau_in while still moving away from the start is a
        // short or finely-stepped feature, not a loop: the march must come
        // back toward the start from at least four times farther away (or
        // leave the 2*tau_in ball first).
        let _ = config.start_on_boundary;
        let near_start =
            steps > 1 && returned <= close_tol && returned <= 0.25 * farthest_from_start;
        if near_start || (left_start_ball && returned <= close_tol) {
            stop = MarchStop::ClosedLoop;
            break;
        }
        farthest_from_start = farthest_from_start.max(dist_start);
        if dist_start > 2.0 * close_tol {
            left_start_ball = true;
        }
        uv0 = next_uv0;
        uv1 = next_uv1;
        point = next_point;
        orientation = step_orientation;
        tangent = next_tangent;
        cached_ders = step_ders;
        step = match (config.sag_tol, measured_sag) {
            (Some(_), Some((sag, eff_tol))) if sag <= 0.25 * eff_tol => (step * 1.8).min(h_max),
            (Some(_), Some((sag, eff_tol))) if sag <= 0.5 * eff_tol => (step * 1.25).min(h_max),
            (Some(_), Some(_)) => step.min(h_max),
            (Some(_), None) | (None, _) => (step * 1.5).min(h_max),
        };
    }

    MarchOutcome {
        points,
        stop,
        eta,
        length,
        steps,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI};
    use truck_geometry::prelude::{
        BSplineSurface, Cylinder, KnotVec, NurbsSurface, Plane, SearchNearestParameter, Sphere,
    };

    /// A bilinear quad whose corners (0,0), (1,0), (1,1) are collinear
    /// (airbox m000's cap face 0:400 at its rim vertex): at (1,0) the
    /// derivatives are parallel, while the patch is the plane z = 0.
    fn collinear_corner_quad() -> BSplineSurface<Point3> {
        BSplineSurface::new(
            (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
            vec![
                vec![Point3::new(0.0, 0.0, 0.0), Point3::new(0.0, 2.0, 0.0)],
                vec![Point3::new(1.0, 0.0, 0.0), Point3::new(2.0, 0.0, 0.0)],
            ],
        )
    }

    #[test]
    fn a_degenerate_chart_corner_takes_the_limit_normal() {
        let quad = collinear_corner_quad();
        let raw = quad.uder(1.0, 0.0).cross(quad.vder(1.0, 0.0));
        assert!(raw.magnitude() < 1.0e-12);
        let normal = surface_normal(&quad, [1.0, 0.0]);
        let scale = quad.uder(1.0, 0.0).magnitude() * quad.vder(1.0, 0.0).magnitude();
        assert!((normal.magnitude() - scale).abs() < 1.0e-9 * scale);
        assert!(normal.normalize().z.abs() > 1.0 - 1.0e-9);
        // A regular point keeps the raw normal bit for bit.
        let inner = [0.25, 0.5];
        assert_eq!(
            surface_normal(&quad, inner),
            quad.uder(0.25, 0.5).cross(quad.vder(0.25, 0.5))
        );
    }

    #[test]
    fn a_march_starts_at_a_degenerate_chart_corner() {
        // The plane x = 1 meets the quad along u = 1 / (1 + v), from the
        // degenerate corner (1,0) -> (1,0,0) to (0.5,1) -> (1,1,0): a
        // transverse crossing that starts exactly where S_u x S_v = 0.
        let quad = collinear_corner_quad();
        // plane uv (s, t) -> (1, t, -1 + 2 s); (1,0,0) is (0.5, 0).
        let plane = Plane::new(
            Point3::new(1.0, 0.0, -1.0),
            Point3::new(1.0, 0.0, 1.0),
            Point3::new(1.0, 1.0, -1.0),
        );
        let plane_uv = (0.5, 0.0);
        let outcome = march_intersection(
            &quad,
            &plane,
            MarchStart {
                uv: ([1.0, 0.0], [plane_uv.0, plane_uv.1]),
                direction: Vector3::new(0.0, 1.0, 0.0),
                tau_in: 1.0e-6, // H-3: unit-test fixture gap tolerance
            },
            unit_domain,
            |_| true,
            |_| false,
        );
        assert_ne!(outcome.stop, MarchStop::Singular);
        assert!(outcome.points.len() > 1);
    }

    #[test]
    fn a_newton_jittering_at_the_rounding_floor_is_accepted() -> Result<(), String> {
        // The iterate alternates by 1e-11 in every parameter (never meeting
        // near2) while the residual stays at 1e-12: on the curve to rounding.
        let flip = std::cell::Cell::new(false);
        let jitter = |_: Vector4| {
            flip.set(!flip.get());
            let sign = if flip.get() { 1.0 } else { -1.0 };
            CalcOutput {
                value: Vector4::new(1.0e-12, 1.0e-12, 1.0e-12, 1.0e-12) * sign,
                derivation: Matrix4::from_scale(0.1),
            }
        };
        let hint = Vector4::new(0.5, 0.5, 0.5, 0.5);
        assert!(newton::solve(jitter, hint, NEWTON_TRIALS).is_err());
        let accepted = noise_floor_iterate(
            jitter,
            hint,
            crate::boolean::incidence::exact_at(&[[0.5, 0.5, 0.5]]),
        )
        .ok_or("on the curve")?;
        assert!((accepted - hint).magnitude() < 1.0e-9);
        Ok(())
    }

    #[test]
    fn a_newton_stuck_off_the_curve_stays_failed() {
        let flip = std::cell::Cell::new(false);
        let stuck = |_: Vector4| {
            flip.set(!flip.get());
            let sign = if flip.get() { 1.0 } else { -1.0 };
            CalcOutput {
                value: Vector4::new(1.0e-3, 0.0, 0.0, 0.0) * sign,
                derivation: Matrix4::from_scale(0.1),
            }
        };
        assert_eq!(
            noise_floor_iterate(
                stuck,
                Vector4::new(0.5, 0.5, 0.5, 0.5),
                crate::boolean::incidence::exact_at(&[[0.5, 0.5, 0.5]])
            ),
            None
        );
    }

    fn unit_domain(uv: [f64; 2]) -> bool {
        (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1])
    }

    fn homogeneous(point: Point3, weight: f64) -> Vector4 {
        Vector4::new(point.x * weight, point.y * weight, point.z * weight, weight)
    }

    /// A rational full-circle cylinder around the `y` axis: cross-section
    /// centred at `(center_x, ·)` in the `x`–`z` plane, height linearly mapped
    /// from `y0` to `y1`.
    fn cylinder_along_y(center_x: f64, radius: f64, y0: f64, y1: f64) -> NurbsSurface<Vector4> {
        let weights = [
            1.0,
            FRAC_1_SQRT_2,
            1.0,
            FRAC_1_SQRT_2,
            1.0,
            FRAC_1_SQRT_2,
            1.0,
            FRAC_1_SQRT_2,
            1.0,
        ];
        let control: Vec<Vec<Vector4>> = weights
            .iter()
            .enumerate()
            .map(|(index, &weight)| {
                let theta = index as f64 * PI / 4.0;
                let (ct, st) = (theta.cos(), theta.sin());
                let p0 = Point3::new(center_x + radius * ct, y0, radius * st);
                let p1 = Point3::new(center_x + radius * ct, y1, radius * st);
                vec![homogeneous(p0, weight), homogeneous(p1, weight)]
            })
            .collect();
        let knots_u = KnotVec::from(vec![
            0.0, 0.0, 0.0, 0.25, 0.25, 0.5, 0.5, 0.75, 0.75, 1.0, 1.0, 1.0,
        ]);
        let knots_v = KnotVec::from(vec![0.0, 0.0, 1.0, 1.0]);
        NurbsSurface::new(BSplineSurface::new((knots_u, knots_v), control))
    }

    fn assert_on_both<S0, S1>(left: &S0, right: &S1, outcome: &MarchOutcome)
    where
        S0: ParametricSurface3D,
        S1: ParametricSurface3D,
    {
        assert!(!outcome.points.is_empty(), "the march produced points");
        for point in &outcome.points {
            let p0 = left.subs(point.uv0[0], point.uv0[1]);
            let p1 = right.subs(point.uv1[0], point.uv1[1]);
            assert!(
                dist3(p0.into(), p1.into()) <= 1.0e-9, // H-3: test surface gap bound
                "point is on both surfaces"
            );
            assert!(point.residual <= 1.0e-9, "residual is below 1e-9");
        }
    }

    #[test]
    fn plane_cylinder_reaches_both_domain_boundaries() -> Result<(), String> {
        let plane = Plane::new(
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(0.0, 1.0, 0.0),
            Point3::new(0.0, 0.0, 1.0),
        );
        let cylinder = Cylinder::new(Point3::new(0.0, 0.0, 0.0), 0.5)
            .map_err(|err| format!("the cylinder admits: {err:?}"))?
            .value;
        let start = ([0.5, 0.5], [FRAC_PI_2, 0.5]);
        let cylinder_domain = |uv: [f64; 2]| (0.0..2.0 * PI).contains(&uv[0]);
        let up = march_intersection(
            &plane,
            &cylinder,
            MarchStart {
                uv: start,
                direction: Vector3::new(0.0, 0.0, 1.0),
                tau_in: 0.1,
            },
            unit_domain,
            cylinder_domain,
            |_| false,
        );
        assert_eq!(up.stop, MarchStop::LeftDomain);
        assert_on_both(&plane, &cylinder, &up);
        let up_last = up.points.last().ok_or("up points non-empty")?;
        assert!(
            up_last.uv0[1] > 1.0 - 1.0e-9, // H-3: unit-square boundary test tolerance
            "the upward march reaches the plane boundary"
        );
        let down = march_intersection(
            &plane,
            &cylinder,
            MarchStart {
                uv: start,
                direction: Vector3::new(0.0, 0.0, -1.0),
                tau_in: 0.1,
            },
            unit_domain,
            cylinder_domain,
            |_| false,
        );
        assert_eq!(down.stop, MarchStop::LeftDomain);
        assert_on_both(&plane, &cylinder, &down);
        let down_last = down.points.last().ok_or("down points non-empty")?;
        assert!(
            down_last.uv0[1] < 1.0e-9, // H-3: unit-square boundary test tolerance
            "the downward march reaches the other plane boundary"
        );
        // Positive control: the truncated mesh arc only seeded the middle; the
        // two marches recover the full curve from v = 0 to v = 1.
        assert!(up.length > 0.4 && down.length > 0.4);
        Ok(())
    }

    #[test]
    fn truncated_cylinder_cylinder_arc_is_recovered_to_the_boundary() -> Result<(), String> {
        let radius = 0.5_f64;
        let offset = 0.2_f64;
        let first = Cylinder::new(Point3::new(0.0, 0.0, 0.0), radius)
            .map_err(|err| format!("the first cylinder admits: {err:?}"))?
            .value;
        let second = cylinder_along_y(offset, radius, -0.3, 0.3);
        let x = 0.45_f64;
        let y = (radius * radius - x * x).sqrt();
        let z = (radius * radius - (x - offset) * (x - offset)).sqrt();
        let uv_first = [y.atan2(x), z];
        let model = first.subs(uv_first[0], uv_first[1]);
        let uv_second = {
            let (u, v) = second
                .search_nearest_parameter(model, None, 50)
                .ok_or("the start projects onto the second cylinder")?;
            [u, v]
        };
        let near_x = x - 1.0e-3;
        let near_y = (radius * radius - near_x * near_x).sqrt();
        let near_z = (radius * radius - (near_x - offset) * (near_x - offset)).sqrt();
        let near_model = first.subs(near_y.atan2(near_x), near_z);
        let direction = near_model - model;
        let first_domain = |uv: [f64; 2]| (0.0..2.0 * PI).contains(&uv[0]);
        let outcome = march_intersection(
            &second,
            &first,
            MarchStart {
                uv: (uv_second, uv_first),
                direction,
                tau_in: 0.1,
            },
            unit_domain,
            first_domain,
            |_| false,
        );
        assert_eq!(outcome.stop, MarchStop::LeftDomain);
        assert_on_both(&second, &first, &outcome);
        let last = outcome.points.last().ok_or("outcome points non-empty")?;
        assert!(
            last.uv0[1] > 1.0 - 1.0e-9, // H-3: unit-square boundary test tolerance
            "the march reaches the second cylinder's height boundary"
        );
        Ok(())
    }

    #[test]
    fn a_start_off_the_intersection_is_refused_not_snapped() -> Result<(), String> {
        let plane = Plane::new(
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(0.0, 1.0, 0.0),
            Point3::new(0.0, 0.0, 1.0),
        );
        let cylinder = Cylinder::new(Point3::new(0.0, 0.0, 0.0), 0.5)
            .map_err(|err| format!("the cylinder admits: {err:?}"))?
            .value;
        let outcome = march_intersection(
            &plane,
            &cylinder,
            MarchStart {
                uv: ([0.5, 0.5], [0.0, 0.0]),
                direction: Vector3::new(0.0, 0.0, 1.0),
                tau_in: 0.1,
            },
            unit_domain,
            |_| true,
            |_| false,
        );
        assert_eq!(outcome.stop, MarchStop::OffIntersection);
        assert!(outcome.points.is_empty(), "no point is fabricated");
        assert!(outcome.eta > 0.1);
        Ok(())
    }

    #[test]
    fn a_tangent_sphere_on_a_plane_stops_singular() {
        let plane = Plane::new(
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(1.0, 0.0, 0.0),
            Point3::new(0.0, 1.0, 0.0),
        );
        let sphere = Sphere::new(Point3::new(0.5, 0.5, 0.5), 0.5);
        let outcome = march_intersection(
            &plane,
            &sphere,
            MarchStart {
                uv: ([0.5, 0.5], [PI, 0.0]),
                direction: Vector3::new(1.0, 0.0, 0.0),
                tau_in: 0.1,
            },
            unit_domain,
            unit_domain,
            |_| false,
        );
        assert_eq!(outcome.stop, MarchStop::Singular);
        assert!(outcome.points.is_empty(), "no arc is fabricated");
    }

    #[test]
    fn adaptive_march_reduces_steps_on_large_panel_while_honoring_sagitta() -> Result<(), String> {
        let radius = 500.0_f64;
        let cyl = Cylinder::new(Point3::new(0.0, 0.0, 0.0), radius)
            .map_err(|err| format!("the large cylinder admits: {err:?}"))?
            .value;
        // Horizontal cut plane z = 0 over [-600, 600]^2 intersecting the cylinder
        // along a 500 mm-radius circular arc over a 90-degree quarter (length ~785 mm).
        let plane = Plane::new(
            Point3::new(-600.0, -600.0, 0.0),
            Point3::new(600.0, -600.0, 0.0),
            Point3::new(-600.0, 600.0, 0.0),
        );
        let cyl_domain =
            |uv: [f64; 2]| (0.0..=FRAC_PI_2).contains(&uv[0]) && (-100.0..=100.0).contains(&uv[1]);
        let start_uv0 = [0.0, 0.0];
        let start_uv1 = [1100.0 / 1200.0, 600.0 / 1200.0];
        let dir = Vector3::new(0.0, 1.0, 0.0);

        let legacy = march_intersection_with(
            &cyl,
            &plane,
            (start_uv0, start_uv1),
            dir,
            (cyl_domain, unit_domain, |_| false),
            (0.1, MarchStepConfig::legacy()),
        );
        let sag_tol = 1.0e-2;
        let adaptive = march_intersection_with(
            &cyl,
            &plane,
            (start_uv0, start_uv1),
            dir,
            (cyl_domain, unit_domain, |_| false),
            (
                0.1,
                MarchStepConfig {
                    h_init: H_INIT,
                    h_max: 50.0,
                    sag_tol: Some(sag_tol),
                    left_uv_span: [FRAC_PI_2, 200.0],
                    right_uv_span: [1.0, 1.0],
                    start_on_boundary: false,
                },
            ),
        );
        assert_eq!(legacy.stop, MarchStop::LeftDomain);
        assert_eq!(adaptive.stop, MarchStop::LeftDomain);
        assert_on_both(&cyl, &plane, &adaptive);
        assert!(
            adaptive.points.len() * 8 < legacy.points.len(),
            "expected >8x fewer points: adaptive={} vs legacy={}",
            adaptive.points.len(),
            legacy.points.len()
        );
        for pair in adaptive.points.windows(2) {
            let &[pt_a, pt_b] = pair else {
                continue;
            };
            let p0 = cyl.subs(pt_a.uv0[0], pt_a.uv0[1]);
            let p1 = cyl.subs(pt_b.uv0[0], pt_b.uv0[1]);
            let mid_uv0 = [
                0.5 * (pt_a.uv0[0] + pt_b.uv0[0]),
                0.5 * (pt_a.uv0[1] + pt_b.uv0[1]),
            ];
            let sag = point_segment_distance(
                cyl.subs(mid_uv0[0], mid_uv0[1]).into(),
                p0.into(),
                p1.into(),
            );
            assert!(
                sag <= sag_tol * 1.01,
                "segment sagitta {sag:.3e} exceeded {sag_tol:.3e}"
            );
        }
        Ok(())
    }

    /// A cylinder of radius 0.04 (a curve narrower than tau_in = 0.1 all
    /// round) cut by the plane z = 0, marched from `(r, 0, 0)` toward +y.
    fn march_tiny_circle(half_turn: bool, start_on_boundary: bool) -> Result<MarchOutcome, String> {
        let radius = 0.04_f64;
        let cyl = Cylinder::new(Point3::new(0.0, 0.0, 0.0), radius)
            .map_err(|err| format!("the cylinder admits: {err:?}"))?
            .value;
        let plane = Plane::new(
            Point3::new(-1.0, -1.0, 0.0),
            Point3::new(1.0, -1.0, 0.0),
            Point3::new(-1.0, 1.0, 0.0),
        );
        Ok(march_intersection_with(
            &cyl,
            &plane,
            ([0.0, 0.0], [0.5 * (radius + 1.0), 0.5]),
            Vector3::new(0.0, 1.0, 0.0),
            (
                |uv: [f64; 2]| !half_turn || (0.0..=PI).contains(&uv[0]),
                unit_domain,
                |_| false,
            ),
            (
                0.1,
                MarchStepConfig {
                    h_init: H_INIT,
                    h_max: 50.0,
                    sag_tol: Some(1.0e-2), // H-3: unit-test fixture
                    left_uv_span: [2.0 * PI, 1.0],
                    right_uv_span: [1.0, 1.0],
                    start_on_boundary,
                },
            ),
        ))
    }

    #[test]
    fn a_march_from_a_boundary_round_a_feature_narrower_than_tau_in_is_open() -> Result<(), String>
    {
        // Half the tiny circle: the curve enters the half-cylinder at u = 0
        // and leaves it at u = pi, never farther than 0.08 from its start.
        let outcome = march_tiny_circle(true, true)?;
        assert_eq!(outcome.stop, MarchStop::LeftDomain);
        assert!(
            outcome.length > 0.9 * PI * 0.04,
            "the arc stopped after {:.4} of the half circle's {:.4}",
            outcome.length,
            PI * 0.04
        );
        Ok(())
    }

    #[test]
    fn a_closed_loop_narrower_than_tau_in_still_closes() -> Result<(), String> {
        // The whole tiny circle, started on a boundary or in the interior:
        // either way the march comes back to its start and closes.
        for start_on_boundary in [true, false] {
            let outcome = march_tiny_circle(false, start_on_boundary)?;
            assert_eq!(
                outcome.stop,
                MarchStop::ClosedLoop,
                "boundary start {start_on_boundary}"
            );
        }
        let from_boundary = march_tiny_circle(false, true)?;
        assert!(
            from_boundary.length > 0.9 * 2.0 * PI * 0.04,
            "closed after {:.4} of the circle's {:.4}",
            from_boundary.length,
            2.0 * PI * 0.04
        );
        Ok(())
    }

    #[test]
    fn adaptive_march_closes_loop_when_step_exceeds_tau_in() -> Result<(), String> {
        let radius = 200.0_f64;
        let cyl = Cylinder::new(Point3::new(0.0, 0.0, 0.0), radius)
            .map_err(|err| format!("the cylinder admits: {err:?}"))?
            .value;
        let plane = Plane::new(
            Point3::new(-300.0, -300.0, 0.0),
            Point3::new(300.0, -300.0, 0.0),
            Point3::new(-300.0, 300.0, 0.0),
        );
        let outcome = march_intersection_with(
            &cyl,
            &plane,
            ([0.0, 0.0], [500.0 / 600.0, 300.0 / 600.0]),
            Vector3::new(0.0, 1.0, 0.0),
            (|_| true, unit_domain, |_| false),
            (
                0.1,
                MarchStepConfig {
                    h_init: H_INIT,
                    h_max: 50.0,
                    sag_tol: Some(1.0e-2), // H-3: unit-test fixture
                    left_uv_span: [2.0 * PI, 100.0],
                    right_uv_span: [1.0, 1.0],
                    start_on_boundary: false,
                },
            ),
        );
        assert_eq!(outcome.stop, MarchStop::ClosedLoop);
        assert_on_both(&cyl, &plane, &outcome);
        assert!(outcome.length > 2.0 * PI * radius * 0.95);
        Ok(())
    }

    #[test]
    fn m8_cofactor_tangent_and_implicit_deriv_match_finite_difference() -> Result<(), String> {
        let radius = 0.5_f64;
        let offset = 0.2_f64;
        let first = Cylinder::new(Point3::new(0.0, 0.0, 0.0), radius)
            .map_err(|err| format!("first cylinder: {err:?}"))?
            .value;
        let second = cylinder_along_y(offset, radius, -0.4, 0.4);
        let x = 0.35_f64;
        let y = (radius * radius - x * x).sqrt();
        let z = (radius * radius - (x - offset) * (x - offset)).sqrt();
        let uv0 = [y.atan2(x), z];
        let pt = first.subs(uv0[0], uv0[1]);
        let (u1, v1) = second
            .search_nearest_parameter(pt, None, 50)
            .ok_or("project onto second cylinder")?;
        let uv1 = [u1, v1];

        let (_, d0_u, d0_v) = surface_pt_ders1(&first, uv0[0], uv0[1]);
        let (_, d1_u, d1_v) = surface_pt_ders1(&second, uv1[0], uv1[1]);
        let (t4, free_axis) =
            cofactor_tangent_4d(d0_u, d0_v, d1_u, d1_v).ok_or("cofactor tangent")?;

        // Exact nullspace identity: J * T = 0.
        let jt = d0_u * t4[0] + d0_v * t4[1] - d1_u * t4[2] - d1_v * t4[3];
        assert!(jt.magnitude() < 1.0e-12, "J*T = {jt:?}");

        // Exact 3-D tangent identity: T0 S0_u + T1 S0_v = n0 x n1.
        let n0 = d0_u.cross(d0_v);
        let n1 = d1_u.cross(d1_v);
        let v3 = d0_u * t4[0] + d0_v * t4[1];
        assert!((v3 - n0.cross(n1)).magnitude() < 1.0e-12);

        // Implicit derivative y' = -F_y^{-1} F_t matches central finite difference.
        let q0 = [uv0[0], uv0[1], uv1[0], uv1[1]];
        let base = monotone_3x3_corrector_and_deriv(&first, &second, free_axis, q0, 1.0e-2)
            .ok_or("base 3x3 solve")?;
        assert!(base.residual < 1.0e-11);
        const UNIT_TOL: f64 = 1.0e-15; // H-3: unit derivative test tolerance
        let free_deriv = base
            .deriv_4d
            .get(free_axis.index())
            .copied()
            .unwrap_or(f64::NAN);
        assert!((free_deriv - 1.0).abs() < UNIT_TOL);

        let h = 1.0e-5;
        let mut q_plus = base.q;
        let mut q_minus = base.q;
        for ((qp, qm), d) in q_plus.iter_mut().zip(q_minus.iter_mut()).zip(base.deriv_4d) {
            *qp += h * d;
            *qm -= h * d;
        }
        let p_plus = monotone_3x3_corrector_and_deriv(&first, &second, free_axis, q_plus, 1.0e-2)
            .ok_or("plus solve")?;
        let p_minus = monotone_3x3_corrector_and_deriv(&first, &second, free_axis, q_minus, 1.0e-2)
            .ok_or("minus solve")?;
        const FD_TOL: f64 = 1.0e-7; // H-3: finite difference test tolerance
        for (k, ((pp, pm), d)) in p_plus
            .q
            .iter()
            .zip(p_minus.q.iter())
            .zip(base.deriv_4d)
            .enumerate()
        {
            let fd = (pp - pm) / (2.0 * h);
            assert!(
                (fd - d).abs() < FD_TOL,
                "coord {k}: fd={fd:.9} vs analytic={d:.9}"
            );
        }

        // Scale invariance: scaling column 0 by 1000x selects the same free_axis.
        let (_, scaled_axis) =
            cofactor_tangent_4d(d0_u * 1000.0, d0_v, d1_u, d1_v).ok_or("scaled cofactor")?;
        assert_eq!(scaled_axis, free_axis);
        Ok(())
    }

    #[test]
    fn m8_monotone_march_matches_4x4_and_builds_procedural_arc_charts() -> Result<(), String> {
        let radius = 0.5_f64;
        let offset = 0.2_f64;
        let first = Cylinder::new(Point3::new(0.0, 0.0, 0.0), radius)
            .map_err(|err| format!("first cylinder: {err:?}"))?
            .value;
        let second = cylinder_along_y(offset, radius, -0.3, 0.3);
        let x = 0.45_f64;
        let y = (radius * radius - x * x).sqrt();
        let z = (radius * radius - (x - offset) * (x - offset)).sqrt();
        let uv_first = [y.atan2(x), z];
        let model = first.subs(uv_first[0], uv_first[1]);
        let (u, v) = second
            .search_nearest_parameter(model, None, 50)
            .ok_or("project start")?;
        let uv_second = [u, v];
        let near_x = x - 1.0e-3;
        let near_y = (radius * radius - near_x * near_x).sqrt();
        let near_z = (radius * radius - (near_x - offset) * (near_x - offset)).sqrt();
        let dir = first.subs(near_y.atan2(near_x), near_z) - model;
        let first_domain = |uv: [f64; 2]| (0.0..2.0 * PI).contains(&uv[0]);
        let cfg = MarchStepConfig {
            h_init: H_INIT,
            h_max: 0.5,
            sag_tol: Some(1.0e-3),
            left_uv_span: [1.0, 1.0],
            right_uv_span: [2.0 * PI, 2.0],
            start_on_boundary: false,
        };

        let monotone = march_intersection_monotone(
            &second,
            &first,
            (uv_second, uv_first),
            dir,
            (unit_domain, first_domain, |_| false),
            (0.1, cfg),
        );
        let four = march_intersection_core(
            &second,
            &first,
            (uv_second, uv_first),
            dir,
            (unit_domain, first_domain, |_| false),
            (0.1, cfg, MarchMode::CofactorPredictor4x4),
        );
        assert_eq!(monotone.stop, MarchStop::LeftDomain);
        assert_eq!(four.stop, MarchStop::LeftDomain);
        assert_on_both(&second, &first, &monotone);
        assert!(
            (monotone.length - four.length).abs() < 1.0e-3,
            "length mismatch: monotone={} vs four={}",
            monotone.length,
            four.length
        );

        // Build procedural ArcCharts and verify O(h^4) Hermite + 3x3 midpoint evaluation.
        let charts = build_arc_charts(&second, &first, &monotone, 0.1);
        assert_eq!(charts.len(), monotone.points.len() - 1);
        for (idx, chart) in charts.iter().enumerate() {
            let t_mid = 0.5 * (chart.domain[0] + chart.domain[1]);
            let eval = chart
                .eval_at(&second, &first, t_mid, 0.1)
                .ok_or_else(|| format!("chart {idx} midpoint eval failed"))?;
            assert!(
                eval.residual < 1.0e-11,
                "chart {idx} midpoint residual {:.3e}",
                eval.residual
            );
            assert!(
                eval.iterations <= 3,
                "chart {idx} took {} iterations with cubic Hermite predictor",
                eval.iterations
            );
        }
        Ok(())
    }

    #[test]
    fn m8_monotone_near_tangent_grazing_cylinders_converge_cleanly() -> Result<(), String> {
        // Nearly tangent sphere (R = 1.0 at origin) and cylinder (r = 0.98 at x = 0.03):
        // at the apex (x = 0.675, z = 0) the surface normals meet at ~1.3 degrees
        // (sin(theta) ~ 0.023), exercising conditioned monotone continuation through
        // a shallow curved crossing all the way around a closed loop.
        let r_sph = 1.0_f64;
        let r_cyl = 0.98_f64;
        let offset = 0.03_f64;
        let sphere = Sphere::new(Point3::new(0.0, 0.0, 0.0), r_sph);
        let cyl = Cylinder::new(Point3::new(offset, 0.0, 0.0), r_cyl)
            .map_err(|err| format!("grazing cylinder: {err:?}"))?
            .value;
        // Exact point on both at x = 0.0:
        let x = 0.0_f64;
        let y = (r_cyl * r_cyl - (x - offset) * (x - offset)).sqrt();
        let z = (r_sph * r_sph - x * x - y * y).sqrt();
        let uv_cyl = [y.atan2(x - offset), z];
        let uv_sph = [(z / r_sph).acos(), y.atan2(x)];
        let dir = Vector3::new(1.0, 0.0, 0.0);

        let outcome = march_intersection_monotone(
            &cyl,
            &sphere,
            (uv_cyl, uv_sph),
            dir,
            (|_| true, |_| true, |_| false),
            (
                0.05,
                MarchStepConfig {
                    h_init: 0.02,
                    h_max: 0.15,
                    sag_tol: Some(1.0e-3), // H-3: unit-sphere grazing test sagitta
                    left_uv_span: [2.0 * PI, 4.0],
                    right_uv_span: [PI, 2.0 * PI],
                    start_on_boundary: false,
                },
            ),
        );
        assert_eq!(outcome.stop, MarchStop::ClosedLoop);
        assert_on_both(&cyl, &sphere, &outcome);
        assert!(outcome.length > 2.0);
        Ok(())
    }
}
