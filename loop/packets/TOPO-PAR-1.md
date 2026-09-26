# WORK PACKET TOPO-PAR-1 — parallelize the admission funnel (gate per-pair bodies + cover across patches)

Status: **READY (dependency-gated on TOPO-ATLAS-A1)**. Theory: the deterministic-reduction
contract (P5) + the landed LP-E5-PAIR-CENSUS-PAR precedent (bd_bridge.rs:18393:
per-pair bodies on the rayon pool, thread-local `Cell` counters, order-preserving
indexed collect). Measured context: post-A1 the row is gate-dominated (seed/gate
64.1 s, per-pair independent over 233 candidates) and the cover is per-patch
independent (3,671 calls). 16 logical cores are idle.

## Design (pre-made)

1. **Gate per-pair bodies** on the existing rayon pool (the E5 wiring is the
   template): each candidate pair's gate run is independent; per-pair stage
   timers accumulate thread-locally; the census reduces via indexed ordered
   collect. Never a cross-pair reduction over an unordered container.
2. **Cover/`is_clear` across A-patches**: each patch's cover task is
   independent; thread-local work counters (`WITNESS_PARSE_CACHE` and the
   Phase 0 census are already thread-local — verify, do not convert).
3. **The volume sum stays ordered** — the LP-W4-BASELINE-REANCHOR ~2 ULP
   HashMap-order drift is still open: this packet must NOT aggregate
   floating-point results through any unordered structure, and must not
   change the summation order of any existing reduction. Parallelism is
   scheduled *before* aggregation.
4. Determinism acceptance: outputs and counters **bitwise identical at 1,
   4, and N threads** — measured, not argued.

## Cost model

Amdahl on the measured stage table: gate 64.1 s + cover/refine ~15-25 s are
pair/patch-parallel; serial remainder (aggregation, I/O) small. Predicted
wall on 16 cores: the parallel share /6-10. Falsifying counter: the per-pair
stage sum vs the wall — if the wall does not fall below half the sum at 4
threads, the schedule is serial somewhere and the trace names where.

## Hard constraints

H-1; H-3 same-line; cargoq; ASCII; no HashMap iteration feeding reductions;
no summation-order change; thread-count is a runtime parameter, never baked.

## Stop conditions

1. Any output (not counter) differs across thread counts: stop — an
   unordered reduction leaked in; find it, never mask it.
2. Rayon contention with the cargoq/verify batteries degrades the host
   below the RAM floor: record; the census reruns quiet-host.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green.
2. New fixtures in `lp_topo_par1`: a parallel-vs-serial identity fixture on
   a synthetic pair set; a thread-count determinism fixture (1/4/N).
3. Scoped landed suites green (the standard 12 + the atlas suites).
4. The census: f1/monocoque 2 runs at the default pool, bitwise-identical
   counters and outputs, wall reported against the cost model; the 4-thread
   run recorded.
5. RESULT.json AT THE WORKTREE ROOT. COMMIT BEFORE writing RESULT.json.

```yaml
id:          TOPO-PAR-1
contract:    [TOPO-PAR-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-ATLAS-A1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_topo_par1.rs
  - probe_out/
read_allow:
  - docs/CONTACT_ATLAS_ADMISSION_THEORY.md
  - docs/CONTACT_ATLAS_BUILD_SPEC.md
  - loop/results/TOPO-ATLAS-A1-ACCEPT.json
tests_required: [truck123d/tests/lp_topo_par1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'rayon::prelude' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn is_clear' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn cover_boxes' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'par_iter' truck123d/src/bd_bridge.rs"}
budget:      {turns: 30, ctx_tokens: 130000}
```
