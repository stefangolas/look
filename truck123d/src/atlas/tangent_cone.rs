#![deny(clippy::unwrap_used)]
//! LP-W4-SCT-CONE — the certified 4D tangent cone and the single-component gate
//! (theorem-spec addendum B, obligations 3-5 and the B3/SCT gate).
//!
//! This is the topology tier of the exclusion-first restructure. Three devices
//! are landed here, each a SEPARATELY certified premise so that every terminal
//! verdict the gate issues rests on certificates, never on a float guess:
//!
//! * [`certified_tangent_cone`] (H3) — under certified regularity (the landed
//!   rank-margin device, `atlas::margin`) the null direction of the `3 x 4`
//!   interval Jacobian has components equal to the four signed `3 x 3` minors
//!   (`(-1)^i det M_i`, the cofactor tangent of 2N1 Lemma 4.1). A tangent
//!   direction's minor-quadruple is defined only up to POSITIVE scaling and the
//!   NLT sign test is scale-invariant, so there is NO normalization step: the
//!   cone IS the outward-rounded interval box of the four minors. A minor whose
//!   interval straddles zero makes the cone not strictly one-sided; the routine
//!   then returns `None` — the SUBDIVIDE signal, never a verdict.
//!
//! * [`no_loop_certificate`] (NLT) — a witness direction `d` with the
//!   outward-rounded inequality `d.tau > 0` for every cone generator (the
//!   [`crate::atlas::homogeneous::sign_definite_hull`] margin pattern in 4D).
//!   The f64 search for `d` is untrusted; the certificate is the
//!   outward-rounded lower bound of `d.tau` over the whole cone box, and a
//!   positive bound means the tangent's `d`-coordinate is strictly monotone, so
//!   no component of `Z` can close a loop. Cones only SHRINK under subdivision,
//!   so a cone computed at a high node inherits to every descendant (the W2
//!   atlas caching discipline; [`TangentCone::intersect`] is the meet).
//!
//! * [`decide_sct`] (the B4 flow) — hull separation -> regularity -> NLT ->
//!   boundary count. With NLT witnessed every component of `Z` is an arc with
//!   endpoints on `dD` (the rectangular hyperfaces, the recorded `dD` decision)
//!   and `pi_d` strictly monotone, so the component count is half the certified
//!   transverse boundary-root count. `k = 0` is a certified no-curve terminal
//!   (the A3 case); `k = 1` is the typed TRACE-READY terminal the tracer will
//!   consume (the tracer is NOT wired here); `k >= 2` or any failed premise is
//!   the SUBDIVIDE signal. A depth budget turns an unresolved box at the depth
//!   ceiling into the typed [`SctVerdict::BudgetExhausted`] terminal, distinct
//!   from every verdict and counted in [`SctCensus`].
//!
//! The module is additive and inert: it changes no existing verdict, and the
//! landed dovetail stays reachable, unchanged, as the completeness backstop.
//! Every certified set on the fixture batteries is equal-or-grown.

use truck_epistemics::realize::RefusalKind;

use crate::atlas::contract::{next_down, next_up};
use crate::atlas::margin::{Iv, certify_characteristic_regularity};

// ---------------------------------------------------------------------------
// Correctly outward-rounded interval primitives.
//
// The same discipline as the landed rank-margin device: an exact operation
// stays a point interval (so the identity fixture is not rounded away), and an
// operation that rounds is widened by one ulp on the side the exact value lies.
// ---------------------------------------------------------------------------

/// The correctly outward-rounded product `a * b`.
fn mul_point(a: f64, b: f64) -> Iv {
    if (a == 0.0 && b.is_finite()) || (b == 0.0 && a.is_finite()) {
        return [0.0, 0.0];
    }
    let product = a * b;
    if !product.is_finite() {
        return [product, product];
    }
    let residual = a.mul_add(b, -product);
    if residual > 0.0 {
        [product, next_up(product)]
    } else if residual < 0.0 {
        [next_down(product), product]
    } else {
        [product, product]
    }
}

