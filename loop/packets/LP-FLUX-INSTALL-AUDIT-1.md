# WORK PACKET LP-FLUX-INSTALL-AUDIT-1 - make the eligibility producer observable, then classify every real component against the install conditions (audit-first; NO fix)

Status: **READY** (authored 2026-10-06 at HEAD 81af55e9). Class:
instrumentation + audit (survey-grade outcomes, real code changes but
zero behavior change). Evidence: three consecutive producer packets
(LP-CURVEFLUX-WIRE-1, LP-ELIGIBILITY-BRIDGE-1, LP-SEPARATED-RECORDS-1)
landed green synthetic fixtures while BOTH real rows stayed
bit-identical to disarmed (mono cells_refined=29874 / EC 181885,
final brackets bit-identical, zero `leaves_folded` observable, and the
door census never even reaches the output on a refusal path). The
producer's install verdicts are discarded (`let _ = install...`), its
census counters are thread-locals that never reach the run counters,
and its diag emits only on the success path. This packet replaces the
guess-a-fix loop with measurements.

## Part A - instrumentation (byte-identical when disarmed; armed adds telemetry ONLY)

1. **Per-task install verdicts.** `install_curve_flux_task` returns a
   typed verdict; the caller (bd_bridge.rs ~31611/31624) stops
   discarding it. Count per boolean node:
   `installed / cond1_blocked (None candidate) / cond2_blocked
   (unit weight) / cond3_blocked (open component) / empty_set_skipped
   / no_candidates`. Aggregate into the run-level census
   (`CurveFluxCensus` gains these counters).
2. **Per-component classification.** For every lifted component:
   `closed`, `edge_terminal` (and now `interior_open` = neither), plus
   `panel_refused` per `TubeRefusal` code. Aggregate the same way.
3. **The census reaches the output.** Fold `CurveFluxCensus` into the
   run counters via the landed phase0 delta mechanism (the
   LP-WIDTH-FOLD-1 pattern: per-pair/per-node deltas folded in
   candidate order), AND emit `curve_flux_diag` on EVERY exit path of
   `certify_boolean_volume_impl` - success, refusal, and the
   scheduler's exhaustion return (the trap-13 class: the refusal path
   is exactly where the diag has been missing).
4. **Determinism.** The counters are ordered folds; two armed runs
   must produce bit-identical histograms. Disarmed = no allocation,
   byte-identical (the existing fixtures hold).

## Part B - the real-fixture audit (the synthetic gap, closed)

1. **Capture real traces.** Extend the landed dump machinery (the
   DIEHARD-DUMP-1 pattern) or add a `LOOK_FLUX_DUMP=<path>` hook:
   when armed, dump per-pair the lift INPUTS and OUTPUTS for one real
   boolean node - the `TraceOutcome`s (anchors, terminal slab
   certified boxes, closed flags) and the lifted components' node
   coordinates, closed/edge_terminal verdicts, and panel brackets.
   File ONE real node's dump (mono's first node with contact pairs)
   to `probe_out/flux_install_audit1/`.
2. **The fixture.** Commit a trimmed real-trace fixture (one or two
   real `TraceOutcome`s, exact floats) as a test input file. The test
   runs `certified_component_from_trace` on it and ASSERTS the
   classification the dump showed - the synthetic fixtures
   constructed edge-terminal nodes AT 0/1 and closed loops; real
   traces stop at slab-width from the domain edge, and this fixture
   pins what they actually look like.
3. **The audit table** (in RESULT notes, from the real dump): per
   component - closed? edge-terminal? under the 1e-12 point test?
   would a certified-box test (the terminal slab's interval reaching
   the domain boundary) say edge-terminal instead? per task - which
   condition blocked install? This table IS the diagnosis; the next
   fix packet is authored from it, not from a static read.

## Known suspects to classify (not fix): list what Part B must answer

- S1: the 1e-12 edge-terminal POINT test vs terminal slabs whose
  certified box reaches the edge but whose midpoint sits ~slab-width
  away (atlas/curve_flux.rs:360-367; mono has ~14 closed of ~656
  components - if S1 is true, condition 3 refuses ~everything).
- S2: `pair_projection_census(a, b)` at the install site - re-run or
  cached? (The armed wall overhead, mono +12.7s / EC +137s, suggests
  a re-run; classify, don't fix.)
- S3: the task<->pair index mapping (a_kept/b_kept order,
  all_candidates vs the census's 233 pairs vs task indices >3172 on
  mono) - does every task's candidate list resolve to records that
  exist? Count mapping misses.
- S4: the discarded `install_curve_flux_task` Err population - now
  counted by Part A item 1.

## Scope guards

- NO semantic change to lift, panels, conditions, or the scheduler.
  A disarmed run is byte-identical; an armed run's VOLUME path is
  byte-identical (telemetry only). If any existing fixture breaks,
  STOP - that is a finding, file it.
- `vendor/truck` untouched. All cargo through the queue.

## Fixtures

`truck123d/tests/lp_flux_install_audit1.rs`: (i) the verdict counters
count constructed cond1/2/3 failures correctly; (ii) the phase0 fold
carries the census to the run counters; (iii) the diag emits on a
refusal path (construct one); (iv) the real-trace fixture classifies
as captured; (v) disarmed byte-identity.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets`
   green; clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums`.
2. `cargo test -p truck123d --locked --test lp_flux_install_audit1`
   green AND `--test lp_bridge1 --test lp_bridge2` green.
3. The real node's dump filed under `probe_out/flux_install_audit1/`.
4. RESULT.json at the WORKTREE ROOT, status `"done"`, with the Part B
   audit table in notes. COMMIT BEFORE writing RESULT.json.

```yaml
id:          LP-FLUX-INSTALL-AUDIT-1
contract:    [LP-FLUX-INSTALL-AUDIT-1]
class:       survey
crates:      [truck123d]
needs:       []
depends_on:  [LP-SEPARATED-RECORDS-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/curve_flux.rs
  - truck123d/tests/lp_flux_install_audit1.rs
  - probe_out/flux_install_audit1/
  - loop/results/LP-FLUX-INSTALL-AUDIT-1.json
read_allow:
  - loop/results/LP-SEPARATED-RECORDS-1.json
  - loop/results/CENSUS9R-MONOCOQUE-CURVEFLUX.json
  - loop/results/CENSUS9R-ENGINE-COVER.json
  - truck123d/tests/lp_bridge1.rs
  - truck123d/tests/lp_bridge2.rs
tests_required: [truck123d/tests/lp_flux_install_audit1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn install_curve_flux_task' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'no_contact_flux_record' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'CURVE_FLUX_EDGE_TOLERANCE' truck123d/src/atlas/curve_flux.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'struct CurveFluxCensus' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn pair_projection_census' truck123d/src/bd_bridge.rs"}
budget:      {turns: 18, ctx_tokens: 90000}
```
