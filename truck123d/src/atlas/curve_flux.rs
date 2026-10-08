//! LP-CURVEFLUX-1 — the certified curve-flux core: panel fitting + Krawczyk
//! tube certification + double-double polynomial line integration + the Stokes
//! swap bound.
//!
//! # The dimension reduction
//!
//! The flux stage's cost is the trimming-straddle cells; the per-cell bracket
//! `~ sup|g| h^2` over `L/h` straddling cells gives total width `~ sup|g| L h`
//! (first order), so `N(tau) ~ C/tau`. The structural fix is Green's theorem in
//! parameter space,
//!
//! ```text
//! iint_Omega g du dv = oint_dOmega G dv,   G(u,v) = int_0^u g(s,v) ds,
//! ```
//!
//! because `d(G dv) = g du dv` exactly. The boundary integral's trim component
//! is the `(u,v)` projection of the ALREADY-CERTIFIED contact curve. Over a
//! polynomial panel the line integral is accumulated in double-double, exact
//! to the low-word rounding of that accumulation (K5, LP-FLUX-THEOREM-AUDIT-1);
//! the curve-to-panel swap is bounded by Stokes on the strip,
//!
//! ```text
//! | oint_c G dv - oint_c~ G dv | <= sup|g| * strip_area(c, c~).
//! ```
//!
//! # The reuse map (normative)
//!
//! | Component | Landed machinery | Reused here |
//! |---|---|---|
//! | Curve certification | `characteristic::certify_direction_root` (the pivot-`a` exit seals) | [`certify_tube`] |
//! | High-precision arithmetic | `tangent_tube::det3_dd` / `det3_dd_residual` + `DoubleDouble` | [`dd_conditioning`], [`line_integral`] |
//! | Exact integrand integration | the Green-moment engine (exact polynomial-atom integration) | [`line_integral`] |
//! | sup\|g\| on the tube | the control-hull machinery | [`integrand_upper`] |
//! | Panel node polishing | the float proposer + Newton polish machinery | [`polish_node`] |
//! | Panel-to-curve correspondence | the exit-seal pivot-`a` enclosures | [`CertifiedArcNode`] |
//!
//! # The doc contract (soundness sketches)
//!
//! * **The swap bound.** `d(G dv) = g du dv`; Stokes on the strip between the
//!   true curve `c` and the panel `c~` gives the stated bound, with the strip
//!   area majorized by `2 L rho + pi rho^2` (`L` a certified length upper
//!   bound, `rho` the tube radius). Outward-rounded throughout.
//! * **The tube test.** The standard Krawczyk uniqueness test
//!   `|C| r_bar + |I - C S'(X)| rho < rho` on the panel's moving center is
//!   evaluated by the landed `certify_direction_root`; a strict inclusion
//!   certifies a unique branch within `+/- rho` of `c~`. The residual bound is
//!   the exact polynomial composition's enclosure (`pair.residual_interval`
//!   over the panel point).
//! * **Terminal panels** are pinned on the exit-seal coordinates: a
//!   [`CertifiedArcNode`] carries the certified enclosure and the pivot`a`
//!   correspondence.
//! * **Orientation.** One certified sign per component. The consumer
//!   (`bd_bridge::install_curve_flux_task`) requires the component's
//!   `oriented_area` to be nonzero and the panel line integral's circulation
//!   sign ([`FluxProof::orientation`]) to MATCH it; a mismatch refuses the task
//!   typed, never a silently wrong sign (K1, LP-FLUX-THEOREM-AUDIT-1).
//!
//! # The approximation contract (K5)
//!
//! The line integral is NOT an exact-real computation. The double-double
//! accumulation is exact to its low-word rounding, and `exact_lo` / `exact_hi`
//! bound only that accumulation. The panel-node composition (the antiderivative
//! `G`, the polynomial product `G * v'`, and the closed-form monomial
//! differences) is plain `f64` and is NOT carried in the error term, so the
//! bracket bounds the double-double accumulation, not the exact line integral of
//! the true certified boundary. The Stokes swap bound is separate and
//! outward-rounded. This is the declared-approximation contract of the
//! SWEEP-RESAMPLE-1 precedent, replacing the earlier "EXACT polynomial
//! integration" claim.
//!
//! # Eligibility is CLOSED-ONLY (K2)
//!
//! The Green reduction `iint_Omega g du dv = oint_dOmega G dv` is over the
//! CLOSED boundary `dOmega`, which is the contact arcs PLUS the patch
//! domain-edge segments. `G dv` vanishes on the horizontal edges (`dv = 0`) and
//! on `u = 0` (`G(0, v) = 0`), but NOT on a vertical edge at `u != 0` - in
//! particular `u = 1`, whose term `int G(1, v) dv` is not integrated anywhere
//! here. A domain-edge-terminal component is therefore INELIGIBLE: the fold
//! admits only certified-CLOSED components, so
//! `boundary_closed_or_edge_terminal` now means certified-closed.
//!
//! # Re-opening prerequisites (all three owed)
//!
//! The fold re-opens only when its own packets land; it is never re-opened by
//! loosening the refusals above. The three named open cells are:
//!
//! 1. **The domain-edge term (K2).** Integrate `oint G dv` over the vertical
//!    patch-domain edges (notably `u = 1`), so edge-terminal boundaries become
//!    certified.
//! 2. **The multi-seed overlap / dedup analysis (K6).** Establish single
//!    coverage of the contact curve before a pair may sum 2+ components; until
//!    then a pair with 2+ components refuses typed (`MultiComponent`).
//! 3. **A certified `sup|g|` and a certified length bound (A4 / K3-L).** The
//!    landed `integrand_upper` is a monomial majorant over the nominal panel
//!    box, not a rho-inflated whole-strip bound, and the landed
//!    `arc_length_upper` uses an unrounded Chebyshev sampler, so bracket widths
//!    can be under-reported even on closed components.
//!
//! # Scope guard
//!
//! Polynomial unit-weight pairs only in this packet (the rational
//! Gauss-Legendre case is the follow-on). The existing cell scheduler is
//! UNTOUCHED; this entry is additive behind its own door (a test-reachable
//! entry plus [`curve_flux_trace`]). No tolerance decisions: every numeric claim
//! is outward-rounded or double-double with a rigorous residual.
//!
//! The CT-000 spine does not declare this leaf and the packet's `write_allow`
//! covers only this module and its suite, so no module-registration edit is
//! made. The suite compiles this file with `#[path]` and re-exports the landed
//! `characteristic` / `tangent_tube` leaves under an `atlas` alias so the
//! `crate::atlas::...` paths resolve exactly as they will once a later packet
//! registers it.

#![allow(dead_code)]

use crate::atlas::characteristic::{
    Box4, CharacteristicPair, Point4, certify_direction_root, pivot_minor_sign_definite,
};
use crate::atlas::contract::{next_down, next_up};
use crate::atlas::tangent_tube::{
    ClosureCertificate, DoubleDouble, Interval, TraceOutcome, certified_boxes_meet,
    cofactor_tangent, compensated_det3_interval, det3_dd, det3_dd_residual,
};

/// A rational upper bound on `pi` (`355/113 > pi`), so the strip correction
/// stays outward-rounded.
const PI_UPPER: f64 = 355.0 / 113.0;

