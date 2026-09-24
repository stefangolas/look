# WORK PACKET TOPO-E4-FLOATARM — E4 control-net derivatives for the float search arm

Status: **READY (dependency-gated on TOPO-PROBE-2's landing)**. Theory of
record: `docs/RECURSIVE_TOPOLOGY_SPEC.md` E2/E4 and section 8 item 7. The
measured context: production float Newton converged 0/33480 and the partner
solve succeeds at only 2-13% of grid points on the hard pairs (TOPO-PROBE-1),
while the probe's Hessian eigenvalues span 1e12..1e21 with NaNs and grad q is
O(100) — the spec's E2 remark argues the second-derivative scale is a
parameterization artifact or evaluator defect, and E4 says J, tau and D2G come
from EXACT finite differences of the cleared control net, no evaluator.

## BRANCH GUARD (worker stop condition — load-bearing)

If TOPO-PROBE-2's D1 verdict is `agree` on the residual pairs AND D5's verdict
is `still-dead` for every class, STOP with SPEC_GAP: the evaluator-defect
premise is refuted and the Newton failure has a different cause — rebook, do
not implement. If D1 shows disagreement/NaN or D5 shows `revived`, proceed.

## Segments

1. **The cleared control net (E2(4))**: build, once per candidate pair,
   g_ijkl = w_ij w'_kl (P_ij - Q_kl) as an exact degree-(3,3,3,3) tensor
   Bernstein patch (the product of (u,v) and (s,t) polynomials needs no degree
   elevation). Record where the pair's weights and control points are
   fetched; assert positivity via the subdivided-coefficient test on the pair
   box (E2(1)) with a typed refusal `pole_in_domain` on failure (case X2 —
   refuse, never proceed).
2. **E4 derivative coefficients**: first and second partials of G from the
   control net by n_i(b_{I+e_i} - b_I)/w_i(X) and the twice-applied form
   (Lemma E4). J and tau_G from these; the (W1W2)^3 scale relation to the
   rational tau is recorded in the doc comment (E2(3)) — the float arm only
   needs directions and zeros, so the scale cancels.
3. **Wire the float arm**: the seed-stage float Newton and the proposer
   starts (bd_bridge) consume the E4 derivatives of G instead of
   `patch_hessian`. The Krawczyk acceptance path is UNCHANGED (A2 enclosures
   still certify through the landed interval machinery) — this packet changes
   only what the float search PROPOSES, which is soundness-neutral by
   Lemma 7 of the landed gate spec / section 0.2 of the topology spec
   (choose-then-verify).
4. **The E4 oracle test (E4's test oracle)**: an interval quotient-rule
   reference Hessian of the rational patch; disagreement with `patch_hessian`
   beyond the enclosure width is recorded as `evaluator_defect` evidence in
   the test output (fixture, not a production change — patch_hessian is not
   edited in this packet).
5. **Census**: `e4_newton_proposals`, `e4_newton_converged`,
   `e4_proposal_basin` (the largest start radius that converged, per pair,
   PROBE-2 D5's method) join the seed diag as new named fields.
6. **Acceptance rerun**: the f1/monocoque census recipe at the landed HEAD,
   2 serial door runs, counters bit-identical excluding wall-clock. The
   falsifying comparison: pairs 89/105/108/119/144/147 — if the seed stage
   still shows zero proposals on any pair that TOPO-GATE-1-ACCEPT.json showed
   with zero, the packet FAILED its fitness claim; record honestly.

## Hard constraints

- The certified interval path is untouched: this packet's production writes
  are the float/proposer arm and the per-pair net construction. The gate, the
  face solver, the dovetail's interval search and every landed counter
  identity that does not name a float-proposal field stay byte-identical.
- No new geometric primitives where landed ones exist; the Bernstein
  difference machinery already in bd_bridge is the substrate.
- cargo via the cargoq shim; long runs detached from script FILEs; ASCII
  prints; no wall clock in counters.

## Pre-made judgements

1. The net is built per PAIR (233 candidates x 16x16x16x16 coefficients is
   ~1.7M doubles worst case — build lazily per candidate inside the seed
   stage, drop after the pair resolves; never a whole-row cache).
2. Degree assumption: the pairs are bicubic tensor-Bernstein (measured,
   PROBE-1 context: 2924+747 bicubic patches). If a probe pair's patch is not
   degree (3,3), typed refusal `non_bicubic_pair` and move on — generalizing
   degree is out of scope.
3. Float Newton iteration count, tolerances and proposal-acceptance thresholds
   are the landed production constants, unchanged.
4. The partner solve (probe-side) is NOT edited; only production consumers.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green; every named
   test target compiles and runs.
2. New suite `lp_topo_e4_float`: (a) E4 first/second derivatives of a
   synthetic rational patch match the interval quotient-rule oracle within
   the enclosure width; (b) the net g_ijkl reproduces G at sampled points to
   float roundoff; (c) a float Newton on G-E4 converges on a fixture built
   from a previously-dead regime (the probe's near-contact start points, if
   D5 said revived; otherwise the synthetic transversal fixture); (d)
   `pole_in_domain` fires on a constructed non-positive-weight patch.
3. Landed suites green scoped: lp_gate1_recursive, lp_gate0_face_complete,
   lp_topo5_subdiv, lp_topo3_ledger, lp_topo_local_m12, lp_topo_probe1.
4. The acceptance rerun (segment 6) committed as
   `loop/results/TOPO-E4-FLOATARM-ACCEPT.json` with the falsifying comparison
   stated.
5. RESULT.json AT THE WORKTREE ROOT. COMMIT BEFORE writing RESULT.json.

```yaml
id:          TOPO-E4-FLOATARM
contract:    [TOPO-E4-FLOATARM]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-PROBE-2]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_topo_e4_float.rs
  - docs/RECURSIVE_TOPOLOGY_SPEC.md
read_allow:
  - loop/results/TOPO-GATE-1-ACCEPT.json
  - probe_out/
  - docs/RECURSIVE_TOPOLOGY_SPEC.md
tests_required: [truck123d/tests/lp_topo_e4_float.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn patch_hessian' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn patch_range' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn krawczyk4' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn certify_square4' truck123d/src/atlas/characteristic.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn candidate_pairs_visited' truck123d/src/bd_bridge.rs"}
budget:      {turns: 30, ctx_tokens: 110000}
```
