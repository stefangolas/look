# WORK PACKET LP-E4NET-READ-1 - attribute build_pair_net's refusal on the engine-cover pairs (the row's first named gate: e4_gradient_unavailable x9994)

Status: **READY** (authored 2026-10-04 at HEAD 4eabc836). Class: survey
(attribution-only; NO fix in this packet - the fix designs from the
attribution). Evidence: CENSUS-8-ENGINE-COVER (filed): 0/506 pairs,
`exit_seal_sites = e4_gradient_unavailable=9994`, `other=1718` - the E4
float arm needs the cleared net (`PatchCharPair::gnet` from
`build_pair_net(p, q).ok()` at bd_bridge.rs ~27810/~22454), and the
construction REFUSES the engine-cover pairs, so no proposals run and no
trace bootstraps. Monocoque's pairs build nets fine, so the refusal is
something about engine cover's patch structure.

## Design (pre-made; the worker churns)

1. **Instrument the refusal predicate.** `build_pair_net` returns
   `Option` (the `.ok()` call discards the reason). Give it a typed
   reason (a small enum, additive) and emit it on the LOOK_TRACE stream
   (`[trace] e4net_diag pair=(a,b) reason=<tag> ...` at each refusal,
   plus a run-level histogram keyed into the landed
   `emit_end_of_run_summaries` mirror). Candidate reason classes to
   name (READ the code first; the enum must match the real predicate
   structure, not this list): patch degree above a composition cap,
   span/segment structure, control-net size, weight positivity, a
   composition-order or degree-sum limit.
2. **Attribute the population.** One instrumented driver run of
   f1/engine_cover (LOOK_TRACE=1): the histogram says WHICH reason
   dominates the 506 pairs and how many escape it. Cross-tab against
   the `net_shape_diag` degrees already emitted (rows/cols/spans) so
   the reason ties to patch shape.
3. **The decision brief (no fix).** RESULT notes state: the dominant
   refusal, whether it is an ARBITRARY CAP (a constant chosen when the
   composition was landed - liftable with a cost note) or a STRUCTURAL
   limit (the E2(4) composition genuinely infeasible at this degree -
   a design project), and the predicted fix class + size. The orchestrator
   books the fix from the brief.
4. **Scope guard.** INSTRUMENTATION ONLY: the net construction's
   behavior is unchanged (same pairs refused, same Option), the
   reason enum is additive, trace-off no-op, byte-identical outputs.
   vendor/truck untouched. The certification chain is FROZEN.

## Cost model

9,994 site events across 506 pairs: one instrumented run (~5 min warm)
names the gate. Falsifier: the histogram's total equals the
e4_gradient_unavailable count in the same run (count-asserted like the
dump).

## Pass criterion

The typed reasons landed + the histogram complete + the decision brief
(brief must distinguish arbitrary-cap from structural) + determinism +
byte-identity.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_e4net_read1.rs`: (i) each refusal reason fires
   on a constructed pair; (ii) the histogram mirrors run-level; (iii)
   trace-off no-op; (iv) determinism.
3. The instrumented run's histogram filed to `probe_out/e4net_read1/`.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-E4NET-READ-1
contract:    [LP-E4NET-READ-1]
class:       survey
crates:      [truck123d]
needs:       []
depends_on:  []
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_e4net_read1.rs
  - probe_out/e4net_read1/
  - loop/results/LP-E4NET-READ-1.json
read_allow:
  - loop/results/CENSUS-8-ENGINE-COVER.json
  - loop/scripts/census_row_driver.py
tests_required: [truck123d/tests/lp_e4net_read1.rs]
anchors:
  - {id: F1, min: 1, cmd: "grep -cE 'fn build_pair_net' truck123d/src/bd_bridge.rs"}
  - {id: F2, min: 1, cmd: "grep -cE 'e4_gradient_unavailable' truck123d/src/atlas/characteristic.rs"}
  - {id: F3, min: 1, cmd: "grep -cE 'fn emit_end_of_run_summaries' truck123d/src/bd_bridge.rs"}
budget:      {turns: 14, ctx_tokens: 75000}
```
