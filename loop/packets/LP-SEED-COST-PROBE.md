# WORK PACKET LP-SEED-COST-PROBE — quotient vs cleared node cost on real-shaped patches

Measurement probe for the M0-2 anomaly (2026-09-19): the seed stage's refusal
path regressed 2-13x per pair after the lever stack landed, single-threaded,
and the leading hypothesis is RES-POLY's denominator-cleared form
(`G_poly = w2*P1 - w1*P2`, Bernstein degree (deg N + deg w) per axis) making
each branch-and-bound node's interval evaluation several times more expensive
than the pre-RES-POLY quotient evaluation (`patch_range(p) - patch_range(q)`,
two small nets plus one interval division) - possibly compounded by wider
enclosures (more nodes per leaf). RES-POLY's own RESULT recorded exactly this
gap: "the reformulation's wall effect on real rational pairs is recorded as
the design deliverable and the fixture evidence, not a fresh measurement."

This packet measures the multiplier DIRECTLY. It is bench-only: zero
production edits, zero behavior change, all code inside one new test file.

Scope guard: 0 production LOC (test/bench file only).

```yaml
id:          LP-SEED-COST-PROBE
contract:    [LP-SEED-COST-PROBE]
class:       survey
crates:      [truck123d]
needs:       []
depends_on:  []
write_allow:
  - truck123d/tests/lp_seed_cost_probe.rs
read_allow:
  - docs/SEED_STAGE_THREE_LEVER_SPEC.md
  - docs/SEED_STAGE_LEVER_REUSE_MAP.md
  - docs/RUNTIME_RECOVERY_REPORT.md
tests_required: [truck123d/tests/lp_seed_cost_probe.rs]
anchors:
  - {id: A1, min: 2, cmd: "grep -cE 'fn residual_interval' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn patch_range' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn krawczyk3' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 2, cmd: "grep -cE 'fn free_minor3' truck123d/src/atlas/characteristic.rs"}
  - {id: A5, min: 6, cmd: "grep -cE 'residual_interval' truck123d/src/bd_bridge.rs"}
budget:      {turns: 20, ctx_tokens: 80000}
```

## Pre-made judgements

1.  **Bench-only.** The write set is ONE new test file. No production file is
    touched; no behavior changes; nothing is tuned. The deliverable is
    measured numbers in RESULT.json notes and printed bench lines.
2.  **The bench builds a bench-local `CharacteristicPair`.** Implement the
    landed trait (characteristic.rs:134-151) twice over the SAME synthetic
    rational patches: (a) CLEARED - delegating to the landed
    `PatchCharPair`-style cleared evaluation exactly as the production
    adapter computes it (the post-RES-POLY semantics); (b) QUOTIENT - the
    pre-RES-POLY semantics reconstructed bench-side: per-patch range hulls
    (`patch_range`-style: numerator net range divided by weight net range,
    outward-rounded) and the quotient difference as `residual_interval`, with
    the quotient Jacobian the same way. The pair is the unit of comparison:
    identical geometry, two arithmetic formulations.
3.  **What is timed, per formulation:** (i) one `residual_interval` call over
    a fixed leaf box (the per-B&B-node evaluation cost); (ii) one
    `free_minor3` + `krawczyk3` node (the per-node certificate cost); (iii)
    the landed `seed_pair` over a fixed refusing leaf (the end-to-end
    per-leaf cost both arms). Each measurement: warmup + N repeats, report
    median and min; `std::hint::black_box` on every consumed result.
4.  **The degree grid is the headline deliverable.** Sweep rational patches
    over (deg N in {3, 4, 6} x deg w in {1, 2, 3, 4}) - bracketing the
    monocoque's real patches (bicubic OCC lofts with rational weights). For
    each grid point report the CLEARED/QUOTIENT multiplier for (i) and (iii).
    The hypothesis under test: the multiplier grows with deg w (the cleared
    tensor is (deg N + deg w) per axis vs the quotient's max(deg N, deg w)
    evaluation + one division). Also record the INTERVAL WIDTH of both forms'
    residuals on the same boxes - the enclosure-widening half of the
    hypothesis (wider enclosure => weaker pruning => more B&B nodes) is
    measured here as width ratio, so the node-count question is half-answered
    without touching the B&B.
5.  **Result consumption.** RESULT.json notes carry the full multiplier
    table. A multiplier <= 1.5x at realistic degrees REFUTES the hypothesis;
    >= 3x CONFIRMS it as the dominant term; in between means compounded with
    node-count inflation (which the sampler run + a follow-up counter would
    close). This probe NEVER changes production code either way.
6.  **Determinism.** Fixed seeds/fixtures; no timing assertions in gates
    (timings are reported, not asserted); the gate assertions are structural
    (both arms terminate, refusals match between arms on the same fixtures).

## Done-when

1. `cargo fmt --all -- --check` exit 0; `cargo check -p truck123d --locked
   --all-targets` green.
2. New suite `truck123d/tests/lp_seed_cost_probe.rs` green on BOTH dev and
   quick profiles: (a) both arms terminate on every grid point; (b) on a
   zero-free fixture both arms' residuals exclude zero (agreement); (c) on a
   curve-bearing fixture both arms refuse to exclude (agreement); (d) the
   multiplier table prints and is recorded in RESULT notes; (e) determinism:
   repeated runs byte-identical excluding timing values.
3. Existing suites green unmodified (no production change - the standard
   battery: lp_seed_leaf_accounting, lp_l2_float_proposers, lp_l3_sign_test).
4. clippy clean on the new file (recorded pre-existing warnings excepted).
5. RESULT.json at the worktree root AFTER the code commit (COMMIT BEFORE
   RESULT), with the multiplier table in notes.

## Stop conditions

- `anchor_mismatch`: any measured anchor below its min - STOP, record.
- `trait_not_benchable`: the `CharacteristicPair` trait cannot be implemented
  bench-side (private types, sealed trait, missing contract docs) - STOP and
  record the exact obstruction; do NOT edit production to make it benchable.
- `degree_grid_out_of_scope`: real patch degrees fall outside the swept grid -
  extend the grid, record, continue.
- `scope_guard`: any production LOC change - STOP immediately.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the queue
shim). Do not invoke cargo by absolute path; do not unset the shim. H-3
same-line opt-outs for float comparisons in tests. No `vendor/truck/**` or
`corpus/ttc/**` edits. RESULT.json at the worktree root, committed before
writing it.
