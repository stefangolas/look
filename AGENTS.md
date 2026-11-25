# Agent guide

Machine- and session-specific guidance lives in `AGENTS.local.md`
(untracked). Read it if present; it never overrides the invariants here.

## Product boundary

`look` is a native GLB/STL screenshot executable optimized for time to a usable
image. Keep the hot path small. Do not add browser, GUI, plugin, conversion, or
general scene-framework dependencies unless a measured user requirement needs
them.

## Kernel program law

Kernel code changes through the packet / worker / `verify.py` loop (see
`loop/ORCHESTRATOR.md`), and `vendor/truck/**` is off-limits to direct editing,
**except** under an active in-session exception (below). The pyo3 binding
translation over the stabilized facade is booked and deferred
behind the CG core. The active kernel program is
`docs/CSG_REALIZATION_BUILD_SPEC.md` (governing theory:
`docs/CONSTRUCTIVE_GEOMETRY_KERNEL_SPEC_V2.md`). Its active line is §16,
*graded realization* (2026-10-27): the G packets that take the monocoque to a
render. It is followed by
`docs/KERNEL_PARSIMONY_BUILD_SPEC.md`. `docs/MARKDOWN_AUDIT.md` says which
other docs are current; a doc whose header carries a **Historical** banner
is not. Current program status lives in `loop/STATE.md` — never in this file.

### Build first, certify as coverage (owner directive, 2026-10-28)

Construction is never gated on certification. Every kernel decision carries
a grade — `Certified`, `Snapped { eta <= tau_in }`, or `FloatDecided` — and
construction proceeds on the best grade available
(`docs/CSG_REALIZATION_BUILD_SPEC.md` §16). Using a tolerance with a
recorded grade is allowed and expected; reporting anything as more certain
than its grade is forbidden. Progress is measured by production rows
constructing and rendering, not by certification metrics. If no row has
advanced a stage in 4 landed packets or 3 days, stop and write a stall
review for the owner before dispatching more work
(`loop/ORCHESTRATOR.md`, "Directive: build first, certify as coverage").

### In-session kernel edits (owner-authorized exception, 2026-10-09)

Design-heavy, cross-crate or exploratory kernel work may be done directly in an
interactive session instead of through packets, when `loop/IN_SESSION_EDITS`
exists. That file is the setting. It names the program, the branch, and the
`scope:` paths that may be edited directly. While it exists, the dispatcher
holds every packet whose write set overlaps the scope. Only the owner creates
it, changes its scope, or revokes it (delete the file to end the exception).
Inside the scope:

- **Branch.** Work on the branch the file names, cut from
  `integration/kernel-bg`. Never commit to `main`. Commit each working step,
  with what changed, why, and the test evidence in the message.
- **Real geometry first, tests continuously.** Before changing behavior,
  build a real-geometry fixture (e.g. a dumped monocoque patch pair) that a
  plain `cargo test` loads. Run the narrow tests on every step with the
  `quick` profile. Never batch testing to the end.
- **Merge bar.** Before merging into `integration/kernel-bg`:
  - `cargo fmt --all -- --check`
  - `cargo check --locked --all-targets`
  - the affected crates' tests
  - a real-row census at each milestone (cut constructed, chaining,
    fuses), with the result recorded in `loop/STATE.md`
  - the GPU smoke test when rendering paths change
- **House rules still hold.** Never loosen a gate to get green. Do not
  update golden images or performance claims to pass. Keep
  `truck_base::evidence` frozen; add new vocabulary in an evidence-layer
  crate. Use `target/release/` only for recorded performance numbers.
- **Stay in scope.** An edit outside `scope:` goes through a packet, or
  through an owner-approved scope change recorded in STATE.
- **Leave a record.** Each session appends a STATE entry: what changed, the
  commit SHAs, the outcome check, and what is next. Mechanical, repeatable
  follow-ons (porting a proven pattern across many sites, adding similar
  carriers) go back to packets.

## Use look efficiently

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

## Repository invariants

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

## Verification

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

## Debugging a kernel refusal

Start with the decision log, not with ad hoc traces:

```console
python mem.py EXE MEMBER LOOK_DIAG=1       # in loop/scripts/session
python diag.py refusal work/MEMBER.EXE.diag.jsonl
python diag.py id LOG 0x1b9                # one id across every stage
python diag.py bins LOG                    # gap per rule, in units of scale
```

`LOOK_DIAG=<path>` writes one JSON record per identity / incidence decision,
provenance note, R3 unpaired cell, R6 bad edge and R6 repair merge, with the
gap compared, the bound it was compared against and readable id names
(`seed 0x1b9`, `vertex L9:0x90`). A refusal record's ids lead straight to the
decisions that named, listed and placed them. A constructed result whose
witness shows `r6.subtolerance_vertex_merged` went through the tau_in repair:
check its volume before calling it fixed. New decision sites log through
`boolean::dlog::record(..)` rather than `eprintln!`.

## Build modes: fast inner loop vs authoritative release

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

## Performance work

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

## Releases

The release workflow builds Linux, Windows, and macOS packages on x64 and ARM64,
runs tests and packaged-binary smoke checks, and emits SHA-256 files. Do not tag
a release until the branch CI and a manual release-matrix run pass. Keep install
asset names synchronized with `install.sh` and `install.ps1`.

Do not publish benchmark numbers from GitHub-hosted GPU runners. Do not change
repository visibility, create a public release, or add signing credentials
without explicit owner approval.
