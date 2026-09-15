# WORK PACKET CT-403C-TUBE-FLUX-BOUND — P11: the tube flux bound (spec eq. 12)

Build-spec Wave 4, tube tranche. ONE obligation: per chart
sub-interval, bound the flux contribution of the region the certified
tube could possibly cover — the eq.-12 bound that lets an UNRESOLVED
tube be safely bounded instead of subdivided forever. Inputs: the
landed CT-403b radius field, the patch's certified outward normal
enclosures (from the CT-000 residual model), and the surface element
enclosure along the tube.

```yaml
id:          CT-403C-TUBE-FLUX-BOUND
contract:    [CT-403C-TUBE-FLUX-BOUND]
class:       design
crates:      [truck123d]
depends_on:  [CT-000-ATLAS-CONTRACT-SHIM]
needs:       [CT-403B-APPROXIMANT-REMAINDER]
write_allow:
  - truck123d/src/atlas/trace_tube.rs
  - truck123d/tests/atlas_trace_tube.rs
read_allow:
  - docs/CONTACT_ATLAS_SPEC.md
  - docs/THEORY_GAPS_ADMISSION_CONTACT.md
tests_required: [truck123d/tests/atlas_trace_tube.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE '\\bmod atlas\\b' truck123d/src/lib.rs"}
  - {id: A2, min: 2, cmd: "grep -cE 'TubeRadius|radius' truck123d/src/atlas/trace_approx.rs"}
budget:      {turns: 40, ctx_tokens: 120000}
```

Anchor A2 floor presumes landed CT-403b. Re-measure at dispatch.

## Pre-made judgements

1. The bound is |Φ_ambient·n̂| enclosed over the tube × the surface
   element enclosure × the radius envelope, integrated by interval
   quadrature over the sub-interval (midpoint rule with certified
   remainder from the derivative enclosure — the same pattern as
   CT-403b, fixed here).
2. The bound is an UPPER bound only — the tube's exact flux is never
   computed here; the bound's consumer (scheduler) decides whether the
   residual budget absorbs it (that decision is CT-210/310
   integration, not here).
3. A bound exceeding the caller's residual budget refuses
   `TubeBudgetExceeded` for that sub-interval — typed, never silently
   absorbed.

## Done-when

1. `cargo test -p truck123d --test atlas_trace_tube --locked` green:
   (a) plane-plane line contact with zero tube radius: the flux bound
   is exactly [0,0]; (b) a curved contact with a hand-derived analytic
   tube flux: the certified bound contains the true value and is
   within 10x of it (tightness assertion); (c) a fat-tube adversarial
   fixture: `TubeBudgetExceeded` fires at the configured budget;
   (d) determinism bit-for-bit.
2. fmt clean; clippy clean on the diff. `RESULT.json` AT THE WORKTREE
   ROOT with per-fixture bound/true ratios and budget headroom.
