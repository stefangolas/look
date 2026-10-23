//! LP-ADM-2I-PAIR-CONTACT-SYSTEM — the certified `R^4` pair contact system and
//! its reduction to the landed `R^3 -> R^2` chart machinery.
//!
//! Chain: 2A -> 2B -> 2C -> 2D -> 2E, 2H -> **2I (this)**. LP-ADM-2H landed the
//! full projection->march->provenance->stitch composition and named its own
//! blocker: the landed [`ContactSystem`] is `F : R^3 -> R^2` (two equations,
//! three variables), while a candidate patch pair's contact system is
//! `G(u,v,s,t) = P_p(u,v) - P_q(s,t) : R^4 -> R^3` (three equations, four
//! variables). This leaf supplies the missing piece: a certified reduction of
//! `G` to the landed `ContactSystem` shape, and certified seed sourcing.
//!
//! # The reduction (one certified scalar elimination)
//!
//! The pair's common parameter box is `(u, v)` for the source operand `P` and
//! `(s, t)` for the other operand `Q`. The reduction eliminates `t`:
//!
//! * the elimination equation component `e` is the canonical first component
//!   (ascending) whose interval partial `dG_e/dt` excludes zero over the
//!   working box;
//! * the implicit function theorem then defines `t = phi(u,v,s)` locally; the
//!   scalar equation `G_e(u,v,s,t) = 0` is certified over a parameter box by one
//!   interval-Newton/Krawczyk step: with `T` the working `t`-interval and
//!   `m = mid(T)`, the operator `N = m - G_e(U,V,S,m) / (dG_e/dt)(U,V,S,T)`
//!   satisfies `N ⊆ interior(T)` and `0 ∉ (dG_e/dt)(U,V,S,T)`, so for every
//!   `(u,v,s)` in the box there is exactly one root in `T` and it lies in `N`;
//! * the reduced system `F(u,v,s) = (G_a(u,v,s,phi), G_b(u,v,s,phi))` for the
//!   remaining two components `a, b` is `R^3 -> R^2` — exactly the landed
//!   [`ContactSystem`] trait — with `phi`'s certified range `N` carried into
//!   every interval evaluation with outward rounding. The reduced coordinates
//!   map to the landed `(x, y, t)` as `(u, v, s)`, so the source operand's
//!   `(u, v)` is the projection plane (2H's fixed axes-0,1 convention).
//!
//! The reduction is composition over landed machinery, not new SSI theory
//! (pre-made judgement 1): the scalar certificate uses the house
//! midpoint-inverse/outward-rounding discipline of `chart_inclusion`, and the
//! reduced system is consumed unchanged by the landed cover/chart/march leaves.
//!
//! # Per-leaf granularity (the r2 re-scope)
//!
//! Over the pair's unit box every component's `dG_e/dt` contains zero for real
//! spline patches (the measured r1 finding), so the r2 amendment moves the
//! working granularity to the landed broad-phase leaf boxes
//! (`bd_bridge::hull_contact_leaf_boxes`). [`project_candidate_pair`] reduces,
//! seeds, covers, and marches each leaf over THAT leaf's box; adjacent leaves'
//! fragments join only through the landed `on_curve` parametric incidence, with
//! the leaf's certified marching interval as the parameter; cross-pair joins
//! stay on the landed `SeamIdentity` seam path. A leaf that refuses is counted
//! by its typed class and skipped, never a pair-level refusal unless every leaf
//! refuses.
//!
//! # Certified seeds
//!
//! A seed is never approximated (pre-made judgement 2). Each candidate leaf box
//! is refined by a certified `2 x 2` Krawczyk solve of the reduced system with
//! the canonical first coordinate fixed: a point-Newton polish (with `t`
//! recovered through `phi`) supplies a starting box, and the Krawczyk
//! containment `K(B) ⊆ B` is the certificate. The fixed coordinate is sampled
//! across the leaf so the curve need not cross the box centre. A leaf with no
//! certified seed refuses [`PairRefusal::SeedUnavailable`] and no approximate
//! seed is ever consumed.
//!
//! # Sub-leaf seed isolation (the r3 re-scope)
//!
//! The r2 witness falsified leaf-granularity seeding: a product leaf box
//! (`pc x qc`) is far wider than the implicit-function certificate's radius of
//! validity, so the landed `2 x 2` solve closed on zero of the 415 eliminated
//! monocoque leaves. The r3 amendment fixes the GRANULARITY of the seed stage,
//! not the theory: the seed box need not be the leaf box. [`isolate_seed`] runs
//! a certified branch-and-bound over the eliminated leaf's sub-boxes. The queue
//! is canonical (split the widest of the four axes at its midpoint, ties to the
//! lowest axis index; children pushed low then high, FIFO). A sub-box is pruned
//! when the landed pair residual excludes zero in ANY component (`0 ∉ G_i`,
//! certified exclusion, no tolerance). A sub-box is accepted when the LANDED
//! `2 x 2` Krawczyk solve closes on it, trying each of the three reduced
//! coordinate slices in canonical order (fix `u` / fix `v` / fix `s` at the
//! sub-box midpoint — the r2 single fixed-slice choice was the recorded
//! defect). The depth cap, node budget and MIN_BOX floor bound the work; a leaf
//! whose queue empties or bottoms out refuses [`PairRefusal::SeedUnavailable`]
//! (unchanged vocabulary) and is counted in the census. No approximate seed is
//! ever consumed — the accept test IS the landed Krawczyk certificate.
//!
//! # Subdivision-tightened prune (the r4 re-scope, LP-ADM-2K)
//!
//! The r3 corpus diagnostic measured an honest stop: the prune never fired
//! (0/2,000,000 sub-boxes excluded) because a single coordinate control hull
//! over a sub-box of a large spline patch is a hopelessly loose enclosure of
//! the patch range. The r4 amendment fixes the PRUNE'S ENCLOSURE, not the
//! search: [`SurfacePatch::range_tightened`] encloses each patch image over a
//! sub-box by canonical widest-axis subdivision (the landed Bernstein adapter
//! overrides it with the exact de Casteljau child control hull), and
//! [`pair_excludes_zero_tightened`] runs `0 notin G_i` on the tightened ranges.
//! The landed branch-and-bound loop, split rule, accept test and budget stand
//! verbatim; only the exclusion test is upgraded. Each patch's tightened range
//! is computed once per visited sub-box and reused across the residual
//! components. Soundness is inherited: the tightened range still encloses the
//! patch image, so a root-containing sub-box is never removed. `SeedIsolation`
//! records the `pruned` and `phi_hits` counters so the census distinguishes a
//! firing prune from a reachable elimination certificate.
//!
//! # Determinism
//!
//! The elimination component is the canonical first admissible per leaf; leaf
//! boxes are tried in their given (canonical) order; the fixed seed coordinate
//! is sampled in canonical ascending order; the isolation queue order, split
//! rule and slice order are canonical. Identical input gives identical output.
//!
//! # Scope
//!
//! This module is additive and inert: nothing runs outside the `LOOK_TRACE`
//! census, and the certified boolean funnel is untouched. It adds no SSI theory
//! and generalizing the chart machinery itself to `R^4` is explicitly out of
//! scope (pre-made judgement 1).

use std::collections::VecDeque;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::atlas::arrangement::{CandidateSsiRecord, ParametricIncidence, StitchFragment};
use crate::atlas::chart_inclusion::{ContactBox, ContactJacobian, ContactSystem, Interval};
use crate::atlas::contract::{next_down, next_up};
use crate::atlas::coverage::CoverageCounts;
use crate::atlas::trace_march::{
    MarchCensus, MarchConfig, MarchRefusal, PairSsi, SeamTable, project_leaf, stitch_pairs,
};

