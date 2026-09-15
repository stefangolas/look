# WORK PACKET CT-401B-CHART-EXCLUSION — the C0 exclusion predicates (P7, second obligation)

Build-spec Wave 4. One obligation: prove a parameter box contains NO
point of the contact curve — the C0 exclusion half of the chart
device. Exclusion is what makes the covering finite: boxes that
exclude are discarded, boxes that include become chart seeds. The
predicates are interval evaluations of the contact system's component
ranges over the box (outward-rounded): if any component of F is
sign-definite nonzero over X, then F = 0 has no solution in X.

```yaml
id:          CT-401B-CHART-EXCLUSION
contract:    [CT-401B-CHART-EXCLUSION]
class:       design
crates:      [truck123d]
depends_on:  [CT-000-ATLAS-CONTRACT-SHIM]
needs:       [CT-000-ATLAS-CONTRACT-SHIM]
write_allow:
  - truck123d/src/atlas/chart_exclusion.rs
  - truck123d/tests/atlas_chart_exclusion.rs
read_allow:
  - docs/CONTACT_ATLAS_SPEC.md
  - docs/THEORY_GAPS_ADMISSION_CONTACT.md
tests_required: [truck123d/tests/atlas_chart_exclusion.rs]
anchors:
  - {id: A1, min: 1,  cmd: "grep -cE '\\bmod atlas\\b' truck123d/src/lib.rs"}
  - {id: A2, min: 7,  cmd: "grep -cE 'TraceSpanResidual' truck123d/src/atlas/contract.rs"}
budget:      {turns: 30, ctx_tokens: 100000}
```

Anchors measured 2026-09-15. **Re-measure at dispatch.**

## Pre-made judgements

1. **Exclusion is component-wise sign-definiteness, nothing fancier.**
   For each component F_i of the contact system: interval-evaluate F_i
   over the box; if `0 ∉ F_i(X)` for ANY i, the box excludes. The
   worker does NOT implement interval Newton for exclusion (that is
   the inclusion packet's operator) and does NOT add second-order
   tests — the subdivision loop (CT-402) compensates for weak
   exclusion by refining.
2. **The answer is two-valued and total**: `Excluded(component) |
   Inconclusive`. `Inconclusive` is the honest output when every
   component's interval straddles zero — never a probabilistic or
   "probably empty" answer.
3. **The evaluation shares the residual model's interval ops** (landed
   CT-000 layer). No new arithmetic.

## Done-when

1. `cargo test -p truck123d --test atlas_chart_exclusion --locked`
   green: (a) a box far from the contact curve of two intersecting
   boxes excludes on the first component; (b) a box straddling the
   curve answers `Inconclusive` (adversarial: the box contains the
   curve); (c) a box NEAR but not touching the curve excludes on a
   later component — verifying all components are consulted in order;
   (d) determinism: bit-identical answers on repeated runs.
2. fmt clean; `clippy -p truck123d --lib` clean on the diff.
3. `RESULT.json` AT THE WORKTREE ROOT, with per-fixture exclusion
   component counts (which component fired) — the telemetry that tunes
   CT-402's subdivision order.
