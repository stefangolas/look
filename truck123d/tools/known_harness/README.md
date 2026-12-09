# Regression harness

The checks run after every fix batch, before committing.

## Build the test binary

From the repository root (Linux or Git Bash on Windows). The quick profile is
for regression checks only; recorded performance numbers come only from
`target/release/`.

```bash
cargo test --profile quick --locked -p truck123d --test sweep_row --no-run
cp "$(ls -t target/quick/deps/sweep_row-* | grep -v '\.d$' | head -n 1)" \
  truck123d/tools/known_harness/sweep_new
```

On Windows, copy `sweep_row-*.exe` to `sweep_new.exe`. When memory is tight,
cap build parallelism (e.g. `CARGO_BUILD_JOBS=4`). Set `LOOK_WORKTREE` to
override the auto-detected repository root if running against an external tree.

## Known-answer set

```bash
cd truck123d/tools/known_harness
python3 known/known.py ./sweep_new run_new.json known/baseline.json
```

`sweep_row` emits `exact_volume` and `exact_area` directly from `ResultTable`
(without `LOOK_SURVEY=1`) and keeps `faceted_volume` as a separate diagnostic
field. `known.py` and the grid scripts judge `KNOWN_VOLUME_FIELD` (default:
`exact_volume`) and partition outputs into:

- `closed_form`: `cases.json` entries with `expected` plus `grid.py`,
  `gridcaps.py`, and `gridcaps3.py`.
- `self_consistency`: `cases.json` `"equals"` / `"ie"` algebraic laws.
- `gridcurved`: `gridcurved.py` (self-consistency on curved spline sections).

The baseline at `HEAD ee26aafb` (`ddf694fd`) is 181 exact, 17 close, and 2
refused on `exact_volume` (the 2 prior `wrong` cases in `baseline.json`,
`cone_bolt_union_ie` and `m022_cone_cylinder_minus_touching_bolt`, were
tessellation differences on `faceted_volume`).

## Production rows

```bash
bash rows.sh ./sweep_new rows_new.txt
```

The trees come from `.cache/all_n7` (override with `LOOK_CACHE_DIR`); `rows.sh`
exits nonzero if `.cache/all_n7/*.tree.json` is missing. Compare the output
with `rows_baseline.txt`. A changed mesh volume (`faceted_volume`) is a
regression only if `exact_volume` also changes.

## LM2500 module sweep

`lm2500_modules.py` builds one gas-turbine module through `door` on the
truck engine and prints one JSON line. Run it once per module:

```bash
PYEXT=<dir holding truck123d.so> python3 truck123d/tools/known_harness/lm2500_modules.py casing
```

To make the extension on Linux, copy `target/quick/libtruck123d.so` (or
`target/release/libtruck123d.so` for benchmarks) into that directory as
`truck123d.so` (on Windows: `truck123d.dll` -> `truck123d.pyd`).

The module names are the keys of `MODULES` in the script. At the time of
writing, all 16 modules build every part.

## Library suites

Python must be on `PATH` (and on Linux, match the `cpython` library `truck123d`
linked against) for the `truck123d` tests. The baselines are:

| Suite | Known failures |
|---|---|
| truck-shapeops lib | 8 |
| truck123d lib | 14 |
| sweep_row | airbox only |

## Adversarial generators

These live in `../adversarial`; see `docs/ADVERSARIAL_ENUMERATION_PLAN.md`.

```bash
python3 truck123d/tools/adversarial/adv.py run <PYEXT dir> <out dir>
```

`features.py run`, `cylinders.py run`, and `allen.py run` take the same arguments.

`curved.py run` (same arguments, plus `--quick` and `--families`) covers
curved degeneracies with exact references (mpmath): thin walls cut near
tangency (`thin_wall`), k-fold junctions split by delta under four tree
structures (`junction`), edge crossings and near misses between the root
scan's stations (`roots`, `wave`), and closed loops on a spline face away
from every edge (`pierce`). Cases whose smallest feature is under the exact
band are reported apart as `sub_band`. `curved.py judge OUTDIR` rejudges saved
results. Pass `<PYEXT dir>` as an absolute path (`features.py` worker runs
from the repository root).
