# WORK PACKET LP-WAVE2-HULL-GATE — promote W2's hull-separation histogram to a certified no-curve exit

Wave II.1 of `docs/EXCLUSION_FIRST_BUILD_SPEC.md`. W2
(LP-W2-G2-HULL-HISTOGRAM) landed `hull_gate.rs` with the frozen surface
`separation_depth_histogram(pair) -> HullSeparationCensus` - a counter-
only instrument measuring at what adaptive-subdivision depth the certified
`separation_certificate` (vendor truck-certified/src/bvh.rs:532) fires per
candidate pair. This packet promotes that counter to CONTROL FLOW: when
the control hulls separate at a certified margin, the pair's seed stage
exits no-curve WITHOUT the leaf cover or the dovetail. Owner directive
2026-09-20: Wave II ships without readout gating (the histogram readout
is not consulted; the device's soundness argument governs).

```yaml
id:          LP-WAVE2-HULL-GATE
contract:    [LP-WAVE2-HULL-GATE]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-S1-MEASUREMENT-SHIM, LP-W2-G2-HULL-HISTOGRAM]
write_allow:
  - truck123d/src/atlas/hull_gate.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_wave2_hull_gate.rs
read_allow:
  - docs/EXCLUSION_FIRST_BUILD_SPEC.md
  - truck123d/tests/lp_w2_g2_hull_histogram.rs
  - truck123d/tests/lp_s1_measurement_shim.rs
tests_required: [truck123d/tests/lp_wave2_hull_gate.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'struct PairProjectionCensus' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn seed_pair_over_leaves' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 28, ctx_tokens: 90000}
```

## Pre-made judgements

1.  **The gate is exact, float search only as a hint** (the A1
    consequence-2 discipline): the separation verdict comes from the
    certified `Expansion` sign row inside `separation_certificate`; the
    float direction search only proposes candidate directions. A gate
    exit claims "no characteristic curve in this pair" ONLY on a
    certified separation; anything else falls through to the existing
    pipeline unchanged.
2.  **Where the gate sits**: ahead of the leaf cover in the per-pair seed
    path - the earliest point where both operands' Euclidean control nets
    are available. The exit is a certified no-curve result counted in the
    census (a new SeedCensus field `hull_gate_exits`, usize,
    `#[serde(default)]`, additive; mirrored on PairProjectionCensus;
    trace keys appended at the END per the frozen rule; the per-pair
    `hull_sep_diag` line gains `gate=` appended LAST).
3.  **Refusal semantics**: a certified hull separation is NOT a typed
    refusal - it is a certified-excluded pair (the same class as an
    excluded leaf, and the reason the pair never needed seeds). The
    typed refusal vocabulary is unchanged; `NoContactCurve`'s existing
    meaning is untouched. If the fixtures require a new refusal class,
    STOP - that is a spec gap, not a packet decision.
4.  **The histogram surface stays frozen**: `HullSeparationCensus` and
    `separation_depth_histogram` keep their W2 signatures (the W2
    contract exists so Wave II.1 does not touch the census body twice);
    the gate consumes the same device through a new
    `pub fn hull_gate_exit(pair) -> bool` in hull_gate.rs (counter ->
    control flow without renaming anything).
5.  **Soundness bar, absolute**: certified set equal-or-grown on every
    fixture battery; a pair the gate exits must be one whose
    characteristic system provably has no solution (the A1 identity's
    control-hull separation argument). Any fixture where the gate exits
    but the old path found certified seeds is an instant STOP.
6.  No new dependencies; no unsafe; no unwrap/expect outside tests;
    `vendor/truck/**` READ-ONLY (separation_certificate is consumed, not
    modified).

## Done-when

1. `cargo fmt --all -- --check`; `cargo check -p truck123d --locked
   --all-targets` green.
2. New suite `truck123d/tests/lp_wave2_hull_gate.rs` green: (a) a
   separated-net fixture pair (known ground truth: no curve) exits at
   the gate with the census counters recording it; (b) an intersecting
   fixture pair does NOT exit (falls through, identical verdict to the
   pre-packet path); (c) certified sets on the L2/L3/RES-POLY batteries
   are equal-or-grown; (d) the trace keys appear in the frozen
   append-only positions and the landed per-pair line shapes are
   byte-identical with the new key appended last.
3. Existing suites green UNMODIFIED.
4. clippy clean on the diff.
5. RESULT.json at the worktree root AFTER the code commit (COMMIT BEFORE
   RESULT).

## Stop conditions

- `anchor_mismatch`: any anchor below min - STOP.
- `gate_lying`: the gate exits on any fixture where the old path
  certified seeds or a curve - STOP immediately (unsound).
- `device_gap`: `separation_certificate` cannot serve the gate without
  modification - STOP; vendor is read-only.
- `scope_guard`: >300 production LOC - STOP and record.

## House rules

cargoq shim on PATH is the queue; H-3 SAME-LINE opt-outs;
`vendor/truck/**` untouched; RESULT.json at the worktree root, committed
before writing it.