/// The correctly outward-rounded sum `a + b` (Knuth two-sum).
fn add_point(a: f64, b: f64) -> Iv {
    let sum = a + b;
    if !sum.is_finite() {
        return [sum, sum];
    }
    let bb = sum - a;
    let residual = (a - (sum - bb)) + (b - bb);
    if residual > 0.0 {
        [sum, next_up(sum)]
    } else if residual < 0.0 {
        [next_down(sum), sum]
    } else {
        [sum, sum]
    }
}

/// The outward-rounded interval product.
fn mul_interval(a: Iv, b: Iv) -> Iv {
    let p0 = mul_point(a[0], b[0]);
    let p1 = mul_point(a[0], b[1]);
    let p2 = mul_point(a[1], b[0]);
    let p3 = mul_point(a[1], b[1]);
    [
        p0[0].min(p1[0]).min(p2[0]).min(p3[0]),
        p0[1].max(p1[1]).max(p2[1]).max(p3[1]),
    ]
}

/// The outward-rounded interval sum.
fn add_interval(a: Iv, b: Iv) -> Iv {
    let lo = add_point(a[0], b[0]);
    let hi = add_point(a[1], b[1]);
    [lo[0], hi[1]]
}

/// The outward-rounded interval negation. Negation is exact in IEEE-754, so
/// this preserves a point interval (including zero) without widening.
fn neg_interval(a: Iv) -> Iv {
    [-a[1], -a[0]]
}

/// Whether the interval contains zero.
fn contains_zero(a: Iv) -> bool {
    a[0] <= 0.0 && a[1] >= 0.0
}

/// The outward-rounded interval `3 x 3` determinant (the landed `det3` shape).
fn det3(matrix: &[[Iv; 3]; 3]) -> Iv {
    let a = mul_interval(
        matrix[0][0],
        add_interval(
            mul_interval(matrix[1][1], matrix[2][2]),
            neg_interval(mul_interval(matrix[1][2], matrix[2][1])),
        ),
    );
    let b = mul_interval(
        matrix[0][1],
        add_interval(
            mul_interval(matrix[1][0], matrix[2][2]),
            neg_interval(mul_interval(matrix[1][2], matrix[2][0])),
        ),
    );
    let c = mul_interval(
        matrix[0][2],
        add_interval(
            mul_interval(matrix[1][0], matrix[2][1]),
            neg_interval(mul_interval(matrix[1][1], matrix[2][0])),
        ),
    );
    add_interval(add_interval(a, neg_interval(b)), c)
}

/// The `3 x 3` minor of the `3 x 4` Jacobian with column `axis` deleted.
fn minor3(jacobian: &[[Iv; 4]; 3], axis: usize) -> [[Iv; 3]; 3] {
    let mut minor = [[[0.0, 0.0]; 3]; 3];
    let mut col = 0usize;
    for source in 0..4 {
        if source == axis {
            continue;
        }
        for row in 0..3 {
            minor[row][col] = jacobian[row][source];
        }
        col += 1;
    }
    minor
}

/// The signed cofactor-tangent component `(-1)^axis det M_axis`.
fn signed_minor(jacobian: &[[Iv; 4]; 3], axis: usize) -> Iv {
    let determinant = det3(&minor3(jacobian, axis));
    if axis.is_multiple_of(2) {
        determinant
    } else {
        neg_interval(determinant)
    }
}

// ---------------------------------------------------------------------------
// H3: the certified tangent cone.
// ---------------------------------------------------------------------------

/// The certified tangent cone: the outward-rounded interval box of the four
/// signed `3 x 3` minors of the `3 x 4` interval Jacobian.
///
/// A tangent direction is represented by its minor quadruple only up to
/// positive scaling, and the NLT sign test is scale-invariant, so the cone is
/// exactly this box and no normalization is performed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TangentCone {
    generators: [Iv; 4],
}

