# WORK PACKET GM-2B — one geometry-map tool for every row: layered, stage-independent, geomap-1 tables, one command

Status: **READY** (WIT-1 merged 48d9d6b8). Was: **BLOCKED until WIT-1 merges** (GM-2A landed; re-sequenced 2026-11-05: both GM-2B and WIT-1 edit `geomap.rs`, and the every-row dump must carry WIT-1's `witness` section so every blocked row gets its silent-failure counts alongside the geometry map. Owner: "we should run the geometry probes on the other blocked rows"). Was: **BLOCKED until GM-2A lands** (split from GM-2 on 2026-11-02, owner-approved).
GM-2A took the monocoque's slit question: transversality, arc polylines, the
edge-local fields. GM-2B is the every-row breadth and runs IN PARALLEL with
EC-1, so it must not edit the files EC-1 rewrites. Base: integration/kernel-bg
at or after GM-2A's merge.

## Reconciliation with GM-4 (2026-11-02, supersedes conflicting text below)

- **One exporter, one format.** Generalize GM-4's `gm4_cover_dump` into a
  row-generic, LAYERED dump (`schema: gm4/2`, a superset of gm4/1). Each
  layer is present when the row reached the stage it needs; otherwise it is
  `null` with the stage that refused and its cause:
  - `input` (R0+R1 only; never calls R2+);
  - `contact` (R2);
  - `split` (R3);
  - `handoff` (R4).

  The geomap-1 CSV tables are produced FROM the dump by a Python converter
  (`loop/geomap/gm2_tables.py`). No second Rust exporter.
- **New in `contact`:** one record per screened face pair:
  - `{pair, outcome: certified | refused | float_decided, cause, min_gap,
    normal_angle_deg, near_miss}`;
  - aggregated by cause class.

  This turns engine_cover's "0 / 10679 certified" into a distribution.
- **Rows:** every recorded fixture listed in `loop/geomap/rows.json`:
  - f1/monocoque: the cut plus its downstream bodies (the 4 grown bodies,
    the 13 netless bodies, the n-ary fuse);
  - f1/engine_cover;
  - f1/track_rod_left;
  - hypercar/body: dump its fixture first if absent; if that needs code
    outside this write set, report it;
  - every other row whose fixture exists.
- **The question this answers for EC-1:** does the edge/seed identity
  problem (GM-4's M1/M4 bins, identity audit) recur on every row that
  reaches R3, or is it monocoque-specific? Run GM-4's M1, M4 and
  identity-audit scripts unchanged on each row's dump.
- **Transversality and arc polylines moved to GM-2A.** GM-2B exports them for
  every row through GM-2A's accessors, runs GM-2A's
  `m6_transversality.py` per row, and reports whether H-27's rule holds
  beyond the monocoque.
- **No edits to `float_cover.rs`, `float_trace.rs` or `nclassify.rs`** (EC-1
  rewrites them in parallel). Use the accessors GM-4 and GM-2A added. If a
  field needs a new accessor in those files, record it as `SPEC_GAP` with
  the field and the file, and continue with the rest.
- **Dumps are NOT committed.** Write them to `loop/geomap/cache/<row>/`;
  commit only the scripts, the tests and the small `*.json` results.
- **Geometry-panel fields (added 2026-11-02; spec `loop/GEOMETRY_PANEL.md`).**
  Export these as raw fields only; PANEL-1 bins and ranks them in Python:
  - **A, for EVERY shared edge** (not just the seed ends):
    - δ_F and δ_G, each face's boundary image against the stored edge (33
      samples);
    - δ_FG, the existing surface-to-surface gap;
    - the sagitta of the stored proxy against the true section span, where
      the leaf records one.
  - **C:**
    - per arc and per crossed edge, the turning points: arc parameters where
      the arc's signed distance to the edge, measured in the surface, has a
      local extremum, with that distance;
    - per face pair, whether a closed-loop search ran, and its outcome.
  - **D, per face:** σ_max/σ_min of [S_u, S_v] on a 9×9 grid; the minimum
    parameter distance to a seam for periodic surfaces.
  - **F, per face, where a reference STL exists:** the one-sided Hausdorff
    distance from the face's sampled points to the reference mesh.
- House rules here override the older text below: `CARGO_BUILD_JOBS=2`; run
  every test with `--profile quick` (never the dev default); the base is
  GM-4's merge, not G-3.

**Measurement only.** Production behaviour must not change: the g2 and g3
tests' outputs are byte-identical before and after. That identity is a
done-when.

```yaml
id: GM-2B
class: measurement
crates: [truck-shapeops, truck123d]
needs: [GM-2A]
links: [R0-normalize, R1-leaf, R2-contact, R3-split, R4-classify]
target_level: 3
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/geomap.rs
  - truck123d/src/realize/mod.rs
  - truck123d/tests/geomap_rows.rs
  - truck123d/tests/gm1_mono_geometry_map.rs
  - loop/geomap/rows.json
  - loop/geomap/**
  - vendor/truck/truck-shapeops/src/boolean/geomap_rows.rs
  - vendor/truck/truck-shapeops/src/boolean/mod.rs
  - loop/registry/**
budget: {turns: 90, ctx_tokens: 320000}
```

**Amendment (2026-11-05, orchestrator, before dispatch):**
- **Compute budget: <= 3 h, a hard stop.** Dump the monocoque first, using its
  existing gm4 path, then the other rows from smallest to largest. If the
  budget runs out, report which rows were dumped; do not shortcut a row.
- **G9:** `geomap.rs` is 7.6k lines. Put the row-generic code in the new
  module `boolean/geomap_rows.rs` (new modules carry
  `#![deny(clippy::unwrap_used)]`, H-1, and stay under 1500 lines), and keep
  the edits to `geomap.rs` to the calls into it.
- **Registry (lesson from EC-1/WIT-1, which were each rejected twice for it):**
  after your last code change, rebuild and run `repscan`
  (`cargo build --profile quick -p repscan`, then `repscan --check`). Review every
  new site it reports and say why it is acceptable in RESULT.json. Then run
  `repscan --write-counts`, `--emit-dataflow`, `--emit-boolean-census` and
  `--emit loop/registry/registry.json`, and commit `loop/registry/`. If
  `--check` reports untagged fail-open sites only because line numbers moved,
  regenerate the `failopen.toml` entries for the files you edited from
  `repscan --suggest-failopen`, and show that the total is unchanged.
- **Witness section (from the earlier amendment):** WIT-1 merged 48d9d6b8; the
  `witness` section and `witness.csv` are required per row.


House rules: all cargo invocations go through the queue (the `cargo` on PATH
IS the queue shim). Build with `CARGO_BUILD_JOBS=1` (16 GB host; a previous
session hit `memory allocation failed`). In `truck123d/src/realize/mod.rs`
only read-only accessors (e.g. leaves of a tree WITHOUT running R2) may be
added. **Do NOT run the full `cargo test -p truck123d --lib` suite.** rustfmt
on changed files only. Commit your work.

## Why

GM-1 surveyed one row, and its tool has two defects against §17:

1. **The harness is hard-coded** to `mono_skin - mono_cavity`; measuring
   another row needs a new packet.
2. **The map runs through the pipeline**: `geometry_map` calls
   `nary_contact` and `nary_split` first and returns `Err` if either
   refuses. A row stuck at R2 (engine_cover, track_rod_left, the 13 netless
   downstream bodies) gets NO map — not even its face representations. §17
   requires the input survey to be independent of the stages being built.

Goal: after this packet, measuring any recorded row — or every row — is one
command, and re-surveying after any packet is one command plus
`geomap.py diff`.

## Callers (traced 2026-11-02 at fa443252)

- **Link:** none completed. GM-2 is an instrument over R0–R4 for every row
  and changes no link's level.
- **Production caller:** none, by design. The row-generic dump sits next to
  `realize::gm3b_measure` (`truck123d/src/realize/mod.rs:287`) and GM-4's
  `gm4_cover_dump`, and is called only from `truck123d/tests/geomap_rows.rs`
  (in this write set). The `input` layer reaches the leaves through
  `collect` (`truck123d/src/realize/mod.rs:331`) without calling R2. It is an
  island on purpose: no production path may call it.

## Formal model

**Objects.** A row = a recorded tree (fixture JSON). Layers:
- **L-input** (needs only R0 + leaf construction): faces, edges, leaves,
  tree. Never calls R2+.
- **L-contact** (needs R2): pairs, seeds, arcs, normal angles, near-misses.
- **L-split** (needs R3): fragments, adjacency.
- **L-handoff** (needs R4 attempted): the R4 census.
Each layer is written if its stage runs; otherwise the layer's tables are
absent and `meta.json` records `layer: not_reached, stage: <first refusing
stage>, cause: <verbatim>`. A leaf that fails to build is itself a row in
`leaves.csv` with `built_ok = 0` and its cause, and its faces are still
measured from the recording where possible.

**Hypotheses of this measurement (instrument soundness):**
- H1 each field's formula is implemented as stated: GM-1's known-answer
  controls still pass, plus new controls for P9 and P10 below (L0 measured).
- H2 the hooks do not change production: g2 and g3 outputs byte-identical
  (L0 measured).
- H3 the map is deterministic: two runs byte-identical per row (measured).
- H4 the mono cut's numbers match GM-1 where the fields overlap (L0
  measured: diff against `loop/geomap/f1__monocoque/` with `geomap.py
  diff`; any difference is explained or is a finding).

