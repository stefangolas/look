# WORK PACKET CT-403B-APPROXIMANT-REMAINDER — P10 at k=1: Hermite approximant with certified remainder

Build-spec Wave 4, tube tranche. ONE obligation: on each seam-split
chart sub-interval, build the order-k Hermite/Taylor polynomial
approximant of the contact curve from CT-403a's derivative enclosures,
and certify the remainder bound `|curve - approximant| <= r(s)` over
the sub-interval — the tube radius field, as an interval in the
parameter.

```yaml
id:          CT-403B-APPROXIMANT-REMAINDER
contract:    [CT-403B-APPROXIMANT-REMAINDER]
class:       design
crates:      [truck123d]
depends_on:  [CT-000-ATLAS-CONTRACT-SHIM]
needs:       [CT-403A-DERIVATIVE-ENCLOSURES]
write_allow:
  - truck123d/src/atlas/trace_approx.rs
  - truck123d/tests/atlas_trace_approx.rs
read_allow:
  - docs/CONTACT_ATLAS_SPEC.md
  - docs/THEORY_GAPS_ADMISSION_CONTACT.md
tests_required: [truck123d/tests/atlas_trace_approx.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE '\\bmod atlas\\b' truck123d/src/lib.rs"}
  - {id: A2, min: 2, cmd: "grep -cE 'Enclosure|enclosure' truck123d/src/atlas/trace_deriv.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

Anchor A2 floor presumes landed CT-403a. Re-measure at dispatch.

## Pre-made judgements

1. The approximant is the Taylor polynomial at the sub-interval
   midpoint with coefficients from the enclosure MIDPOINTS, and the
   remainder is certified by the enclosure of the (k+1)-th derivative
   times the standard Taylor remainder factor — all outward-rounded.
   No Hermite interpolation variant decisions left to the worker: the
   midpoint-Taylor form is fixed by this packet.
2. The remainder uses the WORST-CASE (k+1)-th derivative enclosure
   over the sub-interval — loose but sound; tightening is 403d's
   business via k.
3. The radius field r(s) is an interval in s; a radius exceeding the
   chart box's half-width refuses `TubeRadiusExcessive` for that
   sub-interval (honest: the tube would leave the chart's validity) —
   the caller subdivides.

## Done-when

1. `cargo test -p truck123d --test atlas_trace_approx --locked` green:
   (a) plane-plane line contact: the order-1 approximant is the line
   itself, remainder identically the interval [0,0] (exact case,
   outward rounding must not lift zero); (b) a curved rational Bezier
   contact with hand-derived analytic curve: the certified remainder
   bound contains the true max error and is within 10x of it (the
   tightness assertion); (c) a knot-crossing chart: the radius field
   respects the seam split — no radius spans a knot; (d) determinism
   bit-for-bit.
2. fmt clean; clippy clean on the diff. `RESULT.json` AT THE WORKTREE
   ROOT with per-fixture max radius / true error ratios.
