# WORK PACKET LP-CERT-FIXTURE-1 - resolve the certified-root contradiction: extract the cofactor-zero evidence, settle the certificate's rank implication, correct the doc comments (owner STEP 1)

Status: **READY** (authored 2026-10-04 at HEAD bc46bdb9). Class: design
(soundness audit + fixture + doc corrections; owner-directed). THE CLAIM
UNDER TEST: if Krawczyk strictly contracts on a square system S over a
box X (K(X) subset int X), every matrix in the interval Jacobian S'(X)
is nonsingular; for S_d = (F, d^T(x-x_hat)) three rows of S' are DF, so
rank DF = 3 on all of X; the cofactor tangent tau is zero iff
rank DF <= 2; therefore a certified root cannot have tau = 0. Yet
monocoque reports certified_root_cofactor_zero=107.

## The orchestrator's static audit (DONE - do not re-derive; verify and extend)

1. **(a) Issuer.** The pinned-system Krawczyk `certify_direction_root`
   (characteristic.rs:8563) -> `krawczyk4` (characteristic.rs:9007) ->
   `krawczyk_certifies` (strict componentwise containment ONLY:
   `image.lo > domain.lo && image.hi < domain.hi`; NO explicit
   contraction or nonsingularity check). Preconditioner C = inverse of
   the MIDPOINT of the interval Jacobian (`inverse4`, refuses a singular
   midpoint). All 165 leaf-trace seeds certified through this route
   (`trace_seed_certified=165` in every census). Runtime deliverable:
   tag each certified_root_cofactor_zero event with the issuing
   function and count per function.
2. **(b) The zero test.** `cofactor_tangent_checked`
   (tangent_tube.rs:292) -> `point_jacobian` (tangent_tube.rs:230):
   a DEGENERATE box -> `pair.jacobian` -> the restricted route's
   outward-cell (1-ULP widened, so the universal-interval guard does NOT
   fire) -> **midpoint extraction** (`iv_mid` per entry) -> four float
   `det3(minor3(...))`. `zero_norm` means ALL FOUR float determinants
   are exactly `0.0`. It is evaluated AT the certified root
   (`seed_eval_distance = 0`). So the test is NEITHER an interval
   containment ("0 in enclosure") NOR an exact-arithmetic zero - it is
   a FLOAT-EXACT-ZERO test at a point. This proves neither rank DF <= 2
   (a rank-3 Jacobian whose minors fall below the float cancellation
   floor of the midpoint entries rounds to exact zeros) nor rank = 3
   (float zeros are the honest result at a truly rank-deficient point).
   Data point: 107 of 165 certified roots fire zero_norm, 58 do not -
   the test is data-dependent, which counts against a systematic
   extraction artifact.
3. **(c) is the deliverable of this packet** (below).

## Design (pre-made; the worker churns)

1. **The fixture (owner item c).** Extract ONE certified_root_cofactor_zero
   event as a standalone fixture (construct it directly through the
   production pair + certify_direction_root + continue_trace_leaf_certified
   path, or capture a real corpus event via the driver and replay it -
   whichever reproducibly lands the same event). The fixture prints and
   asserts: the certification box X; the interval Jacobian S'(X) (all 16
   interval entries, with widths); the preconditioner C and the midpoint
   Jacobian's condition surrogate (det of the midpoint matrix); the
   Krawczyk image K(X) with its per-axis margins to the box; the point
   cofactor (the four float minors) at the certified root; the INTERVAL
   cofactor enclosure over the root enclosure
   (`cofactor_tangent_interval`, tangent.rs:161) with its widths.
2. **The theorem fine print.** Settle whether strict containment implies
   S'(X) regular, with a cite-checked proof (Neumaier, Interval Methods
   for Systems of Equations, the Krawczyk theorem and its regularity
   corollary; Alefeld-Herzberger) or, if the corollary does not hold in
   that form, the precise counter-statement (the natural candidate: the
   containment verifies the interval image, whose over-approximation
   breaks the converse from containment to row-sum contraction; the
   enclosure may contain spurious singular matrices that are not point
   Jacobians). Record the verdict and its citation in RESULT.json and in
   the corrected doc comments - the docs must never assert more than is
   proven.
