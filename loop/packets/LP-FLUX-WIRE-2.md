# WORK PACKET LP-FLUX-WIRE-2 - wire the deferred core into the producer: P1 density threading, P2 region-side + condition-3 re-expansion, P5 covered-once, S2 census reuse (the mandated suites' contracts are updated BY this packet)

Status: **READY** (authored 2026-10-08 at HEAD eb2ba8f2). Class:
design. This packet completes what LP-FLUX-TRIM-1 landed as helpers
and deferred on a spec conflict THE ORCHESTRATOR AUTHORED (the
mandated suites froze the old contract outside write_allow). This
time the pinned suites are IN the write allow, and their assertion
changes are the packet's contract updates - enumerated, not
discovered.

## The work (all pre-made; TRIM-1's helpers are landed)

1. **P1 wiring - the density integrand.**
   `density_integrand_from_net` (landed, curve_flux.rs) constructs
   the exact density `Integrand`; the producer does not call it
   because the panel-integration site inside
   `pair_projection_census_body`'s cfg(not(test)) block carries the
   `CharacteristicPair` adapter, not the parsed patch. NOTE: the
   census body RECEIVES `a_parsed`/`b_parsed` (its signature has
   them) - the patch is reachable at the body level; the blocker is
   whatever closure boundary moves only the adapter into the
   integration site. Thread the control net (or the constructed
   `Integrand`) through that boundary; feed
   `Integrand{terms}` into `curve_flux_integral`. The orientation
   sign applies once at the record level (SOUNDNESS-1). Fixture:
   `lp_flux_trim1`'s exactness fixture promoted to assert the
   PRODUCER's installed bracket equals the straddle path's
   certified bracket for the same constructed task (the O1 identity,
   end to end).
2. **P2 - region_side + condition-3 re-expansion.** Per
   edge-terminal component: the certified region probe (one
   classify_point-class membership evaluation at the curve's
   certified midpoint offset by the orientation sign), carried on
   `PairFluxComponent.region_side`; condition 3 becomes
   certified-closed OR (edge-terminal AND certified region_side AND
   both non-u=1 edge classes genuinely contribute zero - the audit's
   horizontal/u=0 derivation asserted in source). The u=1 edge term
   itself: `int G(1,v) dv` over the certified v-range, added with
   the walk's orientation (TRIM-1 deferred this WITH P2 - land it
   here; §15's derivation is the contract).
3. **P5 - covered-once.** The conservative overlap predicate
   (overlapping (u,v) node boxes AND overlapping lambda ranges =>
   `CurveFluxIneligibility::OverlappingComponents`), checked across
   the task's whole candidate set before the bracket concat.
4. **S2 - census reuse.** The armed producer re-runs
   `pair_projection_census(a,b)` at the install site (the measured
   +12.7s mono / +137s EC overhead). Reuse the funnel's already-run
   census: thread the merged census (or its flux_records) to the
   install site instead of re-invoking.
