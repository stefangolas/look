# WORK PACKET REC-2 — re-record and re-probe the rows on production's route

Status: **READY once V6OPT-1 is merged** (2026-11-05). Owner: "Yeah do that". Run
by the orchestrator from REC-1's branch; REC-1 and REC-2 merge together so the
fixtures enter git history once.

REC-1 measured the wrong route and used short limits:
- `loop/scripts/rec1_record_rows.py:232` sets `LOOK_REALIZE=0` unless `--realize`
  is passed. The door's default is `1`. So all 37 outcomes come from the legacy
  `bd_facts` dispatch, not the route that builds the monocoque. `recordings.json`
  records the mode as `legacy-bd_facts`.
- `f1/drs_flap`, `f1/halo` and `f1/front_wing` were probed with a 300 s watchdog;
  `f1/engine_cover_core` takes about 50 minutes. Those timeouts don't show a hang.

So the 29 "recorder gap" rows and the 5 runtime rows are unmeasured on the route
that matters. **Measurement only. No kernel or door source is edited.**

**Compute budget: ≤ 8 h, a hard stop.** One fresh process per row with a watchdog.

```yaml
id: REC-2
class: measurement
crates: [truck123d]
needs: [REC-1, V6OPT-1]
links: [R0-normalize, R1-leaf, R2-contact, R3-split, R4-classify]
target_level: 2
write_allow:
  - loop/scripts/rec1_record_rows.py
  - corpus/ttc/trees/f1/fixtures/rows/**
  - corpus/ttc/trees/hypercar/fixtures/**
  - loop/geomap/rows.json
  - loop/geomap/rec2/**
  - loop/geomap/f1__*/**
  - loop/geomap/hypercar__*/**
budget: {turns: 40, ctx_tokens: 200000}
```

House rules:
- Every cargo invocation goes through the queue. `CARGO_BUILD_JOBS=2`. Run the
  probe with `--profile quick`. Never run the full suite.
- `LOOK_REALIZE=1` for every recording, and `LOOK_V6_CHECK` unset, so the row pays
  for construction and not for the volume check. Record both values, and the door
  route each row actually took, per row in `recordings.json`.
- A pyd is staged at most once for the whole run.
- RESULT.json at the worktree root, **not committed**. Commit your work.

## Steps

1. **Sample first.** Run these 6 with `--realize`: `f1/corner_fl`
   (`boolean_result*lathe`), `f1/sidepod_left` (`uncertified_containment`),
   `hypercar/body` (`boolean_result*cylinder`), `f1/nose` (`cylinder*cylinder`),
   `f1/floor` (no carrier), `hypercar/chassis` (`boolean_result*boolean_result`).
   Report how many outcomes changed, then go on to the rest. A row that now takes
   longer than its watchdog gets `timed_out` with the last phase line.
2. **Record the other rows** with `--realize`, with a 20 min watchdog per row.
   Record each recorded row twice and compare bytes, as REC-1 did.
3. **Re-probe with longer limits.** Every recorded row, through
   `cargo test --profile quick -p truck123d --test geomap_rows -- --ignored`,
   selected with `GEOMAP_ROWS`, and `GM2B_ROW_TIMEOUT_SECS=3600`.
4. **The comparison.** `loop/geomap/rec2/compare.json` and a short `REPORT.md`:
   per row, the REC-1 family and first refusing stage against REC-2's, and a count
   of rows that changed family.

## Formal model

- **H1 (measured at L1: per-row outcomes, REC-1 vs REC-2):** most `kernel refusal`
  and `uncertified_containment` outcomes were legacy-route refusals, and the row
  gets further with `LOOK_REALIZE=1`.
- **H2 (measured at L1: the same comparison):** door-level refusals, such as
  `hypercar/interior` and the spline-profile revolve on `hypercar/powertrain`, do
  not change.
- **H3 (measured at L2: probe outcome at 3600 s):** the 300 s R2 and input-layer
  timeouts were short limits. Each row finishes, or names a stage that is really
  slow.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| most of the 29 now record | the recorder gap was mostly the route | rank rows by first refusing stage; few or no recorder packets |
| fewer than a third of the 29 change | the authoring refusals are real on both routes | a recorder packet, verbs ranked by row count |
| rows now fail in a stage REC-1 never reached | new blockers, the expected result | group them into families; author from the largest |
| recording exceeds the watchdog on most rows | the realize route is too slow to record with | STOP the sweep; report time per row; do PERF-0 and STAGEPAR-1 first |
| recordings differ between the two runs | non-deterministic recording | STOP for that row; report |
| a value outside every enumerated class | the map is incomplete | STOP; report |

## Callers

- **Link:** none (measurement). It reads the door (`corpus/ttc/door.py`
  `_dump_fixture_row`, with `_REALIZE` at :140) and GM-2B's harness
  (`truck123d/tests/geomap_rows.rs`). There is no production caller.

## Done-when

- All 37 rows have a `LOOK_REALIZE=1` outcome.
- Recorded rows are in `rows.json`, probed, and tabulated.
- `compare.json` and `REPORT.md` are committed; RESULT.json written; ≤ 8 h.
