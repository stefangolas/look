# Agent guide

`look` is two things in one repository:

1. **A renderer**: a native CLI that turns GLB, STL and STEP into images fast
   (`src/`, the root crate).
2. **A B-rep modeling kernel**: constructive solid geometry with exact
   volume and area, built on a fork of the `truck` crates (`truck123d/`,
   `vendor/truck/`). It is driven from Python through a build123d-shaped
   front end (`corpus/ttc/door.py`).

Almost all current work is on the kernel; this guide leads with it. The
renderer's guide is at the end. Machine- and session-specific guidance, if
present, lives in `AGENTS.local.md` (untracked); it never overrides this file.

## Architecture

```
src/                         look renderer: CLI, scene compiler, wgpu renderer, STEP load
truck123d/                   kernel facade + pyo3 module `truck123d`
  src/bd_bridge.rs           JSON tree spec: TreeNode / SolidSpec (box, cylinder,
                             cone, sphere, torus, brep_solid ...), deny_unknown_fields
  src/realize/               tree -> solid
    leaf/                    primitive and feature leaves: analytic.rs (primitives),
                             mod.rs (revolve), prism, loft, lathe, fillet, tube,
                             polyhedron (brep_solid) ...
    query.rs                 facts (volume, area, validity) and GLB/mesh output
  src/csg/                   CSG tree handling
  tests/                     integration tests (e.g. exact_area.rs: closed forms)
  tools/adversarial/         generated degeneracy suites (see Test suites)
  tools/known_harness/       known-answer cases, incidence grids, diag.py
  tools/equiv/               independent CSG membership oracle
vendor/truck/                forked truck crates (workspace members)
  truck-shapeops/src/boolean/   the n-ary boolean pipeline (below)
  truck-base/                   includes `evidence`: FROZEN, do not edit
corpus/ttc/door.py           build123d-compatible front end; ENGINE="truck"
                             + install_truck_alias() lets build123d scripts run
docs/                        specs and plans; ADVERSARIAL_ENUMERATION_PLAN.md is
                             the test-design reference
```

### The boolean pipeline (`truck-shapeops/src/boolean/`)

Refusals name a stage (`R2-contact`, `R3-split`, `R6-assemble`). The main
stages and their files:

| Stage | What it decides | Main files |
|---|---|---|
| R2 contact | which face pairs interact | `broadphase.rs`, `contact.rs`, `carrier_*.rs` |
| trace | intersection curves between surfaces | `float_trace.rs`, `float_march.rs`, `seed_float.rs`, `scalar_ssi.rs` |
| R3 split/cover | cutting faces along the traces; every cell paired | `float_cover/`, `nsplit.rs`, `face_arrangement.rs`, `identity_table.rs`, `incidence.rs` |
| R4 classify | in/out/on for each cell | `nclassify.rs`, `membership.rs` |
| R6 assemble | stitching the result shell; manifold check | `nassemble.rs` |
| facts | exact volume and area from surfaces, not mesh | `result_table.rs` |
| features | fillets, chamfers, shells as rewrites | `blend_rewrite.rs`, `blend_curved.rs` |

### Debugging a refusal

Every decision is logged through `boolean::dlog::record(..)`; new decision
sites log there too, not through `eprintln!`. Start from the decision log,
not ad hoc traces:

```console
LOOK_DIAG=diag.jsonl python my_case.py     # one JSON record per decision
python scripts/diag.py refusal diag.jsonl  # each refusal cell with its ids' histories
python scripts/diag.py id diag.jsonl 0x1b9 # one id across every stage
python scripts/diag.py bins diag.jsonl     # gap per rule, in units of scale
```

A refusal record's ids lead to the decisions that named, listed and placed
them. A result whose witness shows `r6.subtolerance_vertex_merged` went
through a tolerance repair: check its volume before calling it fixed.

## Build and test

```console
cargo build --profile quick --locked -p truck123d   # fast inner loop
cargo test  --profile quick --locked -p truck123d --test exact_area
cargo test  --profile quick --locked -p truck-shapeops --lib
cargo fmt --all -- --check
cargo check --locked --all-targets
```

- **Python module:** the build produces `truck123d.dll`
  (`libtruck123d.so` on Linux). Copy it as `truck123d.pyd` (`truck123d.so`)
  into a directory and point `PYEXT` at it.
- **Windows:** the truck123d lib tests need Python's directory on `PATH`,
  or they exit with `STATUS_DLL_NOT_FOUND`.
- **Known baseline failures:** truck-shapeops lib 8, truck123d lib 14.
  Report against these; never "fix" them by loosening a check.
- **Release builds:** use `target/release/` only for recorded performance
  numbers. Quick builds are not comparable.