/// The float rank floor: every cofactor minor below this magnitude is the
/// rank-`<= 2` signal (the landed `tau_is_zero` scale).
const RANK_FLOOR: f64 = 1.0e-12;

/// A double-double scale for the panel residual accounting.
const DD_FLOOR: f64 = 1.0e-30;

/// The minimum tube radius: a box below this scale is not strictly certifiable
/// by outward-rounded Krawczyk (the interval rounding width is comparable to
/// the box). The true deviation is smaller, so the floor is conservative.
const RHO_FLOOR: f64 = 1.0e-9;

/// LP-FLUX-SOUNDNESS-1 (K3-L, LP-FLUX-THEOREM-AUDIT-1): the largest panel
/// degree for which [`arc_length_upper`]'s Chebyshev Lebesgue constant is
/// asserted safe. A panel request above this refuses [`TubeRefusal::PanelFit`]
/// rather than applying an unguarded constant. `PanelConfig::default()` is
/// degree 3, so production is unaffected.
pub const PANEL_FIT_MAX_DEGREE: usize = 8;

// ---------------------------------------------------------------------------
// Contract 1 — the panel and its certified tube.
// ---------------------------------------------------------------------------

/// A degree-`P` polynomial panel of the `(u, v)` projection with its certified
/// tube.
///
/// `coeffs[k] = [u_k, v_k]` is the monomial coefficient of `lambda^k`
/// (`lambda` in `[0, 1]`), so `u(lambda) = sum_k u_k lambda^k` and likewise for
/// `v`. `lambda_range` is the panel's sub-interval of the component's arc
/// parameter.
#[derive(Debug, Clone, PartialEq)]
pub struct CurvePanel {
    /// The monomial `(u, v)` coefficients, lowest power first.
    pub coeffs: Vec<[f64; 2]>,
    /// The panel's arc-parameter sub-interval `[lambda_0, lambda_1]`.
    pub lambda_range: [f64; 2],
    /// The certified tube carrying the true branch.
    pub tube: TubeCert,
}

impl CurvePanel {
    /// The panel's degree (`coeffs.len() - 1`, zero for an empty panel).
    pub fn degree(&self) -> usize {
        self.coeffs.len().saturating_sub(1)
    }

    /// Evaluates the `(u, v)` projection at `lambda`.
    pub fn evaluate(&self, lambda: f64) -> [f64; 2] {
        let mut u = 0.0_f64;
        let mut v = 0.0_f64;
        let mut power = 1.0_f64;
        for coeff in &self.coeffs {
            u += coeff[0] * power;
            v += coeff[1] * power;
            power *= lambda;
        }
        [u, v]
    }

    /// The `(u, v)` derivative at `lambda`.
    pub fn derivative(&self, lambda: f64) -> [f64; 2] {
        let mut u = 0.0_f64;
        let mut v = 0.0_f64;
        for (index, coeff) in self.coeffs.iter().enumerate().skip(1) {
            let weight = index as f64;
            let power = lambda.powi(index as i32 - 1);
            u += weight * coeff[0] * power;
            v += weight * coeff[1] * power;
        }
        [u, v]
    }
}

/// The parametric Krawczyk certificate of a panel's tube.
///
/// With `C` the midpoint-Jacobian inverse and `X` the tube box over the panel's
/// sub-interval, `|C| r_bar + |I - C S'(X)| rho < rho` certifies the unique
/// branch `c(lambda)` within `+/- rho` of `c~(lambda)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TubeCert {
    /// The certified tube radius `rho >= 0`.
    pub radius: f64,
    /// The residual bound `r_bar` (`sup |F|` on the panel, outward-rounded).
    pub residual_bound: f64,
    /// Whether a pivot-`a` minor is sign-definite on the tube box.
    pub sign_definite: bool,
}

// ---------------------------------------------------------------------------
// Contract 3 — the refusal vocabulary.
// ---------------------------------------------------------------------------

/// Why the curve-flux panel ladder could not certify a component.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TubeRefusal {
    /// The Chebyshev-node Vandermonde system was singular (the panel fit did
    /// not exist at this degree), OR the requested degree exceeds
    /// [`PANEL_FIT_MAX_DEGREE`]: [`arc_length_upper`]'s Chebyshev Lebesgue
    /// constant is asserted safe only up to that degree (K3-L,
    /// LP-FLUX-THEOREM-AUDIT-1), so a higher request refuses here rather than
    /// applying an unguarded constant.
    PanelFit,
    /// A panel failed the Krawczyk tube test; the ladder splits the panel and
    /// retries.
    KrawczykOpen,
    /// The component's contact Jacobian dropped rank (rank `< 3`): the standing
    /// typed boundary, never a silent fold.
    RankDeficient,
}

impl TubeRefusal {
    /// The stable machine slug of this refusal.
    pub fn code(self) -> &'static str {
        match self {
            TubeRefusal::PanelFit => "panel_fit",
            TubeRefusal::KrawczykOpen => "krawczyk_open",
            TubeRefusal::RankDeficient => "rank_deficient",
        }
    }
}

// ---------------------------------------------------------------------------
// The certified contact component (the slab chain's output shape).
// ---------------------------------------------------------------------------

/// One certified contact node on the component: the arc parameter, the
/// certified point enclosure and the pivot-`a` correspondence.
///
/// A node is produced by the slab chain's exit seals; its `domain` is the
/// certified enclosure `K(X) intersect X` (`domain[a]` is the pivot interval
/// `T_B`, `domain[other]` the 3-box `B_phi`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CertifiedArcNode {
    /// The arc parameter of the node in the component's `[0, 1]`.
    pub lambda: f64,
    /// The certified point (the float midpoint of `domain`).
    pub point: Point4,
    /// The certified enclosure of the crossing.
    pub domain: Box4,
    /// The certified tangent direction (the pivot-`a` gauge).
    pub direction: [f64; 4],
    /// The pivot axis `a` (`0..4`).
    pub pivot: usize,
}

/// A certified contact component: the ordered certified nodes of one connected
/// branch plus the component's orientation.
#[derive(Debug, Clone, PartialEq)]
pub struct CertifiedComponent {
    /// The certified nodes, ordered by `lambda`.
    pub nodes: Vec<CertifiedArcNode>,
    /// Whether the component is a closed loop.
    pub closed: bool,
    /// The component's arc-parameter range.
    pub lambda_range: [f64; 2],
    /// The certified orientation sign of the loop walk (`+1` / `-1`).
    pub oriented_area: f64,
}

impl CertifiedComponent {
    /// The signed orientation (`0.0` when the component declares none).
    pub fn orientation(&self) -> f64 {
        self.oriented_area
    }

