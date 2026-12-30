#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! M3b-2 & M3c: Unified certified cross-span regular SSI, single-authority
//! [`SeamEventLedger`] separator fallback, recursive [`RegionProof`]
//! completeness with residual span-local [`PolarSystem4`], P6 projection
//! inheritance, coupled 6×6 triple-carrier events, corridor disjointness
//! witnesses, and P8 transverse material-side transitions.
//!
//! Implements contracts **P3–P8** of `docs/MULTI_SPAN_SPLINE_CARRIERS_BUILD_SPEC.md`:
//! - **P3 (Local arc characterization):** Parameterized Krawczyk contraction
//!   (`krawczyk_param::<3>`) with affine predictor centering directly over
//!   [`CrossSpanJet1`], collapsing virtual-seam Cases A–E into one unified
//!   regular continuation primitive.
//! - **P4 (Certified gluing):** Single-authority [`SeamEventLedger`] solving
//!   iso-coordinate separators `F(axis = val, x) = 0` once via `krawczyk::<3>`
//!   and enforcing strict opposite approach signs.
//! - **P5 (Recursive completeness):** Structural [`RegionProof`] tree with
//!   explicit separation of completeness-only [`RegionProof::CoveredByTube`]
//!   (preventing N9) and residual span-local 4×4 polar exclusion (forbidding
//!   cross-span `D²` across `C¹`-only seams, preventing N5).
//! - **P6 (Projection inheritance):** Inheriting projected curve simplicity
//!   from the opposite carrier's [`InjectivityCert`] + `DeckRank::Rank0`.
//! - **P7 (Arrangement equivalence condition witness):** Pairwise
//!   [`CorridorDisjointWitness`] over projected trace tubes (honestly graded
//!   `P2Grade::FloatDecided` while `truck-evidence/src/fid/isotopy.rs` bridge
//!   lemmas remain OPEN).
//! - **P8 (Material-label integration):** Certified normal cross-product
//!   [`TransitionKind::TransverseFlip`] (rejecting tangential contacts, N11)
//!   and anchor-grade preservation (N13).

use std::collections::BTreeMap;

use super::interval::{
    krawczyk, krawczyk_param, Interval, KrawczykProof, KrawczykSystem, ParamKrawczykProof,
    ParamKrawczykSystem,
};
use truck_base::evidence::{Budget, Refusal};
use truck_certified::formal::quotient::DeckRank;
use truck_epistemics::P2Grade;

use super::carrier_spline::{
    CrossSpanJet1, InjectivityCert, ParametricContinuity, SpanIndex, SpanIntervalJet, SplineCarrier,
};
use super::float_trace::SeamEventId;
use super::nary::CarrierId;
use super::witness;

// ---------------------------------------------------------------------------
// Interval & small-matrix linear algebra helpers (zero unwrap/panic)
// ---------------------------------------------------------------------------

#[inline]
fn iv_pt(x: f64) -> Interval {
    Interval::try_from((x, x)).unwrap_or(Interval::EMPTY)
}

#[inline]
fn iv_pair(lo: f64, hi: f64) -> Option<Interval> {
    if !lo.is_finite() || !hi.is_finite() || lo > hi {
        return None;
    }
    Interval::try_from((lo, hi)).ok()
}

/// Cross product of two 3D interval vectors.
#[inline]
fn cross3_iv(a: &[Interval; 3], b: &[Interval; 3]) -> [Interval; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Dot product of two 3D interval vectors.
#[inline]
fn dot3_iv(a: &[Interval; 3], b: &[Interval; 3]) -> Interval {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Determinant of a 3×3 float matrix (row-major).
#[inline]
fn det3_f(m: &[[f64; 3]; 3]) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

/// Outward-rounded determinant of a 3×3 interval matrix (row-major).
#[inline]
fn det3_iv(m: &[[Interval; 3]; 3]) -> Interval {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

/// Float inverse of an `N × N` matrix via Gaussian elimination with partial pivoting.
fn invert_nxn<const N: usize>(mat: &[[f64; N]; N]) -> Option<[[f64; N]; N]> {
    let mut a = *mat;
    let mut inv = [[0.0_f64; N]; N];
    for (i, row) in inv.iter_mut().enumerate() {
        if let Some(slot) = row.get_mut(i) {
            *slot = 1.0;
        }
    }
    for col in 0..N {
        let mut pivot_row = col;
        let mut pivot_mag = a
            .get(col)
            .and_then(|row| row.get(col))
            .copied()
            .unwrap_or(0.0)
            .abs();
        for (r, row) in a.iter().enumerate().skip(col + 1) {
            let m = row.get(col).copied().unwrap_or(0.0).abs();
            if m > pivot_mag {
                pivot_mag = m;
                pivot_row = r;
            }
        }
        if !(pivot_mag > 1.0e-15 && pivot_mag.is_finite()) {
            return None;
        }
        if pivot_row != col {
            a.swap(col, pivot_row);
            inv.swap(col, pivot_row);
        }
        let diag = a.get(col).and_then(|row| row.get(col)).copied()?;
        if let Some(a_col) = a.get_mut(col) {
            for cell in a_col.iter_mut().skip(col) {
                *cell /= diag;
            }
        }
        if let Some(inv_col) = inv.get_mut(col) {
            for cell in inv_col.iter_mut() {
                *cell /= diag;
            }
        }
        let (a_before, a_col_rest) = a.split_at_mut(col);
        let Some((a_pivot, a_after)) = a_col_rest.split_first_mut() else {
            return None;
        };
        let (inv_before, inv_col_rest) = inv.split_at_mut(col);
        let Some((inv_pivot, inv_after)) = inv_col_rest.split_first_mut() else {
            return None;
        };
        for (a_row, inv_row) in a_before
            .iter_mut()
            .chain(a_after.iter_mut())
            .zip(inv_before.iter_mut().chain(inv_after.iter_mut()))
        {
            let factor = a_row.get(col).copied()?;
            if factor == 0.0 {
                continue;
            }
            for (dst, &src) in a_row.iter_mut().zip(a_pivot.iter()).skip(col) {
                *dst -= factor * src;
            }
            for (dst, &src) in inv_row.iter_mut().zip(inv_pivot.iter()) {
                *dst -= factor * src;
            }
        }
    }
    if inv.iter().all(|row| row.iter().all(|v| v.is_finite())) {
        Some(inv)
    } else {
        None
    }
}

/// The three remaining coordinate indices after deleting `free_axis in 0..4`.
#[inline]
fn other_three_axes(free_axis: usize) -> [usize; 3] {
    match free_axis {
        0 => [1, 2, 3],
        1 => [0, 2, 3],
        2 => [0, 1, 3],
        _ => [0, 1, 2],
    }
}

/// Reassembles a 4-element array from a `free_axis` value and the 3 dependent values.
#[inline]
fn assemble4<T: Copy>(free_axis: usize, free_val: T, dep: &[T; 3]) -> [T; 4] {
    match free_axis {
        0 => [free_val, dep[0], dep[1], dep[2]],
        1 => [dep[0], free_val, dep[1], dep[2]],
        2 => [dep[0], dep[1], free_val, dep[2]],
        _ => [dep[0], dep[1], dep[2], free_val],
    }
}

/// Extracts the 3 dependent Jacobian columns after omitting `skip_axis`
/// into 3×3 row-major form without runtime array indexing.
#[inline]
fn jac3_without_axis<T: Copy>(cols: &[[T; 3]; 4], skip_axis: usize) -> [[T; 3]; 3] {
    let [c0, c1, c2] = match skip_axis {
        0 => [cols[1], cols[2], cols[3]],
        1 => [cols[0], cols[2], cols[3]],
        2 => [cols[0], cols[1], cols[3]],
        _ => [cols[0], cols[1], cols[2]],
    };
    [
        [c0[0], c1[0], c2[0]],
        [c0[1], c1[1], c2[1]],
        [c0[2], c1[2], c2[2]],
    ]
}

/// Splits a 4-element array into `(free_val, dep[3])`.
#[inline]
fn split4<T: Copy>(free_axis: usize, all: &[T; 4]) -> (T, [T; 3]) {
    match free_axis {
        0 => (all[0], [all[1], all[2], all[3]]),
        1 => (all[1], [all[0], all[2], all[3]]),
        2 => (all[2], [all[0], all[1], all[3]]),
        _ => (all[3], [all[0], all[1], all[2]]),
    }
}

/// Evaluates the 4 Jacobian columns `[S_u, S_v, -T_s, -T_t]` of `F = S - T` in float.
type FpJacobian4Cols = ([f64; 3], [[f64; 3]; 4]);

fn f_jacobian_cols_fp(s: &SpanIndex, t: &SpanIndex, x: &[f64; 4]) -> FpJacobian4Cols {
    let (sp, su, sv) = s.eval_ders1(x[0], x[1]);
    let (tp, ts, tt) = t.eval_ders1(x[2], x[3]);
    let f = [sp.x - tp.x, sp.y - tp.y, sp.z - tp.z];
    let cols = [
        [su.x, su.y, su.z],
        [sv.x, sv.y, sv.z],
        [-ts.x, -ts.y, -ts.z],
        [-tt.x, -tt.y, -tt.z],
    ];
    (f, cols)
}

/// Computes the canonical 4D tangent null vector `tau in ker DF(x)` via signed
/// 3×3 minors: `tau_k = (-1)^k det(DF without column k)`.
pub fn tangent_null_vector_fp(cols: &[[f64; 3]; 4]) -> [f64; 4] {
    let signs = [1.0, -1.0, 1.0, -1.0];
    let mut tau = [0.0_f64; 4];
    for (k, (slot, sign)) in tau.iter_mut().zip(signs).enumerate() {
        let m = jac3_without_axis(cols, k);
        *slot = sign * det3_f(&m);
    }
    tau
}

/// Outward-rounded interval 4D tangent null vector `tau in ker [DF]` via
/// signed 3×3 interval minors of `[S_u, S_v, -T_s, -T_t]`.
fn tangent_null_vector_iv(s_jet: &CrossSpanJet1, t_jet: &CrossSpanJet1) -> [Interval; 4] {
    let cols: [[Interval; 3]; 4] = [
        s_jet.du,
        s_jet.dv,
        [-t_jet.du[0], -t_jet.du[1], -t_jet.du[2]],
        [-t_jet.dv[0], -t_jet.dv[1], -t_jet.dv[2]],
    ];
    let mut tau = [Interval::EMPTY; 4];
    for (k, slot) in tau.iter_mut().enumerate() {
        let d = det3_iv(&jac3_without_axis(&cols, k));
        *slot = if k.is_multiple_of(2) { d } else { -d };
    }
    tau
}

/// Checks whether a parameter interval strictly straddles any interior break in `breaks`.
fn interval_crosses_interior_break(iv: Interval, breaks: &[f64]) -> bool {
    let Some((_, tail)) = breaks.split_first() else {
        return false;
    };
    let Some((_, interior)) = tail.split_last() else {
        return false;
    };
    interior.iter().any(|&k| iv.inf() < k && k < iv.sup())
}

// ---------------------------------------------------------------------------
// P3 — Unified Cross-Span Regular Continuation (`ArcWitness`, `MonotoneNoLoop`)
// ---------------------------------------------------------------------------

/// Certified directional monotonicity without single-arc uniqueness (**N8**).
///
/// Explicitly distinct from [`ArcWitness`]: proving `a^T tau > 0` excludes
/// closed interior loops inside `box4`, but **never** proves that only one
/// branch passes through `box4` (e.g. `y^2 - eps^2 = 0` has two parallel
/// monotone branches!).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MonotoneNoLoop {
    /// Unit-ish test direction `a in R^4`.
    pub direction: [f64; 4],
    /// Certified strictly positive lower bound on `|a^T tau|` over `box4`.
    pub lower_bound: f64,
    /// Product domain box certified loop-free.
    pub box4: [Interval; 4],
}

/// Attempts to certify directional monotonicity (`|a^T tau| >= lower > 0`) on
/// `box4` via [`CrossSpanJet1`]. Never produces an [`ArcWitness`].
pub fn certify_monotone_no_loop(
    s: &SpanIndex,
    t: &SpanIndex,
    box4: &[Interval; 4],
    direction: [f64; 4],
) -> Option<MonotoneNoLoop> {
    let sj = s.enclose_jet1_cross_span(box4[0], box4[1])?;
    let tj = t.enclose_jet1_cross_span(box4[2], box4[3])?;
    let tau = tangent_null_vector_iv(&sj, &tj);
    let proj = direction
        .into_iter()
        .zip(tau)
        .fold(iv_pt(0.0), |acc, (d, tk)| acc + iv_pt(d) * tk);
    if proj.is_empty() || !proj.inf().is_finite() || !proj.sup().is_finite() {
        return None;
    }
    let lower = if proj.inf() > 0.0 {
        proj.inf()
    } else if proj.sup() < 0.0 {
        -proj.sup()
    } else {
        return None;
    };
    Some(MonotoneNoLoop {
        direction,
        lower_bound: lower,
        box4: *box4,
    })
}

/// Certified parameterized Krawczyk continuation payload (**P3**).
#[derive(Clone, Debug, PartialEq)]
pub struct ParamContractionWitness {
    /// Free continuation axis `0=u, 1=v, 2=s, 3=t`.
    pub free_axis: u8,
    /// Certified parameter span `[lambda_lo, lambda_hi]`.
    pub lambda_range: [f64; 2],
    /// Anchor point dependent coordinates `x0` at `lambda0`.
    pub x0: [f64; 3],
    /// Affine predictor slope `dx / dlambda`.
    pub tau_x: [f64; 3],
    /// Anchor coordinate along `free_axis`.
    pub lambda0: f64,
    /// Transverse offset half-widths `Delta = [-rho, +rho]`.
    pub delta_half_widths: [f64; 3],
    /// Certified contraction factor `||I - C [D_x F]||_inf < 1`.
    pub contraction_q: f64,
    /// Conservative 4D axis-aligned enclosing box of the certified tube.
    pub tube_box: [Interval; 4],
    /// True when `tube_box` straddles at least one interior knot line on `S` or `T`.
    pub crosses_virtual_seam: bool,
}

/// Local characterization of an SSI curve segment inside a regular neighborhood (**P3**).
#[derive(Clone, Debug, PartialEq)]
pub enum ArcWitness {
    /// Certified via [`krawczyk_param`] with affine predictor centering directly
    /// over [`CrossSpanJet1`]: proves a unique continuous regular curve graph
    /// `lambda -> x(lambda)` across `lambda_range` (including across smooth
    /// virtual knot seams, grazing seams, and 2D/4D knot corners).
    ParamContraction(Box<ParamContractionWitness>),
    /// Graded fallback: traced numerically without an interval contraction certificate.
    FloatMarched {
        /// Maximum sampled surface-separation residual `||S - T||`.
        max_residual: f64,
    },
}

impl ArcWitness {
    /// Honest epistemic grade of this arc witness (**I-3**).
    pub const fn grade(&self) -> P2Grade {
        match self {
            ArcWitness::ParamContraction(_) => P2Grade::Certified,
            ArcWitness::FloatMarched { .. } => P2Grade::FloatDecided,
        }
    }

    /// Conservative 4D tube box when certified (`None` for float-marched arcs).
    pub fn certified_tube_box(&self) -> Option<[Interval; 4]> {
        match self {
            ArcWitness::ParamContraction(witness) => Some(witness.tube_box),
            ArcWitness::FloatMarched { .. } => None,
        }
    }
}

type ParamJacobianEncl = ([[Interval; 3]; 3], [Interval; 3]);

/// Parameterized cross-span SSI system `F(x, lambda) = S(u, v) - T(s, t) = 0`
/// backed by outward-rounded [`CrossSpanJet1`].
struct CarrierParamSsi<'a> {
    s: &'a SpanIndex,
    t: &'a SpanIndex,
    free_axis: usize,
}

impl ParamKrawczykSystem<3> for CarrierParamSsi<'_> {
    fn f_anchor(&self, x0: &[f64; 3], lambda0: f64) -> [Interval; 3] {
        let p = assemble4(self.free_axis, lambda0, x0);
        let Some(sj) = self.s.enclose_jet1_cross_span(iv_pt(p[0]), iv_pt(p[1])) else {
            return [Interval::EMPTY; 3];
        };
        let Some(tj) = self.t.enclose_jet1_cross_span(iv_pt(p[2]), iv_pt(p[3])) else {
            return [Interval::EMPTY; 3];
        };
        [
            sj.value[0] - tj.value[0],
            sj.value[1] - tj.value[1],
            sj.value[2] - tj.value[2],
        ]
    }

    fn jacobian_param(&self, x_box: &[Interval; 3], lambda_iv: Interval) -> ParamJacobianEncl {
        let b4 = assemble4(self.free_axis, lambda_iv, x_box);
        let (Some(sj), Some(tj)) = (
            self.s.enclose_jet1_cross_span(b4[0], b4[1]),
            self.t.enclose_jet1_cross_span(b4[2], b4[3]),
        ) else {
            return ([[Interval::EMPTY; 3]; 3], [Interval::EMPTY; 3]);
        };
        let cols: [[Interval; 3]; 4] = [
            sj.du,
            sj.dv,
            [-tj.du[0], -tj.du[1], -tj.du[2]],
            [-tj.dv[0], -tj.dv[1], -tj.dv[2]],
        ];
        let dx = jac3_without_axis(&cols, self.free_axis);
        let (dl, _) = split4(self.free_axis, &cols);
        (dx, dl)
    }

    fn preconditioner(&self, x0: &[f64; 3], lambda0: f64) -> Option<[[f64; 3]; 3]> {
        let p = assemble4(self.free_axis, lambda0, x0);
        let (_, cols) = f_jacobian_cols_fp(self.s, self.t, &p);
        let jac = jac3_without_axis(&cols, self.free_axis);
        invert_nxn(&jac)
    }
}

