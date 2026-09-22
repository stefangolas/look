# WORK PACKET TOPO-LOCAL-C — spatial retirement, Dovetail(U) (RETIRE-1)

Theory: docs/TOPO_LOCAL_THEORY.md §3 (Theorem 3.2, H1-H6, Remarks 3.4-3.7),
§5 Corollary (no whole-parent fallback). Spec/contracts: §2-C.

```yaml
id:           TOPO-LOCAL-C
contract:     [TOPO-LOCAL-C]
class:        design
crates:       [truck123d]
needs:        []
depends_on:   [TOPO-LOCAL-B]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_topo_local_c.rs
read_allow:
  - docs/TOPO_LOCAL_SPEC.md
  - docs/TOPO_LOCAL_THEORY.md
tests_required: [truck123d/tests/lp_topo_local_c.rs]
anchors:
  - {id: A1, min: 3, cmd: "grep -cE 'fn interior_critical_seeds' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn dovetail_directions' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 4, cmd: "grep -cE 'direction_base_budget' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn seed_pair_inner' truck123d/src/atlas/characteristic.rs"}
budget:       {turns: 26, ctx_tokens: 85000}
```

## The change

The dovetail currently receives the WHOLE leaf whenever the recursion is not
fully certified-empty — certified subregions are re-searched. Carry the
subdivision partition L = E ∪ T ∪ U explicitly and pass ONLY U downstream:

1. **The seam is one statement**: `interior_critical_seeds(pair, cell, config)`
   at characteristic.rs:1627. The dovetail is a pure function of
   (pair, box, config) — it reads no thread-locals. Restrict its domain: for
   a recursion-consumed leaf, run it on the Unfinished children's boxes (the
   U-set) instead of the parent, with the Resolved children's certified roots
   available as context. E is never re-searched; T is never re-searched.
2. **Node-aligned retirement (H2)**: retirement keys are nodes of the
   canonical subdivision tree — `NodeKey = (depth, Morton index)`; the SSI
   leaf-cover leaves are roots of their own trees. Never retire a region that
   is not a tree node (Remark 3.5: partial retirement breaks monotonicity).
3. **≺ and the early exit (H3 — the design core)**: define the depth-major
   order ≺ over the dovetail's work items (direction × cell) and reconcile
   the landed early-exit-on-first-seed rule (characteristic.rs:1250-1254)
   with the Dovetail(B) model. Parallelism = ≺-chunks processed concurrently
   (Φ is pure), committed in ≺ order — mirror the landed `run_pair_census`
   Flusher pattern (bd_bridge.rs:17453/17467) and VERIFY it satisfies ≺-commit
   rather than assuming it (Remark 3.7: work-stealing violates H3).
4. **Γ_old by structural budgets**: the equal-or-grown comparison set is the
   old solver's output under its own structural budgets (direction budgets
   `direction_base_budget << index`, `CONTRACTION_MAX_STEPS`, the TOPO-5
   ceilings) — never the 600 s harness cap. State this in the suite.
5. **H4**: the dovetail's own budget is untouched; Phase B's chain budgets
   are not charged to it (Remark 3.4 is the failure being avoided).
6. **Instrumentation**: `dovetail_domain_leaves` (leaves the dovetail
   actually receives) vs `dovetail_domain_retired` (leaves withheld as E/T)
   — the suite asserts the dovetail receives only U.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the queue
shim). Do not invoke cargo by absolute path; do not unset the shim. Float
comparison epsilons in tests need `// H-3` ON THE SAME LINE. Write
RESULT.json AT THE WORKTREE ROOT. COMMIT BEFORE writing RESULT.json.
`vendor/truck/**` is off-limits. No unwrap/expect outside tests. The
`Resolved{boundaries}` payload (recorded, unconsumed today) is the retirement
input — consume it, do not re-derive.

## Done-when

1. fmt / check -p truck123d --all-targets / clippy -p truck123d --lib green.
2. New suite lp_topo_local_c.rs green: (a) a leaf whose recursion fully
   certifies (E ∪ T = L) NEVER enters the dovetail; (b) a partially resolved
   leaf passes exactly the Unfinished children's boxes; (c) certified sets
   equal-or-grown vs the whole-parent path on every fixture (T3 part 1);
   (d) retirement keys are tree nodes; (e) ≺-commit determinism across
   simulated schedules.
3. Landed suites (lp_topo5_subdiv, lp_topo3_ledger, lp_w4_sct_cone,
   lp_seed_domain_wiring) green; counter amendments sanctioned-inline.
4. RESULT.json records the ≺ definition and the retirement rule.

## Stop conditions

- `scope_guard`: >350 production LOC — STOP and record.
- `completeness_violation`: any point certified by the whole-parent path not
  certified by Dovetail(U) on the fixtures.
- `h2_violation`: any retirement of a non-tree-node region.
