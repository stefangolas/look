# WORK PACKET LP-ADM-2L-R4-CHARTS — the certified chart machinery generalized to the pair contact system (owner adjudication)

Chain: ... 2I -> 2J -> 2K -> **2L (this)**. OWNER ADJUDICATION
(2026-09-17, recorded in the 2K ledger): the R^4 chart-machinery
generalization supersedes the elimination route. The evidence: 2K's
Bernstein tightening made the prune fire (0 -> 209,985 exclusions) but
`phi_range` is structurally unreachable (phi_hits=0) — the uniform-in
-box elimination certificate requires the elimination equation to hold
for ALL points of the box, while the contact locus is measure-zero in
it. Two granularities of fixes failed on this structural ground. The
generalization removes the elimination and the separate seed-isolation
dance entirely: chart certificates run DIRECTLY on
`G(u,v,s,t) = P_p(u,v) - P_q(s,t) : R^4 -> R^3` (one-dimensional zero
locus, the same shape the landed R^3 machinery certifies, one axis
wider — spec Theorem 10 is dimension-generic).

Scope guard: ~400-600 production LOC.

```yaml
id:          LP-ADM-2L-R4-CHARTS
contract:    [LP-ADM-2L-R4-CHARTS]
class:       design
crates:      [truck123d]
depends_on:  [LP-ADM-2K-BERNSTEIN-PRUNE]
write_allow:
  - truck123d/src/atlas/chart4.rs
  - truck123d/src/atlas/coverage4.rs
  - truck123d/src/atlas/trace_march.rs
  - truck123d/src/atlas/pair_system.rs
  - truck123d/src/atlas/mod.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lpadm_2l_chart4.rs
read_allow:
  - docs/CONTACT_ATLAS_SPEC.md
  - loop/results/LP-ADM-2K-BERNSTEIN-PRUNE.json
  - loop/results/LP-ADM-2J-SEED-ISOLATION.json
tests_required: [truck123d/tests/lpadm_2l_chart4.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'pub trait ContactSystem' truck123d/src/atlas/chart_inclusion.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'pub fn certify_chart' truck123d/src/atlas/chart_inclusion.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'pub fn cover_projection' truck123d/src/atlas/coverage.rs"}
  - {id: A4, min: 3, cmd: "grep -cE 'hull_contact_leaf_boxes' truck123d/src/bd_bridge.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

## Pre-made judgements

1. **The R^4 certificate mirrors the landed R^3 one, dimension-up.**
   New leaf `chart4.rs`: `ContactSystem4` (residual R^4->R^3 at a point,
   outward-rounded interval residual over a 4-box, interval Jacobian
   3x4), `certify_chart4` — the Krawczyk containment
   `K(B) subset interior(B)` on the 3x3 graph Jacobian over a 4-box
   with the marching coordinate chosen as the dominant tangent axis
   (canonical tie-break, the landed convention). The uniform-graph
   theorem (spec Theorem 10) is dimension-generic: cite it, do not
   re-derive it.
2. **Seeds are square-system Krawczyk solves on fixed-coordinate
   slices, powered by the 2K tightened prune.** A seed is a proven root
   of G: fix ONE coordinate at a sub-box midpoint (canonical order,
   all four tried), solve the remaining 3x3 square system by Krawczyk
   with Brouwer existence — a standard isolated-root certificate, no
   uniform-in-box obligation. Candidate sub-boxes come from the landed
   branch-and-bound with the LANDED 2K Bernstein-tightened prune (the
   prune fires; that machinery is the r2+2K deliverable and is reused
   verbatim). A leaf with no certifiable seed refuses typed
   (`SeedUnavailable`), counted in the census.
3. **Coverage generalizes the same way** (`coverage4.rs`): terminal
   boxes are excluded / charted (`ChartCertificate4`) / junction —
   MIN_BOX and the refusal taxonomy unchanged. A non-total coverage
   refuses typed exactly as the R^3 one does; no partial trace is
   fabricated.
4. **The projection plane convention is preserved.** The marched 4-D
   locus projects to the source operand's `(u, v)` plane (axes 0,1) —
   the projection is non-expansive (spec section 10), so the certified
   4-D tube bounds the projected one. The emitted `ProjectedTrace`
   vocabulary, `run_candidate_ssi`, the `SeamIdentity` provenance, and
   the 2C stitcher are consumed UNCHANGED — this packet ends at the
   same interface 2H/2I defined.
5. **The elimination machinery is superseded, not deleted.**
   `ReducedPair`, `phi_range`, and the r2 isolation's elimination
   stages stay landed (they are correct and their suites stand); the
   census wiring switches to the chart4 path. Removal is a later
   disposition, not this packet.
6. **Determinism and budget honesty carry through**: canonical orders
   everywhere, per-leaf/per-pair walls recorded, the judgement-5 style
   budget rule applies (engine_cover's 6479 transversal pairs), and a
   typed refusal naming the exact stage is the honest alternative to
   any loosened rule.

## Done-when

1. check/fmt green; the new suite green on BOTH dev and
   `--profile quick`.
2. `truck123d/tests/lpadm_2l_chart4.rs` green (NEW FILE):
   (a) a synthetic transversal patch pair: 3x3 Krawczyk seed -> chart4
       certificate -> coverage4 -> marched 4-D locus -> projected
       traces -> `run_candidate_ssi` fragments -> 2C stitch, end to
       end;
   (b) the R^4 interval residual/Jacobian contain the point
       evaluations on sampled roots;
   (c) a sub-box with no root refuses typed after bounded search (the
       2K prune + slice loop terminate);
   (d) a non-total coverage4 refuses typed without fabricating a
       trace;
   (e) determinism: identical input gives identical seeds, charts,
       census, and fingerprints.
3. Existing suites green unmodified (the landed R^3 machinery is
   untouched: `certify_chart`, `cover_projection`, and their suites
   pass verbatim — 2L ADDS the 4-D layer, it does not edit the 3-D
   one).
4. **Corpus census** (LOOK_TRACE; staged release pyd built fresh from
   HEAD, installed pyd untouched): `f1/monocoque` records seeds,
   projected traces, stitched components/closed loops, charted
   /excluded/junction counts, and per-stage walls. Expected honest
   shape: NON-ZERO seeds and components. A typed refusal naming the
   stage is the honest alternative. Door runs serial, fresh python per
   row, 120 s cap; `f1/cockpit` unregressed (bit-identical).
5. `cargo clippy -p truck123d --lib --locked` clean on the diff.
6. `RESULT.json` at the worktree root. **COMMIT BEFORE RESULT.**

## House rules

cargoq shim; H-3 same-line opt-outs; no `vendor/truck/**` or
`corpus/ttc/**` edits; door runs serial, never concurrent; determinism
discipline. The new leaves carry the H-1 deny. Adapt to the LANDED
representation and record the adaptation; if the R^4 Krawczyk cannot
close on the synthetic fixture, STOP and record the derivation — the
generalization's failure is an owner adjudication, not a worker
pivot.
