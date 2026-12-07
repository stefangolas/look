//! Outward-rounded interval arithmetic, direction cones, Bernstein root
//! isolation, and (parameterized) Krawczyk certification over `inari`.
//!
//! Replaces the narrow `truck-evidence` surface consumed by live
//! `truck-shapeops` modules (`carrier_spline`, `carrier_ssi`, `ray_cert`,
//! `trace_census`, `float_cover/arc_postpass`).

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing
)]

use std::array;

pub use inari::Interval;
use truck_base::cgmath64::{Point3, Vector3};
use truck_base::evidence::{
    Budget, Certificate, Certified, Margin, Method, Modulus, Outcome, PropMap, Refusal,
    UnresolvedWitness,
};

/// An axis-aligned box in 3-space, each coordinate an outward-rounded interval.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Box3 {
    /// x-coordinate enclosure.
    pub x: Interval,
    /// y-coordinate enclosure.
    pub y: Interval,
    /// z-coordinate enclosure.
    pub z: Interval,
}

impl Box3 {
    /// The empty box.
    pub fn empty() -> Self {
        Self {
            x: Interval::EMPTY,
            y: Interval::EMPTY,
            z: Interval::EMPTY,
        }
    }

    /// The degenerate box at a point.
    pub fn point(p: Point3) -> Self {
        Self {
            x: interval_at(p.x),
            y: interval_at(p.y),
            z: interval_at(p.z),
        }
    }

    /// Tests whether a point lies inside every coordinate interval.
    pub fn contains(&self, p: Point3) -> bool {
        self.x.contains(p.x) && self.y.contains(p.y) && self.z.contains(p.z)
    }

    /// The width of the widest coordinate interval.
    pub fn width(&self) -> f64 {
        let wx = self.x.sup() - self.x.inf();
        let wy = self.y.sup() - self.y.inf();
        let wz = self.z.sup() - self.z.inf();
        wx.max(wy).max(wz)
    }
}

/// An enclosure of a set of unit directions: an axis plus a half-angle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DirCone {
    /// The cone axis (a unit vector).
    pub axis: Vector3,
    /// The half-angle of the cone.
    pub half_angle: f64,
}

#[inline]
fn interval_at(x: f64) -> Interval {
    Interval::try_from((x, x)).unwrap_or(Interval::EMPTY)
}

fn spent(initial: &Budget, budget: &Budget) -> Budget {
    Budget {
        subdiv: initial.subdiv - budget.subdiv,
        newton: initial.newton - budget.newton,
        depth: initial.depth - budget.depth,
    }
}

fn certificate(budget: &Budget) -> Certificate {
    Certificate {
        props: PropMap::new(),
        method: Method::Interval,
        budget_left: *budget,
        margin: Margin::UNBOUNDED,
        modulus: Modulus::Unbounded,
    }
}

// ---------------------------------------------------------------------------
// Bernstein univariate root isolation
// ---------------------------------------------------------------------------

const WIDTH_FLOOR: f64 = 8.0 * f64::EPSILON;