impl TangentCone {
    /// The low-level constructor from the four generator intervals.
    ///
    /// This performs no certification: the certified path is
    /// [`certified_tangent_cone`]. It is public so the gate's refusal fixtures
    /// can construct a cone that is not one-sided (a cone containing both a
    /// direction and its negative) and so the inheritance meet can be
    /// exercised directly.
    pub const fn from_generators(generators: [Iv; 4]) -> Self {
        TangentCone { generators }
    }

    /// The four generator intervals, in axis order.
    pub fn generators(&self) -> &[Iv; 4] {
        &self.generators
    }

    /// Whether every generator interval is strictly one-signed (the cone is
    /// strictly one-sided and pointed).
    pub fn is_one_sided(&self) -> bool {
        self.generators.iter().all(|g| !contains_zero(*g))
    }

    /// Whether `direction` lies in the cone box, coordinatewise.
    pub fn contains_direction(&self, direction: &[f64; 4]) -> bool {
        (0..4).all(|axis| {
            direction[axis] >= self.generators[axis][0]
                && direction[axis] <= self.generators[axis][1]
        })
    }

    /// The cone meet: the componentwise intersection of two cones, or `None`
    /// when the intersection empties an axis. Cones only shrink under
    /// subdivision, so a parent cone intersected with a child cone contains the
    /// child's true tangent directions (the inheritance discipline).
    pub fn intersect(&self, other: &TangentCone) -> Option<TangentCone> {
        let mut generators = [[0.0, 0.0]; 4];
        for axis in 0..4 {
            let lo = self.generators[axis][0].max(other.generators[axis][0]);
            let hi = self.generators[axis][1].min(other.generators[axis][1]);
            if lo > hi {
                return None;
            }
            generators[axis] = [lo, hi];
        }
        Some(TangentCone { generators })
    }
}

/// The typed refusal of the tangent-cone certificate.
///
/// The H1 precondition used to be a debug-only assertion: it panicked in dev
/// on non-transversal pairs and was compiled out in release builds, where it
/// silently returned curves at non-transversal leaves. The certificate now
/// refuses at the site with this type, whose [`TangentConeRefusal::kind`] is an
/// existing member of the realize taxonomy — no panic and no new kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TangentConeRefusal {
    /// The characteristic Jacobian's rank margin did not certify (H1): the
    /// contact is not transversally regular. This is the typed
    /// `SeedUncertified` refusal (Inconclusive) the tracer consumes.
    RegularityUncertified,
    /// A signed `3 x 3` minor straddles zero (H3): the cone is not strictly
    /// one-sided, so there is no certified tangent cone (the SUBDIVIDE signal).
    NotOneSided,
}

impl TangentConeRefusal {
    /// The stable machine slug of this refusal.
    pub const fn code(self) -> &'static str {
        match self {
            TangentConeRefusal::RegularityUncertified => "regularity_uncertified",
            TangentConeRefusal::NotOneSided => "cone_not_one_sided",
        }
    }

    /// The realize-taxonomy kind this refusal reports under (existing kinds
    /// only).
    pub const fn kind(self) -> RefusalKind {
        match self {
            TangentConeRefusal::RegularityUncertified => RefusalKind::SeedUncertified,
            TangentConeRefusal::NotOneSided => RefusalKind::TangentialCurve,
        }
    }
}

/// Certifies the tangent cone (H3) of the `3 x 4` characteristic Jacobian of
/// one pair leaf, returning the typed refusal when the certificate does not
/// hold.
///
/// The H1 rank-margin precondition is checked here, at the site. A failure is
/// [`TangentConeRefusal::RegularityUncertified`], never a panic. The cone is
/// the outward-rounded interval box of the four signed `3 x 3` minors; a minor
/// that straddles zero is [`TangentConeRefusal::NotOneSided`] (the SUBDIVIDE
/// signal).
pub fn certified_tangent_cone_typed(
    jacobian: &[[Iv; 4]; 3],
) -> Result<TangentCone, TangentConeRefusal> {
    if !certify_characteristic_regularity(jacobian).is_transversal() {
        return Err(TangentConeRefusal::RegularityUncertified);
    }
    let mut generators = [[0.0, 0.0]; 4];
    for axis in 0..4 {
        let component = signed_minor(jacobian, axis);
        if contains_zero(component) {
            return Err(TangentConeRefusal::NotOneSided);
        }
        generators[axis] = component;
    }
    Ok(TangentCone { generators })
}

