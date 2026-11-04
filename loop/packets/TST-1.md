# WORK PACKET TST-1 — slow-test diet: the 14 tests that are 84% of suite time become fast regression tests, a post-merge census, or a measurement tier

Status: **READY**. Authored 2026-11-03; owner: "Probably almost all of the 14
could be either removed or highly optimized". Disjoint from REP-2 (which
writes only `tools/repscan/**` and `loop/registry/**`), so they run in
parallel.

**Wall-clock budget: ≤ 2 h of compute.** Never run the full suite. Run only
the test files you change, plus the census command once at the end. If a
step would exceed the budget, stop and report it.

```yaml
id: TST-1
class: mechanical
crates: [truck123d]
needs: []
links: [facts]
target_level: 2
write_allow:
  - truck123d/tests/trim_prism_extrude_admission.rs
  - truck123d/tests/lp_topo_local_a.rs
  - truck123d/tests/trim_extrude_envelope.rs
  - truck123d/tests/data_row_attributes.rs
  - truck123d/tests/gm4_cover_dump.rs
  - truck123d/tests/realize_oracle.rs
  - truck123d/tests/ttc_harness.rs
  - truck123d/tests/pb_parity.rs
  - truck123d/tests/gm3_r4_conflict_site.rs
  - truck123d/tests/realize_laws.rs
  - truck123d/tests/planar_region_boolean.rs
  - truck123d/tests/surface_residue.rs
  - truck123d/tests/refusal_metadata.rs
  - truck123d/tests/row_census.rs
  - loop/registry/slow_tests.json
budget: {turns: 60, ctx_tokens: 220000}
# Owner-approved retirements (2026-11-03 "almost all of the 14 could be
# removed or highly optimized"): verify V5 reports these instead of charging
# them; any other test that disappears still fails.
retires_tests:
  - truck123d::gm3_r4_conflict_site the_real_mono_cut_has_a_measurable_r4_conflict_site
  - truck123d::gm4_cover_dump the_real_mono_cut_has_a_deterministic_cover_dump
  - truck123d::lp_topo_local_a cascade_census_on_the_fixture
```

House rule added 2026-11-04 (TEST_PROFILE): run every test with
`--profile quick`.

House rules:
- **No production code changes.**
- Every cargo invocation goes through the queue. `CARGO_BUILD_JOBS=2`.
- `// H-3` on the same line as any float literal in a test.
- rustfmt changed files only (edition 2024 for `truck123d`).
- **Never weaken an assertion in a test that stays in the suite.** Shrink
  its INPUT (fewer rows, trees or cases), never its CHECK.
- RESULT.json at the worktree root, **not committed**. Commit your work.

## Measured (base run at dc3742ee, 2026-11-03; 7 cached base runs of history)

| test | seconds | base history | decision (pre-made) |
|---|---|---|---|
| `trim_prism_extrude_admission::corpus_unary_trim_prism_rows_clear_the_extrude_admission` | 900 (timeout) | always FAIL | **census** |
| `trim_extrude_envelope::rear_wing_and_steering_rack_rows_certify` | 707 | always FAIL | **census** |
| `ttc_harness::corpus_runner_executes_canonical_subset` | 352 | always FAIL | **census** |
| `pb_parity::monocoque_row_lifts_green` | 313 | always FAIL | **census** |
| `planar_region_boolean::mixed_mode_region_records_sequential_fold` | 119 | always FAIL | **census** |
| `refusal_metadata::census_row_refusals_marshal_with_their_codes` | 91 | always FAIL | **census** |
| `data_row_attributes::claimed_rows_progress_past_the_data_row_attributes` | 601 | passes | **shrink** to ≤ 2 representative rows (keep the full set in the census) |
| `surface_residue::hypercar_owning_rows_progress_past_the_residue_to_typed_verdicts` | 118 | passes | **shrink** to ≤ 2 rows |
| `lp_topo_local_a::cascade_census_on_the_fixture` | 900 (timeout 2 of 6) | flaky | **shrink** the fixture until ≤ 30 s, or **measurement** tier if it cannot be shrunk |
| `realize_oracle::oracle_certifies_the_analytic_trees_and_counts_the_rest` | 413 | passes | **shrink** to a representative tree set (one per tree class); the full set goes to the census |
| `realize_laws::law_idempotence` | 149 | passes | **cases**: honour `PROPTEST_CASES` (default 64 in the suite; the census runs 256) |
| `realize_laws::law_t1_mirror_commutes` | 111 | passes | **cases**, as above |
| `gm4_cover_dump::the_real_mono_cut_has_a_deterministic_cover_dump` | 515 | passes | **measurement** tier: `#[ignore = "measurement tier: run with --ignored when the exporter changes"]` |
| `gm3_r4_conflict_site::the_real_mono_cut_has_a_measurable_r4_conflict_site` | 308 | passes | **remove**: superseded by GM-4's dump and M4 witness (say so in the file's header comment, then delete the test fn; keep the file if other tests remain) |