/// A parametric surface patch `P : [0,1]^2 -> R^3` with certified interval
/// evaluations.
///
/// The interval methods return coordinate-wise outward-rounded enclosures: the
/// image of the whole parameter rectangle under the point map, and of its
/// coordinate derivatives. The point map is used only for telemetry and the
/// scalar Newton polish; every certificate is built from the interval methods.
pub trait SurfacePatch {
    /// The exact point `P(u, v)`.
    fn point(&self, u: f64, v: f64) -> [f64; 3];
    /// The outward-rounded coordinate enclosure of `P` over `u x v`.
    fn range(&self, u: Interval, v: Interval) -> [Interval; 3];
    /// The outward-rounded coordinate enclosure of `dP/du` over `u x v`.
    fn derivative_u(&self, u: Interval, v: Interval) -> [Interval; 3];
    /// The outward-rounded coordinate enclosure of `dP/dv` over `u x v`.
    fn derivative_v(&self, u: Interval, v: Interval) -> [Interval; 3];

    /// The outward-rounded coordinate enclosure of `P` over `u x v`, tightened
    /// by canonical subdivision (LP-ADM-2K, pre-made judgement 1).
    ///
    /// The parameter box is recursively split on its wider axis at the midpoint
    /// (ties to `u`), `depth` levels deep, and [`range`](Self::range) is unioned
    /// over the `2^depth` leaf cells. Because the Bernstein interval enclosure
    /// contracts as the cell shrinks, the union is a strictly tighter certified
    /// enclosure than a single `range(u, v)` call away from the patch's
    /// control-net corners — the subdivision-tightening property. An adapter
    /// backed by an exact Bernstein net overrides this with the de Casteljau
    /// child control hull at each leaf (the tightest enclosure at that level);
    /// the default is exact for the landed analytic adapters, so their tightened
    /// enclosure is the plain range and no work is added.
    fn range_tightened(&self, u: Interval, v: Interval, depth: u32) -> [Interval; 3] {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        let mut stack: Vec<(Interval, Interval, u32)> = vec![(u, v, depth)];
        while let Some((cu, cv, d)) = stack.pop() {
            if d == 0 {
                let r = self.range(cu, cv);
                for axis in 0..3 {
                    lo[axis] = lo[axis].min(r[axis][0]);
                    hi[axis] = hi[axis].max(r[axis][1]);
                }
                continue;
            }
            let (u0, u1, v0, v1) = split_widest_interval(cu, cv);
            stack.push((u0, v0, d - 1));
            stack.push((u1, v1, d - 1));
        }
        [[lo[0], hi[0]], [lo[1], hi[1]], [lo[2], hi[2]]]
    }
}

/// The pair's common parameter box: the source operand's `(u, v)` rectangle and
/// the other operand's `(s, t)` rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PairBox {
    /// The source operand's `(u, v)` rectangle.
    pub p: [Interval; 2],
    /// The other operand's `(s, t)` rectangle.
    pub q: [Interval; 2],
}

impl PairBox {
    /// The pair's unit parameter box.
    pub fn unit() -> Self {
        PairBox {
            p: [[0.0, 1.0], [0.0, 1.0]],
            q: [[0.0, 1.0], [0.0, 1.0]],
        }
    }

    /// Builds a pair box from the two parameter rectangles.
    pub fn new(p: [Interval; 2], q: [Interval; 2]) -> Self {
        PairBox { p, q }
    }

    /// Whether every axis is finite and ordered.
    pub fn valid(&self) -> bool {
        self.p
            .iter()
            .chain(self.q.iter())
            .all(|axis| axis[0].is_finite() && axis[1].is_finite() && axis[0] <= axis[1])
    }
}

/// Why the pair contact system could not be reduced or projected.
#[derive(Debug, Clone, PartialEq)]
pub enum PairRefusal {
    /// No elimination component has a `t`-partial excluding zero over the
    /// working box: the implicit-function reduction does not apply.
    NoElimination,
    /// No candidate leaf box certified a root through the Krawczyk solve: the
    /// pair has no certified seed and no approximate seed is substituted.
    SeedUnavailable,
    /// The landed 2H projection refused the reduced system (typed, unchanged).
    Projection(MarchRefusal),
}

impl PairRefusal {
    /// The stable machine slug of this refusal.
    pub fn code(&self) -> &'static str {
        match self {
            PairRefusal::NoElimination => "no_elimination",
            PairRefusal::SeedUnavailable => "seed_unavailable",
            PairRefusal::Projection(_) => "projection_refused",
        }
    }
}

/// A certified seed: a point proven to lie in the same component as a root of
/// the reduced system, and the certified box the Krawczyk operator returned.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeedCertificate {
    /// The certified seed point `(u, v, s)`.
    pub point: [f64; 3],
    /// The certified box containing a root.
    pub domain: ContactBox,
}

/// The bounded branch-and-bound configuration of the sub-leaf seed isolation
/// (LP-ADM-2J): the depth cap, the node budget and the MIN_BOX floor. The
/// depth cap and floor bound the pathological case; the node budget bounds the
/// visited sub-box count so a leaf refuses typed rather than overrunning
/// (pre-made judgement 3).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SeedIsolationConfig {
    /// The maximum sub-box subdivision depth within one leaf.
    pub max_depth: u32,
    /// The maximum sub-boxes visited within one leaf.
    pub max_nodes: usize,
    /// The widest-axis floor below which a sub-box is not subdivided further.
    pub min_width: f64,
}

impl SeedIsolationConfig {
    /// Builds an isolation configuration.
    pub fn new(max_depth: u32, max_nodes: usize, min_width: f64) -> Self {
        SeedIsolationConfig {
            max_depth,
            max_nodes,
            min_width,
        }
    }
}

impl Default for SeedIsolationConfig {
    fn default() -> Self {
        SeedIsolationConfig {
            max_depth: 32,
            max_nodes: 2048,
            min_width: 1.0e-10,
        }
    }
}

/// The recorded outcome of the sub-leaf seed isolation over one eliminated
/// leaf: the certified seed (if any), the accepted sub-box (or the leaf when
/// refused), the sub-boxes visited in canonical pop order (the determinism
/// trace), and the maximum depth reached.
#[derive(Debug, Clone, PartialEq)]
pub struct SeedIsolation {
    /// The certified seed, or `None` when the isolation refused.
    pub certificate: Option<SeedCertificate>,
    /// The accepted sub-box, or the leaf when the isolation refused.
    pub domain: PairBox,
    /// The sub-boxes visited, in canonical pop order.
    pub visited: Vec<PairBox>,
    /// The maximum sub-box depth reached.
    pub depth: u32,
    /// The sub-boxes removed by the subdivision-tightened exclusion prune
    /// (LP-ADM-2K; measurement only).
    pub pruned: usize,
    /// The sub-boxes where the scalar elimination certificate `phi_range` held
    /// (LP-ADM-2K; measurement only). Zero means the accept gate was never
    /// reachable, not that the seed solve failed.
    pub phi_hits: usize,
    /// Whether the node budget stopped the search with sub-boxes still queued
    /// (LP-ADM-2K; measurement only). The typed `SeedUnavailable` refusal is
    /// identical either way; this distinguishes budget exhaustion from a
    /// queue that emptied (no root / fully pruned).
    pub budget_exhausted: bool,
}