/// Isolates the simple real roots of a Bernstein polynomial over `domain`.
pub fn isolate_roots(
    coeffs: &[f64],
    domain: (f64, f64),
    tau: f64,
    budget: &mut Budget,
) -> Outcome<Vec<Interval>> {
    let (lo, hi) = domain;
    if lo >= hi
        || !lo.is_finite()
        || !hi.is_finite()
        || !tau.is_finite()
        || tau <= 0.0
        || coeffs.iter().any(|c| !c.is_finite())
    {
        return Err(Refusal::Empty);
    }

    let initial = *budget;
    let mut found: Vec<Interval> = Vec::new();
    let initial_iv: Vec<Interval> = coeffs.iter().map(|&c| interval_at(c)).collect();
    let mut worklist: Vec<(f64, f64, Vec<Interval>)> = vec![(lo, hi, initial_iv)];

    while let Some((blo, bhi, bcoeffs)) = worklist.pop() {
        if bcoeffs
            .iter()
            .any(|c| c.is_empty() || !c.inf().is_finite() || !c.sup().is_finite())
        {
            return Err(Refusal::Empty);
        }
        let (v, has_zero) = sign_changes(&bcoeffs);
        let width = bhi - blo;
        if v == 0 && !has_zero {
            continue;
        }
        if v == 1 && !has_zero && width < tau {
            found.push(Interval::try_from((blo, bhi)).unwrap_or(Interval::EMPTY));
            continue;
        }
        if width <= WIDTH_FLOOR {
            return Err(Refusal::NumericallyUnresolved {
                spent: spent(&initial, budget),
                witness: UnresolvedWitness::RootNotIsolated,
            });
        }
        budget
            .spend_subdiv(1)
            .map_err(|_| Refusal::NumericallyUnresolved {
                spent: spent(&initial, budget),
                witness: UnresolvedWitness::RootNotIsolated,
            })?;
        let (left, right) = split_bernstein(&bcoeffs);
        let mid = 0.5 * blo + 0.5 * bhi;
        worklist.push((mid, bhi, right));
        worklist.push((blo, mid, left));
    }

    found.sort_by(|a, b| a.inf().total_cmp(&b.inf()));

    let margin = if found.is_empty() {
        Margin::UNBOUNDED
    } else {
        let narrowest = found
            .iter()
            .map(|iv| iv.sup() - iv.inf())
            .fold(f64::INFINITY, f64::min);
        Margin::from_log2(narrowest.log2())
    };

    Ok(Certified::new(
        found,
        Certificate {
            props: PropMap::new(),
            method: Method::Interval,
            budget_left: *budget,
            margin,
            modulus: Modulus::Unbounded,
        },
    ))
}

fn sign_changes(coeffs: &[Interval]) -> (u32, bool) {
    let mut changes: u32 = 0;
    let mut has_zero = false;
    let mut prev_pos: Option<bool> = None;
    for &c in coeffs {
        if c.contains(0.0) {
            has_zero = true;
            continue;
        }
        let pos = c.inf() > 0.0;
        if let Some(p) = prev_pos {
            if p != pos {
                changes += 1;
            }
        }
        prev_pos = Some(pos);
    }
    (changes, has_zero)
}

fn split_bernstein(coeffs: &[Interval]) -> (Vec<Interval>, Vec<Interval>) {
    let half = interval_at(0.5);
    let mut left = Vec::with_capacity(coeffs.len());
    let mut right = Vec::with_capacity(coeffs.len());
    let mut row: Vec<Interval> = coeffs.to_vec();
    left.push(row.first().copied().unwrap_or(Interval::EMPTY));
    right.push(row.last().copied().unwrap_or(Interval::EMPTY));
    while row.len() > 1 {
        let next: Vec<Interval> = row
            .iter()
            .zip(row.iter().skip(1))
            .map(|(&a, &b)| half * a + half * b)
            .collect();
        left.push(next.first().copied().unwrap_or(Interval::EMPTY));
        right.push(next.last().copied().unwrap_or(Interval::EMPTY));
        row = next;
    }
    right.reverse();
    (left, right)
}

// ---------------------------------------------------------------------------
// Krawczyk & parameterized Krawczyk operators
// ---------------------------------------------------------------------------

/// A square nonlinear system for the Krawczyk existence/uniqueness operator.
pub trait KrawczykSystem<const N: usize> {
    /// Point evaluation of `F(x)` as degenerate intervals.
    fn f_point(&self, x: &[f64; N]) -> [Interval; N];
    /// Row-major interval Jacobian `[row][col] = [dF_row/dx_col]` over `b`.
    fn jacobian(&self, b: &[Interval; N]) -> [[Interval; N]; N];
    /// Float approximate inverse of `J(x)` (`None` if singular).
    fn preconditioner(&self, x: &[f64; N]) -> Option<[[f64; N]; N]>;
}

/// What the Krawczyk operator proved about a box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KrawczykProof {
    /// Exactly one solution in the box.
    Unique,
    /// No solution in the searched region.
    NoRoot,
}

