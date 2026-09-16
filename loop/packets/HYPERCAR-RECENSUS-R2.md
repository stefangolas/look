# SURVEY PACKET HYPERCAR-RECENSUS-R2 — re-census the hypercar family at the current HEAD

The R3 census ran hypercar's 13 rows before the door-vocabulary fixes
(DOOR-CIRCLE-FLIP, AUTHOR-CENSUS-NAMES etc.) and before MEM-1; the
2026-09-16 delta probe showed several hypercar DNFs re-classify
(wheels reached the kernel in 15 s, details/hinge/powertrain now
refuse typed). The family's recorded state is stale. This census
re-runs all 13 hypercar rows fresh at the current HEAD and records
the R2 verdicts.

```yaml
id:          HYPERCAR-RECENSUS-R2
contract:    [HYPERCAR-RECENSUS-R2]
class:       survey
crates:      []
depends_on:  []
write_allow:
  - docs/TTC_CENSUS_FINAL.md
  - docs/TT_TIMING_RESULTS.md
read_allow:
  - corpus/ttc/door.py
  - corpus/ttc/MANIFEST.json
  - corpus/ttc/trees
  - loop/results/TTC-RECENSUS-F1-R3.json
  - loop/results/SURVEY-DOOR-ENVELOPE.json
tests_required: []
anchors:
  - {id: A1, min: 13, cmd: "grep -cE 'hypercar/' docs/TTC_CENSUS_FINAL.md"}
budget:      {turns: 45, ctx_tokens: 140000}
```

Anchor A1 measured 2026-09-16 (13+ hypercar row mentions). Re-measure
at dispatch.

## The task

1. Release build once at this HEAD
   (`cargo build --release -p truck123d --locked` through the queue),
   stage `target/release/truck123d.dll` ->
   `C:\Users\stefa\AppData\Local\Python\pythoncore-3.14-64\truck123d.pyd`.
2. Run all 13 hypercar rows from `corpus/ttc/MANIFEST.json` (family
   hypercar): `python door.py --engine truck <tree> <module> <entry>
   <args_json> <stl>`, fresh python per row, serial, quiet machine,
   120 s cap per row.
3. Verdict per row with the kernel-internal predicate (GREEN =
   constructs + volume certificate bracket + solid_count constructive
   + bbox carrier-derived + mesh emits; typed refusal verbatim; DNF
   with the failure kind). OCC deltas are diagnostics only, never a
   gate.
4. Append an R2 section to `docs/TTC_CENSUS_FINAL.md`: per-row
   verdicts, the delta vs R3, and which previously-DNF rows
   re-classified after the vocabulary fixes. Timing columns for green
   rows appended to `docs/TT_TIMING_RESULTS.md` (raw wall samples +
   bridge construct_ms/facts_ms/mesh_ms, p50 of 5 runs for green
   rows).

## Pre-made judgements

1. No kernel code changes; no tolerance stretched; no concurrent door
   runs; the release build happens once.
2. DNF rows are recorded with their verbatim failure — an honest
   DNF is a valid census outcome.
3. The F1 rows are NOT re-run (that is MEM-1's probe + future
   packets); hypercar only.

## Done-when

1. All 13 rows have R2 verdicts recorded in
   `docs/TTC_CENSUS_FINAL.md` (delta-vs-R3 table).
2. `RESULT.json` at the worktree root: per-row verdict/wall + counts.
3. Anchors hold at filing.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS
the queue shim). Do not invoke cargo by absolute path; do not unset
the shim. No concurrent door runs. Do not edit `corpus/ttc/trees/**`
or `truck123d/**`.
