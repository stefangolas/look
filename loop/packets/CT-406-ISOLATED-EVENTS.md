# WORK PACKET CT-406-ISOLATED-EVENTS — P19/Theorem 19: the O(Δ log) event path for vertices and junctions

Build-spec Wave 4, final core packet. ONE obligation: the certified
event path for ISOLATED topology events — vertices of the contact
graph and junction boxes handed over by CT-402c's isolation — computed
in O(Δ log) instead of falling back to the covering fallback. The
event path replaces generic subdivision with a direct certified
evaluation at the event box: the margin device proves the isolation,
the Krawczyk device proves the local branch count, and the event's
flux contribution is the certified point-evaluation envelope.

```yaml
id:          CT-406-ISOLATED-EVENTS
contract:    [CT-406-ISOLATED-EVENTS]
class:       design
crates:      [truck123d]
depends_on:  [CT-000-ATLAS-CONTRACT-SHIM]
needs:       [CT-402C-PROJECTION-COVERAGE-JUNCTIONS]
write_allow:
  - truck123d/src/atlas/events.rs
  - truck123d/tests/atlas_events.rs
read_allow:
  - docs/CONTACT_ATLAS_SPEC.md
  - docs/THEORY_GAPS_ADMISSION_CONTACT.md
tests_required: [truck123d/tests/atlas_events.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE '\\bmod atlas\\b' truck123d/src/lib.rs"}
  - {id: A2, min: 3, cmd: "grep -cE 'JunctionBox|ProjectionIncomplete' truck123d/src/atlas/coverage.rs"}
budget:      {turns: 40, ctx_tokens: 120000}
```

Anchor A2 floor presumes landed CT-402c. Re-measure at dispatch.

## Pre-made judgements

1. An event is (junction box, branch count k) with k certified by the
   Krawczyk device counting roots in the box; k=2 (transversal
   crossing of two branches) is the canonical case the fixtures cover;
   k>=3 refuses `UncertifiedBranchCount` (typed) — triple points are
   the covering fallback's business in this program.
2. The event's flux contribution is the point-envelope of the residual
   flux at the certified event parameters (outward-rounded), added to
   the face sums at integration — the contribution is a BOUNDED
   envelope, not an exact value, and the envelope width enters the
   budget like a tube correction.
3. Adjacency of events to faces is read from the landed arrangement
   (CT-404) — this packet does not re-derive incidence.

## Done-when

1. `cargo test -p truck123d --test atlas_events --locked` green:
   (a) two transversal boxes: the crossing vertex certifies with
   branch count 2 and the O(Δ log) path terminates in bounded work
   (work counter asserted against a bound, proving the complexity
   class on the fixture); (b) a triple point fixture refuses
   `UncertifiedBranchCount` (adversarial); (c) an event's envelope
   contains the analytic flux contribution of a hand-derived crossing;
   (d) determinism bit-for-bit.
2. fmt clean; clippy clean on the diff. `RESULT.json` AT THE WORKTREE
   ROOT with per-fixture work counts and envelope widths.
