# WORK PACKET LP-WAVE2-T2-STRENGTHEN — promote the landed Bernstein-hull T2 test into loop_free_prune

Wave II.2 of `docs/EXCLUSION_FIRST_BUILD_SPEC.md`. The survey verdict: the
loop-free criterion in use is T2-correct but its EVALUATION is weak - a
naive interval cross of the two patch normal enclosures, checked
componentwise (characteristic.rs:493-499). The strong evaluation already
exists, landed and tested: `sign_definite_hull` / `early_exit`
(homogeneous.rs:987-1049) - a Bernstein coefficient-hull sign-definiteness
test over the m x m' normal-net product with a padded exact margin and the
midpoint-cross natural direction plus axis fallbacks. This packet swaps
the weak evaluation for the strong one. Owner directive 2026-09-20: Wave
II ships without readout gating.

```yaml
id:          LP-WAVE2-T2-STRENGTHEN
contract:    [LP-WAVE2-T2-STRENGTHEN]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-S1-MEASUREMENT-SHIM, LP-W1-MECHANICAL-EVAL]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/atlas/homogeneous.rs
  - truck123d/tests/lp_wave2_t2_strengthen.rs
read_allow:
  - docs/EXCLUSION_FIRST_BUILD_SPEC.md
  - truck123d/tests/lp_s1_measurement_shim.rs
  - truck123d/tests/lp_l3_sign_test.rs
tests_required: [truck123d/tests/lp_wave2_t2_strengthen.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn loop_free_prune' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'iv_cross\\(normal_p, normal_q\\)' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn sign_definite_hull' truck123d/src/atlas/homogeneous.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn early_exit' truck123d/src/atlas/homogeneous.rs"}
budget:      {turns: 28, ctx_tokens: 90000}
```

## Pre-made judgements

1.  **The swap is the whole packet**: `loop_free_prune`'s per-axis naive
    interval cross is replaced by the Bernstein-hull sign-definiteness
    test. The natural candidate direction (midpoint normal cross, with
    the three axis fallbacks on degeneracy) and the padded margin
    discipline of `sign_definite_hull` are reused as-is; the criterion's
    T2 correctness claim is unchanged - only the evaluation strengthens.
2.  **The hull form inherits to children; anchor cones do not.** The
    m x m' coefficient hull over a cell encloses the hulls of every
    subdivision child, so a per-consult recomputation is SOUND and no
    anchor-cone caching is introduced. Recompute per consult; do not add
    a cache in this packet.
3.  **The S1 NLT counters stay truthful.** `nlt_consults` / `nlt_passed`
    (LP-S1-MEASUREMENT-SHIM) are counted at the `loop_free_prune` consult
    site; after the swap, "passed" means the strong evaluation found a
    sign-definite direction. A cell the weak evaluation pruned but the
    strong one does not is a PASS neither way - the counters record the
    STRONG criterion's outcomes.
4.  **Soundness bar, absolute**: the strengthened prune must never prune a
    cell that contains a critical point. The acceptance battery asserts
    certified set EQUAL (the prune only decides exclusions; a stronger
    evaluation can strictly grow exclusions, never shrink the certified
    set). Any certified-seed set shrink on any fixture is an instant
    STOP.
5.  **homogeneous.rs changes are limited to** widening visibility of the
    landed devices for the characteristic caller and any signature
    generalization the reuse requires; the devices' arithmetic is NOT
    rederived or altered (they are landed and test-covered).
6.  No new dependencies; no unsafe; no unwrap/expect outside tests;
    `vendor/truck/**` untouched.

## Done-when

1. `cargo fmt --all -- --check`; `cargo check -p truck123d --locked
   --all-targets` green.
2. New suite `truck123d/tests/lp_wave2_t2_strengthen.rs` green: (a) on the
   L2/L3 fixture cells, every cell the OLD evaluation pruned the NEW one
   also prunes (monotonicity of the strengthening), and cells exist where
   the new evaluation prunes and the old does not (otherwise the packet
   is vacuous - record the count); (b) certified seed sets on the fixture
   batteries are UNCHANGED vs pre-packet; (c) the S1 counters remain
   additive and truthful (consults >= passes, passes counted on the strong
   criterion); (d) an adversarial near-tangential fixture where the naive
   cross straddles zero is pruned by the hull test with a recorded margin.
3. Existing suites green UNMODIFIED.
4. clippy clean on the diff.
5. RESULT.json at the worktree root AFTER the code commit (COMMIT BEFORE
   RESULT).

## Stop conditions

- `anchor_mismatch`: any anchor below min - STOP.
- `certified_shrink`: any fixture's certified seed set would shrink -
  STOP immediately (soundness violation; the swap is wrong somewhere).
- `device_gap`: `sign_definite_hull` cannot consume the pair's normal
  nets without changing its arithmetic - STOP; do not rederive the
  device.
- `scope_guard`: >300 production LOC - STOP and record.

## House rules

cargoq shim on PATH is the queue; H-3 SAME-LINE opt-outs;
`vendor/truck/**` untouched; RESULT.json at the worktree root, committed
before writing it.