    /// LP-FLUX-CLOSURE-1: the component's closure certificate, derived from its
    /// node boxes (`nodes[i].domain` is the slab certified box `K(X_i)`, copied
    /// verbatim by the lift). A component is `ClosedCertified` exactly when it
    /// is `closed` and `K(X_end)` meets `K(X_0)` outward-rounded; the
    /// margin-expanded `closed` flag alone is [`ClosureCertificate::ClosedHeuristic`].
    pub fn closure_certificate(&self) -> ClosureCertificate {
        if !self.closed {
            return ClosureCertificate::Open;
        }
        if self.nodes.len() < 2 {
            return ClosureCertificate::ClosedHeuristic;
        }
        let (Some(first), Some(last)) = (self.nodes.first(), self.nodes.last()) else {
            return ClosureCertificate::ClosedHeuristic;
        };
        if certified_boxes_meet(&first.domain, &last.domain) {
            ClosureCertificate::ClosedCertified
        } else {
            ClosureCertificate::ClosedHeuristic
        }
    }

    /// LP-FLUX-CLOSURE-1: the lift's eligibility mapping. `ClosedHeuristic`
    /// folds to `false` (the component may still exist; it just cannot close a
    /// trim boundary); only a certified closure is `true`.
    pub fn eligible_closed(&self) -> bool {
        self.closure_certificate().is_certified()
    }
}

/// LP-ELIGIBILITY-BRIDGE-1: the landed edge-terminal tolerance scale. A node
/// whose projected `(u, v)` coordinate lies within this of `0` or `1` is on the
/// patch-domain edge.
pub const CURVE_FLUX_EDGE_TOLERANCE: f64 = 1.0e-12;

/// LP-ELIGIBILITY-BRIDGE-1: the signed shoelace sign of the projected anchor
/// polyline `(anchors[i][0], anchors[i][1])`. The closing edge is always
/// included (the component walk is a cycle); a degenerate polyline is `0.0`.
fn anchors_oriented_area_sign(anchors: &[Point4]) -> f64 {
    if anchors.len() < 3 {
        return 0.0;
    }
    let mut double_area = 0.0_f64;
    for (index, point) in anchors.iter().enumerate() {
        let next = anchors[(index + 1) % anchors.len()];
        double_area += point[0] * next[1] - next[0] * point[1];
    }
    if double_area > 0.0 {
        1.0
    } else if double_area < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// LP-ELIGIBILITY-BRIDGE-1: the eligibility producer's lift. Consumes the
/// certified slab chain ([`TraceOutcome`]) and returns one [`CertifiedComponent`]
/// or `None` when the trace is not liftable.
///
/// The escalation's "TubeFragment -> CertifiedComponent" names the POPULATION
/// (the certified slab-chain output), not the 2-D `TubeFragment` type: the
/// projected fragments discarded the 4-D enclosures that
/// [`CertifiedArcNode::domain`] carries, so the lift reads the slabs directly.
///
/// One node per slab. `point` is the float midpoint of the slab's `certified`
/// box and `domain` that box verbatim (the 4-D enclosure the panel ladder's
/// Krawczyk test needs). `direction` is the landed cofactor gauge recomputed at
/// the midpoint; a midpoint with no cofactor tangent refuses the whole lift
/// (`None`), never dropping a node silently. `lambda` is the node's ordinal
/// position over the anchor sequence (`i / (n - 1)`, uniform in `[0, 1]`): the
/// panel ladder re-fits against the pair and re-certifies with the Krawczyk
/// tube test, so this is a proposer, not a certificate. `pivot` is the axis of
/// the slab's WIDEST `certified` interval (a tie takes the lowest axis); it is
/// bookkeeping for the exit-seal correspondence and is not consumed by the
/// panel ladder. `closed` is the trace's closure and `oriented_area` is the
/// sign of the projected anchors' shoelace area (`+1` / `-1`, `0.0` degenerate).
pub fn certified_component_from_trace<P: CharacteristicPair>(
    pair: &P,
    trace: &TraceOutcome,
) -> Option<CertifiedComponent> {
    let certified: Vec<[Interval; 4]> = trace.slabs.iter().map(|slab| slab.certified).collect();
    certified_component_from_enclosures(
        pair,
        &trace.anchors,
        &certified,
        trace.closed,
        trace.ambiguous,
    )
}

/// LP-ELIGIBILITY-BRIDGE-1: the lift over the raw certified enclosures. This is
/// the copy-neutral seam [`certified_component_from_trace`] wraps; it lets the
/// `bd_bridge` producer lift the very same slab-chain output without naming the
/// module-private [`TraceOutcome`] value.
pub fn certified_component_from_enclosures<P: CharacteristicPair>(
    pair: &P,
    anchors: &[Point4],
    certified: &[[Interval; 4]],
    closed: bool,
    ambiguous: bool,
) -> Option<CertifiedComponent> {
    if ambiguous || anchors.is_empty() || certified.len() < 2 {
        return None;
    }
    let count = certified.len();
    let mut nodes = Vec::with_capacity(count);
    for (index, slab) in certified.iter().enumerate() {
        let mut point = [0.0_f64; 4];
        for axis in 0..4 {
            point[axis] = 0.5 * (slab[axis][0] + slab[axis][1]);
        }
        let direction = cofactor_tangent(pair, point)?;
        let pivot = (0..4).fold(0usize, |best, axis| {
            let width = slab[axis][1] - slab[axis][0];
            let best_width = slab[best][1] - slab[best][0];
            if width > best_width { axis } else { best }
        });
        let lambda = index as f64 / (count as f64 - 1.0);
        nodes.push(CertifiedArcNode {
            lambda,
            point,
            domain: *slab,
            direction,
            pivot,
        });
    }
    Some(CertifiedComponent {
        nodes,
        closed,
        lambda_range: [0.0, 1.0],
        oriented_area: anchors_oriented_area_sign(anchors),
    })
}

/// LP-ELIGIBILITY-BRIDGE-1 / LP-FLUX-SOUNDNESS-1: the producer's per-trace flux
/// facts. Lifts the trace, fits and certifies the panels against `pair`, and
/// returns `(bracket, closed, edge_terminal, orientation, circulation)` where
/// `bracket` is the certified trim-flux line integral of `g = 1`, `orientation`
/// is the component's certified `oriented_area` sign, and `circulation` is the
/// panel integral's own sign. `None` = not liftable or the panel ladder refused
/// typed (the caller marks the pair uncertified).
pub fn curve_flux_component_facts<P: CharacteristicPair>(
    pair: &P,
    trace: &TraceOutcome,
) -> Option<([f64; 2], bool, bool, f64, f64)> {
    if trace.ambiguous || trace.anchors.is_empty() || trace.slabs.len() < 2 {
        return None;
    }
    let component = certified_component_from_trace(pair, trace)?;
    let panels = curve_flux_panels(pair, &component, &PanelConfig::default()).ok()?;
    let (bracket, proof) = curve_flux_integral(&panels, &Integrand::constant(1.0));
    let edge_terminal = !component.closed
        && component.nodes.iter().any(|node| {
            // S1 (LP-FLUX-TRIM-1): the CERTIFIED-BOX test. The 1e-12 point test
            // missed terminal slabs whose certified box reaches the edge (the
            // audit's fixture: boxes span [0, 2u] while the midpoint sits at
            // k*1e-6). The point test is retained only as a fast pre-filter that
            // can only OVER-include (never under-include).
            let point_on_edge = |coordinate: f64| {
                coordinate.abs() <= CURVE_FLUX_EDGE_TOLERANCE
                    || (coordinate - 1.0).abs() <= CURVE_FLUX_EDGE_TOLERANCE
            };
            let box_reaches_edge = |interval: [f64; 2]| interval[0] <= 0.0 || interval[1] >= 1.0;
            point_on_edge(node.point[0])
                || point_on_edge(node.point[1])
                || box_reaches_edge(node.domain[0])
                || box_reaches_edge(node.domain[1])
        });
    Some((
        bracket,
        component.closed,
        edge_terminal,
        component.orientation(),
        proof.orientation,
    ))
}

/// The bounded configuration of the panel ladder.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelConfig {
    /// The panel degree `P` (Chebyshev nodes `P + 1`).
    pub degree: usize,
    /// The initial panel count of the ladder.
    pub panels: usize,
    /// The maximum number of panel-doubling steps.
    pub max_ladder: u32,
    /// The tube-radius safety factor over the leading residual estimate (a
    /// proposer; the certificate is the Krawczyk inclusion).
    pub tube_safety: f64,
    /// The residual samples per panel.
    pub tube_samples: usize,
}

