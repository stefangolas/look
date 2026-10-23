//! CT-406-ISOLATED-EVENTS — P19/Theorem 19: the O(Δ log) certified event path
//! for isolated topology events.
//!
//! Build-spec Wave 4, final core packet. Normative theory:
//! `docs/CONTACT_ATLAS_SPEC.md` §15 (Theorem 19: "a total isolated-event
//! residual at most `tau_0` is obtained after `O(A_0 log_+(K A_0 / tau_0))`
//! processed cells") and §19 (T5: trace-junction handling); the theory gap is
//! `docs/THEORY_GAPS_ADMISSION_CONTACT.md`.
//!
//! # The obligation
//!
//! CT-402c hands over an isolated [`JunctionBox`] — the unique rank-deficient
//! terminal box of a pair's projection coverage. The covering fallback would
//! resolve that event by subdividing the box (and its neighbours) until the
//! flux uncertainty is small, which for a positive-dimensional cover is the
//! `1/tau` law of Theorem 21. This module replaces that generic subdivision
//! with a direct certified evaluation at the event box, so an isolated event
//! costs `O(Δ log)` instead of a cover refinement:
//!
//! 1. **The margin device proves the isolation.** The handed-over box must be
//!    rank-deficient (CT-400 [`RankMargin::RankUncertified`]) and, at every
//!    refinement, exactly one child must be an event cell — rank-deficient and
//!    not contact-free — while its sibling is certified regular or empty. That
//!    is the CT-402c uniqueness argument re-derived locally, and it localises
//!    the event to a single shrinking cell.
//! 2. **The Krawczyk device proves the local branch count.** The number of
//!    contact branches through the event is the number of certified roots of
//!    the contact system on the boundary of the event box, halved (every branch
//!    crosses the boundary exactly twice). The roots are certified by the same
//!    parametric Krawczyk operator CT-401a uses
//!    ([`crate::atlas::chart_inclusion`]), specialised to the square system on
//!    a box face. A transversal crossing of two branches certifies `k = 2`;
//!    `k >= 3` (a triple point) refuses [`EventRefusal::UncertifiedBranchCount`]
//!    — triple points remain the covering fallback's business in this program.
//! 3. **The flux contribution is the certified point-evaluation envelope.** The
//!    event contributes the outward-rounded interval of the residual flux
//!    density `g_p` over the localised event box, scaled by the face selector
//!    `s_R`. It is a BOUNDED envelope, never an exact value; its width is the
//!    event's budget entry, exactly like a trace-tube correction.
//!
//! The event's flux contribution is added to the resolved face sums at
//! integration; adjacency of the event to those faces is read from the landed
//! CT-404 arrangement and is NOT re-derived here.
//!
//! # Complexity (Theorem 19 on the fixture)
//!
//! Each refinement level performs a constant number of margin/residual
//! evaluations and descends into the single event child, so the level count is
//! `O(log_+ (K A_0 / tau_0))`: the local width law `w(cell) <= K h^2` gives the
//! stopping level and the constant event count `A_0` gives the per-level cell
//! count. [`Event::depth`] is the work counter the suite asserts against that
//! logarithmic bound.
//!
//! # Scope and registration
//!
//! The module is additive and inert: it changes no solver behavior and the
//! certified boolean funnel is untouched. The CT-000 spine
//! (`truck123d/src/atlas/mod.rs`) is frozen and does not declare this Wave-4
//! leaf; the packet's `write_allow` covers only the module and its suite, so no
//! module-registration edit is made (the CT-202 / CT-400 / CT-402c precedent).
//! The suite compiles this file directly with `#[path]`.

use serde::{Deserialize, Serialize};

use crate::atlas::chart_inclusion::{ContactBox, ContactSystem, Interval};
use crate::atlas::contract::{interval_width, next_down, next_up};
use crate::atlas::coverage::JunctionBox;
use crate::atlas::margin::{ContactJacobian as RankJacobian, RankMargin, certify_rank_margin};
use crate::atlas::refusal::AtlasRefusal;

/// The deterministic subdivision budget of one box face's root search.
const FACE_CELL_BUDGET: usize = 65536;

