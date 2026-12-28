#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! C2 (Primitive 2): Unified Constrained-System Solver & Krawczyk Certification.
//!
//! Implements §I.3 and §II.2 (C2) of `docs/CONSTRUCTIVE_CLOSURE_BUILD_SPEC.md`
//! (Rev 1): statically specialized small-dimension systems `F: ℝ^n → ℝ^m`
//! without dynamic dispatch or heap allocation in hot loops:
//!
//! - Dense stack-allocated `N × N` column-equilibrated LU solver (`solve_linear_n`)
//!   for `N = 2, 3, 4, 5, 6`.
//! - Interval Krawczyk operator (`krawczyk_certify_n`) proving existence and
//!   uniqueness of an isolated root inside a box `X` (`K(X) ⊂ int(X)`).
//! - Specialized geometric systems:
//!   - **CSI (3×3):** `C(t) - S(u, v) = 0` (`solve_csi_3x3`),
//!   - **SSI critical / boundary point (4×4):** `S_0 - S_1 = 0, φ(x) = 0`
//!     (`solve_ssi_critical_4x4`),
//!   - **Variable-radius blend step (5×4, 1-D):** `O_1(r) - O_2(r) = 0, L(x, r) = 0`
//!     (`solve_variable_radius_step_5x4`),
//!   - **Three-support constant-radius corner (6×6, `contact3`):**
//!     `O_1 - O_2 = 0, O_1 - O_3 = 0` (`solve_three_support_corner_6x6`),
//! - Residual-domain coverage accounting (`DomainCoverage`).

use super::proc_geom::{CubicCurve3, ProcGeomRefusal, SurfaceDag, SurfaceId};
use super::result_table::{add, dot, norm, scale, sub};
use super::witness;

// ---------------------------------------------------------------------------
// Typed errors & interval primitives
// ---------------------------------------------------------------------------

/// Typed refusal reasons for the C2 constrained-system solver.
#[derive(Clone, Debug, PartialEq)]
pub enum SolveError {
    /// Underlying procedural geometry evaluation failed.
    Surface(ProcGeomRefusal),
    /// Jacobian is singular or ill-conditioned.
    SingularJacobian,
    /// Newton iteration failed to converge within tolerance.
    NonConvergent {
        /// Final residual Euclidean norm.
        residual: f64,
    },
    /// Krawczyk operator failed to prove contraction (`K(X) ⊄ int(X)`).
    UnverifiedBox,
    /// Invalid or non-finite input specification.
    InvalidInput(&'static str),
}

impl From<ProcGeomRefusal> for SolveError {
    fn from(value: ProcGeomRefusal) -> Self {
        Self::Surface(value)
    }
}

/// Closed real interval `[lo, hi]` with outward-conservative arithmetic for
/// Krawczyk root certification.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Interval {
    /// Lower endpoint.
    pub lo: f64,
    /// Upper endpoint.
    pub hi: f64,
}

impl Interval {
    /// Exact point interval `[x, x]`.
    #[inline]
    pub const fn point(x: f64) -> Self {
        Self { lo: x, hi: x }
    }

    /// Symmetric interval `[mid - half_width, mid + half_width]`.
    #[inline]
    pub fn around(mid: f64, half_width: f64) -> Self {
        let r = half_width.abs();
        Self {
            lo: mid - r,
            hi: mid + r,
        }
    }

    /// Interval midpoint.
    #[inline]
    pub fn mid(self) -> f64 {
        0.5 * (self.lo + self.hi)
    }

    /// Interval radius `(hi - lo) / 2`.
    #[inline]
    pub fn radius(self) -> f64 {
        0.5 * (self.hi - self.lo)
    }

    /// True if `self` lies strictly inside `other` (`other.lo < self.lo && self.hi < other.hi`).
    #[inline]
    pub fn strictly_inside(self, other: Self) -> bool {
        self.lo > other.lo && self.hi < other.hi
    }