/// Certifies the tangent cone (H3) of the `3 x 4` characteristic Jacobian of
/// one pair leaf.
///
/// The cone is the outward-rounded interval box of the four signed `3 x 3`
/// minors. `None` means either the rank margin did not certify (H1) or a minor
/// interval straddles zero (the cone is not strictly one-sided), which is the
/// SUBDIVIDE signal — never a verdict. The typed cause is available through
/// [`certified_tangent_cone_typed`]; this compatibility entry point preserves
/// the frozen `Option` contract.
pub fn certified_tangent_cone(jacobian: &[[Iv; 4]; 3]) -> Option<TangentCone> {
    certified_tangent_cone_typed(jacobian).ok()
}

// ---------------------------------------------------------------------------
// NLT: the no-loop certificate.
// ---------------------------------------------------------------------------

/// The no-loop witness: a direction `d` and the outward-rounded positive lower
/// bound of `d.tau` over the whole cone. `d.tau > 0` for every cone generator
/// means the tangent's `d`-coordinate is strictly monotone, so no component of
/// `Z` closes a loop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoLoopWitness {
    /// The witnessing direction.
    pub direction: [f64; 4],
    /// The certified positive lower bound of `d.tau` over the cone.
    pub margin: f64,
}

/// The outward-rounded lower bound of `d * t` over the interval `t`.
fn product_lower(d: f64, interval: Iv) -> f64 {
    let low = mul_point(d, interval[0]);
    let high = mul_point(d, interval[1]);
    low[0].min(high[0])
}

/// The outward-rounded lower bound of `d.tau` over the cone box.
fn dot_lower(direction: &[f64; 4], cone: &TangentCone) -> f64 {
    let mut accumulator = 0.0;
    let mut started = false;
    for axis in 0..4 {
        let term = product_lower(direction[axis], cone.generators[axis]);
        accumulator = if started {
            add_point(accumulator, term)[0]
        } else {
            started = true;
            term
        };
    }
    accumulator
}

/// The deterministic untrusted candidate directions: the cone's orthant sign
/// vector, its midpoint direction, then the eight signed coordinate axes. The
/// sign vector is tried first because a strictly one-sided cone is always
/// witnessed by it.
fn candidate_directions(cone: &TangentCone) -> Vec<[f64; 4]> {
    let mut candidates: Vec<[f64; 4]> = Vec::new();
    let mut sign = [0.0f64; 4];
    let mut one_sided = true;
    let mut center = [0.0f64; 4];
    let mut center_nonzero = true;
    for axis in 0..4 {
        let [lo, hi] = cone.generators[axis];
        if lo > 0.0 {
            sign[axis] = 1.0;
        } else if hi < 0.0 {
            sign[axis] = -1.0;
        } else {
            one_sided = false;
        }
        center[axis] = 0.5 * lo + 0.5 * hi;
        if center[axis] == 0.0 {
            center_nonzero = false;
        }
    }
    if one_sided {
        candidates.push(sign);
    }
    if center_nonzero {
        candidates.push(center);
    }
    for axis in 0..4 {
        let mut positive = [0.0f64; 4];
        positive[axis] = 1.0;
        candidates.push(positive);
        let mut negative = [0.0f64; 4];
        negative[axis] = -1.0;
        candidates.push(negative);
    }
    candidates
}