/// Worklist Krawczyk existence/uniqueness operator.
pub fn krawczyk<const N: usize>(
    system: &impl KrawczykSystem<N>,
    start: &[Interval; N],
    budget: &mut Budget,
) -> Outcome<KrawczykProof> {
    let initial = *budget;
    let mut stack: Vec<[Interval; N]> = vec![*start];
    let mut unique_boxes: usize = 0;
    while let Some(q) = stack.pop() {
        if q.iter()
            .any(|c| c.is_empty() || !c.inf().is_finite() || !c.sup().is_finite())
        {
            return Err(Refusal::Empty);
        }
        let mut m = [0.0; N];
        let mut midpoint_ok = true;
        for (mi, axis) in m.iter_mut().zip(q.iter()) {
            *mi = 0.5 * (axis.inf() + axis.sup());
            if !(axis.inf() <= *mi && *mi <= axis.sup()) {
                midpoint_ok = false;
            }
        }
        if !midpoint_ok {
            push_children(&q, &mut stack, &initial, budget)?;
            continue;
        }
        let Some(y) = system.preconditioner(&m) else {
            push_children(&q, &mut stack, &initial, budget)?;
            continue;
        };
        let f = system.f_point(&m);
        let j = system.jacobian(&q);
        let k = k_image(&q, &m, &y, &f, &j);
        let strict = k
            .iter()
            .zip(q.iter())
            .all(|(kv, qv)| !kv.is_empty() && kv.inf() > qv.inf() && kv.sup() < qv.sup());
        if strict {
            unique_boxes += 1;
            if unique_boxes > 1 {
                return Err(Refusal::NumericallyUnresolved {
                    spent: spent(&initial, budget),
                    witness: UnresolvedWitness::RootNotIsolated,
                });
            }
            continue;
        }
        if k.iter()
            .zip(q.iter())
            .any(|(kv, qv)| kv.intersection(*qv).is_empty())
        {
            continue;
        }
        push_children(&q, &mut stack, &initial, budget)?;
    }
    if unique_boxes == 1 {
        Ok(Certified::new(KrawczykProof::Unique, certificate(budget)))
    } else {
        Ok(Certified::new(KrawczykProof::NoRoot, certificate(budget)))
    }
}

fn k_image<const N: usize>(
    q: &[Interval; N],
    m: &[f64; N],
    y: &[[f64; N]; N],
    f: &[Interval; N],
    j: &[[Interval; N]; N],
) -> [Interval; N] {
    array::from_fn(|r| {
        let center = interval_at(m.get(r).copied().unwrap_or(0.0));
        let y_row: [f64; N] = y.get(r).copied().unwrap_or([0.0; N]);
        let yf = y_row
            .iter()
            .zip(f.iter())
            .fold(interval_at(0.0), |acc, (yrc, fc)| {
                acc + interval_at(*yrc) * *fc
            });
        let dq = (0..N)
            .map(|c| {
                let delta = interval_at(if c == r { 1.0 } else { 0.0 });
                let inner = (0..N).fold(delta, |acc, k| {
                    let yrk = y.get(r).and_then(|row| row.get(k)).copied().unwrap_or(0.0);
                    let jkc = j
                        .get(k)
                        .and_then(|row| row.get(c))
                        .copied()
                        .unwrap_or(Interval::EMPTY);
                    acc - interval_at(yrk) * jkc
                });
                let qc = q.get(c).copied().unwrap_or(Interval::EMPTY);
                inner * (qc - interval_at(m.get(c).copied().unwrap_or(0.0)))
            })
            .fold(interval_at(0.0), |acc, term| acc + term);
        center - yf + dq
    })
}

