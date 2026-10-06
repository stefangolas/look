# WORK PACKET LP-CURVEFLUX-WIRE-1 - wire the certified curve-flux into the production flux scheduler behind an A/B knob: monocoque's constructed path

Status: **READY** (authored 2026-10-05 at HEAD 16d4bfec). Class: design
(the follow-on the CURVEFLUX-1 packet deferred; monocoque's terminal
gate closes through this). Evidence: the curve-flux core is landed
(`curve_flux_panels`/`curve_flux_integral`, the Green reduction exact
in double-double, the Stokes swap bound, fixtures 8-0 incl. the
convergence ladder); the SOLVER_BUDGET attribution proved the
scheduler's cost is the straddle-cell population (12,218 frozen at
depth 12; the depth lift falsified at 9x remaining with 1.46x cells
per 1.37x width per level).

## Design (pre-made; the worker churns)

1. **The wiring.** In the global residual scheduler's patch processing
   (`integrate_patches_global`): when a patch task's residual set is
   bounded by certified contact curves (the slab-chain output), the
   scheduler may compute that patch's flux contribution through
   `curve_flux_panels` + `curve_flux_integral` INSTEAD of refining
   straddle cells. The gate: `LOOK_CURVE_FLUX=1` (the A/B knob
   precedent; unset = the landed path byte-identical). The line
   integral's certified bracket (value ± swap-bound) enters the SAME
   bracket accumulator with its proof attached - the scheduler's
   bracket algebra accepts it as a leaf contribution whose width is
   the swap bound, NOT a refinement target.
2. **The eligibility rule (pre-made).** A patch task is curve-flux
   eligible iff: every contact component bounding the patch's trim is
   certified (the slab chain closed it), the pair's patches are
   unit-weight polynomial (this packet's scope), and the component's
   projected (u,v) boundary is a closed loop or terminates on patch
   edges (the terminal-panel case the core handles). Non-eligible
   tasks keep the landed cell path - the two paths coexist per task.
3. **The validation run (the worker runs it).** f1/monocoque,
   LOOK_CURVE_FLUX=1, ceiling 1800s: EXPECTED - the row CONSTRUCTS
   (verdict != refused) with the straddle-cell population collapsed
   (the solver_budget_diag's frozen count near zero for eligible
   tasks) and the wall at or below the depth-12 baseline. The volume
   must match the depth-12 run's certified bracket (the two paths
   compute the same certified quantity - overlapping brackets
   asserted). If the row still refuses: file the diag and STOP (the
   escalation is the eligibility rule's scope, not more wiring).
4. **Scope guard.** The landed cell path is the DEFAULT (env unset =
   byte-identical). The curve-flux path never weakens a bracket: its
   contribution carries the swap bound as its width. The eligibility
   rule is conservative (only fully-certified components). No atlas
   changes beyond the entry call; vendor/truck untouched.

## Cost model

The straddle population (12,218 frozen cells, ~55s serial membership)
is replaced by panel counts (~L/panel-length x a constant). The
falsifier: the validation run's verdict + the frozen-count collapse +
the volume bracket agreement.

## Pass criterion

The wiring landed + the A/B clean (unset byte-identical) + the
validation run constructs monocoque with bracket agreement + the
non-eligible paths byte-identical + determinism (two runs).

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_curveflux_wire1.rs`: (i) the eligibility rule
   accepts/rejects constructed tasks per its three conditions;
   (ii) the knob unset = the landed path byte-identical; (iii) the
   line-integral bracket enters the accumulator with its width;
   (iv) determinism.
3. The validation run filed to `probe_out/curveflux_wire1/`.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-CURVEFLUX-WIRE-1
contract:    [LP-CURVEFLUX-WIRE-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-CURVEFLUX-1, LP-BBOX-CARRIER-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/curve_flux.rs
  - truck123d/tests/lp_curveflux_wire1.rs
  - probe_out/curveflux_wire1/
  - loop/results/LP-CURVEFLUX-WIRE-1.json
read_allow:
  - loop/results/LP-CURVEFLUX-1.json
  - probe_out/budget_read1/solver_budget_diag.txt
  - loop/scripts/census_row_driver.py
tests_required: [truck123d/tests/lp_curveflux_wire1.rs]
anchors:
  - {id: W1, min: 1, cmd: "grep -cE 'fn curve_flux_panels' truck123d/src/atlas/curve_flux.rs"}
  - {id: W2, min: 1, cmd: "grep -cE 'fn integrate_patches_global' truck123d/src/bd_bridge.rs"}
budget:      {turns: 22, ctx_tokens: 110000}
```