    /// Outward-padded interval addition.
    #[inline]
    pub fn add(self, other: Self) -> Self {
        let lo = self.lo + other.lo;
        let hi = self.hi + other.hi;
        let eps = 4.0 * f64::EPSILON * (lo.abs().max(hi.abs()).max(1.0));
        Self {
            lo: lo - eps,
            hi: hi + eps,
        }
    }

    /// Outward-padded interval subtraction.
    #[inline]
    pub fn sub(self, other: Self) -> Self {
        self.add(Self {
            lo: -other.hi,
            hi: -other.lo,
        })
    }

    /// Outward-padded interval multiplication.
    #[inline]
    pub fn mul(self, other: Self) -> Self {
        let p0 = self.lo * other.lo;
        let p1 = self.lo * other.hi;
        let p2 = self.hi * other.lo;
        let p3 = self.hi * other.hi;
        let lo = p0.min(p1).min(p2).min(p3);
        let hi = p0.max(p1).max(p2).max(p3);
        let eps = 4.0 * f64::EPSILON * (lo.abs().max(hi.abs()).max(1.0));
        Self {
            lo: lo - eps,
            hi: hi + eps,
        }
    }
}

// ---------------------------------------------------------------------------
// Stack-allocated N x N linear solver & Krawczyk box certification
// ---------------------------------------------------------------------------

/// Solves a dense `N × N` linear system `A x = b` with partial pivoting and
/// row equilibration (zero heap allocation, statically specialized per `N`).
pub fn solve_linear_n<const N: usize>(
    mut a: [[f64; N]; N],
    mut b: [f64; N],
) -> Result<[f64; N], SolveError> {
    // Row equilibration for numerical stability across mixed parameter/spatial scales.
    for r in 0..N {
        let mut row_max = 0.0_f64;
        for c in 0..N {
            row_max = row_max.max(a[r][c].abs());
        }
        if !(row_max > 1.0e-30 && row_max.is_finite()) {
            return Err(SolveError::SingularJacobian);
        }
        let inv = 1.0 / row_max;
        for c in 0..N {
            a[r][c] *= inv;
        }
        b[r] *= inv;
    }

    for k in 0..N {
        let mut piv_row = k;
        let mut piv_val = a[k][k].abs();
        for (r, row) in a.iter().enumerate().skip(k + 1) {
            let v = row[k].abs();
            if v > piv_val {
                piv_val = v;
                piv_row = r;
            }
        }
        if !(piv_val > 1.0e-12 && piv_val.is_finite()) {
            return Err(SolveError::SingularJacobian);
        }
        if piv_row != k {
            a.swap(k, piv_row);
            b.swap(k, piv_row);
        }
        let diag = a[k][k];
        for r in (k + 1)..N {
            let mult = a[r][k] / diag;
            a[r][k] = 0.0;
            for c in (k + 1)..N {
                a[r][c] -= mult * a[k][c];
            }
            b[r] -= mult * b[k];
        }
    }

    let mut x = [0.0_f64; N];
    for r in (0..N).rev() {
        let mut acc = b[r];
        for c in (r + 1)..N {
            acc -= a[r][c] * x[c];
        }
        let val = acc / a[r][r];
        if !val.is_finite() {
            return Err(SolveError::SingularJacobian);
        }
        x[r] = val;
    }
    Ok(x)
}

/// Computes the explicit `N × N` inverse `Y = J(m)^{-1}` for Krawczyk preconditioning.
pub fn invert_matrix_n<const N: usize>(a: [[f64; N]; N]) -> Result<[[f64; N]; N], SolveError> {
    let mut inv = [[0.0_f64; N]; N];
    for col in 0..N {
        let mut e = [0.0_f64; N];
        e[col] = 1.0;
        let x = solve_linear_n(a, e)?;
        for row in 0..N {
            inv[row][col] = x[row];
        }
    }
    Ok(inv)
}