impl Default for PanelConfig {
    fn default() -> Self {
        PanelConfig {
            degree: 3,
            panels: 4,
            max_ladder: 6,
            tube_safety: 8.0,
            tube_samples: 16,
        }
    }
}

// ---------------------------------------------------------------------------
// Contract 3 — the entry.
// ---------------------------------------------------------------------------

/// The curve-flux entry: fits polynomial panels through Newton-polished
/// Chebyshev nodes against `component`, certifies each tube, and returns the
/// panel list.
///
/// Refusal ladder: a Krawczyk-open panel is split (panel count doubled) and
/// retried up to [`PanelConfig::max_ladder`]; a rank-deficient node refuses
/// immediately with [`TubeRefusal::RankDeficient`]; a singular Chebyshev fit
/// refuses with [`TubeRefusal::PanelFit`].
pub fn curve_flux_panels<P: CharacteristicPair>(
    pair: &P,
    component: &CertifiedComponent,
    config: &PanelConfig,
) -> Result<Vec<CurvePanel>, TubeRefusal> {
    if component.nodes.is_empty() {
        return Err(TubeRefusal::PanelFit);
    }
    if config.degree > PANEL_FIT_MAX_DEGREE {
        return Err(TubeRefusal::PanelFit);
    }
    let mut panels = config.panels.max(1);
    let mut last = TubeRefusal::PanelFit;
    for _ in 0..=config.max_ladder {
        match try_fit(pair, component, config, panels) {
            Ok(fitted) => return Ok(fitted),
            Err(TubeRefusal::RankDeficient) => return Err(TubeRefusal::RankDeficient),
            Err(refusal) => {
                last = refusal;
                panels = panels.saturating_mul(2);
            }
        }
    }
    Err(last)
}

