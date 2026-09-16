# WORK PACKET LP-ADM-2A-SSI-REGIME-CENSUS — hull-exclusion gate + SSI verdict histogram on the real candidate pairs

Why this packet exists (measured 2026-09-16, LP-ADM-1B's filed result):

- The interaction census is IN and SPARSE: monocoque 2924x1092 patches,
  3,193,008 naive pairs -> **233 candidate pairs** after the CT-200 BVH;
  engine_cover 1620x1740, 2,818,800 -> **9,444**. The broad phase is NOT
  the bottleneck.
- Both rows refuse typed at **`ExtremeSlabContaminated`** — the solver's
  bbox-sufficiency gate, BEFORE refinement. The interval enclosure of
  these loft patches is too degenerate for the bbox test to decide.
- LP-ADM-2-TOPOLOGY-FIRST (the topology route) needs per-candidate-pair
  certified verdicts (DISJOINT / TRANSVERSAL / refused) for the SAME
  pairs — and its exclusion tests lean on the same bbox machinery. If
  the bbox gate cannot decide, the topology route stalls at stage B
  exactly where the funnel stalls.

The theory piece is already landed: MEM-1's de Casteljau control-net
subdivision gives **hull enclosures with the convex-hull property and
quadratic convergence** — a strictly stronger, still fully certified
exclusion test than the raw bbox. This packet wires that test into the
exclusion path as an alternative gate, then measures the SSI verdict
distribution over the real candidate pairs. It is the addendum §18
second census block ("after SSI is available") and it decides — by
measurement — how LP-ADM-2 gets split and whether the favorable regime
holds end to end.

```yaml
id:          LP-ADM-2A-SSI-REGIME-CENSUS
contract:    [LP-ADM-2A-SSI-REGIME-CENSUS]
class:       design
crates:      [truck123d]
depends_on:  [LP-ADM-1B-LOFT-ADMISSION]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/ssi_regime_census.rs
read_allow:
  - docs/LP_ADM_1A_TOPOLOGY_ADDENDUM.md
  - loop/results/LP-ADM-1B-LOFT-ADMISSION.json
tests_required: [truck123d/tests/ssi_regime_census.rs]
anchors:
  - {id: A1, min: 6, cmd: "grep -cE 'ExtremeSlabContaminated' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn de_casteljau' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn cell_flux_bracket' truck123d/src/bd_bridge.rs"}
budget:      {turns: 40, ctx_tokens: 130000}
```

Anchors measured 2026-09-16 at HEAD `9ca4e99d` (A1=8, A2=1, A3=1).
Re-measure at dispatch.

## Pre-made judgements (do not relitigate; deviations go in RESULT notes)

1. **Hull exclusion before bbox refusal.** Where the bbox-sufficiency
   gate would refuse `ExtremeSlabContaminated`, the exclusion path first
   attempts the MEM-1 hull test: subdivide the patch (de Casteljau, the
   landed machinery) and use the child control hulls' axis-aligned
   enclosure with the convex-hull property — sound by the same argument
   MEM-1's subdivision funnel is sound (a control hull provably contains
   the surface over the sub-box; positive weights stay positive under
   hull subdivision). The bbox gate stays as the cheap first test; the
   hull test is the second gate; the typed refusal fires only when both
   fail within the subdivision allowance. No verdict changes for pairs
   the bbox gate already decides.
2. **Census, not solver replacement.** This packet does NOT build the
   parallel SSI stage, stitching, or region machinery (LP-ADM-2's scope).
   It produces, per target row, the §18 second-block statistics: the
   verdict histogram over candidate pairs (DISJOINT / TRANSVERSAL with
   fragment count / typed-refused with the named condition), the per-pair
   cost distribution, and the resulting go/no-go evidence for LP-ADM-2.
   The census mode is gated on `LOOK_TRACE` exactly like LP-ADM-1B's.
3. **Soundness unchanged.** Every verdict the census emits is a landed
   certificate (hull containment, interval exclusion, SSI outcome) —
   no approximation, no proximity-inferred joins, no verdict changes for
   any row that constructs or refuses today EXCEPT the intended one:
   pairs the bbox gate refused `ExtremeSlabContaminated` may now decide.
   If that changes a constructing row's facts, that is a bug report
   against judgement 1, not an accepted outcome (cockpit is the sentinel).
4. **The deliverable is the decision.** RESULT must state, per row: the
   verdict histogram, whether the ExtremeSlope/Slab refusals dissolved
   under hull exclusion, the implied stitchable-interaction structure if
   SSI fragments exist, and the resulting LP-ADM-2 scope recommendation
   (proceed B-G as authored / proceed split / adverse regime). The packet
   does not pre-commit LP-ADM-2's shape.

## Done-when

1. `cargo check -p truck123d --tests --locked` green; `cargo fmt --all --
   --check` clean; the new suite green on BOTH `dev` and `--profile quick`
   (the LOFT-1 r1 lesson: no profile-dependent verdicts; record both).
2. New suite `truck123d/tests/ssi_regime_census.rs` green (NEW FILE: no
   `unwrap`/`expect` in helpers without a same-line justification):
   (a) a synthetic slab-contaminated pair (thin/sliver control hulls)
   that refuses `ExtremeSlabContaminated` pre-packet decides DISJOINT or
   TRANSVERSAL post-packet via the hull gate;
   (b) a pair the bbox gate decides today takes the identical path with
   bit-identical facts (regression pin);
   (c) the hull gate's exclusion soundness: a hull that certifies
   disjoint is certified disjoint by the landed interval machinery
   (no post-hoc widening).
3. Existing suites green unmodified: `facts_cache`, `membership_
   subdivision`, `cert_cost_scale`.
4. Census run recorded in RESULT for `f1/monocoque` and `f1/engine_cover`
   (fresh python, serial, staged release pyd, `LOOK_TRACE=1`): the §18
   second-block fields — SSI verdict histogram over ALL candidate pairs,
   intersecting-pair count, fragment count, per-pair wall distribution,
   and the LP-ADM-2 scope recommendation. Neither row may burn >120 s.
5. `RESULT.json` at the worktree root. **COMMIT the work BEFORE writing
   RESULT.json.**

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the
queue shim). Do not invoke cargo by absolute path. H-3: float comparisons
in tests take a same-line `// H-3` opt-out. Do not edit `vendor/truck/**`
or `corpus/ttc/**`. Door runs are serial, never concurrent.
