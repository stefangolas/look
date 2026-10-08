# WORK PACKET LP-SCHED-TIMERS-1 - real timers for the serial stages + the terminal width histogram (the ceilings' attribution instrument; small, additive)

Status: **READY** (authored 2026-10-08 at HEAD 34570828). Class:
instrumentation-only, zero behavior change. Evidence: this session's
timing read found `stage_membership_begin/end` and `stage_emit` are
WHOLE-RUN WRAPPERS (begin_us=0 -> end_us=run-end) - the timers cannot
see the stages they name (trap-12 class); the serial scheduler is
69% (mono) / 97% (EC) of wall with NO internal breakdown; and the
ceiling rows' attribution needs a phase-level wall breakdown in the
stderr tail of KILLED runs (the ceiling kill preserves stderr - the
instrument must stream, not summarize at exit).

## The instruments (pre-made; the worker churns)

1. **Real stage timers** around, in `certify_boolean_volume_impl` /
   `integrate_patches_global` (bd_bridge.rs):
   - `stage_cover` (the cover/candidate build),
   - `stage_queue` (the serial best-first loop: pops, consults,
     splits, freezes) - split `stage_queue_consult`
     (is_clear/region-cache/candidate consultation time) from the
     rest if cheap (one Instant around the consult call),
   - `stage_membership` and `stage_emit` REPLACED with real
     begin/end around their actual work (the existing whole-run
     wrapper lines keep their names for compatibility but gain
     correct begin/end; consumers grepped and pinned - the worker's
     one named judgement if a consumer depends on the old semantics,
     recorded in RESULT notes),
   - `stage_pairs` (the parallel pair census: begin at first pair
     start, end at last stitch end - derivable from existing lines;
     emit an aggregate line),
   emitted on the LOOK_TRACE stream at EVERY exit path (success,
     typed refusal, scheduler exhaustion) - the ceiling kill then
     leaves a usable tail.
2. **The frozen-width histogram.** At exhaustion/refusal, a log2
     histogram of frozen-cell bracket widths (the landed
     LOCAL_EVAL_WIDTH_FOLD delta pattern), run-level, + the top-K
     tasks by frozen-width SUM (BUDGET-READ's task vectors already
     compute it - render it). This measures the gauge-36 share vs
     eligible tasks' residual directly.
3. **Per-phase wall summary line**: one `phase_wall_diag` line per
     run: pairs=...s scheduler=...s membership=...s emit=...s
     cover=...s (from the timers; deterministic to the second
     decimal is NOT required - wall-clock keys are excluded from the
     determinism bar per the census driver's stable_counters).

## Scope guards

- Zero behavior change: timers wrap, never gate; histogram observes,
  never decides. Disarmed AND armed runs are verdict-identical to
  HEAD (only new trace lines + counters appear). The census driver's
  determinism bar ignores wall keys - verify stable_counters skips
  every new key (or add them to its exclusion list, harness file,
  recorded).
- `vendor/truck` untouched. All cargo through the queue.

## Fixtures

`truck123d/tests/lp_sched_timers1.rs`: (i) a constructed run emits
one phase_wall_diag with all phases present and ordered;
(ii) `stage_membership`/`stage_emit` end-begin now measures only
their stage (a constructible delay between them moves the right
timer); (iii) the histogram counts a constructible frozen population;
(iv) verdict-identity: the packet's fixtures' outcomes equal the
pre-packet outcomes (byte-identity on the volume path); (v) the
ceiling-tail property: a refused run still emits phase_wall_diag
(the trap-13 property, pinned).

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets`
   green; clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums`.
2. `cargo test -p truck123d --locked --test lp_sched_timers1` green
   AND `--test lp_flux_soundness1 --test lp_bridge1 --test
   lp_bridge2` green.
3. All cargo through the queue. RESULT.json at the WORKTREE ROOT,
   status `"done"`, notes naming: every timer's wrap site, the
   stable_counters exclusion additions, any consumer of the old
   wrapper-semantics lines.

```yaml
id:          LP-SCHED-TIMERS-1
contract:    [LP-SCHED-TIMERS-1]
class:       instrumentation
crates:      [truck123d]
needs:       []
depends_on:  [LP-FLUX-SOUNDNESS-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_sched_timers1.rs
  - loop/scripts/census_row_driver.py
  - probe_out/sched_timers1/
  - loop/results/LP-SCHED-TIMERS-1.json
read_allow:
  - loop/results/LP-FLUX-SOUNDNESS-1.json
  - loop/results/ATTRIB-36-SEED-UNRESOLVED.json
tests_required: [truck123d/tests/lp_sched_timers1.rs]
anchors:
  - {id: T1, min: 1, cmd: "grep -cE 'fn integrate_patches_global' truck123d/src/bd_bridge.rs"}
  - {id: T2, min: 1, cmd: "grep -cE 'stage_membership_begin' truck123d/src/bd_bridge.rs"}
  - {id: T3, min: 1, cmd: "grep -cE 'stable_counters' loop/scripts/census_row_driver.py"}
budget:      {turns: 12, ctx_tokens: 60000}
```
