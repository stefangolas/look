# WORK PACKET TH-1 — test architecture and hygiene: one crate build for all integration tests, the ladder test cheaper with the same invariants, diagnostics and timing moved out of the per-packet suite

Status: **READY after G-3C2 merges** (authored 2026-10-31; owner: "fix it
up", "can't we combine TH1 and TH2?". TH-2 is merged into this packet).
Base: integration/kernel-bg after the G-3C2 merge.

**Staged.** Three stages, one commit each (or more for stage C). Each
stage is landable on its own. If you stall or hit the budget in stage C,
stop with A and B committed and the stage-C batches done so far, and
report which files remain.

```yaml
id: TH-1
class: mechanical
crates: [truck123d]
needs: [G-3C2]
links: []
target_level: 3
write_allow:
  - truck123d/src/lib.rs
  - truck123d/Cargo.toml
  - truck123d/src/bd_bridge.rs
  - truck123d/src/bd_bridge/**
  - truck123d/src/atlas/**
  - truck123d/src/realize/leaf/loft.rs
  - truck123d/tests/**
  - loop/milestone_tests.md
  - loop/scripts/th1_convert_tests.py
budget: {turns: 120, ctx_tokens: 300000}
```

House rules: every cargo invocation goes through the queue. Build with
`CARGO_BUILD_JOBS=2`. Time with nextest under the quick profile
(`cargo nextest run --cargo-profile quick -p truck123d ...`). Run the whole truck123d suite
at most twice in total, and only AFTER stage C (the binaries are small then). **Production
behaviour must not change:** outside `#[cfg(test)]` code you may only add
visibility **gated by the new feature** (stage B), and the feature's
module declarations. rustfmt changed files only. RESULT.json at the
worktree root. Commit after each stage.

## Measured (2026-10-31, nextest quick, the G-3C2 tree; `loop/slots/4/nextest_quick.txt`)

- 273 test binaries; 10,907 test runs. In the first 3,213 runs there were
  only 986 distinct names: the same unit tests run up to 24 times.
- **Cause:** 173 files in `truck123d/tests/` re-include crate source via
  `#[path]` (94 pull in `bd_bridge.rs`, `python.rs`, `facade.rs`,
  `marshal.rs`, `gil.rs`, `glb_emit.rs`, `exceptions.rs`; 103 pull in
  `atlas/chart_inclusion.rs`). The files say why: "`bd_bridge` is a private
  module of the `truck123d` library and `lib.rs` is outside this packet's
  `write_allow`". It is a write-set artefact, not a technical need. Each
  such binary recompiles the crate and re-runs its `#[cfg(test)]` modules.
  Cargo.toml (2026-09-20): ~73 of a 90-min verify was link time.
- The slowest tests: the ladder test
  `the_recorded_mono_pair_left_face_arrangement_is_certified_with_holes`
  ran **3 times**, 586 / 587 / 614 s (lib, `coincidence_diagnostic`,
  `engine_cover_census`); `the_measure_wall_probe_natural_vs_hull_inside_cell_zero`
  544 s; `the_tt5_typed_u_residue_cells_are_classified` > 18 min;
  `the_engine_cover_sheets_census_reads_the_landed_pair_set` 266 s;
  `heavy_rows_decomposition_recorded` 120 s.

## Stage A — the ladder test, and the milestone set (small; do it first)

1. In the ladder test (`truck123d/src/realize/leaf/loft.rs`), **L0 first:**
   add `Instant` phase timers (first ladder, resolve, checker, merge,
   R3/e2e, determinism leg) and record them.
2. Replace the determinism leg's full second `ladder_real_pair` (about
   line 3057) with `census_real_pair` (public, `face_arrangement.rs:94`)
   re-run at the **selected** rung's budget and at `LADDER_BUDGETS[0]`.
   Assert each is bit-identical to the first pass's rung. Keep every
   downstream determinism assert (resolve, verdict, merge, split) as it
   is. The first pass stays a full `ladder_real_pair`, because it tests
   the stop rule.
3. Mark `#[ignore = "milestone: <reason>"]` on: the measure-wall probe,
   `the_tt5_typed_u_residue_cells_are_classified` (RZ-era diagnostic
   instruments), the engine_cover census (a parked row),
   `heavy_rows_decomposition_recorded` (a cost record) and
   `nstation_42_station_timing_kernel_class` (a wall-clock assert; AGENTS:
   performance comes from release builds). Write `loop/milestone_tests.md`:
   each test, its binary, the reason, its **current status, verbatim** (a
   move never turns a red test green), and the command
   `cargo nextest run --cargo-profile quick -p truck123d --run-ignored only -E '<filter>'`.

