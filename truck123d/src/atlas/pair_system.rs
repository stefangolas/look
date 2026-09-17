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
//! # Certified seeds
//!
//! A seed is never approximated (pre-made judgement 2). Each candidate leaf box
//! from the landed broad-phase evidence is refined by a certified
//! interval-Newton/Krawczyk solve of the reduced system with the canonical
//! first coordinate fixed (a `2 x 2` square solve); the box is kept only when
//! the Krawczyk operator proves a root (`K(B) ⊆ B`). A pair with no certified
//! seed refuses [`PairRefusal::SeedUnavailable`].
//!
//! # Determinism
//!
//! The elimination component is the canonical first admissible; candidate boxes
//! are tried in their given (canonical) order; the fixed seed coordinate is the
//! canonical first. Identical input gives identical output.
//!
//! # Scope
//!
//! This module is additive and inert: nothing runs outside the `LOOK_TRACE`
//! census, and the certified boolean funnel is untouched. It adds no SSI theory
//! and generalizing the chart machinery itself to `R^4` is explicitly out of
//! scope (pre-made judgement 1).

use serde::{Deserialize, Serialize};

use crate::atlas::chart_inclusion::{ContactBox, ContactJacobian, ContactSystem, Interval};
use crate::atlas::contract::{next_down, next_up};
use crate::atlas::trace_march::{
    MarchCensus, MarchConfig, MarchRefusal, PairSsi, SeamTable, project_pair, stitch_pairs,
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

/// Certifies a root of the reduced system inside `box_` by a `2 x 2` Krawczyk
/// step with the canonical first coordinate fixed.
///
/// The free coordinates are the two non-fixed axes; the Krawczyk operator
/// `K(B) = m - Y F(m) + (I - Y J(B))(B - m)` proves a root when `K(B) ⊆ B`
/// (Brouwer). A box with no certified root returns `None`; no approximate seed
/// is ever produced.
pub fn certify_seed(system: &impl ContactSystem, box_: ContactBox) -> Option<SeedCertificate> {
    for axis in &box_ {
        if !axis[0].is_finite() || !axis[1].is_finite() || axis[0] > axis[1] {
            return None;
        }
    }
    let fixed = iv_mid(box_[0]);
    let free = [1usize, 2usize];
    let b = [box_[free[0]], box_[free[1]]];
    let m = [iv_mid(b[0]), iv_mid(b[1])];

    let domain = [degenerate(fixed), b[0], b[1]];
    // The Krawczyk center is an OUTWARD enclosure of `F(m)` at the box
    // midpoint (the house point-center discipline: the interval evaluation at
    // the degenerate point, never a bare float). It encloses `F(m)` narrowly,
    // so the operator's image stays tight under directed rounding.
    let center = system.residual_interval(&[degenerate(fixed), degenerate(m[0]), degenerate(m[1])]);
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

    let contained = (0..2).all(|axis| {
        image[axis][0] <= image[axis][1]
            && image[axis][0] >= b[axis][0]
            && image[axis][1] <= b[axis][1]
    });
    if !contained {
        return None;
    }
    Some(SeedCertificate {
        point: [fixed, iv_mid(image[0]), iv_mid(image[1])],
        domain: [degenerate(fixed), image[0], image[1]],
    })
}

/// One candidate pair's certified reduction projection: the certified seed, the
/// chosen elimination component, the landed 2H pair SSI, and the landed march
/// census.
#[derive(Debug, Clone, PartialEq)]
pub struct PairProjection {
    /// The certified seed `(u, v, s)`.
    pub seed: [f64; 3],
    /// The elimination component `e`.
    pub elimination: usize,
    /// The landed 2H per-pair SSI over the reduced system.
    pub pair: PairSsi,
    /// The landed per-pair march census.
    pub census: MarchCensus,
}

/// Reduces a candidate patch pair, certifies a seed from its broad-phase leaf
/// boxes, and runs the landed 2H projection over the reduced system.
///
/// `working` is the pair's common parameter box the elimination is certified
/// over; `candidates` are the pair's broad-phase leaf boxes in canonical order,
/// each refined to a certified seed. No certified seed refuses
/// [`PairRefusal::SeedUnavailable`]; a failed elimination refuses
/// [`PairRefusal::NoElimination`]; a landed projection refusal propagates typed.
pub fn project_candidate_pair<P: SurfacePatch, Q: SurfacePatch>(
    p: &P,
    q: &Q,
    working: PairBox,
    candidates: &[PairBox],
    config: MarchConfig,
    seams: &SeamTable,
) -> Result<PairProjection, PairRefusal> {
    let reduced = reduce_pair(p, q, working)?;
    let root: ContactBox = [working.p[0], working.p[1], working.q[0]];
    for candidate in candidates {
        let seed_system = reduced.with_box(*candidate);
        let seed_box: ContactBox = [candidate.p[0], candidate.p[1], candidate.q[0]];
        let Some(certificate) = certify_seed(&seed_system, seed_box) else {
            continue;
        };
        let started = std::time::Instant::now();
        let pair = project_pair(&reduced, certificate.point, root, config, seams)
            .map_err(PairRefusal::Projection)?;
        let graph = stitch_pairs(std::slice::from_ref(&pair)).map_err(PairRefusal::Projection)?;
        let stitched = graph.census();
        let census = MarchCensus {
            charted: pair.counts.chart,
            excluded: pair.counts.excluded,
            junction: pair.counts.junction,
            refused: pair.counts.refused,
            traces: pair.traces,
            fragments: stitched.fragments,
            components: stitched.components,
            closed_loops: stitched.closed_loops,
            fingerprint: stitched.fingerprint,
            march_micros: started.elapsed().as_micros() as u64,
        };
        return Ok(PairProjection {
            seed: certificate.point,
            elimination: reduced.elimination(),
            pair,
            census,
        });
    }
    Err(PairRefusal::SeedUnavailable)
}

// ---------------------------------------------------------------------------
// Outward-rounded interval helpers.
// ---------------------------------------------------------------------------

fn iv_add(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] + b[0]), next_up(a[1] + b[1])]
}

fn iv_sub(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] - b[1]), next_up(a[1] - b[0])]
}

fn iv_mul(a: Interval, b: Interval) -> Interval {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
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
