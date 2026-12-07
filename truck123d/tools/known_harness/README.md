# Regression harness

The checks run after every fix batch, before committing.

## Build the test binary

From the repository root, in Git Bash. The quick profile is for regression
checks only; recorded performance numbers come only from `target/release/`.

```bash
CARGO_TARGET_DIR=target/session_fast cargo test --profile quick --locked \
  -p truck123d -p truck-shapeops --no-run -j 2
cp $(ls -t target/session_fast/quick/deps/sweep_row-*.exe | head -1) \
  truck123d/tools/known_harness/sweep_new.exe
```

Use `-j 2` when memory is short. Full parallelism has crashed rustc and
the linker (0xc0000409).

## Known-answer set

```bash
cd truck123d/tools/known_harness
python known/known.py sweep_new.exe run_new.json known/baseline.json
```

The baseline at the time of writing is 170 exact, 18 close, 12 refused and 2
wrong. The 2 wrong cases are relation checks judged on faceted (mesh)
volume. On exact volume (`bd_realize_facts`) they hold to about 1e-13.

## Production rows

```bash
bash rows.sh sweep_new.exe rows_new.txt
```

The trees come from `.cache/all_n7`. Compare the output with
`rows_baseline.txt`. A changed mesh volume is a regression only if the
row's exact volume also changes. Check the exact volume through
`truck123d.bd_realize_facts`.

## LM2500 module sweep

`lm2500_modules.py` builds one gas-turbine module through `door` on the
truck engine and prints one JSON line. Run it once per module:

```bash
PYEXT=<dir holding truck123d.pyd> python truck123d/tools/known_harness/lm2500_modules.py casing
```

To make the extension, copy `target/session_fast/quick/truck123d.dll` into
that directory as `truck123d.pyd`.

The module names are the keys of `MODULES` in the script. At the time of
writing, all 16 modules build every part.

## Library suites

Python must be on `PATH` for the truck123d tests. The baselines are:

| Suite | Known failures |
|---|---|
| truck-shapeops lib | 8 |
| truck123d lib | 14 |
| sweep_row | airbox only |

## Adversarial generators

These live in `../adversarial`; see `docs/ADVERSARIAL_ENUMERATION_PLAN.md`.

```bash
python truck123d/tools/adversarial/adv.py run <PYEXT dir> <out dir>
```

`features.py run` and `allen.py run` take the same arguments.

`curved.py run` (same arguments, plus `--quick` and `--families`) covers
curved degeneracies with exact references (mpmath): thin walls cut near
tangency (`thin_wall`), k-fold junctions split by delta under four tree
structures (`junction`), edge crossings and near misses between the root
scan's stations (`roots`, `wave`), and closed loops on a spline face away
from every edge (`pierce`). Cases whose smallest feature is under the exact
band are reported apart as `sub_band`. The kernel's reported area is the
tessellation's, so area is only a gross check. `curved.py judge OUTDIR`
rejudges saved results. Pass the extension directory as an absolute
Windows path (`C:/...`): the features worker runs from the repository root.
