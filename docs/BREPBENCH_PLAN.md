# BRepBench plan: every public case, and parameterized holdouts

Status: proposal, 2026-12-09. Upstream: `github.com/bmander/brep-bench`
(SPEC version 1.21, checked at `24671c1`).

## 1. Goal

1. Run every public case through the upstream harness and report a result
   for each: `pass`, `wrong`, `refused` or `crashed`, with no `missing`.
2. Show the results hold away from the published numbers:
   - the two officially parameterized cases, at their probes and at secret
     sets drawn the way the scheduled run draws them;
   - every other case where we can, under transforms that have a known answer
     and over parameter ranges we state ourselves.

## 2. What the benchmark gives us

**Cases.** There are 612 cases in 23 categories. The biggest categories are
swept (98), offset (64), edit (53), shell (51), tangent (51), fillet (49),
chamfer (43) and boolean (38).

Each case is `cases/<category>/<name>.md`. Its id is that path without the
`.md`. A TOML header holds what is graded, and the text describes the solid.

**Where the answers come from.** The volume references are:

| Source | Cases |
|---|---|
| Closed form | 523 |
| Agreement of two or more kernels to 1e-8 | 65 |
| A reference shape file | 7 |
| Unsettled (no answer yet, still on the board) | 17 |

Four cases state their own tolerance in place of 1e-6.

**Parameterized cases (SPEC "A parameterized case").** We don't have to infer
their parameters; the header declares them. Two cases are parameterized
today:
- `offset/blind-bored-block-grown`, with seven numbers;
- `chamfer/sector-rim-distance-angle`, with four.

Each header has:
- `[params]`: each number's public value, its `range` (whose bounds can be
  formulas of the earlier numbers), which ends are `closed`, and how a secret
  draw picks it (`uniform`, `log`, or `keep` the public value with some
  probability);
- `[boundaries]`: where the author expects a kernel's construction to change,
  each a formula that is zero there;
- `[let]` and `formula` fields: the volume and area as functions of the
  numbers, valid over the whole range.

The harness grades each parameterized case at three tiers:
- **Public instance:** the case's grade.
- **Probes:** generated from the header and public. These are each range end
  (1e-6 and 1e-3 in from an open end), each boundary and 1e-6 either side,
  and each place two boundaries meet. That gives 32 probes for the block case
  and 21 for the chamfer case. `harness/run.py` runs them automatically after
  the public instance.
- **Secret set:** 16 instances drawn from `BREP_BENCH_SEED`, which only the
  scheduled run holds:
  - half are drawn anywhere in the ranges;
  - half are drawn the same way, then moved to a boundary and off it by a
    relative 1e-10 to 1e-2.

The board shows only the tally for the secret set. A failed secret instance
later becomes a public probe.

An implementation reads its numbers from `BREP_BENCH_PARAMS`, a flat JSON
object, and falls back to the public value for any name that isn't given.
The OCCT kernel's `kernels/occt/params.py` is the pattern: a 10-line
`param(name, public)` helper.

`python harness/params.py CASE [--seed S]` prints every instance with its
expected measures.

**Our position today.**
- 54 of 612 cases are implemented in our runner (`kernels/truck/`): the 45
  hardest plus some primitives and booleans.
- Neither parameterized case is implemented.
- The runner isn't published.

PR #8 implemented "sector-rim-distance-angle" as a different solid. It built
an annular sector with made-up parameter names (`outer_radius`,
`sweep_deg`). The real case is a sector of a ball, with `radius`,
`half_angle`, `distance` and `angle`. Only the header defines a case.

## 3. Plan

### Phase 0: make the setup reproducible

1. **Publish the runner.** Either open an upstream PR adding `kernels/truck/`
   to `bmander/brep-bench` (every other kernel lives there), or keep it in a
   fork. Pin the brep-bench commit we test against, and record it in each
   results file.
2. **Add a `params.py` helper** to the runner, copied from OCCT's
   `param(name, public)`, so implementations read numbers the standard way.
