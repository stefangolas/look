//! LP-ADM-2L-R4-CHARTS — the certified `R^4` projection coverage and its
//! continuation-first discovery engine.
//!
//! Chain: ... 2J -> 2K -> **2L (this)**. The 4-D chart certificate
//! ([`chart4::certify_chart4`]) classifies boxes DIRECTLY for
//! `G : R^4 -> R^3` into the trichotomy
//!
//! ```text
//! exclude  |  certified chart  |  subdivide / refuse
//! ```
//!
//! with no separate seed-discovery stage (the 2K elimination -> seed -> lift
//! sequencing is abandoned). This leaf is the coverage engine over that
//! trichotomy: the dimension-up mirror of the landed `coverage` leaf. The
//! terminal boxes are [`LeafClass4::Excluded`] (a C0 residual exclusion),
//! [`LeafClass4::Chart`] (a certified C1 4-D chart), [`LeafClass4::Junction`]
//! (an isolated rank-deficient box), or [`LeafClass4::Refused`] (the honest
//! MIN_BOX `ProjectionIncomplete`). MIN_BOX and the refusal taxonomy are
//! unchanged.
//!
//! # Continuation-first ordering (the binding runtime constraint)
//!
//! The engine does NOT blind-subdivide the whole 4-box. Its pending queue is
//! ordered by descending largest-axis width, ties broken by DESCENDING creation
//! serial, so the two children of a split are popped consecutively: once one
//! child certifies a chart, its sibling (which shares the split face) is the
//! very next chart test — CONTINUATION / NEIGHBOR ADMISSION through the shared
//! certified face rather than independent rediscovery. A chart certified in a
//! box face-adjacent to an already-charted box is recorded as a continuation
//! admission; a chart with no charted neighbour is a rediscovery. Both counts
//! are carried so the census can assert that rediscovery is the exception.
//!
//! # Scope
//!
//! This leaf is additive and inert: nothing runs outside the `LOOK_TRACE`
//! census and the certified boolean funnel is untouched.

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::atlas::arrangement::{
    ChartProjection, Enclosure, FragmentEndpoint, Point2, ProjectedTrace,
};
use crate::atlas::chart_inclusion::Interval;
use crate::atlas::chart4::{
    Chart4Refusal, ChartCertificate4, ContactBox4, ContactJacobian4, ContactSystem4,
    certify_chart4, exclude4, krawczyk_ratio4, valid_box4,
};
use crate::atlas::contract::{next_down, next_up};
use crate::atlas::coverage::CoverageCounts;
use crate::atlas::pair_system::{PairBox, SEED_PRUNE_SUBDIVISION_DEPTH, SurfacePatch};
use crate::atlas::trace_march::{
    BOUNDARY_TRACE_ID, BoundaryFace, MarchCensus, MarchConfig, MarchRefusal, MarchedTrace,
    PROJECTION_AXES, PairSsi, SeamTable, TraceProjection, assemble_pair, stitch_pairs,
};

/// A terminal coverage-box identifier. Deterministic and caller-visible.
pub type BoxId = u64;

/// The `R^4` projection-coverage configuration: the MIN_BOX floor plus a node
/// budget. The floor is the same largest-axis width the engine subdivides to;
/// the node budget bounds the visited box count so a pair refuses typed rather
/// than overrunning.
///
/// LP-ADM-2M adds the GRADUATED floor: the terminal floor is a per-depth
/// schedule `min_width * floor_ratio^depth`, so a box that cannot chart at the
/// base floor but is close to closing (the tightened Krawczyk contraction just
/// above one) is allowed to subdivide below it, up to `max_depth`. The schedule
/// is canonical and recorded; a box that bottoms out at the deepest floor
/// refuses typed. `max_depth == 0` is the landed single-floor behaviour.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Coverage4Config {
    /// MIN_BOX: the base largest-axis width at or below which an unresolved box
    /// is terminal.
    pub min_width: f64,
    /// The maximum number of terminal boxes the engine will produce.
    pub max_nodes: usize,
    /// The deepest graduated floor level (0 disables graduation).
    pub max_depth: u32,
    /// The per-level floor contraction factor in `(0, 1]`; `1.0` disables it.
    pub floor_ratio: f64,
}

impl Coverage4Config {
    /// Builds a 4-D coverage configuration with the given MIN_BOX floor and the
    /// default node budget, with graduation disabled (the landed behaviour).
    pub fn new(min_width: f64) -> Self {
        Coverage4Config {
            min_width,
            max_nodes: DEFAULT_COVERAGE4_MAX_NODES,
            max_depth: 0,
            floor_ratio: 1.0,
        }
    }

    /// Builds a 4-D coverage configuration with an explicit node budget and
    /// graduation disabled.
    pub fn with_budget(min_width: f64, max_nodes: usize) -> Self {
        Coverage4Config {
            min_width,
            max_nodes,
            max_depth: 0,
            floor_ratio: 1.0,
        }
    }

    /// Builds a graduated 4-D coverage configuration: the terminal floor
    /// contracts by `floor_ratio` per subdivision level up to `max_depth`, so a
    /// near-closing box subdivides below the base floor only as far as the
    /// schedule allows (LP-ADM-2M pre-made judgement 2).
    pub fn graduated(min_width: f64) -> Self {
        Coverage4Config {
            min_width,
            max_nodes: DEFAULT_COVERAGE4_MAX_NODES,
            max_depth: DEFAULT_GRADUATION_DEPTH,
            floor_ratio: DEFAULT_GRADUATION_RATIO,
        }
    }

    /// The terminal largest-axis floor at subdivision depth `depth`.
    pub fn floor_at(&self, depth: u32) -> f64 {
        let level = depth.min(self.max_depth);
        self.min_width * self.floor_ratio.powi(level as i32)
    }
}

/// The default node budget of the 4-D coverage engine.
pub const DEFAULT_COVERAGE4_MAX_NODES: usize = 65_536;

/// The default deepest graduated floor level (LP-ADM-2M): six halvings of the
/// base floor, i.e. a deepest floor of `min_width / 64`.
pub const DEFAULT_GRADUATION_DEPTH: u32 = 6;

/// The default per-level floor contraction factor (LP-ADM-2M).
pub const DEFAULT_GRADUATION_RATIO: f64 = 0.5;

/// The Krawczyk contraction ratio at or below which a terminal box is "close to
/// closing" and is allowed to graduate below the base floor (LP-ADM-2M
/// pre-made judgement 2). A ratio at or below one is already a certificate; the
/// margin above one bounds the wasted subdivision on boxes that are not near
/// the contact curve.
pub const GRADUATION_NEAR_MISS_RATIO: f64 = 8.0;