/// Certified unique isolated root in an `N`-D box proved via the Krawczyk operator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CertifiedBoxRoot<const N: usize> {
    /// Approximate root midpoint `m`.
    pub midpoint: [f64; N],
    /// Certified contraction enclosure `K(X) ⊂ int(X)`.
    pub enclosure: [Interval; N],
    /// Maximum contraction ratio `max_i rad(K_i) / rad(X_i) < 1`.
    pub contraction_ratio: f64,
}

/// Applies the interval Krawczyk operator
/// `K(X) = m - Y F(m) + (I - Y J(X)) (X - m)`
/// and certifies unique existence of a root in `X` iff `K(X) ⊂ int(X)`.
pub fn krawczyk_certify_n<const N: usize>(
    box_x: [Interval; N],
    f_mid: [f64; N],
    j_mid: [[f64; N]; N],
    j_box: [[Interval; N]; N],
) -> Result<CertifiedBoxRoot<N>, SolveError> {
    let y = invert_matrix_n(j_mid)?;
    let mut m = [0.0_f64; N];
    let mut dx = [Interval::point(0.0); N];
    for i in 0..N {
        m[i] = box_x[i].mid();
        dx[i] = box_x[i].sub(Interval::point(m[i]));
    }

    let mut k_box = [Interval::point(0.0); N];
    let mut max_ratio = 0.0_f64;
    for i in 0..N {
        // Compute (Y F(m))_i
        let mut yf = 0.0_f64;
        for c in 0..N {
            yf += y[i][c] * f_mid[c];
        }
        let mut acc = Interval::point(m[i] - yf);
        // Add Σ_j (I - Y J(X))_{i,j} (X_j - m_j)
        for j in 0..N {
            let mut yj = Interval::point(0.0);
            for c in 0..N {
                yj = yj.add(Interval::point(y[i][c]).mul(j_box[c][j]));
            }
            let eye = if i == j { 1.0 } else { 0.0 };
            let m_ij = Interval::point(eye).sub(yj);
            acc = acc.add(m_ij.mul(dx[j]));
        }
        if !acc.strictly_inside(box_x[i]) {
            return Err(SolveError::UnverifiedBox);
        }
        let rx = box_x[i].radius();
        if rx > 0.0 {
            max_ratio = max_ratio.max(acc.radius() / rx);
        }
        k_box[i] = acc;
    }
    witness::event("c2", "krawczyk_certified");
    Ok(CertifiedBoxRoot {
        midpoint: m,
        enclosure: k_box,
        contraction_ratio: max_ratio,
    })
}

// ---------------------------------------------------------------------------
// Specialized Geometric Constrained Systems (§I.3 table)
// ---------------------------------------------------------------------------

/// Converged Curve–Surface Intersection root `C(t) = S(u, v)` (`3 × 3`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CsiRoot {
    /// Curve parameter `t`.
    pub t: f64,
    /// Surface parameters `[u, v]`.
    pub uv: [f64; 2],
    /// Converged spatial point `C(t)`.
    pub point: [f64; 3],
    /// Final gap `||C(t) - S(u, v)||`.
    pub residual: f64,
    /// Number of Newton iterations used.
    pub iterations: usize,
}

/// Solves the `3 × 3` curve–surface intersection system `C(t) - S(u, v) = 0`.
pub fn solve_csi_3x3(
    curve: &CubicCurve3,
    dag: &SurfaceDag,
    surface: SurfaceId,
    t_init: f64,
    uv_init: [f64; 2],
    tol: f64,
) -> Result<CsiRoot, SolveError> {
    let mut x = [t_init, uv_init[0], uv_init[1]];
    let mut last_res = f64::INFINITY;
    for iter in 0..16 {
        let (cp, c1, _, _) = curve.eval_jet3(x[0]);
        let sj = dag.eval_jet1(surface, [x[1], x[2]])?;
        let f = sub(cp, sj.p);
        let res = norm(f);
        last_res = res;
        if res <= tol {
            return Ok(CsiRoot {
                t: x[0],
                uv: [x[1], x[2]],
                point: cp,
                residual: res,
                iterations: iter,
            });
        }
        let jac = [
            [c1[0], -sj.du[0], -sj.dv[0]],
            [c1[1], -sj.du[1], -sj.dv[1]],
            [c1[2], -sj.du[2], -sj.dv[2]],
        ];
        let dx = solve_linear_n(jac, [-f[0], -f[1], -f[2]])?;
        x[0] += dx[0];
        x[1] += dx[1];
        x[2] += dx[2];
    }
    Err(SolveError::NonConvergent { residual: last_res })
}

