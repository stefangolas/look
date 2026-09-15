# WORK PACKET CT-402C-PROJECTION-COVERAGE-JUNCTIONS — T4 projection coverage + T5 junction isolation

Build-spec Wave 4, topology tranche. TWO obligations closing the
topology: (T4) projection coverage — every parameter rectangle of the
pair's common domain is either excluded, inside a chart domain, or
refused `ProjectionIncomplete` (nothing silently uncovered); (T5)
junction isolation — a box where the contact system's Jacobian is
rank-deficient (σ_min enclosure contains 0, from the landed CT-400
margin device) is certified ISOLATED: a Krawczyk exclusion argument
proves no other singular point shares the box, so branch/junction
points are finite, typed, and handed to CT-406.

```yaml
id:          CT-402C-PROJECTION-COVERAGE-JUNCTIONS
contract:    [CT-402C-PROJECTION-COVERAGE-JUNCTIONS]
class:       design
crates:      [truck123d]
depends_on:  [CT-000-ATLAS-CONTRACT-SHIM]
needs:       [CT-402A-CHART-COVER]
write_allow:
  - truck123d/src/atlas/coverage.rs
  - truck123d/tests/atlas_coverage.rs
read_allow:
  - docs/CONTACT_ATLAS_SPEC.md
  - docs/THEORY_GAPS_ADMISSION_CONTACT.md
tests_required: [truck123d/tests/atlas_coverage.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE '\\bmod atlas\\b' truck123d/src/lib.rs"}
  - {id: A2, min: 3, cmd: "grep -cE 'Transversal|RankUncertified' truck123d/src/atlas/margin.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

Anchor A2 floor presumes landed CT-400; re-measure at dispatch.

## Pre-made judgements

1. T4's domain partition is the pair's common parameter box refined by
   the SAME subdivision discipline as CT-402a (largest-first, canonical
   tie-break) — one subdivision engine, reused, not a second one.
2. T5 isolation uses the CT-400 margin as the rank test; a singular box
   is isolated by bisection + the margin device until the singular
   region is inside a MIN_BOX box, which is then typed
   `JunctionBox(isolated)` — no analytic singularity classification
   (that is CT-406's geometry).
3. `ProjectionIncomplete` is a typed refusal at integration, never a
   dropped rectangle (silent-unsoundness class).

## Done-when

1. `cargo test -p truck123d --test atlas_coverage --locked` green:
   (a) two transversal boxes: the domain partition is total — every
   leaf is excluded/chart/junction, and the chart leaves reconnect to
   CT-402a's cover exactly; (b) a plane-plane line contact: exactly
   one junction box on the line, the rest excluded or charted;
   (c) a tangential contact: the junction region refuses as
   `ProjectionIncomplete` at MIN_BOX (adversarial — the honest limit);
   (d) determinism bit-for-bit.
2. fmt clean; clippy clean on the diff. `RESULT.json` AT THE WORKTREE
   ROOT with per-fixture leaf-class histograms (excluded/chart/
   junction/refused).
