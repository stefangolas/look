# WORK PACKET LP-BUDGET-READ-1 - attribute the monocoque SOLVER_BUDGET terminal gate: which cells burn the flux scheduler's refinement budget, and is the allowance honest

Status: **READY** (authored 2026-10-04 at HEAD 4eabc836). Class: survey
(attribution-only; NO fix). Evidence: CENSUS-8-MONOCOQUE (filed): the
row's contact stages are clean (123 certified, 36+2 refused, 202 exit
seeds) and the row refuses ONLY at `deviation_uncertified` - statically
the SOLVER_BUDGET marshalling of `BudgetExceeded |
RefinementBudgetExceeded | RationalFluxInconclusive` (bd_bridge.rs
~8770, stage tag via `boolean_volume_refusal_stage` = SOLVER_BUDGET).
The global residual scheduler (`integrate_patches_global`, the
best-first queue with global bracket target W, Theorems 25/27) drains
or exhausts its budget. WHICH cells burn it, and whether the allowance
is honestly sized, is unknown.

## Design (pre-made; the worker churns)

1. **Instrument the scheduler's terminal state.** On the
   budget-exhaustion return path: emit `[trace] solver_budget_diag
   kind=<which of the three> cells_refined=<n> final_bracket=<w>
   target_width=<t> worst_cells=[...]` - the per-cell refinement counts
   and per-cell bracket contributions at exhaustion (the queue's cell
   identities: patch index + cell address), the top-K cells by
   refinement spend and by bracket contribution. The scheduler's
   existing trace/counter machinery (SCHEDULER_TRACE, the `refine`
   lines, `gate_budget_diag`) is the substrate - extend, do not
   duplicate.
2. **Attribute.** One instrumented driver run of f1/monocoque
   (LOOK_TRACE=1). RESULT notes answer, from the diag:
   (a) which of the three refusal kinds fires;
   (b) how many cells exhaust vs drain;
   (c) the worst cells' refinement counts and their bracket
   contributions - is the budget spent on a FEW hard cells or spread;
   (d) the final bracket vs target_width - how far away is closure
   (a factor, not a vibe);
   (e) whether the spent budget bought bracket shrinkage (honest work)
   or stalled (enclosure-width-bound - in which case the point-form/
   width program's remaining 277M box evaluations and the oriented-slab
   ideas become correctness work, and the packet says so).
3. **The decision brief (no fix).** The notes end with one of: (i) the
   allowance is mis-sized relative to the landed budget-sizing constants
   (TOPO-GATE-BUDGETS: L_0, L_1, J-hat) - a sizing fix packet;
   (ii) honest exhaustion on identified hard cells - the fix is
   enclosure tightening (booked from the width program) or a typed
   partial result; (iii) the refusal kind is RationalFluxInconclusive -
   the rational-tail route (L5-backed) is the blocker, escalate to the
   owner. The orchestrator books from the brief.
4. **Scope guard.** INSTRUMENTATION ONLY: the scheduler's decisions,
   budgets and verdicts unchanged; trace-off no-op; byte-identical
   outputs. vendor/truck untouched.

## Cost model

One instrumented run (~2-5 min warm). Falsifier: the diag's cell count
and bracket numbers are complete at the exhaustion return (asserted:
the diag renders exactly on the three refusal paths).

## Pass criterion

The diag landed + the attribution complete (a)-(e) + the decision brief
named + determinism + byte-identity.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_budget_read1.rs`: (i) a constructed exhaustion
   renders the diag with complete fields; (ii) each of the three
   refusal kinds renders its kind tag; (iii) trace-off no-op;
   (iv) determinism.
3. The instrumented run filed to `probe_out/budget_read1/`.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-BUDGET-READ-1
contract:    [LP-BUDGET-READ-1]
class:       survey
crates:      [truck123d]
needs:       []
depends_on:  []
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_budget_read1.rs
  - probe_out/budget_read1/
  - loop/results/LP-BUDGET-READ-1.json
read_allow:
  - loop/results/CENSUS-8-MONOCOQUE.json
  - loop/scripts/census_row_driver.py
tests_required: [truck123d/tests/lp_budget_read1.rs]
anchors:
  - {id: G1, min: 1, cmd: "grep -cE 'fn integrate_patches_global' truck123d/src/bd_bridge.rs"}
  - {id: G2, min: 1, cmd: "grep -cE 'RefinementBudgetExceeded' truck123d/src/bd_bridge.rs"}
  - {id: G3, min: 1, cmd: "grep -cE 'fn boolean_volume_refusal_stage' truck123d/src/bd_bridge.rs"}
budget:      {turns: 14, ctx_tokens: 75000}
```
