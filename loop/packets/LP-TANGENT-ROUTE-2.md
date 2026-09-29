# WORK PACKET LP-TANGENT-ROUTE-2 — the fold proposer runs on the cleared form; the proposer cannot veto the judge

Status: **READY** (authored 2026-09-27 at HEAD ee02a96a+). Class: design
(defect repair — the third instance of the proposer-starvation pattern).

## The defect (measured, this session)

LP-TANGENT-ROUTE-1's fold route ran on every nontransverse leaf and
certified nothing: the per-pair gate diagnostics show the route
attempting and refusing on all 138 boundary_nontransverse pairs. The
mechanism, read at line level: `certify_fold`'s float proposer is
`polish(pair, direction, start)` — the LANDED S_a polish on the QUOTIENT
form, whose f64 cancellation floor sits above its hardcoded 1e-14
acceptance. It is the same defect that starved the face arm (0/33,480)
and that the E4 bypass fixed for the interior route: on this corpus the
quotient polish converges ~0% while the cleared form converges ~100%.
`certify_fold` has no E4-style fallback, so the fold route never
produced a single proposal and every leaf kept the typed refusal.

## Design (pre-made)

1. **The proposer runs on the cleared form.** In `certify_fold`, wrap the
   adapter: `let cleared = ClearedPair(pair);` and drive the Sⱼ polish on
   the wrapper — `polish(&cleared, direction, start)` — so the residual
   rows are the denominator-cleared polynomial G (identical zero set,
   no division, noise floor at the rounding scale). The ClearedPair
   wrapper is landed (LP-RES-POLY-SEED-REFORMULATION) and implements the
   full CharacteristicPair trait, so `polish` type-checks unchanged. The
   Sⱼ gauge machinery (square_point / square_point_jacobian with a = eⱼ)
   is gauge-generic and works on the wrapper verbatim.
2. **The proposer cannot veto the judge.** Track the best iterate across
   all candidate starts (minimal ‖Sⱼ‖∞). If no start met the acceptance,
   run `certify_square4` once on the unclipped ε-inflated box around the
   BEST iterate anyway (the landed radius ladder, unchanged). Krawczyk
   decides; a proposer that stagnates above its tolerance still gets its
   iterates certified if they deserve it. This is the CERT item-5
   semantics applied to the fold route.
3. **Counters.** `fold_propose_attempts` / `fold_propose_converged` /
   `fold_propose_stagnation_fallbacks`, additive and folded like the
   other fold_route counters; the per-pair gate_diag line renders them.
   Unarmed paths byte-identical.
4. **Scope guard.** No other behavior change: the split-at-fold
   machinery, the transverse-axis selection, the V2 code propagation and
   the unclipped boxes are unchanged. The fold route still refuses typed
   when Sⱼ genuinely has no root (singular point of C, degenerate fold).

## Pass criterion

The booked post-landing census (LOOK_TRACE, LOOK_NEWTON_PROBE=1, cancel
OFF): `fold_route_certified` becomes nonzero; the boundary_nontransverse
refusal count drops by the number of pairs whose residual boxes held
certifiable folds; the remaining refusals carry true codes. Fixture (i)
below must show the polish-on-quotient failing and the cleared proposer
succeeding on the SAME start — that is the defect's reproduction.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   qtest green; clippy clean on the diff.
2. Fixtures in `tests/lp_tangent_route2.rs`: (i) a rational fold pair
   where the quotient polish returns None and the cleared proposer
   converges, and the fold certifies; (ii) the stagnation fallback:
   a start whose correction never meets tolerance still yields a
   certified fold via the best-iterate box; (iii) a singular-point pair
   (τ* = 0) still refuses typed; (iv) byte-identity for pairs the
   previous route certified.
3. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.

```yaml
id:          LP-TANGENT-ROUTE-2
contract:    [LP-TANGENT-ROUTE-2]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-TANGENT-ROUTE-1]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_tangent_route2.rs
  - probe_out/
  - loop/results/LP-TANGENT-ROUTE-2.json
read_allow:
  - loop/results/LP-TANGENT-ROUTE-1-CENSUS.json
  - docs/SEED_BOTTLENECK_THEORY.md
tests_required: [truck123d/tests/lp_tangent_route2.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn certify_fold' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn fold_route_attempt' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'struct ClearedPair' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn certify_square4' truck123d/src/atlas/characteristic.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn box_around_unclipped' truck123d/src/atlas/characteristic.rs"}
  - {id: A6, min: 2, cmd: "grep -cE 'fold_route_attempts' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 15, ctx_tokens: 80000}
```
