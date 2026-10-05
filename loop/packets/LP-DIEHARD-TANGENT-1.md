# WORK PACKET LP-DIEHARD-TANGENT-1 - the certified interval-cofactor tangent at collapsed-float seeds: convert the die-hards' zero_norm refusals into certified tangent directions (the post-CERT-FIXTURE-1 die-hard fix)

Status: **READY** (authored 2026-10-04 at HEAD 08e8d53f). Class: design
(the die-hard chain's fix after the kind-3 downgrade; atlas-only write
set - dispatches IN PARALLEL with the bd_bridge runtime queue).
Evidence: LP-CERT-FIXTURE-1 (landed, outcome (i)) proved the d-pinned
Krawczyk certificate asserts rank DF = 3 on the whole box (strict
containment => S'(X) regular, Neumaier/Rump), and the 107
`certified_root_cofactor_zero` events are the FLOAT point-cofactor test
(`iv_mid` extraction + float det3) collapsing genuinely nonzero minors -
its fixture is an affine rank-3 pair (exact signed minors
(0, -d^3, 2d^3, -d^3) at d = 2^-18) whose four float minors are exactly
0.0 through the production path. The die-hard 75 are therefore
certified-REGULAR contact points whose trace seeds lose their tangent
to float cancellation - a measurement/precision defect, not tangency.

## The mathematics (pre-made; the worker churns)

At every point of the certificate's box X, rank DF = 3 [PROVEN], so the
cofactor vector (the signed 3x3 minors of DF) never vanishes on X. The
INTERVAL cofactor enclosure over the root enclosure R = K(X) inter X
(`cofactor_tangent_interval`, tangent.rs:161, evaluated on the interval
Jacobian over R) may still contain zero in every component - the minors
can trade off across the box - but on a NARROW enclosure the component
enclosures tighten quadratically. A component whose interval enclosure
is SIGN-DEFINITE (0 not in the interval) certifies a tangent direction:
the cofactor vector at every point of R has that component's sign, so
the normalized direction is a certified nonzero element of ker DF at
the root (the generalized cross product spans the kernel at rank 3).

## Design (pre-made; the worker churns)

1. **The interval fallback.** In `continue_trace_leaf_certified`
   (tangent_tube.rs), when the float cofactor collapses
   (`seed_sub_tag == "zero_norm"`): compute the interval cofactor
   enclosure over R (the certificate's enclosure, NOT the wider domain).
   If any component is sign-definite: certify the seed tangent from it
   (normalize with the sign-definite component; the direction is the
   interval midpoint's cofactor pattern, its certified component's sign
   pinned) and RUN THE TRACE - the seed is
   `Interior`-equivalent with a certified direction. Record the new
   sub-tag `certified_interval_tangent` on the same exit_seal site.
2. **The bisection ladder.** If NO component is sign-definite on R:
   bisect the domain along the landed split-first rule (the
   LP-TANGENT-ROUTE-3 dyadic split along the largest free axis,
   children re-seeded through the same certified-root bootstrap) - each
   child's enclosure is tighter; recurse within the landed budgets.
   Only on exhaustion: the typed refusal, and the
   `certified_root_cofactor_zero` marker fires THERE (its literal stays
   byte-identical; its firing condition moves from "the float test
   collapsed" to "the interval cofactor could not certify a direction
   within budget" - update the doc comments to say exactly that).
3. **Scope guard.** The certification chain is FROZEN: no Krawczyk
   change, no new certificate type. The float-success path stays
   byte-identical (the fallback activates ONLY on zero_norm). The
   trace machinery's slab march, exit sealing, and budgets are
   UNTOUCHED - the only change is what the SEED's tangent is and how
   its failure is named. bd_bridge.rs untouched. vendor/truck
   untouched. Determinism: the bisection ladder is canonical (the
   landed split rule), no ordering dependence.
4. **The honest-outcome rule.** The falsifier is the monocoque census:
   the 107 zero_norm events convert to `certified_interval_tangent` or
   split events, and the exit_seal histogram moves
   (`exits_lt_2:...:step_floor` stalls convert to seals IF the collapsed
   tangent was the blocker). If the traces still stall with certified
   tangents in hand, that is a REAL finding (the blocker is downstream
   of the seed) - report it, do not force the histogram.

## Cost model

107 seed events + 165 stalled traces on one row: if the interval
cofactor certifies directions at most of them, the seed stage's
die-hard population moves for the cost of one interval-Jacobian
evaluation per collapsed seed (~the cost the float test already paid).
The falsifier: the census's exit_seal histogram and the
`seed_refused_pairs` count. The prediction bands (honest): 75 -> 0-75
closed; the histogram's `cofactor_tangent_seed` class shrinks; a
no-movement census with certified tangents in hand escalates the
downstream-blocker finding.

## Pass criterion

The fallback + ladder landed + the CERT-FIXTURE-1 fixture pair seeds
via `certified_interval_tangent` (its exact minors guarantee a
sign-definite component on a narrow enclosure) + the exhausted residual
refuses with the marker (literal unchanged) + float-success paths
byte-identical + determinism + the scoped corpus read reported against
the prediction bands.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_diehard_tangent1.rs`: (i) the affine rank-3
   pair seeds via the interval fallback (the float path collapses, the
   interval path certifies); (ii) a constructed case requiring one
   bisection step; (iii) the exhausted residual refuses with the
   `certified_root_cofactor_zero` literal (byte-identical); (iv) the
   float-success path byte-identical (golden digest); (v) the soundness
   property: the certified direction's component sign matches the
   interval enclosure on the whole root enclosure; (vi) determinism.
3. The scoped monocoque census read (driver, LOOK_TRACE=1) filed to
   `probe_out/diehard_tangent1/` with the exit_seal histogram before/
   after.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-DIEHARD-TANGENT-1
contract:    [LP-DIEHARD-TANGENT-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-CERT-FIXTURE-1]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/atlas/tangent_tube.rs
  - truck123d/tests/lp_diehard_tangent1.rs
  - probe_out/diehard_tangent1/
  - loop/results/LP-DIEHARD-TANGENT-1.json
read_allow:
  - loop/results/LP-CERT-FIXTURE-1.json
  - loop/results/CENSUS-7-MONOCOQUE.json
  - docs/SEED_BOTTLENECK_THEORY.md
tests_required: [truck123d/tests/lp_diehard_tangent1.rs]
anchors:
  - {id: D1, min: 1, cmd: "grep -cE 'fn continue_trace_leaf_certified' truck123d/src/atlas/tangent_tube.rs"}
  - {id: D2, min: 5, cmd: "grep -cE 'zero_norm' truck123d/src/atlas/tangent_tube.rs"}
  - {id: D3, min: 1, cmd: "grep -cE 'fn cofactor_tangent_interval' truck123d/src/atlas/tangent.rs"}
  - {id: D4, min: 5, cmd: "grep -cE 'boundary_nontransverse' truck123d/src/atlas/characteristic.rs"}
  - {id: D5, min: 3, cmd: "grep -cE 'certified_root_cofactor_zero' truck123d/src/atlas/tangent_tube.rs"}
  - {id: D6, min: 1, cmd: "grep -cE 'fn bisect_exit' truck123d/src/atlas/tangent_tube.rs"}
budget:      {turns: 22, ctx_tokens: 100000}
```
