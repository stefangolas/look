# WORK PACKET V6OPT-1 — the V6 cross-engine volume check becomes opt-in

Status: **READY** (2026-11-05). Owner: "Make it opt in we dont need to check
for volume agreement everywhere".

Measured on the monocoque cut (RENDER-1 follow-up, 2026-11-05):
- `realize_tree` took 368 s, of which the seven stages took about 53 s.
- The rest is after the stages, where `realize_tree` calls
  `v6_volume_check(tree)` (`truck123d/src/realize/mod.rs:107`). That function
  re-processes the whole tree with two more engines:
  `bd_bridge::certified_volume_bracket` (the membership funnel) and
  `bd_bridge::tree_facts`.
- The Python door path (`truck123d/src/python.rs:229`) then calls
  `v6_volume_check` **again**, report-only, so door calls pay for it twice.

**Compute budget: ≤ 1 h, a hard stop.**

```yaml
id: V6OPT-1
class: mechanical
crates: [truck123d]
needs: []
links: [R6-assemble]
target_level: 1
write_allow:
  - truck123d/src/realize/mod.rs
  - truck123d/src/python.rs
  - truck123d/tests/v6opt1_opt_in.rs
  - loop/registry/**
budget: {turns: 40, ctx_tokens: 160000}
```

House rules:
- Every cargo invocation goes through the queue. `CARGO_BUILD_JOBS=2`. Run
  tests with `--profile quick`. Never run the full suite.
- **G9:** `truck123d/src/python.rs` and `truck123d/src/realize/mod.rs` are over
  their size caps. Neither may grow: replace lines, don't add net lines. Put
  any new logic in a few lines, or in the test file.
- `// H-3` on the same line as any float literal in a test.
- **Registry:** after your last code change, run `cargo build --profile quick
  -p repscan`, then `repscan --check`. Review each new site in RESULT.json;
  then `--write-counts`, `--emit-dataflow`, `--emit-boolean-census`,
  `--emit loop/registry/registry.json`; commit `loop/registry/`. If only line
  numbers moved fail-open tags, rebuild those files' `failopen.toml` entries
  from `--suggest-failopen` and show the total is unchanged.
- RESULT.json at the worktree root, **not committed**. Commit your work.

## The change

1. **`realize_tree`** runs `v6_volume_check` only when the environment
   variable `LOOK_V6_CHECK` is `1`. Otherwise it skips it. Behaviour with the
   variable set is unchanged: a disagreement still refuses (`v6_refuse`).
2. **`python.rs`** calls `v6_volume_check` only when `LOOK_V6_CHECK=1`.
   Otherwise its `"v6"` field is the same object shape with `null`
   funnel, facts and intersects fields and
   `"skipped": "V6 is opt-in: set LOOK_V6_CHECK=1"`. The door's JSON schema
   doesn't change. With the variable set, do not run V6 twice: reuse the
   result from `realize_tree` if it is available, or run it once here only.
3. **`v6_volume_check` itself** is unchanged and stays public, so tests and
   tools can call it directly (the existing unit test
   `the_composed_analytic_row_constructs_and_v6_agrees` does).
4. Read the variable in one small helper (`fn v6_enabled() -> bool`), used by
   both call sites.

## Tests (`truck123d/tests/v6opt1_opt_in.rs`)

- **Default off:** `realize_tree` on a small analytic row constructs, and V6
  did not run. Observe it with a process-wide `AtomicUsize` run counter on
  `v6_volume_check`, exposed `#[doc(hidden)] pub fn v6_runs() -> usize`.
- **Opt-in on:** with `LOOK_V6_CHECK=1` (set in the test before the call), the
  same row runs V6 exactly once and still constructs.
- Run the existing V6 unit test in `realize/mod.rs` (`cargo test --profile
  quick -p truck123d --lib realize::tests::the_composed_analytic_row`): it must
  still pass.
- **The monocoque, for the number:** time `realize_tree` on the monocoque cut
  with the default (off), once, `#[ignore = "measurement tier"]`. Record the
  wall seconds in RESULT.json. It was 368 s with V6 on, under contention;
  expect about 60 s or less.

## Formal model

- **H1 (measured at L1: the `v6_runs()` counter):** with the variable unset, no production code path runs V6.
- **H2 (measured at L1: `v6_runs()` and the existing V6 unit test):** with it set, behaviour is identical to before, and V6 runs once per
  door call, not twice.
- **H3 (measured at L2: the monocoque's `realize_tree` wall seconds):** the monocoque's `realize_tree` time drops to about the stage total.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| H1–H3 hold; the monocoque takes ≈ 50–80 s | V6 was about 85% of the build time | merge; record the number |
| H1–H2 hold, but the monocoque still takes > 200 s | the time is elsewhere outside the stages | report; profile the remainder |
| a test that relied on V6 running by default fails | a caller needs it | report the test; set the variable there, don't drop the check |
| all hypotheses hold, conclusion fails | an implementation bug | report |
| a value outside every enumerated class | the map is incomplete | STOP; report |

## Callers (traced 2026-11-05 at 1ad89e22)

- **Link:** R6-assemble (post-construction). `realize_tree`
  (`truck123d/src/realize/mod.rs:93`) calls `v6_volume_check` at :107. The
  Python door's realize entry calls it again at `truck123d/src/python.rs:229`.
  The unit test at `realize/mod.rs:767` calls it directly.

## Done-when

- Both call sites are gated, and the tests pass.
- The monocoque time is recorded.
- Neither over-cap file grows.
- The registry is regenerated; RESULT.json written; ≤ 1 h.