/// Converged `4 × 4` SSI critical / boundary-constrained point
/// `S_0(u_0, v_0) - S_1(u_1, v_1) = 0, φ(q) = 0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SsiCriticalRoot {
    /// Converged 4-D parameters `[u_0, v_0, u_1, v_1]`.
    pub q: [f64; 4],
    /// Converged spatial point `S_0(u_0, v_0)`.
    pub point: [f64; 3],
    /// Residual norm `sqrt(||S_0 - S_1||² + φ(q)²)`.
    pub residual: f64,
}

/// Solves a `4 × 4` SSI boundary or characteristic-point system
/// `S_0(u_0, v_0) - S_1(u_1, v_1) = 0`, `phi(q) = 0` where `phi_and_grad`
/// supplies `(φ(q), ∇_q φ(q))`.
pub fn solve_ssi_critical_4x4<F>(
    dag: &SurfaceDag,
    left: SurfaceId,
    right: SurfaceId,
    q_init: [f64; 4],
    phi_and_grad: F,
    tol: f64,
) -> Result<SsiCriticalRoot, SolveError>
where
    F: Fn([f64; 4]) -> (f64, [f64; 4]),
{
    let mut q = q_init;
    let mut last_res = f64::INFINITY;
    for _ in 0..16 {
        let j0 = dag.eval_jet1(left, [q[0], q[1]])?;
        let j1 = dag.eval_jet1(right, [q[2], q[3]])?;
        let f3 = sub(j0.p, j1.p);
        let (phi, grad_phi) = phi_and_grad(q);
        let res = (dot(f3, f3) + phi * phi).sqrt();
        last_res = res;
        if res <= tol {
            return Ok(SsiCriticalRoot {
                q,
                point: j0.p,
                residual: res,
            });
        }
        let jac = [
            [j0.du[0], j0.dv[0], -j1.du[0], -j1.dv[0]],
            [j0.du[1], j0.dv[1], -j1.du[1], -j1.dv[1]],
            [j0.du[2], j0.dv[2], -j1.du[2], -j1.dv[2]],
            grad_phi,
        ];
        let dq = solve_linear_n(jac, [-f3[0], -f3[1], -f3[2], -phi])?;
        for k in 0..4 {
            q[k] += dq[k];
        }
    }
    Err(SolveError::NonConvergent { residual: last_res })
}

/// Converged 5-unknown variable-radius blend spine state `(u_0, v_0, u_1, v_1, r)`
/// solving `O_0(u_0, v_0; r) - O_1(u_1, v_1; r) = 0` and station radius law `L(x) = 0`
/// with one coordinate `fixed_idx ∈ 0..5` held fixed (`5 × 4` -> conditioned `4 × 4`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VariableRadiusState {
    /// Converged 5-D state `[u_0, v_0, u_1, v_1, r]`.
    pub state: [f64; 5],
    /// Rolling-ball center `c = S_0 + σ_0 r n_0`.
    pub center: [f64; 3],
    /// Left contact point `S_0(u_0, v_0)`.
    pub contact_left: [f64; 3],
    /// Right contact point `S_1(u_1, v_1)`.
    pub contact_right: [f64; 3],
    /// Implicit 5-D tangent `dx/dt` with `deriv[fixed_idx] == 1.0`.
    pub deriv: [f64; 5],
    /// Final residual norm.
    pub residual: f64,
}

