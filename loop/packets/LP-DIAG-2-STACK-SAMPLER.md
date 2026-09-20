# WORK PACKET LP-DIAG-2-STACK-SAMPLER — the evergreen native stack-sampling profiler for door runs

Rung 2 of the diagnostics ladder (docs/DIAGNOSTICS.md). Rung 0
(`LOOK_DOOR_STACKDUMP`, faulthandler at ceiling) answers only "which Python
stage was live at death" - a native pyd call appears as one opaque frame.
Rung 1 (LP-DIAG-1-STAGE-COUNTERS) gives exact per-stage walls. This packet
adds the tool for the question those cannot answer: **which Rust function is
burning CPU INSIDE a stage**, sampled over the run's lifetime, with zero
probe-side dependencies at analysis time.

Design: a self-walking dbghelp sampler. When `LOOK_STACK_SAMPLE=<path>` is
set (optional `LOOK_STACK_SAMPLE_INTERVAL_MS`, default 50), the pyd spawns a
detached sampler thread at the start of the door-facing entry (`bd_stl` /
census entry) that, on an interval: opens the compute thread handle,
`SuspendThread` -> `GetThreadContext` -> `StackWalk64` ->
`SymFromAddr` symbolication (PDB path from the loaded module) ->
`ResumeThread`, and appends one timestamped stack (frame module!symbol
lines) to the sample file. At process exit the guard writes a summary
section: leaf-frame histogram (module!symbol -> sample count) so the hot
leaf is a grep, not an analysis project.

Scope guard: ~400-600 production LOC including the doc section.

```yaml
id:          LP-DIAG-2-STACK-SAMPLER
contract:    [LP-DIAG-2-STACK-SAMPLER]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  []
write_allow:
  - truck123d/src/diagnostics.rs
  - truck123d/src/lib.rs
  - truck123d/Cargo.toml
  - Cargo.lock
  - truck123d/tests/lp_diag_2_stack_sampler.rs
read_allow:
  - docs/DIAGNOSTICS.md
  - loop/scripts/census_row_driver.py
tests_required: [truck123d/tests/lp_diag_2_stack_sampler.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'LOOK_DOOR_TIMEOUT' corpus/ttc/door.py"}
  - {id: A2, min: 1, cmd: "grep -cE 'windows-sys' Cargo.lock"}
  - {id: A3, min: 1, cmd: "grep -cE 'LOOK_DOOR_STACKDUMP' loop/scripts/census_row_driver.py"}
budget:      {turns: 35, ctx_tokens: 110000}
```

## Pre-made judgements

1.  **windows-sys with dbghelp features is the dependency.** `backtrace` is
    NOT in the tree and its current-thread-only capture cannot sample the
    busy thread; the crate is not added. `windows-sys` is already in
    Cargo.lock transitively - declare it as a direct truck123d dependency
    with only the needed features (`Win32_System_Threading`,
    `Win32_System_Diagnostics_Debug`, `Win32_Foundation`,
    `Win32_System_Kernel`). AMENDED 2026-09-19 (orchestrator, per the
    slot-7 r1 STOP): the suspend-walk-resume design requires
    `GetThreadContext` and the x86_64 `CONTEXT` type, which are gated
    behind `Win32_System_Kernel` - the r1 run stopped `api_unavailable`
    on exactly that omission. No other new dependency is permitted; if a
    needed API is unavailable behind those features, STOP and record.
2.  **Sampler thread is lazily started and always joined.** The guard is
    RAII on the door-facing entry; without the env var the cost is one
    atomic load (zero behavioral surface). The sampler NEVER suspends a
    thread it did not record at start, never holds the GIL, and is stopped
    by a flag + join before the entry returns so no sample write races
    process exit.
3.  **Dirty-stack honesty.** Suspend-walk-resume on Windows yields a
    consistent stack for the suspended thread; a walk that fails or
    truncates (deep recursion past MAX_FRAMES=128) records
    `<truncated>`/`<walk-failed>` markers rather than fabricating frames.
    Symbolication failures record module + RVA. The summary histogram uses
    the same symbol strings as the per-sample lines.
4.  **Output shape is stable and greppable**: one sample per block,
    `== sample ts=<micros> thread=<tid>` then `frame <n> <module!symbol>`
    lines; summary section `== summary` then `count <module!symbol>` lines
    sorted by count descending. The file is the deliverable; no other
    consumer is wired in this packet (driver integration is a follow-up
    once the format is proven).
5.  **Release-profile correctness is the acceptance bar**: the sampler must
    be exercised on a release-profile test (the door pyd is release-built);
    a dev-only proof is a SPEC_GAP. PDB availability for symbolication: the
    test records whether symbols resolved (the CI/reviewer machine may lack
    pdbs for vendored crates - the test asserts the FRAME COUNT and the
    summary mechanism, asserting symbolic names only when the pdb of the
    test binary itself is present).
6.  **H-1 policy**: unsafe blocks are confined to the dbghelp interop
    module, each with a SAFETY comment naming its invariant (valid handle,
    suspended thread, static context). No unwrap/expect outside tests.

## Done-when

1. `cargo fmt --all -- --check` exit 0; `cargo check -p truck123d --locked
   --all-targets` green; `cargo check --locked` (workspace, the Cargo.lock
   change must leave the workspace resolvable).
2. New suite green on BOTH profiles including a release-profile sampler
   test: spawning a busy compute thread under the guard produces a sample
   file with >= 3 samples, frames belonging to the busy thread, and a
   non-empty summary; the guard-without-env-var path costs no thread.
3. Existing suites green unmodified.
4. clippy clean on the diff.
5. `docs/DIAGNOSTICS.md` rung 2 section updated (env vars, output format,
   caveats: interval vs wall, symbolication requirements, dirty-stack
   markers) - the doc is part of the deliverable, not optional prose.
6. RESULT.json at the worktree root AFTER the code commit (COMMIT BEFORE
   RESULT).

## Stop conditions

- `anchor_mismatch`: any measured anchor below its min - STOP, record.
- `api_unavailable`: a required dbghelp API is not reachable behind the
  declared windows-sys features - STOP with the exact missing binding; do
  not add a second dependency crate.
- `gil_entanglement`: any design point requires holding or manipulating the
  GIL from the sampler - STOP (the sampler must be GIL-free by judgement 2).
- `scope_guard`: >600 production LOC - STOP and record.

## House rules

cargoq shim (the `cargo` on PATH IS the queue shim); H-3 same-line opt-outs
for float comparisons in tests; `vendor/truck/**` and `corpus/ttc/**`
untouched; RESULT.json at the worktree root, committed before writing it.
