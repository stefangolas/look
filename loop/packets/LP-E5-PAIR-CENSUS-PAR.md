# WORK PACKET LP-E5-PAIR-CENSUS-PAR — the census pair loop goes wide

Per `docs/SEED_STAGE_THREE_LEVER_SPEC.md` (E5 is the doctrine gate for the
big rows) and `docs/SEED_STAGE_LEVER_REUSE_MAP.md` (E5 section): the census
pair loop is a SINGLE SEAM — the candidate loop at bd_bridge.rs:17280 inside
`pair_projection_census` (:17259) — and there is NO threading in truck123d
today (no rayon; std::thread only in timer/cache thread-locals and tests).
This packet parallelizes exactly that loop with rayon, with a byte-exact
trace contract.

Scope guard: ~200-500 production LOC (mostly the loop-body extraction and
the merge).

```yaml
id:          LP-E5-PAIR-CENSUS-PAR
contract:    [LP-E5-PAIR-CENSUS-PAR]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  []
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/Cargo.toml
  - Cargo.lock
  - truck123d/tests/lp_e5_pair_census_par.rs
read_allow:
  - docs/SEED_STAGE_THREE_LEVER_SPEC.md
  - docs/SEED_STAGE_LEVER_REUSE_MAP.md
  - loop/scripts/census_row_driver.py
  - docs/DIAGNOSTICS.md
tests_required: [truck123d/tests/lp_e5_pair_census_par.rs]
anchors:
  - {id: A1, min: 4, cmd: "grep -cE 'pair_projection_census' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 5, cmd: "grep -cE 'candidate_index' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 3, cmd: "grep -cE 'seed_diags' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 13, cmd: "grep -cE 'rank_floor_minimum' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 14, cmd: "grep -cE 'emit_stage' truck123d/src/bd_bridge.rs"}
  - {id: A6, min: 2, cmd: "grep -cE 'stitch_fragment_count' truck123d/src/bd_bridge.rs"}
budget:      {turns: 30, ctx_tokens: 100000}
```

## Pre-made judgements

1.  **One seam.** Extract the per-candidate body (bd_bridge.rs:17281-17553)
    into a function returning a per-pair record: the `PairProjectionCensus`
    DELTA (every field the body touches), the pair's LOOK_TRACE lines in
    their produced order, and the pair's diag records. Then
    `candidates.par_iter().enumerate().map(pair_body)` and merge. rayon is a
    NEW dependency in truck123d/Cargo.toml (workspace Cargo.lock updates).
2.  **Merge rules per field class (non-negotiable).** Additive counters: `+=`
    (seed_micros, tube/projection/stitch micros, seed_certified_pairs,
    seed_refused_pairs, elapsed totals, seed_leaf_* counters, seed_no_curve_pairs,
    seed_refused, seed_prune_consults, transversal, seeds/boundary/critical,
    cells_loop_free_pruned, uncovered/slabs/projected/closed/ambiguous/
    fragments/stitched/projection_refused, tangency counters — the full
    landed counter set). Maps: `BTreeMap::extend` for seed_codes. Sequences:
    concat IN CANDIDATE ORDER for seed_diags (each record carries its
    `candidate_index`; the index is the order key, NOT completion order).
    MIN-accumulate: `rank_floor_minimum` / `r_selected_over_r_minus` with the
    existing inf sentinel (:17273-74, :17518-23) — these are NOT additive.
3.  **The trace is byte-exact, order-preserved.** After the collect, emit the
    per-pair LOOK_TRACE lines in candidate order, then the census-level lines
    exactly where the serial code emits them. THE ACCEPTANCE GATE: on the
    fixture suite, the LOOK_TRACE stream for N threads is byte-identical to
    RAYON_NUM_THREADS=1 modulo the wall-clock `elapsed_us`/`*_micros` fields
    only. `loop/scripts/census_row_driver.py` parses stage begin/end pairing
    positionally — that contract must not break. Per-pair-immediate emission
    (the LEAF-ACCOUNTING standard) is preserved SEMANTICALLY by ordered
    flush; a killed run still loses nothing already flushed per pair.
4.  **Shared vs pair-local state.** `census`, parsed rows, BVHs, candidates,
    config, `started: Instant` are read-only/shared or Copy/Send — they stay
    shared. `PatchCharPair` and all per-pair work is constructed inside the
    body. Thread-local hazards: `WORK_COUNTER`/`charge_work` and the
    membership caches (bd_bridge.rs:11448) are per-thread by design — do NOT
    refactor them; if the pair body touches `charge_work`, each worker keeps
    its own budget (documented, not merged).
5.  **Determinism.** No float reordering: each pair's arithmetic is unchanged
    (per-pair sums, not cross-pair reductions). Counter totals are
    thread-count-independent by construction. H-1: no unwrap/expect/panic on
    new paths (rayon join errors surface as typed errors).

## Done-when

1. `cargo fmt --all -- --check` exit 0; `cargo check -p truck123d --locked
   --all-targets` green (with the rayon dep, `--locked` respected: Cargo.lock
   updated IN the commit).
2. New suite `truck123d/tests/lp_e5_pair_census_par.rs` green on BOTH dev and
   quick profiles: (a) a multi-pair fixture (>= 8 candidate pairs, mixed
   certified/refused/disjoint, at least one pair with leaf diagnostics) run
   at 1 thread and at N threads produces IDENTICAL census counter values and
   byte-identical LOOK_TRACE streams modulo wall-clock fields; (b)
   seed_diags order is candidate order in both; (c) the two rank fields take
   the MIN across pairs with the sentinel preserved when no pair sets them;
   (d) single-pair and zero-pair edge fixtures unchanged.
3. Existing suites green unmodified (lp_seed_leaf_accounting,
   lp_seed_domain_wiring, lp_diag_1_stage_counters and the atlas battery —
   recorded pre-existing failures excepted).
4. clippy clean on the diff (recorded pre-existing bd_bridge warnings
   excepted; ZERO new diagnostics from the new code).
5. RESULT.json at the worktree root AFTER the code commit (COMMIT BEFORE
   RESULT). RESULT notes the measured speedup shape (fixture-scale, indicative
   only — machine-scale numbers are the M0-2 run's job, never claimed here).

## Stop conditions

- `anchor_mismatch`: any measured anchor below its min — STOP, record.
- `trace_order_broken`: the byte-exact trace contract cannot be met for any
  fixture — STOP and record (do NOT re-derive census_row_driver's parser to
  match a new order; the parser is the contract).
- `nondeterministic_counters`: any counter varies across thread counts —
  STOP, record the field.
- `scope_guard`: >500 production LOC — STOP and record.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the queue
shim). Do not invoke cargo by absolute path; do not unset the shim. H-3
same-line opt-outs for float comparisons in tests. No `vendor/truck/**` or
`corpus/ttc/**` edits. RESULT.json at the worktree root, committed before
writing it.