impl SeedIsolation {
    /// The number of sub-boxes visited.
    pub fn nodes(&self) -> usize {
        self.visited.len()
    }

    /// Whether the isolation certified a seed.
    pub fn accepted(&self) -> bool {
        self.certificate.is_some()
    }
}

/// The reduced pair contact system: `F : R^3 -> R^2` over the reduced
/// coordinates `(u, v, s)`, with `t` eliminated through the certified scalar
/// function `phi`.
pub struct ReducedPair<'a, P: SurfacePatch, Q: SurfacePatch> {
    p: &'a P,
    q: &'a Q,
    box_: PairBox,
    elimination: usize,
    reduced: [usize; 2],
}

impl<'a, P: SurfacePatch, Q: SurfacePatch> ReducedPair<'a, P, Q> {
    /// The elimination component `e` (`0..3`).
    pub fn elimination(&self) -> usize {
        self.elimination
    }

    /// The two remaining (reduced) components, ascending.
    pub fn reduced_axes(&self) -> [usize; 2] {
        self.reduced
    }

    /// A copy of this reduction over a different pair box, keeping the same
    /// elimination component. Used for per-candidate seed refinement.
    pub fn with_box(&self, box_: PairBox) -> ReducedPair<'a, P, Q> {
        ReducedPair {
            p: self.p,
            q: self.q,
            box_,
            elimination: self.elimination,
            reduced: self.reduced,
        }
    }

    /// The `r`-th component of `G = P - Q` at a point.
    fn g_point(&self, u: f64, v: f64, s: f64, t: f64) -> [f64; 3] {
        let a = self.p.point(u, v);
        let b = self.q.point(s, t);
        [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
    }

    /// The interval enclosure of the `r`-th component of `G` over
    /// `(u, v, s, t)`.
    fn g_component(
        &self,
        r: usize,
        u: Interval,
        v: Interval,
        s: Interval,
        t: Interval,
    ) -> Interval {
        let a = self.p.range(u, v)[r];
        let b = self.q.range(s, t)[r];
        iv_sub(a, b)
    }

    /// The interval enclosure of `dG_r/dw` over `(u, v, s, t)`, with
    /// `w = 0,1,2,3` naming `u, v, s, t` in turn.
    fn g_partial(
        &self,
        r: usize,
        w: usize,
        u: Interval,
        v: Interval,
        s: Interval,
        t: Interval,
    ) -> Interval {
        match w {
            0 => self.p.derivative_u(u, v)[r],
            1 => self.p.derivative_v(u, v)[r],
            2 => iv_neg(self.q.derivative_u(s, t)[r]),
            _ => iv_neg(self.q.derivative_v(s, t)[r]),
        }
    }

    /// The certified range of `phi` over `(u, v, s)`, or `None` when the scalar
    /// interval-Newton certificate fails over this box.
    ///
    /// One interval-Newton step on `G_e(u,v,s,t) = 0`: with `T` the working
    /// `t`-interval, `m = mid(T)`, `N = m - G_e(U,V,S,m) / (dG_e/dt)(U,V,S,T)`.
    /// The certificate is `0 ∉ (dG_e/dt)(U,V,S,T)` and `N ⊆ interior(T)`.
    fn phi_range(&self, u: Interval, v: Interval, s: Interval) -> Option<Interval> {
        let t = self.box_.q[1];
        if !t[0].is_finite() || !t[1].is_finite() || t[0] > t[1] {
            return None;
        }
        let m = iv_mid(t);
        let center = self.g_component(self.elimination, u, v, s, degenerate(m));
        let derivative = self.g_partial(self.elimination, 3, u, v, s, t);
        if iv_contains_zero(derivative) {
            return None;
        }
        let n = iv_sub(degenerate(m), iv_div(center, derivative)?);
        if !n[0].is_finite() || !n[1].is_finite() {
            return None;
        }
        if n[0] <= t[0] || n[1] >= t[1] {
            return None;
        }
        Some([next_down(n[0]), next_up(n[1])])
    }

    /// The scalar Newton polish of `phi` at a point (telemetry only).
    fn phi_point(&self, u: f64, v: f64, s: f64) -> f64 {
        let mut t = iv_mid(self.box_.q[1]);
        for _ in 0..64 {
            let residual = self.g_point(u, v, s, t)[self.elimination];
            let derivative = iv_mid(self.g_partial(
                self.elimination,
                3,
                degenerate(u),
                degenerate(v),
                degenerate(s),
                degenerate(t),
            ));
            if !derivative.is_finite() || derivative == 0.0 {
                return t;
            }
            let next = t - residual / derivative;
            if !next.is_finite() {
                return t;
            }
            if (next - t).abs() <= 1.0e-15 * (1.0 + next.abs()) {
                return next;
            }
            t = next;
        }
        t
    }

    /// The interval midpoint of `dG_r/dw` at a point (`w = 0..3` names
    /// `u, v, s, t`).
    fn point_partial(&self, r: usize, w: usize, u: f64, v: f64, s: f64, t: f64) -> f64 {
        iv_mid(self.g_partial(
            r,
            w,
            degenerate(u),
            degenerate(v),
            degenerate(s),
            degenerate(t),
        ))
    }

    /// The point-Newton polish of the reduced system at any fixed coordinate
    /// `fixed_axis`: `t` is recovered through [`ReducedPair::phi_point`] and the
    /// `2 x 2` point Jacobian in the two free coordinates includes `phi`'s
    /// dependence. The polish is a starting box only; it is never itself a
    /// certificate.
    fn seed_polish_axis(
        &self,
        fixed_axis: usize,
        fixed: f64,
        a0: f64,
        b0: f64,
    ) -> Option<[f64; 2]> {
        let free = free_axes(fixed_axis);
        let mut x = [a0, b0];
        for _ in 0..64 {
            let mut point = [0.0_f64; 3];
            point[fixed_axis] = fixed;
            point[free[0]] = x[0];
            point[free[1]] = x[1];
            let t = self.phi_point(point[0], point[1], point[2]);
            if !t.is_finite() {
                return None;
            }
            let g = self.g_point(point[0], point[1], point[2], t);
            let f = [g[self.reduced[0]], g[self.reduced[1]]];
            let ge_t = self.point_partial(self.elimination, 3, point[0], point[1], point[2], t);
            if ge_t == 0.0 || !ge_t.is_finite() {
                return None;
            }
            let mut jacobian = [[0.0_f64; 2]; 2];
            for (row, component) in self.reduced.iter().enumerate() {
                for (col, w) in free.iter().enumerate() {
                    let ga_w = self.point_partial(*component, *w, point[0], point[1], point[2], t);
                    let ga_t = self.point_partial(*component, 3, point[0], point[1], point[2], t);
                    let ge_w =
                        self.point_partial(self.elimination, *w, point[0], point[1], point[2], t);
                    jacobian[row][col] = ga_w - ga_t * ge_w / ge_t;
                }
            }
            let determinant = jacobian[0][0] * jacobian[1][1] - jacobian[0][1] * jacobian[1][0];
            if determinant == 0.0 || !determinant.is_finite() {
                return None;
            }
            let d0 = (-f[0] * jacobian[1][1] + f[1] * jacobian[0][1]) / determinant;
            let d1 = (jacobian[1][0] * f[0] - jacobian[0][0] * f[1]) / determinant;
            if !d0.is_finite() || !d1.is_finite() {
                return None;
            }
            x[0] += d0;
            x[1] += d1;
            if !x[0].is_finite() || !x[1].is_finite() {
                return None;
            }
            if d0.abs() <= 1.0e-14 * (1.0 + x[0].abs()) && d1.abs() <= 1.0e-14 * (1.0 + x[1].abs())
            {
                return Some(x);
            }
        }
        None
    }
}