/// Attempts to certify a regular cross-span SSI arc over `lambda_range` along
/// `free_axis in 0..4` centered on an affine predictor anchored at `anchor4`.
///
/// Automatically handles virtual knot crossings, grazing seams, and 2D/4D knot
/// corners in one unified mechanism via [`CrossSpanJet1`] + [`krawczyk_param`].
pub fn certify_cross_span_arc(
    s: &SpanIndex,
    t: &SpanIndex,
    free_axis: usize,
    anchor4: [f64; 4],
    lambda_range: [f64; 2],
    delta_half_widths: [f64; 3],
    budget: &mut Budget,
) -> Result<ArcWitness, Refusal> {
    if free_axis >= 4 {
        return Err(Refusal::Empty);
    }
    let Some(lambda_iv) = iv_pair(lambda_range[0], lambda_range[1]) else {
        return Err(Refusal::Empty);
    };
    let (lambda0, x0) = split4(free_axis, &anchor4);
    let (_, cols) = f_jacobian_cols_fp(s, t, &anchor4);
    let tau4 = tangent_null_vector_fp(&cols);
    let (denom, tau_dep) = split4(free_axis, &tau4);
    if !(denom.abs() > 1.0e-15 && denom.is_finite()) {
        return Err(Refusal::NumericallyUnresolved {
            spent: Budget::new(0, 0, 0),
            witness: truck_base::evidence::UnresolvedWitness::KrawczykIndeterminate,
        });
    }
    let tau_x = [tau_dep[0] / denom, tau_dep[1] / denom, tau_dep[2] / denom];
    let sys = CarrierParamSsi { s, t, free_axis };
    let out = krawczyk_param(
        &sys,
        &x0,
        &tau_x,
        lambda0,
        lambda_iv,
        &delta_half_widths,
        budget,
    )?;
    match out.value {
        ParamKrawczykProof::Unique(cert) => {
            let tube_box = assemble4(free_axis, lambda_iv, &cert.tube_box);
            let crosses_virtual_seam = interval_crosses_interior_break(tube_box[0], s.u_breaks())
                || interval_crosses_interior_break(tube_box[1], s.v_breaks())
                || interval_crosses_interior_break(tube_box[2], t.u_breaks())
                || interval_crosses_interior_break(tube_box[3], t.v_breaks());
            witness::event("m3", "krawczyk_param_ok");
            if crosses_virtual_seam {
                witness::event("m3", "cross_span_arcs");
            }
            Ok(ArcWitness::ParamContraction(Box::new(
                ParamContractionWitness {
                    free_axis: free_axis as u8,
                    lambda_range,
                    x0,
                    tau_x,
                    lambda0,
                    delta_half_widths,
                    contraction_q: cert.contraction_q,
                    tube_box,
                    crosses_virtual_seam,
                },
            )))
        }
        ParamKrawczykProof::NoRoot => Err(Refusal::Empty),
    }
}

// ---------------------------------------------------------------------------
// P4 — Single-Authority `SeamEventLedger` Separator Fallback
// ---------------------------------------------------------------------------

/// Iso-coordinate separator hyperplane `x[axis] = value` (`axis in 0..4`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IsoSeparator {
    /// Coordinate axis fixed by the separator (`0=u, 1=v, 2=s, 3=t`).
    pub axis: u8,
    /// Constant coordinate value on the separator.
    pub value: f64,
}

/// Certified root event on an iso-coordinate separator hyperplane (**P4**).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeamEvent {
    /// Canonical single-authority identity.
    pub id: SeamEventId,
    /// Separator hyperplane containing this event.
    pub separator: IsoSeparator,
    /// Certified isolation box in the 3 remaining coordinates (`KrawczykProof::Unique`).
    pub root_box3: [Interval; 3],
    /// Certified 4D isolation box (degenerate at `separator.value` on `separator.axis`).
    pub root_box4: [Interval; 4],
}

/// Certified gluing proof between two branch segments meeting at a single [`SeamEventId`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CertifiedGlue {
    /// Canonical event joining the two segments.
    pub event_id: SeamEventId,
    /// Sign of `nabla H . tau` on the incoming segment (`-1` or `+1`).
    pub incoming_sign: i8,
    /// Sign of `nabla H . tau` on the outgoing segment (`-incoming_sign`).
    pub outgoing_sign: i8,
}

/// Why separator isolation or gluing failed closed (**N1**, **N2**).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlueError {
    /// Separator root box did not certify `KrawczykProof::Unique` (e.g. N1: two
    /// distinct roots inside one box, or tangential root).
    BoxNotUnique,
    /// Separator root box was proven empty (`KrawczykProof::NoRoot`).
    NoRootOnSeparator,
    /// Referenced [`SeamEventId`] does not exist in this ledger.
    UnknownEvent,
    /// Both segments approach the separator from the same side (`sgn_in == sgn_out`, **N2**).
    SameSideApproach,
    /// Approach sign is zero / indeterminate (tangent to separator).
    IndeterminateApproachSign,
}

/// Square 3×3 system `F(axis = value, x) = 0` on an iso-coordinate separator.
struct IsoSeparatorSystem<'a> {
    s: &'a SpanIndex,
    t: &'a SpanIndex,
    sep: IsoSeparator,
}

impl KrawczykSystem<3> for IsoSeparatorSystem<'_> {
    fn f_point(&self, x: &[f64; 3]) -> [Interval; 3] {
        let p = assemble4(self.sep.axis as usize, self.sep.value, x);
        let Some(sj) = self.s.enclose_jet1_cross_span(iv_pt(p[0]), iv_pt(p[1])) else {
            return [Interval::EMPTY; 3];
        };
        let Some(tj) = self.t.enclose_jet1_cross_span(iv_pt(p[2]), iv_pt(p[3])) else {
            return [Interval::EMPTY; 3];
        };
        [
            sj.value[0] - tj.value[0],
            sj.value[1] - tj.value[1],
            sj.value[2] - tj.value[2],
        ]
    }

    fn jacobian(&self, b: &[Interval; 3]) -> [[Interval; 3]; 3] {
        let b4 = assemble4(self.sep.axis as usize, iv_pt(self.sep.value), b);
        let (Some(sj), Some(tj)) = (
            self.s.enclose_jet1_cross_span(b4[0], b4[1]),
            self.t.enclose_jet1_cross_span(b4[2], b4[3]),
        ) else {
            return [[Interval::EMPTY; 3]; 3];
        };
        let cols: [[Interval; 3]; 4] = [
            sj.du,
            sj.dv,
            [-tj.du[0], -tj.du[1], -tj.du[2]],
            [-tj.dv[0], -tj.dv[1], -tj.dv[2]],
        ];
        jac3_without_axis(&cols, self.sep.axis as usize)
    }

    fn preconditioner(&self, x: &[f64; 3]) -> Option<[[f64; 3]; 3]> {
        let p = assemble4(self.sep.axis as usize, self.sep.value, x);
        let (_, cols) = f_jacobian_cols_fp(self.s, self.t, &p);
        let jac = jac3_without_axis(&cols, self.sep.axis as usize);
        invert_nxn(&jac)
    }
}

/// Single-authority ledger for separator events (**P4**, **I-4**).
///
/// Every separator crossing is solved once via `krawczyk::<3>` on `F(axis=val, x)=0`
/// and assigned one canonical [`SeamEventId`]. Used only as a fallback on
/// adaptive subdivision walls, physical boundaries, or speed-jump `G¹` seams
/// where a single constant preconditioner cannot contract across both sides.
#[derive(Clone, Debug, Default)]
pub struct SeamEventLedger {
    next_id: u64,
    events: BTreeMap<SeamEventId, SeamEvent>,
}

impl SeamEventLedger {
    /// Creates an empty ledger.
    pub fn new() -> Self {
        Self::default()
    }

    /// Looks up a registered event by id.
    pub fn get(&self, id: SeamEventId) -> Option<&SeamEvent> {
        self.events.get(&id)
    }

