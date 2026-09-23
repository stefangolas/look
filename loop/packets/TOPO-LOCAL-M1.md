# WORK PACKET TOPO-LOCAL-M1 — restricted evaluation in the membership stage (LOCAL-1, second site)

Theory: docs/TOPO_LOCAL_THEORY.md §1 (Theorem 1.3, Corollary 1.4).
Spec/contracts: docs/TOPO_LOCAL_SPEC.md §2-M (Phase M1). Precedent: TOPO-LOCAL-A
(the landed seed-adapter wiring — this packet ports it to the membership/classify
evaluation sites).

```yaml
id:           TOPO-LOCAL-M1
contract:     [TOPO-LOCAL-M1]
class:        design
crates:       [truck123d]
needs:        []
depends_on:   [TOPO-LOCAL-DE]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_topo_local_m1.rs
read_allow:
  - docs/TOPO_LOCAL_SPEC.md
  - docs/TOPO_LOCAL_THEORY.md
  - truck123d/tests/lp_topo_local_a.rs
tests_required: [truck123d/tests/lp_topo_local_m1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn cell_flux_exact' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn sub_net' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn restricted_patch_range' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'mod membership' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn placed_box_patches' truck123d/src/bd_bridge.rs"}
budget:       {turns: 24, ctx_tokens: 80000}
```

## The change

Phase A wired the restricted de Casteljau evaluation route into the SEED
adapter only (its recorded known-limitation: "membership/classify keep the
global route"). The TOPOLOCAL-ACCEPT census then measured the wall migrating:
**307.4 s of the 328.7 s monocoque run is the membership stage** (0 cells
certified, 11,817 Newton proposals / 0 converged). Port the landed restricted
route to the membership/classify evaluation sites:

1. **The helpers are landed** — `restricted_patch_range`,
   `restricted_patch_derivative_u/v`, `restricted_patch_hessian`
   (bd_bridge.rs, from TOPO-LOCAL-A) with the kernel-parametric ε bound
   (η = 4u, outward widening). CALL THEM; do not re-implement.
2. **The sites**: every membership/classify-path interval evaluation of a
   patch over a box — the `membership` module (bd_bridge.rs) and the
   classify-path call sites that feed `cell_flux_exact`'s callers. Grep the
   `patch_range` / `patch_derivative_*` call sites within the membership and
   boolean-admission paths; each becomes a restricted call. Sites outside the
   membership/classify path (e.g. the seed adapter, already restricted; the
   volume-facts path) are OUT OF SCOPE — record any you find adjacent.
3. **The three audits carry over** (outward split points; root-net-direct
   restriction — never chained from a parent-cached net; rational
   positive-weight check with the ClearedPair deferral). Port the audit tests
   from lp_topo_local_a.rs with membership fixtures.
4. **Counters**: the route counters (`net_products`, `restrict_passes`)
   thread through the membership census fields (append-only, serde-default);
   the G metric is the membership-stage wall / node ratio between routes on
   the fixture battery.
5. **Route toggle**: mirror Phase A's const-toggle pattern so both routes
   are runnable; production default = restricted.
6. **EXPLICIT NON-GOAL**: rational cells stay uncertifiable (that is M2's
   flux_rational wiring). This packet makes every UNIT-WEIGHT-cell attempt
   restricted and tight; the differential suite must NOT claim rational-cell
   certifications.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the queue
shim). Do not invoke cargo by absolute path; do not unset the shim. Float
comparison epsilons in tests need `// H-3` ON THE SAME LINE. Write
RESULT.json AT THE WORKTREE ROOT. COMMIT BEFORE writing RESULT.json.
`vendor/truck/**` is off-limits. No unwrap/expect outside tests. Follow
bd_bridge's local `Iv` convention; no new interval-helper set.

## Done-when

1. fmt / `cargo check --locked -p truck123d --all-targets` /
   `cargo clippy --locked -p truck123d --lib` green.
2. New suite lp_topo_local_m1.rs green: (a) the membership-path restricted
   enclosure contains the true range and is tighter-or-equal vs the global
   route on fixtures; (b) the three audits pinned; (c) counters emit both
   routes; (d) route toggle source-pinned; (e) differential — certified
   sets superset within recorded tolerances (set-inclusion, never bitwise;
   reanchor doctrine).
3. Landed suites touching membership/classify green (the membership-module
   tests, lp_topo3_ledger, lp_topo5_subdiv, lp_topo_local_a/b/c/de).
4. RESULT.json records the audited site list, η, and the measured
   net_products/cascade numbers.

## Stop conditions

- `scope_guard`: >350 production LOC — STOP and record.
- `certified_shrink`: any fixture certified set element lost beyond
  tolerance.
- `soundness`: any manufactured probe value excluded by the restricted
  enclosure.
