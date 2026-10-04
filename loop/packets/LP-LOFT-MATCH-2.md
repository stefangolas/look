# WORK PACKET LP-LOFT-MATCH-2 - refine before guard; the substation must get its chance

Status: **READY** (authored 2026-10-03 at HEAD 39face37). Class: design
(ordering fix; the fifth gate in the facade walk). Evidence:
LP-LOFT-MATCH-CENSUS - `NonCanonicalCarrier x7 @ bd_bridge.rs:5881`,
the `loft_match_guard` refusal firing BEFORE `refine_curved_loops`
(5890) gets its chance: stacks the exact substation would match are
refused pre-refinement.

## Design (pre-made; the worker churns)

1. **The reorder.** In `loft_sections`: for a `LoopKind::Curved` stack,
   run `refine_curved_loops` FIRST; run `loft_match_guard` on the
   REFINED loops. A refinement failure refuses typed
   `LoftSectionMismatch` (as landed); a guard failure on the REFINED
   structure also refuses typed (the winding/folded-frame checks must
   survive - they run on the refined loops exactly as they ran on the
   raw ones).
2. **Scope guard.** Polygon/Circle/Ellipse stacks: unchanged path.
   Same-structure Curved stacks: the refinement is the identity
   (bit-identical, landed behavior). Unarmed byte-identity everywhere.
   No new math: the substation and the trig-atom moments are landed.
3. **Falsifier.** The mono_tub-class fixture (unequal-count line+arc
   stations, the census's refusing population): pre-fix it refuses at
   5881; post-fix it refines and passes the guard on the refined
   structure.

## Pass criterion

Fixtures green + the census fixture class passes the gate + the landed
byte-identity scope + determinism.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_loft_match2.rs`: (i) the census-refusing
   fixture class (unequal-count line+arc stations) now refines and
   passes; (ii) a genuinely unmatched stack (a station with a feature
   the others cannot subdivide to) still refuses typed; (iii) the
   winding/folded-frame checks still fire on refined stacks; (iv)
   same-structure stacks byte-identical; (v) determinism.
3. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-LOFT-MATCH-2
contract:    [LP-LOFT-MATCH-2]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-LOFT-MATCH-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_loft_match2.rs
  - probe_out/
  - loop/results/LP-LOFT-MATCH-2.json
read_allow:
  - loop/results/CENSUS-LOFT-MATCH.json
tests_required: [truck123d/tests/lp_loft_match2.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn loft_match_guard' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn refine_curved_loops' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn loft_sections' truck123d/src/bd_bridge.rs"}
budget:      {turns: 14, ctx_tokens: 70000}
```
