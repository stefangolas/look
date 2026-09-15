# WORK PACKET CT-405A-RESOLVED-FLUX-POLY — P13 exact path: Green-contour flux over resolved polynomial faces

Build-spec Wave 4, flux tranche. ONE obligation: for an arrangement
face whose bounding contours are polynomial-trace segments (from the
landed CT-403b approximants with certified remainders), compute the
flux integral EXACTLY — Green's theorem in the parameter plane:
∮ P dy − Q dx over the contour, with P, Q derived from the landed
residual model's certified antiderivative form. The polynomial path
ships alone; the rational case is CT-405b.

```yaml
id:          CT-405A-RESOLVED-FLUX-POLY
contract:    [CT-405A-RESOLVED-FLUX-POLY]
class:       design
crates:      [truck123d]
depends_on:  [CT-000-ATLAS-CONTRACT-SHIM]
needs:       [CT-404-ARRANGEMENT]
write_allow:
  - truck123d/src/atlas/flux_poly.rs
  - truck123d/tests/atlas_flux_poly.rs
read_allow:
  - docs/CONTACT_ATLAS_SPEC.md
  - docs/THEORY_GAPS_ADMISSION_CONTACT.md
tests_required: [truck123d/tests/atlas_flux_poly.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE '\\bmod atlas\\b' truck123d/src/lib.rs"}
  - {id: A2, min: 3, cmd: "grep -cE 'SeedUnclassified|TangentCrossing' truck123d/src/atlas/arrangement.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

Anchor A2 floor presumes landed CT-404. Re-measure at dispatch.

## Pre-made judgements

1. EXACT means exact: contour segments are polynomial, the integrand
   is polynomial, so the integral is a rational number computed in
   exact arithmetic (num-rational or the landed rational machinery).
   NO floating point in the certified value; interval arithmetic
   wraps the exact result only to preserve the certificate envelope.
2. The certified remainders (CT-403b) enter as an interval CORRECTION
   term added to the exact polynomial integral — the tube's possible
   extra flux is bounded (CT-403c's bound) and reported separately:
   the certificate is (exact-poly-flux ± tube-correction), and the
   consumer sees the envelope.
3. Orientation is read from the arrangement face's boundary walk
   (counterclockwise positive); a face with inconsistent orientation
   refuses `ContourOrientationUncertified` — never a sign guess.

## Done-when

1. `cargo test -p truck123d --test atlas_flux_poly --locked` green:
   (a) a polynomial face with hand-derived analytic flux: exact match
   to the rational ground truth (bit-for-bit); (b) a face whose tube
   correction is nonzero: the envelope contains the analytic value and
   the correction dominates the width (tightness); (c) a deliberately
   mis-oriented contour fixture refuses `ContourOrientationUncertified`
   (adversarial); (d) determinism bit-for-bit.
2. fmt clean; clippy clean on the diff. `RESULT.json` AT THE WORKTREE
   ROOT with per-fixture exact values, envelope widths, and the
   correction/width ratio.
