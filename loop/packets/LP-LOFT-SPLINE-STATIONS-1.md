# WORK PACKET LP-LOFT-SPLINE-STATIONS-1 - loft x spline stations via the landed atom engine; the matrix's smallest missing cell

Status: **READY** (authored 2026-10-03 at HEAD 03ac198a; the
CARRIER_COVERAGE_MATRIX work breakdown item 2). Class: design
(exactness wiring; no new math). Evidence: the matrix - the loft
carrier's ruled side moments support line/arc/ellipse via the trig-atom
engine (LOFT-CARRIER-1), and an interpolating SPLINE station decomposes
exactly to polynomial Bezier segments (ENV-SPLINE-1's landed
decomposition) whose atoms are the POLYNOMIAL subset of the same
trig-atom algebra. The cell is covered by landed algebra; only the
wiring is missing.

## Design (pre-made; the worker churns)

1. **The decomposition.** A spline station edge decomposes to Bezier
   segments via the landed ENV-SPLINE-1 knot-insertion path; each
   Bezier segment contributes polynomial atoms to the ruled-patch
   moment integral (the trig-atom engine's polynomial subset: t^p
   atoms, w=0).
2. **The correspondence.** Spline stations participate in the landed
   common-substation refinement (LP-LOFT-MATCH-1/2): their join
   parameters join the cross-station union; Bezier segments split
   exactly. A spline station refined against line/arc stations yields
   polynomial-vs-trig mixed pairs - both atom classes.
3. **The guard.** `loft_match_guard` accepts Curved stacks whose
   refined structures match, where Curved segments now include spline
   (polynomial Bezier) atoms. Rational-weighted splines refuse typed
   `RationalProfileSpline` (the ENV-SPLINE-1 guard, unchanged).
4. **Scope guard.** All landed loft cells byte-identical (line/arc/
   ellipse stacks never touch the new path); no approximation; closed
   form only.

## Cost model

Closes the loft x spline cell for every corpus construction that lofts
interpolating-spline stations (the mono_tub class and beyond). Falsifier:
a spline-station stack whose exact volume differs from any chord-polygon
estimate and matches adaptive quadrature to 1e-9 relative; plus the
third ground-truth use (independent triangulated volume).

## Pass criterion

Fixtures green + determinism + the byte-identity scope.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_loft_spline_st1.rs`: (i) a spline-station ruled
   moment matches the closed form to 1e-12 relative; (ii) a
   spline-station stack's exact volume matches adaptive quadrature to
   1e-9 AND differs from the chord-polygon estimate; (iii) a mixed
   spline/arc stack refines and integrates (the correspondence
   interaction with MATCH-1/2 asserted); (iv) rational-weighted refusal
   typed; (v) landed cells byte-identical; (vi) determinism; (vii) the
   ground-truth triangulated reference within the enclosure tolerance.
3. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-LOFT-SPLINE-STATIONS-1
contract:    [LP-LOFT-SPLINE-STATIONS-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-LOFT-MATCH-2]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_loft_spline_st1.rs
  - probe_out/
  - loop/results/LP-LOFT-SPLINE-STATIONS-1.json
read_allow:
  - docs/CARRIER_COVERAGE_MATRIX.md
tests_required: [truck123d/tests/lp_loft_spline_st1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn blossom_into' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn loft_match_guard' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'RationalProfileSpline' truck123d/src/bd_bridge.rs"}
budget:      {turns: 18, ctx_tokens: 90000}
```
