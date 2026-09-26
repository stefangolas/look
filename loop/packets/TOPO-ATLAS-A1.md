# WORK PACKET TOPO-ATLAS-A1 — the persistent candidate frontier (contact-atlas Parts II-III)

Status: **READY (TOPO-INTEGRATION-COST landed)**. Theory of record:
`docs/CONTACT_ATLAS_ADMISSION_THEORY.md` Parts II-III (Theorems 3-4, Cor 3.1,
Lemma 5); build spec `docs/CONTACT_ATLAS_BUILD_SPEC.md` wave A1. The
measured target (Phase 1 stage table, landed): `ranges_separate` = 157.8 s
over **29,526,022 calls** (21,531 `is_clear` calls x the full m-scan), of
which `control_range` net-restriction = 156.8 s (99.4%). The frontier makes
most of those calls unnecessary; the allocation fix makes the rest cheap.

## The design (Theorems 3-4, pre-made)

1. **Persistent candidate set.** Each cover cell U carries C(U), the
   opposing restrictions not yet certified separated (Theorem 3: candidate
   covers inherit down the tree by filtering with Sep; Cor 3.1: a
   separation at U is permanent for all descendants — never retested).
   The root set comes from the CT-200 hierarchy's candidate enumeration
   (`atlas/bvh.rs`, landed) instead of all m patches.
2. **Dual-tree form** (Theorem 4): the q-side may also subdivide inside
   `q_has_contact`; every product node is created and tested at most once
   (T20's work identity). Node-pair memoization keyed by (dyadic addresses,
   canonical) — deterministic.
3. **Allocation fix (Phase 2 of the retired plan, absorbed here).**
   `control_range`'s per-call `child_net` heap allocation and
   `q_has_contact`'s per-call stack `Vec` become fixed-size stack arrays —
   all nets are verified 4x4 / 4x2. The p-side restriction over U is
   computed once per U, not per (q, node).
4. **Soundness unchanged**: the same one-sided `ranges_separate` predicate,
   consulted on fewer pairs; C(U) is a certified candidate cover (2.1) at
   every node. A conservative "may intersect" answer is unchanged in kind.

## Cost model (the law)

The 29.5M calls decompose as ~21,531 is_clear calls x ~1,372 (the m-scan):
the frontier removes the (cell, far-q) pairs — measured ~2.3 nodes/q means
nearly all far-q separations are root-level, i.e. pure overhead once hulls
are cached. Predicted: `ranges_separate_calls` falls to the distinct
near-contact pairs (order 1e5-1e6, not 3e7); `control_range` wall falls
5-10x from the allocation fix on the survivors. **Falsifying counter:
`ranges_separate_calls`** — if it stays above 5e6, the frontier failed and
the packet records FAILED_FITNESS.

## Hard constraints

Bitwise-identical outputs (covers, witness verdicts, flux brackets) — the
frontier is a work schedule, not a predicate change; determinism per P5
(canonical order, thread-local + ordered reduction); no HashMap in any
reduction path; H-1; H-3 same-line in tests; cargoq; ASCII. The
`WITNESS_PARSE_CACHE` (landed) is preserved and feeds from the same
parsed-once substrate.

## Stop conditions

1. Bitwise identity fails on any output: stop, the schedule changed a
   verdict — the frontier logic is wrong.
2. The measured `frontier_nodes_visited` exceeds 20% of the baseline call
   count: record FAILED_FITNESS honestly.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green.
2. New fixtures in `lp_topo_integration_cost` (or `lp_topo_atlas_a1`): the
   frontier partition equals the full-scan partition on a synthetic pair
   set (output-identity); an inherited-exclusion case (Cor 3.1) shows zero
   re-evaluation; counters deterministic across 3 runs.
3. Scoped landed suites green: lp_topo_adm_wire, lp_topo_integration_cost,
   lp_gate1_recursive, lp_topo_t3_p2_g1, lp_topo_t3_d,
   lp_topo_gate_budgets, lp_topo_s1_dodge, lp_topo3_ledger,
   lp_topo_local_m12, lp_topo_e4_float, lp_topo_probe3, lp_topo_local_c.
4. The acceptance census (the transferred done-when): f1/monocoque 2 serial
   runs on a quiet host (seed-timer contamination check mandatory), row
   admits within the 600 s ceiling OR refuses with a certified-DIFFERENT
   typed witness payload, outputs bitwise identical,
   `ranges_separate_calls` reported against the cost model.
5. RESULT.json AT THE WORKTREE ROOT. COMMIT BEFORE writing RESULT.json.

```yaml
id:          TOPO-ATLAS-A1
contract:    [TOPO-ATLAS-A1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-INTEGRATION-COST]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_topo_atlas_a1.rs
  - probe_out/
  - loop/results/TOPO-ATLAS-A1-ACCEPT.json
read_allow:
  - loop/results/TOPO-INTEGRATION-COST.json
  - probe_out/2026-09-25/
  - docs/CONTACT_ATLAS_ADMISSION_THEORY.md
  - docs/CONTACT_ATLAS_BUILD_SPEC.md
tests_required: [truck123d/tests/lp_topo_atlas_a1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn is_clear' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn q_has_contact' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn ranges_separate' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn control_range' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'candidate_pairs' truck123d/src/bd_bridge.rs"}
  - {id: A6, min: 1, cmd: "grep -cE 'Theorem 3' docs/CONTACT_ATLAS_ADMISSION_THEORY.md"}
budget:      {turns: 35, ctx_tokens: 140000}
```
