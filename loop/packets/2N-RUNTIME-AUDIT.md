# SURVEY PACKET 2N-RUNTIME-AUDIT â€” formal cost model of the landed 2N census chain

Rung 3 of the diagnostics ladder (docs/DIAGNOSTICS.md). The measured fact
this audit explains: f1/engine_cover (9,444 candidate pairs, 6,481
transversal) did not complete its 2N census inside 2 x 720 s, while the
pre-2N SSI stage classified all 9,444 pairs in ~2 s of SSI work; monocoque's
2N census measured ~1,215 s for 233 pairs (~5 s/pair) with a 26/179 seed
certification rate. The audit produces the CODE-LEVEL cost model: what runs
per pair, per cell, per dovetail direction, per Krawczyk attempt - and where
the landed pruning (2K Bernstein prune, 2N1 homogeneous nets, 2N3
tangent-tube continuation, the M2 tangency leaf's bounded ceilings) is and is
NOT consulted on the real-pair path.

This is a survey: NO kernel writes. The deliverable is SURVEY.json plus a
written cost table. Validated with validate_survey.py at filing time.

```yaml
id:          2N-RUNTIME-AUDIT
contract:    [2N-RUNTIME-AUDIT]
class:       survey
crates:      [truck123d]
needs:       []
depends_on:  []
write_allow:
  - loop/surveys/2n_runtime_audit.json
read_allow:
  - docs/MEGASTRUCTURE_CONNECTION_SURVEY.md
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas
  - loop/results/LP-CW1-F1-ENGINE-COVER.json
  - loop/results/LP-ADM-2N2R2-CENSUS.json
  - docs/DIAGNOSTICS.md
tests_required: []
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'pair_projection_census' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'seed_and_project' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 2, cmd: "grep -cE 'pub fn certify_slab' truck123d/src/atlas/tangent_tube.rs"}
  - {id: A4, min: 6, cmd: "grep -cE 'cells_loop_free_pruned' truck123d/src/bd_bridge.rs"}
budget:      {turns: 40, ctx_tokens: 130000}
```

## Judgements

1.  **The survey walks the real path, not the idealized one.** Start at the
    pair census entry (`pair_projection_census`) and follow the exact
    transversal-pair path: seed stage (the 24-direction dovetail and its
    Krawczyk certification attempts) -> tangent tube -> projection ->
    stitch. Every stage row names file:line, loop structure, and the
    per-invocation cost drivers (subdivision depth, direction count,
    proposal count, matrix size).
2.  **Answer THE question first**: for a transversal pair that ultimately
    REFUSES at the seed stage (monocoque: 153/179), does the dovetail
    exhaust its full 24-direction budget before refusing, and is there any
    early-exit pruning consulted before a direction's Krawczyk attempt?
    The answer with file:line evidence is the audit's headline row.
3.  **Prune consultation matrix**: for each landed pruning mechanism (2K
    Bernstein prune, 2N1 homogeneous nets, 2N3 tangent-tube short-circuit,
    M2 tangency-leaf ceilings, `cells_loop_free_pruned`), one row: where it
    lives, which stage it guards, whether the real-pair seed path reaches
    it before the expensive work (yes/no/partially, with the call-chain
    evidence). A mechanism that guards only a path the census never takes
    is recorded as `dead_on_this_path` - that is the most valuable finding
    class.
4.  **Cost model table** (the deliverable's core): per stage, cost =
    f(pairs, cells, directions, proposals, Krawczyk iterations) as observed
    from the loop structure, with the measured anchors (engine_cover:
    >1440 s total; monocoque: ~1,215 s / 233 pairs; SSI: ~0.2 ms/pair)
    checked against the model for consistency.
5.  **Ranked hot-spot list**: the top candidate sites where measured time
    plausibly concentrates, each with (a) the evidence, (b) the cheapest
    counter or probe that would confirm it, (c) the mitigation class
    (early-exit / caching / algorithmic). Explicitly out of scope:
    implementing any mitigation.
6.  **Megastructure reuse map (the ROI survey, per
    `docs/CENSUS_RUNTIME_RECOVERY_SPEC.md` section 8)**: for EVERY row of
    that spec's component-to-module table â€” near-tangency routing /
    `tangency/` cascade, Source C continuation / `ssi_trace.rs`, Source B
    trim filter / `kernel/trimclip`, E2 caches / `cfp/hull` +
    `cfp/certified_map`, ALG subset / `formal/intersection` +
    `xmonotone`, seam events / `domain/` â€” produce the file:line evidence
    that the dark module is or is not fit for the funnel's wiring, the
    vocabulary gaps (F1-F4, M1-M5 of the connection survey) each wiring
    crosses, and a wire/extend/new verdict. This map re-prices the whole
    efficiency program: a lever whose dark module is fit costs a
    port-adapter, not an implementation.
7.  **X2 + trim-ratio data**: the surface count S and pairs-per-surface
    distribution for engine_cover (sizes E2's multiplier), and per-patch
    trim-domain area vs carrier area (sizes the lazy spec's Source B).
    Both are queries over the B-rep/census structures, no intersection
    work.

## Done-when

1. `loop/surveys/2n_runtime_audit.json` written: one row per visited site
   (file, line, symbol, loop structure, cost drivers, prune-consult
   verdict, confidence), the prune-consultation matrix, the cost table, and
   the ranked hot-spot list.
2. Every (file, line) resolves against the tree (validate_survey.py clean
   at filing).
3. The headline row (judgement 2) is answered with a call-chain citation,
   not an inference.

## Stop conditions

- `site_unresolvable`: a cited site does not resolve - STOP and fix the
  citation, never guess a line number.
- `theory_stop`: if the seed stage's refusal path is so tangled that no
  defensible cost model is derivable, STOP and record the tangling - that
  is a refactor finding, not a survey failure.

## House rules

No kernel or vendor edits (survey class: no `vendor/truck/**` or
`truck123d/src/**` writes). Determinism discipline. RESULT.json at the
worktree root after the commit.