/// Certifies no-loop (NLT) for the cone: a witness direction `d` with the
/// outward-rounded inequality `d.tau > 0` for every cone generator.
///
/// The f64 candidate search is untrusted; the returned witness is accepted only
/// when the outward-rounded lower bound of `d.tau` over the whole cone box is
/// strictly positive. `None` proves nothing and routes to SUBDIVIDE.
pub fn no_loop_certificate(cone: &TangentCone) -> Option<NoLoopWitness> {
    for direction in candidate_directions(cone) {
        let margin = dot_lower(&direction, cone);
        if margin > 0.0 {
            return Some(NoLoopWitness { direction, margin });
        }
    }
    None
}

// ---------------------------------------------------------------------------
// The B4 decision procedure: hull separation -> regularity -> NLT -> count.
// ---------------------------------------------------------------------------

/// The certified premises of the SCT gate for one box.
///
/// `hull_separated` is the landed hull-gate verdict when that device is
/// reachable (a certified no-curve on its own); `boundary_exhaustive` is the
/// A3-absence machinery's exhaustiveness flag (no capped face, no
/// resolution-floor drop, no boundary non-transversality); `boundary_roots` is
/// the certified transverse boundary-root count from the exhaustive enumeration
/// over the rectangular hyperfaces.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SctEvidence {
    /// The hull-separation gate verdict (certified no-curve), if reachable.
    pub hull_separated: bool,
    /// The characteristic Jacobian's rank margin certified transversal (H1).
    pub regularity: bool,
    /// The certified tangent cone, if the cone is strictly one-sided.
    pub cone: Option<TangentCone>,
    /// The no-loop witness, if NLT certified.
    pub nlt: Option<NoLoopWitness>,
    /// The boundary enumeration was exhaustive (no cap, no floor drop, no
    /// non-transversality).
    pub boundary_exhaustive: bool,
    /// Every certified boundary root is transverse (per-root rank margin).
    pub boundary_transverse: bool,
    /// The certified transverse boundary-root count.
    pub boundary_roots: usize,
}

impl SctEvidence {
    /// Assembles the gate premises from the landed devices: the rank margin
    /// (regularity), the certified tangent cone, and the no-loop certificate
    /// are all computed from the leaf's characteristic Jacobian; the hull and
    /// boundary facts come from the caller's exhaustive enumeration.
    pub fn from_jacobian(
        jacobian: &[[Iv; 4]; 3],
        hull_separated: bool,
        boundary_exhaustive: bool,
        boundary_transverse: bool,
        boundary_roots: usize,
    ) -> SctEvidence {
        let regularity = certify_characteristic_regularity(jacobian).is_transversal();
        let cone = certified_tangent_cone(jacobian);
        let nlt = cone.and_then(|cone| no_loop_certificate(&cone));
        SctEvidence {
            hull_separated,
            regularity,
            cone,
            nlt,
            boundary_exhaustive,
            boundary_transverse,
            boundary_roots,
        }
    }
}

/// Why the SCT gate routed a box to SUBDIVIDE.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SctRefusal {
    /// The characteristic Jacobian's rank margin is uncertified.
    RegularityUncertified,
    /// No no-loop witness exists (the cone is not strictly one-sided).
    NoLoopUncertified,
    /// The boundary enumeration is not exhaustive (a capped face invalidates
    /// the count).
    BoundaryNotExhaustive,
    /// A certified boundary root is not transverse.
    BoundaryNontransverse,
    /// The certified boundary-root count is odd: it cannot be twice a component
    /// count.
    OddBoundaryRootCount,
    /// The count certifies `k >= 2` components: the box must be subdivided.
    MultipleComponents {
        /// The certified component count.
        components: usize,
    },
}

impl SctRefusal {
    /// The stable machine slug of this refusal.
    pub fn code(&self) -> &'static str {
        match self {
            SctRefusal::RegularityUncertified => "regularity_uncertified",
            SctRefusal::NoLoopUncertified => "no_loop_uncertified",
            SctRefusal::BoundaryNotExhaustive => "boundary_not_exhaustive",
            SctRefusal::BoundaryNontransverse => "boundary_nontransverse",
            SctRefusal::OddBoundaryRootCount => "odd_boundary_root_count",
            SctRefusal::MultipleComponents { .. } => "multiple_components",
        }
    }
}

