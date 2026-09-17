# WORK PACKET LP-ADM-2E-WITNESSES-REGION-FLUX — stages F+G: one MEM witness per region, region flux, corpus acceptance

Chain: 2A -> 2B -> 2C -> 2D -> **2E (this)**. Implements addendum stages
F and G: classify each connected region of the cut boundaries with ONE
certified MEM witness (TPC-1), select boolean regions componentwise
(section 9's combinatorics), accumulate region-level flux with
deterministic outward-rounded reduction (section 13), and turn the
topology route on for the two target rows behind the landed dispatch.
This packet carries the corpus acceptance for the whole chain.

Scope guard: ~300-500 production LOC. The heavy machinery exists after
2A-2D; this packet is the classification, selection, reduction, and the
wiring.

```yaml
id:          LP-ADM-2E-WITNESSES-REGION-FLUX
contract:    [LP-ADM-2E-WITNESSES-REGION-FLUX]
class:       design
crates:      [truck123d]
depends_on:  [LP-ADM-2D-CUT-GRAPH-REGIONS, LP-ADM-2H-TRACE-PROJECTION, LP-ADM-2I-PAIR-CONTACT-SYSTEM, LP-ADM-2J-SEED-ISOLATION]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/facade.rs
  - truck123d/tests/lpadm_2e_witnesses_flux.rs
read_allow:
  - docs/LP_ADM_1A_TOPOLOGY_ADDENDUM.md
  - loop/results/LP-ADM-2D-CUT-GRAPH-REGIONS.json
tests_required: [truck123d/tests/lpadm_2e_witnesses_flux.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'pub struct ProjectedTrace' truck123d/src/atlas/arrangement.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn cell_flux_bracket' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'spline_loft_boundary_rows' truck123d/src/bd_bridge.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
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

## R3 AMENDMENT (orchestrator, 2026-09-17 morning) — depends_on extended with 2H

`depends_on` gains `LP-ADM-2H-TRACE-PROJECTION` (authored this day):
2C's honest finding is that real rows stitch zero components until the
patch->ChartProjection projection lands, so this packet's corpus
acceptance (done-when 4) is only meaningful on post-2H HEAD. Fresh
dispatch from post-2H HEAD; every other judgement is unchanged.

## R4 AMENDMENT (orchestrator, 2026-09-17) — depends_on extended with 2I

`depends_on` gains `LP-ADM-2I-PAIR-CONTACT-SYSTEM`: 2H's honest corpus
finding is one layer deeper than 2C's — the landed `ContactSystem` is
R^3->R^2 while the pair contact system is R^4->R^3, so real fragments
do not exist until the certified reduction lands. This packet's corpus
acceptance (done-when 4) is only meaningful on post-2I HEAD. Fresh
dispatch from post-2I HEAD; every other judgement is unchanged.

## R5 AMENDMENT (orchestrator, 2026-09-17) — depends_on extended with 2J

`depends_on` gains `LP-ADM-2J-SEED-ISOLATION`: the 2I r2 honest stop is
SeedUnavailable on 0/415 real leaves (leaf boxes wider than the
Krawczyk contraction radius), so real fragments need sub-leaf seed
isolation first. This packet's corpus acceptance (done-when 4) is only
meaningful on post-2J HEAD. Fresh dispatch from post-2J HEAD; every
other judgement is unchanged.

## Pre-made judgements

1. **TPC-2 is the correctness contract**: componentwise selection must
   reproduce the cellwise selection on analytic regression cases, and
   the two modes return mutually containing or identical brackets. Any
   discrepancy is a bug report, never a tolerance.
2. **One sound witness per region** (TPC-1's precondition certified by
   2D's conservative cut); a region whose witness cannot certify refuses
   that region to the cellwise fallback (section 25's hybrid) — the
   combined bracket stays sound.
3. **Deterministic reduction**: per-region intervals computed
   independently, sorted by stable region ID, outward-rounded
   accumulation; parallel and single-threaded runs identical (acceptance
   8). Parallelism is permitted at the region-flux level (P3) but is an
   option, not an obligation of this packet.
4. **Boolean selection is purely combinatorial** (section 9): orientation
   reversal for subtracted tools; intersection curves contribute zero
   surface measure.
5. **Instrumentation is a deliverable** (section 35): N, H, M, I, G, R, F
   + per-stage walls (T_extract, T_BVH, T_SSI, T_MEM, T_flux, T_sum) in
   RESULT — the four failure classes must be distinguishable from the
   numbers alone.

## Done-when

1. check/fmt green; the new suite green on BOTH dev and `--profile quick`.
2. `truck123d/tests/lpadm_2e_witnesses_flux.rs` green (NEW FILE): (a)
   componentwise selection reproduces cellwise selection on analytic
   regression pairs (TPC-2, acceptance 5); (b) bracket compatibility —
   topology-first and cellwise return mutually containing brackets;
   (c) the hybrid fallback triggers on a constructed unresolved region
   and the combined bracket stays sound; (d) witness count == region
   count (the amortization assertion, instrumented).
3. Existing suites green unmodified — the cellwise funnel tests in
   particular (the fallback must not regress).
4. **Corpus door probe** (fresh python per row, serial, 120 s cap,
   staged release pyd), recorded in RESULT with the section-35
   instrumentation: `f1/monocoque` and `f1/engine_cover` — CONSTRUCT
   with certified brackets, or the honest typed refusal naming the
   blocking stage with all counters recorded. Engineering target
   (section 19): single-digit seconds; the 120 s ceiling remains the
   acceptance requirement. `f1/cockpit` unregressed (bit-identical).
5. `cargo clippy -p truck123d --lib --locked` clean on the diff.
6. `RESULT.json` at the worktree root. **COMMIT BEFORE RESULT.**

## House rules

cargoq shim; H-3 same-line opt-outs; no `vendor/truck/**` or
`corpus/ttc/**` edits; door runs serial, never concurrent; threading
respects the kernel's determinism discipline.