    /// Number of canonical separator events recorded.
    pub fn len(&self) -> usize {
        self.events.len()
    }

    /// Whether the ledger is empty.
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// Solves and registers a unique root on `sep` inside `search_box3` in **one shot**
    /// (`budget` has 0 subdivisions allowed when certifying a caller-supplied
    /// isolation box, so a box enclosing two distinct roots immediately fails
    /// closed with [`GlueError::BoxNotUnique`] — **N1**!).
    ///
    /// If an overlapping box on the same separator already exists in the ledger,
    /// returns the existing canonical [`SeamEventId`] without minting a duplicate.
    pub fn solve_separator_one_shot(
        &mut self,
        s: &SpanIndex,
        t: &SpanIndex,
        sep: IsoSeparator,
        search_box3: [Interval; 3],
    ) -> Result<SeamEventId, GlueError> {
        if sep.axis >= 4 || !sep.value.is_finite() {
            return Err(GlueError::BoxNotUnique);
        }
        let sys = IsoSeparatorSystem { s, t, sep };
        // Zero-subdivision budget enforces that `search_box3` itself certifies
        // unique isolation (N1: a box holding 2 distinct roots must NOT certify!).
        let mut one_shot_budget = Budget::new(0, 0, 0);
        let outcome = krawczyk(&sys, &search_box3, &mut one_shot_budget);
        match outcome {
            Ok(cert) => match cert.value {
                KrawczykProof::Unique => {
                    // Reuse existing canonical id if an already-certified box on
                    // the exact same separator overlaps this unique isolation box.
                    for existing in self.events.values() {
                        if existing.separator == sep
                            && existing
                                .root_box3
                                .iter()
                                .zip(search_box3.iter())
                                .all(|(a, b)| !a.intersection(*b).is_empty())
                        {
                            return Ok(existing.id);
                        }
                    }
                    let id = SeamEventId(self.next_id);
                    self.next_id = self.next_id.saturating_add(1);
                    let root_box4 = assemble4(sep.axis as usize, iv_pt(sep.value), &search_box3);
                    self.events.insert(
                        id,
                        SeamEvent {
                            id,
                            separator: sep,
                            root_box3: search_box3,
                            root_box4,
                        },
                    );
                    witness::event("m3", "seam_splits_fallback");
                    Ok(id)
                }
                KrawczykProof::NoRoot => Err(GlueError::NoRootOnSeparator),
            },
            Err(_) => Err(GlueError::BoxNotUnique),
        }
    }

    /// Validates gluing two segments meeting at `event_id` (**P4**, **N2**).
    ///
    /// Requires `event_id` to exist in this ledger and the incoming/outgoing
    /// approach signs `sgn(nabla H . tau)` to be nonzero and strictly opposite.
    pub fn verify_gluing(
        &self,
        event_id: SeamEventId,
        incoming_sign: i8,
        outgoing_sign: i8,
    ) -> Result<CertifiedGlue, GlueError> {
        if !self.events.contains_key(&event_id) {
            return Err(GlueError::UnknownEvent);
        }
        let s_in = incoming_sign.signum();
        let s_out = outgoing_sign.signum();
        if s_in == 0 || s_out == 0 {
            return Err(GlueError::IndeterminateApproachSign);
        }
        if s_in == s_out {
            return Err(GlueError::SameSideApproach);
        }
        Ok(CertifiedGlue {
            event_id,
            incoming_sign: s_in,
            outgoing_sign: s_out,
        })
    }
}

// ---------------------------------------------------------------------------
// P5 — Recursive Completeness (`RegionProof`) & Span-Local `PolarSystem4`
// ---------------------------------------------------------------------------

/// Why a product cell was proven empty of intersections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmptyReason {
    /// Span-BVH AABB or conservative `FaceSlab` separation.
    SpanBvhDisjoint,
    /// Cross-span Bernstein convex-hull separation (`0 not in [S - T]`).
    BernsteinHullSeparated,
    /// `krawczyk` or `krawczyk_param` returned `NoRoot`.
    KrawczykNoRoot,
    /// Span-local `PolarSystem4` proved no interior closed loop exists.
    PolarNoLoop,
}

/// Structural recursive completeness tree over a 4D product box (**P5**).
#[derive(Clone, Debug, PartialEq)]
pub enum RegionProof {
    /// Proven empty of SSI roots.
    Empty {
        /// Covered 4D cell.
        box4: [Interval; 4],
        /// Exclusion mechanism.
        reason: EmptyReason,
    },
    /// Contains a characterized SSI arc segment.
    Arc {
        /// Covered 4D cell.
        box4: [Interval; 4],
        /// Canonical arc identifier.
        arc_id: u64,
        /// Arc characterization witness.
        witness: ArcWitness,
    },
    /// **Completeness only (**N9**):** cell `box4` lies strictly inside the
    /// certified contraction neighborhood of `arc_id`, proving no undiscovered
    /// branches exist in `box4` without asserting single-arc leaf topology
    /// (since the arc may re-enter `box4` without explicit clipping).
    CoveredByTube {
        /// Covered 4D cell.
        box4: [Interval; 4],
        /// Certified arc whose tube covers `box4`.
        arc_id: u64,
    },
    /// Exact subdivision of `box4` into child proofs whose union covers `box4`.
    Split {
        /// Parent 4D cell.
        box4: [Interval; 4],
        /// Child sub-proofs (must cover `box4` with zero uncovered gaps).
        children: Vec<RegionProof>,
    },
    /// Known non-regular / singular locus (e.g. tangential kiss N11, saddle N12).
    Exceptional {
        /// Covered 4D cell.
        box4: [Interval; 4],
        /// Diagnostic tag.
        detail: &'static str,
    },
    /// Unresolved residual cell (e.g. budget exhaustion, **N3**).
    Unresolved {
        /// Unresolved 4D cell.
        box4: [Interval; 4],
        /// Diagnostic tag.
        detail: &'static str,
    },
}

/// Verdict of validating a [`RegionProof`] tree against a target 4D domain (**P5**, **N3**).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompletenessVerdict {
    /// Every point of `target_box` is accounted for by certified `Empty`,
    /// certified `Arc(ParamContraction)`, or verified `CoveredByTube` leaves
    /// with zero uncovered gaps or unresolved cells.
    CertifiedComplete,
    /// Domain coverage is incomplete, contains an unresolved/exceptional/float
    /// leaf, or has an unverified tube claim (**N3**, **N9**).
    Incomplete {
        /// Count of failed / uncovered / unresolved obligations.
        defects: usize,
    },
}

impl CompletenessVerdict {
    /// Honest epistemic grade (**I-3**).
    pub const fn grade(self) -> P2Grade {
        match self {
            CompletenessVerdict::CertifiedComplete => P2Grade::Certified,
            CompletenessVerdict::Incomplete { .. } => P2Grade::FloatDecided,
        }
    }
}

/// Checks whether box `inner` is contained in box `outer` (all 4 axes).
fn box4_subset(inner: &[Interval; 4], outer: &[Interval; 4]) -> bool {
    inner
        .iter()
        .zip(outer.iter())
        .all(|(a, b)| !a.is_empty() && !b.is_empty() && a.inf() >= b.inf() && a.sup() <= b.sup())
}

/// Checks whether a set of child boxes forms an exact axis-aligned partition
/// (or valid cover) of `parent` along one split axis (supporting 2-way or k-way
/// axis splits with zero uncovered gaps).
fn children_cover_parent(parent: &[Interval; 4], children: &[&[Interval; 4]]) -> bool {
    if children.is_empty() {
        return false;
    }
    // Check if there is a split axis `ax` where all children match `parent` on
    // the other 3 axes and their sorted intervals on `ax` cover `[parent[ax].inf(), parent[ax].sup()]`
    // without gaps.
    for (ax, &parent_ax) in parent.iter().enumerate() {
        let others_match = children.iter().all(|c| {
            c.iter()
                .zip(parent)
                .enumerate()
                .all(|(k, (ck, pk))| k == ax || (ck.inf() <= pk.inf() && ck.sup() >= pk.sup()))
        });
        if !others_match {
            continue;
        }
        let mut segs: Vec<(f64, f64)> = children
            .iter()
            .filter_map(|c| c.get(ax).map(|iv| (iv.inf(), iv.sup())))
            .collect();
        segs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let Some(&(first_lo, first_hi)) = segs.first() else {
            continue;
        };
        if first_lo > parent_ax.inf() {
            continue;
        }
        let mut reach = first_hi;
        let mut gap = false;
        for &(lo, hi) in segs.iter().skip(1) {
            if lo > reach {
                gap = true;
                break;
            }
            if hi > reach {
                reach = hi;
            }
        }
        if !gap && reach >= parent_ax.sup() {
            return true;
        }
    }
    false
}

impl RegionProof {
    /// Returns the 4D box associated with this node.
    pub fn box4(&self) -> &[Interval; 4] {
        match self {
            RegionProof::Empty { box4, .. }
            | RegionProof::Arc { box4, .. }
            | RegionProof::CoveredByTube { box4, .. }
            | RegionProof::Split { box4, .. }
            | RegionProof::Exceptional { box4, .. }
            | RegionProof::Unresolved { box4, .. } => box4,
        }
    }

    /// Whether this leaf alone asserts single-arc leaf topology (**N9**:
    /// `CoveredByTube` returns `false` because it discharges completeness ONLY!).
    pub fn asserts_single_arc_leaf_topology(&self) -> bool {
        matches!(
            self,
            RegionProof::Arc {
                witness: ArcWitness::ParamContraction(_),
                ..
            }
        )
    }

    /// Independently validates recursive completeness of this tree over
    /// `target_box`, given the table of certified `(arc_id, tube_box)` pairs (**P5**, **N3**, **N9**).
    pub fn completeness_verdict(
        &self,
        target_box: &[Interval; 4],
        certified_tubes: &[(u64, [Interval; 4])],
    ) -> CompletenessVerdict {
        if !box4_subset(target_box, self.box4()) {
            return CompletenessVerdict::Incomplete { defects: 1 };
        }
        let defects = self.count_defects(certified_tubes);
        if defects == 0 {
            CompletenessVerdict::CertifiedComplete
        } else {
            CompletenessVerdict::Incomplete { defects }
        }
    }

    fn count_defects(&self, certified_tubes: &[(u64, [Interval; 4])]) -> usize {
        match self {
            RegionProof::Empty { .. } => 0,
            RegionProof::Arc { witness, .. } => match witness {
                ArcWitness::ParamContraction(_) => 0,
                ArcWitness::FloatMarched { .. } => 1,
            },
            RegionProof::CoveredByTube { box4, arc_id } => {
                let covered = certified_tubes
                    .iter()
                    .any(|(id, tube)| id == arc_id && box4_subset(box4, tube));
                if covered {
                    0
                } else {
                    1
                }
            }
            RegionProof::Split { box4, children } => {
                let child_boxes: Vec<&[Interval; 4]> = children.iter().map(Self::box4).collect();
                let cover_defect = usize::from(!children_cover_parent(box4, &child_boxes));
                cover_defect
                    + children
                        .iter()
                        .map(|c| c.count_defects(certified_tubes))
                        .sum::<usize>()
            }
            RegionProof::Exceptional { .. } | RegionProof::Unresolved { .. } => 1,
        }
    }
}

/// Refusal reasons for residual span-local `PolarSystem4` (**N5**).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PolarRefusal {
    /// Query box straddles an interior knot seam with `ParametricContinuity::BasisC0`
    /// or `BasisCk { order: 1 }`, where second derivatives `D²F` may jump (**N5**).
    UnsmoothSecondDerivative,
    /// Query box straddles a span boundary; caller must split at knot lines so
    /// `SpanIntervalJet` executes span-locally.
    CrossSpanQuery,
    /// Invalid or out-of-domain query box / missing `SpanIndex`.
    InvalidDomain,
    /// `krawczyk::<4>` could not resolve the polar system within budget.
    KrawczykUnresolved,
}

/// Checks if `iv` strictly crosses any interior knot in `knots` whose
/// `ParametricContinuity` is `< C²` (`BasisC0` or `BasisCk { order: 1 }`).
fn crosses_unsmooth_d2_seam(
    iv: Interval,
    knots: &[f64],
    continuity: &[ParametricContinuity],
) -> bool {
    for (&k, &c) in knots.iter().zip(continuity.iter()) {
        if iv.inf() < k && k < iv.sup() {
            let d2_smooth = matches!(c, ParametricContinuity::BasisCk { order } if order >= 2);
            if !d2_smooth {
                return true;
            }
        }
    }
    false
}

/// Locates a unique span index `i` such that `[breaks[i], breaks[i+1]]` contains
/// the entire interval `iv`; returns `None` if `iv` crosses a knot boundary.
fn single_span_containing(iv: Interval, breaks: &[f64]) -> Option<usize> {
    breaks
        .iter()
        .zip(breaks.iter().skip(1))
        .position(|(&a, &b)| iv.inf() >= a && iv.sup() <= b)
}