fn push_children<const N: usize>(
    q: &[Interval; N],
    stack: &mut Vec<[Interval; N]>,
    initial: &Budget,
    budget: &mut Budget,
) -> Result<(), Refusal> {
    let mut axis = 0usize;
    let mut width = f64::NEG_INFINITY;
    let mut a = 0.0;
    let mut b = 0.0;
    for (i, c) in q.iter().enumerate() {
        let w = c.sup() - c.inf();
        if w.total_cmp(&width).is_gt() || (w.total_cmp(&width).is_eq() && i < axis) {
            axis = i;
            width = w;
            (a, b) = (c.inf(), c.sup());
        }
    }
    if width == 0.0 {
        return Err(Refusal::NumericallyUnresolved {
            spent: spent(initial, budget),
            witness: UnresolvedWitness::KrawczykIndeterminate,
        });
    }
    let mid = 0.5 * a + 0.5 * b;
    if mid == a || mid == b {
        return Err(Refusal::NumericallyUnresolved {
            spent: spent(initial, budget),
            witness: UnresolvedWitness::KrawczykIndeterminate,
        });
    }
    budget
        .spend_subdiv(1)
        .map_err(|_| Refusal::NumericallyUnresolved {
            spent: spent(initial, budget),
            witness: UnresolvedWitness::KrawczykIndeterminate,
        })?;
    let mut lo = *q;
    let mut hi = *q;
    for (i, (l, h)) in lo.iter_mut().zip(hi.iter_mut()).enumerate() {
        if i == axis {
            *l = Interval::try_from((a, mid)).unwrap_or(*l);
            *h = Interval::try_from((mid, b)).unwrap_or(*h);
        }
    }
    stack.push(lo);
    stack.push(hi);
    Ok(())
}

/// A parameterized system `F(x, lambda) = 0` certified along an affine predictor.
pub trait ParamKrawczykSystem<const N: usize> {
    /// Conservative interval enclosure of `F(x0, lambda0)`.
    fn f_anchor(&self, x0: &[f64; N], lambda0: f64) -> [Interval; N];
    /// Conservative interval enclosure of `(D_x F, D_lambda F)` over `x_box x lambda_iv`.
    fn jacobian_param(
        &self,
        x_box: &[Interval; N],
        lambda_iv: Interval,
    ) -> ([[Interval; N]; N], [Interval; N]);
    /// Float approximate inverse `C ≈ (D_x F(x0, lambda0))^{-1}`.
    fn preconditioner(&self, x0: &[f64; N], lambda0: f64) -> Option<[[f64; N]; N]>;
}

/// Certified output of [`krawczyk_param`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParamKrawczykCert<const N: usize> {
    /// Outward-rounded upper bound on `||I - C * [D_x F](X_tube, I)||_inf < 1`.
    pub contraction_q: f64,
    /// Certified transverse offset enclosure `K(Delta, I) ⊂ int(Delta)`.
    pub k_delta: [Interval; N],
    /// Conservative axis-aligned box `X_tube = X_pred + Delta`.
    pub tube_box: [Interval; N],
}

/// Outcome of [`krawczyk_param`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ParamKrawczykProof<const N: usize> {
    /// Unique continuous regular branch `lambda -> x(lambda)` inside the tube.
    Unique(ParamKrawczykCert<N>),
    /// No solution exists anywhere in the tube.
    NoRoot,
}

