# WORK PACKET LP-WAVE2-SIGMA-MIN — wire the certified sigma_min regularity device into the characteristic path (A3(i) unblock)

Wave II.3 of `docs/EXCLUSION_FIRST_BUILD_SPEC.md`. The device EXISTS:
`certify_rank_margin` (margin.rs:333-371) - interval normal equations +
Gershgorin, a certified sigma_min lower bound with a three-way answer -
but it is consumed only through the 2x3/2x2 `from_entries` adapters
(margin.rs:140). The characteristic Jacobian is 3x4;
`ContactJacobian::from_entries` accepts it unchanged. This packet builds
the ADAPTER (not a device) and consumes it where the A3 absence theorem's
regularity premise is established. Owner directive 2026-09-20: Wave II
ships without readout gating.

```yaml
id:          LP-WAVE2-SIGMA-MIN
contract:    [LP-WAVE2-SIGMA-MIN]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-S1-MEASUREMENT-SHIM, LP-W1-MECHANICAL-EVAL]
write_allow:
  - truck123d/src/atlas/margin.rs
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_wave2_sigma_min.rs
read_allow:
  - docs/EXCLUSION_FIRST_BUILD_SPEC.md
  - truck123d/tests/lp_s1_measurement_shim.rs
  - truck123d/tests/lpadm_2n2r2_transversality.rs
tests_required: [truck123d/tests/lp_wave2_sigma_min.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn certify_rank_margin' truck123d/src/atlas/margin.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn from_entries' truck123d/src/atlas/margin.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn normal_matrix' truck123d/src/atlas/margin.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn seed_pair_over_leaves' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 28, ctx_tokens: 90000}
```

## Pre-made judgements

1.  **The adapter signature is frozen**:
    `pub fn certify_characteristic_regularity(jacobian: &[[Iv; 4]; 3]) ->
    RankMarginCertificate` in margin.rs - it builds the 3x4
    `ContactJacobian` via the existing `from_entries` and delegates to the
    landed `certify_rank_margin`. The DEVICE's arithmetic is not touched:
    interval Gram + Gershgorin, outward-rounded, three-way answer with no
    "not transversal" claim (margin.rs:244-259 semantics).
2.  **The call site is the per-leaf regularity check** in the
    characteristic seed path (`seed_pair_over_leaves` and its per-leaf
    callees): the leaf's characteristic Jacobian enclosure is evaluated
    once per leaf and the certified sigma_min floor is recorded. This is
    the premise the A3 absence theorem consumes in Wave III - the packet
    establishes it as a COUNTER-DERIVED fact (census field
    `regularity_certified` count), not as control flow.
3.  **Counter-only on the census surface**: SeedCensus gains
    `regularity_certified` / `regularity_consults` (usize,
    `#[serde(default)]`, additive through `accumulate_seed_census`;
    mirrored on PairProjectionCensus through `merge_pair_census`;
    appended keys `regularity_consults= regularity_certified=` at the END
    of trace_projection; per-pair key additions to `face_census_diag`
    follow the S1 frozen key-order appendix rule: new keys append at the
    END of that line's key list).
4.  **Outward-rounded discipline** throughout: the margin's lower bound is
    a certified floor; the square root into sigma_min_lo follows the
    landed monotone-root argument (margin.rs:329-331 doc). No naked f64
    decisions on geometric predicates (the extraction-then-decide
    discipline of the P9 precedent).
5.  **No control-flow change in this packet**: regularity is recorded,
    not gated (the gate is Wave III's absence application). A leaf whose
    regularity is uncertified proceeds exactly as before.
6.  No new dependencies; no unsafe; no unwrap/expect outside tests;
    `vendor/truck/**` untouched.

## Done-when

1. `cargo fmt --all -- --check`; `cargo check -p truck123d --locked
   --all-targets` green.
2. New suite `truck123d/tests/lp_wave2_sigma_min.rs` green: (a) the
   adapter on a certified-transversal fixture yields
   `RankMargin::Transversal` with sigma_min_lo > 0 matching the landed
   2x3 path's answer on the same system reduced; (b) a rank-deficient
   fixture yields `RankUncertified` (never a false floor); (c) the census
   counters are additive through accumulate/merge and the trace keys
   appear in the frozen append-only positions; (d) zero verdict drift on
   the fixture batteries.
3. Existing suites green UNMODIFIED.
4. clippy clean on the diff.
5. RESULT.json at the worktree root AFTER the code commit (COMMIT BEFORE
   RESULT).

## Stop conditions

- `anchor_mismatch`: any anchor below min - STOP.
- `device_gap`: the 3x4 Jacobian cannot enter `from_entries` without
  changing the device - STOP with the exact signature; the adapter must
  be glue only.
- `verdict_drift`: any fixture verdict would change - STOP (counter-only
  packet).
- `scope_guard`: >250 production LOC - STOP and record.

## House rules

cargoq shim on PATH is the queue; H-3 SAME-LINE opt-outs;
`vendor/truck/**` untouched; RESULT.json at the worktree root, committed
before writing it.
