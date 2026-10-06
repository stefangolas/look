# WORK PACKET LP-DEPTH-LIFT-1 - lift the scheduler's depth ceiling: the computed fix for monocoque's terminal gate (12,218 frozen cells at depth 12, bracket ratio 31.5x, 3-5 levels close it inside the untouched count allowance)

Status: **READY** (authored 2026-10-05 at HEAD e17619ec). Class: design
(the computed fix for the SOLVER_BUDGET gate; LP-BUDGET-READ-1's brief,
decision branch (i)-adjacent: a policy-constant change with computed
headroom, NOT an experiment - the diag numbers decide it). Evidence:
`solver_budget_diag` (probe_out/budget_read1/): kind=
refinement_budget_exceeded, reason=**drained** (queued=0), 12,218
residuals frozen at max_depth=12, cells_refined=29,874 = 2.99% of
max_cells=1e6, final_bracket=1.2646e6 vs target_width=4.0138e4
(ratio 31.5x). The worst frozen cells carry one-signed straddle
brackets (~300 each) on the trim - the trimming-straddle population.
Straddle-cell width halves-or-better per level (the cell area quarters;
the perimeter-scaling bound halves), so 3-5 levels (depth 12 -> 15-17)
close the 31.5x, at ~4-32x frozen-cell growth (100k-400k cells) -
inside the untouched count allowance.

## Design (pre-made; the worker churns)

1. **The lift.** The scheduler's depth ceiling becomes
   env-overridable (`LOOK_SCHED_MAX_DEPTH`, default UNCHANGED = the
   landed 12) and the monocoque-class rows exercise it via the census
   driver env. The default-path behavior is byte-identical with the env
   unset (the knob is measurement/rollout infrastructure, the
   LOOK_FLUX_ARM precedent). The frozen-cell freeze path, the drain
   logic, and every verdict rule are UNTOUCHED - only the ceiling
   constant's source changes.
2. **The prediction instrumentation.** The landed
   `solver_budget_diag` gains `depth_ceil` and, at the drain return,
   the frozen-population count at the new ceiling - so the census run
   either confirms the halving model (frozen cells ~4x per level,
   bracket ~1/2-1/4 per level) or records the deviation.
3. **The validation run (the worker runs it).** f1/monocoque, one
   driver run, `LOOK_SCHED_MAX_DEPTH=16`, ceiling 1800s: the row is
   EXPECTED to construct (verdict != refused at SOLVER_BUDGET) with
   cells_refined in the 100k-800k band. If it still refuses drained at
   depth 16, the halving model is wrong at the tail - file the
   histogram and STOP (the escalation is the curve-flux wave brought
   forward, not more ceiling).
4. **Scope guard.** The scheduler's ordering, bracket algebra, freeze
   semantics and every decision path are unchanged. The depth ceiling
   is the ONLY behavior-affecting change, and only under the env.
   vendor/truck untouched. Byte-identity with the env unset.

## Cost model

Computed, not estimated: ratio 31.5x at ~1/2-1/4 bracket shrink per
level => 3-5 levels; frozen cells 12,218 x 4-32 => 100k-400k. The
falsifier: the validation run's own counters (cells_refined, frozen
count, final verdict). If the run constructs, monocoque's terminal
gate is CLOSED and census 9 reads the full row.

## Pass criterion

The env knob landed + the diag extended + the validation run filed
with its verdict + byte-identity with the env unset + determinism
(two runs where the row constructs; the existing two-run bar applies
to the counters).

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_depth_lift1.rs`: (i) the env parsed/unset
   behavior (default byte-identical); (ii) a constructed case freezes
   at the env-raised ceiling and not before; (iii) the diag renders
   depth_ceil; (iv) determinism.
3. The validation run filed to `probe_out/depth_lift1/`.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-DEPTH-LIFT-1
contract:    [LP-DEPTH-LIFT-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-BUDGET-READ-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_depth_lift1.rs
  - probe_out/depth_lift1/
  - loop/results/LP-DEPTH-LIFT-1.json
read_allow:
  - probe_out/budget_read1/solver_budget_diag.txt
  - loop/results/CENSUS-8-MONOCOQUE.json
  - loop/scripts/census_row_driver.py
tests_required: [truck123d/tests/lp_depth_lift1.rs]
anchors:
  - {id: H1, min: 1, cmd: "grep -cE 'fn integrate_patches_global' truck123d/src/bd_bridge.rs"}
  - {id: H2, min: 1, cmd: "grep -cE 'solver_budget_diag' truck123d/src/bd_bridge.rs"}
  - {id: H3, min: 1, cmd: "grep -cE 'max_depth' truck123d/src/bd_bridge.rs"}
budget:      {turns: 16, ctx_tokens: 80000}
```
