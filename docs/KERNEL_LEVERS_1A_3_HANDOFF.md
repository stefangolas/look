# Compact conic carriers and R1 loft cap construction

## Worktree and implementation

The active worktree is `loop/slots/10/wt` on `session/cover-domain`. Lever #3
is in `e94f0b455c4edc4279ac87db015578044caf1c51`, based on `7157bbaf`.
Lever #1a is in `d9f120e3`.
The R1 optimization caches diagonal crossing checks and triangle quality, avoids constructing
rational surfaces for affine interior cap triangles, and samples the curved
cap charts with a projected Bernstein evaluator. Its commit message mixes
quick and release profiles, so the quoted timing ratios are historical.

Lever #1a uses polygon caps for eligible planar prisms and rational quadratic
quarter charts for eligible cylinders, truncated cones and circular or
elliptical extrusions. The compact disk uses a central panel and four curved
sectors. Angular subdivisions still provide topology around each rim. General
revolutions fall back to the faceted path. `LOOK_CONIC_LATHE=1` opts in to the
experimental general conic path and `LOOK_NO_CONIC_LATHE=1` overrides it.
The scoped A/B switches include `LOOK_NO_CONIC_CARRIERS`,
`LOOK_NO_CONIC_CYL`, `LOOK_NO_CONIC_PRISM` and `LOOK_EARCLIP_CAPS`.
Pole-bearing surfaces continue to use the faceted representation.

R6 keeps UV polygons on eligible netted faces. The nested leaf upgrade carries
the available UV loop, carrier identity and span domain into the next Boolean.
The chord fallback samples a line in model space and inverts the samples on
both charts when a single UV chord exceeds the input tolerance. Its sampled
error remains floating evidence. A foreign run borrows the recorded edge
samples and vertex identities of consecutive authored edges. Each staged
run still has to project onto the receiving carrier copies. A shared authored
vertex supplies the join and ambiguous edge transitions supply no new join.
The co-surface T-junction pass shares a host chart and retains its model-gap
check before inserting a partner endpoint. The coincident-run pass also
uses same-support tags with its existing shared endpoint and bidirectional
UV checks. An intermediate build restricted that pass to planar tags.
The m017 A/B replay isolated 22 inherited run removals missing from that
build. Their normalized UV gaps ranged from 0.000216 to 0.002119. That
build retained the runs and refused R6 with `AssemblyNonManifold`.

## Recovered evidence

The Antigravity scratch folder is
`C:/Users/stefa/.gemini/antigravity-cli/brain/506da482-222f-4e5b-8950-8d2ff6fd0e3a/scratch`.
`quick_55_no_lathe` has all 55 pre-fix rows and records the drivetrain R6
`AssemblyNonManifold` refusal. `dt_items` has all 37 successful individual
members. No post-fix full-row or post-fix release run was present. The
pre-change release baseline is `rel_wave2_fixed_1t` and the recovered smooth
OCCT volume references are in `occt_1t_v2/_summary.json`.

New raw data and reproducibility scripts are under
`C:/Users/stefa/look/target/session_fast/resume`. `drivetrain-inherited.json`
records the immediate replay of the inherited quick executable. The row
constructed at FloatDecided at best. It emitted 37 measured members,
104 edge-connected shells, 8,589 B-rep faces, and 279,102 triangles with
zero degenerate faces. Its volume was 41,647,896.34 mm³, versus
41,760,939.87 mm³ and 20,939 faces in the pre-change release reference.
The recovered OCCT volume was 41,356,643.68 mm³. R2, R3, R4 and R6 took
16.69, 387.50, 27.65 and 6.47 seconds respectively in the quick replay.
These are diagnostic timings. The R6 closed-orientable-shell gate ran
during construction. The extended sweep also independently counts
bad boundary edge uses.

The inherited implementation constructed all 55 rows with
`LOOK_NO_CONIC_LATHE=1`. The complete per-row table is `rows.csv`, with
raw quick JSON in `quick/` and the separate drivetrain replay above.
The committed implementation also constructed all 55 rows with all
`LOOK_*` flags cleared apart from the thread controls. The raw result
directory is `quick-resumed/`. Its face counts, component counts and
faceted volumes exactly match the inherited quick result for every row.
The independent edge-use check found zero invalid boundary edges,
with every grouped member measured. The committed drivetrain quick
replay took 341.74 seconds inside realization and 4.88 seconds indexing
the output triangles. R1, R2, R3, R4 and R6 took 0.27, 17.72, 294.66,
20.44 and 5.80 seconds respectively, with 0.07 seconds of fixture parsing.
The harness distinguishes topology face counts from triangle counts,
and reports construction, parsing, process wall time, and indexed
boundary tessellation separately. A grouped row aggregates its member
boundaries and retains their individual measurements.