impl<P: SurfacePatch, Q: SurfacePatch> ContactSystem for ReducedPair<'_, P, Q> {
    fn residual(&self, point: [f64; 3]) -> [f64; 2] {
        let t = self.phi_point(point[0], point[1], point[2]);
        let g = self.g_point(point[0], point[1], point[2], t);
        [g[self.reduced[0]], g[self.reduced[1]]]
    }

    fn residual_interval(&self, domain: &ContactBox) -> [Interval; 2] {
        match self.phi_range(domain[0], domain[1], domain[2]) {
            Some(t) => [
                self.g_component(self.reduced[0], domain[0], domain[1], domain[2], t),
                self.g_component(self.reduced[1], domain[0], domain[1], domain[2], t),
            ],
            // The elimination certificate does not hold over this box: no
            // reduced residual can be certified, so the sound enclosure is the
            // universal interval (never a fabricated narrow one).
            None => [iv_universal(), iv_universal()],
        }
    }

    fn jacobian(&self, domain: &ContactBox) -> ContactJacobian {
        let Some(t) = self.phi_range(domain[0], domain[1], domain[2]) else {
            return [[iv_universal(); 3]; 2];
        };
        let elimination = self.elimination;
        let ge_t = self.g_partial(elimination, 3, domain[0], domain[1], domain[2], t);

        // `dphi/dw = -(dG_e/dw) / (dG_e/dt)` for `w = u, v, s`.
        let mut dphi = [iv_universal(); 3];
        for (w, slot) in dphi.iter_mut().enumerate() {
            let ge_w = self.g_partial(elimination, w, domain[0], domain[1], domain[2], t);
            *slot = iv_div(iv_neg(ge_w), ge_t).unwrap_or_else(iv_universal);
        }

        let mut jacobian = [[iv_universal(); 3]; 2];
        for (row, component) in self.reduced.iter().enumerate() {
            for (w, slot) in jacobian[row].iter_mut().enumerate() {
                let ga_w = self.g_partial(*component, w, domain[0], domain[1], domain[2], t);
                let ga_t = self.g_partial(*component, 3, domain[0], domain[1], domain[2], t);
                *slot = iv_add(ga_w, iv_mul(ga_t, dphi[w]));
            }
        }
        jacobian
    }
}

/// Reduces the pair contact system `G(u,v,s,t) = P(u,v) - Q(s,t)` to the landed
/// `R^3 -> R^2` shape over `box_`.
///
/// The elimination component is the canonical first component whose interval
/// `t`-partial excludes zero over `box_`; if none does, the derivation does not
/// apply and the reduction refuses [`PairRefusal::NoElimination`].
pub fn reduce_pair<'a, P: SurfacePatch, Q: SurfacePatch>(
    p: &'a P,
    q: &'a Q,
    box_: PairBox,
) -> Result<ReducedPair<'a, P, Q>, PairRefusal> {
    if !box_.valid() {
        return Err(PairRefusal::NoElimination);
    }
    let probe = ReducedPair {
        p,
        q,
        box_,
        elimination: 0,
        reduced: [1, 2],
    };
    for elimination in 0..3 {
        let derivative =
            probe.g_partial(elimination, 3, box_.p[0], box_.p[1], box_.q[0], box_.q[1]);
        if !iv_contains_zero(derivative) && derivative[0].is_finite() && derivative[1].is_finite() {
            let reduced = match elimination {
                0 => [1, 2],
                1 => [0, 2],
                _ => [0, 1],
            };
            return Ok(ReducedPair {
                p,
                q,
                box_,
                elimination,
                reduced,
            });
        }
    }
    Err(PairRefusal::NoElimination)
}

/// Certifies a root of the reduced system inside `box_` by the landed `2 x 2`
/// interval-Newton/Krawczyk solve at the fixed FIRST reduced coordinate.
///
/// The free coordinates are the two non-fixed axes; the Krawczyk operator
/// `K(B) = m - Y F(m) + (I - Y J(B))(B - m)` proves a root when `K(B) ⊆ B`
/// (Brouwer). This is the landed r1/r2 single-slice sampling solve: the fixed
/// coordinate is sampled across the box (33 deterministic samples), a
/// point-Newton polish supplies a starting box, and the Krawczyk containment is
/// the certificate. It is retained for the landed 2I suite; the production
/// per-leaf stage is [`isolate_seed`], which shrinks the box first and tries
/// each of the three coordinate slices (pre-made judgement 2).
pub fn certify_seed<P: SurfacePatch, Q: SurfacePatch>(
    system: &ReducedPair<'_, P, Q>,
    box_: ContactBox,
) -> Option<SeedCertificate> {
    certify_seed_axis(system, box_, 0)
}

/// The landed `2 x 2` Krawczyk seed solve at one fixed reduced coordinate.
///
/// The fixed coordinate `fixed_axis` is sampled across `box_` (33 deterministic
/// samples); at each sample the two free coordinates are polished by point
/// Newton (with `t` recovered through `phi`) and a `2 x 2` Krawczyk box of
/// increasing radius around the polish is tried. The containment is the
/// certificate, never the polish. `certify_seed` is the `fixed_axis == 0` case.
fn certify_seed_axis<P: SurfacePatch, Q: SurfacePatch>(
    system: &ReducedPair<'_, P, Q>,
    box_: ContactBox,
    fixed_axis: usize,
) -> Option<SeedCertificate> {
    for axis in &box_ {
        if !axis[0].is_finite() || !axis[1].is_finite() || axis[0] > axis[1] {
            return None;
        }
    }
    let free = free_axes(fixed_axis);
    const SAMPLES: usize = 33;
    for index in 0..SAMPLES {
        let fraction = index as f64 / (SAMPLES - 1) as f64;
        let fixed = box_[fixed_axis][0] + (box_[fixed_axis][1] - box_[fixed_axis][0]) * fraction;
        if let Some(polished) = system.seed_polish_axis(
            fixed_axis,
            fixed,
            iv_mid(box_[free[0]]),
            iv_mid(box_[free[1]]),
        ) {
            if polished[0] >= box_[free[0]][0]
                && polished[0] <= box_[free[0]][1]
                && polished[1] >= box_[free[1]][0]
                && polished[1] <= box_[free[1]][1]
            {
                for radius in [1.0e-9, 1.0e-7, 1.0e-5, 1.0e-3, 1.0e-2, 1.0e-1] {
                    let b = [
                        [polished[0] - radius, polished[0] + radius],
                        [polished[1] - radius, polished[1] + radius],
                    ];
                    if let Some(certificate) = certified_slice(system, fixed_axis, fixed, free, b) {
                        return Some(certificate);
                    }
                }
            }
        }
    }
    None
}

