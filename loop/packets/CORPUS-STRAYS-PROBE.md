# WORK PACKET CORPUS-STRAYS-PROBE — diagnose the floor wall and the brakes admission gap

Per the booked CORPUS-STRAYS row (census 2026-09-17): two anomalies
outside the wave structure.

- **f1/floor**: refuses with EMPTY phase at HEAD 51aebfa1, but the row
  verified CONSTRUCT after LOFT-1 landed (overnight adjudication).
  Hypothesis: the 120 s door ceiling killed the run (a WALL problem,
  not a correctness regression). Probe: re-run with an extended
  diagnostic ceiling (600 s) and record whether it constructs, and the
  per-stage walls. The production verdict at 120 s is quoted
  separately.
- **hypercar/brakes**: refuses `E_NOT_A_KERNEL_ROW` with ZERO candidate
  pairs — the row never reaches the kernel engine at all. Probe: run
  the row with LOOK_TRACE and record which classifier arm emits the
  code and what the row's construction rows look like (an
  admission-table gap vs a data-row attribute gap). The fix shape is
  expected to be trivial (an admission-table row); this probe pins it.

MEASUREMENT ONLY: no kernel code changes.

Scope guard: one driver script + one results file; no source edits.

```yaml
id:          CORPUS-STRAYS-PROBE
contract:    [CORPUS-STRAYS-PROBE]
class:       measurement
crates:      [truck123d]
depends_on:  []
write_allow:
  - loop/scripts/corpus_strays_probe.py
  - loop/results/CORPUS-STRAYS-PROBE.json
read_allow:
  - loop/results/TANGENCY-PREMISE-CENSUS.json
  - loop/results/LP-ADM-2I-CORPUS-CENSUS.json
tests_required: []
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'E_NOT_A_KERNEL_ROW' loop/results/TANGENCY-PREMISE-CENSUS.json"}
  - {id: A2, min: 1, cmd: "grep -cE 'f1/floor' loop/results/TANGENCY-PREMISE-CENSUS.json"}
budget:      {turns: 30, ctx_tokens: 100000}
```

## Pre-made judgements

1. **The floor probe distinguishes WALL from REGRESSION**: the extended
   run records whether the row constructs (ok=true) and the wall; if it
   still refuses, the full trace records the stage and code — that is
   a regression finding and is escalated, never explained away.
2. **The brakes probe records the emitting arm and the row's data
   shape** (the construction rows the facade classifier saw). The fix
   is expected to be an admission-table or classifier entry — OUT OF
   SCOPE here; the probe only pins it. A one-line fix discovered
   trivially is still a separate packet (kernel code changes go
   through the loop).
3. **Serial door runs, fresh python per row, staged release pyd** (the
   2B recipe). No oracle or funnel modification; a probe edit that
   changes any refusal is a fault.

## Done-when

1. The driver script is committed at
   `loop/scripts/corpus_strays_probe.py` and runs both probes.
2. `loop/results/CORPUS-STRAYS-PROBE.json` records: floor's
   construct/wall/refusal outcome with per-stage walls; brakes' emitting
   arm, code path, and row-data shape.
3. `RESULT.json` at the worktree root states the two diagnoses and the
   next packet for each. **COMMIT BEFORE RESULT.**

## House rules

cargoq shim; door runs serial, never concurrent; no `vendor/truck/**`
or `corpus/ttc/**` edits; PYTHONIOENCODING=utf-8 for any cargo output
piping.