/// The terminal verdict or subdivision signal of the B4 decision procedure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SctVerdict {
    /// `k = 0`: a certified no-curve box (the A3 absence case).
    NoCurve,
    /// `k = 1`: a single-component arc with both endpoints on `dD`. The typed
    /// TRACE-READY terminal the tracer consumes (not wired here).
    TraceReady {
        /// The certified component count (always one).
        components: usize,
        /// The certified transverse boundary-root count (always two).
        boundary_roots: usize,
    },
    /// The box must be subdivided; the payload names the failed premise or the
    /// multi-component count.
    Subdivide(SctRefusal),
    /// The depth budget was exhausted before the box resolved. Distinct from
    /// every verdict and from the subdivision signal.
    BudgetExhausted,
}

impl SctVerdict {
    /// Whether this is a terminal verdict (a certified verdict, not a signal).
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            SctVerdict::NoCurve | SctVerdict::TraceReady { .. } | SctVerdict::BudgetExhausted
        )
    }

    /// The stable machine slug of this verdict.
    pub fn code(&self) -> &'static str {
        match self {
            SctVerdict::NoCurve => "no_curve",
            SctVerdict::TraceReady { .. } => "trace_ready",
            SctVerdict::Subdivide(_) => "subdivide",
            SctVerdict::BudgetExhausted => "budget_exhausted",
        }
    }
}

/// The pre-decided depth budget of the SCT gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SctBudget {
    /// The subdivision depth ceiling: an unresolved box at this depth becomes
    /// the [`SctVerdict::BudgetExhausted`] terminal.
    pub max_depth: u32,
}

/// The default depth ceiling (small and fixed; the gate resolves k = 0 / k = 1
/// boxes at the root, so only genuinely unresolved boxes reach the ceiling).
pub const SCT_DEFAULT_MAX_DEPTH: u32 = 6;

impl Default for SctBudget {
    fn default() -> Self {
        SctBudget {
            max_depth: SCT_DEFAULT_MAX_DEPTH,
        }
    }
}

/// The B4 decision procedure on one box.
///
/// Order: hull separation -> regularity -> NLT -> boundary count. A certified
/// hull separation is a no-curve verdict on its own. Otherwise regularity, NLT,
/// boundary exhaustiveness and per-root transversality are checked in turn; a
/// failed premise (or an odd root count) is the SUBDIVIDE signal, and at the
/// depth ceiling becomes [`SctVerdict::BudgetExhausted`]. With every premise
/// held, the component count `k = roots / 2` decides: `k = 0` is a certified
/// no-curve, `k = 1` is TRACE-READY, `k >= 2` is SUBDIVIDE.
pub fn decide_sct(evidence: &SctEvidence, depth: u32, budget: SctBudget) -> SctVerdict {
    if evidence.hull_separated {
        return SctVerdict::NoCurve;
    }
    let failed_premise = if !evidence.regularity {
        Some(SctRefusal::RegularityUncertified)
    } else if evidence.nlt.is_none() {
        Some(SctRefusal::NoLoopUncertified)
    } else if !evidence.boundary_exhaustive {
        Some(SctRefusal::BoundaryNotExhaustive)
    } else if !evidence.boundary_transverse {
        Some(SctRefusal::BoundaryNontransverse)
    } else if !evidence.boundary_roots.is_multiple_of(2) {
        Some(SctRefusal::OddBoundaryRootCount)
    } else {
        None
    };
    if let Some(refusal) = failed_premise {
        return unresolved_verdict(depth, budget, refusal);
    }
    match evidence.boundary_roots / 2 {
        0 => SctVerdict::NoCurve,
        1 => SctVerdict::TraceReady {
            components: 1,
            boundary_roots: evidence.boundary_roots,
        },
        components => {
            unresolved_verdict(depth, budget, SctRefusal::MultipleComponents { components })
        }
    }
}