/// Solves one station of the `5 × 4` variable-radius blend spine system:
/// - `S_0(u_0, v_0) + σ_0 r n_0(u_0, v_0) - (S_1(u_1, v_1) + σ_1 r n_1(u_1, v_1)) = 0`
/// - `L(u_0, v_0, u_1, v_1, r) = 0` (station radius law, no arc-length quadrature needed),
/// holding `state[fixed_idx]` fixed via `4 × 4` Newton and returning the exact
/// implicit continuation tangent `dx/dt`.
pub fn solve_variable_radius_step_5x4<L>(
    dag: &SurfaceDag,
    supports: (SurfaceId, SurfaceId),
    signs: (f64, f64),
    fixed_idx: usize,
    state_init: [f64; 5],
    radius_law: L,
    tol: f64,
) -> Result<VariableRadiusState, SolveError>
where
    L: Fn([f64; 5]) -> (f64, [f64; 5]),
{
    let (left, right) = supports;
    let (sign_left, sign_right) = signs;
    if fixed_idx >= 5 {
        return Err(SolveError::InvalidInput("fixed_idx must be in 0..5"));
    }
    let mut free_cols = [0usize; 4];
    let mut ptr = 0usize;
    for idx in 0..5 {
        if idx != fixed_idx {
            free_cols[ptr] = idx;
            ptr += 1;
        }
    }

    let mut x = state_init;
    let mut last_res = f64::INFINITY;
    for _ in 0..16 {
        let j0 = dag.eval_jet2(left, [x[0], x[1]])?;
        let j1 = dag.eval_jet2(right, [x[2], x[3]])?;
        let r = x[4];
        let o0 = add(j0.p, scale(j0.normal, sign_left * r));
        let o1 = add(j1.p, scale(j1.normal, sign_right * r));
        let f3 = sub(o0, o1);
        let (law_val, law_grad) = radius_law(x);
        let res = (dot(f3, f3) + law_val * law_val).sqrt();
        last_res = res;

        // Full 4x5 Jacobian columns [∂/∂u0, ∂/∂v0, ∂/∂u1, ∂/∂v1, ∂/∂r].
        let do0_du = add(j0.du, scale(j0.normal_u, sign_left * r));
        let do0_dv = add(j0.dv, scale(j0.normal_v, sign_left * r));
        let do1_du = add(j1.du, scale(j1.normal_u, sign_right * r));
        let do1_dv = add(j1.dv, scale(j1.normal_v, sign_right * r));
        let df_dr = sub(scale(j0.normal, sign_left), scale(j1.normal, sign_right));
        let full_jac = [
            [do0_du[0], do0_dv[0], -do1_du[0], -do1_dv[0], df_dr[0]],
            [do0_du[1], do0_dv[1], -do1_du[1], -do1_dv[1], df_dr[1]],
            [do0_du[2], do0_dv[2], -do1_du[2], -do1_dv[2], df_dr[2]],
            law_grad,
        ];

        let mut jac4 = [[0.0_f64; 4]; 4];
        let mut col_fixed = [0.0_f64; 4];
        for row in 0..4 {
            col_fixed[row] = full_jac[row][fixed_idx];
            for c in 0..4 {
                jac4[row][c] = full_jac[row][free_cols[c]];
            }
        }

        if res <= tol {
            let y_prime = solve_linear_n(
                jac4,
                [-col_fixed[0], -col_fixed[1], -col_fixed[2], -col_fixed[3]],
            )?;
            let mut deriv = [0.0_f64; 5];
            deriv[fixed_idx] = 1.0;
            for c in 0..4 {
                deriv[free_cols[c]] = y_prime[c];
            }
            return Ok(VariableRadiusState {
                state: x,
                center: o0,
                contact_left: j0.p,
                contact_right: j1.p,
                deriv,
                residual: res,
            });
        }

        let dx = solve_linear_n(jac4, [-f3[0], -f3[1], -f3[2], -law_val])?;
        for c in 0..4 {
            x[free_cols[c]] += dx[c];
        }
    }
    Err(SolveError::NonConvergent { residual: last_res })
}

