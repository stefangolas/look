# WORK PACKET LP-ORACLE-COMPOSITES-1 - the reference generator's composite-row support + the 8 failed-to-run hypercar rows re-pass

Status: **READY** (authored 2026-10-05 at HEAD 1ec705ff). Class: survey
(harness + data; no kernel changes). Evidence: LP-CORPUS-RESIDUALS-1
Part A: three composite rows (engine_prototype, mvac, vehicle) record
OCC volume **0** in their references - the oracle generation itself
does not support composite rows (a tree of operations, not a single
solid), so those rows have NO independent ground truth. Separately,
the corpus sweep's final pass recorded 8 hypercar rows as `? (0s)` -
driver spawn failures at the tail (hypercar/details, glazing, hinge,
interior, lighting, powertrain, suspension_front, suspension_rear),
not pipeline verdicts.

## Design (pre-made; the worker churns)

1. **Composite oracle support.** The reference generator
   (`corpus/ttc/record_references.py` -> `door.py --engine occ`)
   records per-row reference facts; for COMPOSITE rows (a boolean
   tree) it must evaluate the OCC oracle over the tree: per-leaf OCC
   volumes composed by the tree's recorded operations, or the whole
   tree exported to OCC and measured there - READ the generator and
   the door's row schema, then land the composite path. The per-leaf
   composition must respect the tree semantics exactly (union/
   subtract/intersect as recorded); a leaf the OCC engine cannot
   represent refuses that leaf typed and the row's oracle records the
   partial - never a silent zero.
2. **The three rows' oracles.** Regenerate engine_prototype, mvac,
   vehicle references through the composite path. The certified
   kernel's volumes for those rows exist (the sweep ran them); the
   comparison band decides per row: within band -> reference updated;
   outside band -> a GENUINE divergence finding (file it, do not
   regenerate) - the Part A precedent.
3. **The 8 hypercar rows re-pass.** Diagnose the spawn failure first
   (the driver console / exit codes: missing pyd staging? RAM? a
   manifest row schema difference?), fix the harness cause, and run
   the 8 rows through the driver (300s map ceiling). Each row's
   verdict enters the corpus map like any other.
4. **Scope guard.** Harness + data only: `corpus/ttc/`,
   `loop/scripts/corpus_sweep.py`, the reference JSONs. NO kernel
   changes, no certified-path changes. The OCC oracle is an
   INDEPENDENT engine - the kernel's answers are never tuned to it;
   a divergence is a finding, never a regression to absorb.

## Cost model

Three composite oracles + 8 re-pass rows. The falsifier: the
composite oracle's per-leaf composition reproduces the recorded solid
counts (the sweep already shows door solid_count == reference
solid_count everywhere - the structure is known), and the volume
comparison bands decide per row.

## Pass criterion

The composite path landed + the three rows' oracles recorded + the
band decisions per row (updated or filed-as-finding) + the 8 hypercar
rows' spawn cause fixed + their verdicts in the map + determinism.

## Done-when

1. The harness changes are covered by their own checks (the generator
   invoked on a constructed composite row reproduces the known
   per-leaf composition; a dry-run mode asserted).
2. The three reference JSONs updated or the divergence findings filed
   to `probe_out/oracle_composites1/`.
3. The 8 hypercar rows' SWEEP-8 files present with real verdicts (or
   their spawn-cause finding filed).
4. RESULT.json at the worktree root with the per-row outcomes. COMMIT
   BEFORE writing RESULT.json. Status exactly `"done"`. All cargo
   through the queue shim. RESULT at the WORKTREE ROOT.

```yaml
id:          LP-ORACLE-COMPOSITES-1
contract:    [LP-ORACLE-COMPOSITES-1]
class:       survey
crates:      []
needs:       []
depends_on:  [LP-CORPUS-RESIDUALS-1]
write_allow:
  - corpus/ttc/
  - loop/scripts/corpus_sweep.py
  - loop/results/SWEEP-8-hypercar__details.json
  - loop/results/SWEEP-8-hypercar__glazing.json
  - loop/results/SWEEP-8-hypercar__hinge.json
  - loop/results/SWEEP-8-hypercar__interior.json
  - loop/results/SWEEP-8-hypercar__lighting.json
  - loop/results/SWEEP-8-hypercar__powertrain.json
  - loop/results/SWEEP-8-hypercar__suspension_front.json
  - loop/results/SWEEP-8-hypercar__suspension_rear.json
  - probe_out/oracle_composites1/
  - loop/results/LP-ORACLE-COMPOSITES-1.json
read_allow:
  - probe_out/corpus_residuals1/part_a.json
  - loop/results/SWEEP-8-SUMMARY.json
tests_required: []
anchors:
  - {id: O1, min: 1, cmd: "grep -cE 'def |argparse|reference' corpus/ttc/door.py"}
budget:      {turns: 16, ctx_tokens: 80000}
```
