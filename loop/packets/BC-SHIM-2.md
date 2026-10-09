# WORK PACKET BC-SHIM-2 - the harness shim: C4 census verdict vocabulary, the real-task fixture dump tooling, the never-refuse trace mode, and PYTHONPATH pyd staging (Python only; zero Rust)

Status: **READY** (authored 2026-10-09 at HEAD 6bc36567). Class: harness
contract freeze. Governing spec: `docs/BOOLEAN_CONSTRUCTION_BUILD_SPEC.md`
s4/s5 (C4) and s10 (operational notes); wave plan
`docs/BOOLEAN_CONSTRUCTION_PACKET_SET.md` s3 (BC-SHIM-2 section). This
packet pre-makes every judgement; the one named judgement you own is
listed under "Decisions already made".

## Why this packet exists

The overnight waves need (a) a census that can report the NEW verdict
vocabulary - in particular `not_built`, which today would let a "green"
boolean row ship as the uncut skin (verified 2026-10-09: the kernel's
`append_node_mesh` emits the base operand's mesh for any Boolean node) -
and (b) real-geometry fixtures so wave workers measure on real data
without a pyd. Today's census knows only constructed/refused/ceiling/
nondeterministic, and the decisive-2 run demonstrated the pyd-staging and
dump-attribution traps recorded in the spec s10.

## Part A - the C4 verdict vocabulary (census_row_driver.py)

Replace the verdict derivation (currently: ceiling / refused /
nondeterministic / constructed / facts_mismatch) with, in this order:

1. `ceiling` (unchanged), `nondeterministic` (unchanged),
2. `refused` - payload GAINS `property` + `where` fields parsed from the
   door refusal when present (the door already surfaces
   `client_site`/`payload`; pass them through under
   `refusal_property`/`refusal_where`, absent-ok),
3. `not_built` - NEW: the run was ok=true (or produced an STL) AND the
   result mesh equals an operand's mesh. Equality test: sha256 of the
   result STL vs sha256 of each operand mesh the door exports for the
   same run - see Part B; if operand meshes were not exported, compare
   vertex-count-then-byte hash of the result STL against the fixtures'
   operand hashes recorded in the run record. The comparison result and
   both hashes go in the run record (`not_built_check`).
4. `constructed_with_notes` - ok=true, not_built=false, AND the door's
   ledger payload (when the kernel provides one) contains any
   float-decided P2 decisions or snapped decisions: the notes ride the
   run record verbatim (`ledger_notes`).
5. `constructed` - ok=true, not_built=false, no notes.
6. `facts_mismatch` (unchanged semantics, composed after 5).

STABLE COUNTERS: add the new keys (`not_built_check`, `ledger_notes`) to
the stable-counters exclusion list so the determinism bar does not
compare wall-clock/notes payload (the TIMERS-1 trap: an unexcluded new
key fails every determinism check).

## Part B - the fixture dump tooling

New flag on the door path (env-gated, `LOOK_DUMP_FIXTURES=<dir>`): when
set, after a successful build the door writes into <dir>:
- `operands/` - one STL (or the existing export) per top-level operand
  of the row's first boolean op, with a manifest mapping operand name ->
  file -> sha256;
- `result.stl` - the row's own export, with its sha256;
- `fixture.json` - schema `bc_fixture_row.v1`:
  `{schema, row, head, pyd_sha256, operands:[{name, file, sha256}],
    result:{file, sha256}}`.
The consumer contract (BC-050/BC-060 tests, and the census not_built
check) reads ONLY this manifest - never directory listings.
- ALSO: a `--dump-fixture-patches` mode for the two mono operand patch
  sets (skin, cavity sections) emitted as JSON patch data (the
  `VolumeRow` serde form the kernel already uses), widest mirror-pair
  patches first - this is the file format `bc_fixture.v1` from
  BC-SHIM-1's kit for the REAL geometry side. If the kernel-side dump
  hook for patch data does not exist yet, emit what the door can reach
  WITHOUT kernel changes (the sections' control points via the alias
  layer) and record the limitation in RESULT notes - DO NOT edit Rust in
  this packet.

## Part C - the never-refuse trace mode (used by BC-010)

Env-gated (`LOOK_NEVER_REFUSE=1`): the door's alias layer records every
refusal as a trace event and CONTINUES (each refused op yields a typed
skip marker in the run record: verb, carrier, phase, refusal code,
client site). The run record gains `op_trace: [...]` and the final
verdict stays whatever the geometry produced. This is OBSERVATION ONLY:
nothing in the kernel changes; the door's existing refusal path is
wrapped, not replaced, and the flag defaults to off (byte-identical when
unset).

## Part D - PYTHONPATH pyd staging as the driver default

census_row_driver.py already stages the fresh pyd on PYTHONPATH for its
door runs (verified). Generalize: extract that staging into a helper and
make the DIRECT door invocation path (any run this driver makes) use it;
document at the call site why PATH-prepend alone is wrong (the stdlib
dir's stale Sep-16 pyd wins; spec s10 trap). Add a startup assertion:
log `sys.modules['truck123d'].__file__` (or post-import check) into the
run record so a stale-pyd run is diagnosable from the record alone.

## House rules

Python only. Do not touch any `.rs` file. Do not touch the kernel. The
census driver's CLI stays backward compatible (existing flags keep their
meaning; new flags are opt-in). Results at the WORKTREE ROOT as
`RESULT.json`, status "done", notes listing the new flags, the schema
versions, and the one judgement you exercised. COMMIT BEFORE writing
RESULT.json.

## Decisions already made (do not relitigate)

1. Verdict names are exactly: `constructed`, `constructed_with_notes`,
   `not_built`, `refused`, `ceiling`, `nondeterministic`,
   `facts_mismatch` (snake_case in the JSON record; C4 spells them with
   hyphens in prose - the JSON spelling above is the contract).
2. `not_built` compares hashes, not geometry: cheap, deterministic,
   catches the exact verified failure (result == operand mesh).
3. The never-refuse mode is door-side wrapping, NOT a kernel change;
   refusals still refuse under normal operation.
4. THE ONE JUDGEMENT YOU OWN (record in RESULT notes): where the
   operand-manifest export hooks live inside door.py's export path so
   both the OCC and truck engines emit operands without changing any
   existing export byte-identity when the flag is unset.

## Done-when

1. `python -m py_compile loop/scripts/census_row_driver.py corpus/ttc/door.py`
   green.
2. A unit-smoke run (committed as
   `loop/scripts/test_bc_shim2_verdicts.py`, plain `unittest`): the
   verdict derivation covered for each class incl. `not_built` (a
   synthetic run record whose result hash equals an operand hash) and
   `constructed_with_notes`; stable-counters exclusions proven to ignore
   the new keys.
3. One real smoke: run the driver against a row with
   `LOOK_DUMP_FIXTURES` set (use `falcon_heavy/nozzle_assembly` - it is
   canonical and fast) and file the emitted fixture dir under
   `probe_out/bc_shim2_smoke/`. The run record must contain the
   truck123d module path assertion.
4. RESULT.json at the WORKTREE ROOT, status "done". COMMIT FIRST.

```yaml
id:          BC-SHIM-2
contract:    [BC-SHIM-2]
class:       survey
crates:      []
needs:       []
depends_on:  []
write_allow:
  - loop/scripts/census_row_driver.py
  - loop/scripts/test_bc_shim2_verdicts.py
  - corpus/ttc/door.py
  - probe_out/bc_shim2_smoke/**
  - loop/results/BC-SHIM-2.json
read_allow:
  - docs/BOOLEAN_CONSTRUCTION_BUILD_SPEC.md
  - docs/BOOLEAN_CONSTRUCTION_PACKET_SET.md
  - corpus/ttc/MANIFEST.json
tests_required: [loop/scripts/test_bc_shim2_verdicts.py]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'def stable_counters' loop/scripts/census_row_driver.py"}
  - {id: A2, min: 1, cmd: "grep -cE 'def probe_row' loop/scripts/census_row_driver.py"}
  - {id: A3, min: 1, cmd: "grep -cE 'TRUCK_DOOR_VERSION = ' corpus/ttc/door.py"}
  - {id: A4, min: 1, cmd: "grep -cE 'PYTHONPATH' loop/scripts/census_row_driver.py"}
  - {id: A5, min: 1, cmd: "grep -cE 'falcon_heavy/nozzle_assembly' corpus/ttc/MANIFEST.json"}
budget:      {turns: 16, ctx_tokens: 80000}
```
