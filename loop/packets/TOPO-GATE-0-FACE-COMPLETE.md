# WORK PACKET TOPO-GATE-0-FACE-COMPLETE — complete per-face root lists, no loop abort

## Context

The recursive certified gate (TOPO-GATE-1, booked BLOCKED) consumes a three-way face
outcome: certified-empty | complete certified root list | typed failure. The audit
(characteristic.rs:1084-1130) shows the landed face solve satisfies NEITHER half of that
contract:

1. `FaceSolve::Root` carries ONE root per face. A face can be crossed several times by
   the contact curve even when the leaf's T1 minor certifies monotonicity in a DIFFERENT
   coordinate, so a single-root face list is incomplete for the gate's seed set P(L).
2. `FaceSolve::Nontransverse` ABORTS the 8-face loop (`break`, :1126): the remaining
   faces are never solved, and the outcome is neither a complete list nor a typed
   budget failure.

This packet generalizes the face solve to complete-list semantics with all faces always
attempted. Soundness is unchanged: every root is individually Krawczyk-certified
(`krawczyk3`, characteristic.rs:4772) and the disjointness of the enclosures is
guaranteed by the face's certified subdivision partition, with the existing
enclosure-intersection deduplication (:1138) as the second belt. This is a strict
generalization: every verdict the old code emitted, the new code can emit with more
information.

## Contract (pre-made judgements)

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
6. New suite `lp_gate0_face_complete`: (a) a synthetic pair fixture whose face carries
   TWO transversal roots - the old code certifies one, the new code certifies both;
   (b) a fixture with a tangential face where the remaining faces are still solved and
   their roots certified; (c) the existing face-solve fixtures stay green with updated
   expectations.
7. House rules: cargo via the cargoq shim; no unwrap/expect on new paths (H-1); float
   comparisons need the same-line `// H-3` opt-out; RESULT.json AT THE WORKTREE ROOT,
   COMMIT BEFORE writing RESULT.json.

## Done-when

1. `cargo fmt --all -- --check` green; `cargo check -p truck123d --locked
   --all-targets` green.
2. Scoped suites green: `cargo test -p truck123d --locked --test lp_gate0_face_complete
   --test lp_topo3_ledger --test lp_topo5_subdiv --test lp_topo_local_a --test
   lp_topo_local_b --test lp_topo_local_c --test lp_topo_local_de --test
   lp_topo_local_m12 --test lp_diag_5_intra_pair_timers`.
3. The two new fixtures demonstrate (a) and (6b) above, with the certified enclosures
   printed and their disjointness asserted.

```yaml
id:          TOPO-GATE-0-FACE-COMPLETE
contract:    [TOPO-GATE-0-FACE-COMPLETE]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  []
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_gate0_face_complete.rs
read_allow:
  - truck123d/src/bd_bridge.rs
  - loop/packets/TOPO-GATE-1.md
tests_required: [truck123d/tests/lp_gate0_face_complete.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn boundary_seeds_inner' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn krawczyk3' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn enclosures_intersect' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'enum FaceSolve' truck123d/src/atlas/characteristic.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'face_nodes_dropped_at_floor' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 25, ctx_tokens: 80000}
```
