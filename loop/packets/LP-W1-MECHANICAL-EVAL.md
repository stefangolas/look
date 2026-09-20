# WORK PACKET LP-W1-MECHANICAL-EVAL — the mechanical eval-path wave packet

Wave I of `docs/EXCLUSION_FIRST_BUILD_SPEC.md` (read it first). Four
MECHANICAL reductions to the eval path, all pre-verified in the spine
survey. No control flow changes, no counter semantics changes, no ladder
work (A2 retracted the radius-ladder break as unsound - it is OUT OF SCOPE,
do not touch the ladder). Acceptance is that the certified set is
equal-or-grown on every fixture battery and the S1 counters stay additive.

```yaml
id:          LP-W1-MECHANICAL-EVAL
contract:    [LP-W1-MECHANICAL-EVAL]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-S1-MEASUREMENT-SHIM]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_w1_mechanical_eval.rs
read_allow:
  - docs/EXCLUSION_FIRST_BUILD_SPEC.md
  - truck123d/tests/lp_l2_float_proposers.rs
  - truck123d/tests/lp_l3_sign_test.rs
  - truck123d/tests/lp_s1_measurement_shim.rs
  - truck123d/tests/lp_res_poly_seed.rs
tests_required: [truck123d/tests/lp_w1_mechanical_eval.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn psi_interval_minors' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn psi_interval_expanded' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn certify_square4' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 2, cmd: "grep -cE 'pair\\.residual\\(point\\)' truck123d/src/atlas/characteristic.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'SeedRoute::Expanded, config' truck123d/src/atlas/characteristic.rs"}
  - {id: A6, min: 1, cmd: "grep -cE 'fn cleared_jacobian' truck123d/src/bd_bridge.rs"}
budget:      {turns: 30, ctx_tokens: 100000}
```

## Pre-made judgements

1.  **Psi dedup** (spec item 1, characteristic.rs:1612-1620):
    `psi_interval_minors` and `psi_gradient_minors` both evaluate
    `pair.jacobian` + `pair.hessian` over the same domain. Evaluate ONCE
    and pass the result through - the survey verified the redundancy.
2.  **Basis reuse** (spec item 2, bd_bridge.rs:17698-17724):
    `bernstein_iv` is recomputed per eval call; all six evals in
    `cleared_jacobian` share the identical (box, degree). Hoist the basis
    per node. This also kills most of the per-eval `Vec` allocation churn
    (the measured 16-thread contention mechanism). The unit-weight
    early-return paths keep their semantics.
3.  **Grid hoist** (spec item 3, characteristic.rs:1424-1444):
    `pair.residual(point)` is direction-invariant - hoist it out of the
    per-direction loop; only `psi_point` and the sort key vary per
    direction. This is ~75% of the grid term.
4.  **Route reorder** (spec item 4, characteristic.rs:1461-1469): the
    `certify_square4` Minors result is checked AFTER Expanded is computed -
    computed then discarded on Minors success. Check Minors FIRST; compute
    Expanded only when Minors produced nothing. `used_expanded` /
    `used_minors` bookkeeping must stay truthful (they count COMPUTED
    routes).
5.  **Out of scope, hard**: the radius ladder (A2 retraction: Krawczyk
    containment is NOT monotone in box width - condemn nothing from another
    radius's failure); any control-flow change beyond judgement 4's
    reorder; any change to S1's frozen counter names or semantics (the
    counters must remain additive and correct across the rewrite - the
    exhaustive flag must not loosen).
6.  **Acceptance bar**: certified set equal-or-grown on every fixture
    battery (the landed lp_* suites' assertions hold UNMODIFIED); the
    eval/time split is REPORTED in RESULT.json notes (before/after on the
    shared fixtures), never tuned against. Per-candidate verdicts are
    byte-identical on the existing fixtures.

## Done-when

1. `cargo fmt --all -- --check` exit 0; `cargo check -p truck123d --locked
   --all-targets` green.
2. New suite `truck123d/tests/lp_w1_mechanical_eval.rs` green: (a) fixture
   batteries asserting the certified/refused verdict sets are UNCHANGED
   vs the pre-packet behavior (reuse the L2/L3/RES-POLY fixture pattern;
   assert exact verdict sets, not just "green"); (b) the S1 counters
   remain additive and the exhaustive flag computes identically on the
   fixtures; (c) a timing table (before/after eval+wall on the fixtures)
   printed to stdout and recorded in RESULT notes.
3. Existing suites green UNMODIFIED (`cargo test -p truck123d --lib` plus
   the landed lp_* suites).
4. clippy clean on the diff.
5. RESULT.json at the worktree root AFTER the code commit (COMMIT BEFORE
   RESULT).

## Stop conditions

- `anchor_mismatch`: any measured anchor below its min - STOP, record.
- `verdict_drift`: any fixture's certified/refused verdict set would
  change - STOP; a mechanical reduction must not move a verdict. A moved
  verdict means one of the judgements is wrong - record which.
- `ladder_gravity`: any fix appears to require touching the radius ladder
  or seed-budget logic - STOP (out of scope by judgement 5).
- `scope_guard`: >500 production LOC - STOP and record.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the
queue shim); do not invoke cargo by absolute path. H-3 float-comparison
opt-outs are SAME-LINE. `vendor/truck/**` and `corpus/ttc/**` untouched.
RESULT.json at the worktree root, committed before writing it.