/// Isolates a certified seed within one eliminated leaf by a bounded certified
/// branch-and-bound over the leaf's sub-boxes (LP-ADM-2J, pre-made judgement 2).
///
/// The queue is canonical: split the widest of the leaf's four axes at its
/// midpoint (ties to the lowest axis index), children pushed low then high,
/// FIFO. A sub-box is pruned when the landed pair residual excludes zero in ANY
/// component (`0 ∉ G_i`, certified exclusion, no tolerance). A sub-box is
/// accepted when the landed `2 x 2` Krawczyk solve closes on it, trying each of
/// the three reduced coordinate slices in canonical order. The depth cap, node
/// budget and MIN_BOX floor bound the work; a leaf whose queue empties or
/// bottoms out refuses with `certificate: None` (typed `SeedUnavailable` at the
/// pair level) and no approximate seed is ever consumed.
pub fn isolate_seed<P: SurfacePatch, Q: SurfacePatch>(
    system: &ReducedPair<'_, P, Q>,
    leaf: PairBox,
    config: SeedIsolationConfig,
) -> SeedIsolation {
    let mut visited: Vec<PairBox> = Vec::new();
    let mut depth = 0u32;
    let mut pruned = 0usize;
    let mut phi_hits = 0usize;
    let mut queue: VecDeque<(PairBox, u32)> = VecDeque::new();
    if leaf.valid() {
        queue.push_back((leaf, 0));
    }
    while visited.len() < config.max_nodes {
        let Some((sub, sub_depth)) = queue.pop_front() else {
            break;
        };
        visited.push(sub);
        depth = depth.max(sub_depth);
        // The upgraded exclusion test (pre-made judgement 1): the landed
        // control-hull residual is replaced by the subdivision-tightened
        // residual. The search loop, split rule, accept test and budget are
        // otherwise unchanged; the tightened enclosure is computed once per
        // visited sub-box (the branch-and-bound is a tree, so no sub-box is
        // revisited and no separate cache is needed).
        if pair_excludes_zero_tightened(system, &sub, SEED_PRUNE_SUBDIVISION_DEPTH) {
            pruned += 1;
            continue;
        }
        let sub_system = system.with_box(sub);
        if sub_system.phi_range(sub.p[0], sub.p[1], sub.q[0]).is_some() {
            phi_hits += 1;
        }
        if let Some(certificate) = certify_sub_box(&sub_system, &sub) {
            return SeedIsolation {
                certificate: Some(certificate),
                domain: sub,
                visited,
                depth,
                pruned,
                phi_hits,
                budget_exhausted: false,
            };
        }
        if sub_depth >= config.max_depth || widest_width(&sub) <= config.min_width {
            continue;
        }
        let (left, right) = split_pair_box(&sub);
        queue.push_back((left, sub_depth + 1));
        queue.push_back((right, sub_depth + 1));
    }
    let budget_exhausted = visited.len() >= config.max_nodes && !queue.is_empty();
    SeedIsolation {
        certificate: None,
        domain: leaf,
        visited,
        depth,
        pruned,
        phi_hits,
        budget_exhausted,
    }
}

/// Whether the landed pair residual `G = P - Q` excludes zero in any component
/// over `box_`: the certified exclusion prune. Sound: a sub-box containing a
/// root has every component's interval residual containing zero.
pub fn pair_excludes_zero<P: SurfacePatch, Q: SurfacePatch>(
    system: &ReducedPair<'_, P, Q>,
    box_: &PairBox,
) -> bool {
    (0..3).any(|r| {
        let g = system.g_component(r, box_.p[0], box_.p[1], box_.q[0], box_.q[1]);
        !iv_contains_zero(g)
    })
}

/// The canonical subdivision-tightening depth of the seed-isolation exclusion
/// prune (LP-ADM-2K): each visited sub-box's patch ranges are enclosed by two
/// canonical widest-axis subdivision levels (`2^2 = 4` leaf cells per patch).
/// The depth is fixed so the prune work per sub-box is bounded and the trace is
/// deterministic (pre-made judgements 1 and 5).
pub const SEED_PRUNE_SUBDIVISION_DEPTH: u32 = 2;

/// The subdivision-tightened certified exclusion prune (LP-ADM-2K): whether
/// `G = P - Q` excludes zero in any component over `box_` when each patch's
/// image range is enclosed by `depth` levels of subdivision tightening.
///
/// Soundness is inherited, not re-proven (pre-made judgement 2): the tightened
/// range still encloses the patch image, so `0 notin G_r` is still a certified
/// exclusion and a root-containing sub-box is never removed. The tightening
/// only makes the exclusion fire away from the contact curve, where the landed
/// single control-hull evaluation straddled zero.
///
/// Each patch's tightened range is computed once and reused across the three
/// residual components (the patch enclosure does not depend on `r`), so the
/// prune spends its budget on subdivision rather than redundant re-evaluation.
pub fn pair_excludes_zero_tightened<P: SurfacePatch, Q: SurfacePatch>(
    system: &ReducedPair<'_, P, Q>,
    box_: &PairBox,
    depth: u32,
) -> bool {
    let p = system.p.range_tightened(box_.p[0], box_.p[1], depth);
    let q = system.q.range_tightened(box_.q[0], box_.q[1], depth);
    (0..3).any(|r| !iv_contains_zero(iv_sub(p[r], q[r])))
}

/// The subdivision-tightened residual enclosure over a pair box (LP-WAVE2-E5):
/// the residual-level form of [`pair_excludes_zero_tightened`] used by the
/// characteristic leaf-exclusion transplant, where the pair is available only
/// as a residual enclosure closure rather than as two [`SurfacePatch`]es.
///
/// The pair box is split by the same canonical widest-axis rule as
/// [`split_pair_box`] `depth` levels deep, and the residual enclosure is
/// unioned over the `2^depth` leaf cells. Because a natural interval extension
/// is inclusion-isotonic, the union encloses the residual image over the whole
/// box and is contained in the landed single-shot enclosure, so `0 notin R_r`
/// on the union is still a certified exclusion and depth zero reproduces the
/// single-shot enclosure.
pub fn residual_interval_tightened<R>(mut residual: R, box_: &PairBox, depth: u32) -> [Interval; 3]
where
    R: FnMut(&PairBox) -> [Interval; 3],
{
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut stack: Vec<(PairBox, u32)> = vec![(*box_, depth)];
    while let Some((cell, level)) = stack.pop() {
        if level == 0 {
            let enclosed = residual(&cell);
            for axis in 0..3 {
                lo[axis] = lo[axis].min(enclosed[axis][0]);
                hi[axis] = hi[axis].max(enclosed[axis][1]);
            }
            continue;
        }
        let (low, high) = split_pair_box(&cell);
        stack.push((low, level - 1));
        stack.push((high, level - 1));
    }
    [[lo[0], hi[0]], [lo[1], hi[1]], [lo[2], hi[2]]]
}

/// The subdivision-tightened certified residual exclusion (LP-WAVE2-E5): the
/// residual-level call of the landed [`pair_excludes_zero_tightened`] device.
/// Sound by the same argument: the tightened enclosure still contains the
/// residual image, so a component excluding zero certifies no root over the
/// whole box, and a root-containing box is never removed.
pub fn pair_excludes_zero_tightened_residual<R>(residual: R, box_: &PairBox, depth: u32) -> bool
where
    R: FnMut(&PairBox) -> [Interval; 3],
{
    residual_interval_tightened(residual, box_, depth)
        .iter()
        .any(|component| !iv_contains_zero(*component))
}

/// Tries the landed `2 x 2` Krawczyk seed solve on a sub-box, fixing each of the
/// three reduced coordinates in canonical order and solving for the other two.
/// The first certified slice wins. The fixed coordinate is sampled across the
/// sub-box and the free coordinates are polished, so a sub-box whose curve
/// misses the exact midpoint slice still certifies (the r2 defect).
fn certify_sub_box<P: SurfacePatch, Q: SurfacePatch>(
    system: &ReducedPair<'_, P, Q>,
    sub: &PairBox,
) -> Option<SeedCertificate> {
    let reduced = [sub.p[0], sub.p[1], sub.q[0]];
    // The reduced system is only defined where the scalar elimination
    // certificate holds; without it every interval evaluation is universal and
    // no Krawczyk containment can close. Checking it first keeps the accept
    // attempt off the (many) sub-boxes whose `t`-range is still too wide.
    system.phi_range(reduced[0], reduced[1], reduced[2])?;
    for fixed_axis in 0..3 {
        if let Some(certificate) = certify_seed_axis(system, reduced, fixed_axis) {
            return Some(certificate);
        }
    }
    None
}

