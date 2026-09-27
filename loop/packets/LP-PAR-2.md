# WORK PACKET LP-PAR-2 — parallelize the witness and cell-flux folds via the E.2 merge (the W1 speedup)

Status: **READY (dependency-gated on TOPO-ATLAS-A4W)**. Theory: Theorem E.2
(`docs/A4S2_EXTERNAL_THEORY_SOLUTIONS.md`) — exact endpoint accumulation,
single directed rounding, bitwise order-independent; the landed
`merge_partial_envelopes`. Measured context: PAR-1 could not touch this path
(the ordered-summation constraint); A4W discharged the constraint. Census
(quiet host, HEAD 533e10aa): classify_point 41.7s + cell_flux 41.3s are
per-patch-independent serial folds ≈ 36% of the 231s wall.

## Design (pre-made)

1. **Witness fold (classify_point path):** the per-patch membership tasks
   join the active rayon pool as an ordered indexed batch (the landed E5 /
   PAR-1 cover-batch template); per-task thread-local counters fold by
   integer addition only; partial certified contributions merge via
   `merge_partial_envelopes` — exact per-chunk accumulation, ONE directed
   rounding at the end.
2. **Cell-flux fold:** the per-patch cell-flux fold (`cell_flux` stage,
   41.3s) parallelizes identically. Where a fold consumes a sequential
   width-budget state, the budget is decomposed per the landed absolute
   budget semantics (per-patch shares, Theorem F allocation) — the budget
   is a compute allowance, not a certificate predicate.
3. **No new certificates.** Every verdict, bracket and golden is unchanged
   (Theorem 19 posture); only the schedule moves. The schedule is never a
   predicate. No HashMap feeds any reduction; thread count is a runtime
   property of the active pool.

## Cost model

Measured: classify_point 41.7s + cell_flux 41.3s serial. Prediction: wall
share falls to ~max(per-patch task) on the active pool — ~10–15s combined on
the 10-core host (~30% of the 231s row). Falsifier: `cover_phase0_diag`
classify_point_us / cell_flux_us wall keys vs the census baseline;
exact-counter bit-identity across thread counts (the PAR-1 falsifier
inherited unchanged).

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green.
2. Fixtures in `tests/lp_par2.rs`: (a) parallel-vs-serial identity — merged
   partial envelopes equal the serial envelope bitwise on a synthetic
   multi-patch set; (b) thread-count determinism at 1/4/N (exact counters +
   payloads); (c) budget-share composition equals the serial budget's
   certified outputs.
3. Scoped landed suites green (the standard 12); golden brackets unchanged.
4. Counters deterministic across 3 runs. Census booked
   (LP-PAR-2-CENSUS, quiet host) — do NOT run the door in the worker
   environment.
5. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.

```yaml
id:          LP-PAR-2
contract:    [LP-PAR-2]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-ATLAS-A4W]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_par2.rs
  - probe_out/
read_allow:
  - docs/A4S2_EXTERNAL_THEORY_SOLUTIONS.md
  - loop/results/CENSUS-ROW.json
  - loop/results/TOPO-PAR-1.json
tests_required: [truck123d/tests/lp_par2.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn merge_partial_envelopes' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn integrate_patches_global' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 3, cmd: "grep -rcE 'fn classify_point' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'par_iter' truck123d/src/bd_bridge.rs"}
budget:      {turns: 30, ctx_tokens: 130000}
```
