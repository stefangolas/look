# WORK PACKET LP-DISJOINT-ROUTE-1 - trace one certified-disjoint pair from its certificate to projection_refused; fix the curve_free routing if it is a routing defect (owner STEP 2)

Status: **READY** (authored 2026-10-04 at HEAD bc46bdb9). Class: design
(attribution-first + scoped routing fix; owner-directed). Evidence: every
monocoque census reads `seed_certified_pairs=84`,
`seed_certified_curve_free_pairs=0`, `projection_refused=84`. LP-SEED-
CLOSE-1 (merge 09d462f8) landed "certified-disjoint pairs close as
certified:curve_free", yet the curve-free close has NEVER fired on the
corpus: the 84 pairs that certify disjoint (net gap 9-15, the H6
population) still appear as projection refusals. Either the close's
precondition is not met by this population, or the routing happens
before the close check, or the close fires and a later stage re-labels
them.

## Design (pre-made; the worker churns)

1. **Trace one pair end to end.** Take one certified-disjoint monocoque
   pair (any fixture-reachable one; or construct the minimal equivalent
   through the production pair stage) and follow its verdict through:
   the disjointness certificate (which route produced it - the sign
   gate's hull identity or the net-gap route), the seed-stage close
   check (where `seed_certified_curve_free_pairs` is incremented - find
   the increment site and its guard), the stage routing after the seed
   stage, and the projection stage's refusal site. Record the exact
   predicate that fails.
2. **The decision, pre-made:**
   * If the close check's guard excludes these pairs for a reason that
     contradicts the landed LP-SEED-CLOSE-1 contract (a routing defect):
     fix the routing so certified-disjoint pairs exit as
     `certified:curve_free`, rerun the monocoque row (the census driver,
     2 runs), and report: curve_free = 84 expected, projection_refused
     expected to drop by 84, and WHETHER the row's terminal gate
     (`deviation_uncertified`) moves (the orchestrator's static read
     says the terminal gate is the SOLVER_BUDGET stage's refinement
     budget - `deviation_uncertified` is the marshalling of
     BudgetExceeded | RefinementBudgetExceeded |
     RationalFluxInconclusive, NOT a contact-stage verdict - so the
     expected answer is NO movement; report the actual).
   * If the close's precondition is legitimately unmet (the pairs carry
     non-empty seed sets - the session-65 note "the 84 certifying pairs
     carry non-empty seed sets" - and the contract only closes
     seed-free disjoint pairs): STOP the fix, report what the
     precondition is, which population meets it, and what rerouting the
     84 would mean (a decision brief, not a change).
3. **Scope guard.** No certificate is widened and no disjointness proof
   is weakened - the only permissible behavior change is the
   stage-routing/labeling of pairs that already hold valid certificates.
   The certification chain is FROZEN. vendor/truck untouched.
   Byte-identical outputs for every pair whose routing does not change.

## Cost model

84 pairs mis-labeled at one routing seam. The falsifier: after the fix,
the two counters move exactly as predicted and the door's pair ledger
labels flip from projection-refused to certified:curve-free; if
`deviation_uncertified` also moves, the SOLVER_BUDGET reading of the
terminal gate is wrong and that finding escalates.

## Pass criterion

The end-to-end trace recorded (the failing predicate named) + the fix or
the decision brief landed + the rerun's counters reported against the
predictions + determinism (two runs bit-identical) + all unchanged-pair
outputs byte-identical.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_disjoint_route1.rs`: (i) a certified-disjoint
   pair's routing trace is observable (the predicate and the close
   check are fixture-reachable); (ii) the post-fix (or post-decision)
   labeling matches the contract; (iii) a non-disjoint pair's routing is
   UNCHANGED; (iv) determinism.
3. The rerun's census JSON (or the decision brief, if stopped) filed to
   `probe_out/disjoint_route1/`.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-DISJOINT-ROUTE-1
contract:    [LP-DISJOINT-ROUTE-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-WIDTH-FOLD-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_disjoint_route1.rs
  - probe_out/disjoint_route1/
  - loop/results/LP-DISJOINT-ROUTE-1.json
read_allow:
  - loop/results/CENSUS-7-MONOCOQUE.json
  - loop/scripts/census_row_driver.py
tests_required: [truck123d/tests/lp_disjoint_route1.rs]
anchors:
  - {id: B1, min: 3, cmd: "grep -cE 'seed_certified_curve_free' truck123d/src/bd_bridge.rs"}
  - {id: B2, min: 3, cmd: "grep -cE 'projection_refused' truck123d/src/bd_bridge.rs"}
  - {id: B3, min: 1, cmd: "grep -cE 'fn boolean_volume_refusal_stage' truck123d/src/bd_bridge.rs"}
budget:      {turns: 20, ctx_tokens: 95000}
```