## What you build

- **One entry:** `truck123d/tests/geomap_rows.rs`, driven by
  `loop/geomap/rows.json` (a list of `{row, tree}` where `tree` is either a
  fixture path or a Boolean of fixture paths, mode and operands). It writes
  `loop/geomap/<row>/` for every listed row in geomap-1 format (CSV tables +
  `meta.json`) and then runs `python loop/geomap/geomap.py report` on each
  (or writes REPORT.md itself in the same format). `GEOMAP_ROWS=<row,...>`
  selects rows; default all.
- **rows.json, initial content:** `f1/monocoque` (the cut), every
  `mono_downstream/*` body alone, `skin + <body>` for each of the 4 grown
  bodies G-4 found reaching the cut's class (blister, rim_bead,
  headrest_shoulder x2), `engine_cover_core`, `engine_cover_sheets`,
  `engine_cover_sill_trimmed`, `track_rod_left`, `loft_cut_pair`.
- **Full per-entity tables** (GM-1 kept only summaries + worst 20 for faces
  and edges): `faces.csv` one row per face, `edges.csv` one row per shared
  edge, with the SCHEMA.md core columns.
- **New fields:**
  - **P9 scale (per row, in units of `tau_in`):** min edge length, min face
    area, min wall thickness (closest approach between non-adjacent faces of
    one leaf, sampled), and **near-miss gaps**: for operand face pairs whose
    boxes overlap but that do not intersect, the sampled minimum distance,
    histogrammed in units of `tau_in` (`pairs.min_gap_tau`).
  - **P10 proxy deviation (per face):** max distance between the face's
    surface and the triangle fan of its loop vertices (the R4 membership
    proxy), sampled; `faces.proxy_deviation`.
  - **Contact class per pair** (`pairs.signature`): disjoint / near-miss
    (gap < 3 tau_in) / transversal / tangent (min angle < 5 deg) /
    coincident-area. This decides whether G-5 (TAN-SNAP) is needed for the
    downstream fuses.
  - **C6 reference:** where `corpus/ttc/reference/<row>.json` exists, copy
    its volume / bbox / solid count into `meta.json`; and the faceted
    volume of every leaf (`leaves.signed_volume`).

