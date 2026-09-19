# Diagnostics ladder — where did the wall time go?

Evergreen reference for runtime diagnosis of door/census runs. As correctness
is solved and runtime becomes the binding constraint, every runtime claim
must be measurable with one of the rungs below. Rungs are ordered by cost and
answer progressively finer questions; use the cheapest rung that answers the
question.

Owner directive 2026-09-14 (door.py): 120 s is the acceptable performance
ceiling for one corpus row; anything above it is a **CEILING verdict booking
a faster solver**, and the timeout must leave a stack dump behind. The
census harness caps are set per packet, but the doctrine is: a ceiling hit
is a booking, never a retry.

## Rung 0 — `LOOK_DOOR_STACKDUMP` (one-shot Python-level stack at ceiling)

- Arming: `LOOK_DOOR_STACKDUMP=<path>` plus `LOOK_DOOR_TIMEOUT=<s>` on the
  door process (corpus/ttc/door.py arms `faulthandler.dump_traceback_later`
  with `exit=True`).
- Answers: which Python-level stage was live when the run died at the cap;
  also proves the death was a timeout, not a crash (a dead process with no
  dump died outside the door's control).
- Limits: a native pyd call appears as ONE opaque frame. It cannot see into
  `bd_bridge`/`truck` internals. For that, rung 1 or 2.
- Wired in: `loop/scripts/census_row_driver.py` arms it on every door run
  and attaches the dump tail to the run record; verdict `ceiling` (exit 6)
  means "died at the cap with no door record — read the dump".
- Historical dumps: `%TEMP%/opencode/stack_*.txt` (the corpus strays probe,
  2026-09-15).

## Rung 1 — stage wall counters in `LOOK_TRACE` (exact per-stage seconds)

- Packet: LP-DIAG-1-STAGE-COUNTERS. Adds `stage_*` begin/end trace lines
  with microsecond timestamps around each 2N census stage (SSI / seed /
  tube / projection / stitch), `elapsed_us` + certified-pair coverage on
  every `seed_diag` line, certified-vs-refused cost split fields, and a
  runtime prune-consult counter.
- Answers: how the total wall distributes across stages; whether refused
  pairs (full dovetail budget) or certified pairs dominate the seed cost;
  whether the seed stage's early-exit pruning is consulted at all.
- Reading it: the LAST `stage_*` line of a killed run names the live stage;
  begin-without-end = interrupted there. `census_row_driver.py` parses
  `[trace]` lines from stderr; `seed_refusal_diagnosis.py` /
  `parse_tokens` is the reference parser.

## Rung 2 — `LOOK_STACK_SAMPLE` (native self-walking stack sampler)

- Packet: LP-DIAG-2-STACK-SAMPLER. `LOOK_STACK_SAMPLE=<path>` (optional
  `LOOK_STACK_SAMPLE_INTERVAL_MS`, default 50) starts a GIL-free sampler
  thread in the pyd that periodically suspend-walks-resumes the compute
  thread via dbghelp (`StackWalk64` + `SymFromAddr`), writing timestamped
  `module!symbol` stacks and a leaf-frame histogram summary.
- Answers: which Rust function burns CPU inside a stage when rung 1 says
  "the seed stage" but not where within it; produces a grep-able hot-leaf
  histogram without any analysis tooling.
- Caveats: needs the PDB for symbol resolution (records `<unresolved>`
  module+RVA otherwise); interval sampling is statistical, not exact;
  dirty-stack markers (`<truncated>`, `<walk-failed>`) are honest failure
  markers, never fabricated frames.

## Rung 3 — the formal cost audit (what the code SHOULD cost)

- Packet: 2N-RUNTIME-AUDIT (survey class, no kernel writes). Produces
  `loop/surveys/2n_runtime_audit.json`: the real-path walk of the census
  chain, the prune-consultation matrix (which landed pruning the hot path
  actually reaches — `dead_on_this_path` is the key finding class), the
  cost model per stage as f(pairs, cells, directions, proposals, Krawczyk
  iterations), and ranked hot spots with the cheapest confirming probe.
- Answers: why the cost is what rung 1 measured, and what the mitigation
  classes are. Never implements one — that is a booked packet.

## The standing procedure (when a row hits its cap)

1. Read the driver RESULT: verdict `ceiling` (exit 6) + stackdump tail
   (rung 0) names the live Python stage.
2. If the stage is inside the 2N chain, read the run's `stage_*` trace
   lines (rung 1) for the per-stage distribution and the
   certified-vs-refused seed split.
3. If the intra-stage distribution is needed, re-run once with
   `LOOK_STACK_SAMPLE` armed (rung 2) — serial, one row, caps per the
   packet.
4. Reconcile against the audit's cost model (rung 3); book the mitigation
   the ranked list names. Record the verdict in the packet RESULT — a
   ceiling hit is a booking, never a retry.
