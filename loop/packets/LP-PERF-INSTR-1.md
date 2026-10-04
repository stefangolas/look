# WORK PACKET LP-PERF-INSTR-1 - the measurement packet that ranks the perf levers: memo-miss classification, a hull-exclusion timer, enclosure-width stats

Status: **READY** (authored 2026-10-04 at HEAD 368d4895). Class: design
(instrumentation-only; the perf chain's FIRST packet - the NETSHAPE
lesson: no lever ships before a measurement ranks it). Evidence: census 6
(f1/monocoque, 151.0 s wall, seed_us 1,398 s cumulative, ~9.2x parallel):
~95% of the seed stage is UNTIMED, RIP-attributed to `blossom_into` (de
Casteljau inner loop) ~33% + allocation machinery ~22-28% + the witness/
hull machinery (15.8M hull exclusions, 2.3M separation calls); the net
memo reports 155,860 capped consults on monocoque and 1,219,332 on
engine cover (the cap bites 8x harder there). The queued levers this
packet ranks: (1) memo eviction policy, (2) de Casteljau/memo-fill
allocations, (3) mean-value form for point-like queries, (4) oriented
slabs.

## Design (pre-made; the worker churns)

1. **Memo-miss classification.** `NetMemoCensus` gains three
   sub-counters, classified at the existing fill sites
   (`net_memo_fill_numerator_into` / `net_memo_fill_weights_into`
   already know created vs capped vs entry-exists):
   * `miss_stored` - first touch, the entry was created (a later
     re-consult of this key hits; no waste).
   * `miss_repeat_capped` - the cap refused the store AND this key was
     consulted before in this run (a repeat consult the cap wasted - the
     eviction-policy lever's direct evidence). Detected with a
     fixed-size direct-mapped shadow table (a power-of-two array of key
     hashes with a set flag, sized ~2^20 slots, cleared at memo
     install): a miss whose hash slot is already set is a repeat. No
     allocation, no growth, deterministic.
   * `miss_first_capped` - the cap refused the store and the key is
     first-touch.
   `net_memo_record_miss` gains the call-site classification; the
   `format_net_memo_diag` line gains the three fields. Determinism: the
   shadow table is keyed on hashes of the existing `NetMemoKey`, no
   ordering dependence.
2. **Hull-exclusion timer.** The witness/hull census that renders
   `witness_projected_diag` (already carrying `projected_hull_builds`,
   `projected_hull_exclusions`, `classify_point_us`) gains
   `hull_build_us` and `hull_exclusion_us` - the wall time of the hull
   build and of the exclusion/separation loop, accumulated at the same
   sites that increment the existing counters. This turns "15.8M
   exclusions" into a per-exclusion cost, which ranks lever (4) (oriented
   slabs) and the hull machinery's share of the 95% untimed block.
3. **Enclosure-width stats.** At the LOCAL-1 restricted-route evaluation
   output (the machinery around `LocalEvalCensus`), record the returned
   enclosure widths: a log2-bucketed histogram (64 buckets spanning
   [2^-1074, 1]) plus min/mean/max, accumulated in a new census struct,
   rendered as a `local_eval_width_diag` line beside the existing route
   counters. Enclosure width is the cost model's per-op cost (it drives
   both T_eval work and the downstream Krawczyk volume) - its
   distribution says whether the mean-value-form lever (3) and the
   enclosure-size lever have headroom.
4. **A memo-cap knob (measurement infrastructure).** `net_memo_cap()`
   gains an opt-in env override (`LOOK_NET_MEMO_CAP`, parsed once at
   first read, default = the landed cap) - the next census can A/B the
   cap without a code change, the LOOK_FLUX_ARM precedent. Unset env =
   bit-identical behavior.
5. **Scope guard.** INSTRUMENTATION ONLY: no decision path reads any new
   counter; every existing counter is bit-identical; outputs are
   byte-identical with the trace off and the env unset. No atlas/*.rs
   changes; vendor/truck untouched. All new diag lines are no-ops with
   the trace off (the `emit_net_memo_summary` pattern).

## Cost model / falsifier

The instrumentation's own output is the deliverable: it ranks the levers
by measurement, not by argument. The decision rules (recorded in
RESULT.json notes against the live corpus numbers):
* `miss_repeat_capped / misses` high (>30%) => the eviction-policy lever
  is worth building (it would have served those consults).
* `hull_exclusion_us / wall` high (>15%) => the hull/oriented-slab lever
  is worth building.
* enclosure-width histogram concentrated near the cap (widths at the
  certification floor) => per-op cost is width-bound; the
  mean-value/enclosure levers rank.
* A/B the cap knob on a scoped census run: a large cap that eliminates
  `miss_repeat_capped` without a wall win falsifies the memo lever.

## Pass criterion

All three instruments landed + the new counters deterministic + existing
counters byte-identical + a scoped corpus read (f1/monocoque, the census
driver with LOOK_TRACE=1) whose numbers fill the RESULT's
lever-ranking notes.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_perf_instr1.rs`: (i) the miss classes
   classify correctly on constructed consult sequences (stored /
   repeat-capped / first-capped); (ii) the shadow table is
   deterministic and bounded; (iii) hull timers accumulate exactly on a
   constructed hull workload (timer > 0 iff exclusions > 0); (iv) width
   histogram buckets sum to the consultation count on a constructed
   evaluation; (v) the env knob parsed/unset behavior; (vi) with the
   trace off the new paths allocate nothing (asserted via the existing
   no-op pattern); (vii) determinism.
3. The scoped corpus read's diag lines filed to `probe_out/perf_instr1/`.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-PERF-INSTR-1
contract:    [LP-PERF-INSTR-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  []
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_perf_instr1.rs
  - probe_out/perf_instr1/
  - loop/results/LP-PERF-INSTR-1.json
read_allow:
  - loop/results/CENSUS-MATCH-2.json
  - loop/results/CENSUS-ENGINE-COVER.json
  - loop/scripts/census_row_driver.py
tests_required: [truck123d/tests/lp_perf_instr1.rs]
anchors:
  - {id: B1, min: 1, cmd: "grep -cE 'fn net_memo_record_miss' truck123d/src/bd_bridge.rs"}
  - {id: B2, min: 1, cmd: "grep -cE 'struct NetMemoCensus' truck123d/src/bd_bridge.rs"}
  - {id: B3, min: 3, cmd: "grep -cE 'projected_hull_exclusions' truck123d/src/bd_bridge.rs"}
  - {id: B4, min: 1, cmd: "grep -cE 'format_net_memo_diag' truck123d/src/bd_bridge.rs"}
  - {id: B5, min: 1, cmd: "grep -cE 'struct LocalEvalCensus' truck123d/src/bd_bridge.rs"}
  - {id: B6, min: 1, cmd: "grep -cE 'witness_projected_diag' truck123d/src/bd_bridge.rs"}
budget:      {turns: 18, ctx_tokens: 90000}
```
