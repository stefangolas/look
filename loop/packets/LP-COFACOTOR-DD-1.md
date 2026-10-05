# WORK PACKET LP-COFACOTOR-DD-1 - the compensated (error-free-transformation) cofactor at collapsed-float seeds: push the seed-tangent certification floor below the float cancellation floor

Status: **READY** (authored 2026-10-04 at HEAD 7aa86ab1). Class: design
(the die-hard chain's named next lever; atlas-adjacent write set -
tangent_tube.rs only for the seed path plus a new numeric helper).
Evidence: LP-DIEHARD-TANGENT-1 (landed) proved the interval cofactor
enclosure over the root enclosure is TOO WIDE: interval det3
amplification (products and sums of interval entries each widening
multiplicatively) puts the enclosure floor ABOVE the true minor
magnitudes - even the CERT-FIXTURE-1 affine pair (exact signed minors
(0, -d^3, 2d^3, -d^3) at d = 2^-18, i.e. ~5.5e-17 against O(1)
entries) cannot certify a sign-definite component. Meanwhile the
certificate PROVES rank DF = 3 on the box: at the certified root, at
least one true minor is nonzero - it is merely below the FLOAT
cancellation floor of `iv_mid`-extracted entries evaluated by naive
float det3 (cancellation of O(1) terms destroys ~1e-16-relative
information; the true minor 5.5e-17 is representable but lost).

## The mathematics (pre-made; the worker churns)

Error-free transformations compute a determinant EXACTLY: double-double
(two-product `fma`-based Dekker splitting + two-sum) accumulation of
the 3x3 det's six triple products yields the determinant as an
unevaluated double-double pair (hi, lo) with a rigorous residual bound
- the result is exact up to one final rounding, ~1e-32 relative on
O(1) entries. The certified seed tangent then needs:
1. **The point Jacobian entries to double-double precision.** The
   `iv_mid`-extracted entries are float approximations of the true
   derivatives with known ULP-scale error; the entrywise error is
   bounded by the interval Jacobian's half-width at the 1-ULP outward
   cell (already computed by the landed route). Feeding (midpoint ±
   half-width) through the compensated determinant gives a RIGOROUS
   minor enclosure: [det_dd(mid - h) bound adjustments] - concretely:
   det_dd on the midpoint matrix plus an interval det3 on the
   half-width perturbation (a cheap first-order enclosure:
   |d(det)/dJ| <= sum of 2x2-minor abs bounds, evaluated once) - the
   packet pre-makes this decomposition: **compensated center + interval
   first-order remainder**, sound because the determinant is multilinear
   in the entries.
2. **The certified direction.** A minor whose rigorous enclosure is
   sign-definite certifies the tangent direction (rank DF = 3 is
   proven on the box, the cofactor vector at every point is a nonzero
   kernel element, the sign-definite component pins its sign) - the
   landed LP-DIEHARD-TANGENT-1 fallback consumes exactly this. The
   floor moves from ~1e-16 (float det3 cancellation) to ~1e-30
   (double-double) + the half-width first-order term.

## Design (pre-made; the worker churns)

1. **The numeric helper.** A `det3_dd` (double-double determinant with
   two-product/two-sum, no `fma` assumption beyond the landed
   RESTRICT_ETA discipline - state the rounding model in the doc
   comment) + the first-order remainder bound. Unit-tested against
   exact rational determinants on constructed matrices.
2. **The seed path.** In the LP-DIEHARD-TANGENT-1 fallback
   (`continue_trace_leaf_certified`'s zero_norm branch, before the
   dyadic ladder): evaluate the four minors through the compensated
   route; a sign-definite component certifies the tangent exactly as
   the interval fallback does (the same `certified_interval_tangent`
   sub-tag; the ladder stays for the residual). The float and interval
   paths are UNTOUCHED - the compensated evaluation activates only in
   the collapse branch.
3. **Soundness bar.** Every compensated enclosure must be a valid
   enclosure of the true point minor (midpoint dd-det + the rigorous
   first-order remainder over the entry half-widths, outward-rounded).
   The fixtures pin this against exact rational determinants.
4. **Scope guard.** The certification chain is FROZEN; no Krawczyk
   change; bd_bridge.rs untouched; vendor/truck untouched;
   byte-identical outputs on every path that does not hit the collapse
   branch; determinism (error-free transformations are deterministic
   by construction).

## Cost model

The compensated evaluation runs only at collapsed seeds (107/165 on
monocoque) and costs ~10-20x a float det3 - microseconds total. The
falsifier: the CERT-FIXTURE-1 affine pair (true minors ~5.5e-17, floor
~1e-30) MUST seed via `certified_interval_tangent` after landing - it
is the smallest fixture the floor argument predicts convertible. The
corpus prediction: the zero_norm population converts wherever the true
minors exceed ~1e-30 - expected most of the 107; the residual (true
minors below that, i.e. genuinely vanishing at float-representable
scale) stays refused and the census histogram reports the split.

## Pass criterion

The helper proven against exact rationals + the affine pair converts +
the corpus read reported against the prediction + byte-identity +
determinism.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_cofactor_dd1.rs`: (i) det3_dd matches exact
   rational determinants on constructed matrices (including the
   near-cancelling ones); (ii) the compensated enclosure CONTAINS the
   true minor on perturbed-entry fixtures; (iii) the affine pair seeds
   via `certified_interval_tangent` (the DIEHARD-TANGENT-1 pass item
   that could not fire); (iv) byte-identity of untouched paths;
   (v) determinism.
3. The scoped corpus read filed to `probe_out/cofactor_dd1/` (the
   driver or, if not runnable in the worker env, the structural
   prediction with the next census named as the read).
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-COFACOTOR-DD-1
contract:    [LP-COFACOTOR-DD-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-DIEHARD-TANGENT-1]
write_allow:
  - truck123d/src/atlas/tangent_tube.rs
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_cofactor_dd1.rs
  - probe_out/cofactor_dd1/
  - loop/results/LP-COFACOTOR-DD-1.json
read_allow:
  - loop/results/LP-DIEHARD-TANGENT-1.json
  - loop/results/LP-CERT-FIXTURE-1.json
tests_required: [truck123d/tests/lp_cofactor_dd1.rs]
anchors:
  - {id: C1, min: 1, cmd: "grep -cE 'fn cofactor_tangent_checked' truck123d/src/atlas/tangent_tube.rs"}
  - {id: C2, min: 1, cmd: "grep -cE 'certified_interval_tangent' truck123d/src/atlas/tangent_tube.rs"}
  - {id: C3, min: 1, cmd: "grep -cE 'fn det3' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 20, ctx_tokens: 95000}
```
