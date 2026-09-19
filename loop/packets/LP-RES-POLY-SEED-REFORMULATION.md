# WORK PACKET LP-RES-POLY-SEED-REFORMULATION — exact denominator clearing + preconditioned localization at leaf scale

Layer 1 of the runtime-recovery program, amended twice: by the M1/M2
code-reading finding (`loop/results/M1-M2-CENSUS-STRUCTURE.json` — the
amortization multiplier does not exist, A=1) and by the owner review that
withdrew cell-level exclusion as a standalone mechanism (a full-box
inclusion can never exclude a box containing a curve, and transversal
pairs contain zeros by SSI verdict — exclusion is meaningful ONLY at leaf
scale, which is LP-SEED-DOMAIN-WIRING's deliverable).

This packet is therefore the **convergence exponent on the leaf-scale
seed search**: it must land after the wiring packet and before any
subdivision-depth budget is calibrated, or the budget gets tuned against
the raw (linearly-convergent) inclusion and locks in depth the centered
form would not need. Natural interval extension converges linearly in box
width; the centered/mean-value form converges quadratically — at bisection
factor 16 per level in R^4, the difference is exponential in the saved
depth.

Three changes, all exact, none a relaxation:

1. **Denominator clearing.** The contact system's components are currently
   differences of quotients, `G_i = P1_i/w1 - P2_i/w2`; outward-rounded
   interval division is the dominant overestimation source and explains why
   unit-weight synthetics certify while real rational pairs produce
   `proposals=0`. Replace with the polynomial form
   `G_poly_i = w2 * P1_i - w1 * P2_i`: identical zero set wherever
   `w1, w2 > 0` (guaranteed for valid patches; a nonpositive weight
   INTERVAL over the probed box is a typed refusal at the boundary, not a
   runtime condition). Two outward divisions become two multiplies and a
   subtract.
2. **Preconditioned localization predicate.** Apply the midpoint-inverse
   preconditioner inside the per-direction localization, so the tested
   predicate is scaled to a near-identity system. Certificate preservation:
   with `mu = w1*w2`, `G_poly = mu * G` and
   `J_poly = mu * (J + G * grad(log mu))`; the second term vanishes at
   `G = 0`, so the midpoint-preconditioned Krawczyk operator is identical —
   the same zeros certify. Record this argument in RESULT.
3. **Leaf-scale exclusion (the admissible form of the withdrawn
   mechanism).** At leaf-box scale, `0 not-in incl(G_poly, leaf)` IS
   reachable for leaves the curve does not cross: the per-leaf seed attempt
   gains an exclusion pre-check that refuses the LEAF in microseconds
   (counted as `seed_leaf_excluded`) before its directions run. The
   per-pair aggregate semantics stay as the wiring packet defined them.

Scope guard: ~250-450 production LOC.

```yaml
id:          LP-RES-POLY-SEED-REFORMULATION
contract:    [LP-RES-POLY-SEED-REFORMULATION]
class:       design
crates:      [truck123d]
needs:       [LP-DIAG-1-STAGE-COUNTERS, LP-SEED-DOMAIN-WIRING]
depends_on:  [LP-SEED-DOMAIN-WIRING]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_res_poly_seed.rs
read_allow:
  - loop/results/M1-M2-CENSUS-STRUCTURE.json
  - loop/results/LP-CW1-F1-ENGINE-COVER.json
  - docs/DIAGNOSTICS.md
tests_required: [truck123d/tests/lp_res_poly_seed.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn seed_pair' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 8, cmd: "grep -cE 'CharacteristicConfig' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 4, cmd: "grep -cE 'loop_free_prune' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'seed_and_project' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'stage_seed_begin' truck123d/src/bd_bridge.rs"}
budget:      {turns: 35, ctx_tokens: 120000}
```

## Judgements

1.  **Scoped survey first (judgement 0) — now the DOMINANT RISK check**:
    with A=1 the boundary term is un-amortizable and per-pair; if the
    boundary stage's 2N2R2 face solve evaluates the same rational
    quotient residual, clearing applies there too and the win roughly
    triples (~23,000 s on engine_cover's reconstructed wall); if it
    evaluates polynomial/homogeneous hull machinery with no division, the
    boundary term is NOT this packet's problem and its cost stands until
    measured. Locate the boundary stage's inclusion sites, record which
    formulation they evaluate, and — if clearing applies and the site is
    inside this write set — apply it; if the site is outside the write
    set, record it as the named follow-up with the measured stake. Do not
    expand scope unilaterally, and do not silently skip the check: this
    survey's answer gates whether the program's wall target is reachable
    at all.
2.  **No per-node direction loop (charter constraint from the owner
    review).** The dovetail is NOT to be wrapped in subdivision: a
    branch-and-prune tree of N nodes x 24 sweeps is worse than the
    full-box search it replaces. Under the wiring packet's leaf-box
    search, each leaf gets the seed attempt on a tiny box; if this
    packet's tighter inclusion makes the direction loop's role as
    proposal generator vestigial at leaf scale (a direct contraction /
    exclusion test suffices), implement THAT and record the dovetail's
    demotion — the direction loop is not sacred.
3.  **The polynomial form must stay exact.** `G_poly` is computed from the
    SAME polynomial coefficients the quotients use — no re-approximation,
    no degree change, no reparameterization. The weight functions are the
    patches' own rational weights, evaluated as intervals; the
    nonpositive-weight typed refusal fires when `incl(w1)` or `incl(w2)`
    does not contain strictly positive values over the box.
4.  **Counter taxonomy**: the new typed refusal `no_zero_in_cell` is
    counted alongside (not replacing) `seed_direction_unresolved`;
    `trace_projection` gains `no_zero_in_cell=...` in the seed_codes
    histogram naturally. Every DIAG-1 stage counter keeps its meaning; the
    seed stage's population is expected to SHIFT (some refused pairs now
    certify, some refuse no_zero_in_cell) — that shift IS the measured
    deliverable, recorded x2.
5.  **Determinism**: fixed emission order, no RNG, canonical tie-breaking
    as everywhere in the atlas. The two-run bar applies to the full
    counter set.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green.
2. New suite `truck123d/tests/lp_res_poly_seed.rs` green on BOTH profiles:
   (a) a rational fixture with a known interior zero is certified by the
   reformed path (the zero's known location is contained in the certified
   enclosure); (b) a rational fixture with a zero-free box refuses
   `no_zero_in_cell` (not `seed_direction_unresolved`); (c) unit-weight
   fixtures: behavior byte-identical to the pre-packet path (at `w = 1`
   the polynomial form IS the old form — this is the F1-boundary control);
   (d) the certificate-preservation argument is exercised: the reformed
   Krawczyk operator reproduces the pre-reform certification on a fixture
   with a recorded expected zero.
3. Existing suites green unmodified (atlas battery, megaport protocol,
   2p/2n2/2n2r2/2n3; the 3 recorded pre-existing atlas_selector_semantics
   failures excepted as usual).
4. clippy clean on the diff (the 5 recorded pre-existing bd_bridge
   warnings excepted).
5. RESULT.json at the worktree root AFTER the commit (COMMIT BEFORE
   RESULT).

## Stop conditions

- `anchor_mismatch`: any measured anchor below its min — STOP.
- `weights_not_separable`: if the contact system's quotient structure is
  not of the form `P1/w1 - P2/w2` per component (e.g. the adapter already
  pre-multiplies, or the carrier formulation differs) — STOP and record
  the actual structure; the clearing argument must be re-derived against
  reality before any code changes.
- `certificate_regression`: any certified pair losing certification, or
  any certified enclosure failing to contain its pre-reform counterpart's
  certified point on the fixtures — STOP.
- `scope_guard`: >450 production LOC — STOP.

## House rules

cargoq shim (the `cargo` on PATH IS the queue shim); H-3 same-line
opt-outs; no `vendor/truck/**` or `corpus/ttc/**` edits; determinism
discipline; RESULT.json at the worktree root, committed before writing it.