/// Maps a global sub-interval inside `[span_lo, span_hi]` to span-local `[0, 1]`.
fn to_local_iv(iv: Interval, span_lo: f64, span_hi: f64) -> Option<Interval> {
    let h = span_hi - span_lo;
    if !(h > 0.0 && h.is_finite()) {
        return None;
    }
    let a = ((iv.inf() - span_lo) / h).clamp(0.0, 1.0);
    let b = ((iv.sup() - span_lo) / h).clamp(0.0, 1.0);
    iv_pair(a.min(b), a.max(b))
}

/// Span-local 4×4 polar-augmented Krawczyk system `P(x) = (F(x), det(DF_{!=free}(x)))`
/// backed by outward-rounded [`SpanIntervalJet`] (Theorem E / P5).
struct CarrierPolarSystem4<'a> {
    s: &'a SpanIndex,
    t: &'a SpanIndex,
    s_span: (usize, usize),
    t_span: (usize, usize),
    free_axis: usize,
}

impl CarrierPolarSystem4<'_> {
    fn jets(&self, b: &[Interval; 4]) -> Option<(SpanIntervalJet, SpanIntervalJet)> {
        let (iu_s, iv_s) = self.s_span;
        let (iu_t, iv_t) = self.t_span;
        let su_b = self.s.u_breaks();
        let sv_b = self.s.v_breaks();
        let tu_b = self.t.u_breaks();
        let tv_b = self.t.v_breaks();
        let s_u = su_b
            .get(iu_s)
            .zip(su_b.get(iu_s + 1))
            .and_then(|(&lo, &hi)| to_local_iv(b[0], lo, hi))?;
        let s_v = sv_b
            .get(iv_s)
            .zip(sv_b.get(iv_s + 1))
            .and_then(|(&lo, &hi)| to_local_iv(b[1], lo, hi))?;
        let t_u = tu_b
            .get(iu_t)
            .zip(tu_b.get(iu_t + 1))
            .and_then(|(&lo, &hi)| to_local_iv(b[2], lo, hi))?;
        let t_v = tv_b
            .get(iv_t)
            .zip(tv_b.get(iv_t + 1))
            .and_then(|(&lo, &hi)| to_local_iv(b[3], lo, hi))?;
        let sj = self.s.interval_jet(iu_s, iv_s, s_u, s_v)?;
        let tj = self.t.interval_jet(iu_t, iv_t, t_u, t_v)?;
        Some((sj, tj))
    }

    /// Interval derivative `∂/∂x_k (col_c)` of Jacobian column `c` (`0..4`) w.r.t. `x_k` (`0..4`).
    fn second_col_iv(
        sj: &SpanIntervalJet,
        tj: &SpanIntervalJet,
        col: usize,
        wrt: usize,
    ) -> [Interval; 3] {
        let zero = [iv_pt(0.0); 3];
        match (col, wrt) {
            (0, 0) => sj.duu,
            (0, 1) | (1, 0) => sj.duv,
            (1, 1) => sj.dvv,
            (2, 2) => [-tj.duu[0], -tj.duu[1], -tj.duu[2]],
            (2, 3) | (3, 2) => [-tj.duv[0], -tj.duv[1], -tj.duv[2]],
            (3, 3) => [-tj.dvv[0], -tj.dvv[1], -tj.dvv[2]],
            _ => zero,
        }
    }

    /// Float derivative `∂/∂x_k (col_c)` at point `x`.
    fn second_col_fp(&self, x: &[f64; 4], col: usize, wrt: usize) -> [f64; 3] {
        match (col, wrt) {
            (0, 0) => {
                let v = self.s.eval_ders2(x[0], x[1]).3;
                [v.x, v.y, v.z]
            }
            (0, 1) | (1, 0) => {
                let v = self.s.eval_ders2(x[0], x[1]).4;
                [v.x, v.y, v.z]
            }
            (1, 1) => {
                let v = self.s.eval_ders2(x[0], x[1]).5;
                [v.x, v.y, v.z]
            }
            (2, 2) => {
                let v = self.t.eval_ders2(x[2], x[3]).3;
                [-v.x, -v.y, -v.z]
            }
            (2, 3) | (3, 2) => {
                let v = self.t.eval_ders2(x[2], x[3]).4;
                [-v.x, -v.y, -v.z]
            }
            (3, 3) => {
                let v = self.t.eval_ders2(x[2], x[3]).5;
                [-v.x, -v.y, -v.z]
            }
            _ => [0.0; 3],
        }
    }
}

impl KrawczykSystem<4> for CarrierPolarSystem4<'_> {
    fn f_point(&self, x: &[f64; 4]) -> [Interval; 4] {
        let pt_box = [iv_pt(x[0]), iv_pt(x[1]), iv_pt(x[2]), iv_pt(x[3])];
        let Some((sj, tj)) = self.jets(&pt_box) else {
            return [Interval::EMPTY; 4];
        };
        let cols: [[Interval; 3]; 4] = [
            sj.du,
            sj.dv,
            [-tj.du[0], -tj.du[1], -tj.du[2]],
            [-tj.dv[0], -tj.dv[1], -tj.dv[2]],
        ];
        let minor = jac3_without_axis(&cols, self.free_axis);
        [
            sj.value[0] - tj.value[0],
            sj.value[1] - tj.value[1],
            sj.value[2] - tj.value[2],
            det3_iv(&minor),
        ]
    }

    fn jacobian(&self, b: &[Interval; 4]) -> [[Interval; 4]; 4] {
        let Some((sj, tj)) = self.jets(b) else {
            return [[Interval::EMPTY; 4]; 4];
        };
        let cols: [[Interval; 3]; 4] = [
            sj.du,
            sj.dv,
            [-tj.du[0], -tj.du[1], -tj.du[2]],
            [-tj.dv[0], -tj.dv[1], -tj.dv[2]],
        ];
        let [o0, o1, o2] = other_three_axes(self.free_axis);
        let (_, [c0, c1, c2]) = split4(self.free_axis, &cols);
        // Derivative of det([c0, c1, c2]) w.r.t. x_k is
        // det([dc0/dx_k, c1, c2]) + det([c0, dc1/dx_k, c2]) + det([c0, c1, dc2/dx_k]).
        let mut grad_polar = [iv_pt(0.0); 4];
        for (k, slot) in grad_polar.iter_mut().enumerate() {
            let dc0 = Self::second_col_iv(&sj, &tj, o0, k);
            let dc1 = Self::second_col_iv(&sj, &tj, o1, k);
            let dc2 = Self::second_col_iv(&sj, &tj, o2, k);
            let m0 = [
                [dc0[0], c1[0], c2[0]],
                [dc0[1], c1[1], c2[1]],
                [dc0[2], c1[2], c2[2]],
            ];
            let m1 = [
                [c0[0], dc1[0], c2[0]],
                [c0[1], dc1[1], c2[1]],
                [c0[2], dc1[2], c2[2]],
            ];
            let m2 = [
                [c0[0], c1[0], dc2[0]],
                [c0[1], c1[1], dc2[1]],
                [c0[2], c1[2], dc2[2]],
            ];
            *slot = det3_iv(&m0) + det3_iv(&m1) + det3_iv(&m2);
        }
        [
            [cols[0][0], cols[1][0], cols[2][0], cols[3][0]],
            [cols[0][1], cols[1][1], cols[2][1], cols[3][1]],
            [cols[0][2], cols[1][2], cols[2][2], cols[3][2]],
            grad_polar,
        ]
    }

    fn preconditioner(&self, x: &[f64; 4]) -> Option<[[f64; 4]; 4]> {
        let (_, cols) = f_jacobian_cols_fp(self.s, self.t, x);
        let [o0, o1, o2] = other_three_axes(self.free_axis);
        let (_, [c0, c1, c2]) = split4(self.free_axis, &cols);
        let mut grad_polar = [0.0_f64; 4];
        for (k, slot) in grad_polar.iter_mut().enumerate() {
            let dc0 = self.second_col_fp(x, o0, k);
            let dc1 = self.second_col_fp(x, o1, k);
            let dc2 = self.second_col_fp(x, o2, k);
            let m0 = [
                [dc0[0], c1[0], c2[0]],
                [dc0[1], c1[1], c2[1]],
                [dc0[2], c1[2], c2[2]],
            ];
            let m1 = [
                [c0[0], dc1[0], c2[0]],
                [c0[1], dc1[1], c2[1]],
                [c0[2], dc1[2], c2[2]],
            ];
            let m2 = [
                [c0[0], c1[0], dc2[0]],
                [c0[1], c1[1], dc2[1]],
                [c0[2], c1[2], dc2[2]],
            ];
            *slot = det3_f(&m0) + det3_f(&m1) + det3_f(&m2);
        }
        let jac = [
            [cols[0][0], cols[1][0], cols[2][0], cols[3][0]],
            [cols[0][1], cols[1][1], cols[2][1], cols[3][1]],
            [cols[0][2], cols[1][2], cols[2][2], cols[3][2]],
            grad_polar,
        ];
        invert_nxn(&jac)
    }
}

/// Residual span-local `PolarSystem4` (Theorem E / P5): tests whether `box4`
/// contains a polar point (`F = 0` and `det(DF_{!=free}) = 0`).
///
/// - **N5 guard:** refuses [`PolarRefusal::UnsmoothSecondDerivative`] if `box4`
///   crosses any interior knot seam with `BasisC0` or `BasisCk { order: 1 }`.
/// - Enforces single-span scoping (`PolarRefusal::CrossSpanQuery` if `box4`
///   crosses a span boundary).
/// - Returns `Ok(KrawczykProof::NoRoot)` when proven free of interior closed
///   loops along `free_axis`, or `Ok(KrawczykProof::Unique)` when a unique
///   polar extremum (such as a loop turning point) is isolated inside `box4`.
pub fn certify_span_polar_no_loop(
    s_carrier: &SplineCarrier,
    t_carrier: &SplineCarrier,
    box4: &[Interval; 4],
    free_axis: usize,
    budget: &mut Budget,
) -> Result<KrawczykProof, PolarRefusal> {
    if free_axis >= 4 {
        return Err(PolarRefusal::InvalidDomain);
    }
    if crosses_unsmooth_d2_seam(box4[0], &s_carrier.u_knots, &s_carrier.u_parametric)
        || crosses_unsmooth_d2_seam(box4[1], &s_carrier.v_knots, &s_carrier.v_parametric)
        || crosses_unsmooth_d2_seam(box4[2], &t_carrier.u_knots, &t_carrier.u_parametric)
        || crosses_unsmooth_d2_seam(box4[3], &t_carrier.v_knots, &t_carrier.v_parametric)
    {
        return Err(PolarRefusal::UnsmoothSecondDerivative);
    }
    let (Some(s_idx), Some(t_idx)) = (s_carrier.span_index(), t_carrier.span_index()) else {
        return Err(PolarRefusal::InvalidDomain);
    };
    let (Some(iu_s), Some(iv_s), Some(iu_t), Some(iv_t)) = (
        single_span_containing(box4[0], s_idx.u_breaks()),
        single_span_containing(box4[1], s_idx.v_breaks()),
        single_span_containing(box4[2], t_idx.u_breaks()),
        single_span_containing(box4[3], t_idx.v_breaks()),
    ) else {
        return Err(PolarRefusal::CrossSpanQuery);
    };
    witness::event("m3", "polar_residual_calls");
    let sys = CarrierPolarSystem4 {
        s: s_idx,
        t: t_idx,
        s_span: (iu_s, iv_s),
        t_span: (iu_t, iv_t),
        free_axis,
    };
    krawczyk(&sys, box4, budget)
        .map(|cert| cert.value)
        .map_err(|_| PolarRefusal::KrawczykUnresolved)
}

// ---------------------------------------------------------------------------
// P6 — Projection Inheritance from Opposite Carrier's InjectivityCert (M3c)
// ---------------------------------------------------------------------------

/// Result of discharging projected SSI curve simplicity in carrier `S`'s UV
/// domain by inheriting injectivity from the opposite carrier `T` (**P6**).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ProjectionEmbeddingCert {
    /// Opposite carrier `T` has `DeckRank::Rank0` and a certified global
    /// [`InjectivityCert`] on its convex domain, so `pi_S|_Z` is automatically
    /// an embedding with zero self-intersection checks needed.
    InheritedFromOppositeInjectivity {
        /// Opposite carrier whose injectivity discharges the projection proof.
        opposite_carrier: CarrierId,
        /// The upstream injectivity certificate consumed.
        cert: InjectivityCert,
    },
    /// Opposite carrier is periodic (`DeckRank != Rank0`) or lacks a global
    /// injectivity certificate; projection embedding stays unverified.
    Unverified,
}