3. **Add a thin wrapper in this repo** (`tools/brepbench/run.py`, replacing
   PR #8's version).
   - It sets `LOOK_REPO` and `TRUCK123D_EXT` from a build.
   - It runs the harness and writes
     `.cache/brepbench/<rev>/{results.json,log.txt}`.
   - It can diff two such runs per case.
   - It holds no case implementations and no references.
4. **Start a coverage ledger.** It covers all 612 ids, gives each one's status
   and reason, and is regenerated from a full run, never edited by hand.

### Phase 1: implement every public case

- **One implementation per case**, built from its description, the way
  build123d users write. The `**As a set:**` formula is a cross-check, not a
  script.
- **Every number in a description becomes a named constant read through
  `param(name, public)`, even when the case isn't parameterized.**
  - Use the names the header uses when it has `[params]`; otherwise use the
    description's own words.
  - This costs nothing now. It's what Phase 3 builds on, and it keeps
    implementations honest when upstream parameterizes more cases.
- **An operation the kernel doesn't have raises `Refused` with a typed
  reason**, for example face delete, solid grow/shrink, or thicken of a
  curved face. That turns `missing` into an honest `refused`.
- **Order of work:**
  1. cases the kernel should already do: primitives, boolean, scale,
     geometry, cnc, parts;
  2. features: fillet, chamfer, shell, draft, loft, sweep;
  3. then offset, edit, thicken and swept, which are mostly missing
     operations today.

  Within a category, take cases with closed forms first.
- **Correctness over coverage.** A `wrong` result blocks moving on in its
  category until it's either fixed or turned into a typed refusal.

### Phase 2: the two parameterized cases

1. Implement both, with the header's names and the public values as
   defaults.
2. Run `harness/run.py --case offset/blind-bored-block-grown`; the probes run
   automatically.
3. **Local secret sets.** Run with `BREP_BENCH_SEED=look-local-<n>` for
   n = 1..8, giving 128 instances per case.
   - These draw from exactly the distributions the scheduled run uses, so
     they're an unbiased estimate of its tally.
   - Never use one seed repeatedly to tune against.
   - Record each seed with its tally.
4. A failing instance becomes a fixture: its numbers, from
   `harness/params.py CASE --seed S`, go into a truck123d test.

### Phase 3: holdouts for the other 610 cases

Upstream has parameterized only two cases. We can test the rest away from
their published numbers in two ways, cheapest first.

**3a. Transforms with known answers (every case, no new formulas).** Run each
implementation again with the whole solid changed:

| Change | Expected volume | Expected area |
|---|---|---|
| Scale by k = 1e-3 and 1e3 | V·k³ | A·k² |
| Far translation, 1e4 times the solid's size | V | A |
| An irrational rotation, and rotation plus translation | V | A |

This tests exactly what the adversarial suites test, on real parts. It
catches absolute tolerances and the scale problems listed in AGENTS.md.

The runner applies the transform through one environment variable, for
example `LOOK_BB_TRANSFORM=scale:1e-3`, to the finished construction's
placement and dimensions. A small driver grades the result against the
case's own reference. It needs no change to the harness.

**3b. Our own parameterizations, where the closed form permits.** For a case
whose `exact` is a closed form in its stated numbers:
- write a header in the same `[params]` / `[boundaries]` / `formula` format,
  kept in this repo as `tools/brepbench/params/<category>/<name>.toml`;
- run it through upstream's `harness/params.py` code, so probes and draws are
  generated exactly as for official cases.

"Inferring the parameters" means reading the description:
- each stated dimension becomes a parameter;
- its range is where the description still defines one solid;
- its boundaries are where the construction changes topology: a fillet
  consuming a face, a bore breaking through, a chamfer reaching a point.

The case's own closed form, re-derived in the parameters, gives the
reference. Check each formula at the public numbers (it must match the
header to 1e-12) and by Monte Carlo against the `**As a set:**` formula
where there is one.

Priority, in order:
1. cases we pass at their public numbers, where a failure elsewhere is
   "the answer a user would least expect";
2. cases with tags such as `vanishing-face`, `tangent` or `singular`, whose
   boundaries are the point of the case.

Formulas that hold up are worth offering upstream as parameterized cases;
the SPEC allows additions.

### Phase 4: reporting and gates

- A change touching facts, features or `door.py` reports, from two runs that
  differ only in the build:
  - the full suite per case (before → after);
  - the probe tally and the local secret tallies for the parameterized cases;
  - the Phase 3a transform tally.
- Releases quote the coverage ledger: implemented, passing, refused, wrong.
  A `wrong` count above zero is called out.

## 4. Rules

- An id is a file under `cases/`. Never invent ids. Never grade against your
  own references and call it BRepBench.
- Implementations read every number through `param(name, public)`.
  - Never test for or branch on a public value.
  - Never clamp a number into a range you happen to support; refuse instead.
- Parameter names and ranges come from the header when it has `[params]`.
  Our Phase 3b headers live in this repo and are labelled ours.
- Local seeds are recorded, varied, and never tuned against. The scheduled
  run's seed is unknown to us by design.

## 5. Size

| Phase | Work | Size |
|---|---|---|
| 0 | Runner publication, `params.py`, wrapper and diff, ledger | About 300 lines of Python, 1 session |
| 1 | About 560 more implementations | Mostly 20–60 lines each, about 20k lines over many sessions. Missing operations become one-line refusals. |
| 2 | The two parameterized cases and local seeds | 1 session |
| 3a | Transform driver and runner hook | About 200 lines, 1 session, then it runs on every case for free |
| 3b | Headers for about 50 high-value cases | About 30–60 lines each including derivation, ongoing |

## 6. Decisions for the owner

1. Should the runner live upstream (a PR to `bmander/brep-bench`, public) or
   in a fork?
2. Should Phase 3b headers be offered upstream as parameterized cases, or
   kept local?
3. How should implementation work be split between the owner and
   contributors? The rules in §4 apply either way.