/// A certified junction: a rank-deficient box isolated to MIN_BOX. The 4-D
/// mirror of the landed `coverage::JunctionBox`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JunctionBox4 {
    /// The deterministic box identifier.
    pub id: BoxId,
    /// The MIN_BOX parameter box the singular point is isolated to.
    pub domain: ContactBox4,
    /// Whether the junction is certified isolated (the unique rank-deficient
    /// terminal box).
    pub isolated: bool,
}

/// The terminal state of one 4-D coverage box.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LeafClass4 {
    /// The box is certified free of the contact curve: a C0 exclusion.
    Excluded,
    /// The box certified a unique 4-D contact branch through it: a C1 chart.
    Chart(ChartCertificate4),
    /// The box is a certified isolated junction.
    Junction(JunctionBox4),
    /// The box reached MIN_BOX without a chart, an exclusion, or an isolated
    /// junction: the honest `ProjectionIncomplete`.
    Refused,
}

/// One terminal leaf of the 4-D projection coverage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoverageBox4 {
    /// The deterministic box identifier.
    pub id: BoxId,
    /// The parameter 4-box `X`.
    pub domain: ContactBox4,
    /// The terminal class.
    pub class: LeafClass4,
}

impl CoverageBox4 {
    /// Whether the box is a certified C1 chart.
    pub fn is_chart(&self) -> bool {
        matches!(self.class, LeafClass4::Chart(_))
    }

    /// Whether the box is a certified C0 exclusion.
    pub fn is_excluded(&self) -> bool {
        matches!(self.class, LeafClass4::Excluded)
    }

    /// Whether the box is a certified isolated junction.
    pub fn is_junction(&self) -> bool {
        matches!(self.class, LeafClass4::Junction(_))
    }

    /// Whether the box is a `ProjectionIncomplete` refusal.
    pub fn is_refused(&self) -> bool {
        matches!(self.class, LeafClass4::Refused)
    }

    /// The 4-D chart certificate of a chart box, if it is one.
    pub fn certificate(&self) -> Option<&ChartCertificate4> {
        match &self.class {
            LeafClass4::Chart(certificate) => Some(certificate),
            _ => None,
        }
    }
}

/// The typed 4-D projection refusal. The slug and shape mirror the landed R^3
/// `ProjectionRefusal`; only the box dimension differs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Projection4Refusal {
    /// At least one MIN_BOX box could neither be charted, excluded, nor typed
    /// as an isolated junction. The offending boxes are carried; never a silent
    /// drop.
    ProjectionIncomplete {
        /// The MIN_BOX boxes that could not be certified either way.
        boxes: Vec<CoverageBox4>,
    },
}

impl Projection4Refusal {
    /// The stable machine slug of this refusal.
    pub fn code(&self) -> &'static str {
        "projection_incomplete"
    }
}

/// The 4-D projection coverage of the pair's common parameter box.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectionCoverage4 {
    /// The certified contact-curve component seed the coverage is built from.
    pub seed: [f64; 4],
    /// The root parameter 4-box that was covered.
    pub root: ContactBox4,
    /// The MIN_BOX floor the coverage was built with.
    pub min_width: f64,
    /// The terminal leaves, ascending by box id.
    pub leaves: Vec<CoverageBox4>,
    /// The charts admitted as neighbours of an already-charted box (the
    /// continuation-first coverage count).
    pub continuation_admissions: usize,
    /// The charts certified with no charted neighbour (the fallback count).
    pub rediscoveries: usize,
    /// Whether the node budget stopped the engine with boxes still pending.
    pub budget_exhausted: bool,
    /// The deepest subdivision level reached (LP-ADM-2M; measurement only).
    pub max_depth: u32,
    /// The subdivision events below the base floor admitted by the graduated
    /// near-miss gate (LP-ADM-2M; measurement only).
    pub graduated: usize,
    /// The boxes refused after at least one graduation (LP-ADM-2M; measurement
    /// only). These are the boxes that bottomed out at a graduated floor.
    pub graduated_refusals: usize,
}

impl ProjectionCoverage4 {
    /// The C1 chart leaves.
    pub fn charts(&self) -> impl Iterator<Item = &CoverageBox4> {
        self.leaves.iter().filter(|b| b.is_chart())
    }

    /// The C0 exclusion leaves.
    pub fn excluded(&self) -> impl Iterator<Item = &CoverageBox4> {
        self.leaves.iter().filter(|b| b.is_excluded())
    }

    /// The isolated junction leaves.
    pub fn junctions(&self) -> impl Iterator<Item = &CoverageBox4> {
        self.leaves.iter().filter(|b| b.is_junction())
    }

    /// The `ProjectionIncomplete` refusal leaves.
    pub fn refusals(&self) -> impl Iterator<Item = &CoverageBox4> {
        self.leaves.iter().filter(|b| b.is_refused())
    }

    /// The leaf-class histogram (the landed `CoverageCounts` vocabulary).
    pub fn counts(&self) -> CoverageCounts {
        let mut counts = CoverageCounts {
            excluded: 0,
            chart: 0,
            junction: 0,
            refused: 0,
            terminal: self.leaves.len(),
        };
        for leaf in &self.leaves {
            match leaf.class {
                LeafClass4::Excluded => counts.excluded += 1,
                LeafClass4::Chart(_) => counts.chart += 1,
                LeafClass4::Junction(_) => counts.junction += 1,
                LeafClass4::Refused => counts.refused += 1,
            }
        }
        counts
    }

    /// Whether the coverage is total: every leaf is excluded, charted, or a
    /// certified isolated junction, with no `ProjectionIncomplete` event.
    pub fn is_total(&self) -> bool {
        self.leaves.iter().all(|b| !b.is_refused())
    }

    /// The typed refusal of this coverage, or `None` when it is total.
    pub fn refusal(&self) -> Option<Projection4Refusal> {
        let boxes: Vec<CoverageBox4> = self.refusals().cloned().collect();
        if boxes.is_empty() {
            None
        } else {
            Some(Projection4Refusal::ProjectionIncomplete { boxes })
        }
    }
}