- **Formatting:** use `cargo fmt`, not bare `rustfmt` (the workspace is
  edition 2024, and rustfmt on a `mod.rs` also reformats its child modules).

## Test suites

All suites judge volume against an exact reference. Most run every case
under rigid transforms (a far translation, an irrational rotation, both)
and operand swaps: a result that changes under a transform is a bug. A case
whose smallest feature is below the exact band is reported separately as
`sub_band`. The adversarial tools take `run PYEXT OUTDIR`; pass `PYEXT` as
an absolute path.

| Suite | What it covers | Run |
|---|---|---|
| Allen boxes | Two axis-aligned boxes in every Allen interval relation per axis: 120 canonical configs × union/intersect/both differences, exact and perturbed | `truck123d/tools/adversarial/allen.py` |
| Cylinders | box–cylinder and cylinder–cylinder strata: coaxial, inscribed, tangent, crossing, cap-in-wall, across a delta ladder 1e-12 … 1e-2 | `cylinders.py` |
| Curved | thin walls cut near tangency, k-fold junctions, edge crossings between root-scan stations, closed loops inside a spline face | `curved.py [--quick] [--families]` |
| Degeneracy / features | coincidence families; fillets, chamfers, shells, lofts at their degenerate limits | `adv.py`, `features.py` |
| Known answers | about 200 cases with closed-form results, plus incidence grids | `known_harness/known/known.py`, `known_harness/grid*.py` |
| Exact area | closed-form area and volume at 1e-8 | `cargo test -p truck123d --test exact_area` |
| Quadrics and torus | **Planned, not built**: quadric pairs by signature type; torus vs plane (incl. the bitangent plane, whose section is a pair of Villarceau circles), torus vs cylinder/sphere, coaxial and tangent | `docs/ADVERSARIAL_ENUMERATION_PLAN.md` §3.3 |

Worth adding: each passing case again at scale 1e-3 and 1e3. Tiny parts and
features 1e-6 thick far from the origin fail where absolute tolerances or
f32 mesh rounding creep in.

### BRepBench (brepbench.org, github.com/bmander/brep-bench)

- **Format:** 612 public cases across 23 categories (primitives, boolean,
  fillet, chamfer, shell, offset, draft, edit, nurbs, tangent, singular, …).
  Each case is a prose spec. A kernel supplies one implementation per case,
  plus a runner: `run CASE OUT.stl [OUT.step]`, whose last stdout line is
  JSON (`{"status":"ok","volume","area",...}` or
  `{"status":"refused","reason"}`).
- **Grading:** volume and area within **1e-6 relative**. The mesh must be
  closed, with mesh volume within 2e-2. Without a STEP file, the
  runner-reported volume and area are graded.
- **Getting the cases:** clone `github.com/bmander/brep-bench`. Every case
  is one file, `cases/<category>/<name>.md`, and its **id is that path
  without `.md`** (`cases/chamfer/sector-rim-distance-angle.md` is
  `chamfer/sector-rim-distance-angle`). List them with `ls cases/*/`. An id
  with no file under `cases/` is not a BRepBench case: never invent ids or
  name a local test set after BRepBench.
- **References:** the harness grades against its own references. Results
  graded against references you generated yourself (OCP, build123d, a
  closed form) are not BRepBench results; report them under another name.
- **Running:** `python harness/run.py --kernel truck123d --case boolean/`
  (`--case` is a prefix match). `LOOK_REPO` points the runner at a look
  checkout (its `corpus/ttc/door.py`), `TRUCK123D_EXT` at the directory
  holding `truck123d.pyd`. A full run writes `results/truck123d.json`; each
  case prints one line `truck123d STATUS CASE ...` with STATUS one of
  `pass`, `wrong`, `refused`, `crashed`, `missing`, `locked`. Report
  changes per case (before → after), from two runs that differ only in the
  build.
- **Our runner:** `kernels/truck/run.py` plus `kernels/truck/cases/` (one
  implementation per case) in a brep-bench checkout. It is not published
  yet: ask the owner for it rather than writing a parallel runner. It
  aliases door.py as `build123d` and uses door internals (`_kernel_node`,
  `_TRUCK_NAMES`, face references), so door.py API changes can break it;
  run it before and after any door.py change. Facts come from
  `bd_realize_facts`, the mesh from `bd_realize_glb` → STL. It does not
  write STEP yet. A case with no implementation raises `Refused`.
- **Held-out cases:** parameterized cases (currently
  `offset/blind-bored-block-grown` and `chamfer/sector-rim-distance-angle`)
  declare their numbers in the header's `[params]`: names, public values,
  ranges, boundaries, and volume/area formulas. Use those names; don't
  invent parameters. The harness runs each at its public numbers, then
  automatically at its probes (range ends, boundaries ±1e-6), and with
  `BREP_BENCH_SEED` set at a 16-instance secret set.
  `python harness/params.py CASE [--seed S]` lists every instance and its
  expected measures. Implementations read numbers through
  `param(name, public)` from `BREP_BENCH_PARAMS` (see
  `kernels/occt/params.py`). Test with local seeds (`look-local-<n>`),
  recorded and varied, never tuned against. Never special-case or clamp
  the public values; read every number of every case through `param`, since
  more cases may become parameterized.