/// The two free reduced-coordinate axes of a fixed axis, ascending.
fn free_axes(fixed_axis: usize) -> [usize; 2] {
    match fixed_axis {
        0 => [1, 2],
        1 => [0, 2],
        _ => [0, 1],
    }
}

/// The certified `2 x 2` Krawczyk box at one fixed reduced coordinate: the
/// Krawczyk image `K(B)`, certified when it is contained in `b`.
fn certified_slice(
    system: &impl ContactSystem,
    fixed_axis: usize,
    fixed: f64,
    free: [usize; 2],
    b: [Interval; 2],
) -> Option<SeedCertificate> {
    let image = krawczyk_slice(system, fixed_axis, fixed, free, b)?;
    let contained = (0..2).all(|axis| {
        image[axis][0] <= image[axis][1]
            && image[axis][0] >= b[axis][0]
            && image[axis][1] <= b[axis][1]
    });
    if !contained {
        return None;
    }
    let mut point = [0.0_f64; 3];
    point[fixed_axis] = fixed;
    point[free[0]] = iv_mid(image[0]);
    point[free[1]] = iv_mid(image[1]);
    let mut domain = [degenerate(0.0); 3];
    domain[fixed_axis] = degenerate(fixed);
    domain[free[0]] = image[0];
    domain[free[1]] = image[1];
    Some(SeedCertificate { point, domain })
}

/// The `2 x 2` Krawczyk image `K(B)` with the reduced coordinate `fixed_axis`
/// fixed at `fixed`: the midpoint-inverse preconditioner and the
/// outward-rounded center term (the house point-center discipline, never a bare
/// float). `None` when the midpoint Jacobian is singular.
fn krawczyk_slice(
    system: &impl ContactSystem,
    fixed_axis: usize,
    fixed: f64,
    free: [usize; 2],
    b: [Interval; 2],
) -> Option<[Interval; 2]> {
    let m = [iv_mid(b[0]), iv_mid(b[1])];
    let mut domain = [degenerate(0.0); 3];
    domain[fixed_axis] = degenerate(fixed);
    domain[free[0]] = b[0];
    domain[free[1]] = b[1];
    let mut center_domain = [degenerate(0.0); 3];
    center_domain[fixed_axis] = degenerate(fixed);
    center_domain[free[0]] = degenerate(m[0]);
    center_domain[free[1]] = degenerate(m[1]);
    let center = system.residual_interval(&center_domain);
    let jacobian = system.jacobian(&domain);

    let a = iv_mid(jacobian[0][free[0]]);
    let bb = iv_mid(jacobian[0][free[1]]);
    let c = iv_mid(jacobian[1][free[0]]);
    let d = iv_mid(jacobian[1][free[1]]);
    let determinant = a * d - bb * c;
    if determinant == 0.0 || !determinant.is_finite() {
        return None;
    }
    let inverse = [
        [d / determinant, -bb / determinant],
        [-c / determinant, a / determinant],
    ];

    let mut image = [degenerate(0.0); 2];
    for row in 0..2 {
        let mut contraction = degenerate(0.0);
        for col in 0..2 {
            contraction = iv_add(
                contraction,
                iv_mul(degenerate(inverse[row][col]), center[col]),
            );
        }
        let mut linear = degenerate(0.0);
        for col in 0..2 {
            let mut inner = degenerate(if col == row { 1.0 } else { 0.0 });
            for k in 0..2 {
                inner = iv_sub(
                    inner,
                    iv_mul(degenerate(inverse[row][k]), jacobian[k][free[col]]),
                );
            }
            linear = iv_add(linear, iv_mul(inner, iv_sub(b[col], degenerate(m[col]))));
        }
        image[row] = iv_add(iv_sub(degenerate(m[row]), contraction), linear);
    }
    Some(image)
}

/// The widest of the pair box's four axes (`0, 1` = source `u, v`; `2, 3` =
/// other `s, t`), ties to the lowest axis index.
fn widest_axis(box_: &PairBox) -> usize {
    let widths = axis_widths(box_);
    let mut axis = 0usize;
    let mut best = widths[0];
    for (index, width) in widths.iter().enumerate().skip(1) {
        if *width > best {
            best = *width;
            axis = index;
        }
    }
    axis
}

/// The widest axis width of the pair box.
fn widest_width(box_: &PairBox) -> f64 {
    axis_widths(box_).into_iter().fold(0.0_f64, f64::max)
}

/// The four axis widths of the pair box in canonical `(u, v, s, t)` order.
fn axis_widths(box_: &PairBox) -> [f64; 4] {
    [
        box_.p[0][1] - box_.p[0][0],
        box_.p[1][1] - box_.p[1][0],
        box_.q[0][1] - box_.q[0][0],
        box_.q[1][1] - box_.q[1][0],
    ]
}

/// Splits the pair box on its widest axis at the midpoint into the low and high
/// children (canonical order).
fn split_pair_box(box_: &PairBox) -> (PairBox, PairBox) {
    let axis = widest_axis(box_);
    let mut low = *box_;
    let mut high = *box_;
    match axis {
        0 => {
            let mid = iv_mid(box_.p[0]);
            low.p[0] = [box_.p[0][0], mid];
            high.p[0] = [mid, box_.p[0][1]];
        }
        1 => {
            let mid = iv_mid(box_.p[1]);
            low.p[1] = [box_.p[1][0], mid];
            high.p[1] = [mid, box_.p[1][1]];
        }
        2 => {
            let mid = iv_mid(box_.q[0]);
            low.q[0] = [box_.q[0][0], mid];
            high.q[0] = [mid, box_.q[0][1]];
        }
        _ => {
            let mid = iv_mid(box_.q[1]);
            low.q[1] = [box_.q[1][0], mid];
            high.q[1] = [mid, box_.q[1][1]];
        }
    }
    (low, high)
}

/// The per-leaf projection census of one candidate pair (LP-ADM-2I r2): the
/// leaf boxes eliminated, seed-certified, marched, and refused by typed class.
/// Every leaf is accounted for; no leaf is silently dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LeafCensus {
    /// The candidate leaf boxes considered.
    pub leaves: usize,
    /// Leaves whose elimination component certified over the leaf box.
    pub eliminated: usize,
    /// Leaves whose reduced system certified a Krawczyk seed.
    pub seeds_certified: usize,
    /// Leaves whose projection marched and stitched.
    pub marched: usize,
    /// The summed certified stitcher fragment count over the marched leaves.
    pub fragments: usize,
    /// Leaves where no component's interval `t`-partial excluded zero
    /// (typed `NoElimination`).
    pub no_elimination: usize,
    /// Leaves with no certified seed (typed `SeedUnavailable`).
    pub seed_unavailable: usize,
    /// Leaves whose landed projection refused typed.
    pub projection_refused: usize,
    /// Leaves whose certified parametric endpoint interval could not be formed:
    /// the leaf is skipped rather than joined by proximity.
    pub endpoint_uncertified: usize,
    /// The summed sub-leaf isolation sub-box visits (LP-ADM-2J; measurement
    /// only).
    pub isolation_nodes: usize,
    /// The deepest sub-leaf isolation sub-box depth over the leaves (LP-ADM-2J;
    /// measurement only).
    pub isolation_depth: u32,
    /// The summed sub-boxes removed by the subdivision-tightened exclusion
    /// prune (LP-ADM-2K; measurement only).
    pub isolation_pruned: usize,
    /// The summed sub-boxes where the scalar elimination certificate held
    /// (LP-ADM-2K; measurement only).
    pub isolation_phi_hits: usize,
}

