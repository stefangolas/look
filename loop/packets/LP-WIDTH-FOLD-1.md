# WORK PACKET LP-WIDTH-FOLD-1 - fold the enclosure-width census through the per-worker delta mechanism (the audit fix: the width instrument records on rayon workers but emits on the coordinator, so every corpus read shows 0)

Status: **READY** (authored 2026-10-04 at HEAD 0db6577f). Class: design
(the audit fix for the LP-PERF-INSTR-1 width-instrument placement; the
perf chain's lever-ranking read depends on it). Evidence: census 7 both
rows render `local_eval_width_samples=0` (18 lines monocoque, 98 engine
cover) while the SAME packet's hull timers - folded through
`phase0_accumulate`/`phase0_delta` - render non-zero (4145us/45880us).
The session-68 audit established the mechanism: (a) the width recording
sites (`record_local_eval_range`/`record_local_eval_ivs`, inside
`restricted_patch_range`/`restricted_patch_derivative_*`) fire only
through the CharacteristicPair enclosures, which run inside the
per-pair rayon worker bodies (bd_bridge.rs:8912's PAIR_TRACE contract;
`certify_direction_root` calls `pair.residual_interval`/`pair.jacobian`
unconditionally at characteristic.rs:8570/8576); (b) the width census is
a bare thread-local with reset+emit on the COORDINATOR thread - no
per-worker fold; (c) the memo census shows non-zero only because its
consults belong to the serial coordinator-side integration scheduler
(`install_net_memo` at bd_bridge.rs:22595 inside
`integrate_patches_global`). The probes WORK (lp_perf_instr1's fixtures
fire them on the test thread); the run-level read is what is broken.

## Design (pre-made; the worker churns)

1. **Mirror the landed phase0 delta-fold exactly.** The hull timers'
   mechanism (each rayon worker keeps running totals; a per-pair delta
   isolates the pair's share; the fold accumulates deltas - see the
   comments at bd_bridge.rs ~20518 and the `Phase0Census`
   accumulate/delta impl) is the landed pattern for exactly this
   problem. Give `LocalEvalWidthCensus` the same treatment: a
   snapshot/delta pair (buckets, samples, sum additive; min/max via the
   same running-extreme-since-snapshot pattern the phase0 fields use -
   READ the landed phase0 min/max handling and mirror it; do not invent
   a new fold algebra), captured at the same per-pair body point where
   the phase0 delta is captured, accumulated into a run-level folded
   census.
2. **Emit the folded census.** `emit_local_eval_width_summary` renders
   the FOLDED run-level census (coordinator-visible), not the bare
   calling-thread thread-local. Same line format, same LOOK_TRACE
   gating, same reset path (`reset_cache_counters` resets both the
   thread-locals and the folded accumulator). The raw thread-local
   stays for direct callers (fixtures).
3. **Scope guard.** INSTRUMENTATION ONLY: no decision path reads the
   census; no existing counter changes value; the hull timers' existing
   fold is UNTOUCHED (this packet adds fields/mechanisms beside it, it
   does not modify the landed phase0 algebra - if a shared helper needs
   generalizing, do it additively). vendor/truck untouched. Byte-identity
   with LOOK_TRACE unset.

## Cost model / falsifier

The fold's cost is one census copy + accumulate per pair body
(~4,000-9,000 pairs): microseconds against a 126-212s wall. Falsifier:
after landing, a scoped census-driver run of f1/monocoque with
LOOK_TRACE=1 renders `local_eval_width_samples` > 0 (the certification
ran ~165 leaf traces x Krawczyk iterations x several evals each - the
expectation is thousands to millions of samples; if the folded census
still reads 0 on a row whose certification demonstrably ran, the
thread-topology audit is WRONG and this must escalate as a finding, not
be papered over with a synthetic fixture).

## Pass criterion

The fold landed + fixtures green + the scoped corpus read shows
non-zero width samples with a plausible magnitude + determinism (the
folded histogram is bit-identical across two driver runs, the
already-enforced bar) + existing counters byte-identical.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_width_fold1.rs`: (i) direct recording through
   the production evaluator (`restricted_patch_range` on a unit-weight
   patch) records widths and the raw census reads them; (ii) the
   snapshot/delta/fold algebra: two sequential recording bursts on one
   thread with an intermediate snapshot accumulate exactly once each
   (the reused-worker double-count guard); (iii) min/max fold across
   two workers' deltas matches the true extremes; (iv) the folded
   census renders via the emit; (v) determinism; (vi) trace-off no-op.
3. The scoped corpus read's width line (the non-zero discriminator)
   filed to `probe_out/width_fold1/`.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-WIDTH-FOLD-1
contract:    [LP-WIDTH-FOLD-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-MIRROR-HYG-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_width_fold1.rs
  - probe_out/width_fold1/
  - loop/results/LP-WIDTH-FOLD-1.json
read_allow:
  - loop/results/CENSUS-7-MONOCOQUE.json
  - loop/results/CENSUS-7-ENGINE-COVER.json
  - loop/results/LP-PERF-INSTR-1.json
  - loop/scripts/census_row_driver.py
tests_required: [truck123d/tests/lp_width_fold1.rs]
anchors:
  - {id: W1, min: 1, cmd: "grep -cE 'fn phase0_accumulate' truck123d/src/bd_bridge.rs"}
  - {id: W2, min: 1, cmd: "grep -cE 'fn phase0_delta' truck123d/src/bd_bridge.rs"}
  - {id: W3, min: 3, cmd: "grep -cE 'record_local_eval_range' truck123d/src/bd_bridge.rs"}
  - {id: W4, min: 1, cmd: "grep -cE 'struct LocalEvalWidthCensus' truck123d/src/bd_bridge.rs"}
  - {id: W5, min: 1, cmd: "grep -cE 'fn emit_local_eval_width_summary' truck123d/src/bd_bridge.rs"}
budget:      {turns: 16, ctx_tokens: 80000}
```
