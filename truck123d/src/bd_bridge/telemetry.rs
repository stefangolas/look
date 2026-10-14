//! The telemetry region of the drop-in executor binding (SPLIT-M3-TELEMETRY).
//!
//! The `look_trace` recorder family, the phase timers and the per-call
//! stats/counter recorders, and the four cross-module state seams (`BUDGET_SPENT`,
//! `COSUPPORT_DETAIL`, `REFUSAL_DETAIL` and the `look_trace`/topo-probe/
//! `PAIR_TRACE` trio), split verbatim out of `bd_bridge.rs`. The parent
//! re-exports every root name this region defined so no consumer path changes.

#![cfg_attr(
    not(test),
    warn(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented
    )
)]

use super::*;

// ---------------------------------------------------------------------------
// LP-PAR-ENV-1 Part B -- the envelope-refusal attribution census.
//
// Every `Refusal::UnsupportedEnvelope(...)` construction site (the terminal
// gate of the facade path) records a LOOK_TRACE-gated `envelope_refuse` line
// through the `envelope_refuse!` macro, which captures the call site with
// `file!():line!()`. The thread-local `EnvelopeCensus` folds the per-case
// counts and the sites-hit map, rendered on the `envelope_diag` line at the
// bd_facts end-of-run dump. All of it is additive and LOOK_TRACE-gated: with
// the trace off no counter is touched and no line is emitted.
// ---------------------------------------------------------------------------

/// LP-PAR-ENV-1 Part B: the per-case/per-site envelope-refusal census.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct EnvelopeCensus {
    /// The total envelope refusals recorded.
    pub total: u64,
    /// The per-`EnvelopeCase` counts (the debug token key), stable order.
    pub per_case: std::collections::BTreeMap<String, u64>,
    /// The per-construction-site counts (`file:line`), stable order.
    pub sites: std::collections::BTreeMap<String, u64>,
}

thread_local! {
    /// LP-PAR-ENV-1 Part B: the run's envelope-refusal census.
    static ENVELOPE_CENSUS: std::cell::RefCell<EnvelopeCensus> =
        const { std::cell::RefCell::new(EnvelopeCensus {
            total: 0,
            per_case: std::collections::BTreeMap::new(),
            sites: std::collections::BTreeMap::new(),
        }) };
}

/// LP-PAR-ENV-1 Part B: the stable rendering key of one envelope case.
pub fn envelope_case_key(case: EnvelopeCase) -> String {
    format!("{case:?}")
}

/// LP-PAR-ENV-1 Part B: the `LOOK_TRACE`-gated record seam every instrumented
/// `UnsupportedEnvelope` site routes through. With the trace off this returns
/// before touching the thread-local, so the production path is unchanged.
pub fn record_envelope_refusal(site: &str, case: EnvelopeCase, detail: &str) {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    ENVELOPE_CENSUS.with(|cell| {
        let mut census = cell.borrow_mut();
        census.total = census.total.saturating_add(1);
        *census.per_case.entry(envelope_case_key(case)).or_insert(0) += 1;
        *census.sites.entry(site.to_string()).or_insert(0) += 1;
    });
    look_trace(&format!(
        "envelope_refuse site={site} case={} detail={detail}",
        envelope_case_key(case)
    ));
}

/// LP-PAR-ENV-1 Part B: resets the per-run envelope census (tests and reuse).
#[allow(dead_code)]
pub fn reset_envelope_census() {
    ENVELOPE_CENSUS.with(|cell| {
        *cell.borrow_mut() = EnvelopeCensus::default();
    });
}

/// LP-PAR-ENV-1 Part B: the current thread's envelope census snapshot.
#[allow(dead_code)]
pub fn envelope_census() -> EnvelopeCensus {
    ENVELOPE_CENSUS.with(|cell| cell.borrow().clone())
}

/// LP-PAR-ENV-1 Part B: renders the census as the `envelope_diag` line body
/// (stable key order via the `BTreeMap`s).
pub fn format_envelope_diag(census: &EnvelopeCensus) -> String {
    let cases = census
        .per_case
        .iter()
        .map(|(key, count)| format!("{key}={count}"))
        .collect::<Vec<_>>()
        .join(",");
    let sites = census
        .sites
        .iter()
        .map(|(key, count)| format!("{key}={count}"))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "envelope_diag total={} cases=[{}] sites=[{}]",
        census.total, cases, sites
    )
}

/// LP-PAR-ENV-1 Part B: emits the `envelope_diag` line on the bd_facts
/// end-of-run dump (LOOK_TRACE only; a no-op with the trace off).
pub fn emit_envelope_summary() {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    ENVELOPE_CENSUS.with(|cell| {
        let census = cell.borrow();
        if census.total > 0 {
            look_trace(&format_envelope_diag(&census));
        }
    });
}

/// LP-MIRROR-HYG-1 Part A: emits the aggregate `loft_refuse_diag` census (the
/// per-event `emit_loft_refuse_diag` lines exist, but the run-wide census was
/// never mirrored on the end-of-run dump). LOOK_TRACE only; a no-op when empty
/// or with the trace off.
pub fn emit_loft_refuse_summary() {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    let census = loft_refuse_census();
    if !census.reasons.is_empty() || !census.shapes.is_empty() {
        look_trace(&format_loft_refuse_diag(&census));
    }
}

/// LP-MIRROR-HYG-1 Part A (trap 13): the bd_facts end-of-run summaries, in
/// their stable order. This is the single emitter both the normal end-of-run
/// dump and the door-level refusal return paths call, so a run that REFUSES
/// still carries the terminal census lines (`envelope_diag`, the
/// `loft_refuse_diag` aggregate, the memo/route families). Extracting the
/// sequence keeps the refusal-path order byte-identical to the end-of-run
/// order; every callee is LOOK_TRACE-gated, so with the trace off this is a
/// strict no-op.
pub fn emit_end_of_run_summaries() {
    membership::emit_membership_emit_summary();
    membership::emit_membership_escalation_summary();
    membership::emit_containment_summary();
    membership::emit_cover_work_summary();
    membership::emit_phase0_summary();
    membership::emit_local_eval_width_summary();
    membership::emit_region_witness_summary();
    membership::emit_arc_atlas_summary();
    membership::emit_flux_reduction_summary();
    membership::emit_net_memo_summary();
    membership::emit_cand_inherit_summary();
    // LP-SCHED-TIMERS-1: the one per-run phase-wall summary (wall-clock keys
    // excluded from the census determinism bar).
    membership::emit_phase_wall_diag();
    emit_envelope_summary();
    emit_loft_refuse_summary();
    emit_e4net_summary();
}

// ISLAND: kept for the harness contract (`lp_mirror_hyg1`, `lp_e4net_*`).
// HARNESS-ONLY test seam. planned: none.
/// LP-MIRROR-HYG-1 Part A test seam: runs [`emit_end_of_run_summaries`] with
/// the per-thread `LOOK_TRACE` capture armed (the landed `PAIR_TRACE` buffer
/// [`look_trace`] honors) and returns the captured lines in order. Used by the
/// required suite to prove the refusal path renders the summaries.
#[cfg(test)]
#[allow(dead_code)]
pub fn capture_end_of_run_summaries() -> Vec<String> {
    PAIR_TRACE.with(|slot| {
        *slot.borrow_mut() = Some(Vec::new());
    });
    emit_end_of_run_summaries();
    PAIR_TRACE.with(|slot| slot.borrow_mut().take().unwrap_or_default())
}

// ISLAND: kept for the harness contract (the `lp_budget_read1`, `lp_sched_timers1`,
// `lp_tubeshell_read1` trace-capture suites). HARNESS-ONLY test seam. planned: none.
/// LP-BUDGET-READ-1 test seam: runs `f` with the per-thread `LOOK_TRACE` capture
/// buffer armed (the landed `PAIR_TRACE` buffer [`look_trace`] honors) and
/// returns `f`'s result plus the captured lines in produced order.
/// [`emit_solver_budget_diag`] stays `LOOK_TRACE`-gated, so with the trace off
/// the returned lines never contain the diag (the no-op property).
#[cfg(test)]
#[allow(dead_code)]
pub fn with_trace_capture<R>(f: impl FnOnce() -> R) -> (R, Vec<String>) {
    PAIR_TRACE.with(|slot| {
        *slot.borrow_mut() = Some(Vec::new());
    });
    let result = f();
    let lines = PAIR_TRACE
        .with(|slot| slot.borrow_mut().take())
        .unwrap_or_default();
    (result, lines)
}