- **Plan:** `docs/BREPBENCH_PLAN.md` covers running all 612 public cases,
  the parameterized holdouts, transform holdouts (scale 1e-3/1e3, far
  translation, rotation) on every case, and our own parameterizations of
  closed-form cases.
- **Working subset:** the 45 hardest cases (lowest pass rate on the board,
  at least one kernel passing). They are implemented under
  `kernels/truck/cases/` alongside a few primitives and booleans; the list
  itself is not yet in this repository.

## Where failures concentrate

**By code area.** Fix commits since 2026-11, per 1,000 lines:

| File | Fixes per kloc |
|---|---|
| `seed_float.rs` | 17 |
| `identity_table.rs` | 13 |
| `nclassify.rs`, `nassemble.rs` | 8–9 |
| `float_trace.rs` | 7.5 |
| `float_cover/` | 4 (but the most churn) |

The common cause: each of these makes a **nearness decision** (same vertex,
seed on edge, faces in contact, same arc) with its own local tolerance, and
bugs live where two such tolerances disagree. The `float_trace` →
`float_cover/` handoff is the densest spot; `seed_float` and
`identity_table` are where a small change does the most damage.

**By symptom** (adversarial suites and BRepBench, 2026-12):

- **R6 AssemblyNonManifold at degenerate limits.** A chamfer running to a
  point, two rounds meeting, a fillet consuming a whole face. This is the
  largest refusal group on the hard BRepBench cases.
- **Transform-dependent results.** A cap at ±1e-9 refuses only under a far
  translation plus rotation. The cause is absolute thresholds that should
  scale with the model (`exact_at`).
- **Topology mismatches.** Some cylinder–cylinder results have the wrong
  Euler characteristic (χ = 3 with 2 shells); not yet confirmed whether
  these are kernel bugs or a counter bug.
- **Missing operations** (refused by design): face delete, solid
  grow/shrink offset, two-distance chamfer, taper past closure, thicken of
  a curved face.
- **Coincident apexes and poles.** Two cones sharing an apex hang. Apex and
  pole geometry has repeatedly been the root cause of "collapsed side"
  bugs.
- **Scale.** See the note under Test suites.

## Invariants

- **A wrong answer is worse than a refusal.** Refuse with a typed reason
  when the kernel cannot decide. Never return a plausible-looking guess.
- **Every decision carries a grade:** `Certified`, `Snapped { eta <= tau_in }`
  or `FloatDecided`. Construction proceeds on the best available grade;
  never report anything as more certain than its grade.
