# WORK PACKET CT-402A-CHART-COVER — T1: the certified chart cover is finite and total

Build-spec Wave 4, topology tranche. ONE obligation (T1): the contact
curve's parameter domain is covered by a finite set of certified chart
boxes — subdivision terminates. The engine: CT-401a's inclusion
certificate and CT-401b's exclusion predicate, driven by a
deterministic subdivision loop (house convention: subdivide the
LARGEST box first, ties by (coordinate index, box id); a box is
terminal iff it includes (chart accepted), excludes, or reaches
MIN_BOX — and MIN_BOX reaching is an escalation-worthy event only if
it happens on a fixture with known topology, otherwise it is the
honest `CoverIncomplete` refusal).

```yaml
id:          CT-402A-CHART-COVER
contract:    [CT-402A-CHART-COVER]
class:       design
crates:      [truck123d]
depends_on:  [CT-000-ATLAS-CONTRACT-SHIM]
needs:       [CT-000-ATLAS-CONTRACT-SHIM]
write_allow:
  - truck123d/src/atlas/cover.rs
  - truck123d/tests/atlas_cover.rs
read_allow:
  - docs/CONTACT_ATLAS_SPEC.md
  - docs/THEORY_GAPS_ADMISSION_CONTACT.md
tests_required: [truck123d/tests/atlas_cover.rs]
anchors:
  - {id: A1, min: 1,  cmd: "grep -cE '\\bmod atlas\\b' truck123d/src/lib.rs"}
  - {id: A2, min: 6,  cmd: "grep -cE '\\bpub (struct|enum|fn|trait)\\b' truck123d/src/atlas/chart_inclusion.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

Anchors: A2 re-scoped 2026-09-15 (main session): the original min 9 was
authored BEFORE CT-401a landed and demanded a surface the landed API does
not have; the landed chart_inclusion.rs carries exactly 6 public items
(`git show 5097de9`) and the anchor's semantic is presence of the
inclusion API this packet consumes, not its size. Floor re-set to the
measured landed count (6 >= 6). Re-measure at dispatch.

## Pre-made judgements

1. Termination is by exclusion + inclusion + MIN_BOX refusal — no
   heuristic early exit, no tolerance.
2. The cover is per-contact-curve-component-seed; global uniqueness of
   components is CT-402b, NOT here.
3. `CoverIncomplete` (a MIN_BOX box that neither includes nor
   excludes) is a typed refusal at integration, never silently dropped
   — a dropped box is exactly the silent-unsoundness class.

## Done-when

1. `cargo test -p truck123d --test atlas_cover --locked` green:
   (a) two transversal boxes: the cover is finite, every terminal box
   is included or excluded, count matches a hand-computed bound on the
   analytic line intersection; (b) a tangential contact: cover
   terminates with `CoverIncomplete` refused on the tangential region
   (adversarial); (c) determinism: identical cover on repeated runs
   (box ids, order, count).
2. fmt clean; clippy clean on the diff. `RESULT.json` AT THE WORKTREE
   ROOT with per-fixture terminal-box counts.