/// LP-REFINE-ATTRIB-1: the run's per-reason `loft_refuse_diag` census. Every
/// refusal path of `refine_curved_loops` / `loft_sections` folds its sub-tag
/// and the failing stack's shape in here, gated exactly like the
/// `envelope_diag` census (`LOOK_TRACE` only; the test seam reads it).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LoftRefuseCensus {
    /// The per-sub-tag counts, stable order.
    pub reasons: std::collections::BTreeMap<String, u64>,
    /// The distinct failing stack shapes, stable order.
    pub shapes: std::collections::BTreeMap<String, u64>,
}

thread_local! {
    /// LP-REFINE-ATTRIB-1: the current thread's loft-refuse census.
    pub(crate) static LOFT_REFUSE_CENSUS: std::cell::RefCell<LoftRefuseCensus> =
        const { std::cell::RefCell::new(LoftRefuseCensus {
            reasons: std::collections::BTreeMap::new(),
            shapes: std::collections::BTreeMap::new(),
        }) };
}

/// LP-REFINE-ATTRIB-1: resets the current thread's loft-refuse census.
#[allow(dead_code)]
pub fn reset_loft_refuse_census() {
    LOFT_REFUSE_CENSUS.with(|cell| *cell.borrow_mut() = LoftRefuseCensus::default());
}

/// LP-REFINE-ATTRIB-1: the current thread's loft-refuse census snapshot.
#[allow(dead_code)]
pub fn loft_refuse_census() -> LoftRefuseCensus {
    LOFT_REFUSE_CENSUS.with(|cell| cell.borrow().clone())
}

/// LP-REFINE-ATTRIB-1: the stable rendering of the loft-refuse census.
#[allow(dead_code)]
pub fn format_loft_refuse_diag(census: &LoftRefuseCensus) -> String {
    let reasons = census
        .reasons
        .iter()
        .map(|(key, count)| format!("{key}={count}"))
        .collect::<Vec<_>>()
        .join(",");
    let shapes = census
        .shapes
        .iter()
        .map(|(key, count)| format!("{key}={count}"))
        .collect::<Vec<_>>()
        .join(",");
    let total: u64 = census.reasons.values().sum();
    format!("loft_refuse_diag total={total} reasons=[{reasons}] shapes=[{shapes}]")
}

// ---------------------------------------------------------------------------
// LP-E4NET-READ-1 -- the refused-pair-net attribution census.
//
// TOPO-E4-FLOATARM builds the exact cleared control net `gnet` per candidate
// pair. `build_pair_net` returns a typed `PairNetRefusal` (`non_bicubic_pair`
// / `pole_in_domain`), but every call site discards it with `.ok()`, so a
// refused pair leaves the E4 float arm inert with no named cause. This census
// names the cause: every refusal records a LOOK_TRACE-gated `e4net_diag` line
// (the pair indices and the reason slug) and folds into a process-wide
// histogram rendered on the bd_facts end-of-run dump. INSTRUMENTATION ONLY:
// the net construction and its `Option` behavior are unchanged, and with the
// trace off no counter is touched and no line is emitted.
// ---------------------------------------------------------------------------

/// LP-E4NET-READ-1: the run's per-reason refused-pair-net census.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct E4NetRefusalCensus {
    /// The total refusals recorded.
    pub total: u64,
    /// The per-reason counts (the stable `PairNetRefusal` slug), stable order.
    pub reasons: std::collections::BTreeMap<String, u64>,
    /// The per-refusal-site counts (`file:line`), stable order.
    pub sites: std::collections::BTreeMap<String, u64>,
}

fn e4net_census_handle() -> &'static Mutex<E4NetRefusalCensus> {
    static E4NET_CENSUS: OnceLock<Mutex<E4NetRefusalCensus>> = OnceLock::new();
    E4NET_CENSUS.get_or_init(|| Mutex::new(E4NetRefusalCensus::default()))
}

// ISLAND: kept for the BO-068 classification (SUPERSEDED hypothesis REFUTED);
// this is production-reachable through the `cfg(not(test))` census body
// `pair_projection_census_body` / `trace_patch_pair`, which the test-built
// `deadcode_probe` cannot see. planned: none.
/// LP-E4NET-READ-1: records one refused pair net at a call site. `LOOK_TRACE`-
/// gated exactly like the landed `record_envelope_refusal`: with the trace off
/// this returns before touching the census, so the production path (the same
/// `Option`) is unchanged.
pub fn record_e4net_refusal(
    reason: membership::PairNetRefusal,
    pair_a: u64,
    pair_b: u64,
    site: &str,
) {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    if let Ok(mut census) = e4net_census_handle().lock() {
        census.total = census.total.saturating_add(1);
        *census.reasons.entry(reason.code().to_string()).or_insert(0) += 1;
        *census.sites.entry(site.to_string()).or_insert(0) += 1;
    }
    look_trace(&format!(
        "e4net_diag pair=({pair_a},{pair_b}) reason={} site={site}",
        reason.code()
    ));
}

/// LP-E4NET-READ-1: resets the process-wide refused-net census (tests/reuse).
#[allow(dead_code)]
pub fn reset_e4net_census() {
    if let Ok(mut census) = e4net_census_handle().lock() {
        *census = E4NetRefusalCensus::default();
    }
}

/// LP-E4NET-READ-1: the current refused-net census snapshot.
#[allow(dead_code)]
pub fn e4net_census() -> E4NetRefusalCensus {
    e4net_census_handle()
        .lock()
        .map(|guard| (*guard).clone())
        .unwrap_or_default()
}

/// LP-E4NET-READ-1: the stable rendering of the run-level histogram.
pub fn format_e4net_diag(census: &E4NetRefusalCensus) -> String {
    let reasons = census
        .reasons
        .iter()
        .map(|(key, count)| format!("{key}={count}"))
        .collect::<Vec<_>>()
        .join(",");
    let sites = census
        .sites
        .iter()
        .map(|(key, count)| format!("{key}={count}"))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "e4net_diag total={} reasons=[{}] sites=[{}]",
        census.total, reasons, sites
    )
}

/// LP-E4NET-READ-1: emits the aggregate histogram on the bd_facts end-of-run
/// dump (LOOK_TRACE only; a no-op when empty or with the trace off).
pub fn emit_e4net_summary() {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    let census = e4net_census();
    if census.total > 0 {
        look_trace(&format_e4net_diag(&census));
    }
}

// ---------------------------------------------------------------------------
// LP-NETSHAPE-1 -- the patch net-shape measurement probe.
//
// The seed-stage cost model (docs/SEED_BOTTLENECK_THEORY.md section 11) turns
// on the recorded patches' span structure: low-degree multi-span B-splines
// make a memo miss local (Bezier-span extraction, lever 1), while single
// high-degree Bernstein patches make it a constant factor (parent-net
// carrying, lever 2). No census recorded `r`, `c`, the degree or the span
// counts of the admitted patch set, so this instrument emits one
// `LOOK_TRACE`-gated `net_shape_diag` line per distinct patch, deduped by the
// patch's canonical content digest. It is additive: with the trace off no
// counter is touched and no line is emitted, so the production path is
// byte-identical. No lever is designed or landed here.
// ---------------------------------------------------------------------------

/// LP-NETSHAPE-1: the recorded shape of one distinct patch net.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NetShapeRecord {
    /// Control-net rows (`v`-indexed control points per column).
    pub rows: usize,
    /// Control-net columns.
    pub cols: usize,
    /// The `u`-degree (`rows - 1`).
    pub deg_u: usize,
    /// The `v`-degree (`cols - 1`).
    pub deg_v: usize,
    /// The number of source knot spans along `u` (one for a recorded
    /// tensor-Bernstein patch).
    pub spans_u: usize,
    /// The number of source knot spans along `v`.
    pub spans_v: usize,
    /// Whether the recorded patch carries a non-unit weight channel.
    pub rational: bool,
    /// The control-point count `r * c`.
    pub control_points: u64,
}

/// LP-NETSHAPE-1: the run's distinct-patch net-shape census, keyed by the
/// patch's canonical content digest (stable order via the `BTreeMap`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NetShapeCensus {
    /// One record per distinct patch, keyed by digest.
    pub patches: std::collections::BTreeMap<u64, NetShapeRecord>,
}