/// Converged `6 × 6` three-support constant-radius corner (`contact3`, §I.3.2):
/// solves `O_0(u_0, v_0; r) = O_1(u_1, v_1; r) = O_2(u_2, v_2; r)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThreeSupportCorner {
    /// Converged contact parameters `[(u_0, v_0), (u_1, v_1), (u_2, v_2)]`.
    pub uvs: [[f64; 2]; 3],
    /// Rolling-ball center `c` equidistant (`r`) from all three supports.
    pub center: [f64; 3],
    /// Exact contact points `[P_0, P_1, P_2]` on the three support surfaces.
    pub contacts: [[f64; 3]; 3],
    /// Support outward unit normals at the three contacts.
    pub normals: [[f64; 3]; 3],
    /// Rolling-ball radius `r`.
    pub radius: f64,
    /// Final 6-D residual norm.
    pub residual: f64,
}

/// Solves the coupled `6 × 6` three-support rolling-ball corner system
/// `O_0 - O_1 = 0`, `O_0 - O_2 = 0` directly over three procedural surfaces in
/// [`SurfaceDag`] (shared event whose incidence is inherited by all three
/// pairwise spines in C3).
pub fn solve_three_support_corner_6x6(
    dag: &SurfaceDag,
    surfaces: [SurfaceId; 3],
    signs: [f64; 3],
    radius: f64,
    uv_init: [[f64; 2]; 3],
    tol: f64,
) -> Result<ThreeSupportCorner, SolveError> {
    if !(radius > 0.0 && radius.is_finite()) {
        return Err(SolveError::InvalidInput("corner radius must be positive"));
    }
    let mut x = [
        uv_init[0][0],
        uv_init[0][1],
        uv_init[1][0],
        uv_init[1][1],
        uv_init[2][0],
        uv_init[2][1],
    ];
    let mut last_res = f64::INFINITY;
    for _ in 0..20 {
        let j0 = dag.eval_jet2(surfaces[0], [x[0], x[1]])?;
        let j1 = dag.eval_jet2(surfaces[1], [x[2], x[3]])?;
        let j2 = dag.eval_jet2(surfaces[2], [x[4], x[5]])?;

        let o0 = add(j0.p, scale(j0.normal, signs[0] * radius));
        let o1 = add(j1.p, scale(j1.normal, signs[1] * radius));
        let o2 = add(j2.p, scale(j2.normal, signs[2] * radius));
        let f01 = sub(o0, o1);
        let f02 = sub(o0, o2);
        let res = (dot(f01, f01) + dot(f02, f02)).sqrt();
        last_res = res;

        if res <= tol {
            let center = scale(add(add(o0, o1), o2), 1.0 / 3.0);
            witness::event("c2", "contact3_solved");
            return Ok(ThreeSupportCorner {
                uvs: [[x[0], x[1]], [x[2], x[3]], [x[4], x[5]]],
                center,
                contacts: [j0.p, j1.p, j2.p],
                normals: [j0.normal, j1.normal, j2.normal],
                radius,
                residual: res,
            });
        }

        let do0_u = add(j0.du, scale(j0.normal_u, signs[0] * radius));
        let do0_v = add(j0.dv, scale(j0.normal_v, signs[0] * radius));
        let do1_u = add(j1.du, scale(j1.normal_u, signs[1] * radius));
        let do1_v = add(j1.dv, scale(j1.normal_v, signs[1] * radius));
        let do2_u = add(j2.du, scale(j2.normal_u, signs[2] * radius));
        let do2_v = add(j2.dv, scale(j2.normal_v, signs[2] * radius));

        let mut jac = [[0.0_f64; 6]; 6];
        for row in 0..3 {
            jac[row][0] = do0_u[row];
            jac[row][1] = do0_v[row];
            jac[row][2] = -do1_u[row];
            jac[row][3] = -do1_v[row];

            jac[row + 3][0] = do0_u[row];
            jac[row + 3][1] = do0_v[row];
            jac[row + 3][4] = -do2_u[row];
            jac[row + 3][5] = -do2_v[row];
        }
        let rhs = [-f01[0], -f01[1], -f01[2], -f02[0], -f02[1], -f02[2]];
        let dx = solve_linear_n(jac, rhs)?;
        for k in 0..6 {
            x[k] += dx[k];
        }
    }
    Err(SolveError::NonConvergent { residual: last_res })
}

