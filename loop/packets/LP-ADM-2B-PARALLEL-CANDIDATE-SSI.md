# WORK PACKET LP-ADM-2B-PARALLEL-CANDIDATE-SSI — stage B: independent certified SSI over the candidate pairs

Chain: LP-ADM-2A (hull gate + regime census, gating) -> **2B (this)** ->
2C (stitching) -> 2D (cut graph + regions) -> 2E (witnesses + flux +
corpus acceptance). This packet implements addendum stage B ONLY:
for every candidate pair the CT-200 broad phase admits, run the
existing certified SSI independently and record the verdict + fragment.
No stitching, no regions, no flux changes, no parallelism obligations
beyond independent pair jobs (a work-stealing queue MAY be used; the
addendum section 12 P1 level).

Scope guard: ~200-400 production LOC. If the honest implementation
exceeds that, the scope is wrong — stop and record where it blew up.

```yaml
id:          LP-ADM-2B-PARALLEL-CANDIDATE-SSI
contract:    [LP-ADM-2B-PARALLEL-CANDIDATE-SSI]
class:       design
crates:      [truck123d]
depends_on:  [LP-ADM-2A-SSI-REGIME-CENSUS]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/arrangement.rs
  - truck123d/tests/lpadm_2b_candidate_ssi.rs
read_allow:
  - docs/LP_ADM_1A_TOPOLOGY_ADDENDUM.md
  - loop/results/LP-ADM-2A-SSI-REGIME-CENSUS.json
tests_required: [truck123d/tests/lpadm_2b_candidate_ssi.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'pub struct ProjectedTrace' truck123d/src/atlas/arrangement.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn cell_flux_bracket' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 4, cmd: "grep -cE 'ExtremeSlabContaminated' truck123d/src/bd_bridge.rs"}
budget:      {turns: 40, ctx_tokens: 130000}
```

Anchors exist in the tree (arrangement.rs:160; re-measure at dispatch).

## R2 AMENDMENT (orchestrator, 2026-09-17 overnight) — re-scope onto the post-2G HEAD

2G-GATE-LEMMA has LANDED (1d5dfda6): the extremal-witness survival
theorem replaced the bbox gate; the hull-exclusion machinery this
packet's r1 self-containedly re-implemented now EXISTS under its landed
names (extremes_survive_with_hull, the per-face BboxFaceLevel outcome).
This r2 is a FRESH dispatch from current HEAD — do NOT continue the r1
branch (05b07138, closed out-of-order; its duplicate vocabulary is dead).

The post-gate reality this packet measures: monocoque and engine_cover
now proceed PAST the gate and refuse uncertified_containment
(MEMBERSHIP stage) — the per-candidate-pair SSI verdict histogram this
packet produces is the sizing evidence for the witness machinery that
resolves that stage (2E's region witnesses and RT-2's index). Everything
else in the packet (per-pair independence, determinism, no new SSI
theory, the CT-404 backend) is unchanged. Test (b) becomes: a pair the
2G gate decides takes the identical path bit-identically (the gate-lemma
suite pins this too — do not duplicate its fixtures, consume them).

## Pre-made judgements

1. **No new SSI theory.** The CT-404 arrangement machinery
   (`ProjectedTrace`, `ArrVertex/ArrEdge/ArrFace`) is the certified SSI
   backend; the 2A hull-exclusion gate is the pre-refinement exclusion
   test. Optional accelerations (tighter second-stage bounds, Bezier
   clipping) are OUT of scope.
2. **Per-pair independence.** Each candidate pair's verdict is computed
   without reference to any other pair's result (the addendum's P1
   independence), and is one of DISJOINT (certified exclusion),
   TRANSVERSAL_INTERSECTION (with the certified fragment), or the typed
   refusal naming the unsupported degenerate regime. No pair is dropped.
3. **Determinism.** Deterministic candidate ordering (stable IDs from
   the broad phase); no wall-clock-dependent output; results independent
   of thread scheduling if parallelism is used.
4. **The hybrid fallback is untouched** (addendum section 25): the
   cellwise funnel path is not modified by this packet.

## Done-when

1. `cargo check -p truck123d --tests --locked` green; fmt clean; the new
   suite green on BOTH dev and `--profile quick` (the LOFT-1 r1 lesson).
2. `truck123d/tests/lpadm_2b_candidate_ssi.rs` green (NEW FILE): (a) a
   synthetic sparse pair set: every pair gets a certified verdict and
   the verdicts match an independent derivation; (b) a
   slab-contaminated pair decides via the 2A hull gate; (c) per-pair
   wall distribution is recorded and deterministic ordering is asserted.
3. Existing suites green unmodified (`facts_cache`, `cert_cost_scale`).
4. RESULT records, for `f1/monocoque` and `f1/engine_cover` (staged pyd,
   serial, LOOK_TRACE): the per-row verdict histogram over ALL candidate
   pairs and the per-pair cost distribution — the numbers 2C's stitcher
   and 2E's acceptance battery are sized from.
5. `RESULT.json` at the worktree root. **COMMIT BEFORE RESULT.**

## House rules

cargoq shim; H-3 same-line opt-outs; no `vendor/truck/**` or
`corpus/ttc/**` edits; door runs serial, never concurrent.