impl NetShapeCensus {
    /// The total control points across the distinct recorded patches.
    #[allow(dead_code)]
    pub fn total_control_points(&self) -> u64 {
        self.patches
            .values()
            .fold(0u64, |acc, r| acc.saturating_add(r.control_points))
    }

    /// The number of distinct rational patches.
    #[allow(dead_code)]
    pub fn rational_patches(&self) -> u64 {
        self.patches.values().filter(|r| r.rational).count() as u64
    }
}

thread_local! {
    /// LP-NETSHAPE-1: the current thread's distinct-patch net-shape census.
    static NET_SHAPE_CENSUS: std::cell::RefCell<NetShapeCensus> =
        const { std::cell::RefCell::new(NetShapeCensus {
            patches: std::collections::BTreeMap::new(),
        }) };
}

/// LP-NETSHAPE-1: the content digest of one recorded net. Folds the shape and
/// every control-point/weight bit pattern in row-major order; the digest is
/// stable for a fixed `std` and is used only to dedup emissions within a run.
pub fn net_shape_digest(rows: usize, cols: usize, data: &[[f64; 3]], weights: &[f64]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    hasher.write_usize(rows);
    hasher.write_usize(cols);
    for point in data {
        for coordinate in point {
            hasher.write_u64(coordinate.to_bits());
        }
    }
    for weight in weights {
        hasher.write_u64(weight.to_bits());
    }
    hasher.finish()
}

/// LP-NETSHAPE-1: the stable rendering of one `net_shape_diag` line:
/// `net_shape_diag id=<digest> rows=<r> cols=<c> deg_u=<p> deg_v=<q>
/// spans_u=<s_u> spans_v=<s_v> rational=<0|1>`.
pub fn format_net_shape_diag(id: u64, record: &NetShapeRecord) -> String {
    format!(
        "net_shape_diag id={id} rows={} cols={} deg_u={} deg_v={} spans_u={} spans_v={} rational={}",
        record.rows,
        record.cols,
        record.deg_u,
        record.deg_v,
        record.spans_u,
        record.spans_v,
        if record.rational { 1 } else { 0 }
    )
}

/// LP-NETSHAPE-1: records one patch net shape at record time. `LOOK_TRACE`-gated
/// and deduped by `id` (the canonical content digest): the first sight of a
/// digest is counted and emitted; every repeat is a no-op. `spans_u`/`spans_v`
/// are the source knot-span counts (a recorded tensor-Bernstein patch is a
/// single span by construction); the degrees are read off the net shape.
pub fn record_net_shape(
    id: u64,
    rows: usize,
    cols: usize,
    spans_u: usize,
    spans_v: usize,
    rational: bool,
) {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    let record = NetShapeRecord {
        rows,
        cols,
        deg_u: rows.saturating_sub(1),
        deg_v: cols.saturating_sub(1),
        spans_u,
        spans_v,
        rational,
        control_points: (rows as u64).saturating_mul(cols as u64),
    };
    let first = NET_SHAPE_CENSUS.with(|cell| {
        let mut census = cell.borrow_mut();
        match census.patches.entry(id) {
            std::collections::btree_map::Entry::Vacant(slot) => {
                slot.insert(record);
                true
            }
            std::collections::btree_map::Entry::Occupied(_) => false,
        }
    });
    if first {
        look_trace(&format_net_shape_diag(id, &record));
    }
}

/// LP-NETSHAPE-1: resets the current thread's net-shape census (tests and
/// reuse).
#[allow(dead_code)]
pub fn reset_net_shape_census() {
    NET_SHAPE_CENSUS.with(|cell| {
        *cell.borrow_mut() = NetShapeCensus::default();
    });
}

/// LP-NETSHAPE-1: the current thread's net-shape census snapshot.
#[allow(dead_code)]
pub fn net_shape_census() -> NetShapeCensus {
    NET_SHAPE_CENSUS.with(|cell| cell.borrow().clone())
}

/// CT-220: the per-dispatch fold-integration stats recorded with the measured
/// facts. They are cached with the record so a memo hit returns them
/// bit-for-bit (the FHC-FACTS-CACHE contract); they are additive diagnostics
/// and never influence any measured value.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FoldDispatchStats {
    /// The interaction graph's component count summed over the dispatches.
    pub components: u64,
    /// The interaction graph's edge count summed over the dispatches.
    pub graph_edges: u64,
    /// Own-volume memo reuses summed over the dispatches.
    pub memo_hits: u64,
    /// Own-volume memo refinements summed over the dispatches.
    pub memo_refines: u64,
    /// Multi-operand Boolean sub-folds actually dispatched.
    pub boolean_dispatches: u64,
    /// CT-310: candidate pairs the CT-300 co-support oracle certified as
    /// `Resolved` (positive-area coincident support) summed over the
    /// dispatches. A resolved pair never reaches the transversality gate.
    pub cosupport_resolved: u64,
    /// CT-310: candidate pairs the CT-300 oracle answered
    /// `UnknownPositiveAreaOverlap` (the typed `CoincidentSupportUncertified`
    /// admission refusal) summed over the dispatches.
    pub cosupport_refused: u64,
    /// CT-310: patches whose shared interface exited the refinement queue
    /// (Theorem 6 contribution applied analytically) summed over the
    /// dispatches.
    pub pairs_exited: u64,
}

/// CT-210-INTEGRATE-HIERARCHY: the per-dispatch hierarchy fast-path stats
/// recorded with the measured facts. These are additive diagnostics (they
/// never influence any measured value): `retired_subtrees` counts the
/// certified whole subtrees the CT-201 traversal retired, `retired_patches`
/// counts the leaf patches those subtrees cover, and `bvh_pairs_visited`
/// counts the CT-200 node pairs the broad-phase descent examined. They are
/// cached with the record so a memo hit returns them bit-for-bit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
pub struct HierarchyDispatchStats {
    /// The certified whole subtrees retired across the dispatches.
    pub retired_subtrees: u64,
    /// The leaf patches covered by the retired subtrees.
    pub retired_patches: u64,
    /// The CT-200 node pairs visited by the broad-phase descent.
    pub bvh_pairs_visited: u64,
}

/// CT-100-SCHEDULER-WRAP: the global residual scheduler's per-call
/// observability stats. These are additive diagnostics (they never influence
/// any measured value) and ride the boolean-volume certificate and the
/// `bd_facts` scheduler object, so an instrumented run can observe the
/// greedy refinement order the acceptance policy used.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub struct SchedulerStats {
    /// The number of certified refinement steps the global scheduler spent.
    pub refinements: u64,
    /// The final global bracket width at acceptance.
    pub global_width: f64,
    /// The greedy pop order `[width, canonical_id]`, one entry per refinement
    /// step, truncated to the first `GREEDY_TRACE_CAP` steps.
    pub greedy_trace: Vec<[f64; 2]>,
}

/// LP-BUDGET-READ-1: one residual cell of the global scheduler's queue at a
/// solver-budget terminal state. Identity is the patch task index plus the
/// unit-square cell address; `depth` is the refinement count the cell's
/// lineage spent and `[lo, hi]` its certified bracket contribution.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SolverBudgetCell {
    /// The patch task index (the queue item's `task`).
    pub task: usize,
    /// The subdivision depth reached (the lineage's refinement count).
    pub depth: u32,
    /// The cell's certified lower bracket contribution.
    pub lo: f64,
    /// The cell's certified upper bracket contribution.
    pub hi: f64,
    /// The cell's lower `u` bound.
    pub u_lo: f64,
    /// The cell's upper `u` bound.
    pub u_hi: f64,
    /// The cell's lower `v` bound.
    pub v_lo: f64,
    /// The cell's upper `v` bound.
    pub v_hi: f64,
}

impl SolverBudgetCell {
    /// The cell's certified support width (`hi - lo`).
    pub fn width(&self) -> f64 {
        self.hi - self.lo
    }
}

/// LP-BUDGET-READ-1: one patch's refinement spend at a solver-budget terminal
/// state. `refinements` is the number of certified refinement steps the patch's
/// cells burned; `frozen_width` is the summed width of its depth-frozen
/// residuals (how much enclosure the spend failed to close).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SolverBudgetTask {
    /// The patch task index.
    pub task: usize,
    /// The certified refinement steps charged to this patch.
    pub refinements: u64,
    /// The summed width of the patch's depth-frozen residual enclosures.
    pub frozen_width: f64,
}