/// The tolerance below which two certified root centres name the same boundary
/// root.
const POINT_TOL: f64 = 1.0e-9;

/// The event-path configuration.
///
/// `envelope_target` is the Theorem 19 residual `tau_0`: the refinement stops
/// once the event's flux envelope is at most this wide. `min_width` is the
/// localisation floor (a refinement may not shrink the event box below it), and
/// `max_depth` is the finite resource limit that makes the path total.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EventConfig {
    /// The requested envelope width `tau_0 > 0`.
    pub envelope_target: f64,
    /// The localisation floor on the event box's largest axis.
    pub min_width: f64,
    /// The finite refinement-depth budget.
    pub max_depth: usize,
}

impl EventConfig {
    /// Builds an event configuration.
    pub fn new(envelope_target: f64, min_width: f64, max_depth: usize) -> Self {
        EventConfig {
            envelope_target,
            min_width,
            max_depth,
        }
    }
}

/// The event system: the CT-401a contact system plus the residual flux density.
///
/// The contact methods drive the margin and Krawczyk devices; [`Self::residual_flux`]
/// is the spec's `g_p` over a parameter box, evaluated with the same
/// outward-rounded interval arithmetic.
pub trait EventSystem: ContactSystem {
    /// The outward-rounded interval of the residual flux density `g_p` over a
    /// parameter box.
    fn residual_flux(&self, domain: &ContactBox) -> Interval;
}

/// Why an isolated event could not be certified.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventRefusal {
    /// The handed-over box is rank-certified regular: no event lives in it.
    MarginCertified,
    /// The event is not isolated within the box: no child (or more than one
    /// child) is an event cell.
    UncertifiedIsolation,
    /// The Krawczyk boundary count is not a certified transversal crossing:
    /// `k != 2`. `k >= 3` is the triple-point refusal.
    UncertifiedBranchCount,
    /// The requested envelope width was not reached within the finite
    /// refinement budget.
    EnvelopeBudgetExceeded,
    /// The input is malformed (a non-isolated junction, a bad box, a selector
    /// outside `{-1, 0, +1}`, or a non-positive configuration).
    EventUncertified,
}

impl EventRefusal {
    /// The stable machine slug of this refusal.
    pub fn code(self) -> &'static str {
        match self {
            EventRefusal::MarginCertified => "margin_certified",
            EventRefusal::UncertifiedIsolation => "uncertified_isolation",
            EventRefusal::UncertifiedBranchCount => "uncertified_branch_count",
            EventRefusal::EnvelopeBudgetExceeded => "envelope_budget_exceeded",
            EventRefusal::EventUncertified => "event_uncertified",
        }
    }

    /// The frozen atlas refusal this cause maps to.
    pub fn atlas_refusal(self) -> AtlasRefusal {
        match self {
            EventRefusal::MarginCertified
            | EventRefusal::UncertifiedIsolation
            | EventRefusal::UncertifiedBranchCount => AtlasRefusal::TraceAdjacencyUncertified,
            EventRefusal::EnvelopeBudgetExceeded => AtlasRefusal::RefinementBudgetExceeded,
            EventRefusal::EventUncertified => AtlasRefusal::ArrangementUncertified,
        }
    }
}

/// A certified isolated event.
///
/// `event_box` is the localised box containing the event, `branch_count` is the
/// certified `k`, and `envelope` is the outward-rounded flux contribution
/// `s_R * g_p(event_box)`. `depth` is the refinement work counter and `work`
/// the total certified-device evaluation count.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    /// The deterministic junction-box identifier (CT-402c's id).
    pub id: u64,
    /// The localised parameter box the event is isolated to.
    pub event_box: ContactBox,
    /// The certified local branch count `k`.
    pub branch_count: usize,
    /// The face selector `s_R` in `{-1, 0, +1}`.
    pub selector: i8,
    /// The outward-rounded flux contribution envelope.
    pub envelope: Interval,
    /// The envelope width `envelope[1] - envelope[0]`.
    pub envelope_width: f64,
    /// The number of refinement levels (the Theorem 19 work counter).
    pub depth: usize,
    /// The total number of margin/Krawczyk device evaluations.
    pub work: usize,
}