/// Builds the raw 4-D projection coverage of `root` (refused boxes included).
///
/// This is the trichotomy classifier: every terminal box is an exclusion, a
/// certified chart, an isolated junction, or the honest refusal. No box is
/// dropped. The pending queue is ordered by descending largest-axis width, ties
/// by descending serial (continuation-first: siblings are tested consecutively).
pub fn projection_coverage4(
    system: &impl ContactSystem4,
    seed: [f64; 4],
    root: ContactBox4,
    config: Coverage4Config,
) -> ProjectionCoverage4 {
    let mut next_id: BoxId = 1;
    let mut next_serial: u64 = 1;
    let mut pending: BinaryHeap<WorkBox4> = BinaryHeap::new();
    pending.push(WorkBox4 {
        id: 0,
        serial: 0,
        depth: 0,
        domain: root,
    });

    let mut leaves: Vec<CoverageBox4> = Vec::new();
    let mut charted: Vec<ContactBox4> = Vec::new();
    let mut junction_candidates: Vec<usize> = Vec::new();
    let mut continuation_admissions = 0usize;
    let mut rediscoveries = 0usize;
    let mut budget_exhausted = false;
    let mut max_depth = 0u32;
    let mut graduated = 0usize;
    let mut graduated_refusals = 0usize;

    while let Some(work) = pending.pop() {
        if leaves.len() >= config.max_nodes {
            budget_exhausted = true;
            break;
        }
        let domain = work.domain;
        max_depth = max_depth.max(work.depth);
        if !valid_box4(&domain) {
            leaves.push(CoverageBox4 {
                id: work.id,
                domain,
                class: LeafClass4::Refused,
            });
            continue;
        }
        // C0 exclusion first (the cheap residual test).
        if exclude4(system, &domain) {
            leaves.push(CoverageBox4 {
                id: work.id,
                domain,
                class: LeafClass4::Excluded,
            });
            continue;
        }
        // C1 inclusion: a Krawczyk containment certifies a unique branch.
        if let Ok(certificate) = certify_chart4(system, box_center4(&domain), domain) {
            if charted.iter().any(|c| face_adjacent4(c, &domain)) {
                continuation_admissions += 1;
            } else {
                rediscoveries += 1;
            }
            charted.push(domain);
            leaves.push(CoverageBox4 {
                id: work.id,
                domain,
                class: LeafClass4::Chart(certificate),
            });
            continue;
        }
        // The terminal floor at this subdivision depth: the base MIN_BOX,
        // contracted by the canonical graduated schedule. A box at or below the
        // floor is terminal unless the tightened Krawczyk is close to closing
        // and the schedule still has a level left to spend (LP-ADM-2M
        // pre-made judgement 2).
        let at_floor = max_width4(&domain) <= config.floor_at(work.depth);
        let can_graduate = at_floor
            && work.depth < config.max_depth
            && splittable4(&domain)
            && krawczyk_near_miss4(system, &domain);
        if (at_floor && !can_graduate) || !splittable4(&domain) {
            if work.depth > 0 {
                graduated_refusals += 1;
            }
            if minor_uncertified4(system, &domain) {
                junction_candidates.push(leaves.len());
            }
            leaves.push(CoverageBox4 {
                id: work.id,
                domain,
                class: LeafClass4::Refused,
            });
            continue;
        }
        if can_graduate {
            graduated += 1;
        }
        // Bisect the longest axis (ties to the lowest coordinate index).
        let axis = longest_axis4(&domain);
        let lo = domain[axis][0];
        let hi = domain[axis][1];
        let mid = lo + (hi - lo) * 0.5;
        let mut lower = domain;
        lower[axis][1] = mid;
        let mut upper = domain;
        upper[axis][0] = mid;
        pending.push(WorkBox4 {
            id: next_id,
            serial: next_serial,
            depth: work.depth + 1,
            domain: lower,
        });
        next_id += 1;
        next_serial += 1;
        pending.push(WorkBox4 {
            id: next_id,
            serial: next_serial,
            depth: work.depth + 1,
            domain: upper,
        });
        next_id += 1;
        next_serial += 1;
    }

    // The junction is certified only when it is the unique rank-deficient
    // terminal box, so every other leaf is certified regular.
    if junction_candidates.len() == 1 {
        let index = junction_candidates[0];
        let box_ = &leaves[index];
        leaves[index].class = LeafClass4::Junction(JunctionBox4 {
            id: box_.id,
            domain: box_.domain,
            isolated: true,
        });
    }

    leaves.sort_by_key(|b| b.id);
    ProjectionCoverage4 {
        seed,
        root,
        min_width: config.min_width,
        leaves,
        continuation_admissions,
        rediscoveries,
        budget_exhausted,
        max_depth,
        graduated,
        graduated_refusals,
    }
}

/// Whether the tightened Krawczyk of a terminal box is close enough to
/// containment to be worth a graduated subdivision below the base floor
/// (LP-ADM-2M pre-made judgement 2). A box whose contraction ratio is `None`
/// (no certified minor or singular preconditioner) is not a near miss: it
/// refuses at the floor rather than spending the budget.
fn krawczyk_near_miss4(system: &impl ContactSystem4, domain: &ContactBox4) -> bool {
    match krawczyk_ratio4(system, domain) {
        Some(ratio) => ratio.is_finite() && ratio <= GRADUATION_NEAR_MISS_RATIO,
        None => false,
    }
}

/// Builds the 4-D projection coverage and returns the typed
/// `ProjectionIncomplete` when any MIN_BOX box neither charts, excludes, nor
/// isolates as a junction.
pub fn cover_projection4(
    system: &impl ContactSystem4,
    seed: [f64; 4],
    root: ContactBox4,
    config: Coverage4Config,
) -> Result<ProjectionCoverage4, Projection4Refusal> {
    let coverage = projection_coverage4(system, seed, root, config);
    match coverage.refusal() {
        Some(refusal) => Err(refusal),
        None => Ok(coverage),
    }
}

/// Whether any candidate 3x3 minor's interval determinant contains zero: the
/// rank-uncertified box the T5 junction classification isolates. A box whose
/// intervals are too coarse to certify any minor regular is a junction
/// candidate, never silently regular.
fn minor_uncertified4(system: &impl ContactSystem4, domain: &ContactBox4) -> bool {
    crate::atlas::chart4::select_marching(system, domain).is_none()
}

// ---------------------------------------------------------------------------
// Deterministic subdivision bookkeeping.
// ---------------------------------------------------------------------------

/// A pending subdivision box. Ordering: descending largest-axis width, then
/// DESCENDING serial (so the most recently pushed sibling is tested first — the
/// continuation-first convention), then ascending box id.
#[derive(Debug, Clone)]
struct WorkBox4 {
    id: BoxId,
    serial: u64,
    /// The subdivision depth from the root (the graduated-floor schedule key).
    depth: u32,
    domain: ContactBox4,
}

