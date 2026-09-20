# WORK PACKET LP-WAVE2-E5-TRANSPLANT — the subdivision-tightened exclusion into the leaf exclusion path

Wave II.4 of `docs/EXCLUSION_FIRST_BUILD_SPEC.md`. The E5 device EXISTS:
`pair_excludes_zero_tightened` (pair_system.rs:717, consumed in
`isolate_seed` at :788) - the control-hull residual exclusion tightened by
depth-2 subdivision (`SEED_PRUNE_SUBDIVISION_DEPTH = 2`), tree-local, no
cross-node cache needed (the B&B is a tree; no sub-box is revisited). The
characteristic path's leaf exclusion arm (`leaf_exclusion`,
characteristic.rs:912-942) still uses the single-shot control-hull
residual. This packet transplants the tightened test into that arm.
Owner directive 2026-09-20: Wave II ships without readout gating.

```yaml
id:          LP-WAVE2-E5-TRANSPLANT
contract:    [LP-WAVE2-E5-TRANSPLANT]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-S1-MEASUREMENT-SHIM, LP-W1-MECHANICAL-EVAL, LP-WAVE2-SIGMA-MIN]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/atlas/pair_system.rs
  - truck123d/tests/lp_wave2_e5_transplant.rs
read_allow:
  - docs/EXCLUSION_FIRST_BUILD_SPEC.md
  - truck123d/tests/lp_s1_measurement_shim.rs
  - truck123d/tests/lp_seed_leaf_accounting.rs
tests_required: [truck123d/tests/lp_wave2_e5_transplant.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn pair_excludes_zero_tightened' truck123d/src/atlas/pair_system.rs"}
  - {id: A2, min: 2, cmd: "grep -cE 'SEED_PRUNE_SUBDIVISION_DEPTH' truck123d/src/atlas/pair_system.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn leaf_exclusion' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn seed_pair_over_leaves' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 28, ctx_tokens: 90000}
```

## Pre-made judgements

1.  **The transplant is a call, not a copy**: `leaf_exclusion`'s
    single-shot residual test is replaced by
    `pair_excludes_zero_tightened` (made `pub(crate)` reachable from the
    atlas module tree if it is not already). The device's arithmetic,
    subdivision depth (2), and soundness argument are NOT rederived - it
    is landed and test-covered in the pair-system suite.
2.  **Sequencing rationale (recorded, not posture)**: this packet
    depends on LP-WAVE2-SIGMA-MIN because both edit the characteristic
    leaf pipeline (write-set) and the transplant's exclusion path feeds
    the same per-leaf regularity/census surface II.3 extends. The
    characteristic.rs textual conflict is resolved by landing order.
3.  **The tightened test is a certified exclusion** - it only ever prunes
    cells whose residual enclosure provably excludes zero under
    subdivision. Acceptance: certified seed/curve sets on every fixture
    battery are equal-or-GROWN (more leaves excluded = fewer spurious
    refusals = more certified output). Any certified-set SHRINK is an
    instant STOP (unsound).
4.  **The S1 counters stay truthful**: `nodes_pruned_certified` /
    `nodes_dropped_at_floor` / the leaf-accounting counters record the
    tightened test's outcomes where the old test's were recorded. A
    leaf excluded by the tightened test counts as pruned-certified.
5.  **Refusals keep their typed classes.** The dovetail, the boundary
    nontransverse refusal, and every typed refusal survive unchanged;
    the transplant only moves leaves from "refused after full budget" to
    "excluded certified" when the tightened test fires. If a fixture
    needs a refusal-class change, STOP.
6.  No new dependencies; no unsafe; no unwrap/expect outside tests;
    `vendor/truck/**` untouched.

## Done-when

1. `cargo fmt --all -- --check`; `cargo check -p truck123d --locked
   --all-targets` green.
2. New suite `truck123d/tests/lp_wave2_e5_transplant.rs` green: (a) on
   the L2/L3/RES-POLY fixture batteries, certified sets are equal-or-
   grown with the counts recorded; (b) a fixture exists where the
   single-shot test refuses and the tightened test excludes-certified
   (otherwise the transplant is vacuous - record the count); (c) the S1
   counters remain additive and truthful; (d) every landed typed refusal
   class still fires on its fixture.
3. Existing suites green UNMODIFIED.
4. clippy clean on the diff.
5. RESULT.json at the worktree root AFTER the code commit (COMMIT BEFORE
   RESULT).

## Stop conditions

- `anchor_mismatch`: any anchor below min - STOP.
- `certified_shrink`: any fixture's certified set would shrink - STOP
  immediately (unsound).
- `refusal_drift`: a typed refusal class would change its meaning or
  disappear - STOP (judgement 5).
- `scope_guard`: >250 production LOC - STOP and record.

## House rules

cargoq shim on PATH is the queue; H-3 SAME-LINE opt-outs;
`vendor/truck/**` untouched; RESULT.json at the worktree root, committed
before writing it.
