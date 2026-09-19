# WORK PACKET LP-SEED-DOMAIN-WIRING — seed the pairs on the broad-phase's certified contact boxes

The primary runtime fix, and it is wiring, not numerics. The broad-phase
already computes certified parametric contact boxes per pair:
`hull_contact_leaf_boxes(p, q, SSI_CENSUS_DEPTH)` descends the de Casteljau
subdivision of both parameter squares to depth 5 and returns the leaf
`(ParamCell, ParamCell)` pairs whose hulls cannot be certified separated —
the intersection curve's location, localized. Measured population: ~3.2
leaf boxes per pair on engine_cover (30,263 over 9,444 pairs).

Today this function has exactly one consumer, which counts the leaves
(`hull_contact_fragments` -> `.len()`), and the boxes are discarded:
`pair_projection_census` seeds every pair on the FULL `[0,1]^4` domain
(bd_bridge.rs: `let cell = [[0.0, 1.0]; 4]` outside the pair loop). An
interval inclusion over the full domain is ~2^5 = 32x wider per axis than
over a leaf box — which is why 48% of transversal pairs produce
`proposals=0` and the seed stage dominates the wall. This packet wires the
leaf boxes into the seed stage.

Scope guard: ~150-300 production LOC.

```yaml
id:          LP-SEED-DOMAIN-WIRING
contract:    [LP-SEED-DOMAIN-WIRING]
class:       design
crates:      [truck123d]
needs:       [LP-DIAG-1-STAGE-COUNTERS]
depends_on:  [LP-DIAG-1-STAGE-COUNTERS]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/tangent_tube.rs
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_seed_domain_wiring.rs
read_allow:
  - loop/results/M1-M2-CENSUS-STRUCTURE.json
  - loop/results/LP-CW1-F1-ENGINE-COVER.json
  - docs/DIAGNOSTICS.md
tests_required: [truck123d/tests/lp_seed_domain_wiring.rs]
anchors:
  - {id: A1, min: 2, cmd: "grep -cE 'hull_contact_leaf_boxes' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'seed_pair\\(' truck123d/src/bd_bridge.rs"}
  - {id: A2b, min: 1, cmd: "grep -cE 'seed_pair\\(' truck123d/src/atlas/tangent_tube.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'stage_seed_begin' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'seed_and_project' truck123d/src/bd_bridge.rs"}
budget:      {turns: 25, ctx_tokens: 100000}
```

## Judgements

1.  **The seed attempt runs per leaf box, not per pair on the unit cell.**
    For each transversal candidate pair: obtain
    `hull_contact_leaf_boxes(p, q, SSI_CENSUS_DEPTH)` (already computed
    upstream for the `fragments` counter — reuse the computation, do not
    run it twice), and run the existing seed attempt
    (`seed_pair`'s boundary test + dovetail + Krawczyk, unchanged
    internals) on each leaf box until a seed certifies. The pair-level
    outcome aggregates over its leaf boxes: certified if ANY leaf yields a
    certified seed; refused otherwise, typed
    `seed_direction_unresolved` (all leaves exhausted without a
    certificate). The unit-cell attempt is REPLACED, not added to — the
    full-box search is the defect.
2.  **Coordinate contract is load-bearing.** Seeds must be emitted in
    ABSOLUTE pair parameters. If `seed_pair`'s returned coordinates are
    relative to the passed cell, the leaf box's affine map
    (interval-exact, per `ParamCell`'s own intervals) is applied before any
    downstream consumption; the tangent tube at
    `tangent_tube.rs` (`characteristic::seed_pair` call site) must receive
    absolute coordinates. Record which contract holds in RESULT notes; a
    silent coordinate-convention mismatch here would be a wrong-geometry
    bug, so the suite must assert absolute-coordinate recovery on a
    fixture with a KNOWN zero at a known absolute location inside a
    non-unit leaf box.
3.  **Cost shape changes; the counters carry it.** Per pair: ~3 leaf boxes
    x 24 directions over ~1/32-width boxes. The DIAG-1 stage counters
    (seed_us, elapsed_us per diag) measure the difference directly; add
    `seed_leaf_boxes` (leaves consumed per pair) and
    `seed_leaf_excluded` (leaves the seed stage's own exclusion/prune
    rejects before the directions run — at leaf scale, exclusion CAN fire:
    a leaf box the curve does not cross is provably empty where the full
    box never was). The existing 20.4 counter semantics are unchanged.
4.  **No certificate relaxation.** The leaf boxes are certified by the
    landed de Casteljau + hull machinery; seeding on a sub-box of the
    domain with the same Krawczyk operator is the same certificate over a
    smaller domain. Krawczyk remains the sole admission certificate. The
    certified pair set can only grow (a pair the full-box search certified
    is re-certified by at least one leaf containing its zero — asserted by
    the no-regression criterion below); if it shrinks on any fixture,
    STOP: that is a wiring bug (a zero-bearing leaf dropped), not a
    numerical subtlety.
5.  **Boundary stage untouched.** The 2N2R2 face solve runs per pair as
    today, before the leaf-box seeding (its refusal classes keep their
    semantics). Whether the boundary stage should also consume leaf boxes
    is the §3.4 question, booked in LP-RES-POLY's survey — not here.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green.
2. New suite `truck123d/tests/lp_seed_domain_wiring.rs` green on BOTH
   profiles: (a) a rational fixture pair with a known zero certifies with
   the seed emitted at the KNOWN ABSOLUTE location (judgement 2's
   contract test); (b) a fixture pair whose curve crosses only a sub-box
   certifies from that leaf while a zero-free leaf refuses exclusion at
   leaf scale (`seed_leaf_excluded` increments); (c) a pair with zero
   contact leaves (the broad-phase separated everything) refuses without
   running any direction; (d) determinism x2 byte-identical.
3. Existing suites green unmodified (atlas battery, megaport protocol,
   2p/2n2/2n2r2/2n3; the 3 recorded pre-existing atlas_selector_semantics
   failures excepted).
4. clippy clean on the diff (recorded pre-existing warnings excepted).
5. RESULT.json at the worktree root AFTER the commit (COMMIT BEFORE
   RESULT).

## Stop conditions

- `anchor_mismatch`: any measured anchor below its min — STOP.
- `coordinates_ambiguous`: the seed coordinate contract cannot be
  established either way from the code — STOP and record; guessing here
  manufactures wrong geometry.
- `certified_pair_loss`: any fixture pair certified pre-change failing to
  certify post-change — STOP (judgement 4).
- `scope_guard`: >300 production LOC — STOP.

## House rules

cargoq shim; H-3 same-line opt-outs; no `vendor/truck/**` or
`corpus/ttc/**` edits; determinism discipline; RESULT.json at the worktree
root, committed before writing it.