| Inherited quick row | Constructed | Baseline → compact B-rep faces | Faceted volume vs baseline | Faceted volume vs OCCT |
| --- | --- | ---: | ---: | ---: |
| `f1/monocoque` | yes | 167 → 167 | 0.000% | −0.318% |
| `f1/drivetrain` | yes | 20,939 → 8,589 | −0.271% | +0.704% |
| `f1/corner_fl` | yes | 13,243 → 9,685 | 0.000% | −0.274% |
| `f1/suspension_front` | yes | 16,500 → 11,060 | −0.029% | +0.368% |
| `hypercar/brakes` | yes | 49,564 → 17,512 | +0.136% | −0.145% |
| `hypercar/suspension_front` | yes | 54,956 → 34,468 | +0.042% | +0.146% |
| `hypercar/wheels` | yes | 97,120 → 96,960 | 0.000% | −0.894% |

The monocoque sweep uses the captured skin-minus-cavity fixture. Its
607,057,937.25 mm³ matches the LOOK baseline and falls 0.318% below the
608,993,432.70 mm³ OCCT cut reference in
`loop/references/f1_monocoque_cut.json`. The manifest entry adds the
cockpit surround, roll structure and pickups, which explains why its
volume gives a different comparison. Hypercar body moved −0.326% from the LOOK
baseline and is −2.196% against OCCT. Steering rack and hinge moved +1.064%
and +0.775% from their LOOK baselines, closer to their OCCT references.

The two rear wheelhouse liners account for roughly two-thirds of the
body row's faceted-volume shift. In recorded body member 19 (rear left),
the compact run reduces B-rep faces from 53 to 18. It measures
10,570,155.68 mm³ faceted and 10,935,317.22 mm³ by a fully accounted
surface survey. The faceted-carrier A/B run measures 10,875,220.48 mm³ by
its surface survey. The matching OCCT liner is 10,968,560.98 mm³. The
compact mesh is 3.63% below OCCT there, while the compact surface result
is 0.30% below OCCT. The samples are in `fixture-check/body-m19-*.json`
and `occt-body-liners.jsonl`.

## Geometry checks and remaining coverage

The recorded drivetrain m022 member contains cylinders and conical
frusta. Its OCCT B-rep is valid and measures 440,044.3236618003 mm³. With
`LOOK_SURVEY=1 LOOK_SURFACE_VOLUME=1`, LOOK integrates 440,044.32366183616 mm³
with zero unmapped or unverified faces and zero open integrated edges.
The indexed boundary tessellation measures 433,074.8848517236 mm³, 1.58%
below the smooth result. The previous faceted expectation was
437,637.84044901596 mm³. The two measures answer different questions.
The isolated Group[20] coaxial union also constructs, with a valid
independent OCCT reference of 488,879.9879859272 mm³ and a LOOK faceted
volume of 486,085.4726792366 mm³.
LOOK's smooth survey on Group[20] gives 488,879.98798589833 mm³. The
recorded `corner_fl_m009` member likewise integrates to 73,710.8218644233 mm³
versus 73,710.82186444012 mm³ in OCCT. Both surveys accounted for every
face and integrated edge. `occt_fixtures.py` is the independent reference
builder. `fixture-check/` contains the survey inputs and full outputs.

The airbox m000 pinned faceted-volume check also fails on the recovered
pre-change release executable. The current fixture constructs, but its
surface survey has 1,433 unverified contributions and two unmapped faces.
That survey does not establish smooth-volume parity for the fixture.

The OCCT worker uses absolute linear deflection
`max(diag * 2e-4, 0.01)`, angular tolerance 0.5 radians and
`inParallel=False`. It also forces the build123d Boolean parallel settings
off. It times one mesher constructor call, which performs the meshing.
The LOOK sweep triangulates the assembled indexed boundary at its
existing sample density. The sweep exposes no matched linear and angular
deflection control. Record the measured timings and triangle counts
alongside this mesh-quality difference before interpreting a speed ratio.

## Serial release and OCCT measurements

The first release build, called `release-inherited/` in the artifacts,
includes the compact families and the timing harness. Its shapeops
compilation began before the two additional incidence guards. Its
single-threaded sweep constructed all 55 rows with zero invalid
boundary edges. Face counts, component counts, faceted volumes and
triangle counts match the committed quick run exactly on all 55 rows.
The release rebuild of `d9f120e3` uses `release/`.

| Row | LOOK release realization (s) | LOOK index tessellation (s) | LOOK mesh triangles | OCCT construction (s) | OCCT mesher (s) | OCCT mesh triangles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `f1/monocoque` | 0.216 | 0.023 | 10,690 | 105.427 | 24.990 | 89,472 |
| `f1/drivetrain` | 130.667 | 2.853 | 279,102 | watchdog | — | — |
| `f1/corner_fl` | 12.452 | 0.958 | 119,334 | 212.506 | 43.870 | 260,026 |
| `hypercar/brakes` | 13.327 | 5.393 | 415,404 | pending | pending | pending |
| `hypercar/suspension_front` | 2.040 | 0.298 | 215,406 | pending | pending | pending |
| `hypercar/wheels` | 0.722 | 0.043 | 209,072 | 289.349 | 41.337 | 140,610 |

LOOK realization includes its internal R7 and R8 observers. The indexed
tessellation column measures generation of all output triangles after
realization. OCCT's mesher column starts after its bounding box and
deflection calculation. Raw files separate parsing or imports,
mesh preparation, measurement, and entire process wall time.