5. **The mandated-suite contract updates (THE point of this
   packet's write allow).** The FULL pin set, enumerated mechanically
   (`grep -rl 'PairFluxComponent {' truck123d/tests`, per the first
   attempt's SPEC_GAP stop — 16 sites across FIVE suites):
   `lp_bridge1.rs` (3), `lp_bridge2.rs` (2), `lp_flux_closure1.rs`
   (2), `lp_flux_soundness1.rs` (7), `lp_flux_trim1.rs` (2). ALL
   FIVE are in write_allow. Update them to the NEW contract: struct
   literals gain the new fields, condition-3 assertions flip to the
   re-expanded rule, and each changed assertion gets a one-line
   comment citing this packet. These are contract updates, not
   gate-loosening: the edge-terminal arm goes from REFUSED to
   certified-probe-gated, and the refusal fixtures for
   probe-failure/overlap stay refusals.
6. **The O1 fixture's reachability, decided honestly (the first
   attempt's second stop condition).** The producer is
   `cfg(not(test))`; a true producer-vs-straddle end-to-end fixture
   is NOT worker-testable. Therefore: the worker's fixture (i) is
   the HELPER-LEVEL identity (`density_integrand_from_net`'s
   bracket == the straddle path's certified bracket for the same
   constructed task input); the END-TO-END producer-vs-straddle
   agreement is the ORCHESTRATOR's armed census read (the
   bracket-agreement check is already in the validation section) —
   it is the authoritative O1 verification and is recorded as such
   in the ledger.
6. **P3b stays deferred (recorded, not forgotten).** The certified
   length bound's monomial L1 form widens brackets past the volume
   budget (TRIM-1's finding). The degree-8 guard stays. A tighter
   certified length (e.g. derivative-norm sup via interval evaluation
   with a tighter form than L1-monomial) is its own future packet -
   do NOT attempt it here.

## Fixtures

`truck123d/tests/lp_wire2.rs`: (i) the O1 identity end-to-end
(producer bracket == straddle bracket on a constructed task);
(ii) an edge-terminal component with a certifiable region side
installs, with the u=1 edge term present (the K2 reproduction,
now positive); (iii) region-probe failure refuses (typed, counted);
(iv) overlap refuses; (v) the mandated suites' updated assertions
hold; (vi) disarmed byte-identity; (vii) determinism.

## Validation (ORCHESTRATOR, not the worker)

Post-merge: the decisive armed mono/EC census (with TIMERS-1's
phase timers). Expected: `leaves_folded > 0` for the first time,
straddle collapse on eligible tasks, bracket agreement with the
disarmed run. The roadmap's outcome branches apply.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets`
   green; clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums`.
2. `cargo test -p truck123d --locked --test lp_wire2` green AND
   `--test lp_flux_trim1 --test lp_flux_soundness1 --test
   lp_bridge1 --test lp_bridge2 --test lp_curveflux_wire1` green.
3. All cargo through the queue. RESULT.json at the WORKTREE ROOT,
   status `"done"`, notes naming: the closure boundary that hid the
   patch (P1), the region probe's certificate source (P2), the
   overlap tolerance (P5), the reuse path (S2), and every mandated-
   suite assertion changed.

```yaml
id:          LP-FLUX-WIRE-2
contract:    [LP-FLUX-WIRE-2]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-FLUX-TRIM-1, LP-FLUX-CLOSURE-1, LP-SCHED-TIMERS-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/curve_flux.rs
  - truck123d/tests/lp_wire2.rs
  - truck123d/tests/lp_bridge1.rs
  - truck123d/tests/lp_bridge2.rs
  - truck123d/tests/lp_flux_soundness1.rs
  - truck123d/tests/lp_flux_trim1.rs
  - truck123d/tests/lp_flux_closure1.rs
  - docs/SEED_BOTTLENECK_THEORY.md
  - probe_out/flux_wire2/
  - loop/results/LP-FLUX-WIRE-2.json
read_allow:
  - loop/results/LP-FLUX-TRIM-1.json
  - loop/results/LP-FLUX-SOUNDNESS-1.json
  - loop/results/LP-AUDIT-DOOR-1-SURVEY.json
  - loop/results/ATTRIB-36-SEED-UNRESOLVED.json
tests_required: [truck123d/tests/lp_wire2.rs]
anchors:
  - {id: W1, min: 1, cmd: "grep -cE 'fn density_integrand_from_net' truck123d/src/bd_bridge.rs"}
  - {id: W2, min: 1, cmd: "grep -cE 'fn install_curve_flux_task' truck123d/src/bd_bridge.rs"}
  - {id: W3, min: 1, cmd: "grep -cE 'fn pair_projection_census_body' truck123d/src/bd_bridge.rs"}
  - {id: W4, min: 1, cmd: "grep -cE 'PANEL_FIT_MAX_DEGREE' truck123d/src/atlas/curve_flux.rs"}
budget:      {turns: 20, ctx_tokens: 100000}
```