impl PartialEq for WorkBox4 {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for WorkBox4 {}

impl PartialOrd for WorkBox4 {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for WorkBox4 {
    fn cmp(&self, other: &Self) -> Ordering {
        max_width4(&self.domain)
            .total_cmp(&max_width4(&other.domain))
            .then_with(|| self.serial.cmp(&other.serial))
            .then_with(|| other.id.cmp(&self.id))
    }
}

/// The largest per-axis width of a 4-box.
fn max_width4(domain: &ContactBox4) -> f64 {
    let mut width = 0.0_f64;
    for axis in domain {
        width = width.max(axis[1] - axis[0]);
    }
    width
}

/// The index of the box's longest axis (ties resolve to the lowest index).
fn longest_axis4(domain: &ContactBox4) -> usize {
    let mut axis = 0usize;
    let mut best = f64::NEG_INFINITY;
    for (index, interval) in domain.iter().enumerate() {
        let width = interval[1] - interval[0];
        if width > best {
            best = width;
            axis = index;
        }
    }
    axis
}

/// The midpoint of a 4-box, as a convex combination (overflow-safe).
fn box_center4(domain: &ContactBox4) -> [f64; 4] {
    [
        0.5 * domain[0][0] + 0.5 * domain[0][1],
        0.5 * domain[1][0] + 0.5 * domain[1][1],
        0.5 * domain[2][0] + 0.5 * domain[2][1],
        0.5 * domain[3][0] + 0.5 * domain[3][1],
    ]
}

/// Whether the longest axis can be bisected strictly between its endpoints.
fn splittable4(domain: &ContactBox4) -> bool {
    let axis = longest_axis4(domain);
    let lo = domain[axis][0];
    let hi = domain[axis][1];
    let mid = lo + (hi - lo) * 0.5;
    lo < mid && mid < hi
}

/// Whether two 4-boxes share a full face: exactly one axis is exactly adjacent
/// and every other axis is identical.
pub fn face_adjacent4(a: &ContactBox4, b: &ContactBox4) -> bool {
    let mut adjacent_axes = 0usize;
    for axis in 0..4 {
        if a[axis] == b[axis] {
            continue;
        }
        if a[axis][1] == b[axis][0] || a[axis][0] == b[axis][1] {
            adjacent_axes += 1;
        } else {
            return false;
        }
    }
    adjacent_axes == 1
}

/// The typed refusal of a chart4 certificate, for callers that want the slug.
pub fn chart4_refusal_code(_refusal: Chart4Refusal) -> &'static str {
    "no_chart_certificate"
}

// ---------------------------------------------------------------------------
// LP-ADM-2L — the direct `R^4 -> R^3` pair contact system and its chart4
// marching. This block lives in the new 4-D leaf (not in the landed
// `pair_system` / `trace_march` leaves) so the established `#[path]` spine
// harnesses that compile those landed files stay unmodified.
// ---------------------------------------------------------------------------

/// The pair contact system `G(u,v,s,t) = P_p(u,v) - P_q(s,t) : R^4 -> R^3`,
/// certified directly (no scalar elimination).
pub struct PairSystem4<'a, P: SurfacePatch, Q: SurfacePatch> {
    /// The source operand patch.
    pub p: &'a P,
    /// The other operand patch.
    pub q: &'a Q,
}

impl<P: SurfacePatch, Q: SurfacePatch> ContactSystem4 for PairSystem4<'_, P, Q> {
    fn residual(&self, point: [f64; 4]) -> [f64; 3] {
        let a = self.p.point(point[0], point[1]);
        let b = self.q.point(point[2], point[3]);
        [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
    }

    fn residual_interval(&self, domain: &ContactBox4) -> [Interval; 3] {
        let a = self.p.range(domain[0], domain[1]);
        let b = self.q.range(domain[2], domain[3]);
        [iv_sub(a[0], b[0]), iv_sub(a[1], b[1]), iv_sub(a[2], b[2])]
    }

    fn jacobian(&self, domain: &ContactBox4) -> ContactJacobian4 {
        let du = self.p.derivative_u(domain[0], domain[1]);
        let dv = self.p.derivative_v(domain[0], domain[1]);
        let ds = self.q.derivative_u(domain[2], domain[3]);
        let dt = self.q.derivative_v(domain[2], domain[3]);
        let mut jacobian = [[degenerate(0.0); 4]; 3];
        for r in 0..3 {
            jacobian[r][0] = du[r];
            jacobian[r][1] = dv[r];
            jacobian[r][2] = iv_neg(ds[r]);
            jacobian[r][3] = iv_neg(dt[r]);
        }
        jacobian
    }

    /// The subdivision-tightened Jacobian (LP-ADM-2M): each patch's parameter
    /// box is split canonically to `depth` levels and the derivative enclosure
    /// is the union over the leaves. The pair factors over its patches, so this
    /// is strictly tighter than the generic 4-box default at the same depth.
    fn jacobian_tightened(&self, domain: &ContactBox4, depth: u32) -> ContactJacobian4 {
        let du = tighten_patch_derivative(self.p, domain[0], domain[1], depth, DerivativeAxis::U);
        let dv = tighten_patch_derivative(self.p, domain[0], domain[1], depth, DerivativeAxis::V);
        let ds = tighten_patch_derivative(self.q, domain[2], domain[3], depth, DerivativeAxis::U);
        let dt = tighten_patch_derivative(self.q, domain[2], domain[3], depth, DerivativeAxis::V);
        let mut jacobian = [[degenerate(0.0); 4]; 3];
        for r in 0..3 {
            jacobian[r][0] = du[r];
            jacobian[r][1] = dv[r];
            jacobian[r][2] = iv_neg(ds[r]);
            jacobian[r][3] = iv_neg(dt[r]);
        }
        jacobian
    }

    /// The LP-ADM-2K subdivision-tightened front-end exclusion: the pair
    /// residual `0 notin G_r` on the tightened patch ranges. Only boxes that
    /// survive this cheap test reach the 4-D chart test.
    fn exclude(&self, domain: &ContactBox4) -> bool {
        let p = self
            .p
            .range_tightened(domain[0], domain[1], SEED_PRUNE_SUBDIVISION_DEPTH);
        let q = self
            .q
            .range_tightened(domain[2], domain[3], SEED_PRUNE_SUBDIVISION_DEPTH);
        (0..3).any(|r| !iv_contains_zero(iv_sub(p[r], q[r])))
    }
}

/// The patch derivative channel tightened by [`PairSystem4::jacobian_tightened`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DerivativeAxis {
    /// `dP/du`.
    U,
    /// `dP/dv`.
    V,
}

