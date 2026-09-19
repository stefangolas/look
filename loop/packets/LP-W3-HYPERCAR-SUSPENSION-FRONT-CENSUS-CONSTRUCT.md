# WORK PACKET LP-W3-HYPERCAR-SUSPENSION-FRONT-CENSUS-CONSTRUCT — W3 row conversion: hypercar/suspension_front

Converts corpus row `hypercar/suspension_front` to CONSTRUCT through the
landed census path. MEASUREMENT packet — no kernel or vendor file is touched.
2B recipe, TWO runs, determinism bar per LP-CW1.

Measured substrate is HEAD-SENSITIVE for this row — BOTH recorded shapes are
carried so the worker records which one holds, never reconciles them by
guessing:

- WAVE-3-EXTRACTION-ARM re-probe (2026-09-17, staged release pyd, 120 s cap):
  carrier `region_boolean`, 0.15 s, refusing BEFORE the funnel stages with
  "a mixed-mode planar region composition is not a kernel-engine row" (the
  row's blocker class is NOT the extraction/transversality class the other
  five W3 rows share).
- PROFILE-1-GENERAL-PLANAR-BOOLEAN (earlier HEAD): the row burned 49.2 s
  inside the funnel and refused typed at `funnel_stage=TRANSVERSALITY
  kind=extreme_slab_contaminated`.

The 2026-09-17 census (pre-extraction-arm) measured the row's pair population
at candidate_pairs=3711, transversal=3287, refused=0, fragments=29034 — the
population is transversal-dominant. 2N2R2 (the certificate-preserving
tightening of the seed-stage boundary-face transversality test) landed after
every measurement above. This packet measures which shape holds at its HEAD:
the row either constructs, or the typed refusal names the next blocker as
adjudication input. No row is forced.

```yaml
id:          LP-W3-HYPERCAR-SUSPENSION-FRONT-CENSUS-CONSTRUCT
contract:    [LP-W3-HYPERCAR-SUSPENSION-FRONT-CENSUS-CONSTRUCT]
class:       measurement
crates:      [truck123d]
needs:       [LP-ADM-2N2R2-TRANSVERSALITY-TIGHTENING]
depends_on:  [LP-ADM-2N2R2-TRANSVERSALITY-TIGHTENING]
write_allow:
  - loop/results/LP-W3-SUSPENSION-FRONT.json
  - corpus/ttc/MANIFEST.json
read_allow:
  - loop/scripts/census_row_driver.py
  - loop/results/WAVE-3-EXTRACTION-ARM.json
  - loop/results/PROFILE-1-GENERAL-PLANAR-BOOLEAN.json
  - loop/results/LP-ADM-2N2R2-CENSUS.json
  - corpus/ttc/reference/suspension_front.json
tests_required: []
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'seed_and_project' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'build' corpus/ttc/trees/hypercar/src/lib/suspension_front.py"}
  - {id: A3, min: 1, cmd: "grep -cE 'hypercar/suspension_front' corpus/ttc/MANIFEST.json"}
budget:      {turns: 14, ctx_tokens: 60000}
```

## Judgements

1.  **Harness**: the committed driver - `python loop/scripts/census_row_driver.py --row hypercar/suspension_front
    --out loop/results/LP-W3-SUSPENSION-FRONT.json --id LP-W3-SUSPENSION-FRONT` runs the 2B recipe itself (release build via the
    cargoq shim on PATH, staged pyd sha256 + HEAD recorded, TWO serial door
    runs, LOOK_TRACE=1, LOOK_DOOR_TIMEOUT=600, ONE fresh python per run) and
    hard-fails the two-run determinism bar in code (counters bit-identical
    excluding wall-clock keys). The row's door invocation is the MANIFEST row
    verbatim: module `lib.suspension_front`, entry `build`, args `[]`. The driver
    REPORTS; the worker ADJUDICATES: counters vs the acceptance rules below,
    facts vs reference under the reference's recorded tolerances, the
    MANIFEST flip with evidence, RESULT. The driver exits nonzero on a typed
    refusal and prints the full payload - never retry a refusal.
2.  **Construct acceptance**: the door run's stdout record has ok=true, the
    recorded facts (solid count, volume, bbox) reproduce
    `corpus/ttc/reference/suspension_front.json` within its recorded
    invariants, and NO typed refusal is present.
3.  **Census profile acceptance**: the LOOK_TRACE counter set is recorded
    from BOTH runs and must be identical across runs. seeds/trace/fragment/
    stitch counters non-zero as applicable to this row's regime; a row that
    reaches the census path with all-zero certified counters is the
    `seed_still_zero` stop below.
4.  **MANIFEST flip**: corpus/ttc/MANIFEST.json's `hypercar/suspension_front`
    row stage flips "skipped" -> "construct" ONLY with the full evidence
    attached in the results file. The flip edits exactly one row; a MANIFEST
    whose other rows changed vs base is a hard STOP (shared-file discipline).
5.  **Typed refusal => STOP and record the full payload** (stage, code,
    carrier, envelope) - adjudication input, never a silent retry loop. Both
    measured refusal shapes above are valid recorded outcomes; in particular
    a repeat of the mixed-mode planar region refusal names a door/admission-
    side gap, NOT kernel work - record it and stop, do not force the row.
6.  **No kernel/vendor edits**: if the row refuses for a reason that needs
    kernel work, STOP and record - the refusal is the deliverable, the fix
    is a separate booked packet.
7.  **H-1 policy**: loop-side script, stdlib only.

## Done-when

1. `loop/results/LP-W3-SUSPENSION-FRONT.json` committed (the driver's own output; the driver itself is committed harness - run it, never edit it).
2. `loop/results/LP-W3-SUSPENSION-FRONT.json` records: wall time per run, the
   full counter set x2 (identical), the ok/facts verdict vs reference facts,
   the refusal accounting, WHICH measured shape held (mixed-mode region vs
   funnel-stage), and the MANIFEST flip evidence.
3. MANIFEST row `hypercar/suspension_front` stage = "construct" with all
   other rows untouched (verified by diff).
4. RESULT.json at the worktree root AFTER the commit (COMMIT BEFORE RESULT).

## Stop conditions

- `seed_still_zero`: the row reaches the census path but seeds/trace/stitch
  certified counters are all zero - STOP, record the counters; re-opens the
  transversality adjudication with per-row evidence.
- `typed_refusal`: any typed refusal from the door - STOP, record the full
  payload (stage, code, carrier) - never retry-loop a refusal.
- `facts_mismatch`: the run's facts contradict the recorded reference facts
  beyond their invariants - STOP (construction correctness outranks the
  wave schedule).
- `manifest_drift`: the MANIFEST diff is not exactly the one-row flip - STOP.
- `scope_guard`: this is a measurement packet - any kernel/vendor edit is a
  STOP.