- **Volume and area come from the exact surfaces** (closed forms, rational
  nets, Green's-theorem boundary integrals), never from the tessellation.
- **Results are invariant** under rigid transforms, operand order, and
  re-expressing the same solid (e.g. `A∪B = B∪A`;
  `vol(A−B) + vol(A∩B) = vol(A)`).
- **Never loosen a gate, tolerance or check to turn a test green.** Never
  update golden images or performance claims to pass.
- **`truck_base::evidence` is frozen.** New vocabulary goes in an
  evidence-layer crate.
- **Tree JSON rejects unknown fields.** CLI flags and YAML map to the same
  config types.

## Design patterns

- **One owner per decision.** When two places decide the same nearness
  question, move the decision to one owner and delete the copies. Don't add
  a third band. Report the net change in lines.
- **Tolerances scale with the model** (`exact_at` of the model's boxes),
  not absolute constants.
- **Identity by construction.** Two things coincide because the recipe
  says so (a shared vertex, a shared edge net), not because they're within
  a distance. Adjacent faces share identical rational control points on
  their common edge.
- **Mechanism over whack-a-mole.** A refusal is a test case. Find the stage
  and decision that produced it (`diag.py refusal`), fix the authority,
  and add the case to a suite.
- **Fixture first.** Before changing behavior, write a test that reproduces
  it on real geometry and loads in plain `cargo test`. Run the narrow tests
  at every step.
- **Code comments** describe the code. Don't put doc paths, member names,
  build tags or histories of past failures in them.

## Contributing

- Branch from `main` and open a PR. Each commit says what changed, why,
  and the test evidence (suite, before → after).
- Kernel changes, including `vendor/truck/**`, are welcome by PR under the
  rules above. Each PR includes:
  - fmt and check results;
  - the affected crates' tests against the baselines above;
  - the adversarial suite most relevant to the change, before and after;
  - BRepBench cases if the change touches facts or features.

## The renderer

`look` is a native GLB/STL/STEP screenshot executable optimized for time to
a usable image. Keep the hot path small. Do not add browser, GUI, plugin,
conversion, or general scene-framework dependencies unless a measured user
requirement needs them.

### Use look efficiently

For one render:

```console
look model.glb --view iso --output render.png --json
```

For one STEP render, use the same flags; the STEP boundary representation is
tessellated on load inside the binary:

```console
look core_xy.step --view iso --output render.png --json
```

For multiple views, prefer one atlas. `--resolution` is per tile:

```console
look model.glb --views front,right,top,iso --atlas 2 --resolution 512x512 --output views.png --json
```

For repeated inspection, persist once and reuse the returned session ID:

```console
look persist model.glb --material-mode source --ttl 600 --json
look render --session SESSION_ID --views front,right,iso --atlas 2 --output views.png --json
look inspect --session SESSION_ID --json
look close SESSION_ID --json
```

Use `technical` material mode when source textures are irrelevant. It skips
texture decode/upload and uses the compact vertex path. Use `source` when PBR
fidelity matters. Use `--preset f3d-match` only for F3D 3.5 compatibility.

Prefer `--json` and parse fields rather than human output. Inspect geometry with
`look inspect MODEL --json`; this command does not initialize the GPU and uses a
validated metadata cache on repeated calls.

### Repository invariants

- CLI name, crate, executable, environment variables, cache paths, and docs use
  `look` consistently.
- CLI flags and YAML fields map to the same normalized configuration types.
- One-shot and session rendering use the same scene compiler and renderer.
- Bounds fitting, named views, traversal, lighting presets, and atlas tile order
  remain deterministic.
- Technical mode must not decode or upload source textures.
- Repeated views must reuse parsed scenes, pipelines, GPU buffers, and targets.
- Unknown YAML fields fail validation.
- Errors returned to agents should remain nonzero and machine-readable where a
  command exposes `--json`.

### Verification

Run before committing:

```console
cargo fmt --all -- --check
cargo check --locked --all-targets
cargo test --locked --all-targets
```

On a machine with a native GPU, also run the ignored tests serially because the
session test mutates process cache state:

```console
cargo test --release --test gpu_smoke -- --ignored --nocapture --test-threads=1
```

Do not update golden images or performance claims solely to make a test pass.
First explain changes in framing, color, alpha, output dimensions, or adapter.

### Build modes: fast inner loop vs authoritative release

There are two build modes and they answer different questions.

**Fast inner loop** for edit-rebuild-run cycles. Uses the `quick` profile, which
keeps dev semantics/assertions, optimizes at `opt-level = 2`, disables LTO, uses
`codegen-units = 256`, and turns on incremental compilation. Artifacts land in
`target/quick/`, separate from release.

```console
cargo qcheck                      # check --profile quick --locked
cargo qbuild                      # build --profile quick --locked
cargo qtest                       # test --profile quick --tests --locked
cargo test --profile quick --lib <filter> --locked   # narrow kernel test
```

`qtest` uses `--tests`, so it does not compile the `examples/` probe collection
on every dev-test run.

**Authoritative release** for measured performance and regression work. Its
profile (`lto="thin"`, `codegen-units=1`) is fixed; never weaken it.

```console
cargo build --release --locked
```

`target/quick/look.exe` must never be used for recorded performance numbers.
Quick runtime is not comparable to release runtime; the two artifact paths make
a mix-up visible, but only if you keep pointing scripts at `target/release/`.

### Performance work

Benchmark release builds. Retain raw samples and the hardware fingerprint from
`look doctor --json`. Fresh-process and resident-session measurements answer
different questions and must not be combined.

When comparing F3D, include `--no-config`, make camera/resolution/background and
effects explicit, alternate launch order, and compare output fidelity. When
comparing Three.js, verify the resolved WebGL/WebGPU backend and whether adapter
identity is actually observable.

Use physical recorded hardware for published latency claims. Hosted virtual,
partitioned, and software GPUs provide correctness evidence only. See
`docs/BENCHMARKS.md` and `docs/CROSS_PLATFORM_TESTING.md`.

Optimize from timings and Amdahl's law. Validate any low-level change end to
end rather than assuming fewer API calls improve wall time.

### Releases

The release workflow builds Linux, Windows, and macOS packages on x64 and ARM64,
runs tests and packaged-binary smoke checks, and emits SHA-256 files. Do not tag
a release until the branch CI and a manual release-matrix run pass. Keep install
asset names synchronized with `install.sh` and `install.ps1`.

Do not publish benchmark numbers from GitHub-hosted GPU runners. Do not change
repository visibility, create a public release, or add signing credentials
without explicit owner approval.