/// The subdivision-tightened derivative enclosure of one patch over `u x v`
/// (LP-ADM-2M pre-made judgement 1): `depth` canonical widest-axis subdivision
/// levels, the union of the landed interval derivative at the `2^depth` leaves.
///
/// The union is a sound enclosure (inclusion-isotone interval extension) that
/// contracts with the leaf diameter, which is the derivative-level tightening
/// the chart certificate needs. Depth zero is the landed single evaluation.
fn tighten_patch_derivative<P: SurfacePatch>(
    patch: &P,
    u: Interval,
    v: Interval,
    depth: u32,
    axis: DerivativeAxis,
) -> [Interval; 3] {
    if depth == 0 {
        return match axis {
            DerivativeAxis::U => patch.derivative_u(u, v),
            DerivativeAxis::V => patch.derivative_v(u, v),
        };
    }
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut stack: Vec<(Interval, Interval, u32)> = vec![(u, v, depth)];
    while let Some((cu, cv, level)) = stack.pop() {
        if level == 0 {
            let leaf = match axis {
                DerivativeAxis::U => patch.derivative_u(cu, cv),
                DerivativeAxis::V => patch.derivative_v(cu, cv),
            };
            for k in 0..3 {
                lo[k] = lo[k].min(leaf[k][0]);
                hi[k] = hi[k].max(leaf[k][1]);
            }
            continue;
        }
        let (u0, u1, v0, v1) = split_widest_interval4(cu, cv);
        stack.push((u0, v0, level - 1));
        stack.push((u1, v1, level - 1));
    }
    [[lo[0], hi[0]], [lo[1], hi[1]], [lo[2], hi[2]]]
}

/// Splits the wider of two parameter intervals at its midpoint (ties to `u`),
/// the canonical widest-axis rule of the tightened derivative enclosure.
fn split_widest_interval4(u: Interval, v: Interval) -> (Interval, Interval, Interval, Interval) {
    if (u[1] - u[0]) >= (v[1] - v[0]) {
        let mid = 0.5 * (u[0] + u[1]);
        ([u[0], mid], [mid, u[1]], v, v)
    } else {
        let mid = 0.5 * (v[0] + v[1]);
        (u, u, [v[0], mid], [mid, v[1]])
    }
}

/// The four-parameter box of a pair box: `(u, v, s, t)`.
pub fn pair_box4(box_: &PairBox) -> ContactBox4 {
    [box_.p[0], box_.p[1], box_.q[0], box_.q[1]]
}

/// The carrier-cell narrowing root: the hull of the landed broad-phase leaf
/// boxes (the front-end survivor region only surviving boxes reach the 4-D chart
/// test). Empty leaves fall back to the unit box.
pub fn contact_root4(leaves: &[PairBox]) -> ContactBox4 {
    if leaves.is_empty() {
        return pair_box4(&PairBox::unit());
    }
    let mut root = [[f64::INFINITY, f64::NEG_INFINITY]; 4];
    for leaf in leaves {
        let box4 = pair_box4(leaf);
        for axis in 0..4 {
            root[axis][0] = root[axis][0].min(box4[axis][0]);
            root[axis][1] = root[axis][1].max(box4[axis][1]);
        }
    }
    root
}

/// The center of a 4-box.
fn center4(domain: &ContactBox4) -> [f64; 4] {
    [
        0.5 * domain[0][0] + 0.5 * domain[0][1],
        0.5 * domain[1][0] + 0.5 * domain[1][1],
        0.5 * domain[2][0] + 0.5 * domain[2][1],
        0.5 * domain[3][0] + 0.5 * domain[3][1],
    ]
}

/// The per-pair 4-D chart census: the leaf-class histogram plus the
/// continuation-first coverage evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Chart4Census {
    /// Certified C1 4-D chart leaves.
    pub charted: usize,
    /// Certified C0 exclusion leaves.
    pub excluded: usize,
    /// Isolated junction leaves.
    pub junction: usize,
    /// `ProjectionIncomplete` refusal leaves.
    pub refused: usize,
    /// Total terminal leaves.
    pub terminal: usize,
    /// Charts admitted as neighbours of an already-charted box.
    pub continuation_admissions: usize,
    /// Charts certified with no charted neighbour (the fallback count).
    pub rediscoveries: usize,
    /// Whether the coverage node budget was exhausted.
    pub budget_exhausted: bool,
    /// The deepest subdivision level reached (LP-ADM-2M).
    pub max_depth: u32,
    /// The subdivision events below the base floor admitted by the graduated
    /// near-miss gate (LP-ADM-2M).
    pub graduated: usize,
    /// The boxes refused after at least one graduation (LP-ADM-2M).
    pub graduated_refusals: usize,
}

impl Chart4Census {
    /// Reads the census from a built 4-D projection coverage.
    pub fn of(coverage: &ProjectionCoverage4) -> Self {
        let counts = coverage.counts();
        Chart4Census {
            charted: counts.chart,
            excluded: counts.excluded,
            junction: counts.junction,
            refused: counts.refused,
            terminal: counts.terminal,
            continuation_admissions: coverage.continuation_admissions,
            rediscoveries: coverage.rediscoveries,
            budget_exhausted: coverage.budget_exhausted,
            max_depth: coverage.max_depth,
            graduated: coverage.graduated,
            graduated_refusals: coverage.graduated_refusals,
        }
    }
}

/// One candidate pair's certified 4-D chart projection: the certified seed, the
/// landed 2H/2I `PairSsi` (consumed unchanged), the landed march census, and the
/// 4-D chart census.
#[derive(Debug, Clone, PartialEq)]
pub struct Chart4Projection {
    /// The certified seed `(u, v, s, t)`.
    pub seed: [f64; 4],
    /// The landed per-pair SSI assembled from the marched 4-D charts.
    pub pair: PairSsi,
    /// The landed march census.
    pub census: MarchCensus,
    /// The 4-D chart coverage census.
    pub chart_census: Chart4Census,
    /// The per-pair 4-D chart wall time in microseconds (measurement only).
    pub chart4_micros: u64,
}

/// Why the 4-D chart projection refused.
#[derive(Debug, Clone, PartialEq)]
pub enum PairRefusal4 {
    /// The 4-D projection coverage was not total (typed, boxes carried).
    Projection(Projection4Refusal),
    /// The landed 2H/2I march or stitch refused (typed, unchanged).
    March(MarchRefusal),
}

