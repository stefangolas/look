# WORK PACKET CT-402B-CONTINUATION-CLOSURE — T2+T3: adjacency and component closure

Build-spec Wave 4, topology tranche. TWO obligations: (T2) adjacency —
two terminal chart boxes are adjacent iff their boxes overlap on a
shared face and the overlap contains a certified branch point
(Krawczyk-checked, reusing CT-401a); (T3) component closure — the
adjacency graph's connected components are closed: every box adjacent
to a component is in it, and the component set covers all included
boxes.

```yaml
id:          CT-402B-CONTINUATION-CLOSURE
contract:    [CT-402B-CONTINUATION-CLOSURE]
class:       design
crates:      [truck123d]
depends_on:  [CT-000-ATLAS-CONTRACT-SHIM]
needs:       [CT-000-ATLAS-CONTRACT-SHIM]
write_allow:
  - truck123d/src/atlas/continuation.rs
  - truck123d/tests/atlas_continuation.rs
read_allow:
  - docs/CONTACT_ATLAS_SPEC.md
  - docs/THEORY_GAPS_ADMISSION_CONTACT.md
tests_required: [truck123d/tests/atlas_continuation.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE '\\bmod atlas\\b' truck123d/src/lib.rs"}
  - {id: A2, min: 7, cmd: "grep -cE 'TraceSpanResidual' truck123d/src/atlas/contract.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

WAVE-MODE FLATTENED 2026-09-15 (owner directive): this packet consumes SYNTHETIC chart-box fixtures (a local SyntheticChartBox struct this packet owns: parameter box + marching coordinate + certificate record), not CT-402a's landed output. Production substitution + seam composition happen at CT-500; integration mismatches are amendments to the owning packet via --resume, never redispatches.

## Pre-made judgements

1. Adjacency overlap tests use the landed interval ops with outward
   rounding; a shared-face overlap that Krawczyk-refuses is NOT
   adjacent (honest negative) — the cover's finiteness (CT-402a) is
   what makes this decidable.
2. Component identity = union-find over boxes; no geometric merging of
   components that touch at single points — point contact between
   components is the isolated-event case (CT-406), refused here as
   `AmbiguousAdjacency` when the overlap is a certified single point.
3. Union-find is over box ids with canonical tie-break; component
   representatives are the minimum box id (determinism).

## Done-when

1. `cargo test -p truck123d --test atlas_continuation --locked` green:
   (a) a single straight-line contact yields ONE component whose boxes
   chain end-to-end (adjacency pairs verified); (b) two disjoint
   contact curves yield two components with zero adjacency edges
   between them; (c) a figure-eight crossing (two branches through one
   point) refuses the crossing box as `AmbiguousAdjacency`
   (adversarial — this is the CT-406 handoff); (d) determinism:
   bit-identical component sets on repeated runs.
2. fmt clean; clippy clean on the diff. `RESULT.json` AT THE WORKTREE
   ROOT with per-fixture component/edge counts.
