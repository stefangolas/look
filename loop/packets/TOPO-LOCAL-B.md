# WORK PACKET TOPO-LOCAL-B — deterministic bounded first-order exit (FIRST-1)

Theory: docs/TOPO_LOCAL_THEORY.md §5 A2 (Proposition 5.1), §3 (T3, Remark 3.6).
Spec/contracts: docs/TOPO_LOCAL_SPEC.md §2-B.

```yaml
id:           TOPO-LOCAL-B
contract:     [TOPO-LOCAL-B]
class:        design
crates:       [truck123d]
needs:        []
depends_on:   []
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/atlas/tangent_cone.rs
  - truck123d/tests/lp_topo_local_b.rs
read_allow:
  - docs/TOPO_LOCAL_SPEC.md
  - docs/TOPO_LOCAL_THEORY.md
tests_required: [truck123d/tests/lp_topo_local_b.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn unresolved_verdict' truck123d/src/atlas/tangent_cone.rs"}
  - {id: A2, min: 3, cmd: "grep -cE 'SCT_SEED_SUBDIV_MAX_DEPTH' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn seed_subdivide_recursion' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'struct SctCensus' truck123d/src/atlas/tangent_cone.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn seed_pair_inner' truck123d/src/atlas/characteristic.rs"}
budget:       {turns: 24, ctx_tokens: 80000}
```

## The change

The TOPO-5 recursion refines to fixed depth/child ceilings even when the
certification margin has stopped improving — on structurally indecisive
geometry that is the measured 4.0-8.8× regression (spec §1 item 5). Replace
depth-driven persistence with a deterministic bounded exit:

1. **FirstOrderBudget** {max_depth, max_nodes, min_width, margin_factor,
   stall_rounds} — applied PER REFINEMENT CHAIN. The certification margin μ is
   the Krawczyk contraction ratio max_i rad K_i / rad X_i for root boxes, or
   the exclusion gap (distance of 0 from the enclosure / its width) for
   exclusion. Exit `FirstOrderUnresolved` at the first of: N_max nodes; a box
   narrower than h_min; depth D_max; or μ failing to improve by margin_factor
   over stall_rounds consecutive levels.
2. **`FirstOrderUnresolved` asserts NO topology** — stagnation does not imply
   tangency (theory §4 of the proposal, restated in spec §2-B). The leaf then
   falls through to the byte-identical dovetail exactly as `Unfinished` does
   today. No certified set may shrink: the exit only re-routes work the old
   path would have spent.
3. **Determinism (Proposition 5.1)**: the verdict is a function of the leaf
   and the input alone. Parallelism across leaves only; NO shared counters,
   no atomics, no wall clock, no thread-count-dependent FP reduction in any
   verdict path; one fixed FMA policy.
4. **Remark 3.6 monotonicity pin**: the recursion feeds the PARENT's Jacobian
   enclosure to child gates (characteristic.rs:1584-1590). That is sound only
   because the atlas's decisive-ancestor inheritance is verdict-preserving —
   source-pin that this invariant is what the budget exit relies on.
5. **Consume `SctCensus`** (tangent_cone.rs:574 — landed, never used) or fold
   its counters into the routing census; do not leave a third dead counter
   set. The landed `cone_*` counter names/types are unchanged; new counters
   are append-only (`first_order_unresolved` etc.), serde-default.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the queue
shim). Do not invoke cargo by absolute path; do not unset the shim. Float
comparison epsilons in tests need `// H-3` ON THE SAME LINE. Write
RESULT.json AT THE WORKTREE ROOT. COMMIT BEFORE writing RESULT.json.
`vendor/truck/**` is off-limits. No unwrap/expect outside tests.

## Done-when

1. fmt / check -p truck123d --all-targets / clippy -p truck123d --lib green.
2. New suite lp_topo_local_b.rs green: (a) a stall chain exits
   FirstOrderUnresolved within budget while the old path would have hit the
   depth ceiling (the μ-improvement exit fires FIRST); (b) a resolving chain
   still resolves (no premature exit — margins improving ⇒ continue);
   (c) verdicts are bitwise identical across two runs in the same process and
   across a simulated different leaf-interleave order (per-chain budgets only);
   (d) dovetail fall-through byte-identical to the landed path on Unfinished;
   (e) budget tuple source-pinned.
3. Landed suites touching the recursion (lp_topo5_subdiv 7, lp_topo3_ledger
   10, lp_w4_sct_cone 19, lp_seed_domain_wiring 5) green — the depth-ceiling
   test semantics may need the sanctioned counter-amendment flow if
   `BudgetExhausted`/`Subdivide` routing shifts; record any amendment inline.
4. RESULT.json records the budget tuple defaults and the μ definitions.

## Stop conditions

- `scope_guard`: >300 production LOC — STOP and record.
- `completeness_violation`: any fixture leaf the old solver certifies now
  refuses or loses roots.
- `nondeterminism`: any verdict differing across runs or leaf orders.