impl ProjectionEmbeddingCert {
    /// Honest epistemic grade (**I-3**).
    pub const fn grade(&self) -> P2Grade {
        match self {
            ProjectionEmbeddingCert::InheritedFromOppositeInjectivity { .. } => P2Grade::Certified,
            ProjectionEmbeddingCert::Unverified => P2Grade::FloatDecided,
        }
    }
}

/// Evaluates contract **P6** for projecting `Z_{S,T}` into carrier `S`'s
/// parameter domain using opposite carrier `T`'s cached [`InjectivityCert`].
pub fn certify_projection_embedding(opposite_carrier: &SplineCarrier) -> ProjectionEmbeddingCert {
    if opposite_carrier.deck_rank != DeckRank::Rank0 {
        return ProjectionEmbeddingCert::Unverified;
    }
    let cert = opposite_carrier.certify_injectivity();
    if cert.is_certified() {
        witness::event("m3", "injectivity_certified");
        ProjectionEmbeddingCert::InheritedFromOppositeInjectivity {
            opposite_carrier: opposite_carrier.id,
            cert,
        }
    } else {
        ProjectionEmbeddingCert::Unverified
    }
}

// ---------------------------------------------------------------------------
// M3c — Coupled 6×6 Triple-Carrier Event Certification (`krawczyk::<6>`)
// ---------------------------------------------------------------------------

/// Coupled 6×6 triple-surface intersection system
/// `(S(u, v) - T(s, t), S(u, v) - R(a, b)) = 0` over [`CrossSpanJet1`].
struct TripleCarrierSystem<'a> {
    s: &'a SpanIndex,
    t: &'a SpanIndex,
    r: &'a SpanIndex,
}

impl KrawczykSystem<6> for TripleCarrierSystem<'_> {
    fn f_point(&self, x: &[f64; 6]) -> [Interval; 6] {
        let (Some(sj), Some(tj), Some(rj)) = (
            self.s.enclose_jet1_cross_span(iv_pt(x[0]), iv_pt(x[1])),
            self.t.enclose_jet1_cross_span(iv_pt(x[2]), iv_pt(x[3])),
            self.r.enclose_jet1_cross_span(iv_pt(x[4]), iv_pt(x[5])),
        ) else {
            return [Interval::EMPTY; 6];
        };
        [
            sj.value[0] - tj.value[0],
            sj.value[1] - tj.value[1],
            sj.value[2] - tj.value[2],
            sj.value[0] - rj.value[0],
            sj.value[1] - rj.value[1],
            sj.value[2] - rj.value[2],
        ]
    }

    fn jacobian(&self, b: &[Interval; 6]) -> [[Interval; 6]; 6] {
        let (Some(sj), Some(tj), Some(rj)) = (
            self.s.enclose_jet1_cross_span(b[0], b[1]),
            self.t.enclose_jet1_cross_span(b[2], b[3]),
            self.r.enclose_jet1_cross_span(b[4], b[5]),
        ) else {
            return [[Interval::EMPTY; 6]; 6];
        };
        let z = iv_pt(0.0);
        [
            [sj.du[0], sj.dv[0], -tj.du[0], -tj.dv[0], z, z],
            [sj.du[1], sj.dv[1], -tj.du[1], -tj.dv[1], z, z],
            [sj.du[2], sj.dv[2], -tj.du[2], -tj.dv[2], z, z],
            [sj.du[0], sj.dv[0], z, z, -rj.du[0], -rj.dv[0]],
            [sj.du[1], sj.dv[1], z, z, -rj.du[1], -rj.dv[1]],
            [sj.du[2], sj.dv[2], z, z, -rj.du[2], -rj.dv[2]],
        ]
    }

    fn preconditioner(&self, x: &[f64; 6]) -> Option<[[f64; 6]; 6]> {
        let (_, su, sv) = self.s.eval_ders1(x[0], x[1]);
        let (_, ts, tt) = self.t.eval_ders1(x[2], x[3]);
        let (_, ra, rb) = self.r.eval_ders1(x[4], x[5]);
        let jac = [
            [su.x, sv.x, -ts.x, -tt.x, 0.0, 0.0],
            [su.y, sv.y, -ts.y, -tt.y, 0.0, 0.0],
            [su.z, sv.z, -ts.z, -tt.z, 0.0, 0.0],
            [su.x, sv.x, 0.0, 0.0, -ra.x, -rb.x],
            [su.y, sv.y, 0.0, 0.0, -ra.y, -rb.y],
            [su.z, sv.z, 0.0, 0.0, -ra.z, -rb.z],
        ];
        invert_nxn(&jac)
    }
}

/// Certified triple-carrier intersection root emitted from coupled 6×6 `krawczyk::<6>`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CertifiedTripleEvent {
    /// Certified 6D isolation box `[u, v, s, t, a, b]`.
    pub box6: [Interval; 6],
    /// Midpoint estimate `[u, v, s, t, a, b]`.
    pub midpoint: [f64; 6],
}

/// Certifies a unique transverse triple-carrier intersection point of `(S, T, R)`
/// inside `box6` using coupled `krawczyk::<6>` directly over [`CrossSpanJet1`].
///
/// Works seamlessly even when the triple point lies on or near interior virtual
/// knot seams of any of the three multi-span carriers.
pub fn certify_triple_carrier_root(
    s: &SpanIndex,
    t: &SpanIndex,
    r: &SpanIndex,
    box6: &[Interval; 6],
    budget: &mut Budget,
) -> Result<CertifiedTripleEvent, Refusal> {
    let sys = TripleCarrierSystem { s, t, r };
    let out = krawczyk(&sys, box6, budget)?;
    match out.value {
        KrawczykProof::Unique => {
            witness::event("m3", "triple_6x6_certified");
            let midpoint = [
                0.5 * (box6[0].inf() + box6[0].sup()),
                0.5 * (box6[1].inf() + box6[1].sup()),
                0.5 * (box6[2].inf() + box6[2].sup()),
                0.5 * (box6[3].inf() + box6[3].sup()),
                0.5 * (box6[4].inf() + box6[4].sup()),
                0.5 * (box6[5].inf() + box6[5].sup()),
            ];
            Ok(CertifiedTripleEvent {
                box6: *box6,
                midpoint,
            })
        }
        KrawczykProof::NoRoot => Err(Refusal::Empty),
    }
}

// ---------------------------------------------------------------------------
// P7 — Corridor Disjointness Witness feeding `PlanarDcel` (M3c, N10)
// ---------------------------------------------------------------------------

/// A projected 2D polyline curve with a conservative corridor half-width
/// (e.g. from `arrangement::trace_tube`).
#[derive(Clone, Debug, PartialEq)]
pub struct TraceCorridor {
    /// Canonical arc/trace id.
    pub arc_id: u64,
    /// Polyline vertices in global carrier UV space.
    pub points: Vec<[f64; 2]>,
    /// Conservative half-width around the polyline.
    pub half_width: f64,
}

/// Pairwise corridor disjointness verdict (**P7**, **N10**).
///
/// **Honest grading (I-3):** Because the formal ambient-isotopy bridge lemmas in
/// `truck-evidence/src/fid/isotopy.rs` remain OPEN, even a passing corridor
/// disjointness check is graded [`P2Grade::FloatDecided`] as a *condition
/// witness*, never [`P2Grade::Certified`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CorridorDisjointWitness {
    /// Every pair of non-endpoint segments from distinct corridors has strict
    /// clearance `min_clearance > 0` beyond `w_a + w_b`.
    DisjointConditionMet {
        /// Minimum positive clearance `dist(seg_a, seg_b) - (w_a + w_b)`.
        min_clearance: f64,
    },
    /// At least two distinct corridors overlap (or touch within their half-widths),
    /// so spurious chord crossings cannot be ruled out (**N10**).
    CorridorsOverlap {
        /// First overlapping corridor id.
        arc_a: u64,
        /// Second overlapping corridor id.
        arc_b: u64,
        /// Signed clearance (`<= 0.0`).
        clearance: f64,
    },
}

impl CorridorDisjointWitness {
    /// Honest epistemic grade (**I-3**): always `FloatDecided` while
    /// `fid/isotopy.rs` remains OPEN.
    pub const fn grade(&self) -> P2Grade {
        P2Grade::FloatDecided
    }

    /// Whether the corridor disjointness condition passed.
    pub const fn is_disjoint(&self) -> bool {
        matches!(self, CorridorDisjointWitness::DisjointConditionMet { .. })
    }
}

