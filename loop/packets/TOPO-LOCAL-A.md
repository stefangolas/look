# WORK PACKET TOPO-LOCAL-A — restricted interval evaluation (LOCAL-1)

Theory: docs/TOPO_LOCAL_THEORY.md §1 (Theorem 1.3, Corollary 1.4, Remark 1.5).
Spec/contracts: docs/TOPO_LOCAL_SPEC.md §1-§2 (read both first).

```yaml
id:           TOPO-LOCAL-A
contract:     [TOPO-LOCAL-A]
class:        design
crates:       [truck123d]
needs:        []
depends_on:   []
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_topo_local_a.rs
read_allow:
  - docs/TOPO_LOCAL_SPEC.md
  - docs/TOPO_LOCAL_THEORY.md
tests_required: [truck123d/tests/lp_topo_local_a.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn patch_range' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn bernstein_iv' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 3, cmd: "grep -cE 'pub fn restrict' truck123d/src/atlas/homogeneous.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'struct PatchCharPair' truck123d/src/bd_bridge.rs"}
budget:       {turns: 28, ctx_tokens: 90000}
```

## The change

The seed stage's interval evaluations (`PatchCharPair::residual_interval`,
`jacobian`, `hessian` — bd_bridge.rs:17841/17846/17866, via `patch_range`
:10988 and `bernstein_iv` :10772) evaluate the interval Bernstein basis over
the queried sub-interval against the FULL coefficient net. That is the
classical loose bound. Replace the evaluation route with exact de Casteljau
restriction to the queried box followed by the tight convex-hull-of-sub-net
bound — the same thing the hull path already does (`child_net`/`control_range`,
bd_bridge.rs:14690/14715; `TensorNet3::restrict`, homogeneous.rs:731).

1. **Reuse, do not re-implement**: extraction calls `TensorNet3::restrict` /
   `child_net`. No new de Casteljau. `CharacteristicPair` trait signatures are
   UNCHANGED — localization lives inside the adapter.
2. **Three audits bind before the route is trusted** (spec §2-A): (a) split
   points rounded outward so the restricted parameter box CONTAINS the queried
   box (theory Definition 1.1); (b) restriction computed from the ROOT net
   directly, never chained from a parent-cached net (chained restriction
   accumulates ε per depth — fatal to the Hessian 1/h² radius); (c) rational
   operands: positive-weight check w̃ − ε > 0 and hull over PROJECTED points,
   or route through the landed `ClearedPair` clearing (ε₀ = clearing rounding).
3. **Kernel-parametric error bound**: ε = ((1+η)^d − 1)·M. Derive η from the
   actual restrict arithmetic (FMA policy, the `1 − t` computation,
   homogeneous handling) and RECORD η in RESULT.json. Widen every returned
   interval by ε outward (theory Theorem 1.3).
4. **Instrumentation** (the deliverable): counters for coefficient products
   evaluated (`net_products`), restrict passes, and — via the ALREADY-landed
   `face_interval_nodes` / `contraction_steps` census fields — the cascade.
   G is the g_cascade node ratio between routes; `net_products` is a flop
   check only (a restricted net has the SAME coefficient count — §1 fact 3).
5. **Route toggle**: a const in bd_bridge.rs selects global vs restricted so
   both routes are runnable; production default = restricted.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the queue
shim). Do not invoke cargo by absolute path; do not unset the shim. Float
comparison epsilons in tests need `// H-3` ON THE SAME LINE. Write
RESULT.json AT THE WORKTREE ROOT. COMMIT BEFORE writing RESULT.json.
`vendor/truck/**` is off-limits. No unwrap/expect outside tests. Hessian
enclosures come from the existing `patch_hessian`; do not add a second
interval-helper set — follow bd_bridge's local `Iv` convention.

## Done-when

1. fmt / `cargo check --locked -p truck123d --all-targets` /
   `cargo clippy --locked -p truck123d --lib` green.
2. New suite lp_topo_local_a.rs green, covering: (a) restriction exactness —
   for fixture boxes, the restricted enclosure CONTAINS the true range at
   probe points and is tighter-or-equal in width than the global route's;
   (b) soundness — a manufactured case where the global route's loose basis
   intervals would exclude a true value, and the restricted route does not;
   (c) the three audits each pinned by a test (outward splits; root-net
   directness; rational positive-weight refusal path); (d) counters emit both
   routes; (e) route toggle source-pinned.
3. Differential acceptance: on the landed fixture battery, certified sets with
   the restricted route are a SUPERSET (within recorded tolerances) of the
   global route's — set-inclusion, NEVER bitwise (T1 makes ULP drift
   legitimate; the reanchor doctrine applies).
4. RESULT.json records η, ε₀ (0 for stored coefficients; the clearing radius
   for ClearedPair), and the measured net_products + cascade numbers on the
   fixtures.

## Stop conditions

- `scope_guard`: >450 production LOC — STOP and record.
- `certified_shrink`: any fixture certified set element lost beyond tolerance.
- `soundness`: any manufactured probe value excluded by the restricted
  enclosure.