/// LP-BUDGET-READ-1: the terminal-state attribution of one solver-budget
/// refusal. `kind` names which of the three `deviation_uncertified` kinds fired
/// (`budget_exceeded`, `refinement_budget_exceeded`, or
/// `rational_flux_inconclusive`); `reason` distinguishes a drained queue
/// (`drained`) from a spent allowance (`exhausted`). The item is additive
/// diagnostics only: it never influences a measured value or a verdict.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SolverBudgetDiag {
    /// The refusal kind tag (`budget_exceeded` / `refinement_budget_exceeded` /
    /// `rational_flux_inconclusive`).
    pub kind: String,
    /// `drained` (the residual queue emptied) or `exhausted` (the refinement
    /// allowance was spent) or `inconclusive` (the rational tail did not close).
    pub reason: String,
    /// The certified refinement steps spent at the terminal state.
    pub cells_refined: usize,
    /// The refinement allowance at the terminal state.
    pub max_cells: usize,
    /// The subdivision depth ceiling.
    pub max_depth: u32,
    /// The global bracket width at the terminal state.
    pub final_bracket: f64,
    /// The target global bracket width the scheduler was closing toward.
    pub target_width: f64,
    /// The number of residual cells still queued at the terminal state.
    pub queued: usize,
    /// The number of residuals frozen at the depth ceiling.
    pub frozen: usize,
    /// The top-K residual cells by bracket contribution (widest first).
    pub worst_cells: Vec<SolverBudgetCell>,
    /// The top-K patches by refinement spend (largest first).
    pub top_tasks: Vec<SolverBudgetTask>,
}

/// LP-DEPTH-LIFT-1: the scheduler's landed depth ceiling. This is the value the
/// global residual scheduler shipped with (CT-100); `LOOK_SCHED_MAX_DEPTH`
/// overrides it for measurement and rollout only. With the environment unset the
/// default path consumes exactly this constant, so it is byte-identical.
pub const LANDED_SCHED_MAX_DEPTH: u32 = 12;

/// LP-DEPTH-LIFT-1: the scheduler depth ceiling after the optional
/// `LOOK_SCHED_MAX_DEPTH` override. Only the ceiling constant's source changes:
/// an unset (or unparsable) environment yields [`LANDED_SCHED_MAX_DEPTH`], so the
/// default path is unchanged. The knob never touches the freeze path, the drain
/// logic or any verdict rule; it only bounds how deep a residual may refine.
pub fn sched_max_depth() -> u32 {
    match std::env::var("LOOK_SCHED_MAX_DEPTH") {
        Ok(raw) => raw.trim().parse::<u32>().unwrap_or(LANDED_SCHED_MAX_DEPTH),
        Err(_) => LANDED_SCHED_MAX_DEPTH,
    }
}