Archived and fresh machine conditions differ. For example, release
drivetrain R3 was 23.36 seconds in the archive, 270.25 seconds in a fresh
replay of the same baseline executable, and 107.30 seconds in the first
compact release. R3 is the largest stage in all three runs. In the
first compact release, hypercar body, brakes, corner_fl and F1 front
suspension also spend most realization time in R3. The face reduction
alone gives no timing conclusion.

## Reproduction

Run Cargo from the active worktree. Set `CARGO_TARGET_DIR` to
`C:/Users/stefa/look/target/session_fast` for the quick build. If the
Windows test loader reports `STATUS_DLL_NOT_FOUND`, put the linked Python
runtime directory on `PATH`. The new local unit executable links
`python314.dll`. Run the OCCT scripts under Python 3.13 with build123d and
OCP installed. Set `XDG_CACHE_HOME` to a writable workspace directory
for the OCCT Python process.

```powershell
cargo test --profile quick --locked -p truck123d --lib realize::leaf
cargo test --profile quick --locked -p truck-shapeops --lib boolean
$env:LOOK_SURVEY = '1'
$env:LOOK_SURFACE_VOLUME = '1'
cargo test --profile quick --locked -p truck123d --test sweep_row -- --test-threads=1
Remove-Item Env:LOOK_SURVEY, Env:LOOK_SURFACE_VOLUME
cargo fmt --all -- --check
cargo check --locked --all-targets
```

Build the sweep executable with `cargo test --profile quick --locked -p
truck123d --test sweep_row --no-run` for the census and with
`cargo test --release --locked -p truck123d --test sweep_row --no-run`
for performance measurements. From the artifact directory, invoke
`py -3.14 resume_look.py SWEEP_EXE OUTPUT_DIR`. Use
`--disable-lathe` to replay older binaries with the general lathe fallback.
Use `py -3.13 resume_occt.py OUTPUT_DIR` for the OCCT build and mesh samples.
`summarize.py` emits the row table. Keep raw build diagnostics and timeouts
alongside successful samples.

## Validation checkpoints

- The inherited quick leaf run passed 50 tests and failed five. The archived
  `7157bbaf` source reproduced those five among its 11 failures. The logs
  are `leaf-results.log` and `baseline-leaf.log`.
- The first attempted latest quick replay linked baseline libraries after the
  archive build shared the target directory. Exclude `quick-latest/` and that
  replay's fixture samples from the evidence. The retry in `quick-verified/`
  still lacked the new default-carrier binary marker. The clean fingerprint
  rebuild uses `quick-clean/` and checks the marker before running. Keep
  baseline and active build output directories separate on a future replay.
- The clean build passed the new coaxial assembly regression and the
  m022 and corner_fl m009 surface checks against the recorded OCCT values.
  Its leaf suite matched the inherited result of 50 passed and five
  known baseline failures. The m017 follow-up constructs with 327 faces,
  two shells and zero invalid boundary edges. The committed integration
  suite passed 10, failed the pre-change airbox assertion, and ignored
  the sweep entry point. The independently surveyed conic and nested
  assembly regressions passed on the committed code.
- `cargo check --locked --all-targets` and
  `cargo test --locked --all-targets` passed. The formatting check also
  reports drift in the committed `loft.rs`, `observe/mesh.rs`, and
  `carrier_bspline.rs`. Those files are outside the resumed code diff.
- The quick shapeops Boolean suite passed 373 tests and failed five.
  The new UV chord coverage test passed. Outstanding failures concern
  the dispatch source lint, two trace seed-degree tests, the bitwise
  presearch projection test, and the grade census. See `shapeops-final.log`.
- The fresh pre-change release drivetrain replay took 310.97 seconds
  process wall time, compared with 29.51 seconds in the recovered run.
  Treat the archive as a geometry reference and keep its elapsed time
  distinct from this session's samples.
- The new serial OCCT drivetrain run reached its 600-second watchdog.
  The wheels run completed and meshed all 920 OCCT faces into 140,610
  triangles. Its measured model build and mesher call took 289.35 and
  41.34 seconds, respectively, under the concurrent verification load.
- The matched OCCT monocoque cut meshed all six B-rep faces into 89,472
  triangles at 0.57152 mm linear deflection. The build and mesher call
  took 105.43 and 24.99 seconds. The build added 5.20 seconds to set up
  meshing. The indexed LOOK sweep has 10,690 triangles for this cut.

## Analytic carrier follow-up

`carrier_analytic.rs` is reachable through `carrier_for_family`, including
the mixed-leaf analytic inversion path. Its chart evaluation, jet,
enclosure, and planar-pair inversion are live dispatch functions. The
inversion can also consume existing certified charts, and returns a
typed uncertifiable outcome for unsupported curved pairs. The compact
conic faces use the net-backed float path. Curved-pair analytic SSI is
therefore disconnected from this optimization, while legacy analytic
dispatch remains necessary. This review did not establish any removable
dead code in the module.