3. **The three-way conclusion protocol (owner's words, binding):**
   (i) if the trigger is containment-flavored/precision-limited: relabel
   the sub-tag vocabulary (zero_norm is a FLOAT-PRECISION event:
   near-tangency evidence, exact rank UNDETERMINED by this test),
   downgrade the kind-3 attribution accordingly, correct the docs;
   (ii) if the roots were certified by a path that is not a square
   Krawczyk on a system containing F: name the path and the theorem it
   relies on (the static audit says this is NOT the case - refute the
   audit if you find otherwise);
   (iii) if a certificate accepted a box it should not have: STOP.
   Report the fixture and do nothing else.
4. **Doc-comment corrections (either way).** Fix ALL of: the
   `certified_root_cofactor_zero` doc block (tangent_tube.rs ~1415-1450,
   the current "the SLAB TRACER's regular-tangent assumption fails
   there" wording), the ZeroNorm doc ("a genuine geometry degeneracy,
   not a numerical one" - tangent_tube.rs:266, which the static audit
   already falsifies as an overstatement), and every hedge of the form
   "the pinned-system certificate is not an assertion of rank DF = 3"
   (including the characteristic.rs ~2495 comment and anything the
   mirror-hygiene packet landed): the corrected text states exactly what
   the certificate verifies (strict containment), exactly what the
   zero test measures (float minors at the root), and exactly what
   implication is proven (per the step-2 verdict). The marker VALUE
   string stays byte-identical.
5. **Scope guard.** The certification machinery's DECISIONS are unchanged
   except the doc strings and (if outcome (i)) the sub-tag vocabulary's
   doc/labels - no certificate is widened, no test is weakened, no
   counter is removed. vendor/truck untouched. Byte-identical outputs
   with LOOK_TRACE unset.

## Cost model

One corpus-replay fixture + a proof citation: hours, not packets. The
falsifier of the whole exercise: if the fixture shows a certificate whose
S'(X) provably contains a singular matrix AND strict containment held,
that is outcome (iii) - a soundness hole - and the STOP fires.

## Pass criterion

The fixture reproduces a certified_root_cofactor_zero event with all six
artifacts printed; the theorem verdict recorded with citation; the
three-way conclusion named; the doc corrections landed; the existing
suites green (the sub-tag VALUES unchanged if outcome (ii)/(iii); the
relabel only if (i)).

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_cert_fixture1.rs`: (i) the six-artifact fixture;
   (ii) the issuer tag renders per event; (iii) the interval-vs-point
   cofactor comparison asserts the relation the conclusion names; (iv)
   determinism; (v) the doc-comment corrections are pinned by source
   assertions (the corrected sentences present, the wrong ones absent).
3. RESULT.json at the worktree root with the three-way conclusion and
   the theorem citation. COMMIT BEFORE writing RESULT.json. Status
   exactly `"done"`. All cargo through the queue shim. RESULT at the
   WORKTREE ROOT.

```yaml
id:          LP-CERT-FIXTURE-1
contract:    [LP-CERT-FIXTURE-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-MIRROR-HYG-1]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/atlas/tangent_tube.rs
  - truck123d/tests/lp_cert_fixture1.rs
  - probe_out/cert_fixture1/
  - loop/results/LP-CERT-FIXTURE-1.json
read_allow:
  - loop/results/CENSUS-7-MONOCOQUE.json
  - docs/SEED_BOTTLENECK_THEORY.md
tests_required: [truck123d/tests/lp_cert_fixture1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn certify_direction_root' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn krawczyk_certifies' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn cofactor_tangent_checked' truck123d/src/atlas/tangent_tube.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn point_jacobian' truck123d/src/atlas/tangent_tube.rs"}
  - {id: A5, min: 2, cmd: "grep -cE 'certified_root_cofactor_zero' truck123d/src/atlas/tangent_tube.rs"}
budget:      {turns: 20, ctx_tokens: 95000}
```
