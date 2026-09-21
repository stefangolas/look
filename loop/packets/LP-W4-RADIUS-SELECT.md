# WORK PACKET LP-W4-RADIUS-SELECT — derive the certification radius from the Newton correction; kill the blind ladder

Theorem-spec A2 (the retraction's replacement): Krawczyk containment is
NOT monotone in box width (counterexample verified), so radius failures
condemn nothing. But the ladder's cost is real: up to 6 certifications
per converged candidate. This packet derives a candidate radius from the
information the pipeline already has - the Newton correction magnitude
(or equivalently the Krawczyk step) at the polished point - and tests
THAT radius first. On failure, the existing ladder runs unchanged. No
condemnation, no verdict change: strictly non-worse.

```yaml
id:          LP-W4-RADIUS-SELECT
contract:    [LP-W4-RADIUS-SELECT]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-W3-A3-ABSENCE]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_w4_radius_select.rs
read_allow:
  - docs/EXCLUSION_FIRST_BUILD_SPEC.md
  - truck123d/tests/lp_l2_float_proposers.rs
tests_required: [truck123d/tests/lp_w4_radius_select.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn krawczyk_certifies' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 2, cmd: "grep -cE 'for radius in \\[1\\.0e-6' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 24, ctx_tokens: 70000}
```

## Pre-made judgements

1.  **The derived radius**: at the polished point p with correction
    magnitude |dp| = |p - c| (or the Krawczyk step bound), test the box
    centred at c with radius r* = max(|dp|, floor) FIRST, where floor is
    a small positive constant pre-decided here: 1e-9 (the ladder's
    tightest rung). If the first certification fails, the EXISTING
    ladder runs in its existing order. The ladder is never shortened on
    failure - A2's retraction is the law.
2.  **Strictly non-worse, test-mandated**: on every fixture, the
    certification count with selection is <= the count without, and the
    certified set is IDENTICAL. Any fixture where selection increases
    certifications or moves a verdict - STOP.
3.  **The success-path win is the target**: first-hit certifications
    (the common case on well-conditioned candidates) drop from up-to-6
    to 1. Counters record `radius_selected_hits` / `radius_ladder_spins`.
4.  No new dependencies; no unsafe; no unwrap/expect outside tests;
    `vendor/truck/**` untouched.

## Done-when

1. fmt/check green; new suite green: (a) first-hit reduction on a
   well-conditioned fixture (certification count 1 vs the ladder's
   historical count, recorded); (b) certified sets IDENTICAL on all
   fixture batteries; (c) counters additive and trace-visible.
2. Existing suites green UNMODIFIED; clippy clean on the diff.
3. RESULT.json at the worktree root AFTER the code commit.

## Stop conditions

- `anchor_mismatch`: any anchor below min - STOP.
- `condemnation_gravity`: any design that skips a radius based on
  another radius's FAILURE - STOP (A2's retraction; unsound).
- `verdict_drift`: certified sets change - STOP immediately.
- `scope_guard`: >150 production LOC - STOP and record.

## House rules

cargoq shim on PATH is the queue; H-3 SAME-LINE opt-outs;
`vendor/truck/**` untouched; RESULT.json at the worktree root, committed
before writing it.