## What each decision means

- **census:** move the test body into ONE new integration test binary,
  `truck123d/tests/row_census.rs`. Each former test becomes a function there
  marked `#[ignore = "row census: post-merge job"]`. It runs with
  `cargo test -p truck123d --test row_census -- --ignored` and prints one
  line per row: `ROW <id> <stage reached> <outcome>`. Delete the original
  test function. Its information is a row-progress signal, not a regression
  signal (it is red at every base).
- **shrink:** keep the test and its assertions; reduce the input to the
  named representative subset. **Prove it still detects a regression:**
  temporarily break the behaviour it checks (a one-line local edit you do
  NOT commit) and show that the shrunk test fails. Record the edit and the
  failure in RESULT.json, then revert it.
- **measurement:** `#[ignore = "..."]` as above, so it stays runnable and
  out of the default suite.
- **cases:** read `PROPTEST_CASES` (proptest's own env var) with no
  hard-coded override in the test, so verify can set 64 and the census 256.

Write `loop/registry/slow_tests.json`, one record per test:
`{test, decision, before_s, after_s, representative_subset, regression_proof}`.

## Formal model

- **H1 (coverage; measured at L1: the per-test regression proof):** every test kept in the suite keeps its assertions, and
  fails on a planted regression of the behaviour it checks (the
  `regression_proof` per test).
- **H2 (speed; measured at L0 and L1: wall time per changed file):** the 13 kept-or-moved tests together take ≤ 120 s in the
  default suite (from 6,650 s total; these 14 were about 5,600 s). Measure
  each changed file's wall time before and after.
- **H3 (no lost signal; measured at L2: the census lines vs the old outcomes):** every row that a census-bound test covered is
  covered by a `row_census` function, and the census reproduces each former
  test's base outcome (it is red where the old test was red).

## Observables

- **L0:** each test's base time (the table above; re-measure 2 of them to
  confirm).
- **L1:** after, per changed file: wall time, pass/fail, the regression
  proof.
- **L2:** the census run, one line per row, compared with the old tests'
  outcomes (H3).

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| H1–H3 hold | the suite is about 10× faster with no lost regression signal | orchestrator: verify runs the census post-merge (with the baseline pre-warm) |
| a shrunk test no longer fails on its planted regression | the subset is not representative | widen the subset until it does; report it |
| the census disagrees with an old test's outcome | the move changed behaviour | STOP for that test; report it |
| a test cannot get under its budget even shrunk | it is intrinsically heavy | move it to the measurement tier; report why |
| all hypotheses hold, conclusion fails (suite still slow) = implementation bug, or another slow test exists | report it | report the next slowest 10 |
| a value outside every enumerated class | the map is incomplete | STOP; report |

## Callers (traced 2026-11-03)

- **Link:** `facts` (test-suite structure only; no production link changes).
- **Production caller:** none. Tests only. The moved bodies keep calling the
  same entries they call today, e.g. the row door through
  `truck123d/tests/ttc_harness.rs` helpers and `realize::realize_tree`
  (`truck123d/src/realize/mod.rs:93`).

## Done-when

Every one of the 14 has its decision applied and recorded in
`slow_tests.json`; H1–H3 recorded; the changed test files pass (or fail
exactly where the base failed, for census moves); `cargo check -p truck123d
--all-targets` passes; rustfmt clean; RESULT.json with the table and the
outcome row; work committed; ≤ 2 h of compute.