## Stage B — one test-internals door

4. `truck123d/Cargo.toml`: add the feature `test-internals = []`. Make the
   integration tests build with it: first try
   `[dev-dependencies] truck123d = { path = ".", features = ["test-internals"] }`.
   If cargo refuses the self dev-dependency on this toolchain, stop
   stage B with `SPEC_GAP: test-internals activation`. The orchestrator
   will then pass `--features test-internals` from verify; do not invent
   a third way.
5. `truck123d/src/lib.rs`: add
   `#[cfg(feature = "test-internals")] #[doc(hidden)] pub mod test_internals { pub use crate::{...}; }`
   for exactly the modules the 173 files include. Where a test reaches a
   private item, make it `pub(crate)` and re-export it inside
   `test_internals`. A default build (no feature) must expose nothing new:
   `cargo check -p truck123d --locked`, plus a grep of the default public
   API for `test_internals` (expect 0).

## Stage C — convert the tests (scripted, in batches)

6. Write `loop/scripts/th1_convert_tests.py`. For each file in
   `truck123d/tests/` with `#[path = "../src/...` module declarations,
   replace that block with `use truck123d::test_internals::{...};` for the
   same module names. Keep the file's own `#![allow(...)]` and test
   bodies. Print a per-file report (converted / skipped, with the reason).
7. Run it in batches of ~25 files. After each batch:
   `cargo check -p truck123d --tests --locked`. Fix a compile error by
   adding a re-export or `pub(crate)` in stage B's door, never by changing
   a test's logic. Commit each green batch.
8. A file that cannot convert without a test-logic change is left as is,
   listed in RESULT.json with the reason.

## Formal model

- **Invariant (I-TH):** every assertion that runs today still runs once:
  per packet, or in the milestone set with its status recorded. The
  crate's own `#[cfg(test)]` unit tests run once, in the lib target. The
  default-feature build exposes the same public API.
- **Hypotheses, bound to measurements:**
  - H1 (measured at L0: stage A's phase timers) the determinism leg's
    second full ladder is a large share of the ladder test's time.
  - H2 (measured at L0: rerun the selected and smallest rungs once and
    compare against the first pass, before removing the full re-run)
    census determinism is per rung, so re-running the smallest and the
    selected rung covers the property the full re-run covered.
  - H3 (measured at L0: grep the 173 files' module comments and imports)
    the `#[path]` inclusion exists only for private access. No test
    depends on having its own copy of a module's statics or `cfg(test)`
    code.
- **Grades:** not applicable (test architecture only).

## Observables

- **L0:** the ladder phase timings, and `cargo nextest list` counts
  (binaries, test runs, distinct names) before. **Do NOT build or run the
  full pre-change suite.** Disk cannot hold it (about 20 GB of fat
  binaries), and the orchestrator already measured it:
  `loop/triage/2026-10-31_nextest_quick_g3c2.txt.gz` (per-test durations,
  10,634 of 10,907 runs) and `loop/triage/2026-10-31_g3c2_tree_failures.tsv`
  (the 113 failing (binary, test) pairs). Those are the pre-change
  pass/fail set. `nextest list` only compiles and lists; if even that hits
  disk below 6 GB free, skip it and say so.
- **L1 (after A):** the phase timings; the ladder test's pass/fail and
  panic message **identical** to before. It currently FAILS with
  `G1 R3 p0 refused after grading: foreign_ids count=3884`; it must still
  fail with exactly that message. This packet does not fix it.
- **L2 (after C):** `nextest list` counts after; one full nextest quick
  run of `-p truck123d`: total wall time, the top-10 durations, and the
  pass/fail set by **distinct test name** identical to before, except for
  the ignored set. Compile time of the test targets before and after.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| A+B+C done, pass/fail set unchanged, the crate is compiled once for all tests, wall time down substantially | done | orchestrator: verify V5 to quick, with baseline reuse |
| A done, C partial | progress | land A+B+partial C; a follow-on packet for the listed files |
| the ladder test's failure message changed | stage A changed behaviour | STOP; report the diff |
| a test relied on its own module copy (statics, cfg(test) code) | H3 false | leave that file as is, list it |
| the default-feature build exposes something new | the door leaks | STOP; fix the gating |
| all hypotheses hold, conclusion fails (wall time not down) | implementation bug, or the cost is elsewhere | report the top-20 durations and compile times |
| a value outside every enumerated class (a new failure, a test missing from both suites) | the map is incomplete | STOP; report |

## Done-when

Stages A–C done (or C partial, with the list); L0–L2 and the outcome row
in RESULT.json; `loop/milestone_tests.md` written; rustfmt clean;
committed per stage.
