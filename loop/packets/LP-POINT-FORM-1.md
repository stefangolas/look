# WORK PACKET LP-POINT-FORM-1 - the point-form fast path for degenerate-box enclosure evaluations (the width histogram's #1 lever), attribution-first

Status: **READY** (authored 2026-10-04 at HEAD d642e9bf). Class: design
(attribution-first + scoped fast path; the perf chain's top ranked
lever). Evidence: LP-WIDTH-FOLD-1's folded width census (the
discriminator-confirmed instrument, 1,017,696,093 samples on
f1/monocoque): 91.6% of recorded enclosure widths are EXACT ZERO -
point-like queries - while the recording sites
(`restricted_patch_range` / `restricted_patch_derivative_u/v`) pay the
FULL box-machinery cost for them: 1-ULP outward cell -> complete
two-sided de Casteljau restriction -> convex hull -> epsilon widening.
A degenerate box's enclosure is mathematically a point value; the
restriction machinery exists to bound a RANGE. The RIP campaign's ~33%
blossom + ~22-28% allocation shares live in exactly this machinery.

## Design (pre-made; the worker churns)

1. **Attribution first (the NETSHAPE discipline).** Extend the width
   recorder with per-site sub-counters (range / derivative-u /
   derivative-v / hessian, and within range: degenerate-cell vs
   non-degenerate) so the 1.02B-sample population is attributable to
   call sites. Re-run the scoped monocoque census and record the split
   in RESULT notes. The fast path below targets the degenerate-cell
   population the attribution names; if the attribution falsifies the
   premise (the zero-width samples are NOT degenerate-cell traffic),
   STOP and report - do not build the fast path.
2. **The point-form fast path.** In the restricted-route entry points:
   when the queried cell is degenerate (a 1-ULP outward cell of a point
   query - the `outward_cell` widening of a degenerate interval), skip
   the restriction+hull entirely and return the DIRECT point evaluation
   widened by a certified bound: `point ± (extraction_epsilon(levels, M)
   + hw_box * D_max)` where `D_max` is a cheap certified derivative
   bound (the landed coefficient-difference bound `factor * (b - a)`
   from `derivative_range_u`'s construction, or the root-magnitude
   constant - pre-make the choice, state its soundness in the comment).
   Soundness bar: the returned interval must CONTAIN the true range of
   the patch over the outward cell (the point value + the cell's own
   extent term + the restriction rounding term) - widen outward at both
   ends per the landed discipline. The derivative and hessian entries
   get the same treatment (their degenerate-box values are the point
   derivatives; the landed quotient/derivative machinery's point forms
   exist - `patch_eval`, the point derivative paths).
3. **Where it applies.** The degenerate-cell test keys on the OUTWARD
   cell (width <= 1-2 ULP), not on exact width zero - the production
   callers (`point_box`, the certification's midpoint evaluations) pass
   1-ULP-widened cells. The memo consult path (`control_range` etc.)
   is OUT OF SCOPE for the fast path itself but the attribution reports
   its degenerate share; if it is significant, that is a FOLLOW-UP
   packet, not scope creep here.
4. **Scope guard.** The certification chain is FROZEN: the fast path
   changes only the ENCLOSURE COMPUTATION for degenerate cells, and
   every returned interval must still be a sound outward enclosure
   (fixtures prove containment against the landed path on constructed
   pairs: the fast path's interval must CONTAIN the true point value
   and be CONTAINED IN a small multiple of the landed path's width -
   both asserted). No decision-path change. Byte-identical outputs for
   non-degenerate cells. vendor/truck untouched.
5. **The overlap disclosure (cost-model law).** This packet and the
   booked LP-ALLOC-FILL-1 target the same RIP-attributed 33%+28% block:
   the point-form path removes ENTIRE restrictions (op-count reduction
   on the point-like population), the alloc packet makes the remaining
   restrictions cheaper (per-op cost). State in RESULT notes which
   population each addresses; the RIP re-profile after both lands
   adjudicates the split (the ARM-BLOSSOM falsifier: alloc share
   -> <5%).

## Cost model

Per-op cost x op count: if the attribution confirms ~90% of the
restricted-route enclosure calls are degenerate-cell, and a point
evaluation costs ~O(1) restriction levels' fraction of the full path,
the predicted saving is (degenerate share) x (1 - point-cost/box-cost)
of the restricted-route evaluation time. The falsifier: the scoped
census re-run's wall time and the derived eval-cost counters move
according to the attribution's predicted share, or the lever is
falsified and does not land.

## Pass criterion

Per-site attribution landed + the fast path proven sound (containment
both directions on constructed pairs, including a rank-3 near-singular
case) + the scoped corpus read showing the predicted movement +
byte-identity for non-degenerate cells + determinism.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_point_form1.rs`: (i) the per-site attribution
   counters; (ii) the degenerate-cell fast path returns a sound
   enclosure (contains the true point value) on constructed unit-weight
   and rational patches; (iii) the fast path's width is bounded (a
   small multiple of the landed path's at the same cell); (iv)
   non-degenerate cells byte-identical; (v) determinism.
3. The scoped census read's per-site lines filed to
   `probe_out/point_form1/`.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-POINT-FORM-1
contract:    [LP-POINT-FORM-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-DISJOINT-ROUTE-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_point_form1.rs
  - probe_out/point_form1/
  - loop/results/LP-POINT-FORM-1.json
read_allow:
  - probe_out/width_fold1/summary.json
  - loop/results/LP-WIDTH-FOLD-1.json
  - loop/scripts/census_row_driver.py
tests_required: [truck123d/tests/lp_point_form1.rs]
anchors:
  - {id: P1, min: 1, cmd: "grep -cE 'fn restricted_patch_range' truck123d/src/bd_bridge.rs"}
  - {id: P2, min: 1, cmd: "grep -cE 'fn outward_cell' truck123d/src/bd_bridge.rs"}
  - {id: P3, min: 2, cmd: "grep -cE 'record_local_eval_range' truck123d/src/bd_bridge.rs"}
  - {id: P4, min: 1, cmd: "grep -cE 'fn extraction_epsilon' truck123d/src/bd_bridge.rs"}
budget:      {turns: 20, ctx_tokens: 95000}
```
