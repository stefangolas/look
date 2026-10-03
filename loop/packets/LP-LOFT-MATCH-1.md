# WORK PACKET LP-LOFT-MATCH-1 - exact substation correspondence for mixed line+arc loft stacks; un-refuse the monocoque tub

Status: **READY** (authored 2026-10-03 at HEAD 6a61a55a). Class: design
(correspondence; the fourth gate in the facade walk). Evidence:
LP-LOFT-CARRIER-CENSUS - `NonCanonicalCarrier x7 @ bd_bridge.rs:5664`,
the `LoftSectionMismatch` detail of `loft_match_guard`. Recorder side:
`mono_tub.py`'s lofted carbon tub (the monocoque's primary body
construction) - line+arc stations (keel lines, chine arcs, deck lines,
knuckle arcs) whose edge-kind sequences DIFFER across the chain, so the
landed kind-sequence-equality guard refuses.

## The audit finding that shapes this design

The kind-equality rule is STRICTER THAN THE MATH. The landed trig-atom
engine (LP-LOFT-CARRIER-1) integrates the ruled patch between ANY pair
of line/arc segments: a line contributes trivial atoms, so line/line,
line/arc, arc/line, arc/arc pairs are all elementary. The guard's
kind-sequence equality exists because UNREFINED edges do not
correspond 1:1 across stations - fixable by EXACT subdivision, not by
approximation.

## Design (pre-made; the worker churns)

1. **The common refinement.** For a stack of line+arc stations, compute
   the union of the segments' join parameters per station (each station
   loop is a closed sequence; align the loops at their recorded seam,
   the landed `loft_seam_mismatch` convention) and split edges at the
   cross-station join set. Splitting an arc at a parameter is exact
   (two arcs, same trajectory); splitting a line is exact. Every
   station then carries the SAME refined segment count, and consecutive
   stations' segments correspond 1:1.
2. **The mixed ruled moments.** Each corresponding segment pair feeds
   the landed trig-atom engine (line/line, line/arc, arc/line, arc/arc
   - all elementary). The per-segment moments sum in deterministic
   refined-segment order to the segment-chain volume; end caps keep the
   `(1/3) d A` form with the landed exact section areas.
3. **The guard rewrite.** `loft_match_guard` accepts line+arc stacks
   whose REFINED structures match (the kind-sequence check moves from
   pre-refinement edges to the refined common structure). Whole-ellipse
   and circle stacks keep their landed rules; Polygon stacks keep the
   equal-vertex-count rule. A stack mixing a Polygon or Ellipse station
   with line+arc stations still refuses typed `LoftSectionMismatch`
   (the polygon station's lines CAN refine, but the ellipse is a single
   whole-conic edge with no join structure - refuse until a packet
   extends it; never approximate).
4. **Scope guard.** Polygon/circle/ellipse loft behavior byte-identical;
   same-structure curved stacks byte-identical (refinement of an
   already-matched stack is the identity). No approximation: every
   split is an exact de Casteljau/arc-parameter operation; the shipped
   path stays closed-form. Unarmed byte-identity everywhere.

## Cost model

Un-refsuses the monocoque tub - the primary body construction. The
refined segment count is bounded by the sum of each station's edges
(small: tens per stack). The atom integrals are landed; the new code is
the refinement bookkeeping + the guard rewrite. Falsifier: a
mixed-structure fixture (line station vs line+arc station) whose
pre-fix value is a refusal and whose post-fix exact value differs from
any chord-polygon estimate, matching adaptive quadrature to 1e-9.

## Pass criterion

Fixtures green + the monocoque door passes the 5664 gate (the refusal
moves or completes) + determinism + the byte-identity scope.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_loft_match1.rs`: (i) the refinement produces
   matched segment counts and the split arcs are exact (endpoints +
   trajectory continuity asserted to 1e-15); (ii) a line-station to
   arc-station ruled moment matches adaptive quadrature to 1e-9 AND
   differs from the chord-polygon estimate; (iii) a full mixed stack's
   volume matches an independent triangulated reference within the
   enclosure tolerance (the ground-truth lever, second use); (iv)
   Polygon/Ellipse mixed stacks still refuse typed; (v) same-structure
   stacks byte-identical to landed; (vi) determinism.
3. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-LOFT-MATCH-1
contract:    [LP-LOFT-MATCH-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-LOFT-CARRIER-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_loft_match1.rs
  - probe_out/
  - loop/results/LP-LOFT-MATCH-1.json
read_allow:
  - loop/results/CENSUS-LOFT-CARRIER.json
tests_required: [truck123d/tests/lp_loft_match1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn loft_match_guard' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn loft_volume' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'enum LoopKind' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 2, cmd: "grep -cE 'LoftSectionMismatch' truck123d/src/bd_bridge.rs"}
budget:      {turns: 22, ctx_tokens: 105000}
```