// ---------------------------------------------------------------------------
// Residual-domain coverage accounting (§I.3 item 5)
// ---------------------------------------------------------------------------

/// Accounting record of domain coverage across certified-excluded, certified-root,
/// and unresolved residual boxes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DomainCoverage {
    /// Count of sub-boxes certified empty by interval / hull exclusion.
    pub excluded_boxes: usize,
    /// Count of sub-boxes with a unique Krawczyk-certified root.
    pub certified_boxes: usize,
    /// Count of sub-boxes left unresolved (must be zero for complete proof).
    pub unresolved_boxes: usize,
    /// Total parameter measure of unresolved boxes.
    pub unresolved_measure: f64,
}

impl DomainCoverage {
    /// True iff zero domain measure remains unresolved.
    pub fn is_complete(&self) -> bool {
        self.unresolved_boxes == 0
    }
}

// ---------------------------------------------------------------------------
// Unit Tests (C2 Constrained Solver)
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
    fn krawczyk_certifies_unique_root_of_2d_system() {
        // f(x, y) = [x^2 + y^2 - 1, x - y] -> root at (1/sqrt(2), 1/sqrt(2)).
        let r = std::f64::consts::FRAC_1_SQRT_2;
        let box_x = [
            Interval::around(r + 1.0e-4, 0.02),
            Interval::around(r - 1.0e-4, 0.02),
        ];
        let m = [box_x[0].mid(), box_x[1].mid()];
        let f_mid = [m[0] * m[0] + m[1] * m[1] - 1.0, m[0] - m[1]];
        let j_mid = [[2.0 * m[0], 2.0 * m[1]], [1.0, -1.0]];
        let j_box = [
            [
                Interval::point(2.0).mul(box_x[0]),
                Interval::point(2.0).mul(box_x[1]),
            ],
            [Interval::point(1.0), Interval::point(-1.0)],
        ];
        let cert = krawczyk_certify_n(box_x, f_mid, j_mid, j_box).must("krawczyk");
        assert!(cert.contraction_ratio < 0.2);
        assert!(r >= cert.enclosure[0].lo && r <= cert.enclosure[0].hi);
        assert!(r >= cert.enclosure[1].lo && r <= cert.enclosure[1].hi);
    }

    #[test]
    fn csi_3x3_and_ssi_critical_4x4_converge_to_machine_precision() {
        let mut dag = SurfaceDag::new();
        let sph = dag.add_analytic(AnalyticSurface::Sphere {
            center: [0.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            u_axis: [1.0, 0.0, 0.0],
            v_axis: [0.0, 1.0, 0.0],
            radius: 5.0,
            outward_radial: true,
        });
        let ray = CubicCurve3 {
            ctrl: [
                [0.0, 0.0, 0.0],
                [2.0, 2.0, 1.0],
                [4.0, 4.0, 2.0],
                [6.0, 6.0, 3.0],
            ],
        };
        let root = solve_csi_3x3(&ray, &dag, sph, 0.5, [0.7, 0.3], 1.0e-13).must("csi"); // H-3: unit test tol
        assert!(root.residual < 1.0e-12);
        assert!((norm(root.point) - 5.0).abs() < 1.0e-12);

        // 4x4 SSI critical point: intersection of z=2 plane and R=3 cylinder at x=0 (u1 = pi/2).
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
        let crit = solve_ssi_critical_4x4(
            &dag,
            pl,
            cyl,
            [0.2, 2.8, 1.4, 2.0],
            |q| (q[0], [1.0, 0.0, 0.0, 0.0]), // phi(q) = u_plane = 0
            1.0e-13,
        )
        .must("4x4 critical");
        assert!(crit.residual < 1.0e-12);
        assert!(norm(sub(crit.point, [0.0, 3.0, 2.0])) < 1.0e-12);
    }

    #[test]
    fn three_support_curved_corner_6x6_cylinder_cylinder_plane() {
        let mut dag = SurfaceDag::new();
        // Plane z = 0 (outward -z => inward offset +z), Cylinder R = 10 along Z (boss, inward offset -r),
        // Plane x = 6 (outward +x => inward offset -x).
        // Rolling ball of radius r = 2 tangent inside all 3: center at z = 2, x = 4, y = sqrt(8^2 - 4^2) = sqrt(48).
        let pl_z = dag.add_analytic(AnalyticSurface::Plane {
            origin: [0.0, 0.0, 0.0],
            normal: [0.0, 0.0, -1.0],
            u_axis: [1.0, 0.0, 0.0],
            v_axis: [0.0, 1.0, 0.0],
        });
        let cyl = dag.add_analytic(AnalyticSurface::Cylinder {
            origin: [0.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            u_axis: [1.0, 0.0, 0.0],
            v_axis: [0.0, 1.0, 0.0],
            radius: 10.0,
            outward_radial: true,
        });
        let pl_x = dag.add_analytic(AnalyticSurface::Plane {
            origin: [6.0, 0.0, 0.0],
            normal: [1.0, 0.0, 0.0],
            u_axis: [0.0, 1.0, 0.0],
            v_axis: [0.0, 0.0, 1.0],
        });

        let corner = solve_three_support_corner_6x6(
            &dag,
            [pl_z, cyl, pl_x],
            [-1.0, -1.0, -1.0],
            2.0,
            [[4.0, 6.5], [1.0, 2.0], [6.5, 2.0]],
            1.0e-13,
        )
        .must("6x6 corner");
        let expected_y = 48.0_f64.sqrt();
        assert!(corner.residual < 1.0e-12);
        assert!(norm(sub(corner.center, [4.0, expected_y, 2.0])) < 1.0e-11);
        for c in &corner.contacts {
            assert!((norm(sub(corner.center, *c)) - 2.0).abs() < 1.0e-11);
        }
    }

    #[test]
    fn variable_radius_5x4_step_solves_plane_cylinder_fillet() {
        let mut dag = SurfaceDag::new();
        // Plane z = 0 (normal +z) and vertical Cylinder R = 10 (outward radial) with variable
        // radius law r(u_cyl) = 1.0 + 0.5 * u_cyl (convex fillet in z > 0, rho > 10).
        let pl = dag.add_analytic(AnalyticSurface::Plane {
            origin: [0.0, 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            u_axis: [1.0, 0.0, 0.0],
            v_axis: [0.0, 1.0, 0.0],
        });
        let cyl = dag.add_analytic(AnalyticSurface::Cylinder {
            origin: [0.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            u_axis: [1.0, 0.0, 0.0],
            v_axis: [0.0, 1.0, 0.0],
            radius: 10.0,
            outward_radial: true,
        });
        // Fix u_cyl = state[2] = 0.8 => r = 1.4, center at ((10+1.4)*cos(0.8), (10+1.4)*sin(0.8), 1.4).
        let u_fixed = 0.8_f64;
        let st = solve_variable_radius_step_5x4(
            &dag,
            (pl, cyl),
            (1.0, 1.0),
            2,
            [7.5, 8.0, u_fixed, 1.2, 1.3],
            |s| (s[4] - (1.0 + 0.5 * s[2]), [0.0, 0.0, -0.5, 0.0, 1.0]),
            1.0e-13,
        )
        .must("5x4 step");
        assert!(st.residual < 1.0e-12);
        assert!((st.state[4] - 1.4).abs() < 1.0e-12);
        assert!((st.center[2] - 1.4).abs() < 1.0e-12);
        assert!((st.deriv[4] - 0.5).abs() < 1.0e-12, "dr/du = 0.5");
    }
}