/// Certifies one isolated topology event handed over as a CT-402c
/// [`JunctionBox`].
///
/// The path proves the isolation with the margin device, certifies the branch
/// count `k = 2` with the Krawczyk device, and returns the bounded flux
/// envelope at the localised event parameters. A triple point (`k >= 3`)
/// refuses [`EventRefusal::UncertifiedBranchCount`]; a box that is not an
/// isolated event refuses its own typed cause; no event is ever guessed.
pub fn certify_event(
    system: &impl EventSystem,
    junction: &JunctionBox,
    selector: i8,
    config: EventConfig,
) -> Result<Event, EventRefusal> {
    if !(-1..=1).contains(&selector)
        || !junction.isolated
        || !(config.envelope_target > 0.0)
        || !(config.min_width > 0.0)
        || !valid_box(&junction.domain)
    {
        return Err(EventRefusal::EventUncertified);
    }

    let junction_box = junction.domain;

    // Isolation, first half: a handed-over junction must be rank-deficient.
    if rank_margin(system, &junction_box).is_transversal() {
        return Err(EventRefusal::MarginCertified);
    }

    // Branch count (Krawczyk), on the handed-over box.
    let (branch_count, branch_work) = count_branches(system, &junction_box, config.min_width)?;

    // Isolation, second half: localise the unique event cell by refining until
    // the flux envelope meets the target.
    let mut event_box = junction_box;
    let mut depth = 0usize;
    let mut work = 1usize + branch_work;
    loop {
        if interval_width(system.residual_flux(&event_box)) <= config.envelope_target {
            break;
        }
        if depth >= config.max_depth
            || max_width(&event_box) <= config.min_width
            || !splittable(&event_box)
        {
            return Err(EventRefusal::EnvelopeBudgetExceeded);
        }
        let (lower, upper) = split_box(&event_box);
        let lower_event = is_event_cell(system, &lower);
        let upper_event = is_event_cell(system, &upper);
        work += 2;
        match (lower_event, upper_event) {
            (true, false) => event_box = lower,
            (false, true) => event_box = upper,
            _ => return Err(EventRefusal::UncertifiedIsolation),
        }
        depth += 1;
    }

    let raw = system.residual_flux(&event_box);
    let envelope = scale_interval(raw, f64::from(selector));
    Ok(Event {
        id: junction.id,
        event_box,
        branch_count,
        selector,
        envelope,
        envelope_width: interval_width(envelope),
        depth,
        work,
    })
}

// ---------------------------------------------------------------------------
// The margin/residual event-cell test.
// ---------------------------------------------------------------------------

/// The CT-400 rank margin of the contact system over `domain`, flattened
/// row-major into the landed device exactly as CT-402c does.
fn rank_margin(system: &impl EventSystem, domain: &ContactBox) -> RankMargin {
    let jacobian = system.jacobian(domain);
    let mut entries = Vec::with_capacity(6);
    for row in &jacobian {
        for entry in row {
            entries.push(*entry);
        }
    }
    certify_rank_margin(&RankJacobian::from_entries(2, 3, entries)).answer
}

/// Whether the box is certified free of the contact set: some residual
/// component's range excludes zero.
fn contact_free(system: &impl EventSystem, domain: &ContactBox) -> bool {
    system
        .residual_interval(domain)
        .iter()
        .any(|component| component[0] > 0.0 || component[1] < 0.0)
}

/// Whether the box can carry the isolated event: it is not certified regular
/// and it is not certified contact-free.
fn is_event_cell(system: &impl EventSystem, domain: &ContactBox) -> bool {
    rank_deficient(system, domain) && !contact_free(system, domain)
}