## Controls (binding)

- GM-1's controls (box, faceted cylinder, plane-cut box, transposed trim,
  flipped face) pass on the generalized code.
- **P9:** two parallel boxes 0.05 apart read a near-miss of 0.5 tau_in;
  10 apart read none.
- **P10:** a planar quad reads proxy deviation 0; a cylinder quarter-patch
  reads its known chord sagitta within 1e-9.
- **Layering:** a row whose R2 refuses still writes faces/edges/leaves/tree
  and records the R2 cause in `meta.json`.

## Pre-registered outcome table

| Observation | Meaning | Next move |
|---|---|---|
| all rows mapped (L-input everywhere; deeper layers where stages run) | the tool works | the coverage matrix in STATE is filled from the maps (orchestrator) |
| a downstream body's pairs with the skin are tangent / coincident / near-miss | G-5 is needed for the fuses | G-5 authored from those pairs |
| the P1 trim transposition appears on other rows | G-8 (leaf builder fix) is cross-row | G-8 first |
| P10 deviation exceeds the seed distances somewhere | R4 certification claims are unsafe there | spec §18.1 grading applies; itemize |
| a leaf fails to build | an R1 gap | itemize with the recording's face kinds |
| mono numbers differ from GM-1 | GM-1 or GM-2 is wrong somewhere | explain each difference |
| all hypotheses hold, conclusion fails | implementation bug | itemize |
| a value outside every enumerated class | the map is incomplete | STOP; add a row to `GEOMETRY_PATTERNS.md`; report |
| g2/g3 output changes | measurement leaked into production | STOP; reject |