/// The SUBDIVIDE signal, or the typed budget-exhausted terminal at the depth
/// ceiling.
fn unresolved_verdict(depth: u32, budget: SctBudget, refusal: SctRefusal) -> SctVerdict {
    if depth >= budget.max_depth {
        SctVerdict::BudgetExhausted
    } else {
        SctVerdict::Subdivide(refusal)
    }
}

// ---------------------------------------------------------------------------
// The SCT census (obligation 9).
// ---------------------------------------------------------------------------

/// The SCT gate observability counters: every decided box is counted in exactly
/// one class, and the budget-exhausted terminal is counted distinctly from the
/// verdicts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SctCensus {
    /// The boxes certified no-curve (`k = 0`).
    pub no_curve: usize,
    /// The boxes certified trace-ready (`k = 1`).
    pub trace_ready: usize,
    /// The boxes routed to subdivision.
    pub subdivide: usize,
    /// The boxes that hit the depth budget.
    pub budget_exhausted: usize,
}

impl SctCensus {
    /// Records one verdict.
    pub fn record(&mut self, verdict: SctVerdict) {
        match verdict {
            SctVerdict::NoCurve => self.no_curve += 1,
            SctVerdict::TraceReady { .. } => self.trace_ready += 1,
            SctVerdict::Subdivide(_) => self.subdivide += 1,
            SctVerdict::BudgetExhausted => self.budget_exhausted += 1,
        }
    }

    /// Folds another census in (counter-additive).
    pub fn merge(&mut self, other: &SctCensus) {
        self.no_curve += other.no_curve;
        self.trace_ready += other.trace_ready;
        self.subdivide += other.subdivide;
        self.budget_exhausted += other.budget_exhausted;
    }

    /// The total boxes counted.
    pub fn total(&self) -> usize {
        self.no_curve + self.trace_ready + self.subdivide + self.budget_exhausted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point_jacobian(rows: [[f64; 4]; 3]) -> [[Iv; 4]; 3] {
        rows.map(|row| row.map(|value| [value, value]))
    }

    fn epsilon_jacobian() -> [[Iv; 4]; 3] {
        let epsilon = 1.0e-3;
        point_jacobian([
            [1.0, 0.0, 0.0, epsilon],
            [0.0, 1.0, 0.0, epsilon],
            [0.0, 0.0, 1.0, epsilon],
        ])
    }

    #[test]
    fn h1_refuses_non_regularity_with_the_typed_seed_kind() {
        let jacobian = point_jacobian([[0.0; 4]; 3]);
        assert_eq!(
            certified_tangent_cone_typed(&jacobian),
            Err(TangentConeRefusal::RegularityUncertified)
        );
        assert_eq!(
            TangentConeRefusal::RegularityUncertified.kind(),
            RefusalKind::SeedUncertified
        );
        assert_eq!(certified_tangent_cone(&jacobian), None);
    }

    #[test]
    fn h3_refuses_a_straddling_minor_without_panicking() {
        let jacobian = point_jacobian([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
        ]);
        assert!(
            certify_characteristic_regularity(&jacobian).is_transversal(),
            "the rank margin certifies; only the cone is not one-sided"
        );
        assert_eq!(
            certified_tangent_cone_typed(&jacobian),
            Err(TangentConeRefusal::NotOneSided)
        );
        assert_eq!(certified_tangent_cone(&jacobian), None);
    }

    #[test]
    fn a_regular_one_sided_cone_still_certifies() {
        let jacobian = epsilon_jacobian();
        let cone = certified_tangent_cone_typed(&jacobian).expect("the cone certifies");
        assert!(cone.is_one_sided());
        assert_eq!(certified_tangent_cone(&jacobian), Some(cone));
    }
}
