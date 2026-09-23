# WORK PACKET TOPO-GATE-0-FACE-COMPLETE — complete per-face root lists + intra-pair timers

**COLLAPSED 2026-09-23 (owner directive): this packet absorbs LP-DIAG-5-INTRA-PAIR-TIMERS
(withdrawn) — both touch `characteristic.rs`, and one serial worker session beats two.**
Part A is the face-solver generalization; Part B is the timers. Part B is also the
cost-model instrument for TOPO-GATE-1: its per-phase split must exist before the gate
ships, and it doubles as the measurement of whether the dovetail's Krawczyk attempts are
where the seconds go.

## Context

The recursive certified gate (TOPO-GATE-1, dependency-gated) consumes a three-way face
outcome: certified-empty | complete certified root list | typed failure. The audit
(characteristic.rs:1084-1130) shows the landed face solve satisfies NEITHER half of that
contract:

1. `FaceSolve::Root` carries ONE root per face. A face can be crossed several times by
   the contact curve even when the leaf's T1 minor certifies monotonicity in a DIFFERENT
   coordinate, so a single-root face list is incomplete for the gate's seed set P(L).
2. `FaceSolve::Nontransverse` ABORTS the 8-face loop (`break`, :1126): the remaining
   faces are never solved, and the outcome is neither a complete list nor a typed
   budget failure.

## Part A — complete per-face root lists, no loop abort

Contract (pre-made judgements):

1. `solve_face_active` returns `Vec<FaceRoot>` (disjoint certified enclosures, canonical
   face order). The interval B&B continues subdividing after certifying a root; a
   certified root box is retired exactly like a certified-empty box (both are leaves of
   the certified partition; nothing below h_min is dropped silently - the
   `face_nodes_dropped_at_floor` accounting must stay honest).
2. `FaceSolve::Nontransverse` becomes a PER-FACE typed outcome recorded in the
   `BoundaryOutcome` (a Vec of per-face outcomes or an equivalent), NOT a loop abort:
   `boundary_seeds_inner` always attempts all 8 faces unless the per-face budget
   (`max_depth 40`, `max_nodes 4096`, `min_width 1e-9`) fails, which is recorded
   per-face as today (`face_interval_capped`).
3. Edge/corner admission and deduplication are unchanged and now run over the complete
   lists (dedup by enclosure intersection, then the incident-face regularity check per
   seed - characteristic.rs:1132-1173, preserved verbatim in behavior).
4. Counters: `boundary_roots_certified` may grow on faces with multiple roots;
   `face_newton_*` / `face_interval_*` counters keep their meanings. Landed test
   expectations that assert exact counter values are updated in the same landing with
   the justification inline (the sanctioned-counter-semantics rule). No tolerance is
   loosened and no assertion deleted.
5. No production verdict changes: the funnel consumes the outcome the same way; a pair
   that refused before refuses with the same typed code (the only observable difference
   is MORE certified roots where the old solver stopped early, and the census counters).
6. New tests in `lp_gate0_face_complete.rs`: (a) a synthetic pair fixture whose face
   carries TWO transversal roots - the old code certifies one, the new code certifies
   both; (b) a fixture with a tangential face where the remaining faces are still
   solved and their roots certified; (c) the existing face-solve fixtures stay green
   with updated expectations.

## Part B — per-phase wall clocks inside one candidate pair

Per candidate pair, accumulated on the pair's rayon thread and merged in candidate
order through the existing `run_pair_census` fold (bd_bridge.rs:19010ff - the same
machinery that already folds the per-pair census; do NOT invent a second merge path):

1. hull-separation gate (the per-pair hull exclusion work)
2. each of the 8 face solves, separately: interval B&B time and node count;
   float-Newton time, proposals and converged count; Krawczyk time and attempts
   (Part A's per-face outcomes are the natural carrier - fold the timers into it)
3. loop-free prune consult time
4. the direction dovetail, PER DIRECTION: contraction time and steps; float-Newton
   time, proposals, converged; Krawczyk certifications attempted and succeeded, time
5. total per pair

Emission: extend the per-candidate `seed_diag` line with
`face_us=... dovetail_us=... contraction_us=... krawczyk_us=... newton_us=... prune_us=... hull_us=...`
and add the aggregate phase split to the `trace_projection` line (new named fields,
existing fields untouched - the census driver ignores unknown heads; it is read but not
modified). If a per-direction breakdown would bloat the stream beyond ~40 lines per
pair, aggregate per direction-class (excluded / attempted / succeeded) instead and
record the choice in RESULT notes.

## Hard constraints (both parts)

1. Part A changes certificate CARRIERS, not verdicts: soundness per A2 (each root
   individually Krawczyk-certified) + partition disjointness + the landed
   enclosure-intersection dedup. Part B is LOOK_TRACE-gated side-channel only (the
   LP-DIAG-1 discipline): with the env var unset the build behaves exactly as before -
   evidenced by the scoped suites staying green. No bitwise harness.
2. Timers are the ONLY wall-clock quantities in Part B; every counter stays
   deterministic. Read the clock once per phase boundary, never per interval op.
3. cargo via the cargoq shim; no unwrap/expect on new paths (H-1); float comparisons in
   new tests need the same-line `// H-3` opt-out.
4. RESULT.json AT THE WORKTREE ROOT; COMMIT BEFORE writing RESULT.json.

## Done-when

1. `cargo fmt --all -- --check` green; `cargo check -p truck123d --locked
   --all-targets` green.
2. Scoped suites green: `cargo test -p truck123d --locked --test lp_gate0_face_complete
   --test lp_topo3_ledger --test lp_topo5_subdiv --test lp_topo_local_a --test
   lp_topo_local_b --test lp_topo_local_c --test lp_topo_local_de --test
   lp_topo_local_m12`.
3. Part A fixtures demonstrate (6a) and (6b) with certified enclosures printed and
   their disjointness asserted.
4. Part B: one census run of f1/monocoque (the census_row_driver recipe, ceiling 600,
   quiet machine) whose parsed trace yields a per-phase table for the 18 hard pairs
   (ids: 76,77,78,80,89,105,107,108,112,119,140,144,145,147,178,179,180,181) and the
   CONTROL aggregate, recorded in RESULT.json notes (phase shares, not just totals).

```yaml
id:          TOPO-GATE-0-FACE-COMPLETE
contract:    [TOPO-GATE-0-FACE-COMPLETE]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  []
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_gate0_face_complete.rs
read_allow:
  - loop/scripts/census_row_driver.py
  - loop/results/TOPOLOCAL-DIAG-silence-monocoque.json
  - loop/packets/TOPO-GATE-1.md
tests_required: [truck123d/tests/lp_gate0_face_complete.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn boundary_seeds_inner' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn krawczyk3' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn enclosures_intersect' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'enum FaceSolve' truck123d/src/atlas/characteristic.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'face_nodes_dropped_at_floor' truck123d/src/atlas/characteristic.rs"}
  - {id: A6, min: 1, cmd: "grep -cE 'fn run_pair_census' truck123d/src/bd_bridge.rs"}
  - {id: A7, min: 1, cmd: "grep -cE 'seed_diag' truck123d/src/bd_bridge.rs"}
  - {id: A8, min: 1, cmd: "grep -cE 'trace_projection' truck123d/src/bd_bridge.rs"}
budget:      {turns: 32, ctx_tokens: 110000}
```