/// The tight normal-equations rank-deficiency test used to localise the event.
///
/// This is the CT-400 device's Gershgorin argument with monotone interval
/// SQUARES on the normal diagonal: the diagonal of `J Jᵀ` is a sum of squares,
/// and evaluating it as a raw interval product `[a] * [a]` under-estimates the
/// square whenever `a` straddles zero, which would leave a regular sibling
/// uncertified forever. Squaring the diagonal entries is still the same
/// outward-rounded normal-equations enclosure, just the tight form.
fn rank_deficient(system: &impl EventSystem, domain: &ContactBox) -> bool {
    let jacobian = system.jacobian(domain);
    let mut normal = [[degenerate(0.0); 2]; 2];
    for row in 0..2 {
        for other in 0..2 {
            let mut accumulated = degenerate(0.0);
            for k in 0..3 {
                let product = if row == other {
                    iv_square(jacobian[row][k])
                } else {
                    iv_mul(jacobian[row][k], jacobian[other][k])
                };
                accumulated = iv_add(accumulated, product);
            }
            normal[row][other] = accumulated;
        }
    }
    let mut lambda_min_lo = f64::INFINITY;
    for row in 0..2 {
        let mut radius = 0.0;
        for other in 0..2 {
            if other == row {
                continue;
            }
            radius += normal[row][other][0].abs().max(normal[row][other][1].abs());
        }
        lambda_min_lo = lambda_min_lo.min(normal[row][row][0] - radius);
    }
    !(lambda_min_lo > 0.0)
}

// ---------------------------------------------------------------------------
// The Krawczyk boundary root count.
// ---------------------------------------------------------------------------

/// Counts the contact branches through the event by counting certified roots of
/// the contact system on the boundary of `domain` and halving.
///
/// Every branch through the event crosses the box boundary exactly twice, so
/// `k = (#certified boundary roots) / 2`. An odd count, a count below two, or a
/// count above two is [`EventRefusal::UncertifiedBranchCount`].
fn count_branches(
    system: &impl EventSystem,
    domain: &ContactBox,
    min_width: f64,
) -> Result<(usize, usize), EventRefusal> {
    let mut roots: Vec<[f64; 3]> = Vec::new();
    let mut cells = 0usize;
    for fixed in 0..3 {
        let free = free_axes(fixed);
        for side in 0..2 {
            let value = domain[fixed][side];
            cells += count_face_roots(system, domain, fixed, value, free, min_width, &mut roots)?;
        }
    }
    let unique = canonicalize(roots);
    if !unique.len().is_multiple_of(2) || unique.len() / 2 != 2 {
        return Err(EventRefusal::UncertifiedBranchCount);
    }
    Ok((unique.len() / 2, cells))
}

/// Counts the certified roots of the square contact system on one box face.
///
/// The face fixes axis `fixed` at `value`; the two free axes are `free`. The
/// subdivision is deterministic (largest-axis-first, ties to the lowest free
/// axis) and each cell is decided by the CT-401a Krawczyk operator specialised
/// to the square system, or by component-wise exclusion.
fn count_face_roots(
    system: &impl EventSystem,
    domain: &ContactBox,
    fixed: usize,
    value: f64,
    free: [usize; 2],
    min_width: f64,
    roots: &mut Vec<[f64; 3]>,
) -> Result<usize, EventRefusal> {
    let mut stack: Vec<[Interval; 2]> = vec![[domain[free[0]], domain[free[1]]]];
    let mut budget = FACE_CELL_BUDGET;
    let mut visited = 0usize;
    while let Some(cell) = stack.pop() {
        if budget == 0 {
            return Err(EventRefusal::UncertifiedBranchCount);
        }
        budget -= 1;
        visited += 1;
        let cell3 = embed(&cell, free, fixed, value);
        let residual = system.residual_interval(&cell3);
        if residual
            .iter()
            .any(|component| component[0] > 0.0 || component[1] < 0.0)
        {
            continue;
        }
        match krawczyk_square(system, &cell, free, fixed, value) {
            KrawczykAnswer::Unique => {
                let point = embed(
                    &[
                        [midpoint(cell[0]), midpoint(cell[0])],
                        [midpoint(cell[1]), midpoint(cell[1])],
                    ],
                    free,
                    fixed,
                    value,
                );
                roots.push([point[0][0], point[1][0], point[2][0]]);
            }
            KrawczykAnswer::Unknown => {
                if max_width2(&cell) <= min_width || !splittable2(&cell) {
                    return Err(EventRefusal::UncertifiedBranchCount);
                }
                let (lower, upper) = split2(&cell);
                stack.push(lower);
                stack.push(upper);
            }
        }
    }
    Ok(visited)
}

