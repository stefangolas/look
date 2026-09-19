# SURVEY PACKET LAZY-MACHINERY-INVENTORY — complete existing-machinery map for the lazy boolean

The disposition rule at full depth. The 2N-RUNTIME-AUDIT produced a
lever-scoped reuse map (6 rows); this survey completes it: a FUNCTION-LEVEL
sweep of every dark and partially-live module in the certified
megastructure against the lazy boolean's component list
(`docs/CENSUS_RUNTIME_RECOVERY_SPEC.md` section 7), so the lazy
architecture's build-vs-wire decision is made against the complete
inventory, not the modules we already knew.

This is a survey: NO kernel writes. Deliverable: SURVEY.json rows + the
resolved representation question.

```yaml
id:          LAZY-MACHINERY-INVENTORY
contract:    [LAZY-MACHINERY-INVENTORY]
class:       survey
crates:      [truck123d]
needs:       [2N-RUNTIME-AUDIT]
depends_on:  [2N-RUNTIME-AUDIT]
write_allow:
  - loop/surveys/lazy_machinery_inventory.json
read_allow:
  - vendor/truck/truck-certified/src
  - truck123d/src
  - docs/CENSUS_RUNTIME_RECOVERY_SPEC.md
  - docs/MEGASTRUCTURE_CONNECTION_SURVEY.md
  - loop/surveys/2n_runtime_audit.json
tests_required: []
anchors:
  - {id: A1, min: 1, cmd: "grep -rcE 'fn ' vendor/truck/truck-certified/src/kernel/trimclip.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'ssysteme|trace' vendor/truck/truck-certified/src/ssi_trace.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn ' vendor/truck/truck-certified/src/formal/planar_developed.rs"}
budget:      {turns: 40, ctx_tokens: 140000}
```

## Judgements

1.  **The component list is fixed by the theory spec** (section 7 of the
    build spec): (a) BVH candidate indexing; (b) conservative seed set /
    `Surv` over-approximation (per-patch sampling classifier + hull
    containment test); (c) face-region extraction and trimming by
    certified-curve halfspaces; (d) on-demand `resolve_pair`; (e)
    `face_across` adjacency across trim edges; (f) certified
    point-membership oracle `in(x, X)` (the A3 assumption); (g)
    output-sensitive frontier traversal; (h) combinatorial assembly
    replacing tolerance-matched stitch; (i) the trim-domain REPRESENTATION
    itself.
2.  **The sweep domain is the full certified megastructure + the funnel**,
    function level: `kernel/` (engine, trimclip, selfint, atlas, tracer,
    leaf*, residual*, tier1/2), `formal/` (planar_slice, planar_holes,
    planar_developed, xmonotone, intersection, quotient, curve2d,
    curve_witness, contact, deck, envelope), `tangency/` (tsystem, minors,
    exclude, cascade, a2, chart, graph, arrange, witness, hessian),
    `domain/` (lattice, deck, projection), `ssi.rs`, `ssi_trace.rs`,
    `bie/ssi4`, `cfp/` (patch_admit, ssi_admit, bvh, hull, pair_dispatch,
    certified_map), `construct/` (admission, extract, loft, volume_facts),
    and the funnel side: `atlas/` (arrangement, bvh, continuation,
    cosupport, events, graph, pair_system, scheduler, tangency,
    tangent_tube, trace_*), `membership`, `megaport.rs` ports. Every
    function judged: fits component X / partial (what's missing) /
    unrelated.
3.  **The representation question (judgement i) is the survey's headline
    deliverable.** The funnel's census patches are `VolumeRow {numerator,
    weights}` over the unit square — no trim domains. Determine: does ANY
    landed type carry trimmed-patch structure (trim loops, trimmed
    parameter domains, trimmed B-rep faces) — in truck-certified's
    formal/face pipeline, the post-boolean B-rep assembly, `volume_facts`,
    or elsewhere? Answer: where trim structure lives, or "it does not
    exist and lazy evaluation requires new representation work first"
    (which re-prices the whole architecture). Cite the type definitions.
4.  **Per component: a reuse verdict with the wiring cost class** —
    `reuse` (call/wire as-is), `extend` (the module needs a port adapter
    or a vocabulary mapping — name the gap: F1-F4, M1-M5), or `new` (no
    landed basis). For every `extend`/`new`, name the smallest landed
    fragment to build on. The connection survey's gaps are the starting
    vocabulary, not the finish: verify each gap still exists at this HEAD.
5.  **A3 (membership oracle) gets its own chapter**: what certified
    point-classification machinery exists (MONO-5/MEM-1 witnesses,
    containment consults, ray-cast candidates), what it costs, whether it
    is callable independent of the intersection computation, and what the
    honest c_cl is likely to be. This decides the lazy floor's realism.

## Done-when

1. `loop/surveys/lazy_machinery_inventory.json`: rows for every swept
   function group (file, lines, symbols, component mapping, verdict,
   confidence), the representation-question answer with type-definition
   citations, the A3 chapter, and the per-component wiring-cost summary.
2. Every (file, line) resolves against the tree (validate_survey.py clean
   at filing).
3. The representation question (judgement 3) is answered with type
   citations, not inference.

## Stop conditions

- `site_unresolvable`: a cited site does not resolve — STOP and fix the
  citation.
- `representation_missing`: no trim structure exists anywhere landed —
  that is a FINDING, not a failure: record it and stop; it re-prices the
  lazy architecture to representation-first.

## House rules

No kernel or vendor edits (survey class). Determinism discipline.
RESULT.json at the worktree root after the commit.