## Cost model (stated BEFORE the run)

GM-1's mono map: 16 s. Rows are smaller or similar; P9's near-miss sampling
is the new cost. **Under 10 minutes for all rows** at the quick profile.
Wall > 5x -> STOP, report the per-row split.

## Done-when

- `loop/geomap/<row>/` written for every row in rows.json, geomap-1, each
  with REPORT.md; deterministic 2x; one command regenerates all of them.
- Controls green; g2 and g3 outputs byte-identical; shapeops `--lib boolean`
  green; scoped `cargo check`; rustfmt clean on changed files.
- RESULT.json AT THE WORKTREE ROOT: per-row layer reached, the outcome-table
  rows that apply, the largest defects per row, observations separated from
  hypotheses. Committed. No file outside write_allow touched.

## Addendum 2026-10-31: consume GM-3's row-agnostic census

GM-3 (`loop/packets/GM-3.md`) adds `slit_census(...)` and
`r4_conflict_site(...)` to `geomap.rs`. For every row that reaches R3, call
both and add their S1..S9 and C1..C5 placements to the row's map and the
coverage matrix, one column each. A row that does not reach R3 reports
`unmeasured (stops at <stage>)`, never 0. GM-2 now needs GM-3.

## Addendum 2026-10-31 (2): bin against the possibility atlas

`loop/POSSIBILITY_ATLAS.md` defines the bins for every field, including
`AMBIG(...)` and `OUT`. Every map field GM-2 emits uses exactly those bins.
GM-2 must also bin, on every row, the atlas §9 "unmeasured" cells it can
reach at the row's stage: the full D4 chart relation (all 8 elements, not
only transpose); L2 `T1`, `V_on_F`, `E_in_F` and `along_E_V`; L3 seam
crossings and slivers; the σ signs; and the symmetry-orbit check (§8). Each
field's known-answer control must exercise every one of its bins. A value
in `OUT` is reported with its raw data, and the field is listed as an
atlas defect.

## Amendment (2026-11-05): include WIT-1's witnesses per row

The layered dump carries one more section: `witness`, the
`witness::snapshot()` taken after the row's cover is built (`null` with the
refusing stage when the row does not reach R3). The table converter emits
`witness.csv` (one row per row id × site × event, plus the margin bins). This
is how every blocked row gets the slit-class counters (duplicate identities,
dropped second identities, skipped bridges, fallbacks firing) next to its
geometry map.