impl PairRefusal4 {
    /// The stable machine slug of the refusal.
    pub fn code(&self) -> &'static str {
        match self {
            PairRefusal4::Projection(_) => "projection_incomplete",
            PairRefusal4::March(refusal) => refusal.code(),
        }
    }
}

/// A typed 4-D chart refusal together with the coverage census that produced it,
/// so a fully-refused pair still reports its leaf classes and wall honestly.
#[derive(Debug, Clone, PartialEq)]
pub struct Chart4Failure {
    /// The typed refusal.
    pub refusal: PairRefusal4,
    /// The 4-D chart coverage census that produced it.
    pub chart_census: Chart4Census,
    /// The per-pair 4-D chart wall time in microseconds (measurement only).
    pub chart4_micros: u64,
}

/// Runs the direct `R^4 -> R^3` chart4 path over one candidate patch pair: the
/// carrier-cell-narrowed root is covered by the continuation-first 4-D chart
/// engine, the certified charts are marched and projected onto the source
/// `(u, v)` plane, and the landed stitcher assembles the components. No scalar
/// elimination and no separate seed isolation run.
pub fn project_candidate_pair4<P: SurfacePatch, Q: SurfacePatch>(
    p: &P,
    q: &Q,
    _pair_id: u64,
    leaves: &[PairBox],
    config: MarchConfig,
    seams: &SeamTable,
) -> Result<Chart4Projection, Chart4Failure> {
    let started = Instant::now();
    let system = PairSystem4 { p, q };
    let root = contact_root4(leaves);
    let seed = center4(&root);
    let coverage = projection_coverage4(
        &system,
        seed,
        root,
        Coverage4Config::graduated(config.coverage.min_width),
    );
    let chart_census = Chart4Census::of(&coverage);
    if let Some(refusal) = coverage.refusal() {
        return Err(Chart4Failure {
            refusal: PairRefusal4::Projection(refusal),
            chart_census,
            chart4_micros: started.elapsed().as_micros() as u64,
        });
    }
    let pair = match project_coverage4(&system, coverage, root, root, config, seams) {
        Ok(pair) => pair,
        Err(refusal) => {
            return Err(Chart4Failure {
                refusal: PairRefusal4::March(refusal),
                chart_census,
                chart4_micros: started.elapsed().as_micros() as u64,
            });
        }
    };
    let graph = match stitch_pairs(std::slice::from_ref(&pair)) {
        Ok(graph) => graph,
        Err(refusal) => {
            return Err(Chart4Failure {
                refusal: PairRefusal4::March(refusal),
                chart_census,
                chart4_micros: started.elapsed().as_micros() as u64,
            });
        }
    };
    let stitched = graph.census();
    let chart4_micros = started.elapsed().as_micros() as u64;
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
        march_micros: 0,
    };
    Ok(Chart4Projection {
        seed,
        pair,
        census,
        chart_census,
        chart4_micros,
    })
}

// ---------------------------------------------------------------------------
// The 4-D chart marching.
// ---------------------------------------------------------------------------

/// Marches the certified C1 4-D charts of a total projection coverage into
/// [`ProjectedTrace`] polylines projected onto the source `(u, v)` plane.
pub fn march_projection4(
    system: &impl ContactSystem4,
    seed: [f64; 4],
    root: ContactBox4,
    config: MarchConfig,
    seams: &SeamTable,
) -> Result<TraceProjection, MarchRefusal> {
    march_projection4_with_boundary(system, seed, root, root, config, seams)
}

/// Marches the certified C1 4-D charts with the endpoint seam provenance
/// resolved against an enclosing `provenance_root`.
pub fn march_projection4_with_boundary(
    system: &impl ContactSystem4,
    seed: [f64; 4],
    root: ContactBox4,
    provenance_root: ContactBox4,
    config: MarchConfig,
    seams: &SeamTable,
) -> Result<TraceProjection, MarchRefusal> {
    if config.march_steps == 0 {
        return Err(MarchRefusal::MalformedChart);
    }
    let coverage = projection_coverage4(
        system,
        seed,
        root,
        Coverage4Config::graduated(config.coverage.min_width),
    );
    march_coverage4(system, coverage, provenance_root, config, seams)
}

/// Marches a pre-built 4-D projection coverage (a caller that already holds the
/// coverage does not recompute it).
pub fn march_coverage4(
    system: &impl ContactSystem4,
    coverage: ProjectionCoverage4,
    provenance_root: ContactBox4,
    config: MarchConfig,
    seams: &SeamTable,
) -> Result<TraceProjection, MarchRefusal> {
    let root = coverage.root;
    let charts: Vec<&CoverageBox4> = coverage.charts().collect();
    if charts.is_empty() {
        return Err(MarchRefusal::NoChart);
    }

    let marching = charts[0]
        .certificate()
        .ok_or(MarchRefusal::MalformedChart)?
        .marching;
    for chart in &charts {
        let certificate = chart.certificate().ok_or(MarchRefusal::MalformedChart)?;
        if certificate.marching != marching {
            return Err(MarchRefusal::MixedMarching);
        }
        let interval = certificate.domain[marching];
        if !interval[0].is_finite() || !interval[1].is_finite() || interval[0] > interval[1] {
            return Err(MarchRefusal::MalformedChart);
        }
    }

    let count = charts.len();
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by(|&left, &right| compare_charts4(charts[left], charts[right], marching));
    let mut parent: Vec<usize> = (0..count).collect();
    for window in order.windows(2) {
        let (left, right) = (window[0], window[1]);
        let a = charts[left].certificate().expect("chart certificate");
        let b = charts[right].certificate().expect("chart certificate");
        if intervals_touch(a.domain[marching], b.domain[marching])
            && boxes_touch(projected_box4(a), projected_box4(b))
        {
            uf_union(&mut parent, left, right);
        }
    }

    let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); count];
    for index in 0..count {
        let root_index = uf_find(&mut parent, index);
        buckets[root_index].push(index);
    }

    let mut traces: Vec<MarchedTrace> = Vec::new();
    for bucket in buckets.into_iter().filter(|bucket| !bucket.is_empty()) {
        traces.push(build_trace4(
            system,
            &bucket,
            &charts,
            provenance_root,
            marching,
            config.march_steps,
            seams,
        )?);
    }
    if traces.is_empty() {
        return Err(MarchRefusal::NoChart);
    }
    if traces
        .iter()
        .all(|marched| all_points_close(&marched.trace.vertices))
    {
        return Err(MarchRefusal::DegenerateProjection);
    }

    let projection = ChartProjection {
        lo: [root[PROJECTION_AXES[0]][0], root[PROJECTION_AXES[1]][0]],
        hi: [root[PROJECTION_AXES[0]][1], root[PROJECTION_AXES[1]][1]],
        traces: traces.iter().map(|marched| marched.trace.clone()).collect(),
    };
    Ok(TraceProjection {
        projection,
        traces,
        counts: coverage.counts(),
    })
}

