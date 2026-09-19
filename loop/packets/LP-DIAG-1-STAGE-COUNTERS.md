# WORK PACKET LP-DIAG-1-STAGE-COUNTERS — per-stage wall clocks in the census trace

Makes the census trace answer "where did the wall time go" at stage and pair
granularity. The engine-cover refusal measured only the TOTAL wall (both runs
killed at the 720 s harness wall with the 2N chain incomplete) because the
trace has exactly one wall-clock counter (`tube_us`) and emits seed diagnostics
for REFUSED pairs only. Owner framing: correctness is solved; runtime is now
the binding constraint, and every runtime claim must be measurable.

This packet ADDS measurement and changes NOTHING about certificates, control
flow, or outputs. All additions are LOOK_TRACE-only.

Scope guard: ~150-300 production LOC.

```yaml
id:          LP-DIAG-1-STAGE-COUNTERS
contract:    [LP-DIAG-1-STAGE-COUNTERS]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  []
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_diag_1_stage_counters.rs
read_allow:
  - loop/results/LP-CW1-F1-ENGINE-COVER.json
  - loop/scripts/census_row_driver.py
  - docs/DIAGNOSTICS.md
tests_required: [truck123d/tests/lp_diag_1_stage_counters.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'trace_projection' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 6, cmd: "grep -cE 'seed_diag' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'tube_us' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 2, cmd: "grep -cE 'format_seed_diag' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 6, cmd: "grep -cE 'cells_loop_free_pruned' truck123d/src/bd_bridge.rs"}
budget:      {turns: 25, ctx_tokens: 90000}
```

## Pre-made judgements

1.  **Stage walls, not just a total.** The pair census emits `stage_*` trace
    lines with microsecond wall timestamps at each stage boundary of
    `pair_projection_census`: at minimum `stage_ssi_end`,
    `stage_seed_begin`, `stage_seed_end`, `stage_tube_begin`,
    `stage_tube_end`, `stage_projection_begin`, `stage_projection_end`,
    `stage_stitch_begin`, `stage_stitch_end` (a stage that does not run
    emits begin+end with identical-arity fields and elapsed 0; a stage
    interrupted by process death simply never emits its end - which is the
    diagnostic: the LAST line names the live stage). Elapsed per stage is
    also folded into the final `trace_projection` line as
    `seed_us=... projection_us=... stitch_us=...` alongside the existing
    `tube_us`.
2.  **Per-pair elapsed on EVERY seed diag, certified or refused.** The
    existing `seed_diag` lines (directions/proposals/accepts/code) are
    emitted for refused pairs only; extend to certified pairs (code
    `certified`) and add `elapsed_us=...` to every line. The aggregated
    histogram in `trace_projection` gains `seed_certified_pairs`,
    `seed_refused_pairs`, `seed_elapsed_us_certified_total`,
    `seed_elapsed_us_refused_total` so the certified-vs-refused cost split
    is a parsed field, not arithmetic over per-pair lines.
3.  **Prune consultation is counted, not assumed.** Add a counter for how
    many times the seed stage's early-exit / prune paths fire on real pairs
    (the landed `cells_loop_free_pruned` ratchet is a compile-time proven
    count; the new counter is the runtime analogue at the seed boundary).
    Name it `seed_prune_consults`. If the seed stage has no prune consult
    site to instrument, STOP and record that fact instead of inventing one -
    that finding is itself the audit's answer for rung 3.
4.  **No behavior change.** No certificate path, control-flow path, or
    stdout/stdout-record output changes. New trace lines go to LOOK_TRACE
    stderr only. Certified transversal pairs' counters are additive; the
    existing 20.4 counter set is untouched. Determinism: fixed emission
    order; the trace remains bit-identical modulo the new lines and the
    wall-clock fields.
5.  **H-1 policy**: no unwrap/expect/panic on the new paths; typed errors
    only.

## Done-when

1. `cargo fmt --all -- --check` exit 0; `cargo check -p truck123d --locked
   --all-targets` green.
2. New suite `truck123d/tests/lp_diag_1_stage_counters.rs` green on BOTH dev
   and quick profiles: (a) a synthetic census emits every stage begin/end
   line with monotonic timestamps; (b) a fixture with one certified and one
   refused seed pair produces diag lines for BOTH, each carrying
   `elapsed_us`; (c) the aggregate fields land on `trace_projection`;
   (d) existing counters byte-identical to the pre-packet fixture output.
3. Existing suites green unmodified (the atlas battery + megaport protocol +
   2n2r2 + 2p suites).
4. clippy clean on the diff (5 recorded pre-existing bd_bridge warnings
   excepted).
5. RESULT.json at the worktree root AFTER the code commit (COMMIT BEFORE
   RESULT).

## Stop conditions

- `anchor_mismatch`: any measured anchor below its min - STOP, record.
- `no_prune_consult_site`: judgement 3's instrumentable site does not exist -
  STOP and record; do not fabricate a counter.
- `scope_guard`: >300 production LOC - STOP and record.
- `behavior_change`: any existing counter or certificate path changing -
  STOP (this is a measurement-only packet).

## House rules

cargoq shim (the `cargo` on PATH IS the queue shim); H-3 same-line opt-outs
for float comparisons in tests; no `vendor/truck/**` or `corpus/ttc/**`
edits; determinism discipline; RESULT.json at the worktree root, committed
before writing it.
