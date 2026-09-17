# WORK PACKET LP-ADM-2D-CUT-GRAPH-REGIONS — stages D+E: surface cut graph and flood-fill connected regions

Chain: 2A -> 2B -> 2C -> **2D (this)** -> 2E (witnesses + flux + corpus
acceptance). Implements addendum stages D and E ONLY: embed the stitched
intersection graph `G_Gamma` into both operands' patch-adjacency graphs,
cut the crossed adjacency edges / patch interiors, and flood-fill the
connected components of each boundary minus `Gamma`. Pure graph
machinery over 2C's certified output — no SSI, no membership, no flux.

Scope guard: ~250-400 production LOC, mostly union-find/traversal over
the landed adjacency structures.

```yaml
id:          LP-ADM-2D-CUT-GRAPH-REGIONS
contract:    [LP-ADM-2D-CUT-GRAPH-REGIONS]
class:       design
crates:      [truck123d]
depends_on:  [LP-ADM-2C-CERTIFIED-STITCHING]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/arrangement.rs
  - truck123d/tests/lpadm_2d_regions.rs
read_allow:
  - docs/LP_ADM_1A_TOPOLOGY_ADDENDUM.md
  - loop/results/LP-ADM-2C-CERTIFIED-STITCHING.json
tests_required: [truck123d/tests/lpadm_2d_regions.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'pub struct ProjectedTrace' truck123d/src/atlas/arrangement.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn cell_flux_bracket' truck123d/src/bd_bridge.rs"}
budget:      {turns: 35, ctx_tokens: 120000}
```

## R2 AMENDMENT (orchestrator, 2026-09-17 overnight) — re-scope onto the post-2B chain HEAD

2G, 2B and 2C have (or will have) LANDED in order. This r2 is a FRESH
dispatch from current HEAD — do NOT continue the r1 branch (closed
out-of-order; its self-contained vocabulary is dead). Consume the
LANDED machinery from the preceding chain stages under their landed
names; the packet's own judgements (conservative cuts, typed refusals,
determinism, TPC contracts) are unchanged. If the preceding stage's
landed representation differs from what this packet's text assumes,
adapt to the LANDED representation and record the adaptation — the
chain's semantics (TPC-1/TPC-2 soundness) are the contract, not the
prose shapes.

## Pre-made judgements

1. **Regions are the section-23 representation**: whole patches + local
   cut subdomains + adjacency — an internal classification object, NOT a
   trimmed-BRep, NOT user-visible. No general trimming/sewing subsystem.
2. **TPC-1 is the soundness contract of the flood fill**: every
   connected component of `dA \ Gamma` receives ONE membership witness
   later (2E); the fill must be conservative — an adjacency edge is cut
   only when the certified intersection evidence crosses it, never by
   proximity or tolerance. An ambiguous cut refuses typed (the region
   hands back to the cellwise funnel, section 25's hybrid fallback).
3. **Determinism**: stable region IDs (sorted, content-derived);
   identical input -> identical component decomposition.
4. **The R count is a deliverable**: per target row, the measured
   connected-region count r+s — the number the whole amortization
   argument (section 8: membership cost ~ R instead of cellwise) rests
   on.

## Done-when

1. check/fmt green; the new suite green on BOTH dev and `--profile quick`.
2. `truck123d/tests/lpadm_2d_regions.rs` green (NEW FILE): (a) a
   synthetic boundary complex cut by one transversal loop flood-fills
   into exactly 2 regions and the decomposition matches a brute-force
   per-cell classification (the TPC-1/TPC-2 shape); (b) two disjoint
   intersection loops produce 4 regions; (c) an ambiguous cut refuses
   typed and the hybrid fallback is reachable; (d) determinism across
   repeated runs.
3. Existing suites green unmodified.
4. RESULT records, per corpus row: R = r+s, the cut-edge count, and the
   fill cost — vs the cellwise cell count the funnel would visit. This
   IS the addendum's headline ratio measurement (R/C << 1 or not).
5. `RESULT.json` at the worktree root. **COMMIT BEFORE RESULT.**

## House rules

cargoq shim; H-3 same-line opt-outs; no `vendor/truck/**` or
`corpus/ttc/**` edits; determinism discipline.
