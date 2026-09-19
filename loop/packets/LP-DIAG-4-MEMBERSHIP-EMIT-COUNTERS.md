# MEASUREMENT PACKET LP-DIAG-4-MEMBERSHIP-EMIT-COUNTERS — close the wall model's last blind term

The runtime-recovery cost model (`docs/CENSUS_RUNTIME_RECOVERY_REPORT.md`
section 3) measures ssi/seed/tube/projection/stitch per pair, but the two
stages downstream of the census — the boolean's **membership
certification** (witness/containment per cell) and **emit**
(tessellation/mesh write) — have zero instrumentation. M0's ceiling verdict
is therefore a LOWER bound on the row wall, and the post-recovery doctrine
check cannot close. This packet adds the same DIAG-1-style stage counters
to those two stages. Measurement only; no certificate or output change.

Scope guard: ~100-200 production LOC.

```yaml
id:          LP-DIAG-4-MEMBERSHIP-EMIT-COUNTERS
contract:    [LP-DIAG-4-MEMBERSHIP-EMIT-COUNTERS]
class:       measurement
crates:      [truck123d]
needs:       [LP-DIAG-1-STAGE-COUNTERS]
depends_on:  [LP-DIAG-1-STAGE-COUNTERS]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_diag_4_membership_counters.rs
read_allow:
  - docs/CENSUS_RUNTIME_RECOVERY_REPORT.md
  - docs/DIAGNOSTICS.md
tests_required: [truck123d/tests/lp_diag_4_membership_counters.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'certify_boolean_volume' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn bd_stl' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'stage_stitch_end' truck123d/src/bd_bridge.rs"}
budget:      {turns: 18, ctx_tokens: 90000}
```

## Judgements

1.  **Stage boundaries follow the existing DIAG-1 pattern.** Emit
    `stage_membership_begin/end` around the boolean-volume membership
    certification entry (the `certify_boolean_volume*` funnel entry per
    boolean node) and `stage_emit_begin/end` around the tessellation/mesh
    emission (`bd_stl` path). Same microsecond timestamps, same emission
    order discipline, LOOK_TRACE stderr only. A stage that runs multiple
    times per row (membership per node) emits per invocation; the run
    report aggregates.
2.  **Aggregate counters on the run level**: `membership_us_total`,
    `membership_invocations`, `emit_us_total`, plus (cheap, additive)
    `membership_cells_certified` if a counter already exists at the site —
    reuse existing internal counters, do not invent semantics. If the
    membership entry cannot be cleanly bounded (e.g. it is interleaved
    with the pair census), STOP and record the actual control flow — the
    report's wall model needs honest stage boundaries, not approximate
    ones.
3.  **No behavior change**: certified verdicts, refusal taxonomy, and
    stdout records are byte-identical; the counters are additive and
    LOOK_TRACE-gated exactly as DIAG-1's are.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green.
2. New suite green on BOTH profiles: (a) a synthetic boolean run emits
   membership and emit stage pairs with monotonic timestamps; (b)
   LOOK_TRACE-off path byte-identical; (c) determinism x2.
3. Existing suites green unmodified (the 3 recorded pre-existing
   atlas_selector_semantics failures excepted).
4. clippy clean on the diff (recorded pre-existing warnings excepted).
5. RESULT.json at the worktree root AFTER the commit (COMMIT BEFORE
   RESULT).

## Stop conditions

- `anchor_mismatch`: any measured anchor below its min — STOP.
- `stage_boundary_ambiguous`: the membership certification cannot be
  bounded as a stage without guesswork — STOP and record the actual
  control flow; the report model waits for a correct boundary rather
  than a plausible one.
- `scope_guard`: >200 production LOC — STOP.

## House rules

cargoq shim; H-3 same-line opt-outs; no `vendor/truck/**` or
`corpus/ttc/**` edits; determinism discipline; RESULT.json at the
worktree root, committed before writing it.
