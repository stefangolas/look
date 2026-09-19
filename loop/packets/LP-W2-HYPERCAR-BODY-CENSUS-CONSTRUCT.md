# WORK PACKET LP-W2-HYPERCAR-BODY-CENSUS-CONSTRUCT — W2 row conversion: hypercar/body

Converts corpus row `hypercar/body` to CONSTRUCT through the landed census path.
MEASUREMENT packet — no kernel or vendor file touched. 2B recipe, TWO runs,
determinism bar per LP-CW1. 946 pairs, tangency-heavy.

```yaml
id:          LP-W2-HYPERCAR-BODY-CENSUS-CONSTRUCT
contract:    [LP-W2-HYPERCAR-BODY-CENSUS-CONSTRUCT]
class:       measurement
crates:      [truck123d]
needs:       [LP-M2-TANGENCY-ARM]
depends_on:  [LP-M2-TANGENCY-ARM]
write_allow:
  - loop/results/LP-W2-HYPERCAR-BODY.json
  - corpus/ttc/MANIFEST.json
read_allow:
  - loop/scripts/census_row_driver.py
  - loop/results/LP-ADM-2N2R2-CENSUS.json
tests_required: []
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'seed_and_project' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'build' corpus/ttc/trees/hypercar/src/lib/body.py"}
budget:      {turns: 14, ctx_tokens: 60000}
```

## Judgements

1. Harness: the committed driver - `python loop/scripts/census_row_driver.py --row hypercar/body
   --out loop/results/LP-W2-HYPERCAR-BODY.json --id LP-W2-HYPERCAR-BODY` runs the 2B recipe itself (release build via the
   cargoq shim, staged pyd hash + HEAD recorded, TWO serial door runs,
   LOOK_TRACE=1, 600 s cap, ONE fresh python per run) and hard-fails the
   two-run determinism bar in code. The driver REPORTS; the worker
   ADJUDICATES: counters/facts vs the rules below, the MANIFEST flip with
   evidence, RESULT. The driver exits nonzero on a typed refusal and prints
   the full payload - never retry a refusal.
2. Construct acceptance: ok=true, facts vs the row's reference facts within
   invariants, zero unexplained typed refusals. Census counters recorded and
   seed/trace/fragment/stitch non-zero as applicable to this row's regime.
3. MANIFEST flip of `hypercar/body` only; any other row change = hard STOP.
4. Typed refusal => STOP and record the full payload. Kernel work needed =>
   STOP (refusal is the deliverable; the fix is its own packet).
5. H-1 policy: loop-side script, stdlib only.

## Done-when

1. `loop/results/LP-W2-HYPERCAR-BODY.json` committed (the driver's own output; the driver itself is committed harness - run it, never edit it).
2. MANIFEST row `hypercar/body` stage flipped with evidence; diff is exactly one row.
3. RESULT.json at the worktree root AFTER the commit.

## Stop conditions

- `typed_refusal`: STOP with the full payload (stage, code, carrier).
- `facts_mismatch`: STOP - construction correctness outranks the schedule.
- `manifest_drift`: the diff is not exactly the one-row flip - STOP.
- `scope_guard`: any kernel/vendor edit - STOP.