/// The typed pair refusal together with the per-leaf census that produced it.
/// The census is carried so a fully-refused pair still reports its leaf classes
/// honestly (LP-ADM-2I r2 judgement 4).
#[derive(Debug, Clone, PartialEq)]
pub struct PairRefusalReport {
    /// The pair-level typed refusal.
    pub refusal: PairRefusal,
    /// The per-leaf census that produced it.
    pub leaf_census: LeafCensus,
    /// The summed per-leaf seed-solve wall time in microseconds (measurement
    /// only).
    pub seed_micros: u64,
}

impl PairRefusalReport {
    /// The stable machine slug of the pair refusal.
    pub fn code(&self) -> &'static str {
        self.refusal.code()
    }
}

/// One leaf box's certified reduction projection: the chosen elimination
/// component, the certified seed, the leaf's certified parametric interval, and
/// the landed 2H per-leaf SSI.
#[derive(Debug, Clone, PartialEq)]
pub struct LeafProjection {
    /// The leaf's common parameter box.
    pub leaf: PairBox,
    /// The certified sub-box the isolation accepted within the leaf (equal to
    /// `leaf` when the leaf itself certified; LP-ADM-2J).
    pub isolated: PairBox,
    /// The leaf's elimination component `e`.
    pub elimination: usize,
    /// The certified seed `(u, v, s)`.
    pub seed: [f64; 3],
    /// The leaf's certified reduced-coordinate interval on the contact branch.
    pub parameter: [f64; 2],
    /// The landed 2H per-leaf SSI.
    pub pair: PairSsi,
    /// The leaf's projection wall time in microseconds (measurement only).
    pub march_micros: u64,
}

/// One candidate pair's certified per-leaf reduction projection: the first
/// certified seed and elimination, the landed 2H SSI aggregated over the marched
/// leaves (with the cross-leaf parametric incidence attached), the landed march
/// census, and the per-leaf census.
#[derive(Debug, Clone, PartialEq)]
pub struct PairProjection {
    /// The first certified seed `(u, v, s)` in canonical leaf order.
    pub seed: [f64; 3],
    /// The first leaf's elimination component `e`.
    pub elimination: usize,
    /// The landed 2H per-pair SSI aggregated over the marched leaves.
    pub pair: PairSsi,
    /// The landed per-pair march census.
    pub census: MarchCensus,
    /// The per-leaf projections, in canonical leaf order.
    pub leaves: Vec<LeafProjection>,
    /// The per-leaf census.
    pub leaf_census: LeafCensus,
    /// The summed per-leaf seed-solve wall time in microseconds (measurement
    /// only; the judgement-5 budget evidence when seeds refuse).
    pub seed_micros: u64,
}

/// Reduces a candidate patch pair leaf by leaf, certifies a seed per leaf, runs
/// the landed 2H projection over each leaf's reduced box, joins adjacent leaves
/// through the landed certified parametric incidence, and stitches the pair.
///
/// `pair_box` is the pair's common parameter box the leaf boxes partition;
/// `leaves` are the landed broad-phase leaf boxes in canonical order. The
/// elimination is chosen canonically over EACH leaf's box, so different leaves
/// may eliminate different components (LP-ADM-2I r2). A leaf where no component
/// certifies is a typed-refused leaf, counted and skipped; the pair only refuses
/// when EVERY leaf refuses. A leaf whose certified parametric endpoint interval
/// cannot be formed is skipped, never joined by proximity. No approximate seed
/// is ever consumed.
// H-3 same-line opt-out: the typed refusal report deliberately carries the full
// per-leaf census (LP-ADM-2I r2 judgement 4) so a fully-refused pair reports its
// leaf classes; boxing it would move the landed public shape for a size lint.
#[allow(clippy::result_large_err)]
pub fn project_candidate_pair<P: SurfacePatch, Q: SurfacePatch>(
    p: &P,
    q: &Q,
    pair_id: u64,
    pair_box: PairBox,
    leaves: &[PairBox],
    config: MarchConfig,
    seams: &SeamTable,
) -> Result<PairProjection, PairRefusalReport> {
    if !pair_box.valid() {
        return Err(PairRefusalReport {
            refusal: PairRefusal::NoElimination,
            leaf_census: LeafCensus {
                leaves: leaves.len(),
                ..LeafCensus::default()
            },
            seed_micros: 0,
        });
    }
    let pair_root: ContactBox = [pair_box.p[0], pair_box.p[1], pair_box.q[0]];
    let branch = pair_branch_id(pair_id);

    let mut leaf_census = LeafCensus {
        leaves: leaves.len(),
        ..LeafCensus::default()
    };
    let mut leaf_projections: Vec<LeafProjection> = Vec::new();
    let mut all_fragments: Vec<StitchFragment> = Vec::new();
    let mut all_records: Vec<CandidateSsiRecord> = Vec::new();
    let mut all_marched = Vec::new();
    let mut counts = CoverageCounts {
        excluded: 0,
        chart: 0,
        junction: 0,
        refused: 0,
        terminal: 0,
    };
    let mut traces_total: usize = 0;
    let mut total_micros: u64 = 0;
    let mut total_seed_micros: u64 = 0;
    let mut first_seed: Option<[f64; 3]> = None;
    let mut first_elimination: Option<usize> = None;
    let mut first_refusal: Option<MarchRefusal> = None;

    for leaf in leaves {
        let reduced = match reduce_pair(p, q, *leaf) {
            Ok(reduced) => reduced,
            Err(_) => {
                leaf_census.no_elimination += 1;
                continue;
            }
        };
        leaf_census.eliminated += 1;
        let seed_started = Instant::now();
        let isolation = isolate_seed(&reduced, *leaf, SeedIsolationConfig::default());
        total_seed_micros += seed_started.elapsed().as_micros() as u64;
        leaf_census.isolation_nodes += isolation.visited.len();
        leaf_census.isolation_depth = leaf_census.isolation_depth.max(isolation.depth);
        leaf_census.isolation_pruned += isolation.pruned;
        leaf_census.isolation_phi_hits += isolation.phi_hits;
        let SeedIsolation {
            certificate,
            domain: isolated_box,
            ..
        } = isolation;
        let Some(certificate) = certificate else {
            leaf_census.seed_unavailable += 1;
            continue;
        };
        leaf_census.seeds_certified += 1;
        if first_seed.is_none() {
            first_seed = Some(certificate.point);
            first_elimination = Some(reduced.elimination());
        }

        // The accepted sub-box is the seed stage's certified working box: it
        // supplies the certified elimination `t`-range (`phi_range` over the
        // leaf's full `t`-interval is what failed in r2) and the proven seed.
        // The landed coverage -> chart -> march chain then runs exactly as r2
        // wired it: over the leaf root, with the isolated reduction carrying
        // the certified `t`-range (LP-ADM-2J judgement 4).
        let leaf_root: ContactBox = [leaf.p[0], leaf.p[1], leaf.q[0]];
        let isolated = reduced.with_box(isolated_box);
        let started = Instant::now();
        let mut projected = match project_leaf(
            &isolated,
            certificate.point,
            leaf_root,
            pair_root,
            config,
            seams,
        ) {
            Ok(projected) => projected,
            Err(refusal) => {
                first_refusal.get_or_insert(refusal);
                leaf_census.projection_refused += 1;
                continue;
            }
        };
        let micros = started.elapsed().as_micros() as u64;

        // The leaf's certified reduced-coordinate interval on the contact
        // branch: the union of its marched traces' certified marching
        // intervals. A leaf whose interval cannot be certified refuses typed
        // and is skipped — never joined by proximity.
        let Some(parameter) = leaf_parameter(&projected) else {
            leaf_census.endpoint_uncertified += 1;
            continue;
        };

        // Attach the certified cross-leaf parametric incidence: an endpoint
        // with no certified seam carries the pair's contact-branch identity and
        // the leaf's certified parameter interval, so two adjacent leaves' ports
        // join only through 2C's certified `on_curve` incidence.
        for fragment in &mut projected.fragments {
            if fragment.start.seam.is_none() && fragment.start.parametric.is_none() {
                fragment.start.parametric = Some(ParametricIncidence {
                    curve: branch,
                    parameter,
                });
            }
            if fragment.end.seam.is_none() && fragment.end.parametric.is_none() {
                fragment.end.parametric = Some(ParametricIncidence {
                    curve: branch,
                    parameter,
                });
            }
        }

        leaf_census.marched += 1;
        leaf_census.fragments += projected.fragments.len();
        traces_total += projected.traces;
        total_micros += micros;
        counts.excluded += projected.counts.excluded;
        counts.chart += projected.counts.chart;
        counts.junction += projected.counts.junction;
        counts.refused += projected.counts.refused;
        counts.terminal += projected.counts.terminal;
        all_fragments.extend(projected.fragments.iter().cloned());
        all_records.extend(projected.records.iter().cloned());
        all_marched.extend(projected.marched.iter().cloned());
        leaf_projections.push(LeafProjection {
            leaf: *leaf,
            isolated: isolated_box,
            elimination: reduced.elimination(),
            seed: certificate.point,
            parameter,
            pair: projected,
            march_micros: micros,
        });
    }

    let Some(seed) = first_seed else {
        if leaf_census.eliminated == 0 {
            return Err(PairRefusalReport {
                refusal: PairRefusal::NoElimination,
                leaf_census,
                seed_micros: total_seed_micros,
            });
        }
        return Err(PairRefusalReport {
            refusal: PairRefusal::SeedUnavailable,
            leaf_census,
            seed_micros: total_seed_micros,
        });
    };
    let elimination = first_elimination.expect("a certified seed implies an elimination");
    if leaf_census.marched == 0 {
        return Err(PairRefusalReport {
            refusal: PairRefusal::Projection(first_refusal.unwrap_or(MarchRefusal::NoChart)),
            leaf_census,
            seed_micros: total_seed_micros,
        });
    }

    let aggregate = PairSsi {
        records: all_records,
        fragments: all_fragments,
        counts,
        traces: traces_total,
        marched: all_marched,
    };
    let graph =
        stitch_pairs(std::slice::from_ref(&aggregate)).map_err(|refusal| PairRefusalReport {
            refusal: PairRefusal::Projection(refusal),
            leaf_census,
            seed_micros: total_seed_micros,
        })?;
    let stitched = graph.census();
    let census = MarchCensus {
        charted: counts.chart,
        excluded: counts.excluded,
        junction: counts.junction,
        refused: counts.refused,
        traces: traces_total,
        fragments: stitched.fragments,
        components: stitched.components,
        closed_loops: stitched.closed_loops,
        fingerprint: stitched.fingerprint,
        march_micros: total_micros,
    };
    Ok(PairProjection {
        seed,
        elimination,
        pair: aggregate,
        census,
        leaves: leaf_projections,
        leaf_census,
        seed_micros: total_seed_micros,
    })
}