/// The two-way Krawczyk answer for one square cell.
enum KrawczykAnswer {
    /// The Krawczyk image is strictly interior: exactly one root.
    Unique,
    /// No certificate: subdivide or refuse.
    Unknown,
}

/// The CT-401a parametric Krawczyk operator specialised to the `2 x 2` system
/// on a fixed face. The graph coordinates are the two free axes; the marching
/// coordinate is pinned, so the centre term is the point residual `F(m)` and
/// the contraction is `(I - Y J(B))(B - m)`.
fn krawczyk_square(
    system: &impl EventSystem,
    cell: &[Interval; 2],
    free: [usize; 2],
    fixed: usize,
    value: f64,
) -> KrawczykAnswer {
    let m = [midpoint(cell[0]), midpoint(cell[1])];
    let point = embed(&[[m[0], m[0]], [m[1], m[1]]], free, fixed, value);
    let point_jacobian = system.jacobian(&point);
    let a00 = midpoint(point_jacobian[0][free[0]]);
    let a01 = midpoint(point_jacobian[0][free[1]]);
    let a10 = midpoint(point_jacobian[1][free[0]]);
    let a11 = midpoint(point_jacobian[1][free[1]]);
    let determinant = a00 * a11 - a01 * a10;
    if determinant == 0.0 || !determinant.is_finite() {
        return KrawczykAnswer::Unknown;
    }
    let inverse = [
        [a11 / determinant, -a01 / determinant],
        [-a10 / determinant, a00 / determinant],
    ];
    let center = system.residual_interval(&point);
    let cell3 = embed(cell, free, fixed, value);
    let jacobian = system.jacobian(&cell3);
    let square = [
        [jacobian[0][free[0]], jacobian[0][free[1]]],
        [jacobian[1][free[0]], jacobian[1][free[1]]],
    ];

    let mut image = [[0.0, 0.0]; 2];
    for row in 0..2 {
        let mut contraction = degenerate(0.0);
        for column in 0..2 {
            contraction = iv_add(
                contraction,
                iv_mul(degenerate(inverse[row][column]), center[column]),
            );
        }
        let mut linear = degenerate(0.0);
        for column in 0..2 {
            let mut inner = degenerate(if column == row { 1.0 } else { 0.0 });
            for k in 0..2 {
                inner = iv_sub(
                    inner,
                    iv_mul(degenerate(inverse[row][k]), square[k][column]),
                );
            }
            linear = iv_add(
                linear,
                iv_mul(inner, iv_sub(cell[column], degenerate(m[column]))),
            );
        }
        image[row] = iv_add(iv_sub(degenerate(m[row]), contraction), linear);
    }

    let contained = (0..2).all(|row| {
        image[row][0] <= image[row][1]
            && image[row][0] > cell[row][0]
            && image[row][1] < cell[row][1]
    });
    if contained {
        KrawczykAnswer::Unique
    } else {
        KrawczykAnswer::Unknown
    }
}

// ---------------------------------------------------------------------------
// Deterministic box bookkeeping.
// ---------------------------------------------------------------------------

/// The two non-fixed axes, in ascending order.
fn free_axes(fixed: usize) -> [usize; 2] {
    match fixed {
        0 => [1, 2],
        1 => [0, 2],
        _ => [0, 1],
    }
}

/// Embeds a two-axis cell into the three-parameter box with `fixed` pinned.
fn embed(cell: &[Interval; 2], free: [usize; 2], fixed: usize, value: f64) -> ContactBox {
    let mut box_ = [[0.0, 0.0]; 3];
    box_[fixed] = [value, value];
    box_[free[0]] = cell[0];
    box_[free[1]] = cell[1];
    box_
}

/// The largest per-axis width of a box.
fn max_width(domain: &ContactBox) -> f64 {
    let mut width = 0.0_f64;
    for axis in domain {
        width = width.max(axis[1] - axis[0]);
    }
    width
}

/// The largest per-axis width of a two-axis cell.
fn max_width2(cell: &[Interval; 2]) -> f64 {
    (cell[0][1] - cell[0][0]).max(cell[1][1] - cell[1][0])
}