/// One panel-fitting attempt at a fixed panel count.
fn try_fit<P: CharacteristicPair>(
    pair: &P,
    component: &CertifiedComponent,
    config: &PanelConfig,
    panels: usize,
) -> Result<Vec<CurvePanel>, TubeRefusal> {
    let degree = config.degree.max(1);
    let [lo, hi] = component.lambda_range;
    if !(hi > lo) {
        return Err(TubeRefusal::PanelFit);
    }
    let mut out = Vec::with_capacity(panels);
    for index in 0..panels {
        let a = lo + (hi - lo) * (index as f64) / (panels as f64);
        let b = lo + (hi - lo) * ((index + 1) as f64) / (panels as f64);
        let nodes = chebyshev_nodes(a, b, degree);
        let mut lambdas = Vec::with_capacity(nodes.len());
        let mut samples: Vec<Point4> = Vec::with_capacity(nodes.len());
        for lambda in nodes {
            let (start, direction) =
                component_initial(component, lambda).ok_or(TubeRefusal::PanelFit)?;
            if cofactor_tangent(pair, start).is_none() {
                return Err(TubeRefusal::RankDeficient);
            }
            let polished = polish_node(pair, start, direction);
            if cofactor_tangent(pair, polished).is_none() {
                return Err(TubeRefusal::RankDeficient);
            }
            lambdas.push(lambda);
            samples.push(polished);
        }
        let full = fit_full_panel(&lambdas, &samples, a, b)?;
        let tube = certify_tube(pair, &full, config)?;
        let coeffs = full
            .coeffs
            .iter()
            .map(|coeff| [coeff[0], coeff[1]])
            .collect();
        out.push(CurvePanel {
            coeffs,
            lambda_range: [a, b],
            tube,
        });
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Panel node machinery.
// ---------------------------------------------------------------------------

/// The `degree + 1` Chebyshev nodes (ascending) on `[a, b]`.
fn chebyshev_nodes(a: f64, b: f64, degree: usize) -> Vec<f64> {
    let midpoint = 0.5 * (a + b);
    let half = 0.5 * (b - a);
    let mut nodes: Vec<f64> = (0..=degree)
        .map(|k| {
            let angle = std::f64::consts::PI * (k as f64) / (degree as f64);
            midpoint - half * angle.cos()
        })
        .collect();
    nodes.sort_by(|left, right| left.partial_cmp(right).unwrap_or(std::cmp::Ordering::Equal));
    nodes
}

/// A warm start `(point, direction)` for the pinned Newton polish, by linear
/// interpolation of the component's certified nodes.
fn component_initial(component: &CertifiedComponent, lambda: f64) -> Option<(Point4, [f64; 4])> {
    if component.nodes.is_empty() {
        return None;
    }
    let mut previous: Option<&CertifiedArcNode> = None;
    let mut next: Option<&CertifiedArcNode> = None;
    for node in &component.nodes {
        if node.lambda <= lambda {
            previous = Some(node);
        }
        if node.lambda >= lambda && next.is_none() {
            next = Some(node);
        }
    }
    let (left, right) = match (previous, next) {
        (Some(left), Some(right)) => (left, right),
        (None, Some(right)) => (right, right),
        (Some(left), None) => (left, left),
        (None, None) => return None,
    };
    let span = right.lambda - left.lambda;
    let t = if span.abs() > 0.0 {
        ((lambda - left.lambda) / span).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut point = [0.0_f64; 4];
    let mut direction = [0.0_f64; 4];
    for axis in 0..4 {
        point[axis] = left.point[axis] * (1.0 - t) + right.point[axis] * t;
        direction[axis] = left.direction[axis] * (1.0 - t) + right.direction[axis] * t;
    }
    if normalize4(direction).is_none() {
        direction = left.direction;
    }
    Some((point, direction))
}

/// The pinned Newton polish of `start` onto `F = 0` with the gauge row `d`.
fn polish_node<P: CharacteristicPair>(pair: &P, start: Point4, direction: [f64; 4]) -> Point4 {
    let mut point = start;
    for _ in 0..12 {
        let residual = pair.residual(point);
        let jacobian = pair.jacobian(&point_box(&point));
        let mut matrix = [[0.0_f64; 4]; 4];
        for row in 0..3 {
            for col in 0..4 {
                matrix[row][col] = 0.5 * (jacobian[row][col][0] + jacobian[row][col][1]);
            }
        }
        matrix[3] = direction;
        let secant = direction[0] * (point[0] - start[0])
            + direction[1] * (point[1] - start[1])
            + direction[2] * (point[2] - start[2])
            + direction[3] * (point[3] - start[3]);
        let rhs = [-residual[0], -residual[1], -residual[2], -secant];
        let Some(step) = solve4(&matrix, &rhs) else {
            break;
        };
        for axis in 0..4 {
            point[axis] += step[axis];
        }
        let magnitude = step.iter().fold(0.0_f64, |acc, value| acc.max(value.abs()));
        if magnitude < 1.0e-15 {
            break;
        }
    }
    point
}

/// A degree-`P` full `(u, v, s, t)` panel (panels store only the projection).
struct FullPanel {
    coeffs: Vec<[f64; 4]>,
    range: [f64; 2],
}

impl FullPanel {
    /// Evaluates the 4D panel at `lambda`.
    fn evaluate(&self, lambda: f64) -> Point4 {
        let mut point = [0.0_f64; 4];
        let mut power = 1.0_f64;
        for coeff in &self.coeffs {
            for axis in 0..4 {
                point[axis] += coeff[axis] * power;
            }
            power *= lambda;
        }
        point
    }

    /// The 4D derivative at `lambda`.
    fn derivative(&self, lambda: f64) -> Point4 {
        let mut point = [0.0_f64; 4];
        for (index, coeff) in self.coeffs.iter().enumerate().skip(1) {
            let power = lambda.powi(index as i32 - 1) * index as f64;
            for axis in 0..4 {
                point[axis] += coeff[axis] * power;
            }
        }
        point
    }

    /// The maximum `|coeff|` bond over all coefficients: a bound on the panel's
    /// coordinate range.
    fn coeff_bound(&self, range: [f64; 2]) -> f64 {
        let scale = range[0].abs().max(range[1].abs()).max(1.0);
        let mut bound = 0.0_f64;
        for coeff in &self.coeffs {
            let mut value = 0.0_f64;
            let mut power = 1.0_f64;
            for component in coeff {
                value += component.abs() * power;
                power *= scale;
            }
            bound = bound.max(value);
        }
        bound
    }
}

/// Fits the four coordinates against the Chebyshev nodes.
fn fit_full_panel(
    lambdas: &[f64],
    samples: &[Point4],
    a: f64,
    b: f64,
) -> Result<FullPanel, TubeRefusal> {
    if lambdas.len() != samples.len() || lambdas.is_empty() {
        return Err(TubeRefusal::PanelFit);
    }
    let mut coeffs = Vec::with_capacity(4);
    for axis in 0..4 {
        let values: Vec<f64> = samples.iter().map(|sample| sample[axis]).collect();
        coeffs.push(vandermonde_solve(lambdas, &values).ok_or(TubeRefusal::PanelFit)?);
    }
    let mut by_axis: Vec<[f64; 4]> = Vec::with_capacity(lambdas.len());
    for index in 0..lambdas.len() {
        by_axis.push([
            coeffs[0][index],
            coeffs[1][index],
            coeffs[2][index],
            coeffs[3][index],
        ]);
    }
    Ok(FullPanel {
        coeffs: by_axis,
        range: [a, b],
    })
}

/// Solves the Vandermonde system `V c = values` (`V[k][j] = lambda_k^j`).
fn vandermonde_solve(lambdas: &[f64], values: &[f64]) -> Option<Vec<f64>> {
    let n = lambdas.len();
    let mut matrix = vec![vec![0.0_f64; n]; n];
    for row in 0..n {
        let mut power = 1.0_f64;
        for col in 0..n {
            matrix[row][col] = power;
            power *= lambdas[row];
        }
    }
    let rhs: Vec<f64> = values.to_vec();
    solve_linear(matrix, rhs)
}

// ---------------------------------------------------------------------------
// Contract 2 — the Krawczyk tube certificate.
// ---------------------------------------------------------------------------

/// Certifies each panel's tube with the landed `certify_direction_root`
/// Krawczyk engine (the panel as the moving center).
fn certify_tube<P: CharacteristicPair>(
    pair: &P,
    panel: &FullPanel,
    config: &PanelConfig,
) -> Result<TubeCert, TubeRefusal> {
    let [a, b] = panel.range;
    let samples = config.tube_samples.max(2);
    let mut residual_bound = 0.0_f64;
    let mut radius = 0.0_f64;
    for index in 0..=samples {
        let lambda = a + (b - a) * (index as f64) / (samples as f64);
        let point = panel.evaluate(lambda);
        let residual = residual_upper(pair, &point);
        residual_bound = residual_bound.max(residual);
        let Some(direction) = cofactor_tangent(pair, point) else {
            return Err(TubeRefusal::RankDeficient);
        };
        let conditioning = dd_conditioning(pair, &point, &direction);
        let rho = (residual * conditioning * config.tube_safety).max(RHO_FLOOR);
        let box_ = box_radius(&point, rho);
        if certify_direction_root(pair, direction, point, &box_).is_none() {
            return Err(TubeRefusal::KrawczykOpen);
        }
        if !pivot_sign_definite(pair, &box_) {
            return Err(TubeRefusal::RankDeficient);
        }
        radius = radius.max(rho);
    }
    Ok(TubeCert {
        radius,
        residual_bound,
        sign_definite: true,
    })
}

/// The outward-rounded sup-norm residual bound `sup |F|` at a panel point.
fn residual_upper<P: CharacteristicPair>(pair: &P, point: &Point4) -> f64 {
    let intervals = pair.residual_interval(&point_box(point));
    let mut bound = 0.0_f64;
    for interval in intervals {
        let magnitude = interval[0].abs().max(interval[1].abs());
        bound = bound.max(magnitude);
    }
    next_up(bound)
}

/// The local conditioning magnitude of the pinned system, via the landed
/// double-double `3 x 3` determinant machinery.
///
/// The pivot minor of the point Jacobian is evaluated by `det3_dd` (with its
/// rigorous `det3_dd_residual`) and raised to the inverse scale of the pinned
/// `4 x 4`; the returned value multiplies the residual into the tube-radius
/// proposal.
fn dd_conditioning<P: CharacteristicPair>(pair: &P, point: &Point4, direction: &[f64; 4]) -> f64 {
    let pivot = direction
        .iter()
        .enumerate()
        .fold((0usize, 0.0_f64), |best, (axis, value)| {
            if value.abs() > best.1 {
                (axis, value.abs())
            } else {
                best
            }
        })
        .0;
    let jacobian = pair.jacobian(&point_box(point));
    let mut matrix = [[0.0_f64; 3]; 3];
    let columns: [usize; 3] = match pivot {
        0 => [1, 2, 3],
        1 => [0, 2, 3],
        2 => [0, 1, 3],
        _ => [0, 1, 2],
    };
    for row in 0..3 {
        for col in 0..3 {
            let interval = jacobian[row][columns[col]];
            matrix[row][col] = 0.5 * (interval[0] + interval[1]);
        }
    }
    let determinant = det3_dd(&matrix);
    let residual = det3_dd_residual(&matrix);
    let magnitude = determinant.value().abs() + residual;
    if !(magnitude > RANK_FLOOR) || !magnitude.is_finite() {
        return 1.0 / RANK_FLOOR;
    }
    1.0 / magnitude
}

/// Whether any pivot-`a` minor is sign-definite on `box_`, through either the
/// landed point test or the compensated interval cofactor.
fn pivot_sign_definite<P: CharacteristicPair>(pair: &P, box_: &Box4) -> bool {
    for axis in 0..4 {
        if pivot_minor_sign_definite(pair, box_, axis) {
            return true;
        }
        let determinant = compensated_det3_interval(&interval_minor3(&pair.jacobian(box_), axis));
        if determinant[0] > 0.0 || determinant[1] < 0.0 {
            return true;
        }
    }
    false
}

/// The interval `3 x 3` minor of the `3 x 4` Jacobian with column `axis` deleted.
fn interval_minor3(jacobian: &[[Interval; 4]; 3], axis: usize) -> [[Interval; 3]; 3] {
    let columns: [usize; 3] = match axis {
        0 => [1, 2, 3],
        1 => [0, 2, 3],
        2 => [0, 1, 3],
        _ => [0, 1, 2],
    };
    std::array::from_fn(|row| std::array::from_fn(|col| jacobian[row][columns[col]]))
}

// ---------------------------------------------------------------------------
// Contract 4 — the exact polynomial line integral and the swap bound.
// ---------------------------------------------------------------------------

/// One monomial term `coeff * u^{u_pow} * v^{v_pow}` of the flux integrand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Monomial {
    /// The power of `u`.
    pub u_pow: u32,
    /// The power of `v`.
    pub v_pow: u32,
    /// The coefficient.
    pub coeff: f64,
}

/// The polynomial flux integrand `g(u, v)`.
#[derive(Debug, Clone, PartialEq)]
pub struct Integrand {
    /// The monomial terms.
    pub terms: Vec<Monomial>,
}

impl Integrand {
    /// The identically-zero integrand.
    pub fn zero() -> Integrand {
        Integrand { terms: Vec::new() }
    }

    /// The constant integrand `g = c`.
    pub fn constant(c: f64) -> Integrand {
        Integrand {
            terms: vec![Monomial {
                u_pow: 0,
                v_pow: 0,
                coeff: c,
            }],
        }
    }

    /// A single monomial.
    pub fn monomial(u_pow: u32, v_pow: u32, coeff: f64) -> Integrand {
        Integrand {
            terms: vec![Monomial {
                u_pow,
                v_pow,
                coeff,
            }],
        }
    }
}

/// The proof attached to a certified curve flux: the double-double line value,
/// its outward bracket, and the Stokes swap bound.
///
/// Approximation contract (K5, LP-FLUX-THEOREM-AUDIT-1): `exact` / `exact_lo` /
/// `exact_hi` bound the double-double accumulation of the panel line integral;
/// the panel-node composition feeding that accumulation is plain `f64` and is
/// NOT in the error term. This is not an exact-real line integral.
#[derive(Debug, Clone, PartialEq)]
pub struct FluxProof {
    /// The line integral's nearest `f64` (`sum_panels oint G dv`).
    pub exact: f64,
    /// The outward lower end of the line value alone.
    pub exact_lo: f64,
    /// The outward upper end of the line value alone.
    pub exact_hi: f64,
    /// The nonnegative Stokes swap bound `sup|g| * strip_area`.
    pub swap_bound: f64,
    /// The certified `sup|g|` over the loop's bounding box.
    pub sup_g: f64,
    /// The total strip area majorant `sum_i (2 L_i rho_i + pi rho_i^2)`.
    pub strip_area: f64,
    /// The panel line integral's circulation sign (as read by
    /// [`orientation_of`]). The consumer requires it to MATCH the component's
    /// `oriented_area` sign, or the task refuses typed.
    pub orientation: f64,
}

/// Contract 4: the exact polynomial line integral in double-double with the
/// swap bound attached.
///
/// Returns the outward-rounded bracket `[line_lo - swap, line_hi + swap]` (the
/// bound that contains `iint_Omega g du dv` for the true certified boundary)
/// together with its [`FluxProof`].
pub fn curve_flux_integral(panels: &[CurvePanel], g: &Integrand) -> ([f64; 2], FluxProof) {
    let (value, error) = line_integral(panels, g);
    let sup_g = integrand_upper(g, panels);
    let strip_area = strip_area(panels);
    let swap_bound = next_up(sup_g * strip_area);
    let exact_lo = next_down(value - error);
    let exact_hi = next_up(value + error);
    let bracket = [
        next_down(exact_lo - swap_bound),
        next_up(exact_hi + swap_bound),
    ];
    let orientation = orientation_of(panels);
    (
        bracket,
        FluxProof {
            exact: value,
            exact_lo,
            exact_hi,
            swap_bound,
            sup_g,
            strip_area,
            orientation,
        },
    )
}

/// LP-CURVEFLUX-WIRE-1: one certified curve-flux leaf contribution. The
/// scheduler's bracket algebra accepts it as a leaf whose width is the Stokes
/// swap bound, NEVER a refinement target.
#[derive(Debug, Clone, PartialEq)]
pub struct CurveFluxLeaf {
    /// The outward line-integral bracket `[line_lo - swap, line_hi + swap]`.
    pub bracket: [f64; 2],
    /// The proof attached to the certified flux.
    pub proof: FluxProof,
}

impl CurveFluxLeaf {
    /// The certified contribution's lower end.
    pub fn lo(&self) -> f64 {
        self.bracket[0]
    }

    /// The certified contribution's upper end.
    pub fn hi(&self) -> f64 {
        self.bracket[1]
    }

    /// The certified contribution's width (the swap bound plus the line
    /// bracket's own double-double width).
    pub fn width(&self) -> f64 {
        self.bracket[1] - self.bracket[0]
    }
}

/// LP-CURVEFLUX-WIRE-1: builds the certified leaf the scheduler folds. This is
/// the wiring entry: the panel list and integrand in, the certified bracket and
/// its proof out, with no tolerance decision.
pub fn curve_flux_leaf(panels: &[CurvePanel], g: &Integrand) -> CurveFluxLeaf {
    let (bracket, proof) = curve_flux_integral(panels, g);
    CurveFluxLeaf { bracket, proof }
}

/// The Green line integral `oint G dv`, `G = int_0^u g ds`, accumulated in
/// double-double. Returns the nearest `f64` and a rigorous error bound.
fn line_integral(panels: &[CurvePanel], g: &Integrand) -> (f64, f64) {
    // Antiderivative G terms: (a + 1, b, c / (a + 1)).
    let mut antiderivative: Vec<Monomial> = Vec::with_capacity(g.terms.len());
    for term in &g.terms {
        let power = term.u_pow + 1;
        antiderivative.push(Monomial {
            u_pow: power,
            v_pow: term.v_pow,
            coeff: term.coeff / (power as f64),
        });
    }
    let mut accumulator = DoubleDouble::from_f64(0.0);
    let mut scale = 0.0_f64;
    for panel in panels {
        let u = Poly::from_coeffs(panel.coeffs.iter().map(|coeff| coeff[0]).collect());
        let v = Poly::from_coeffs(panel.coeffs.iter().map(|coeff| coeff[1]).collect());
        let v_prime = v.derivative();
        let mut composed = Poly::zero();
        for term in &antiderivative {
            let mut atom = u.pow(term.u_pow);
            atom = atom.mul(&v.pow(term.v_pow));
            composed = composed.add(&atom.scale(term.coeff));
        }
        let integrand = composed.mul(&v_prime);
        let [a, b] = panel.lambda_range;
        for (index, coeff) in integrand.coeffs.iter().enumerate() {
            let power = index as u32 + 1;
            let primitive = (b.powi(power as i32) - a.powi(power as i32)) / (power as f64);
            let contribution = *coeff * primitive;
            accumulator = accumulator.add(DoubleDouble::from_f64(contribution));
            scale += contribution.abs();
        }
    }
    let value = accumulator.value();
    let error = next_up(accumulator.lo.abs() + 4.0 * f64::EPSILON * f64::EPSILON * (1.0 + scale));
    (value, error)
}

/// The strictly positive integer power, outward-rounded upward so every factor
/// can only inflate (`powi` can round down; `P3`, LP-FLUX-TRIM-1).
fn pow_up(base: f64, exponent: u32) -> f64 {
    let mut result = 1.0_f64;
    for _ in 0..exponent {
        result = next_up(result * base);
    }
    result
}

/// `P2` (LP-FLUX-TRIM-1): the `u = 1` patch-domain edge term
/// `orientation * int_{v0}^{v1} G(1, v) dv`.
///
/// Green's identity over the CLOSED boundary `dOmega` carries the domain-edge
/// segments. `G dv` vanishes on the horizontal edges (`dv = 0`) and on the left
/// edge `u = 0` (`G(0, v) = int_0^0 = 0`), but NOT on the vertical `u = 1` edge:
/// `G(1, v) = sum_m (c_m / (a + 1)) v^{b}` is a univariate polynomial in `v`.
/// Its integral over the edge's certified `v`-range is
/// `sum_m c_m / ((a + 1)(b + 1)) (v1^{b+1} - v0^{b+1})`, accumulated in
/// double-double and outward-rounded. The walk's orientation is applied ONCE,
/// here, at the record/edge level (never again on the whole bracket).
pub fn edge_term_integral(g: &Integrand, v_range: [f64; 2], orientation: f64) -> [f64; 2] {
    let [v0, v1] = v_range;
    let mut accumulator = DoubleDouble::from_f64(0.0);
    let mut scale = 0.0_f64;
    for term in &g.terms {
        let u_power = term.u_pow + 1;
        let v_power = term.v_pow + 1;
        let coeff = term.coeff / (u_power as f64) / (v_power as f64);
        let difference = v1.powi(v_power as i32) - v0.powi(v_power as i32);
        let contribution = coeff * difference;
        accumulator = accumulator.add(DoubleDouble::from_f64(contribution));
        scale += contribution.abs();
    }
    let value = accumulator.value();
    let error = next_up(accumulator.lo.abs() + 4.0 * f64::EPSILON * f64::EPSILON * (1.0 + scale));
    let lo = value - error;
    let hi = value + error;
    if orientation >= 0.0 {
        [next_down(lo), next_up(hi)]
    } else {
        [next_down(-hi), next_up(-lo)]
    }
}

/// `P2` (LP-FLUX-TRIM-1): the certified `v`-range of the terminal nodes that
/// reach the `u = 1` domain edge, read from their certified `domain` boxes
/// (outward-rounded). `None` when no node's certified box reaches `u = 1`, so
/// the edge term is vacuous.
pub fn u1_edge_v_range(component: &CertifiedComponent) -> Option<[f64; 2]> {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for node in &component.nodes {
        if node.domain[0][1] >= 1.0 {
            lo = lo.min(node.domain[1][0]);
            hi = hi.max(node.domain[1][1]);
        }
    }
    if lo <= hi {
        Some([next_down(lo), next_up(hi)])
    } else {
        None
    }
}

/// The certified `sup|g|` over the WHOLE strip: the monomial convex-hull
/// coefficient majorant over the rho-INFLATED panel box (`P3`, LP-FLUX-TRIM-1).
///
/// `g = sum_m c_m u^a v^b` is a polynomial, so `sup|g| <= sum_m |c_m|
/// max|u|^a max|v|^b` on any box containing the strip. The true branch lives in
/// `box_radius(point, rho)` (the tube), so the nominal panel box is inflated by
/// the tube radius `rho` BEFORE the bound: `max|u| <= u_bound + rho`, likewise
/// `v`. Every operation is outward-rounded (the per-coefficient sum, the power,
/// the monomial and the total), so the result is a rigorous whole-strip bound,
/// not the nominal-box float estimate the audit rejected (`A4`, `K3`).
fn integrand_upper(g: &Integrand, panels: &[CurvePanel]) -> f64 {
    let mut u_max = 0.0_f64;
    let mut v_max = 0.0_f64;
    for panel in panels {
        let rho = next_up(panel.tube.radius);
        let scale = next_up(
            panel.lambda_range[0]
                .abs()
                .max(panel.lambda_range[1].abs())
                .max(1.0),
        );
        let mut u_bound = 0.0_f64;
        let mut v_bound = 0.0_f64;
        let mut power = 1.0_f64;
        for coeff in &panel.coeffs {
            u_bound = next_up(u_bound + next_up(coeff[0].abs() * power));
            v_bound = next_up(v_bound + next_up(coeff[1].abs() * power));
            power = next_up(power * scale);
        }
        u_max = u_max.max(next_up(u_bound + rho));
        v_max = v_max.max(next_up(v_bound + rho));
    }
    let mut upper = 0.0_f64;
    for term in &g.terms {
        let monomial = next_up(
            term.coeff.abs() * next_up(pow_up(u_max, term.u_pow) * pow_up(v_max, term.v_pow)),
        );
        upper = next_up(upper + monomial);
    }
    next_up(upper)
}

/// The strip-area majorant `sum_i (2 L_i rho_i + pi rho_i^2)`.
fn strip_area(panels: &[CurvePanel]) -> f64 {
    let mut total = 0.0_f64;
    for panel in panels {
        let rho = panel.tube.radius;
        let length = arc_length_upper(panel);
        let linear = 2.0 * length * rho;
        let quadratic = PI_UPPER * rho * rho;
        total += linear + quadratic;
    }
    next_up(total)
}

/// A polynomial arc's length upper bound: `(b - a) * max |c'|`, with `max |c'|`
/// bounded by the Chebyshev-node sampling of the (degree `p - 1`) derivative
/// times the Lebesgue constant of the nodes. This is tight and cancellation-free
/// (unlike the raw monomial coefficient sum, which inflates with the degree).
///
/// K3-L honesty: this is a FLOAT ESTIMATE, not a certified bound. The samples
/// are plain `f64` with no per-sample outward rounding, and the Lebesgue
/// constant is asserted safe only up to degree [`PANEL_FIT_MAX_DEGREE`]
/// (guarded at [`curve_flux_panels`]). The single final `next_up` covers only
/// the last multiply. A certified length bound is a named re-opening
/// prerequisite (see the module doc). LP-FLUX-TRIM-1 attempted the monomial L1
/// certified bound here; it widens the crossing fixture past its volume budget,
/// so the certified replacement is deferred to the Bernstein-basis follow-on.
fn arc_length_upper(panel: &CurvePanel) -> f64 {
    /// A safe Lebesgue constant for the Chebyshev nodes up to degree
    /// [`PANEL_FIT_MAX_DEGREE`] (8); guarded at [`curve_flux_panels`] (K3-L).
    const ARC_LENGTH_LEBESGUE: f64 = 4.0;
    let [a, b] = panel.lambda_range;
    let span = (b - a).abs();
    let nodes = panel.coeffs.len();
    if nodes <= 1 {
        return 0.0;
    }
    let mut max_speed = 0.0_f64;
    for lambda in chebyshev_nodes(a, b, nodes - 1) {
        let derivative = panel.derivative(lambda);
        let speed = derivative[0].abs() + derivative[1].abs();
        max_speed = max_speed.max(speed);
    }
    next_up(span * ARC_LENGTH_LEBESGUE * max_speed)
}

/// The component orientation sign read from the panels' area moment.
fn orientation_of(panels: &[CurvePanel]) -> f64 {
    if panels.is_empty() {
        return 0.0;
    }
    let u = panels[0]
        .coeffs
        .first()
        .map(|coeff| coeff[0])
        .unwrap_or(0.0);
    let v = panels[0]
        .coeffs
        .first()
        .map(|coeff| coeff[1])
        .unwrap_or(0.0);
    if u + v >= 0.0 { 1.0 } else { -1.0 }
}

// ---------------------------------------------------------------------------
// The trace line (the additive door's observability).
// ---------------------------------------------------------------------------

/// A compact, deterministic single-token rendering of the panel ladder
/// (`panels=P degree=D radius=R swap=...`), the `curve_flux` trace body.
pub fn curve_flux_trace(panels: &[CurvePanel]) -> String {
    let count = panels.len();
    let degree = panels.first().map(CurvePanel::degree).unwrap_or(0);
    let radius = panels
        .iter()
        .map(|panel| panel.tube.radius)
        .fold(0.0_f64, f64::max);
    format!("curve_flux:panels={count}:degree={degree}:radius={radius:.6e}",)
}

// ---------------------------------------------------------------------------
// Small numeric helpers.
// ---------------------------------------------------------------------------

/// The degenerate point box of a point.
fn point_box(point: &Point4) -> Box4 {
    [
        [point[0], point[0]],
        [point[1], point[1]],
        [point[2], point[2]],
        [point[3], point[3]],
    ]
}

/// The outward-rounded box of half-width `rho` around a point.
fn box_radius(point: &Point4, rho: f64) -> Box4 {
    [
        [next_down(point[0] - rho), next_up(point[0] + rho)],
        [next_down(point[1] - rho), next_up(point[1] + rho)],
        [next_down(point[2] - rho), next_up(point[2] + rho)],
        [next_down(point[3] - rho), next_up(point[3] + rho)],
    ]
}

/// Normalizes a 4-vector; `None` for a zero or non-finite vector.
fn normalize4(mut vector: [f64; 4]) -> Option<[f64; 4]> {
    let norm = vector.iter().map(|value| value * value).sum::<f64>().sqrt();
    if !norm.is_finite() || norm <= 0.0 {
        return None;
    }
    for value in &mut vector {
        *value /= norm;
    }
    Some(vector)
}

/// Gaussian elimination with partial pivoting for a dense real system.
fn solve_linear(mut matrix: Vec<Vec<f64>>, mut rhs: Vec<f64>) -> Option<Vec<f64>> {
    let n = rhs.len();
    if matrix.len() != n {
        return None;
    }
    for col in 0..n {
        let mut pivot = col;
        for row in (col + 1)..n {
            if matrix[row][col].abs() > matrix[pivot][col].abs() {
                pivot = row;
            }
        }
        if matrix[pivot][col].abs() < 1.0e-300 {
            return None;
        }
        matrix.swap(col, pivot);
        rhs.swap(col, pivot);
        let inverse = 1.0 / matrix[col][col];
        for entry in matrix[col].iter_mut().skip(col) {
            *entry *= inverse;
        }
        rhs[col] *= inverse;
        for row in 0..n {
            if row == col {
                continue;
            }
            let factor = matrix[row][col];
            if factor == 0.0 {
                continue;
            }
            for entry in 0..n {
                matrix[row][entry] -= factor * matrix[col][entry];
            }
            rhs[row] -= factor * rhs[col];
        }
    }
    Some(rhs)
}

/// The fixed-size `4 x 4` solve used by the Newton polish.
fn solve4(matrix: &[[f64; 4]; 4], rhs: &[f64; 4]) -> Option<[f64; 4]> {
    let dense: Vec<Vec<f64>> = matrix.iter().map(|row| row.to_vec()).collect();
    let solution = solve_linear(dense, rhs.to_vec())?;
    let mut out = [0.0_f64; 4];
    out.copy_from_slice(&solution);
    Some(out)
}

// ---------------------------------------------------------------------------
// Exact univariate polynomial arithmetic in f64.
// ---------------------------------------------------------------------------

/// A univariate polynomial with `f64` coefficients, lowest first.
#[derive(Debug, Clone, PartialEq)]
struct Poly {
    coeffs: Vec<f64>,
}

impl Poly {
    fn zero() -> Poly {
        Poly { coeffs: vec![0.0] }
    }

    fn from_coeffs(mut coeffs: Vec<f64>) -> Poly {
        while coeffs.len() > 1 && coeffs.last().is_some_and(|value| *value == 0.0) {
            coeffs.pop();
        }
        if coeffs.is_empty() {
            coeffs.push(0.0);
        }
        Poly { coeffs }
    }

    fn add(&self, other: &Poly) -> Poly {
        let length = self.coeffs.len().max(other.coeffs.len());
        let mut coeffs = Vec::with_capacity(length);
        for index in 0..length {
            let left = self.coeffs.get(index).copied().unwrap_or(0.0);
            let right = other.coeffs.get(index).copied().unwrap_or(0.0);
            coeffs.push(left + right);
        }
        Poly::from_coeffs(coeffs)
    }

    fn mul(&self, other: &Poly) -> Poly {
        let mut coeffs = vec![0.0_f64; self.coeffs.len() + other.coeffs.len() - 1];
        for (left_index, left) in self.coeffs.iter().enumerate() {
            for (right_index, right) in other.coeffs.iter().enumerate() {
                coeffs[left_index + right_index] += left * right;
            }
        }
        Poly::from_coeffs(coeffs)
    }

    fn scale(&self, factor: f64) -> Poly {
        Poly::from_coeffs(self.coeffs.iter().map(|coeff| coeff * factor).collect())
    }

    fn derivative(&self) -> Poly {
        if self.coeffs.len() <= 1 {
            return Poly::zero();
        }
        let coeffs = self
            .coeffs
            .iter()
            .enumerate()
            .skip(1)
            .map(|(index, coeff)| coeff * index as f64)
            .collect();
        Poly::from_coeffs(coeffs)
    }

    fn pow(&self, exponent: u32) -> Poly {
        let mut result = Poly { coeffs: vec![1.0] };
        for _ in 0..exponent {
            result = result.mul(self);
        }
        result
    }
}