/// The deterministic content-derived identity of one candidate pair's contact
/// branch. Distinct pairs carry distinct identities, so the cross-leaf
/// parametric incidence never joins across pairs (cross-pair joins stay on the
/// landed `SeamIdentity` seam path).
fn pair_branch_id(pair_id: u64) -> u64 {
    pair_id
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(0x2D35_8DCC_AA6C_78A5)
}

/// The union of a leaf projection's certified marching intervals, or `None`
/// when any interval is non-finite or inverted (the leaf's endpoint intervals
/// cannot be certified).
fn leaf_parameter(pair: &PairSsi) -> Option<[f64; 2]> {
    let mut interval = [f64::INFINITY, f64::NEG_INFINITY];
    for marched in &pair.marched {
        let parameter = marched.parameter;
        if !parameter[0].is_finite() || !parameter[1].is_finite() || parameter[0] > parameter[1] {
            return None;
        }
        interval[0] = interval[0].min(parameter[0]);
        interval[1] = interval[1].max(parameter[1]);
    }
    if interval[0].is_finite() && interval[1].is_finite() && interval[0] <= interval[1] {
        Some(interval)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Outward-rounded interval helpers.
// ---------------------------------------------------------------------------

fn iv_add(a: Interval, b: Interval) -> Interval {
    let lo = a[0] + b[0];
    let hi = a[1] + b[1];
    if !lo.is_finite() || !hi.is_finite() {
        return [f64::NEG_INFINITY, f64::INFINITY];
    }
    [next_down(lo), next_up(hi)]
}

fn iv_sub(a: Interval, b: Interval) -> Interval {
    let lo = a[0] - b[1];
    let hi = a[1] - b[0];
    if !lo.is_finite() || !hi.is_finite() {
        return [f64::NEG_INFINITY, f64::INFINITY];
    }
    [next_down(lo), next_up(hi)]
}

fn iv_mul(a: Interval, b: Interval) -> Interval {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    if products.iter().any(|product| !product.is_finite()) {
        return [f64::NEG_INFINITY, f64::INFINITY];
    }
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [next_down(lo), next_up(hi)]
}

fn iv_div(a: Interval, b: Interval) -> Option<Interval> {
    if b[0] <= 0.0 && b[1] >= 0.0 {
        return None;
    }
    let quotients = [a[0] / b[0], a[0] / b[1], a[1] / b[0], a[1] / b[1]];
    let lo = quotients.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = quotients.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Some([next_down(lo), next_up(hi)])
}

fn iv_neg(a: Interval) -> Interval {
    [next_down(-a[1]), next_up(-a[0])]
}

fn iv_universal() -> Interval {
    [f64::NEG_INFINITY, f64::INFINITY]
}

fn iv_contains_zero(a: Interval) -> bool {
    a[0] <= 0.0 && a[1] >= 0.0
}

fn degenerate(x: f64) -> Interval {
    [x, x]
}

fn iv_mid(a: Interval) -> f64 {
    0.5 * a[0] + 0.5 * a[1]
}

/// Splits the wider of two parameter intervals at its midpoint (ties to `u`),
/// returning the low/high child of each axis. The canonical widest-axis rule is
/// shared by [`SurfacePatch::range_tightened`] and the pair-box split so the
/// tightened enclosure and the branch-and-bound search agree on order.
fn split_widest_interval(u: Interval, v: Interval) -> (Interval, Interval, Interval, Interval) {
    if (u[1] - u[0]) >= (v[1] - v[0]) {
        let mid = iv_mid(u);
        ([u[0], mid], [mid, u[1]], v, v)
    } else {
        let mid = iv_mid(v);
        (u, u, [v[0], mid], [mid, v[1]])
    }
}
