# WORK PACKET TOPO-5-SUBDIV — bounded seed-local subdivision feeding the ledger

TOPO-SEED-1 integration packet 3 (docs/TOPO_SEED_1_INTEGRATION_MAP.md; theorem
Case H as revised by the owner's theory revision 2026-09-21 — decision TAKEN:
seed-local subdivision (a) is weakly dominant; the authoritative algorithm is
the TOPO-5 registry row note). Depends on TOPO-3-LEDGER: children's face
roots join the same union-find.

```yaml
id:          TOPO-5-SUBDIV-DESIGN
contract:    [TOPO-5-SUBDIV]
class:       design
crates:       [truck123d]
needs:       []
depends_on:  [TOPO-3-LEDGER]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_topo5_subdiv.rs
read_allow:
  - docs/TOPO_SEED_1_INTEGRATION_MAP.md
  - docs/TOPO_SEED_1_PROBLEM_STATEMENTS.md
tests_required: [truck123d/tests/lp_topo5_subdiv.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'Subdivide' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn widest_axis' truck123d/src/atlas/bvh.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn seed_pair_over_leaves_with_ledger' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 26, ctx_tokens: 80000}
```

## The algorithm (owner theory revision, authoritative)

1. **The recursion**: at a leaf where the B4 gate returns `Subdivide`, split
   the leaf by the canonical widest-axis dyadic rule (`widest_axis` in
   `truck123d/src/atlas/bvh.rs` — the landed rule the `SeedRoute::Expanded`
   hull already uses) and recurse the gate on the
   children, up to `SCT_SEED_SUBDIV_MAX_DEPTH` (a NEW constant this packet
   adds; pre-decided value, the counters tune it later). A child resolving
   `k=0` terminates certified-
   empty (the landed TOPO-1 channel); a child resolving `k=1` emits its two
   boundary roots as a ledger edge; a child still `Subdivide`/unresolved at
   the ceiling routes to the landed dovetail — completeness unchanged
   (children cover the parent, Lemma 7).
2. **The split shift**: if a certified root box would straddle a 2-face of
   the new split plane, or the new face's solve fails to certify, shift the
   split to 3/8 or 5/8 — this keeps `FaceKey` bitwise-stable while dodging
   codim-2 roots. Documented in the suite.
3. **The budget**: the recursion is capped (child-count ceiling AND depth
   ceiling, both pre-decided constants) — the `multi_contour_sections`
   no-ceiling disease is the named anti-pattern; an exhausted recursion
   budget is a typed UNFINISHED event feeding the dovetail, never a hang.
4. **The atlas pays the recursion**: child premises are cheap because the
   `DerivativeBounds`/`NormalCone` facts inherit from ancestors (decisive-
   ancestor inheritance, landed) — the expected cost is `O(1)` gate calls per
   level near a point-like defect, not a `2^d` census.
5. **Ledger integration**: every child's certified face roots join the pair's
   union-find (TOPO-3); a parent's `Subdivide` after a child resolved is
   accounted by the same class — no double seeding.

## Pre-made judgements

1. **Weakly dominant** (owner decision, recorded): bounded worst case ~
   `2 * d_max` extra gate calls per defective leaf; composes with the ledger;
   reproduces outer-loop routing locally without breaking the resolution-
   floor semantics.
2. **Certified-set equal-or-grown**: children either certify absence, feed
   the ledger, or hand the exact same geometry to the dovetail the dovetail
   would have seen. The differential suite asserts cache/recursion-on vs
   -off identity on every fixture.
3. **The dovetail stays byte-identical** as the ceiling fallback; the
   recursion wraps it, never edits it.
4. **Harness compat**: `cfg(not(test))` production wiring + suite source
   pins (the TOPO-1 pattern); the suite drives the recursion directly.

## Done-when

1. fmt / check --all-targets / clippy(lib) green.
2. New suite green: (a) a near-tangential fixture whose gate certifies only
   after 1-2 subdivisions resolves WITHOUT entering the dovetail;
   (b) the depth ceiling routes to the dovetail (typed UNFINISHED, counted);
   (c) the split-shift rule keeps root boxes whole (a manufactured straddling
   root); (d) the recursion budget is respected (no unbounded census);
   (e) ledger integration: children's roots join the pair's union-find;
   (f) differential identity recursion-on vs -off; (g) source pins.
3. Existing suites green UNMODIFIED; the TOPO-1 routing counters unchanged
   in format (new counters appended per the established pattern).
4. RESULT.json AT THE WORKTREE ROOT after the code commit (COMMIT BEFORE
   RESULT). Acceptance
   re-run: `f1/monocoque` + `f1/engine_cover` census rows, comparing
   `dovetail_entered` and wall time against the TOPO-1 acceptance record.

## Stop conditions

- `certified_shrink`: any fixture's certified set shrinks - STOP immediately.
- `budget_violation`: the recursion exceeds its pre-decided ceilings - STOP
  (this is the no-ceiling anti-pattern; never tune it mid-run).
- `floor_drift`: the outer branch-and-bound's floor semantics change - STOP
  (this packet wraps the seed stage only).
- `scope_guard`: >400 production LOC - STOP and record.
