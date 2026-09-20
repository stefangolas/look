# WORK PACKET LP-W3-A3-ABSENCE — apply the absence certificate: certified no-curve leaf completion without the dovetail

Wave III.1 of `docs/EXCLUSION_FIRST_BUILD_SPEC.md` - the A3 application,
where the 4x lives. The A3 theorem (verified, owner): regularity +
transverse boundary + NLT + empty certified boundary => ABSENCE. S1 landed
the counter-derived predicate `absence_certificate(census: &SeedCensus)
-> bool` and the regularity records (LP-WAVE2-SIGMA-MIN); T2 strengthened
the NLT evaluation; E5 tightened leaf exclusion. This packet consumes
them: a leaf whose census satisfies the premises finishes as CERTIFIED
NO-CURVE without ever entering the direction dovetail. Owner directive
2026-09-20: Wave III ships without readout gating.

```yaml
id:          LP-W3-A3-ABSENCE
contract:    [LP-W3-A3-ABSENCE]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-S1-MEASUREMENT-SHIM, LP-W1-MECHANICAL-EVAL, LP-WAVE2-T2-STRENGTHEN, LP-WAVE2-SIGMA-MIN, LP-WAVE2-E5-TRANSPLANT]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_w3_a3_absence.rs
read_allow:
  - docs/EXCLUSION_FIRST_BUILD_SPEC.md
  - truck123d/tests/lp_s1_measurement_shim.rs
  - truck123d/tests/lp_wave2_sigma_min.rs
tests_required: [truck123d/tests/lp_w3_a3_absence.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn interior_critical_seeds' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn seed_pair_over_leaves' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn leaf_exclusion' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 28, ctx_tokens: 90000}
```

## Pre-made judgements

1.  **The applied predicate is frozen**:
    `pub fn absence_certificate_applies(census: &SeedCensus, regularity:
    bool) -> bool` in characteristic.rs =
    `absence_certificate(census) && regularity`. The S1 predicate's
    semantics are NOT rederived; the regularity conjunct is the A3(i)
    premise (SIGMA-MIN's census records), added at application time
    because the frozen S1 signature predates the regularity wiring.
2.  **Where it applies**: in the per-leaf seed path
    (`seed_pair_over_leaves` / its per-leaf callee), AFTER the existing
    cheap devices (leaf exclusion, zero-free component, loop-free prune)
    and BEFORE `interior_critical_seeds`' direction dovetail. A leaf
    that qualifies returns a certified no-curve outcome; every other
    leaf proceeds EXACTLY as before.
3.  **The dovetail stays reachable, unchanged** (spec section 2, the
    backstop): this packet adds an EARLY exit, it does not touch the
    dovetail's budget arithmetic, direction enumeration, or typed
    refusals. A leaf that fails the predicate dovetails as today.
4.  **Soundness bar, absolute**: a leaf completed as certified no-curve
    must be one where the premises genuinely hold (every face's census
    exhaustive - nothing dropped at the floor - boundary transverse,
    zero certified boundary roots, NLT passed, regularity certified).
    Any fixture where the old path certified seeds/curves but the new
    path claims absence is an instant STOP.
5.  **Census visibility**: the applied predicate's outcomes are counted
    (`a3_absence_exits` on SeedCensus, usize, serde-default, additive;
    mirrored on PairProjectionCensus; trace keys appended at END per the
    frozen rule). The counters make the 4x claim MEASURABLE at the
    wave-end comparison without gating anything.
6.  No new dependencies; no unsafe; no unwrap/expect outside tests;
    `vendor/truck/**` untouched.

## Done-when

1. `cargo fmt --all -- --check`; `cargo check -p truck123d --locked
   --all-targets` green.
2. New suite `truck123d/tests/lp_w3_a3_absence.rs` green: (a) a fixture
   leaf satisfying all premises completes as certified no-curve WITHOUT
   invoking the dovetail (assert the dovetail was not entered - e.g.
   directions-tried counter == 0); (b) each premise broken in isolation
   falls through to the dovetail (the backstop fires); (c) certified
   sets on the L2/L3/RES-POLY batteries equal-or-grown; (d) the
   `a3_absence_exits` counters are additive and trace-visible.
3. Existing suites green UNMODIFIED.
4. clippy clean on the diff.
5. RESULT.json at the worktree root AFTER the code commit (COMMIT BEFORE
   RESULT).

## Stop conditions

- `anchor_mismatch`: any anchor below min - STOP.
- `absence_lying`: any fixture where absence is claimed but the old path
  certified geometry - STOP immediately (unsound; the theorem's premises
  are not what the counters say they are).
- `premise_gap`: a premise of the A3 theorem has no census-derived input
  (something the counters cannot see) - STOP with the exact premise;
  do not approximate.
- `scope_guard`: >300 production LOC - STOP and record.

## House rules

cargoq shim on PATH is the queue; H-3 SAME-LINE opt-outs;
`vendor/truck/**` untouched; RESULT.json at the worktree root, committed
before writing it.
