# WORK PACKET CT-405B-RESOLVED-FLUX-RATIONAL — RI1: the rational case via the landed reciprocal-power machinery

Build-spec Wave 4, flux tranche, last core obligation. ONE obligation:
extend CT-405a's Green-contour flux to RATIONAL contour segments (the
contact curve between two rational spline patches is rational, not
polynomial) by composing the landed FHC-G1 reciprocal-power machinery
with the CT-405a exact-contour structure. The rational integrand's
antiderivative reduces to reciprocal-power sums per the FHC-G1
certificate; the tube correction and orientation contract are
inherited unchanged from CT-405a.

```yaml
id:          CT-405B-RESOLVED-FLUX-RATIONAL
contract:    [CT-405B-RESOLVED-FLUX-RATIONAL]
class:       design
crates:      [truck123d]
depends_on:  [CT-000-ATLAS-CONTRACT-SHIM]
needs:       [CT-405A-RESOLVED-FLUX-POLY]
write_allow:
  - truck123d/src/atlas/flux_rational.rs
  - truck123d/tests/atlas_flux_rational.rs
read_allow:
  - docs/CONTACT_ATLAS_SPEC.md
  - docs/THEORY_GAPS_ADMISSION_CONTACT.md
tests_required: [truck123d/tests/atlas_flux_rational.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE '\\bmod atlas\\b' truck123d/src/lib.rs"}
  - {id: A2, min: 2, cmd: "grep -cE 'ContourOrientationUncertified|reciprocal' truck123d/src/atlas/flux_poly.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

Anchor A2 floor presumes landed CT-405a. Re-measure at dispatch.

## Pre-made judgements

1. The reciprocal-power reduction is FHC-G1's, unchanged: the worker
   composes, does not re-derive. Any place the composition needs a
   FHC-G1 behavior change is a SPEC_GAP (escalate, do not patch
   landed machinery).
2. Poles of the rational integrand INSIDE a face refuse
   `RationalPoleInsideFace` (typed) — a pole is a topology event the
   arrangement (CT-404 junctions) should have isolated; its appearance
   here means upstream missed it, and the honest answer is refusal,
   not principal-value guessing.
3. Exactness contract identical to CT-405a: rational arithmetic for
   the certified value, interval envelope for the tube correction.

## Done-when

1. `cargo test -p truck123d --test atlas_flux_rational --locked`
   green: (a) a rational contour face with hand-derived analytic flux:
   exact rational match; (b) a face whose integrand has a pole inside:
   `RationalPoleInsideFace` refusal (adversarial — upstream-junction
   composition test); (c) a mixed polynomial+rational contour: the
   per-segment dispatch (poly path vs rational path) matches a
   whole-rational computation; (d) determinism bit-for-bit.
2. fmt clean; clippy clean on the diff. `RESULT.json` AT THE WORKTREE
   ROOT with per-fixture exact values and composition notes.
