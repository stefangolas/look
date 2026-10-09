# WORK PACKET BC-SHIM-2A - harness amendment: the never-refuse trace becomes an authoring-layer DRY-TRACE (record every op call; never execute a kernel boolean)

Status: **READY** (authored 2026-10-09). Class: harness amendment (BC-SHIM-2
follow-up). Governing spec: `docs/BOOLEAN_CONSTRUCTION_BUILD_SPEC.md` s6
(S1) and s10; wave plan s3 (BC-SHIM-2 section). This amendment exists
because BC-010 correctly STOPPED twice with a real finding: **the
never-refuse instrument is blind** - it traces ops at the refusal
boundary, but a row whose first boolean hangs in the volume funnel never
raises a refusal, so `op_trace` is empty and the gap-ledger denominator
is unreachable. Evidence: `packet/BC-010@d07584dd` + `40ad0894` (two
runs, both rows, zero trace events, ceiling-killed at the first boolean).

## The decision being frozen (do not relitigate)

**Op enumeration is an AUTHORING-LAYER fact, not a kernel outcome.** The
trace records every op invocation where it is CALLED (the alias layer in
`corpus/ttc/door.py`), before any kernel dispatch. In dry-trace mode
(`LOOK_DRY_TRACE=1` - RENAMED from LOOK_NEVER_REFUSE, which promised the
wrong thing) boolean/composition ops do not execute at all: they record
`{verb, operand_carriers (as declared types), chain_depth, call_site}`
and return a typed SKIP MARKER. Probes (`obox`, `is_valid_shape`,
`repair`, `volume`, `bbox`) record themselves and answer from the marker
(`is_valid_shape` -> True; `obox` -> a declared-zero box; `volume` ->
0.0). The rows run in seconds - no funnel, no ceiling, no kernel.

## Task

1. In `door.py`'s alias layer: a single `_trace_op(verb, args)` helper
   called at the TOP of every solid-producing/probe entry point
   (extrude/revolve/loft/sweep/cut/fuse/intersect/mirror/group +
   obox/is_valid_shape/repair/volume/bbox/validity). It appends
   `{verb, arg_types, call_depth, call_site_module}` to a module-local
   list. `arg_types` are DECLARED types (e.g. `["_Part(loft)",
   "_Part(loft)"]` or `["skip_marker", "_Part(loft)"]`), never
   geometry.
2. `LOOK_DRY_TRACE=1`: boolean verbs (cut/fuse/intersect and the
   operator forms `__sub__/__add__/__and__`) return a `_SkipMarker`
   (a typed singleton carrying the verb) instead of dispatching;
   constructive verbs (loft/extrude/...) still build (they are fast and
   the shapes feed later call structure) - BUT if a build exceeds 5 s,
   record it and continue anyway (the trace must complete).
   `_SkipMarker` answers probes as above and records any op that
   consumes it as `arg_types: ["skip_marker", ...]`.
3. `LOOK_NEVER_REFUSE=1` keeps its old meaning (wrapper records refusals
   and continues) for backward compatibility, but the census driver's
   BC-010 path sets `LOOK_DRY_TRACE=1`.
4. The driver flushes the trace into the run record as `op_trace` with
   per-row counts (`ops_total`, `booleans`, `compositions`, `probes`)
   and asserts non-empty when dry-trace is set (the blindness check
   that BC-010's stop condition names - if empty, the run FAILS the
   harness instead of returning an empty survey).
5. Tests (`loop/scripts/test_bc_shim2a_drytrace.py`, plain `unittest`):
   (i) a mini-script through the alias in dry-trace records every op
   including booleans downstream of markers; (ii) the trace survives
   `mirror_y` and `group` composition; (iii) `is_valid_shape(marker)` is
   True and recorded; (iv) with the env unset, byte-identical behavior
   (no trace, real kernel dispatch).

## House rules

Python only; no `.rs` files; the alias's non-trace behavior is
byte-identical when the env is unset. Results at the WORKTREE ROOT as
`RESULT.json`. COMMIT BEFORE writing RESULT.json.

## Decisions already made

1. The env var is RENAMED (`LOOK_DRY_TRACE`) - the old name described
   the mechanism's failure, not its function.
2. Constructive verbs still build in dry-trace (call structure needs
   real shapes downstream of lofts); only boolean verbs short-circuit.
3. THE ONE JUDGEMENT YOU OWN (record in RESULT notes): where exactly the
   `_trace_op` hooks sit in door.py's class hierarchy so every op is
   captured from ONE choke point (or the minimal set), without changing
   any non-trace behavior.

## Done-when

1. `python -m py_compile corpus/ttc/door.py loop/scripts/census_row_driver.py`
   green.
2. `python -m unittest loop/scripts/test_bc_shim2a_drytrace.py` green.
3. One real smoke: `f1/monocoque` through the census door with
   `LOOK_DRY_TRACE=1` completes in < 60 s with a non-empty `op_trace`
   whose booleans >= 3 (cut, fuse, hoop fuse) - filed under
   `probe_out/bc_shim2a_smoke/`.
4. RESULT.json at the WORKTREE ROOT, status "done". COMMIT FIRST.

```yaml
id:          BC-SHIM-2A
contract:    [BC-SHIM-2A]
class:       survey
crates:      []
needs:       []
depends_on:  [BC-SHIM-2]
write_allow:
  - corpus/ttc/door.py
  - loop/scripts/census_row_driver.py
  - loop/scripts/test_bc_shim2a_drytrace.py
  - probe_out/bc_shim2a_smoke/**
  - loop/results/BC-SHIM-2A.json
read_allow:
  - docs/BOOLEAN_CONSTRUCTION_BUILD_SPEC.md
  - docs/BOOLEAN_CONSTRUCTION_PACKET_SET.md
tests_required: [loop/scripts/test_bc_shim2a_drytrace.py]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'LOOK_NEVER_REFUSE' corpus/ttc/door.py"}
  - {id: A2, min: 1, cmd: "grep -cE 'op_trace' loop/scripts/census_row_driver.py"}
  - {id: A3, min: 1, cmd: "grep -cE 'def _tub_solid' corpus/ttc/trees/f1/src/lib/mono_tub.py"}
budget:      {turns: 14, ctx_tokens: 80000}
```
