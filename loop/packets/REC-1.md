# WORK PACKET REC-1 — record every F1 and hypercar row as kernel fixtures, then probe them

Status: **READY** (2026-11-05). Owner: "Can we do a full geometry probe on the
hypercar blocked rows; what else have we not profiled on formula 1 with the
new geometry probe machinery".

Context:
- GM-2B's probe (`loop/geomap/rows.json`, `truck123d/tests/geomap_rows.rs`)
  works on recorded kernel fixtures.
- Fixtures exist only for the F1 monocoque (skin, cavity and 17 downstream
  bodies), the engine cover (3 variants), `track_rod_left` and
  `loft_cut_pair` (`corpus/ttc/trees/f1/fixtures/`).
- The other F1 rows with an OCC reference (`corpus/ttc/reference/`) and all 13
  hypercar rows have never been recorded, so they have never been probed.
- The last hypercar census (2026-09-08, `loop/results/HYPERCAR-CENSUS.json`,
  door v2) found every row stopping in authoring.

**Measurement only. No kernel or door source is edited.**

**Compute budget: ≤ 3 h, a hard stop.** One fresh process per row with a
watchdog; never let one row hang the run.

```yaml
id: REC-1
class: measurement
crates: [truck123d]
needs: [GM-2B]
links: [R0-normalize, R1-leaf, R2-contact, R3-split, R4-classify]
target_level: 2
write_allow:
  - loop/scripts/rec1_record_rows.py
  - corpus/ttc/trees/f1/fixtures/rows/**
  - corpus/ttc/trees/hypercar/fixtures/**
  - loop/geomap/rows.json
  - loop/geomap/rec1/**
  - loop/registry/**
budget: {turns: 80, ctx_tokens: 300000}
```

House rules:
- Every cargo invocation goes through the queue. `CARGO_BUILD_JOBS=2`.
- **Reuse the landed recording path; write no new recorder.**
  - Run each row through `corpus/ttc/door.py` with the truck engine and
    `LOOK_DUMP_FIXTURES=<dir>` (door.py `_dump_fixture_row`, about :5433). That
    writes each recorded operand.
  - Use `loop/scripts/census_row_driver.py`'s per-row process pattern, or
    G-4's `loop/scripts/g4_downstream_probe.py`, which staged a pyd and
    recorded the monocoque's downstream bodies this way.
  - Read both before writing the script.
- A pyd is staged at most once for the whole run.
- A row whose build script stops in authoring is an **outcome**, not a
  failure: record its typed refusal (stage, verb, `file:line`, message).
- RESULT.json at the worktree root, **not committed**. Commit your work.

## Steps

1. **The row list.**
   - Every F1 row with a `corpus/ttc/reference/<row>.json` and no fixture yet
     (front_wing, nose, halo, cockpit, sidepods, airbox, floor, diffuser,
     rear_wing, beam_wing, drs_flap, drs_actuator, steering_rack,
     suspension_front, suspension_rear, wheels, track_rod_right, and any
     other F1 reference row you find).
   - All 13 hypercar rows (aero, body, brakes, chassis, details, glazing,
     hinge, interior, lighting, powertrain, suspension_front,
     suspension_rear, wheels).
   - Put the list in RESULT.json with its source.
2. **Record each row** into `corpus/ttc/trees/<car>/fixtures/rows/<row>/`
   (F1) or `corpus/ttc/trees/hypercar/fixtures/<row>/`. Use a 10 min
   watchdog per row. For each row, record:
   - `recorded` (fixture files written, operand count);
   - `authoring_refused` (the typed refusal);
   - `timed_out`;
   - or `error`.

   **Record each recorded row twice** and check the fixtures are
   byte-identical (determinism), as G-4 did.
3. **Add every recorded row to `loop/geomap/rows.json`,** in GM-2B's format (a
   fixture path, or a `{mode, a, b}` Boolean of fixture paths, matching the
   row's top-level shape).
4. **Probe the recorded rows** with GM-2B's harness (`cargo test --profile
   quick -p truck123d --test geomap_rows -- --ignored`, per-row env selection
   as GM-2B used, with its `GM2B_ROW_TIMEOUT_SECS` watchdog). Dumps go to
   `loop/geomap/cache/` (git-ignored); tables go to
   `loop/geomap/<car>__<row>/` through `loop/geomap/gm2_tables.py`.
5. **The blocker map,** in `loop/geomap/rec1/blockers.json` and a short
   `loop/geomap/rec1/REPORT.md`. Per row:
   - its first refusing stage, and the refusal text;
   - the layer-status line from the dump;
   - for a refusal, the faces, pairs or cells it names, read from the dump;
   - its family, from this list or a new one you name and define:

| family | signature |
|---|---|
| recorder gap | stops in authoring (no fixture) |
| leaf builder | R1 refuses, or R2 `not_built` with a netless or degenerate face |
| R2 certification | most pairs "no transverse contact could be certified within the search budget" |
| chord vs curve | unpaired cells or slits at a seed flagged `in_sliver` |
| disconnected operands | R3 exclusions all `disconnected`, zero contact pairs |
| R2 runtime | R2 does not return within the watchdog |
| constructs | all layers reached, R4 passes |

## Formal model

- **H1 (measured at L1: the per-row recording outcome):** every listed row
  gets exactly one recording outcome.
- **H2 (measured at L1: the byte comparison of the two recordings):**
  recorded fixtures are deterministic.
- **H3 (measured at L2: the per-row probe layer status):** every recorded
  row is probed, or reported `timed_out` with its stage.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| most rows recorded; refusals spread over the known families | the existing family packets cover them | orchestrator ranks the families by row count |
| most rows stop at authoring | the recorder is the binding gap for the rest of both cars | report the verbs, ranked by row count; a recorder packet comes next |
| a new family covers several rows | a new mechanism | report its signature and the rows |
| recordings differ between the two runs | non-deterministic recording | STOP for that row; report |
| the pyd cannot be staged | an environment problem | STOP; report |
| a value outside every enumerated class | the map is incomplete | STOP; report |

## Callers

- **Link:** none (measurement). It reads the door's recording path
  (`corpus/ttc/door.py` `_dump_fixture_row`) and GM-2B's harness. There is no
  production caller.

## Done-when

- Every listed row has a recording outcome.
- The recorded rows are in `rows.json`, probed, and tabulated.
- `blockers.json` and `REPORT.md` are committed, along with the fixtures and
  the script.
- RESULT.json written; ≤ 3 h.
