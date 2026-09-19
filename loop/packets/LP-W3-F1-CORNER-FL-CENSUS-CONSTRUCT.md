# WORK PACKET LP-W3-F1-CORNER-FL-CENSUS-CONSTRUCT — W3 row conversion: f1/corner_fl

Converts corpus row `f1/corner_fl` to CONSTRUCT through the landed census path.
MEASUREMENT packet — no kernel or vendor file is touched. 2B recipe, TWO runs,
determinism bar per LP-CW1.

Measured substrate (WAVE-3-EXTRACTION-ARM corpus re-probe, 2026-09-17, staged
release pyd, LOOK_TRACE, serial — taken PRE-2N2R2): carrier `lathe*cylinder`
(the extraction arm's placed-Lathe canonical-product extraction cell), verb
`cut`, 0.19 s, refusing at `funnel_stage=TRANSVERSALITY
kind=extreme_slab_contaminated`. 2N2R2 (the certificate-preserving tightening
of the seed-stage boundary-face transversality test) landed AFTER that probe
and moved the same refusal class on f1/monocoque (seeds_certified 0 -> 26).
This packet measures whether the tightened test moves THIS row's blocker: the
row either constructs, or the typed refusal names the next blocker as
adjudication input. No row is forced.

```yaml
id:          LP-W3-F1-CORNER-FL-CENSUS-CONSTRUCT
contract:    [LP-W3-F1-CORNER-FL-CENSUS-CONSTRUCT]
class:       measurement
crates:      [truck123d]
needs:       [LP-ADM-2N2R2-TRANSVERSALITY-TIGHTENING]
depends_on:  [LP-ADM-2N2R2-TRANSVERSALITY-TIGHTENING]
write_allow:
  - loop/results/LP-W3-CORNER-FL.json
  - corpus/ttc/MANIFEST.json
read_allow:
  - loop/scripts/census_row_driver.py
  - loop/results/WAVE-3-EXTRACTION-ARM.json
  - loop/results/LP-ADM-2N2R2-CENSUS.json
  - corpus/ttc/reference/corner_fl.json
tests_required: []
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'seed_and_project' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'build_corner' corpus/ttc/trees/f1/src/lib/wheels.py"}
  - {id: A3, min: 1, cmd: "grep -cE 'f1/corner_fl' corpus/ttc/MANIFEST.json"}
budget:      {turns: 14, ctx_tokens: 60000}
```

## Judgements

1.  **Harness**: the committed driver - `python loop/scripts/census_row_driver.py --row f1/corner_fl
    --out loop/results/LP-W3-CORNER-FL.json --id LP-W3-CORNER-FL` runs the 2B recipe itself (release build via the
    cargoq shim on PATH, staged pyd sha256 + HEAD recorded, TWO serial door
    runs, LOOK_TRACE=1, LOOK_DOOR_TIMEOUT=600, ONE fresh python per run) and
    hard-fails the two-run determinism bar in code (counters bit-identical
    excluding wall-clock keys). The row's door invocation is the MANIFEST row
    verbatim: module `lib.wheels`, entry `build_corner`, args `["fl"]`. The driver
    REPORTS; the worker ADJUDICATES: counters vs the acceptance rules below,
    facts vs reference under the reference's recorded tolerances, the
    MANIFEST flip with evidence, RESULT. The driver exits nonzero on a typed
    refusal and prints the full payload - never retry a refusal.
2.  **Construct acceptance**: the door run's stdout record has ok=true, the
    recorded facts (solid count, volume, bbox) reproduce
    `corpus/ttc/reference/corner_fl.json` within its recorded invariants,
    and NO typed refusal is present.
3.  **Census profile acceptance**: the LOOK_TRACE counter set is recorded
    from BOTH runs and must be identical across runs. seeds/trace/fragment/
    stitch counters non-zero as applicable to this row's regime; a row that
    reaches the census path with all-zero certified counters is the
    `seed_still_zero` stop below.
4.  **MANIFEST flip**: corpus/ttc/MANIFEST.json's `f1/corner_fl` row stage
    flips "skipped" -> "construct" ONLY with the full evidence attached in
    the results file. The flip edits exactly one row; a MANIFEST whose other
    rows changed vs base is a hard STOP (shared-file discipline).
5.  **Typed refusal => STOP and record the full payload** (stage, code,
    carrier, envelope) - adjudication input, never a silent retry loop. The
    measured pre-2N2R2 shape (`TRANSVERSALITY` / `extreme_slab_contaminated`)
    is the expected residual class; an honest repeat of it at this HEAD is a
    valid recorded outcome, not a failure to retry around.
6.  **No kernel/vendor edits**: if the row refuses for a reason that needs
    kernel work, STOP and record - the refusal is the deliverable, the fix
    is a separate booked packet.
7.  **H-1 policy**: loop-side script, stdlib only.

## Done-when

1. `loop/results/LP-W3-CORNER-FL.json` committed (the driver's own output; the driver itself is committed harness - run it, never edit it).
2. `loop/results/LP-W3-CORNER-FL.json` records: wall time per run, the full
   counter set x2 (identical), the ok/facts verdict vs reference facts, the
   refusal accounting, and the MANIFEST flip evidence.
3. MANIFEST row `f1/corner_fl` stage = "construct" with all other rows
   untouched (verified by diff).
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