/// Projects one leaf box of a candidate patch pair through the 4-D charts.
pub fn project_leaf4(
    system: &impl ContactSystem4,
    seed: [f64; 4],
    leaf_root: ContactBox4,
    pair_root: ContactBox4,
    config: MarchConfig,
    seams: &SeamTable,
) -> Result<PairSsi, MarchRefusal> {
    let projection =
        march_projection4_with_boundary(system, seed, leaf_root, pair_root, config, seams)?;
    let boundary = patch_boundary4(leaf_root);
    assemble_pair(projection, boundary)
}

/// Projects a pre-built 4-D projection coverage into the landed [`PairSsi`].
pub fn project_coverage4(
    system: &impl ContactSystem4,
    coverage: ProjectionCoverage4,
    leaf_root: ContactBox4,
    pair_root: ContactBox4,
    config: MarchConfig,
    seams: &SeamTable,
) -> Result<PairSsi, MarchRefusal> {
    let projection = march_coverage4(system, coverage, pair_root, config, seams)?;
    let boundary = patch_boundary4(leaf_root);
    assemble_pair(projection, boundary)
}

/// Projects one candidate patch pair through the 4-D charts.
pub fn project_pair4(
    system: &impl ContactSystem4,
    seed: [f64; 4],
    root: ContactBox4,
    config: MarchConfig,
    seams: &SeamTable,
) -> Result<PairSsi, MarchRefusal> {
    let projection = march_projection4(system, seed, root, config, seams)?;
    let boundary = patch_boundary4(root);
    assemble_pair(projection, boundary)
}

/// Runs the 4-D projection and the stitcher over one candidate pair and records
/// the census.
pub fn march_census4(
    system: &impl ContactSystem4,
    seed: [f64; 4],
    root: ContactBox4,
    config: MarchConfig,
    seams: &SeamTable,
) -> Result<MarchCensus, MarchRefusal> {
    let started = Instant::now();
    let pair = project_pair4(system, seed, root, config, seams)?;
    let graph = stitch_pairs(std::slice::from_ref(&pair))?;
    let census = graph.census();
    Ok(MarchCensus {
        charted: pair.counts.chart,
        excluded: pair.counts.excluded,
        junction: pair.counts.junction,
        refused: pair.counts.refused,
        traces: pair.traces,
        fragments: census.fragments,
        components: census.components,
        closed_loops: census.closed_loops,
        fingerprint: census.fingerprint,
        march_micros: started.elapsed().as_micros() as u64,
    })
}

/// The source patch-boundary trace of a 4-D root: the closed rectangle of the
/// source operand's `(u, v)` projection rectangle.
pub fn patch_boundary4(root: ContactBox4) -> ProjectedTrace {
    let lo = [root[PROJECTION_AXES[0]][0], root[PROJECTION_AXES[1]][0]];
    let hi = [root[PROJECTION_AXES[0]][1], root[PROJECTION_AXES[1]][1]];
    ProjectedTrace::new(
        BOUNDARY_TRACE_ID,
        vec![
            [lo[0], lo[1]],
            [hi[0], lo[1]],
            [hi[0], hi[1]],
            [lo[0], hi[1]],
        ],
        true,
        0.0,
    )
}

/// The canonical 4-D chart order: ascending marching interval start, then
/// ascending interval end, then ascending box id.
fn compare_charts4(left: &CoverageBox4, right: &CoverageBox4, marching: usize) -> Ordering {
    let a = left.certificate().expect("chart certificate");
    let b = right.certificate().expect("chart certificate");
    a.domain[marching][0]
        .total_cmp(&b.domain[marching][0])
        .then_with(|| a.domain[marching][1].total_cmp(&b.domain[marching][1]))
        .then_with(|| left.id.cmp(&right.id))
}

/// Builds one marched trace from a connected chain of certified 4-D charts.
fn build_trace4(
    system: &impl ContactSystem4,
    members: &[usize],
    charts: &[&CoverageBox4],
    root: ContactBox4,
    marching: usize,
    steps: usize,
    seams: &SeamTable,
) -> Result<MarchedTrace, MarchRefusal> {
    let mut order = members.to_vec();
    order.sort_by(|&left, &right| compare_charts4(charts[left], charts[right], marching));

    let first = charts[order[0]]
        .certificate()
        .ok_or(MarchRefusal::MalformedChart)?;
    let last = charts[*order.last().expect("non-empty chain")]
        .certificate()
        .ok_or(MarchRefusal::MalformedChart)?;

    let mut vertices: Vec<Point2> = Vec::new();
    let mut half_width = 0.0_f64;
    for &index in &order {
        let chart = charts[index]
            .certificate()
            .ok_or(MarchRefusal::MalformedChart)?;
        let interval = chart.domain[marching];
        for step in 0..=steps {
            let fraction = step as f64 / steps as f64;
            let sample = interval[0] + (interval[1] - interval[0]) * fraction;
            let point = full_point4(chart, sample);
            let projected = [point[PROJECTION_AXES[0]], point[PROJECTION_AXES[1]]];
            if vertices.last() != Some(&projected) {
                vertices.push(projected);
            }
        }
        for axis in PROJECTION_AXES {
            if axis == marching {
                continue;
            }
            let krawczyk = chart.krawczyk_box[graph_position4(chart, axis)];
            let center = midpoint(krawczyk);
            half_width = half_width.max((center - krawczyk[0]).max(krawczyk[1] - center));
        }
    }
    if vertices.len() < 2 {
        return Err(MarchRefusal::DegenerateProjection);
    }
    let half_width = next_up(half_width);
    let closed = points_close(vertices[0], *vertices.last().expect("non-empty"));
    let start_sample = first.domain[marching][0];
    let end_sample = last.domain[marching][1];
    let mut start = endpoint4(system, first, start_sample, root, seams, true);
    let mut end = endpoint4(system, last, end_sample, root, seams, false);
    if closed {
        let curve = charts[order[0]].id;
        start = FragmentEndpoint::on_curve(start.enclosure, curve, [0.0, 1.0]);
        end = FragmentEndpoint::on_curve(end.enclosure, curve, [0.0, 1.0]);
    }
    let id = charts[order[0]].id;
    let trace = ProjectedTrace::new(id, vertices, closed, half_width);
    Ok(MarchedTrace {
        trace,
        start,
        end,
        marching,
        parameter: [start_sample, end_sample],
    })
}

