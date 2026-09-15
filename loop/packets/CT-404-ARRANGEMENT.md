# WORK PACKET CT-404-ARRANGEMENT — P12: planar arrangement of projected traces, R1–R4, seed classification (Theorem 16)

Build-spec Wave 4, arrangement tranche. ONE obligation: build the
certified planar arrangement of the projected contact traces over each
chart's projection rectangle — vertices where traces cross (certified
by the CT-400 margin at the crossing parameters), edges along tube
segments, faces as the arrangement cells — and classify each face's
seed with the Theorem 16 predicates (R1–R4 robustness rules: on-face,
on-edge, near-vertex disambiguation are all outward-rounded interval
decisions; ambiguous seeds refuse typed).

```yaml
id:          CT-404-ARRANGEMENT
contract:    [CT-404-ARRANGEMENT]
class:       design
crates:      [truck123d]
depends_on:  [CT-000-ATLAS-CONTRACT-SHIM]
needs:       [CT-000-ATLAS-CONTRACT-SHIM]
write_allow:
  - truck123d/src/atlas/arrangement.rs
  - truck123d/tests/atlas_arrangement.rs
read_allow:
  - docs/CONTACT_ATLAS_SPEC.md
  - docs/THEORY_GAPS_ADMISSION_CONTACT.md
tests_required: [truck123d/tests/atlas_arrangement.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE '\\bmod atlas\\b' truck123d/src/lib.rs"}
  - {id: A2, min: 7, cmd: "grep -cE 'TraceSpanResidual' truck123d/src/atlas/contract.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

WAVE-MODE FLATTENED 2026-09-15 (owner directive): synthetic trace/face fixtures (locally owned structures mirroring the frozen contracts), not CT-402c's landed coverage output; production substitution + seam composition at CT-500.

## Pre-made judgements

1. The arrangement is built per-chart-projection-rectangle from the
   landed projection cover (CT-402c) — NOT a global arrangement over
   the whole parameter domain; composition happens at CT-500.
2. Trace crossings are certified pairwise: two traces cross where
   their projected polylines' Krawczyk-certified enclosures intersect
   with transversal crossing (CT-400 margin at the crossing box) —
   tangent crossings refuse `TangentCrossing` (typed; junction class).
3. Face classification is by seed point per face: a certified interior
   seed is found by subdivision within the face (finite by the cover's
   finiteness); a face whose seeds all refuse refuses
   `SeedUnclassified` — never a default classification.
4. Euler's formula is the structural self-check: V − E + F per
   rectangle must equal 1 + components (asserted in the suite; a
   violation is a test failure, not a repair).

## Done-when

1. `cargo test -p truck123d --test atlas_arrangement --locked` green:
   (a) two transversal boxes: the projected traces of the contact
   curves produce an arrangement whose face count satisfies the Euler
   check and whose seed classifications match the hand-derived
   inside/outside pattern; (b) a three-curve pencil crossing at one
   point refuses the crossing as `TangentCrossing`/junction class
   (adversarial); (c) a face too thin for a certified interior seed
   refuses `SeedUnclassified` (adversarial); (d) determinism
   bit-for-bit.
2. fmt clean; clippy clean on the diff. `RESULT.json` AT THE WORKTREE
   ROOT with per-fixture V/E/F tables and seed histograms.
