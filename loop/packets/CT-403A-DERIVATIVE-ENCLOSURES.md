# WORK PACKET CT-403A-DERIVATIVE-ENCLOSURES — P9: certified derivative enclosures through order k+1, seam-split at knots

Build-spec Wave 4, tube tranche. ONE obligation: for a chart's
marching coordinate, enclose the contact curve's derivatives through
order k+1 (k=1 initially) as interval functions of the chart
parameter, with SEAM SPLITTING at spline knots — an enclosure never
spans a knot (continuation across knots is undefined; the knot is a
typed event, not an inconvenience).

```yaml
id:          CT-403A-DERIVATIVE-ENCLOSURES
contract:    [CT-403A-DERIVATIVE-ENCLOSURES]
class:       design
crates:      [truck123d]
depends_on:  [CT-000-ATLAS-CONTRACT-SHIM]
needs:       [CT-402A-CHART-COVER]
write_allow:
  - truck123d/src/atlas/trace_deriv.rs
  - truck123d/tests/atlas_trace_deriv.rs
read_allow:
  - docs/CONTACT_ATLAS_SPEC.md
  - docs/THEORY_GAPS_ADMISSION_CONTACT.md
tests_required: [truck123d/tests/atlas_trace_deriv.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE '\\bmod atlas\\b' truck123d/src/lib.rs"}
  - {id: A2, min: 9, cmd: "grep -cE '\\bpub (struct|enum|fn|trait)\\b' truck123d/src/atlas/cover.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

Anchor A2 floor presumes landed CT-402a. Re-measure at dispatch.

## Pre-made judgements

1. Derivative enclosures are automatic differentiation in interval
   arithmetic over the landed rational spline evaluators — outward
   rounded at every op. No finite differences, no sampling.
2. Knot handling: the chart parameter interval is split at knots
   BEFORE enclosure; each sub-interval carries the identity of its
   spline segment. Enclosure width may blow up near a knot — that is
   the seam doing its job, not a defect.
3. The enclosure order k+1 is a const generic on the enclosure type
   (k=1 instantiates order 2); CT-403d flips the constant — no code
   change beyond the constant and its tests.

## Done-when

1. `cargo test -p truck123d --test atlas_trace_deriv --locked` green:
   (a) a plane-plane line contact: the enclosure of the first
   derivative contains the analytic constant derivative and is tight
   (width < 1e-9 relative); (b) a spline-spline transversal contact
   crossing one knot: the enclosure SPLITS at the knot — no interval
   spans it (asserted structurally); (c) a curved contact: the
   enclosure contains the analytically computed derivative of a
   hand-derived rational Bezier contact (ground truth fixture);
   (d) determinism bit-for-bit.
2. fmt clean; clippy clean on the diff. `RESULT.json` AT THE WORKTREE
   ROOT with per-fixture enclosure widths (the tightness telemetry).