/// The full 4-D nominal point of a chart sample.
fn full_point4(chart: &ChartCertificate4, sample: f64) -> [f64; 4] {
    let mut point = [0.0_f64; 4];
    for axis in 0..4 {
        point[axis] = if axis == chart.marching {
            sample
        } else {
            midpoint(chart.krawczyk_box[graph_position4(chart, axis)])
        };
    }
    point
}

/// The certified 2-D endpoint enclosure in the source plane for a 4-D chart.
fn endpoint_enclosure4(
    chart: &ChartCertificate4,
    sample: f64,
    tight: Option<[Interval; 3]>,
) -> Enclosure {
    let mut enclosure = [[0.0_f64; 2]; 2];
    for (slot, axis) in PROJECTION_AXES.iter().enumerate() {
        enclosure[slot] = if *axis == chart.marching {
            [sample, sample]
        } else {
            let position = graph_position4(chart, *axis);
            match tight {
                Some(box_) => box_[position],
                None => chart.krawczyk_box[position],
            }
        };
        enclosure[slot] = [next_down(enclosure[slot][0]), next_up(enclosure[slot][1])];
    }
    enclosure
}

/// A locally tightened Krawczyk enclosure of the 4-D graph at one marching
/// sample, used only when it keeps the chart's marching coordinate.
fn endpoint_krawczyk4(
    system: &impl ContactSystem4,
    chart: &ChartCertificate4,
    sample: f64,
) -> Option<[Interval; 3]> {
    let mut domain = chart.domain;
    domain[chart.marching] = [sample, sample];
    let seed = full_point4(chart, sample);
    match certify_chart4(system, seed, domain) {
        Ok(certificate) if certificate.marching == chart.marching => Some(certificate.krawczyk_box),
        _ => None,
    }
}

/// The certified endpoint provenance of a 4-D chart sample.
fn endpoint4(
    system: &impl ContactSystem4,
    chart: &ChartCertificate4,
    sample: f64,
    root: ContactBox4,
    seams: &SeamTable,
    start: bool,
) -> FragmentEndpoint {
    let tight = endpoint_krawczyk4(system, chart, sample);
    let enclosure = endpoint_enclosure4(chart, sample, tight);
    match endpoint_face4(chart, sample, root, start) {
        Some(face) => match seams.seam_id(face) {
            Some(seam) => FragmentEndpoint::on_seam(enclosure, seam),
            None => FragmentEndpoint::bare(enclosure),
        },
        None => FragmentEndpoint::bare(enclosure),
    }
}

/// The boundary face a 4-D chart endpoint touches, if any.
fn endpoint_face4(
    chart: &ChartCertificate4,
    sample: f64,
    root: ContactBox4,
    start: bool,
) -> Option<BoundaryFace> {
    let marching = chart.marching;
    let root_edge = if start {
        root[marching][0]
    } else {
        root[marching][1]
    };
    if sample == root_edge {
        return Some(BoundaryFace {
            axis: marching,
            side: u8::from(!start),
        });
    }
    for axis in PROJECTION_AXES {
        if axis == marching {
            continue;
        }
        let krawczyk = chart.krawczyk_box[graph_position4(chart, axis)];
        if start && krawczyk[0] <= root[axis][0] {
            return Some(BoundaryFace { axis, side: 0 });
        }
        if !start && krawczyk[1] >= root[axis][1] {
            return Some(BoundaryFace { axis, side: 1 });
        }
    }
    None
}

/// The graph-axis slot (`0..2`) of a non-marching axis of a 4-D chart.
fn graph_position4(chart: &ChartCertificate4, axis: usize) -> usize {
    if chart.graph_axes[0] == axis {
        0
    } else if chart.graph_axes[1] == axis {
        1
    } else {
        2
    }
}

/// The source-plane box a 4-D chart's certified geometry occupies.
fn projected_box4(chart: &ChartCertificate4) -> [Interval; 2] {
    let mut box_ = [[0.0_f64; 2]; 2];
    for (slot, axis) in PROJECTION_AXES.iter().enumerate() {
        box_[slot] = if *axis == chart.marching {
            chart.domain[*axis]
        } else {
            chart.krawczyk_box[graph_position4(chart, *axis)]
        };
    }
    box_
}

fn intervals_touch(a: Interval, b: Interval) -> bool {
    a[0] <= b[1] && b[0] <= a[1]
}

fn boxes_touch(a: [Interval; 2], b: [Interval; 2]) -> bool {
    (0..2).all(|axis| intervals_touch(a[axis], b[axis]))
}

fn points_close(a: Point2, b: Point2) -> bool {
    const POINT_TOL: f64 = 1.0e-9;
    (a[0] - b[0]).abs() <= POINT_TOL && (a[1] - b[1]).abs() <= POINT_TOL
}

fn all_points_close(vertices: &[Point2]) -> bool {
    let Some(first) = vertices.first() else {
        return true;
    };
    vertices.iter().all(|point| points_close(*point, *first))
}

fn midpoint(interval: Interval) -> f64 {
    0.5 * interval[0] + 0.5 * interval[1]
}

fn uf_find(parent: &mut [usize], mut node: usize) -> usize {
    let mut root = node;
    while parent[root] != root {
        root = parent[root];
    }
    while parent[node] != root {
        let next = parent[node];
        parent[node] = root;
        node = next;
    }
    root
}

fn uf_union(parent: &mut [usize], a: usize, b: usize) {
    let root_a = uf_find(parent, a);
    let root_b = uf_find(parent, b);
    if root_a == root_b {
        return;
    }
    if root_a < root_b {
        parent[root_b] = root_a;
    } else {
        parent[root_a] = root_b;
    }
}

// ---------------------------------------------------------------------------
// Outward-rounded interval helpers local to the 4-D pair system.
// ---------------------------------------------------------------------------

fn iv_sub(a: Interval, b: Interval) -> Interval {
    let lo = a[0] - b[1];
    let hi = a[1] - b[0];
    if !lo.is_finite() || !hi.is_finite() {
        return [f64::NEG_INFINITY, f64::INFINITY];
    }
    [next_down(lo), next_up(hi)]
}

fn iv_neg(a: Interval) -> Interval {
    [next_down(-a[1]), next_up(-a[0])]
}

fn iv_contains_zero(a: Interval) -> bool {
    a[0] <= 0.0 && a[1] >= 0.0
}

fn degenerate(x: f64) -> Interval {
    [x, x]
}
