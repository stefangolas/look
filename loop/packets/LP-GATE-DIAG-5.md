# WORK PACKET LP-GATE-DIAG-5 — the gate-path instrument: per-pair gate internals, totality-record dump, residual reason codes

Status: **READY** (authored 2026-09-27 at HEAD 8fa0de1c). Class: diagnosis.
DIAG-4's census proved the failing cut's pairs are consumed entirely by
`recursive_gate_partition` (gate_partitions=1/pair; solve_direction_inner
and both interior critical entries: sdi_calls=0, entries=0) and that the
gate's totality violations (141) equal the refused-pair count exactly.
The gate is the live interior path — and it has zero internal visibility.
This packet instruments it. It is the last diagnosis packet before the
CERT fix.

## What is already measured but not emitted

`RecursiveGateCensus` already collects, per pair: nodes, splits,
empty/trace/residual leaves, residual smallest width + node ceiling,
dodge rounds/candidates/budget-refusals/accepted-index, the totality
records Vec (per consumed leaf: address, consumer path, verdict), and the
fold-direction counters. `fold_gate_census` folds them into the pair
census (they reach the counters JSON in aggregate). What is missing:

1. a per-pair stderr line (the per-pair delta pattern — the aggregate JSON
   cannot say which leaf failed or why);
2. the totality records' content (141 records — small enough to dump);
3. a reason code at the R-verdict site (which certificate failed);
4. the per-pair E4 proposal/converged deltas on the same line, settling
   whether the failing cut's pairs run the E4 arm at all (the row-level
   counter 9,720 aggregates across the row's several funnel calls —
   open accounting item from DIAG-4).

## Design (pre-made)

1. **Per-pair `gate_diag` line** at the existing per-pair emission seam
   (the same LOOK_TRACE-armed delta pattern as `seed_probe_diag`):

   ```
   gate_diag nodes=<n> splits=<n> empty=<n> trace=<n> residual=<n> \
     residual_min_width_bits=<bits> node_ceiling=<n> dodge_rounds=<n> \
     dodge_candidates=<n> dodge_refusals=<n> fold_dir_attempts=<n> \
     fold_dir_certified=<n> fold_dir_exhausted=<n> e4_proposals=<n> e4_converged=<n>
   ```

   drained from `RecursiveGateCensus` deltas captured around the
   partition call, plus the pair's E4 thread-local deltas (already
   computed at the existing drain site — emit, don't recompute).
2. **Totality-record dump.** Under LOOK_TRACE, emit each totality record
   (141 total on the failing row): leaf address, consumer path, verdict.
   One `totality_rec` line per record, candidate-ordered.
3. **The discriminating residual-box probe (the packet's core).** For each
   residual box at termination, record:
   - its width (per-axis, min) and subdivision depth, and WHY subdivision
     stopped (width ceiling / node ceiling / budget);
   - a float probe of the box: does it contain a curve point (drive the
     cleared-form Newton from the box midpoint/corners — a T-closure
     failure), or is it curve-free (an E-closure failure)?
   - at the probe endpoint: ‖n₁ × n₂‖ — small values tag near-degenerate /
     non-transversal contact, the third case where neither E-strengthening
     nor monotonicity is the lever and a different certificate class is
     needed.
   Aggregated per pair as histogram/count fields on the `gate_diag` line:
   `res_probe_curve=<n> res_probe_free=<n> res_probe_degenerate=<n> \
    res_probe_noconv=<n>`, plus the width/depth/stop-reason distributions.
   This is the measurement that selects the lever: fix 1 (exclusion) if
   the residual boxes are curve-free, fix 3 (monotonicity/T-closure) if
   they hold curve points, or a non-transversality certificate class if
   ‖n₁×n₂‖ is small. The R-reason enum from the classification site is
   retained as a cross-check but the float probe is the arbiter.
4. **No behavior change.** Probes run on cloned boxes in a side channel
   (the DIAG-2 preview pattern); counters and lines only; unarmed runs
   byte-identical; nothing consumed (Theorem 19 posture).

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green; qtest green.
2. Fixtures in `tests/lp_gate_diag5.rs`: (i) a synthetic pair whose gate
   partition leaves a residual leaf emits `residual=1` with the correct
   probe classification (curve / free / degenerate); (ii) the
   totality-record dump renders one line per consumed leaf; (iii) a
   curve-free residual box classifies `res_probe_free` and a
   curve-bearing one `res_probe_curve`; (iv) unarmed byte-identity.
3. The artifact `loop/results/LP-GATE-DIAG-5.json` states which reason
   class dominates — the booked post-landing census decides on the corpus.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.

```yaml
id:          LP-GATE-DIAG-5
contract:    [LP-GATE-DIAG-5]
class:       diagnosis
crates:      [truck123d]
needs:       []
depends_on:  [LP-SEED-DIAG-4]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_gate_diag5.rs
  - probe_out/
  - loop/results/LP-GATE-DIAG-5.json
read_allow:
  - loop/results/LP-SEED-DIAG-4-CENSUS.json
  - docs/SEED_BOTTLENECK_THEORY.md
tests_required: [truck123d/tests/lp_gate_diag5.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn recursive_gate_partition' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn recursive_certified_gate' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn fold_gate_census' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 5, cmd: "grep -cE 'GateVerdict::Residual' truck123d/src/atlas/characteristic.rs"}
  - {id: A5, min: 4, cmd: "grep -cE 'gate_totality_records' truck123d/src/atlas/characteristic.rs"}
  - {id: A6, min: 1, cmd: "grep -cE 'fn boundary_seeds_inner' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 20, ctx_tokens: 90000}
```
