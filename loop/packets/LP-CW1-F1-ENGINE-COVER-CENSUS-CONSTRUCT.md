# WORK PACKET LP-CW1-F1-ENGINE-COVER-CENSUS-CONSTRUCT — Wave 1 row conversion: f1/engine_cover constructs through the 2N census path

Converts corpus row `f1/engine_cover` to CONSTRUCT: staged-census door run through the
LANDED 2N chain (seeds -> tangent-tube -> projection -> stitch), reference-fact
validation, typed-refusal accounting, and the MANIFEST stage flip. This is a
MEASUREMENT packet: no kernel or vendor file is touched. The 2B recipe (as run
for the MONOCOQUE-CENSUS-PROBE and LP-ADM-2P-SEED-DIAGNOSIS) is the harness.

expected candidate-pair scale per the 2026-09-17 census (monocoque measured 233). The acceptance envelope is the MEASURED monocoque profile from
LP-ADM-2N2R2's in-packet census, scaled by this row's pair count - not an
invented constant.

```yaml
id:          LP-CW1-F1-ENGINE-COVER-CENSUS-CONSTRUCT
contract:    [LP-CW1-F1-ENGINE-COVER-CENSUS-CONSTRUCT]
class:       measurement
crates:      [truck123d]
needs:       [LP-ADM-2N2R2-TRANSVERSALITY-TIGHTENING]
depends_on:  [LP-ADM-2N2R2-TRANSVERSALITY-TIGHTENING]
write_allow:
  - loop/results/LP-CW1-F1-ENGINE-COVER.json
  - corpus/ttc/MANIFEST.json
read_allow:
  - loop/scripts/census_row_driver.py
  - loop/results/LP-ADM-2N2R2-CENSUS.json
  - loop/results/MONOCOQUE-CENSUS-PROBE.json
  - corpus/ttc/reference/engine_cover.json
tests_required: []
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'seed_and_project' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'build_engine_cover' corpus/ttc/trees/f1/src/lib/engine_cover.py"}
  - {id: A3, min: 1, cmd: "grep -cE 'f1/engine_cover' corpus/ttc/MANIFEST.json"}
budget:      {turns: 14, ctx_tokens: 60000}
```

## Judgements

1. **Harness**: the committed driver - `python loop/scripts/census_row_driver.py --row f1/engine_cover
   --out loop/results/LP-CW1-F1-ENGINE-COVER.json --id LP-CW1-F1-ENGINE-COVER` runs the 2B recipe itself (release build via the
   cargoq shim on PATH, cdylib staged as truck123d.pyd with sha256 + HEAD
   recorded, serial door runs from corpus/ttc, LOOK_TRACE=1,
   LOOK_DOOR_TIMEOUT=600, ONE fresh python per run, TWO runs) and hard-fails
   the two-run determinism bar in code (counters bit-identical excluding
   wall-clock keys). The driver REPORTS; the worker ADJUDICATES: counters vs
   the acceptance rules below, facts vs reference under the reference's
   recorded tolerances, the MANIFEST flip with evidence, RESULT. The driver
   exits nonzero on a typed refusal and prints the full payload - never
   retry a refusal. The driver itself is committed harness: run it, never
   edit it.
2. **Construct acceptance**: the door run's stdout record has ok=true, the
   recorded facts (solid count, volume, bbox) reproduce the row's reference
   facts within their recorded invariants, and NO typed refusal is present.
   A typed refusal that names a stage => STOP and record (that is
   adjudication input, never a silent retry loop).
3. **Census profile acceptance**: the LOOK_TRACE counter set (candidate_pairs,
   transversal, seeds_certified, fragments, stitched_components) is recorded
   from BOTH runs and must be identical across runs (the 2P determinism
   bar). seeds_certified > 0 and stitched_components > 0 are REQUIRED -
   a zero on either is the seed_still_zero stop.
4. **MANIFEST flip**: corpus/ttc/MANIFEST.json's `f1/engine_cover` row stage flips
   "skipped" -> "construct" ONLY with the full evidence attached in the
   results file. The flip edits exactly one row; a MANIFEST whose other
   rows changed vs base is a hard STOP (shared-file discipline).
5. **No kernel/vendor edits**: if the row refuses for a reason that needs
   kernel work, STOP and record - the refusal is the deliverable, the fix
   is a separate booked packet.
6. **H-1 policy**: loop-side script, stdlib only.

## Done-when

1. `loop/results/LP-CW1-F1-ENGINE-COVER.json` committed (the driver's own output; the driver itself is committed harness - run it, never edit it).
2. `loop/results/LP-CW1-F1-ENGINE-COVER.json` records: wall time per run, the full
   counter set x2, the ok/facts verdict vs reference facts, the refusal
   accounting (expected: zero), and the MANIFEST flip evidence.
3. MANIFEST row `f1/engine_cover` stage = "construct" with all other rows untouched
   (verified by diff).
4. RESULT.json at the worktree root AFTER the commit (COMMIT BEFORE RESULT).

## Stop conditions

- `seed_still_zero`: seeds_certified == 0 or stitched_components == 0 on
  this row after the 2N2R2-tightened path - STOP, record the counters;
  this re-opens the seed adjudication with per-row evidence.
- `typed_refusal`: any typed refusal from the door - STOP, record the full
  payload (stage, code, carrier) - never retry-loop a refusal.
- `facts_mismatch`: the run's facts contradict the recorded reference facts
  beyond their invariants - STOP (construction correctness outranks the
  wave schedule).
- `manifest_drift`: the MANIFEST diff is not exactly the one-row flip - STOP.
- `scope_guard`: this is a measurement packet - any kernel/vendor edit is a
  STOP.