/// Whether a box is finite and ordered on every axis.
fn valid_box(domain: &ContactBox) -> bool {
    domain
        .iter()
        .all(|axis| axis[0].is_finite() && axis[1].is_finite() && axis[0] <= axis[1])
}

/// The index of the longest axis (ties resolve to the lowest index).
fn longest_axis(domain: &ContactBox) -> usize {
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

/// Whether the longest axis can be bisected strictly between its endpoints.
fn splittable(domain: &ContactBox) -> bool {
    let axis = longest_axis(domain);
    let lo = domain[axis][0];
    let hi = domain[axis][1];
    let mid = lo + (hi - lo) * 0.5;
    lo < mid && mid < hi
}

/// Bisects the longest axis at its midpoint.
fn split_box(domain: &ContactBox) -> (ContactBox, ContactBox) {
    let axis = longest_axis(domain);
    let lo = domain[axis][0];
    let hi = domain[axis][1];
    let mid = lo + (hi - lo) * 0.5;
    let mut lower = *domain;
    lower[axis][1] = mid;
    let mut upper = *domain;
    upper[axis][0] = mid;
    (lower, upper)
}

/// Whether a two-axis cell can be bisected strictly between its endpoints.
fn splittable2(cell: &[Interval; 2]) -> bool {
    let axis = if (cell[0][1] - cell[0][0]) >= (cell[1][1] - cell[1][0]) {
        0
    } else {
        1
    };
    let lo = cell[axis][0];
    let hi = cell[axis][1];
    let mid = lo + (hi - lo) * 0.5;
    lo < mid && mid < hi
}

/// Bisects the longest axis of a two-axis cell at its midpoint.
fn split2(cell: &[Interval; 2]) -> ([Interval; 2], [Interval; 2]) {
    let axis = if (cell[0][1] - cell[0][0]) >= (cell[1][1] - cell[1][0]) {
        0
    } else {
        1
    };
    let lo = cell[axis][0];
    let hi = cell[axis][1];
    let mid = lo + (hi - lo) * 0.5;
    let mut lower = *cell;
    lower[axis][1] = mid;
    let mut upper = *cell;
    upper[axis][0] = mid;
    (lower, upper)
}

/// Canonicalises the certified boundary roots: ascending lexicographic order,
/// tolerance-merged duplicates.
fn canonicalize(mut roots: Vec<[f64; 3]>) -> Vec<[f64; 3]> {
    roots.sort_by(compare_points3);
    let mut out: Vec<[f64; 3]> = Vec::new();
    for point in roots {
        if out.last().is_some_and(|last| close_points3(last, &point)) {
            continue;
        }
        out.push(point);
    }
    out
}

/// The lexicographic order of two parameter points.
fn compare_points3(left: &[f64; 3], right: &[f64; 3]) -> std::cmp::Ordering {
    left[0]
        .partial_cmp(&right[0])
        .unwrap_or(std::cmp::Ordering::Equal)
        .then_with(|| {
            left[1]
                .partial_cmp(&right[1])
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .then_with(|| {
            left[2]
                .partial_cmp(&right[2])
                .unwrap_or(std::cmp::Ordering::Equal)
        })
}

/// Whether two certified root centres name the same boundary root.
fn close_points3(left: &[f64; 3], right: &[f64; 3]) -> bool {
    (0..3).all(|axis| (left[axis] - right[axis]).abs() <= POINT_TOL)
}

// ---------------------------------------------------------------------------
// Outward-rounded interval primitives.
// ---------------------------------------------------------------------------

/// The degenerate interval `[x, x]`.
fn degenerate(x: f64) -> Interval {
    [x, x]
}

/// The midpoint of an interval as a convex combination (overflow-safe).
fn midpoint(a: Interval) -> f64 {
    0.5 * a[0] + 0.5 * a[1]
}

/// The outward-rounded interval sum.
fn iv_add(a: Interval, b: Interval) -> Interval {
    let lo = a[0] + b[0];
    let hi = a[1] + b[1];
    if !lo.is_finite() || !hi.is_finite() {
        return [f64::NEG_INFINITY, f64::INFINITY];
    }
    [next_down(lo), next_up(hi)]
}

/// The outward-rounded interval difference `a - b`.
fn iv_sub(a: Interval, b: Interval) -> Interval {
    let lo = a[0] - b[1];
    let hi = a[1] - b[0];
    if !lo.is_finite() || !hi.is_finite() {
        return [f64::NEG_INFINITY, f64::INFINITY];
    }
    [next_down(lo), next_up(hi)]
}

/// The outward-rounded interval product `a * b`.
fn iv_mul(a: Interval, b: Interval) -> Interval {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    if products.iter().any(|product| !product.is_finite()) {
        return [f64::NEG_INFINITY, f64::INFINITY];
    }
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [next_down(lo), next_up(hi)]
}

/// The tight outward-rounded interval square `a * a`.
fn iv_square(a: Interval) -> Interval {
    if a[0] >= 0.0 {
        [next_down(a[0] * a[0]), next_up(a[1] * a[1])]
    } else if a[1] <= 0.0 {
        [next_down(a[1] * a[1]), next_up(a[0] * a[0])]
    } else {
        [next_down(0.0), next_up((a[0] * a[0]).max(a[1] * a[1]))]
    }
}

/// The outward-rounded scaling of an interval by an exact selector.
fn scale_interval(a: Interval, selector: f64) -> Interval {
    if selector >= 0.0 {
        [next_down(a[0] * selector), next_up(a[1] * selector)]
    } else {
        [next_down(a[1] * selector), next_up(a[0] * selector)]
    }
}

#[cfg(test)]
mod interval_semantics_tests {
    use super::{iv_add, iv_mul, iv_sub, next_down, next_up};

    const WHOLE: [u64; 2] = [f64::NEG_INFINITY.to_bits(), f64::INFINITY.to_bits()];

    fn bits(interval: [f64; 2]) -> [u64; 2] {
        interval.map(f64::to_bits)
    }

    #[test]
    fn iv_mul_non_finite_corner_is_whole_interval() {
        assert_eq!(
            bits(iv_mul([0.0, 0.0], [f64::NEG_INFINITY, f64::INFINITY])),
            WHOLE
        );
        assert_eq!(
            bits(iv_mul([f64::NEG_INFINITY, f64::INFINITY], [0.0, 0.0])),
            WHOLE
        );
    }

    #[test]
    fn iv_sub_non_finite_corner_is_whole_interval() {
        assert_eq!(
            bits(iv_sub(
                [f64::INFINITY, f64::INFINITY],
                [f64::INFINITY, f64::INFINITY]
            )),
            WHOLE
        );
        assert_eq!(
            bits(iv_sub(
                [f64::NEG_INFINITY, f64::INFINITY],
                [f64::NEG_INFINITY, f64::INFINITY]
            )),
            WHOLE
        );
    }

    #[test]
    fn iv_add_non_finite_corner_is_whole_interval() {
        assert_eq!(
            bits(iv_add(
                [f64::INFINITY, f64::INFINITY],
                [f64::NEG_INFINITY, f64::NEG_INFINITY]
            )),
            WHOLE
        );
    }

    #[test]
    fn iv_mul_finite_bounds_are_bit_identical_to_old_body() {
        let a = [-2.5, 3.25];
        let b = [-1.5, 4.0];
        let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
        let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        assert_eq!(bits(iv_mul(a, b)), bits([next_down(lo), next_up(hi)]));
    }

    #[test]
    fn iv_sub_finite_bounds_are_bit_identical_to_old_body() {
        let a = [-2.5, 3.25];
        let b = [-1.5, 4.0];
        let old = [next_down(a[0] - b[1]), next_up(a[1] - b[0])];
        assert_eq!(bits(iv_sub(a, b)), bits(old));
    }

    #[test]
    fn iv_add_finite_bounds_are_bit_identical_to_old_body() {
        let a = [-2.5, 3.25];
        let b = [-1.5, 4.0];
        let old = [next_down(a[0] + b[0]), next_up(a[1] + b[1])];
        assert_eq!(bits(iv_add(a, b)), bits(old));
    }
}
