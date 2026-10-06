# WORK PACKET LP-CORPUS-RESIDUALS-1 - the folded corpus-residual packet: Part A the facts_mismatch cluster (10 rows), Part B the three envelope refusals, Part C monocoque's residual-36+10+2

Status: **READY** (authored 2026-10-05 at HEAD 8766bdae). Class: survey
with scoped fixes (three independent parts, PER-PART adjudication - the
LP-PAR-ENV-1 fold precedent; each part passes/fails independently and
the RESULT records each part's outcome). All three parts are
attribution-first with scoped fixes; the data is already on disk
(census-8 stderr, the sweep files); no new machinery.

## Part A - the facts_mismatch cluster (10 falcon_heavy rows)

The sweep (SWEEP-8-*.json) shows 10 rows refusing `facts_mismatch`
while `solid_count` matches everywhere (door == reference, ok=True).
1. **Diagnose**: for each of the 10 rows, name the diverging fact
   key(s) and the numeric delta (the door's value vs the recorded
   reference). The sweep files + the door's facts payload carry the
   values; a table goes in RESULT notes.
2. **The pre-made decision**: if the diverging facts are volume-like
   values whose delta exceeds the recorded tolerance AND the door's
   value is certified-deterministic across runs, the recorded
   references are STALE (generated at a pre-landing HEAD) -
   regenerate them through the driver's reference path, and record
   per-row old -> new in the RESULT. If any row's delta looks like a
   real divergence (a value the certified pipeline should not have
   moved), STOP on that row and file it as a finding - never
   regenerate over a genuine discrepancy.
3. **Scope**: reference/data files + the driver's reference path only;
   no kernel changes.

## Part B - the three E_UNSUPPORTED_ENVELOPE rows (details, + 2 more in the sweep)

1. **Attribute**: the envelope_diag on each row's refusal names the
   case + site (the refusal-path telemetry is landed). File the three
   attributions.
2. **Fix ONLY the known-missing-cell classes**: if the refusal is one
   of the matrix's known-open cells (rational-weight operands,
   degenerate-input classes) AND the fix is small and exact, land it
   scoped; otherwise STOP that part with the attribution + the design
   estimate - the facade-walk pattern, one instrumented run per gate.
3. **Scope**: bd_bridge.rs small fixes only; the certification chain
   frozen; already-admitted stacks bit-identical.

## Part C - monocoque's residual-36 seed refusals + 10 straddle exits + 2 projection refusals

The census-8 stderr already carries per-pair diag lines
(`seed_diag`, `exit_seal_diag`, the pair ledger) for all 48 events.
1. **Read from the existing capture** (probe_out + the census JSON):
   cluster the 36 seed refusals by their diag reason; the 10
   `straddle_after_budget` exits by direction and width; the 2
   projection refusals by site.
2. **Fix the named-site classes** that are small and exact (the
   TRACE-EXIT-2/3 precedent: mis-named rejections); anything structural
   (e.g. straddle budgets wanting the curve-flux wave) files as
   escalation with counts - the wave absorbs them by design.
3. **Scope**: atlas/tangent_tube.rs + characteristic.rs small fixes
   only; the certification chain frozen.

## Cost model

One dispatch, three parts, all reading data that exists. Falsifier per
part: A - the regenerated references pass the rows' facts comparison;
B - the envelope histogram shifts per the landed fixes (or the brief
names the design project); C - the monocoque residual counts move per
the landed fixes (or the escalations carry the counts).

## Pass criterion

Per part: the attribution complete + the scoped fix landed OR the
escalation filed with counts. A part that stops honestly does not
block the other parts' adjudication.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_corpus_residuals1.rs`:
   (i) Part A's reference regeneration is idempotent (a second run
   matches); (ii) Part B's landed fixes fire on constructed pairs;
   (iii) Part C's fixes fire on the census-8 residual classes;
   (iv) determinism; (v) byte-identity for untouched paths.
3. The per-part evidence filed to `probe_out/corpus_residuals1/`.
4. RESULT.json at the worktree root with per-part outcomes. COMMIT
   BEFORE writing RESULT.json. Status exactly `"done"`. All cargo
   through the queue shim. RESULT at the WORKTREE ROOT.

```yaml
id:          LP-CORPUS-RESIDUALS-1
contract:    [LP-CORPUS-RESIDUALS-1]
class:       survey
crates:      [truck123d]
needs:       []
depends_on:  []
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/tangent_tube.rs
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_corpus_residuals1.rs
  - probe_out/corpus_residuals1/
  - loop/results/LP-CORPUS-RESIDUALS-1.json
  - corpus/ttc/
read_allow:
  - loop/results/CENSUS-8-MONOCOQUE.json
  - loop/results/CENSUS-8-ENGINE-COVER.json
  - loop/results/SWEEP-8-SUMMARY.json
  - loop/scripts/census_row_driver.py
tests_required: [truck123d/tests/lp_corpus_residuals1.rs]
anchors:
  - {id: J1, min: 1, cmd: "grep -cE 'fn emit_end_of_run_summaries' truck123d/src/bd_bridge.rs"}
  - {id: J2, min: 1, cmd: "grep -cE 'seed_diag' truck123d/src/bd_bridge.rs"}
  - {id: J3, min: 1, cmd: "grep -cE 'exit_seal_diag' truck123d/src/atlas/tangent_tube.rs"}
budget:      {turns: 20, ctx_tokens: 95000}
```
