# WORK PACKET LP-MONO-BUDGET-1 — raise the admission cell budget so the monocoque class admits (the DIAG-1 (a) BUDGET fix)

Status: **READY (dependency-gated on LP-RATFLUX-DIAG-1)**. Theory: none —
this is the fix packet for the diagnosed budget refusal, with the proof
fixture already landed (`lp_ratflux_diag1::solver_budget_stage_reproduces_
the_witness`: `max_cells` 500,000 refuses, 1,000,000 certifies).

## Design (pre-made)

1. **The constant:** `VolumeOptions::max_cells` default rises 500,000 →
   1,000,000 (the fixture-proven value). The budget remains a compute
   allowance, not a certificate predicate (the PAR-1 wording).
2. **Cost honesty:** doubling the cell allowance roughly doubles the worst-case
   contact-refinement work on rows that saturate the old budget. The
   monocoque row's measured pre-refusal wall is 231s; the post-fix wall is an
   OUTPUT of the census (booked, quiet host), predicted within 2x of the
   pre-refusal wall plus the previously-refused tail. The 600s acceptance
   ceiling is the judge — FAILED_FITNESS records, never tunes.
3. **No other gate changes.** Every other budget constant, the typed refusal
   arm (`RefinementBudgetExceeded` stays for rows that exceed 1M), and the
   six-stage cascade are untouched. The kappa display defect
   (`Budget::new(0,0,0)` hardcoded at the witness producers) is FIXED in
   this packet — it must report the actually-spent budget.
4. **Scope guard:** this packet changes ONLY the constant + the kappa
   reporting. It does not touch the funnel algorithm, the cascade, or any
   certificate.

## Cost model

Baseline: the row refuses after 231s of admission computation. Prediction:
the row ADMITS (volume facts or a deeper typed stage), wall ≤ 600s (the
acceptance ceiling). Falsifier: the door outcome + wall on the booked census
(LP-MONO-BUDGET-1-CENSUS, quiet host) — the twice-transferred acceptance
criterion finally evaluates on a real row: admit within 600s OR a
certified-different witness payload.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green.
2. Fixtures in `tests/lp_mono_budget1.rs`: (a) the DIAG fixture inverted —
   at the new default the previously-refusing synthetic certifies; (b) the
   kappa field reports nonzero spent budget on a budget-limited refusal;
   (c) determinism across 3 runs.
3. Scoped landed suites green (the standard 12); golden brackets unchanged
   (no landed verdict consumed the old default at its limit — the suites
   prove it).
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
5. The f1/monocoque census is booked (LP-MONO-BUDGET-1-CENSUS, quiet host)
   — do NOT run the door in the worker environment.

```yaml
id:          LP-MONO-BUDGET-1
contract:    [LP-MONO-BUDGET-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-RATFLUX-DIAG-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_mono_budget1.rs
  - probe_out/
read_allow:
  - loop/results/LP-RATFLUX-DIAG-1.json
  - loop/results/CENSUS-ROW.json
tests_required: [truck123d/tests/lp_mono_budget1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'max_cells' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn solver_budget_stage_reproduces_the_witness|solver_budget_stage_reproduces_the_witness' truck123d/tests/lp_ratflux_diag1.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'Budget::new\\(0, 0, 0\\)|Budget::new\\(0,0,0\\)' truck123d/src/bd_bridge.rs"}
budget:      {turns: 25, ctx_tokens: 120000}
```
