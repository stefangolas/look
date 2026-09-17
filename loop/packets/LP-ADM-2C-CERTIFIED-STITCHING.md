# WORK PACKET LP-ADM-2C-CERTIFIED-STITCHING — stage C: certified intersection-segment joins (the highest-risk primitive)

Chain: 2A (gate) -> 2B (candidate SSI) -> **2C (this)** -> 2D (cut graph
+ regions) -> 2E (witnesses + flux + corpus acceptance). Implements
addendum stage C ONLY: stitch the per-pair SSI fragments of 2B into
certified intersection-curve components (`G_Gamma`). The audit names 3D
intersection-curve lift/stitching the HIGHEST-RISK primitive of the
program — that is exactly why it is its own packet with no other
obligations attached.

Scope guard: ~300-500 production LOC. If honest stitching exceeds that,
stop and record — the scope is wrong, not the law.

```yaml
id:          LP-ADM-2C-CERTIFIED-STITCHING
contract:    [LP-ADM-2C-CERTIFIED-STITCHING]
class:       design
crates:      [truck123d]
depends_on:  [LP-ADM-2B-PARALLEL-CANDIDATE-SSI]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/arrangement.rs
  - truck123d/tests/lpadm_2c_stitching.rs
read_allow:
  - docs/LP_ADM_1A_TOPOLOGY_ADDENDUM.md
  - loop/results/LP-ADM-2B-PARALLEL-CANDIDATE-SSI.json
tests_required: [truck123d/tests/lpadm_2c_stitching.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'pub struct ProjectedTrace' truck123d/src/atlas/arrangement.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn cell_flux_bracket' truck123d/src/bd_bridge.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

## R2 AMENDMENT (orchestrator, 2026-09-17 overnight) — re-scope onto the post-2B HEAD

2G and 2B have LANDED. This r2 is a FRESH dispatch from current HEAD —
do NOT continue the r1 branch (c5177de3, closed out-of-order; its
self-contained SsiFragment vocabulary is dead). Consume the LANDED
machinery: 2B's 
un_candidate_ssi / candidate_ssi (per-pair verdicts
+ fragments over the CT-200 candidate set, arrangement::certify_pair as
the backend) and 2G's per-face gate outcome. The stitching judgements
(certified joins only, never proximity) are unchanged; the input is now
2B's real candidate-fragment stream instead of a self-produced one.
The negative test (proximity-only join REFUSES) is unchanged and
load-bearing.

## Pre-made judgements

1. **Certified joins only** (addendum section 6): a join requires
   certified parametric or seam-incidence evidence (construction
   provenance + interval endpoint evidence). The stitcher MUST NOT infer
   joins from approximate spatial proximity alone — a proximity-only
   join candidate without certified evidence refuses the join typed.
2. **Vertices of `G_Gamma`**: patch-seam crossings, intersection-segment
   endpoints, junction points supported by the admitted SSI regime, and
   closed-loop stitching points. Under the transversal arm the common
   case is disjoint closed loops and seam-crossing chains — the tests
   pin exactly that shape.
3. **No region/flux work in this packet.** The output is the stitched
   intersection graph plus its census fields (segment count, component
   count, closed-loop count — the section-18 second block). What
   consumes it is 2D's problem.
4. **Determinism**: stable component IDs; identical input -> identical
   graph, independent of scheduling.

## Done-when

1. check/fmt green; the new suite green on BOTH dev and `--profile quick`.
2. `truck123d/tests/lpadm_2c_stitching.rs` green (NEW FILE): (a) a
   synthetic two-patch seam crossing: fragments stitch into one
   certified curve through seam-incidence evidence; (b) a closed loop
   stitches and closes with certified endpoints; (c) a proximity-only
   near-miss join REFUSES (the negative test — the stitcher does not
   guess); (d) stitching is deterministic across repeated runs.
3. Existing suites green unmodified.
4. RESULT records, for the two corpus rows: stitched component counts,
   closed-loop counts, and the measured stitch cost per component —
   the evidence 2D/2E are sized from. If the real rows' fragments DO
   NOT stitch under the certified-evidence rule, that is the honest
   finding: record it, close the packet with the evidence, and the
   topology route re-scopes — do NOT loosen the join rule to make it
   work.
5. `RESULT.json` at the worktree root. **COMMIT BEFORE RESULT.**

## House rules

cargoq shim; H-3 same-line opt-outs; no `vendor/truck/**` or
`corpus/ttc/**` edits; door runs serial; determinism discipline.