/// One-shot parameterized Krawczyk contraction along an affine predictor strip.
pub fn krawczyk_param<const N: usize>(
    system: &impl ParamKrawczykSystem<N>,
    x0: &[f64; N],
    tau_x: &[f64; N],
    lambda0: f64,
    lambda_iv: Interval,
    delta_half_widths: &[f64; N],
    budget: &mut Budget,
) -> Outcome<ParamKrawczykProof<N>> {
    if !lambda0.is_finite()
        || lambda_iv.is_empty()
        || !lambda_iv.inf().is_finite()
        || !lambda_iv.sup().is_finite()
        || lambda0 < lambda_iv.inf()
        || lambda0 > lambda_iv.sup()
        || x0.iter().any(|v| !v.is_finite())
        || tau_x.iter().any(|v| !v.is_finite())
        || delta_half_widths
            .iter()
            .any(|r| !r.is_finite() || !(*r > 0.0))
    {
        return Err(Refusal::Empty);
    }

    let zero_spend = Budget::new(0, 0, 0);
    let unresolved = || Refusal::NumericallyUnresolved {
        spent: zero_spend,
        witness: UnresolvedWitness::KrawczykIndeterminate,
    };

    let dl = lambda_iv - interval_at(lambda0);
    let mut x_pred = [Interval::EMPTY; N];
    let mut delta = [Interval::EMPTY; N];
    let mut x_tube = [Interval::EMPTY; N];
    for r in 0..N {
        let Some(&xr) = x0.get(r) else {
            return Err(Refusal::Empty);
        };
        let Some(&tr) = tau_x.get(r) else {
            return Err(Refusal::Empty);
        };
        let Some(&rho) = delta_half_widths.get(r) else {
            return Err(Refusal::Empty);
        };
        let xp = interval_at(xr) + interval_at(tr) * dl;
        let Ok(d_iv) = Interval::try_from((-rho, rho)) else {
            return Err(Refusal::Empty);
        };
        let xt = xp + d_iv;
        if xp.is_empty() || xt.is_empty() || !xt.inf().is_finite() || !xt.sup().is_finite() {
            return Err(Refusal::Empty);
        }
        if let Some(slot) = x_pred.get_mut(r) {
            *slot = xp;
        }
        if let Some(slot) = delta.get_mut(r) {
            *slot = d_iv;
        }
        if let Some(slot) = x_tube.get_mut(r) {
            *slot = xt;
        }
    }

    let Some(c_mat) = system.preconditioner(x0, lambda0) else {
        return Err(unresolved());
    };
    let f0 = system.f_anchor(x0, lambda0);
    let (j_pred_x, j_pred_l) = system.jacobian_param(&x_pred, lambda_iv);
    let (j_tube_x, _) = system.jacobian_param(&x_tube, lambda_iv);

    let f_pred: [Interval; N] = array::from_fn(|r| {
        let f0r = f0.get(r).copied().unwrap_or(Interval::EMPTY);
        let dl_r = j_pred_l.get(r).copied().unwrap_or(Interval::EMPTY);
        let dir_deriv = (0..N).fold(dl_r, |acc, k| {
            let jrk = j_pred_x
                .get(r)
                .and_then(|row| row.get(k))
                .copied()
                .unwrap_or(Interval::EMPTY);
            let tk = tau_x.get(k).copied().unwrap_or(0.0);
            acc + jrk * interval_at(tk)
        });
        f0r + dir_deriv * dl
    });

    let mut q_upper = 0.0_f64;
    let mut k_delta = [Interval::EMPTY; N];
    for r in 0..N {
        let cf = (0..N).fold(interval_at(0.0), |acc, k| {
            let crk = c_mat
                .get(r)
                .and_then(|row| row.get(k))
                .copied()
                .unwrap_or(0.0);
            let fk = f_pred.get(k).copied().unwrap_or(Interval::EMPTY);
            acc + interval_at(crk) * fk
        });
        let mut m_delta = interval_at(0.0);
        let mut row_abs_sum = interval_at(0.0);
        for c in 0..N {
            let id_rc = interval_at(if r == c { 1.0 } else { 0.0 });
            let m_rc = (0..N).fold(id_rc, |acc, k| {
                let crk = c_mat
                    .get(r)
                    .and_then(|row| row.get(k))
                    .copied()
                    .unwrap_or(0.0);
                let jkc = j_tube_x
                    .get(k)
                    .and_then(|row| row.get(c))
                    .copied()
                    .unwrap_or(Interval::EMPTY);
                acc - interval_at(crk) * jkc
            });
            if m_rc.is_empty() || !m_rc.inf().is_finite() || !m_rc.sup().is_finite() {
                return Err(unresolved());
            }
            let mag = m_rc.inf().abs().max(m_rc.sup().abs());
            row_abs_sum = row_abs_sum + Interval::try_from((0.0, mag)).unwrap_or(Interval::EMPTY);
            let dc = delta.get(c).copied().unwrap_or(Interval::EMPTY);
            m_delta = m_delta + m_rc * dc;
        }
        if row_abs_sum.is_empty() || !row_abs_sum.sup().is_finite() {
            return Err(unresolved());
        }
        q_upper = q_upper.max(row_abs_sum.sup());
        let kr = -cf + m_delta;
        if let Some(slot) = k_delta.get_mut(r) {
            *slot = kr;
        }
    }

    if k_delta
        .iter()
        .zip(delta.iter())
        .any(|(kv, dv)| kv.is_empty() || kv.intersection(*dv).is_empty())
    {
        return Ok(Certified::new(
            ParamKrawczykProof::NoRoot,
            certificate(budget),
        ));
    }

    let strict_interior = k_delta
        .iter()
        .zip(delta.iter())
        .all(|(kv, dv)| !kv.is_empty() && kv.inf() > dv.inf() && kv.sup() < dv.sup());
    if q_upper < 1.0 && strict_interior {
        return Ok(Certified::new(
            ParamKrawczykProof::Unique(ParamKrawczykCert {
                contraction_q: q_upper,
                k_delta,
                tube_box: x_tube,
            }),
            certificate(budget),
        ));
    }

    Err(unresolved())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TwoRoots;

    impl KrawczykSystem<1> for TwoRoots {
        fn f_point(&self, x: &[f64; 1]) -> [Interval; 1] {
            let v = interval_at(x[0]);
            [v * v - interval_at(1.0)]
        }

        fn jacobian(&self, b: &[Interval; 1]) -> [[Interval; 1]; 1] {
            [[interval_at(2.0) * b[0]]]
        }

        fn preconditioner(&self, x: &[f64; 1]) -> Option<[[f64; 1]; 1]> {
            let d = 2.0 * x[0];
            (d.abs() > 1.0e-12).then_some([[1.0 / d]])
        }
    }

    #[test]
    fn krawczyk_does_not_claim_unique_when_two_roots_exist_in_start() {
        let start = [Interval::try_from((-2.0, 2.0)).unwrap_or(Interval::EMPTY)];
        let mut budget = Budget::new(32, 0, 8);
        let outcome = krawczyk(&TwoRoots, &start, &mut budget);
        assert!(
            outcome.is_err(),
            "x^2 - 1 on [-2, 2] has two roots and must never certify Unique, got {outcome:?}"
        );
    }

    #[test]
    fn krawczyk_certifies_unique_after_draining_non_root_siblings() {
        let start = [Interval::try_from((0.2, 2.0)).unwrap_or(Interval::EMPTY)];
        let mut budget = Budget::new(32, 0, 8);
        let outcome = krawczyk(&TwoRoots, &start, &mut budget);
        assert!(
            matches!(outcome, Ok(ref cert) if cert.value == KrawczykProof::Unique),
            "x^2 - 1 on [0.2, 2.0] has a single root at +1, got {outcome:?}"
        );
    }

    #[test]
    fn isolate_roots_never_falsely_certifies_empty_on_near_double_root() {
        // p(t) = (t - 1/3)^2 - 1e-16 in Bernstein basis on [0, 1]:
        // B_0 = 1/9 - 1e-16, B_1 = -2/9 - 1e-16, B_2 = 4/9 - 1e-16.
        // Wait: (t - 1/3)^2 = (1 - t)^2*(1/9) + 2*t*(1-t)*(-2/9) + t^2*(4/9).
        let eps = 1.0e-16;
        let coeffs = [1.0 / 9.0 - eps, -2.0 / 9.0 - eps, 4.0 / 9.0 - eps];
        let mut budget = Budget::new(128, 0, 32);
        let outcome = isolate_roots(&coeffs, (0.0, 1.0), 1.0e-6, &mut budget);
        if let Ok(cert) = outcome {
            assert!(
                !cert.value.is_empty(),
                "near-double root must never certify zero roots"
            );
        }
    }
}