/// Exact 2D Euclidean distance between closed segments `[a0, a1]` and `[b0, b1]`.
fn segment_distance_2d(a0: [f64; 2], a1: [f64; 2], b0: [f64; 2], b1: [f64; 2]) -> f64 {
    let orient = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| -> f64 {
        (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    };
    let on_box = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| -> bool {
        r[0] >= p[0].min(q[0])
            && r[0] <= p[0].max(q[0])
            && r[1] >= p[1].min(q[1])
            && r[1] <= p[1].max(q[1])
    };
    let o1 = orient(a0, a1, b0);
    let o2 = orient(a0, a1, b1);
    let o3 = orient(b0, b1, a0);
    let o4 = orient(b0, b1, a1);
    if (o1 * o2 < 0.0 && o3 * o4 < 0.0)
        || (o1 == 0.0 && on_box(a0, a1, b0))
        || (o2 == 0.0 && on_box(a0, a1, b1))
        || (o3 == 0.0 && on_box(b0, b1, a0))
        || (o4 == 0.0 && on_box(b0, b1, a1))
    {
        return 0.0;
    }
    let pt_seg = |p: [f64; 2], s0: [f64; 2], s1: [f64; 2]| -> f64 {
        let dx = s1[0] - s0[0];
        let dy = s1[1] - s0[1];
        let len2 = dx * dx + dy * dy;
        let t = if len2 > 0.0 {
            (((p[0] - s0[0]) * dx + (p[1] - s0[1]) * dy) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let qx = s0[0] + t * dx;
        let qy = s0[1] + t * dy;
        ((p[0] - qx).powi(2) + (p[1] - qy).powi(2)).sqrt()
    };
    pt_seg(a0, b0, b1)
        .min(pt_seg(a1, b0, b1))
        .min(pt_seg(b0, a0, a1))
        .min(pt_seg(b1, a0, a1))
}

/// Checks pairwise disjointness of projected trace corridors (**P7**, **N10**).
///
/// Rejects overlapping corridors (including individually monotone polylines
/// whose chords cross inside overlapping tubes, **N10**) and emits
/// `m3.corridor_disjoint_ok` when every distinct corridor pair has strictly
/// positive clearance.
pub fn check_corridors_disjoint(corridors: &[TraceCorridor]) -> CorridorDisjointWitness {
    let mut min_clearance = f64::INFINITY;
    for (i, ca) in corridors.iter().enumerate() {
        if !ca.half_width.is_finite() || ca.half_width < 0.0 {
            return CorridorDisjointWitness::CorridorsOverlap {
                arc_a: ca.arc_id,
                arc_b: ca.arc_id,
                clearance: -1.0,
            };
        }
        for cb in corridors.iter().skip(i + 1) {
            if !cb.half_width.is_finite() || cb.half_width < 0.0 {
                return CorridorDisjointWitness::CorridorsOverlap {
                    arc_a: ca.arc_id,
                    arc_b: cb.arc_id,
                    clearance: -1.0,
                };
            }
            let req = ca.half_width + cb.half_width;
            for (&a0, &a1) in ca.points.iter().zip(ca.points.iter().skip(1)) {
                for (&b0, &b1) in cb.points.iter().zip(cb.points.iter().skip(1)) {
                    let d = segment_distance_2d(a0, a1, b0, b1);
                    // Conservative downward rounding margin for f64 arithmetic.
                    let clearance = d.next_down() - req.next_up();
                    if !(clearance > 0.0) {
                        return CorridorDisjointWitness::CorridorsOverlap {
                            arc_a: ca.arc_id,
                            arc_b: cb.arc_id,
                            clearance,
                        };
                    }
                    min_clearance = min_clearance.min(clearance);
                }
            }
        }
    }
    witness::event("m3", "corridor_disjoint_ok");
    CorridorDisjointWitness::DisjointConditionMet { min_clearance }
}

// ---------------------------------------------------------------------------
// P8 — Material-Side Transitions (`TransitionKind`, `PropagatedClassification`)
// ---------------------------------------------------------------------------

/// Certified material-side transition across an SSI boundary curve (**P8**, **N11**).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TransitionKind {
    /// Transverse crossing: outward-rounded normal cross-product `N_S × N_T`
    /// is strictly nonzero everywhere on the neighborhood (`cross_norm_lower > 0`),
    /// certifying an exact opposite-side flip (`sign in {-1, +1}`).
    TransverseFlip {
        /// Orientation sign (`-1` or `+1`) of `(N_S × N_T) · tangent_hint`.
        sign: i8,
        /// Certified strictly positive lower bound on `||N_S × N_T||_2`.
        cross_norm_lower: f64,
    },
    /// Authoritative coincident boundary (surfaces share tangent space and value
    /// along a 2D overlap; handled by normal-parity assignment in `nclassify.rs`).
    CoincidentBoundary,
    /// Normal cross-product enclosure contains `0` (tangential kiss **N11**,
    /// saddle **N12**, or wide box): NEVER promoted to `TransverseFlip`.
    UnresolvedContact,
}

impl TransitionKind {
    /// Honest epistemic grade (**I-3**).
    pub const fn grade(&self) -> P2Grade {
        match self {
            TransitionKind::TransverseFlip { .. } => P2Grade::Certified,
            TransitionKind::CoincidentBoundary | TransitionKind::UnresolvedContact => {
                P2Grade::FloatDecided
            }
        }
    }
}

/// Classifies the material-side transition of an SSI curve neighborhood on
/// `box4` via outward-rounded [`CrossSpanJet1`] normals (**P8**, **N11**).
///
/// Emits [`TransitionKind::TransverseFlip`] **only** when the interval norm of
/// `N_S × N_T` is strictly positive AND `(N_S × N_T) · tangent_hint_3d` has
/// definite sign. Tangential contacts (such as `z = 0` × `z = y^2`, **N11**)
/// contain `0` in `[N_S × N_T]` and return [`TransitionKind::UnresolvedContact`].
pub fn classify_transition(
    s: &SpanIndex,
    t: &SpanIndex,
    box4: &[Interval; 4],
    tangent_hint_3d: [f64; 3],
) -> TransitionKind {
    let (Some(sj), Some(tj)) = (
        s.enclose_jet1_cross_span(box4[0], box4[1]),
        t.enclose_jet1_cross_span(box4[2], box4[3]),
    ) else {
        return TransitionKind::UnresolvedContact;
    };
    let ns = cross3_iv(&sj.du, &sj.dv);
    let nt = cross3_iv(&tj.du, &tj.dv);
    let w = cross3_iv(&ns, &nt);
    let w_norm_sq = dot3_iv(&w, &w);
    if w_norm_sq.is_empty() || !(w_norm_sq.inf() > 0.0 && w_norm_sq.inf().is_finite()) {
        return TransitionKind::UnresolvedContact;
    }
    let dir_iv = [
        iv_pt(tangent_hint_3d[0]),
        iv_pt(tangent_hint_3d[1]),
        iv_pt(tangent_hint_3d[2]),
    ];
    let align = dot3_iv(&w, &dir_iv);
    let sign = if align.inf() > 0.0 {
        1_i8
    } else if align.sup() < 0.0 {
        -1_i8
    } else {
        return TransitionKind::UnresolvedContact;
    };
    witness::event("m3", "r4_flip_inherited");
    TransitionKind::TransverseFlip {
        sign,
        cross_norm_lower: w_norm_sq.inf().sqrt(),
    }
}

/// Component classification record preserving anchor-grade honesty (**P8**, **N13**).
///
/// Cycle consistency around a fragment graph verifies relative parity transitions
/// ONLY — it can **never** upgrade a `FloatDecided` anchor seed into `Certified`
/// (**N13**: flipping every label preserves cycle consistency!).
#[derive(Clone, Debug, PartialEq)]
pub struct PropagatedClassification {
    /// Grade of the seed anchor for this connected component.
    pub anchor_grade: P2Grade,
    /// Grade of the weakest transition edge traversed during propagation.
    pub weakest_transition_grade: P2Grade,
    /// Whether every cycle in the component had zero net flip parity.
    pub cycle_consistent: bool,
}

impl PropagatedClassification {
    /// Effective epistemic grade of the component's material labels (**N13**).
    ///
    /// Equal to `min(anchor_grade, weakest_transition_grade)` when
    /// `cycle_consistent` is true; always `FloatDecided` if either the anchor or
    /// any transition is non-certified, or if cycle consistency failed.
    pub fn effective_grade(&self) -> P2Grade {
        if !self.cycle_consistent {
            return P2Grade::FloatDecided;
        }
        match (&self.anchor_grade, &self.weakest_transition_grade) {
            (P2Grade::Certified, P2Grade::Certified) => P2Grade::Certified,
            (P2Grade::Certified, P2Grade::Snapped { eta })
            | (P2Grade::Snapped { eta }, P2Grade::Certified) => P2Grade::Snapped { eta: *eta },
            (P2Grade::Snapped { eta: a }, P2Grade::Snapped { eta: b }) => {
                P2Grade::Snapped { eta: a.max(*b) }
            }
            (P2Grade::FloatDecided, _) | (_, P2Grade::FloatDecided) => P2Grade::FloatDecided,
        }
    }
}

// ---------------------------------------------------------------------------
// Analytical SSI Fixtures (§13.2) & Negative-Certification Tests (N1–N13)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::nary::RationalNet;
    use truck_base::cgmath64::Vector4;
    use truck_geometry::prelude::{BSplineSurface, KnotVec, NurbsSurface};

    fn iv(lo: f64, hi: f64) -> Result<Interval, String> {
        iv_pair(lo, hi).ok_or_else(|| format!("valid test interval [{lo}, {hi}]"))
    }

    fn carrier_span(carrier: &SplineCarrier) -> Result<&SpanIndex, String> {
        carrier
            .span_index()
            .map(|arc| arc.as_ref())
            .ok_or_else(|| "test carrier span_index missing".to_string())
    }

    fn carrier_from_nurbs(id: u32, nurbs: NurbsSurface<Vector4>) -> Result<SplineCarrier, String> {
        let ku = nurbs.uknot_vec().as_slice().to_vec();
        let kv = nurbs.vknot_vec().as_slice().to_vec();
        let du = nurbs.udegree();
        let dv = nurbs.vdegree();
        let cp = nurbs.control_points();
        let cu = cp.len();
        let cv = cp
            .first()
            .ok_or_else(|| "empty control point grid".to_string())?
            .len();
        let mut points = Vec::with_capacity(cu * cv);
        let mut weights = Vec::with_capacity(cu * cv);
        for j in 0..cv {
            for row in cp {
                let v = row
                    .get(j)
                    .ok_or_else(|| "jagged control point row".to_string())?;
                points.push([v.x / v.w, v.y / v.w, v.z / v.w]);
                weights.push(v.w);
            }
        }
        let u_min = *ku.first().ok_or_else(|| "empty uknot vec".to_string())?;
        let u_max = *ku.last().ok_or_else(|| "empty uknot vec".to_string())?;
        let v_min = *kv.first().ok_or_else(|| "empty vknot vec".to_string())?;
        let v_max = *kv.last().ok_or_else(|| "empty vknot vec".to_string())?;
        let net = RationalNet::from_parts(
            du,
            dv,
            ku,
            kv,
            points,
            weights,
            vec![
                [u_min, v_min],
                [u_max, v_min],
                [u_max, v_max],
                [u_min, v_max],
            ],
        )
        .ok_or_else(|| "valid test rational net".to_string())?;
        SplineCarrier::from_net(CarrierId(id), net, DeckRank::Rank0)
            .ok_or_else(|| "valid test spline carrier".to_string())
    }

    /// Builds an exact degree-1 multi-span plane `S(u, v) = o + u * eu + v * ev`
    /// with interior knots inserted along `u` and `v`.
    fn multispan_plane(
        id: u32,
        o: [f64; 3],
        eu: [f64; 3],
        ev: [f64; 3],
        u_extra: &[f64],
        v_extra: &[f64],
    ) -> Result<SplineCarrier, String> {
        let p = |u: f64, v: f64| {
            Vector4::new(
                o[0] + u * eu[0] + v * ev[0],
                o[1] + u * eu[1] + v * ev[1],
                o[2] + u * eu[2] + v * ev[2],
                1.0,
            )
        };
        let bs = BSplineSurface::new(
            (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
            vec![
                vec![p(0.0, 0.0), p(0.0, 1.0)],
                vec![p(1.0, 0.0), p(1.0, 1.0)],
            ],
        );
        let mut nurbs = NurbsSurface::new(bs);
        for &k in u_extra {
            nurbs.add_uknot(k);
        }
        for &k in v_extra {
            nurbs.add_vknot(k);
        }
        carrier_from_nurbs(id, nurbs)
    }

    /// Exact quadratic rational cylinder arc `x = R cos(theta), y = R sin(theta), z = v`
    /// over `theta in [-pi/4, pi/4]` (single rational Bezier arc, refined at interior knots).
    fn exact_quarter_cylinder(
        id: u32,
        radius: f64,
        u_extra: &[f64],
        v_extra: &[f64],
    ) -> Result<SplineCarrier, String> {
        let c = (std::f64::consts::FRAC_PI_4).cos(); // sqrt(2)/2
        let s = (std::f64::consts::FRAC_PI_4).sin();
        // Middle Bezier pole for circular arc [-pi/4, pi/4]: (R / cos(pi/4), 0) with weight cos(pi/4).
        let w1 = c;
        let x_mid = radius / c;
        let row = |z: f64| {
            vec![
                Vector4::new(radius * c, -radius * s, z, 1.0),
                Vector4::new(x_mid * w1, 0.0, z * w1, w1),
                Vector4::new(radius * c, radius * s, z, 1.0),
            ]
        };
        let r0 = row(-1.0);
        let r1 = row(1.0);
        // Transpose so u = angle (deg 2), v = z (deg 1).
        let cp = vec![vec![r0[0], r1[0]], vec![r0[1], r1[1]], vec![r0[2], r1[2]]];
        let bs = BSplineSurface::new((KnotVec::bezier_knot(2), KnotVec::bezier_knot(1)), cp);
        let mut nurbs = NurbsSurface::new(bs);
        for &k in u_extra {
            nurbs.add_uknot(k);
        }
        for &k in v_extra {
            nurbs.add_vknot(k);
        }
        carrier_from_nurbs(id, nurbs)
    }

    /// Exact quadratic B-spline height field `z = ax*x^2 + ay*y^2 + c` over
    /// `x = 2u - 1 in [-1, 1]`, `y = 2v - 1 in [-1, 1]`, refined at interior knots.
    fn exact_quadratic_height_surface(
        id: u32,
        ax: f64,
        ay: f64,
        c: f64,
        u_extra: &[f64],
        v_extra: &[f64],
    ) -> Result<SplineCarrier, String> {
        // In Bernstein basis on [0, 1]:
        // x(u) = 2u - 1 => x^2 = 1*(1-u)^2 + (-1)*2u(1-u) + 1*u^2 (Bez coeffs [1, -1, 1]).
        // x(u) = -1*(1-u)^2 + 0*2u(1-u) + 1*u^2 (Bez coeffs [-1, 0, 1]).
        let bx = [-1.0, 0.0, 1.0];
        let bx2 = [1.0, -1.0, 1.0];
        let by = [-1.0, 0.0, 1.0];
        let by2 = [1.0, -1.0, 1.0];
        let mut cp = Vec::with_capacity(3);
        for (&bx_i, &bx2_i) in bx.iter().zip(&bx2) {
            let mut row = Vec::with_capacity(3);
            for (&by_j, &by2_j) in by.iter().zip(&by2) {
                let z = ax * bx2_i + ay * by2_j + c;
                row.push(Vector4::new(bx_i, by_j, z, 1.0));
            }
            cp.push(row);
        }
        let bs = BSplineSurface::new((KnotVec::bezier_knot(2), KnotVec::bezier_knot(2)), cp);
        let mut nurbs = NurbsSurface::new(bs);
        for &k in u_extra {
            nurbs.add_uknot(k);
        }
        for &k in v_extra {
            nurbs.add_vknot(k);
        }
        carrier_from_nurbs(id, nurbs)
    }

    /// Fixture 1 (§13.2) + Case #7 + Case #9: Transverse plane × plane crossing
    /// 3 consecutive interior virtual knots AND a 2D knot-grid corner in ONE
    /// unified `krawczyk_param` step!
    #[test]
    fn m3b2_fixture1_transverse_plane_plane_crosses_virtual_seams_and_corner() -> Result<(), String>
    {
        // S(u, v) = (u, v, 0), knots at u = 0.25, 0.5, 0.75 and v = 0.5
        // T(s, t) = (s, s, t - 0.5), knots at s = 0.5
        // Intersection: u = v = s, t = 0.5 (diagonal line straight through the
        // 4D knot corner (0.5, 0.5, 0.5, 0.5) AND across u = 0.25, 0.5, 0.75!).
        let s = multispan_plane(
            1,
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            &[0.25, 0.5, 0.75],
            &[0.5],
        )?;
        let t = multispan_plane(
            2,
            [0.0, 0.0, -0.5],
            [1.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            &[0.5],
            &[],
        )?;
        let s_idx = carrier_span(&s)?;
        let t_idx = carrier_span(&t)?;
        let mut budget = Budget::new(16, 0, 0);
        let w = certify_cross_span_arc(
            s_idx,
            t_idx,
            0,
            [0.5, 0.5, 0.5, 0.5],
            [0.1, 0.9],
            [0.05, 0.05, 0.05],
            &mut budget,
        )
        .map_err(|err| format!("fixture 1 certifies: {err:?}"))?;
        assert_eq!(w.grade(), P2Grade::Certified);
        match w {
            ArcWitness::ParamContraction(witness) => {
                assert!(
                    witness.crosses_virtual_seam,
                    "must certify directly across knots"
                );
                assert!(
                    witness.contraction_q < 1e-10, // H-3: linear contraction bound in unit test
                    "linear system q={}",
                    witness.contraction_q
                );
                // P8 transition is also certified transverse across the full tube!
                let tr = classify_transition(s_idx, t_idx, &witness.tube_box, [1.0, 1.0, 0.0]);
                assert!(matches!(tr, TransitionKind::TransverseFlip { .. }));
            }
            ArcWitness::FloatMarched { .. } => {
                return Err("expected certified ParamContraction".to_string())
            }
        }
        // P6: both planar carriers certify injectivity -> projection embedding inherited!
        let p6 = certify_projection_embedding(&t);
        assert_eq!(p6.grade(), P2Grade::Certified);
        Ok(())
    }

    /// Fixture 2 (§13.2): Exact rational cylinder × tilted plane straddling 4 knots.
    #[test]
    fn m3b2_fixture2_cylinder_tilted_plane_crosses_virtual_knots() -> Result<(), String> {
        let cyl = exact_quarter_cylinder(10, 2.0, &[0.3, 0.5, 0.7], &[0.5])?;
        // Tilted plane z = 0.25 * (x - 2.0) + 0.1 * y, parameterized by (s, t) -> (s, t, z)
        let plane = multispan_plane(
            11,
            [0.0, -2.0, -0.7],
            [3.0, 0.0, 0.75],
            [0.0, 4.0, 0.4],
            &[0.5],
            &[0.5],
        )?;
        let s_idx = carrier_span(&cyl)?;
        let t_idx = carrier_span(&plane)?;
        // At u = 0.5 on cylinder: (x, y) = (2, 0), so plane z = -0.7 + 0.75*(2/3) + 0.4*(2/4) = 0.0 -> v = 0.5
        let anchor = [0.5, 0.5, 2.0 / 3.0, 0.5];
        let p_s = s_idx.eval_subs(anchor[0], anchor[1]);
        let p_t = t_idx.eval_subs(anchor[2], anchor[3]);
        assert!(
            (p_s.x - p_t.x).abs() < 1e-12
                && (p_s.y - p_t.y).abs() < 1e-12
                && (p_s.z - p_t.z).abs() < 1e-12
        );
        let mut budget = Budget::new(16, 0, 0);
        // Step right across the 4D knot corner u = 0.5, v = 0.5, t = 0.5!
        let w = certify_cross_span_arc(
            s_idx,
            t_idx,
            0,
            anchor,
            [0.42, 0.58],
            [0.08, 0.08, 0.08],
            &mut budget,
        )
        .map_err(|err| format!("fixture 2 certifies: {err:?}"))?;
        assert_eq!(w.grade(), P2Grade::Certified);
        assert!(matches!(
            w,
            ArcWitness::ParamContraction(witness) if witness.crosses_virtual_seam
        ));
        Ok(())
    }

    /// Fixture 3 (§13.2) + Cases #13/#14 + N5: Paraboloid `z = x^2 + y^2` ×
    /// plane `z = 0.25` (closed circle `x^2 + y^2 = 0.25` straddling 4 knots).
    /// Verifies `PolarSystem4`:
    /// - isolates the exact polar turning point `(x = 0.5, y = 0)` on a span cell,
    /// - proves `NoRoot` on a loop-free span cell, and
    /// - refuses `UnsmoothSecondDerivative` (**N5**) across a `C¹`-only knot seam!
    #[test]
    fn m3b2_fixture3_paraboloid_closed_loop_polar_and_n5_c1_guard() -> Result<(), String> {
        // C²-smooth (multiplicity 1) interior knot at 0.5 on paraboloid (deg 2 -> C¹-only!!).
        // Wait: on a degree-2 spline, multiplicity-1 interior knot has continuity `2 - 1 = 1` (BasisCk{1})!
        // That makes it the PERFECT N5 witness when straddling 0.5 AND single-span valid on [0.5, 1.0]!
        let parab = exact_quadratic_height_surface(20, 1.0, 1.0, 0.0, &[0.5], &[0.5])?;
        let plane = multispan_plane(
            21,
            [-1.0, -1.0, 0.25],
            [2.0, 0.0, 0.0],
            [0.0, 2.0, 0.0],
            &[0.5],
            &[0.5],
        )?;
        let mut budget = Budget::new(256, 0, 0);

        // N5: query box straddling the C¹-only seam u = 0.5 on degree-2 paraboloid MUST refuse UnsmoothSecondDerivative!
        let straddling = [iv(0.4, 0.6)?, iv(0.55, 0.7)?, iv(0.4, 0.6)?, iv(0.55, 0.7)?];
        assert_eq!(
            certify_span_polar_no_loop(&parab, &plane, &straddling, 0, &mut budget),
            Err(PolarRefusal::UnsmoothSecondDerivative)
        );

        // Single-span loop-free region in quadrant I well away from the polar extrema:
        // Near x = y = 0.3535 (u = v = 0.6768), tangent has du != 0 and dv != 0 -> NO polar root!
        let no_polar_box = [
            iv(0.60, 0.75)?,
            iv(0.60, 0.75)?,
            iv(0.60, 0.75)?,
            iv(0.60, 0.75)?,
        ];
        let verdict = certify_span_polar_no_loop(&parab, &plane, &no_polar_box, 0, &mut budget);
        assert_eq!(verdict, Ok(KrawczykProof::NoRoot));

        // On a C²-free single-span paraboloid (no knot at 0.5), the polar turning point
        // for free_axis = 0 (`u` extremum of `x^2 + y^2 = 0.25`) sits at (x=0.5, y=0) ->
        // u = 0.75, v = 0.5, s = 0.75, t = 0.5. `PolarSystem4` certifies Unique!
        let parab_single = exact_quadratic_height_surface(22, 1.0, 1.0, 0.0, &[], &[])?;
        let plane_single = multispan_plane(
            23,
            [-1.0, -1.0, 0.25],
            [2.0, 0.0, 0.0],
            [0.0, 2.0, 0.0],
            &[],
            &[],
        )?;
        let polar_box = [
            iv(0.70, 0.80)?,
            iv(0.45, 0.55)?,
            iv(0.70, 0.80)?,
            iv(0.45, 0.55)?,
        ];
        let mut budget2 = Budget::new(256, 0, 0);
        let found =
            certify_span_polar_no_loop(&parab_single, &plane_single, &polar_box, 0, &mut budget2);
        assert_eq!(found, Ok(KrawczykProof::Unique));
        Ok(())
    }

    /// Fixture 4 (§13.2) + N1 + N2 + N7 + N8 + Case #11:
    /// Two nearby parallel branches `z = y^2 - eps^2` × `z = 0` (`y = +-eps`).
    #[test]
    fn m3b2_fixture4_two_parallel_branches_n1_n2_n7_n8() -> Result<(), String> {
        let eps = 0.05; // parameter delta_v = 0.025 (y = 2v - 1 => v = 0.5 +- 0.025)
        let s = exact_quadratic_height_surface(30, 0.0, 1.0, -(eps * eps), &[0.5], &[])?;
        let t = multispan_plane(
            31,
            [-1.0, -1.0, 0.0],
            [2.0, 0.0, 0.0],
            [0.0, 2.0, 0.0],
            &[0.5],
            &[],
        )?;
        let s_idx = carrier_span(&s)?;
        let t_idx = carrier_span(&t)?;
        let mut budget = Budget::new(16, 0, 0);

        // N7: wide box enclosing BOTH branches v = 0.525 and v = 0.475 MUST refuse Unique!
        let wide_err = certify_cross_span_arc(
            s_idx,
            t_idx,
            0,
            [0.5, 0.525, 0.5, 0.525],
            [0.3, 0.7],
            [0.06, 0.06, 0.06],
            &mut budget,
        );
        assert!(
            wide_err.is_err(),
            "N7: wide box covering 2 branches must fail"
        );

        // Case #11: narrowed disjoint boxes around each branch certify BOTH cleanly across u = 0.5!
        let b_pos = certify_cross_span_arc(
            s_idx,
            t_idx,
            0,
            [0.5, 0.525, 0.5, 0.525],
            [0.3, 0.7],
            [0.01, 0.01, 0.01],
            &mut budget,
        )
        .map_err(|err| format!("b_pos certifies: {err:?}"))?;
        let b_neg = certify_cross_span_arc(
            s_idx,
            t_idx,
            0,
            [0.5, 0.475, 0.5, 0.475],
            [0.3, 0.7],
            [0.01, 0.01, 0.01],
            &mut budget,
        )
        .map_err(|err| format!("b_neg certifies: {err:?}"))?;
        assert_eq!(b_pos.grade(), P2Grade::Certified);
        assert_eq!(b_neg.grade(), P2Grade::Certified);

        // N8: MonotoneNoLoop is a distinct type; even if a sub-box certifies
        // directional monotonicity, it is NOT an ArcWitness.
        let mono_box = [
            iv(0.45, 0.55)?,
            iv(0.51, 0.54)?,
            iv(0.45, 0.55)?,
            iv(0.51, 0.54)?,
        ];
        let mono: MonotoneNoLoop =
            certify_monotone_no_loop(s_idx, t_idx, &mono_box, [1.0, 0.0, 0.0, 0.0])
                .ok_or_else(|| "monotone no-loop certifies".to_string())?;
        assert!(mono.lower_bound > 0.0);

        // N1: SeamEventLedger one-shot separator solve on u = 0.5 MUST refuse a
        // box enclosing BOTH roots (v = 0.475 and v = 0.525)!
        let mut ledger = SeamEventLedger::new();
        let sep = IsoSeparator {
            axis: 0,
            value: 0.5,
        };
        let two_root_box = [iv(0.45, 0.55)?, iv(0.45, 0.55)?, iv(0.45, 0.55)?];
        assert_eq!(
            ledger.solve_separator_one_shot(s_idx, t_idx, sep, two_root_box),
            Err(GlueError::BoxNotUnique)
        );

        // Isolated single-root box certifies cleanly once into a canonical SeamEventId:
        let one_root_box = [iv(0.515, 0.535)?, iv(0.49, 0.51)?, iv(0.515, 0.535)?];
        let eid = ledger
            .solve_separator_one_shot(s_idx, t_idx, sep, one_root_box)
            .map_err(|err| format!("one-root separator certifies: {err:?}"))?;
        // N2: same-side approach MUST be rejected with GlueError::SameSideApproach!
        assert_eq!(
            ledger.verify_gluing(eid, 1, 1),
            Err(GlueError::SameSideApproach)
        );
        assert_eq!(
            ledger.verify_gluing(eid, -1, -1),
            Err(GlueError::SameSideApproach)
        );
        // Opposite approach signs glue cleanly!
        let glued = ledger
            .verify_gluing(eid, 1, -1)
            .map_err(|err| format!("opposite signs glue: {err:?}"))?;
        assert_eq!(glued.event_id, eid);
        Ok(())
    }

    /// Fixture 5 (§13.2) + N11: Tangential kiss `z = 0` × `z = y^2`.
    #[test]
    fn m3b2_fixture5_tangential_kiss_n11() -> Result<(), String> {
        let s = exact_quadratic_height_surface(40, 0.0, 1.0, 0.0, &[0.5], &[])?;
        let t = multispan_plane(
            41,
            [-1.0, -1.0, 0.0],
            [2.0, 0.0, 0.0],
            [0.0, 2.0, 0.0],
            &[0.5],
            &[],
        )?;
        let s_idx = carrier_span(&s)?;
        let t_idx = carrier_span(&t)?;
        let kiss_box = [
            iv(0.45, 0.55)?,
            iv(0.48, 0.52)?,
            iv(0.45, 0.55)?,
            iv(0.48, 0.52)?,
        ];
        // N11: normal cross-product interval contains 0 -> MUST return UnresolvedContact!
        assert_eq!(
            classify_transition(s_idx, t_idx, &kiss_box, [1.0, 0.0, 0.0]),
            TransitionKind::UnresolvedContact
        );
        Ok(())
    }

    /// Fixture 6 (§13.2) + N12: Saddle crossing `z = 0` × `z = x^2 - y^2` at origin.
    #[test]
    fn m3b2_fixture6_saddle_junction_n12() -> Result<(), String> {
        let s = exact_quadratic_height_surface(50, 1.0, -1.0, 0.0, &[0.5], &[0.5])?;
        let t = multispan_plane(
            51,
            [-1.0, -1.0, 0.0],
            [2.0, 0.0, 0.0],
            [0.0, 2.0, 0.0],
            &[0.5],
            &[0.5],
        )?;
        let s_idx = carrier_span(&s)?;
        let t_idx = carrier_span(&t)?;
        let mut budget = Budget::new(16, 0, 0);
        // At (u, v, s, t) = (0.5, 0.5, 0.5, 0.5) => (x, y) = (0, 0): both tangents
        // degenerate (DF rank 2, not 3), so regular ArcWitness MUST refuse!
        let err = certify_cross_span_arc(
            s_idx,
            t_idx,
            0,
            [0.5, 0.5, 0.5, 0.5],
            [0.45, 0.55],
            [0.05, 0.05, 0.05],
            &mut budget,
        );
        assert!(
            err.is_err(),
            "N12: saddle junction must fail regular ArcWitness"
        );
        Ok(())
    }

    /// Fixture 7 (§13.2) + M3c: Coupled 6×6 triple-surface meeting of three
    /// curved multi-span B-splines right at an interior knot corner!
    #[test]
    fn m3c_fixture7_triple_curved_multispan_6x6_krawczyk() -> Result<(), String> {
        // S: z = 0.1 * (x^2 + y^2) (curved paraboloid)
        // T: x = 0.1 * (y^2 + z^2) -> built via rotated quadratic height surface
        // R: y = 0.1 * (x^2 + z^2)
        // Exact triple root at (x, y, z) = (0, 0, 0) <=> (u,v,s,t,a,b) = (0.5, 0.5, ...)!
        let s = exact_quadratic_height_surface(60, 0.1, 0.1, 0.0, &[0.5], &[0.5])?;
        // Build T: x = 0.1*(y^2 + z^2) over y = 2s - 1, z = 2t - 1
        let make_perm = |id: u32, perm: fn(f64, f64, f64) -> [f64; 3]| {
            let b1 = [-1.0, 0.0, 1.0];
            let b2 = [1.0, -1.0, 1.0];
            let mut cp = Vec::with_capacity(3);
            for (&x1, &x2) in b1.iter().zip(&b2) {
                let mut row = Vec::with_capacity(3);
                for (&y1, &y2) in b1.iter().zip(&b2) {
                    let h = 0.1 * (x2 + y2);
                    let p = perm(x1, y1, h);
                    row.push(Vector4::new(p[0], p[1], p[2], 1.0));
                }
                cp.push(row);
            }
            let bs = BSplineSurface::new((KnotVec::bezier_knot(2), KnotVec::bezier_knot(2)), cp);
            let mut nurbs = NurbsSurface::new(bs);
            nurbs.add_uknot(0.5);
            nurbs.add_vknot(0.5);
            carrier_from_nurbs(id, nurbs)
        };
        let t = make_perm(61, |y, z, x| [x, y, z])?;
        let r = make_perm(62, |x, z, y| [x, y, z])?;
        let box6 = [
            iv(0.45, 0.55)?,
            iv(0.45, 0.55)?,
            iv(0.45, 0.55)?,
            iv(0.45, 0.55)?,
            iv(0.45, 0.55)?,
            iv(0.45, 0.55)?,
        ];
        let mut budget = Budget::new(32, 0, 0);
        let ev = certify_triple_carrier_root(
            carrier_span(&s)?,
            carrier_span(&t)?,
            carrier_span(&r)?,
            &box6,
            &mut budget,
        )
        .map_err(|err| format!("triple carrier root certifies: {err:?}"))?;
        for c in ev.midpoint {
            assert!((c - 0.5).abs() < 1e-12);
        }
        Ok(())
    }

    /// Negative tests **N3** (uncovered / unresolved child), **N9** (`CoveredByTube`
    /// never asserts leaf topology), **N10** (overlapping corridors rejected),
    /// and **N13** (cycle consistency never upgrades a FloatDecided anchor).
    #[test]
    fn m3b2_m3c_negative_tests_n3_n9_n10_n13() -> Result<(), String> {
        let full = [iv(0.0, 1.0)?, iv(0.0, 1.0)?, iv(0.0, 1.0)?, iv(0.0, 1.0)?];
        let lo_half = [iv(0.0, 0.5)?, iv(0.0, 1.0)?, iv(0.0, 1.0)?, iv(0.0, 1.0)?];
        let hi_half = [iv(0.5, 1.0)?, iv(0.0, 1.0)?, iv(0.0, 1.0)?, iv(0.0, 1.0)?];
        let gapped_hi = [iv(0.55, 1.0)?, iv(0.0, 1.0)?, iv(0.0, 1.0)?, iv(0.0, 1.0)?];

        // N3a: Unresolved leaf -> Incomplete
        let unresolved_tree = RegionProof::Split {
            box4: full,
            children: vec![
                RegionProof::Empty {
                    box4: lo_half,
                    reason: EmptyReason::SpanBvhDisjoint,
                },
                RegionProof::Unresolved {
                    box4: hi_half,
                    detail: "budget exhausted",
                },
            ],
        };
        assert_eq!(
            unresolved_tree.completeness_verdict(&full, &[]),
            CompletenessVerdict::Incomplete { defects: 1 }
        );

        // N3b: Uncovered gap [0.5, 0.55] -> Incomplete
        let gapped_tree = RegionProof::Split {
            box4: full,
            children: vec![
                RegionProof::Empty {
                    box4: lo_half,
                    reason: EmptyReason::SpanBvhDisjoint,
                },
                RegionProof::Empty {
                    box4: gapped_hi,
                    reason: EmptyReason::SpanBvhDisjoint,
                },
            ],
        };
        assert_eq!(
            gapped_tree.completeness_verdict(&full, &[]),
            CompletenessVerdict::Incomplete { defects: 1 }
        );

        // N9: CoveredByTube discharges completeness when inside a certified tube,
        // but NEVER asserts single-arc leaf topology!
        let tube_leaf = RegionProof::CoveredByTube {
            box4: hi_half,
            arc_id: 7,
        };
        assert!(!tube_leaf.asserts_single_arc_leaf_topology());
        let complete_tree = RegionProof::Split {
            box4: full,
            children: vec![
                RegionProof::Empty {
                    box4: lo_half,
                    reason: EmptyReason::SpanBvhDisjoint,
                },
                tube_leaf,
            ],
        };
        assert_eq!(
            complete_tree.completeness_verdict(&full, &[(7, hi_half)]),
            CompletenessVerdict::CertifiedComplete
        );
        // If tube doesn't cover the leaf, completeness rejects it too!
        assert_eq!(
            complete_tree.completeness_verdict(&full, &[(7, lo_half)]),
            CompletenessVerdict::Incomplete { defects: 1 }
        );

        // N10: Two individually monotone polylines whose chords cross inside
        // overlapping corridors MUST fail CorridorDisjointWitness!
        let c1 = TraceCorridor {
            arc_id: 1,
            points: vec![[0.0, 0.0], [1.0, 0.02]],
            half_width: 0.05,
        };
        let c2 = TraceCorridor {
            arc_id: 2,
            points: vec![[0.0, 0.02], [1.0, 0.0]],
            half_width: 0.05,
        };
        let overlap = check_corridors_disjoint(&[c1, c2]);
        assert!(!overlap.is_disjoint());
        assert_eq!(overlap.grade(), P2Grade::FloatDecided);

        // Separated corridors pass condition witness (still honestly graded FloatDecided!):
        let c3 = TraceCorridor {
            arc_id: 3,
            points: vec![[0.0, 0.0], [1.0, 0.0]],
            half_width: 0.01,
        };
        let c4 = TraceCorridor {
            arc_id: 4,
            points: vec![[0.0, 0.2], [1.0, 0.2]],
            half_width: 0.01,
        };
        let ok_corr = check_corridors_disjoint(&[c3, c4]);
        assert!(ok_corr.is_disjoint());
        assert_eq!(ok_corr.grade(), P2Grade::FloatDecided);

        // N13: Cycle consistency NEVER upgrades a FloatDecided anchor to Certified!
        let bad_anchor = PropagatedClassification {
            anchor_grade: P2Grade::FloatDecided,
            weakest_transition_grade: P2Grade::Certified,
            cycle_consistent: true,
        };
        assert_eq!(bad_anchor.effective_grade(), P2Grade::FloatDecided);

        let cert_anchor = PropagatedClassification {
            anchor_grade: P2Grade::Certified,
            weakest_transition_grade: P2Grade::Certified,
            cycle_consistent: true,
        };
        assert_eq!(cert_anchor.effective_grade(), P2Grade::Certified);
        Ok(())
    }

    /// Cases #8, #10, #12 (§13):
    /// - Case #8: SSI curve grazing (tangent to) virtual knot seam `u = 0.5`
    ///   certified directly across `u = 0.5` with `free_axis = 1` (`v`).
    /// - Case #12: Coincident SSI curve lying directly along virtual seam `u = 0.5`
    ///   certified as ONE regular cross-span arc (zero duplication).
    #[test]
    fn m3b2_cases_8_and_12_seam_grazing_and_along_virtual_seam() -> Result<(), String> {
        // Case #8: Paraboloid z = (x - 0.5)^2 + y^2 vs plane z = 0.25.
        // Curve is (x - 0.5)^2 + y^2 = 0.25; at (x, y) = (0, 0) <=> (u, v) = (0.5, 0.5),
        // the curve is strictly TANGENT to the virtual seam u = 0.5 (x = 0) with du/dv = 0!
        // With free_axis = 1 (`v`), `certify_cross_span_arc` certifies right across the
        // grazing contact at u = 0.5 in one unified step!
        let parab_shifted = {
            // x(u) = 2u - 1, so (x - 0.5)^2 = (2u - 1.5)^2 = 2.25 - 6u + 4u^2.
            // In deg-2 Bernstein on [0,1]: b0 = 2.25, b1 = 2.25 - 3 = -0.75, b2 = 0.25.
            let bx = [-1.0, 0.0, 1.0];
            let bx_sq = [2.25, -0.75, 0.25];
            let by = [-1.0, 0.0, 1.0];
            let by_sq = [1.0, -1.0, 1.0];
            let mut cp = Vec::with_capacity(3);
            for (&bx_i, &bx2_i) in bx.iter().zip(&bx_sq) {
                let mut row = Vec::with_capacity(3);
                for (&by_j, &by2_j) in by.iter().zip(&by_sq) {
                    row.push(Vector4::new(bx_i, by_j, bx2_i + by2_j, 1.0));
                }
                cp.push(row);
            }
            let bs = BSplineSurface::new((KnotVec::bezier_knot(2), KnotVec::bezier_knot(2)), cp);
            let mut nurbs = NurbsSurface::new(bs);
            nurbs.add_uknot(0.5);
            nurbs.add_vknot(0.5);
            carrier_from_nurbs(70, nurbs)?
        };
        let plane = multispan_plane(
            71,
            [-1.0, -1.0, 0.25],
            [2.0, 0.0, 0.0],
            [0.0, 2.0, 0.0],
            &[0.5],
            &[0.5],
        )?;
        let mut budget = Budget::new(16, 0, 0);
        // Grazing point is (x=0, y=0) => (u, v, s, t) = (0.5, 0.5, 0.5, 0.5)!
        let graze = certify_cross_span_arc(
            carrier_span(&parab_shifted)?,
            carrier_span(&plane)?,
            1, // free axis = v
            [0.5, 0.5, 0.5, 0.5],
            [0.45, 0.55],
            [0.04, 0.04, 0.04],
            &mut budget,
        )
        .map_err(|err| format!("graze certifies: {err:?}"))?;
        assert_eq!(graze.grade(), P2Grade::Certified);
        assert!(matches!(
            graze,
            ArcWitness::ParamContraction(witness) if witness.crosses_virtual_seam
        ));

        // Case #12: Vertical plane x = 0 cutting horizontal plane z = 0 directly
        // ALONG the virtual seam u = 0.5 (x = 0) of S! Certified as ONE arc along v.
        let horiz = multispan_plane(
            72,
            [-1.0, -1.0, 0.0],
            [2.0, 0.0, 0.0],
            [0.0, 2.0, 0.0],
            &[0.5],
            &[0.5],
        )?;
        let vert = multispan_plane(
            73,
            [0.0, -1.0, -1.0],
            [0.0, 2.0, 0.0],
            [0.0, 0.0, 2.0],
            &[0.5],
            &[0.5],
        )?;
        let along = certify_cross_span_arc(
            carrier_span(&horiz)?,
            carrier_span(&vert)?,
            1, // free axis = v
            [0.5, 0.5, 0.5, 0.5],
            [0.1, 0.9],
            [0.05, 0.05, 0.05],
            &mut budget,
        )
        .map_err(|err| format!("along seam certifies: {err:?}"))?;
        assert_eq!(along.grade(), P2Grade::Certified);
        assert!(matches!(
            along,
            ArcWitness::ParamContraction(witness) if witness.crosses_virtual_seam
        ));
        Ok(())
    }
}