/// LP-BUDGET-READ-1: renders one terminal-state attribution as the
/// `solver_budget_diag` line body. Every field is complete at the terminal
/// state; the `worst_cells` and `top_tasks` lists are the bounded top-K, sorted
/// widest/largest first, so the line is deterministic for a fixed run.
///
/// LP-DEPTH-LIFT-1: the line additionally renders `depth_ceil`, the depth
/// ceiling the scheduler actually applied for this terminal state (the per-call
/// option, which the environment override feeds). The census reads it directly
/// so a raised ceiling is visible without re-deriving it from `max_depth`.
pub fn format_solver_budget_diag(diag: &SolverBudgetDiag) -> String {
    let worst = diag
        .worst_cells
        .iter()
        .map(|cell| {
            format!(
                "{{task:{} depth:{} width:{:.17e} lo:{:.17e} hi:{:.17e} u:[{:.17e},{:.17e}] v:[{:.17e},{:.17e}]}}",
                cell.task,
                cell.depth,
                cell.width(),
                cell.lo,
                cell.hi,
                cell.u_lo,
                cell.u_hi,
                cell.v_lo,
                cell.v_hi
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let tasks = diag
        .top_tasks
        .iter()
        .map(|task| {
            format!(
                "{{task:{} refinements:{} frozen_width:{:.17e}}}",
                task.task, task.refinements, task.frozen_width
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "solver_budget_diag kind={} reason={} cells_refined={} max_cells={} max_depth={} depth_ceil={} final_bracket={:.17e} target_width={:.17e} queued={} frozen={} worst_cells=[{}] top_tasks=[{}]",
        diag.kind,
        diag.reason,
        diag.cells_refined,
        diag.max_cells,
        diag.max_depth,
        diag.max_depth,
        diag.final_bracket,
        diag.target_width,
        diag.queued,
        diag.frozen,
        worst,
        tasks
    )
}

/// LP-BUDGET-READ-1: emits one terminal-state attribution on the
/// `LOOK_TRACE`-gated stream. With the trace off this is a strict no-op (no
/// line, no side effect), so the production path is byte-identical.
pub fn emit_solver_budget_diag(diag: &SolverBudgetDiag) {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    look_trace(&format_solver_budget_diag(diag));
}

thread_local! {
    /// Per-call diagnostic counters (the calling thread runs the GIL-released
    /// kernel closure, so a thread-local is the call's own counter).
    pub(crate) static FACTS_CACHE_HITS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    pub(crate) static PATCH_CACHE_HITS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// BO-065: the per-call count of prism conic-ring extractions that took the
    /// rational loft fallback instead of the exact polynomial span arm. Additive
    /// diagnostics only: it never influences any measured fact or artifact.
    pub(crate) static PRISM_CONIC_FALLBACKS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// BO-064 (`L-mixed-routing`): the per-call count of mixed funnel x
    /// canonical pairs whose canonical-product extraction refused
    /// `BooleanProductVolumeUnavailable` and therefore fell back to the
    /// certified funnel's own extraction (`admit_swept_pair`). Additive
    /// diagnostics only: it never influences any measured fact or artifact.
    pub(crate) static MIXED_EXTRACTION_FALLBACKS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// MEM-2 per-subtree memo reuses (judgement 3).
    pub(crate) static BRACKET_CACHE_HITS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    pub(crate) static COUNT_CACHE_HITS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// FHC-G6 per-phase wall-clock accumulators (nanoseconds). Additive
    /// diagnostics only: they never influence any measured fact or artifact.
    pub(crate) static PHASE_SECTION_NS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    pub(crate) static PHASE_LOFT_SURFACE_NS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    pub(crate) static PHASE_PATCH_CERTIFY_NS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    pub(crate) static PHASE_BBOX_NS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    pub(crate) static PHASE_MESH_NS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    pub(crate) static PHASE_STL_WRITE_NS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// CT-220 per-call fold-dispatch stats: the interaction graph's component
    /// and edge counts, the own-volume memo's hits, and the number of
    /// multi-operand Boolean sub-folds actually dispatched. Additive
    /// diagnostics only: they never influence any measured fact.
    static FOLD_COMPONENTS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static FOLD_GRAPH_EDGES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static FOLD_MEMO_HITS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static FOLD_MEMO_REFINES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static FOLD_BOOLEAN_DISPATCHES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// CT-310 per-call co-support admission stats. Additive diagnostics only.
    static FOLD_COSUPPORT_RESOLVED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static FOLD_COSUPPORT_REFUSED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static FOLD_PAIRS_EXITED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// CT-100 per-call global-scheduler stats. Additive diagnostics only: they
    /// never influence any measured fact or artifact.
    static SCHEDULER_REFINEMENTS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static SCHEDULER_GLOBAL_WIDTH: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
    static SCHEDULER_TRACE: std::cell::RefCell<Vec<[f64; 2]>> =
        const { std::cell::RefCell::new(Vec::new()) };
    /// CT-210 per-call hierarchy fast-path stats: retired subtrees, the
    /// patches they cover, and the CT-200 node pairs visited by the
    /// broad-phase descent. Additive diagnostics only.
    static HIER_RETIRED_SUBTREES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static HIER_RETIRED_PATCHES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static HIER_BVH_PAIRS_VISITED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// CT-310: the pair identity and current sound bracket of the most recent
    /// `CoincidentSupportUncertified` admission refusal. `refusal_to_pyerr`
    /// drains it into the typed exception payload; it never influences a
    /// measured value.
    static COSUPPORT_DETAIL: std::cell::RefCell<Option<CoSupportDetail>> =
        const { std::cell::RefCell::new(None) };
    /// MEM-3: the typed detail of the most recent funnel refusal (the carrier
    /// admission consult or the non-convergence early exit) plus the work spent
    /// at the moment of the refusal. `refusal_to_pyerr` drains it into the
    /// typed exception payload's `stage` field; it never influences a measured
    /// value.
    static REFUSAL_DETAIL: std::cell::RefCell<Option<String>> =
        const { std::cell::RefCell::new(None) };
    /// LP-MONO-BUDGET-1: the work counters spent when the current admission
    /// call last hit a budget gate (`refinement` steps and the deepest
    /// subdivision reached). The refusal marshalling drains it into the
    /// `NumericallyUnresolved.spent` (κ) payload so it reports the actual
    /// spend rather than the former hardcoded zero. Additive diagnostics only:
    /// it never influences a measured value.
    static BUDGET_SPENT: std::cell::Cell<Budget> =
        const { std::cell::Cell::new(Budget::new(0, 0, 0)) };
}

/// LP-MONO-BUDGET-1: clears the recorded budget spend at the start of a call.
pub(crate) fn reset_budget_spent() {
    BUDGET_SPENT.with(|cell| cell.set(Budget::new(0, 0, 0)));
}

/// LP-MONO-BUDGET-1: records the work counters spent when a budget gate
/// refused, so the mapped κ payload reports the actual spend. `refinement` is
/// the count of certified refinement steps spent; `depth` is the deepest
/// subdivision reached. Additive diagnostics only.
pub(crate) fn record_budget_spent(refinement: usize, depth: u32) {
    BUDGET_SPENT.with(|cell| {
        cell.set(Budget::new(
            u32::try_from(refinement).unwrap_or(u32::MAX),
            0,
            depth,
        ));
    });
}

/// LP-MONO-BUDGET-1: the work counters spent at the current call's most recent
/// budget gate (zero when no budget gate has fired).
pub fn budget_spent() -> Budget {
    BUDGET_SPENT.with(std::cell::Cell::get)
}

/// CT-310: the pair identity and current sound bracket recorded with a
/// `CoincidentSupportUncertified` refusal (pre-made judgement 2). The bracket
/// is the sound `[lo, hi]` the caller held when the pair was refused.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CoSupportDetail {
    /// The left operand index.
    pub(crate) left_operand: usize,
    /// The left patch index.
    pub(crate) left_patch: usize,
    /// The right operand index.
    pub(crate) right_operand: usize,
    /// The right patch index.
    pub(crate) right_patch: usize,
    /// The current sound lower volume bracket bound.
    pub(crate) bracket_lo: f64,
    /// The current sound upper volume bracket bound.
    pub(crate) bracket_hi: f64,
}

pub(crate) fn reset_cache_counters() {
    FACTS_CACHE_HITS.with(|cell| cell.set(0));
    PATCH_CACHE_HITS.with(|cell| cell.set(0));
    PRISM_CONIC_FALLBACKS.with(|cell| cell.set(0));
    MIXED_EXTRACTION_FALLBACKS.with(|cell| cell.set(0));
    BRACKET_CACHE_HITS.with(|cell| cell.set(0));
    COUNT_CACHE_HITS.with(|cell| cell.set(0));
    membership::reset_cache_stats();
    membership::reset_membership_emit_counters();
    membership::reset_membership_escalation_census();
    membership::reset_region_witness_census();
    membership::reset_flux_reduction_census();
    membership::reset_net_memo_census();
    membership::reset_local_eval_width_census();
    membership::reset_local_eval_width_fold();
    membership::reset_cand_inherit_census();
    membership::reset_cover_work_budget();
    FOLD_COMPONENTS.with(|cell| cell.set(0));
    FOLD_GRAPH_EDGES.with(|cell| cell.set(0));
    FOLD_MEMO_HITS.with(|cell| cell.set(0));
    FOLD_MEMO_REFINES.with(|cell| cell.set(0));
    FOLD_BOOLEAN_DISPATCHES.with(|cell| cell.set(0));
    FOLD_COSUPPORT_RESOLVED.with(|cell| cell.set(0));
    FOLD_COSUPPORT_REFUSED.with(|cell| cell.set(0));
    FOLD_PAIRS_EXITED.with(|cell| cell.set(0));
    SCHEDULER_REFINEMENTS.with(|cell| cell.set(0));
    SCHEDULER_GLOBAL_WIDTH.with(|cell| cell.set(0.0));
    SCHEDULER_TRACE.with(|cell| cell.borrow_mut().clear());
    HIER_RETIRED_SUBTREES.with(|cell| cell.set(0));
    HIER_RETIRED_PATCHES.with(|cell| cell.set(0));
    HIER_BVH_PAIRS_VISITED.with(|cell| cell.set(0));
    COSUPPORT_DETAIL.with(|cell| *cell.borrow_mut() = None);
    REFUSAL_DETAIL.with(|cell| *cell.borrow_mut() = None);
}

/// CT-100: records one boolean-volume certificate's global-scheduler stats into
/// the per-call accumulators the facts record carries.
pub(crate) fn record_scheduler_stats(stats: &SchedulerStats) {
    SCHEDULER_REFINEMENTS.with(|cell| cell.set(cell.get().saturating_add(stats.refinements)));
    SCHEDULER_GLOBAL_WIDTH.with(|cell| cell.set(stats.global_width));
    SCHEDULER_TRACE.with(|cell| cell.borrow_mut().extend_from_slice(&stats.greedy_trace));
}

/// CT-100: the current call's accumulated global-scheduler stats.
pub(crate) fn scheduler_stats() -> SchedulerStats {
    SchedulerStats {
        refinements: SCHEDULER_REFINEMENTS.with(std::cell::Cell::get),
        global_width: SCHEDULER_GLOBAL_WIDTH.with(std::cell::Cell::get),
        greedy_trace: SCHEDULER_TRACE.with(|cell| cell.borrow().clone()),
    }
}

/// CT-210: records one boolean dispatch's hierarchy fast-path stats into the
/// per-call accumulators the facts record carries.
pub(crate) fn record_hierarchy_stats(stats: &HierarchyDispatchStats) {
    HIER_RETIRED_SUBTREES.with(|cell| cell.set(cell.get().saturating_add(stats.retired_subtrees)));
    HIER_RETIRED_PATCHES.with(|cell| cell.set(cell.get().saturating_add(stats.retired_patches)));
    HIER_BVH_PAIRS_VISITED
        .with(|cell| cell.set(cell.get().saturating_add(stats.bvh_pairs_visited)));
}

/// CT-210: the current call's accumulated hierarchy fast-path stats.
pub(crate) fn hierarchy_stats() -> HierarchyDispatchStats {
    HierarchyDispatchStats {
        retired_subtrees: HIER_RETIRED_SUBTREES.with(std::cell::Cell::get),
        retired_patches: HIER_RETIRED_PATCHES.with(std::cell::Cell::get),
        bvh_pairs_visited: HIER_BVH_PAIRS_VISITED.with(std::cell::Cell::get),
    }
}

/// A cheap snapshot of the per-call diagnostic accumulators, taken around one
/// memoizable subtree evaluation so its additive contribution can be stored and
/// replayed on a cache hit. Only the trace length is captured (the trace only
/// grows within a call), never the trace itself.
#[derive(Clone, Copy)]
pub(crate) struct StatsMark {
    /// The fold-dispatch accumulator.
    fold: FoldDispatchStats,
    /// The scheduler refinement accumulator.
    sched_refinements: u64,
    /// The scheduler global width.
    sched_global_width: f64,
    /// The scheduler trace length.
    sched_trace_len: usize,
    /// The hierarchy fast-path accumulator.
    hierarchy: HierarchyDispatchStats,
}

/// Snapshots the per-call diagnostic accumulators.
pub(crate) fn stats_mark() -> StatsMark {
    StatsMark {
        fold: fold_stats(),
        sched_refinements: SCHEDULER_REFINEMENTS.with(std::cell::Cell::get),
        sched_global_width: SCHEDULER_GLOBAL_WIDTH.with(std::cell::Cell::get),
        sched_trace_len: SCHEDULER_TRACE.with(|cell| cell.borrow().len()),
        hierarchy: hierarchy_stats(),
    }
}

/// The componentwise saturating difference of two fold accumulators.
fn sub_fold(after: FoldDispatchStats, before: FoldDispatchStats) -> FoldDispatchStats {
    FoldDispatchStats {
        components: after.components.saturating_sub(before.components),
        graph_edges: after.graph_edges.saturating_sub(before.graph_edges),
        memo_hits: after.memo_hits.saturating_sub(before.memo_hits),
        memo_refines: after.memo_refines.saturating_sub(before.memo_refines),
        boolean_dispatches: after
            .boolean_dispatches
            .saturating_sub(before.boolean_dispatches),
        cosupport_resolved: after
            .cosupport_resolved
            .saturating_sub(before.cosupport_resolved),
        cosupport_refused: after
            .cosupport_refused
            .saturating_sub(before.cosupport_refused),
        pairs_exited: after.pairs_exited.saturating_sub(before.pairs_exited),
    }
}

/// Builds the memo entry of one bracket evaluation: the bracket plus the
/// additive diagnostic delta observed between `before` and `after`.
pub(super) fn bracket_entry(
    bracket: [f64; 2],
    before: StatsMark,
    after: StatsMark,
) -> BracketEntry {
    let hierarchy = HierarchyDispatchStats {
        retired_subtrees: after
            .hierarchy
            .retired_subtrees
            .saturating_sub(before.hierarchy.retired_subtrees),
        retired_patches: after
            .hierarchy
            .retired_patches
            .saturating_sub(before.hierarchy.retired_patches),
        bvh_pairs_visited: after
            .hierarchy
            .bvh_pairs_visited
            .saturating_sub(before.hierarchy.bvh_pairs_visited),
    };
    let sched_refinements = after
        .sched_refinements
        .saturating_sub(before.sched_refinements);
    let touched = after.sched_refinements != before.sched_refinements
        || after.sched_trace_len != before.sched_trace_len
        || after.sched_global_width.to_bits() != before.sched_global_width.to_bits();
    let sched_global_width = if touched {
        Some(after.sched_global_width)
    } else {
        None
    };
    let sched_trace = SCHEDULER_TRACE.with(|cell| {
        cell.borrow()
            .get(before.sched_trace_len..)
            .map(<[[f64; 2]]>::to_vec)
            .unwrap_or_default()
    });
    BracketEntry {
        bracket,
        fold: sub_fold(after.fold, before.fold),
        sched_refinements,
        sched_global_width,
        sched_trace,
        hierarchy,
    }
}

/// Replays one memoized bracket entry's additive diagnostic delta into the
/// per-call accumulators, exactly reproducing the effect of having evaluated
/// the subtree in place (judgement 1).
pub(super) fn replay_bracket_stats(entry: &BracketEntry) {
    FOLD_COMPONENTS.with(|c| c.set(c.get().saturating_add(entry.fold.components)));
    FOLD_GRAPH_EDGES.with(|c| c.set(c.get().saturating_add(entry.fold.graph_edges)));
    FOLD_MEMO_HITS.with(|c| c.set(c.get().saturating_add(entry.fold.memo_hits)));
    FOLD_MEMO_REFINES.with(|c| c.set(c.get().saturating_add(entry.fold.memo_refines)));
    FOLD_BOOLEAN_DISPATCHES.with(|c| c.set(c.get().saturating_add(entry.fold.boolean_dispatches)));
    FOLD_COSUPPORT_RESOLVED.with(|c| c.set(c.get().saturating_add(entry.fold.cosupport_resolved)));
    FOLD_COSUPPORT_REFUSED.with(|c| c.set(c.get().saturating_add(entry.fold.cosupport_refused)));
    FOLD_PAIRS_EXITED.with(|c| c.set(c.get().saturating_add(entry.fold.pairs_exited)));
    HIER_RETIRED_SUBTREES.with(|c| c.set(c.get().saturating_add(entry.hierarchy.retired_subtrees)));
    HIER_RETIRED_PATCHES.with(|c| c.set(c.get().saturating_add(entry.hierarchy.retired_patches)));
    HIER_BVH_PAIRS_VISITED
        .with(|c| c.set(c.get().saturating_add(entry.hierarchy.bvh_pairs_visited)));
    SCHEDULER_REFINEMENTS.with(|c| c.set(c.get().saturating_add(entry.sched_refinements)));
    if let Some(width) = entry.sched_global_width {
        SCHEDULER_GLOBAL_WIDTH.with(|c| c.set(width));
    }
    SCHEDULER_TRACE.with(|c| c.borrow_mut().extend_from_slice(&entry.sched_trace));
}

/// CT-220: records one interaction graph's component and edge counts.
pub(crate) fn record_fold_graph(components: usize, edges: usize) {
    FOLD_COMPONENTS.with(|cell| cell.set(cell.get().saturating_add(components as u64)));
    FOLD_GRAPH_EDGES.with(|cell| cell.set(cell.get().saturating_add(edges as u64)));
}

/// CT-220: counts one multi-operand Boolean sub-fold dispatch.
pub(crate) fn record_boolean_dispatch() {
    FOLD_BOOLEAN_DISPATCHES.with(|cell| cell.set(cell.get().saturating_add(1)));
}

/// CT-220: counts one own-volume memo reuse.
pub(crate) fn record_memo_hit() {
    FOLD_MEMO_HITS.with(|cell| cell.set(cell.get().saturating_add(1)));
}

/// CT-310: records one dispatch's co-support admission outcome: the number of
/// `Resolved` pairs, the number of `Unknown` refusals, and the number of
/// patches that exited the refinement queue.
pub(crate) fn record_cosupport_admission(resolved: u64, refused: u64, exited: u64) {
    FOLD_COSUPPORT_RESOLVED.with(|cell| cell.set(cell.get().saturating_add(resolved)));
    FOLD_COSUPPORT_REFUSED.with(|cell| cell.set(cell.get().saturating_add(refused)));
    FOLD_PAIRS_EXITED.with(|cell| cell.set(cell.get().saturating_add(exited)));
}

/// CT-310: records the pair identity and current sound bracket of one
/// `CoincidentSupportUncertified` admission refusal. The detail is drained into
/// the typed exception payload by [`refusal_to_pyerr`].
pub(crate) fn record_cosupport_refusal(
    left_operand: usize,
    left_patch: usize,
    right_operand: usize,
    right_patch: usize,
    bracket: [f64; 2],
) {
    COSUPPORT_DETAIL.with(|cell| {
        *cell.borrow_mut() = Some(CoSupportDetail {
            left_operand,
            left_patch,
            right_operand,
            right_patch,
            bracket_lo: bracket[0],
            bracket_hi: bracket[1],
        });
    });
}

/// CT-310: drains the recorded co-support refusal detail, if any.
pub(crate) fn take_cosupport_detail() -> Option<CoSupportDetail> {
    COSUPPORT_DETAIL.with(|cell| cell.borrow_mut().take())
}

/// MEM-3: records the typed detail of the funnel refusal currently in flight
/// (the carrier admission consult or the non-convergence early exit).
pub(crate) fn set_refusal_detail(detail: String) {
    REFUSAL_DETAIL.with(|cell| *cell.borrow_mut() = Some(detail));
}

/// MEM-3: drains the recorded funnel refusal detail, if any.
pub(crate) fn take_refusal_detail() -> Option<String> {
    REFUSAL_DETAIL.with(|cell| cell.borrow_mut().take())
}

/// CT-220: the current call's fold-dispatch stats.
pub(crate) fn fold_stats() -> FoldDispatchStats {
    FoldDispatchStats {
        components: FOLD_COMPONENTS.with(std::cell::Cell::get),
        graph_edges: FOLD_GRAPH_EDGES.with(std::cell::Cell::get),
        memo_hits: FOLD_MEMO_HITS.with(std::cell::Cell::get),
        memo_refines: FOLD_MEMO_REFINES.with(std::cell::Cell::get),
        boolean_dispatches: FOLD_BOOLEAN_DISPATCHES.with(std::cell::Cell::get),
        cosupport_resolved: FOLD_COSUPPORT_RESOLVED.with(std::cell::Cell::get),
        cosupport_refused: FOLD_COSUPPORT_REFUSED.with(std::cell::Cell::get),
        pairs_exited: FOLD_PAIRS_EXITED.with(std::cell::Cell::get),
    }
}

/// FHC-G6: clears the per-call phase accumulators.
pub(crate) fn reset_phase_timers() {
    for cell in [
        &PHASE_SECTION_NS,
        &PHASE_LOFT_SURFACE_NS,
        &PHASE_PATCH_CERTIFY_NS,
        &PHASE_BBOX_NS,
        &PHASE_MESH_NS,
        &PHASE_STL_WRITE_NS,
    ] {
        cell.with(|c| c.set(0));
    }
}

/// FHC-G6: adds one completed phase interval to its accumulator.
pub(crate) fn add_phase(
    cell: &'static std::thread::LocalKey<std::cell::Cell<u64>>,
    started: std::time::Instant,
) {
    let ns = started.elapsed().as_nanos().min(u64::MAX as u128) as u64;
    cell.with(|c| c.set(c.get().saturating_add(ns)));
}

/// FHC-G6: the accumulated milliseconds of one phase for the current call.
pub(crate) fn phase_ms(cell: &'static std::thread::LocalKey<std::cell::Cell<u64>>) -> f64 {
    cell.with(std::cell::Cell::get) as f64 / 1.0e6
}

pub(crate) fn facts_cache_hit_count() -> u64 {
    FACTS_CACHE_HITS.with(std::cell::Cell::get)
}

pub(crate) fn patch_cache_hit_count() -> u64 {
    PATCH_CACHE_HITS.with(std::cell::Cell::get)
}

/// BO-065 (`L-prism-conic`): the number of prism conic-ring extractions the
/// current thread routed through the rational loft fallback. The observable of
/// the routing fix: a plain polygon prism never increments it.
#[allow(dead_code)]
pub fn prism_conic_fallbacks() -> u64 {
    PRISM_CONIC_FALLBACKS.with(std::cell::Cell::get)
}

/// BO-065: resets the current thread's prism conic-fallback counter (tests and
/// reuse).
#[allow(dead_code)]
pub fn reset_prism_conic_fallbacks() {
    PRISM_CONIC_FALLBACKS.with(|cell| cell.set(0));
}

/// BO-064 (`L-mixed-routing`): the number of mixed funnel x canonical pairs the
/// current thread routed to the certified funnel after the canonical-product
/// extraction refused `BooleanProductVolumeUnavailable`. The observable of the
/// routing fix: a mixed pair the canonical product can extract never increments
/// it.
#[allow(dead_code)]
pub fn mixed_extraction_fallbacks() -> u64 {
    MIXED_EXTRACTION_FALLBACKS.with(std::cell::Cell::get)
}

/// BO-064: resets the current thread's mixed-extraction-fallback counter (tests
/// and reuse).
#[allow(dead_code)]
pub fn reset_mixed_extraction_fallbacks() {
    MIXED_EXTRACTION_FALLBACKS.with(|cell| cell.set(0));
}

pub(crate) fn bracket_cache_hit_count() -> u64 {
    BRACKET_CACHE_HITS.with(std::cell::Cell::get)
}

pub(crate) fn count_cache_hit_count() -> u64 {
    COUNT_CACHE_HITS.with(std::cell::Cell::get)
}

/// The current number of retained per-subtree bracket memo entries.
pub(crate) fn bracket_cache_entries() -> u64 {
    lock_memo(bracket_memo()).len() as u64
}

/// The current number of retained per-subtree count/bbox memo entries.
pub(crate) fn count_cache_entries() -> u64 {
    lock_memo(count_memo()).len() as u64
}

/// FUSE-OBS-1: the `LOOK_TRACE`-gated grouped-fuse observation seam. One line
/// per grouped fuse execution carrying the client guard's own arithmetic
/// (`_fuse_proud`: `_n_faces(fused) < before + len(tools)`) onto the real row,
/// so the §4 census and the guard can be reconciled without a debugger.
///
/// INSTRUMENTATION ONLY. It is called once from [`fuse_nary`]; with
/// `LOOK_TRACE` unset it returns before touching the realized-result memo, and
/// even with the trace on it only reads its operands. The fuse's inputs,
/// outputs, ordering and refusals are untouched.
///
/// `base_faces` / `fused_faces` are the kernel solid face counts of the
/// operands' BO-060 realized result when one is recorded for the node, else
/// `-1` (unavailable); `faces_added = fused_faces - base_faces` (or `-1` when
/// either is unavailable); `expected_min_added = tools`. Per tool, `faces=` is
/// the tool's own count (or `-1`) and `tool_bbox` is the certified world AABB.
/// Two bbox relations are rendered: the packet's `base_bbox_inside_tool_bbox`
/// and `tool_bbox_inside_base_bbox` (the buried-tool predicate §4's attribution
/// reads), so the proud-vs-buried evidence is unambiguous.
pub(super) fn emit_fuse_obs_diag(
    base: &TreeNode,
    tools: &[TreeNode],
    fused: &TreeNode,
    envelopes: &[ToolEnvelope],
    resolved_base: Option<FuseResolvedBase>,
) {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    // BO-072: the base resolves through the BO-060 realized-result memo FIRST.
    // On a hit the recorded result's own (already world-placed per BO-070) face
    // count and bbox are the base's facts; on a miss the raw operand's
    // description stands byte-identically.
    let base_faces = resolved_base
        .map(|resolved| resolved.faces)
        .or_else(|| fuse_obs_faces(base));
    let fused_faces = fuse_obs_faces(fused);
    let base_bbox = resolved_base
        .map(|resolved| resolved.bbox)
        .or_else(|| node_world_bbox(base).ok());
    let mut line = format!(
        "fuse_obs_diag base_faces={} tools={}",
        fuse_obs_face_field(base_faces),
        tools.len()
    );
    for (index, tool) in tools.iter().enumerate() {
        let label = fuse_obs_label(tool);
        let tool_bbox = envelopes
            .get(index)
            .map(|envelope| [envelope.min, envelope.max]);
        let (base_inside_tool, tool_inside_base, bbox_text) = match tool_bbox {
            Some(b) => {
                let text = format!(
                    "[{},{},{},{},{},{}]",
                    b[0][0], b[0][1], b[0][2], b[1][0], b[1][1], b[1][2]
                );
                match base_bbox {
                    Some(base_b) => (
                        fuse_obs_bbox_inside(&base_b, &b),
                        fuse_obs_bbox_inside(&b, &base_b),
                        text,
                    ),
                    None => (false, false, text),
                }
            }
            None => (false, false, "[]".to_string()),
        };
        line.push_str(&format!(
            " tool[{index}]: label={label} faces={} base_bbox_inside_tool_bbox={base_inside_tool} tool_bbox_inside_base_bbox={tool_inside_base} tool_bbox={bbox_text}",
            fuse_obs_face_field(fuse_obs_faces(tool))
        ));
    }
    let faces_added = match (base_faces, fused_faces) {
        (Some(before), Some(after)) => (after as i64 - before as i64).to_string(),
        _ => "-1".to_string(),
    };
    line.push_str(&format!(
        " fused_faces={} faces_added={} expected_min_added={} consumed_realized_base={}",
        fuse_obs_face_field(fused_faces),
        faces_added,
        tools.len(),
        resolved_base.is_some()
    ));
    look_trace(&line);
}

/// FUSE-OBS-1: whether the closed world AABB `inner` lies inside `outer`.
fn fuse_obs_bbox_inside(inner: &[[f64; 3]; 2], outer: &[[f64; 3]; 2]) -> bool {
    (0..3).all(|axis| inner[0][axis] >= outer[0][axis] && inner[1][axis] <= outer[1][axis])
}

/// FUSE-OBS-1: the recorded label of an operand node (`"unlabeled"` when none is
/// recorded; op nodes carry no label).
fn fuse_obs_label(node: &TreeNode) -> &str {
    match node {
        TreeNode::Part { part } => part.label.as_deref().unwrap_or("unlabeled"),
        TreeNode::Group { label, .. } => label.as_deref().unwrap_or("unlabeled"),
        _ => "unlabeled",
    }
}

/// FUSE-OBS-1: renders an optional face count (`-1` when unavailable).
fn fuse_obs_face_field(faces: Option<usize>) -> String {
    faces.map_or_else(|| "-1".to_string(), |count| count.to_string())
}

/// FUSE-OBS-1: the face count of a node's realized result (the BO-060 memo's
/// canonical solid), or `None` when no result is recorded for the node.
#[cfg(not(test))]
fn fuse_obs_faces(node: &TreeNode) -> Option<usize> {
    realized_result_of(node).map(|geometry| result_facts(&geometry).faces)
}

/// FUSE-OBS-1: the realized-result memo is compiled out under `cfg(test)`, so no
/// face count is reachable there.
#[cfg(test)]
fn fuse_obs_faces(_node: &TreeNode) -> Option<usize> {
    None
}

/// Whether a boolean node is a multi-operand fold (a depth-2+ chain): the
/// depth-1 pair keeps the landed pairwise product path bit-for-bit, and only
/// the chained composition dispatches through the MONO-9 fold evaluator.
pub(crate) fn look_trace(msg: &str) {
    // LP-E5-PAIR-CENSUS-PAR: while a candidate pair body runs, its thread owns a
    // capture buffer and every trace line is appended there instead of the
    // process stream. The census flushes the per-pair buffers in candidate
    // order after the parallel collect, which reproduces the serial byte order.
    if PAIR_TRACE.with(|slot| {
        if let Some(buffer) = slot.borrow_mut().as_mut() {
            buffer.push(msg.to_string());
            true
        } else {
            false
        }
    }) {
        return;
    }
    if std::env::var_os("LOOK_TRACE").is_some() {
        eprintln!("[trace] {msg}");
    }
}

/// TOPO-PROBE-1: the process-global probe flag. Checked once at first use into
/// a process-global and read from there by every probe site. With the flag off
/// the production path is unchanged (side-channel emission only).
pub fn topo_probe_enabled() -> bool {
    static TOPO_PROBE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TOPO_PROBE.get_or_init(|| std::env::var_os("TOPO_PROBE").is_some())
}

/// TOPO-PROBE-3 A1: one refusal-decision firing on the admission/containment
/// path. Flag-gated, side-channel only: with `TOPO_PROBE` off this is a single
/// cached-bool branch and emits nothing, so production behavior is unchanged.
/// The line is ASCII and deterministic; no wall clock enters it.
pub fn topo_probe_record_site(
    site: &str,
    verb: &str,
    carrier: &str,
    predicate: &str,
    witness: &str,
) {
    if !topo_probe_enabled() {
        return;
    }
    eprintln!(
        "[topo_probe3] site={site} verb={verb} carrier={carrier} predicate={predicate} witness={witness}"
    );
}

/// TOPO-PROBE-1: the output directory the production dump writes into
/// (`TOPO_PROBE_OUT`). `None` disables the dump even with the flag on.
pub(crate) fn topo_probe_out_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("TOPO_PROBE_OUT").map(std::path::PathBuf::from)
}

/// TOPO-PROBE-1: writes one row set in the probe's ASCII whitespace-token
/// format (the probe test owns the reader, so no serde edge is added). The
/// first line is the row count; each row begins with `<nrows> <ncols>
/// <orientation>` followed by `nrows*ncols` lines `ax ay az w`.
pub(crate) fn topo_probe_write_rows(
    path: &std::path::Path,
    rows: &[crate::python::binding::VolumeRow],
) {
    let mut out = String::new();
    out.push_str(&format!("{}\n", rows.len()));
    for row in rows {
        let ncols = row.numerator.first().map_or(0, Vec::len);
        out.push_str(&format!(
            "{} {} {:.17e}\n",
            row.numerator.len(),
            ncols,
            row.orientation
        ));
        for (i, num_row) in row.numerator.iter().enumerate() {
            let weight_row = row.weights.get(i);
            for (j, a) in num_row.iter().enumerate() {
                let w = weight_row.and_then(|r| r.get(j)).copied().unwrap_or(1.0);
                out.push_str(&format!(
                    "{:.17e} {:.17e} {:.17e} {:.17e}\n",
                    a[0], a[1], a[2], w
                ));
            }
        }
    }
    let _ = std::fs::write(path, out);
}

/// TOPO-PROBE-1: writes the canonical candidate list with the production
/// admission decision per candidate: `candidate index_a index_b
/// ranges_separate sigma admitted`.
pub(crate) fn topo_probe_write_candidates(
    path: &std::path::Path,
    records: &[(u64, u64, bool, f64, bool)],
) {
    let mut out = String::new();
    out.push_str(&format!("{}\n", records.len()));
    for (candidate, (index_a, index_b, separate, sigma, admitted)) in records.iter().enumerate() {
        out.push_str(&format!(
            "{} {} {} {} {:.17e} {}\n",
            candidate, index_a, index_b, *separate as u8, sigma, *admitted as u8
        ));
    }
    let _ = std::fs::write(path, out);
}

// ISLAND: kept for the production census drive; `pair_projection_census_body`
// (`cfg(not(test))`, so absent from the test-built probe) is its caller.
// planned: none.
/// TOPO-PROBE-2 D4: one routing line per seed leaf (diagnostic only, behind the
/// probe flag). It records the candidate, the leaf ordinal and the consumer that
/// handled the leaf. It never feeds back into the pipeline.
pub fn topo_probe_record_leaf(candidate: usize, leaf: usize, consumer: &str) {
    // TOPO-S1-DODGE (G3): the D4 routing provenance line is permanent and
    // LOOK_TRACE-gated (it emits side-channel provenance only and never feeds
    // back into the pipeline). The CSV dump below remains TOPO_PROBE-gated.
    look_trace(&format!(
        "topo_route candidate={candidate} leaf={leaf} consumer={consumer}"
    ));
    if !topo_probe_enabled() {
        return;
    }
    use std::io::Write;
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let Some(dir) = topo_probe_out_dir() else {
        return;
    };
    let path = dir.join("d4_routing.csv");
    let _guard = LOCK.lock();
    let header = !path.exists();
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        if header {
            let _ = f.write_all(b"candidate,leaf,consumer\n");
        }
        let _ = writeln!(f, "{candidate},{leaf},{consumer}");
    }
}

thread_local! {
    /// LP-E5-PAIR-CENSUS-PAR: the active per-pair `LOOK_TRACE` capture buffer.
    /// `Some` only for the duration of one candidate pair body on its rayon
    /// worker thread; `emit_stage` and `look_trace` append to it. The census
    /// takes it after the body and flushes the lines in candidate order.
    pub(crate) static PAIR_TRACE: std::cell::RefCell<Option<Vec<String>>> =
        const { std::cell::RefCell::new(None) };
}

thread_local! {
    /// BC-076: the calling thread's tree-walk routing counters (the observable
    /// the wiring tests report). Thread-local so parallel walks never interleave.
    static TREE_WALK_STATS: std::cell::Cell<TreeWalkStats> =
        const { std::cell::Cell::new(TreeWalkStats::ZERO) };
}

/// BC-076: the tree-walk's routing counters, the observable of the wiring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TreeWalkStats {
    /// Depth-1 canonical pairs routed through the C2 policy entry.
    pub policy_executions: u32,
    /// Grouped n-ary fuses routed through `fuse_nary` (one grouped execution).
    pub grouped_fuse_executions: u32,
    /// Chains routed through `boolean_chain`.
    pub chain_executions: u32,
    /// Chain steps recorded across every `boolean_chain` call.
    pub chain_steps: u32,
    /// BO-061 L2 observable: the number of boolean volume facts answered
    /// from the operands' own constructive priors on the generation path
    /// (fold / swept / mixed cells), never by invoking the certified
    /// membership funnel. Monotone per probe.
    pub probe_volume_skips: u32,
}

impl TreeWalkStats {
    /// The all-zero stats (the thread-local initial value).
    pub const ZERO: Self = Self {
        policy_executions: 0,
        grouped_fuse_executions: 0,
        chain_executions: 0,
        chain_steps: 0,
        probe_volume_skips: 0,
    };
}

/// BC-076: resets the calling thread's tree-walk counters (tests and reuse).
pub fn reset_tree_walk_stats() {
    TREE_WALK_STATS.with(|slot| slot.set(TreeWalkStats::ZERO));
}

/// BC-076: the calling thread's tree-walk counters.
pub fn tree_walk_stats() -> TreeWalkStats {
    TREE_WALK_STATS.with(|slot| slot.get())
}

pub(crate) fn record_tree_walk(f: impl FnOnce(&mut TreeWalkStats)) {
    TREE_WALK_STATS.with(|slot| {
        let mut stats = slot.get();
        f(&mut stats);
        slot.set(stats);
    });
}
