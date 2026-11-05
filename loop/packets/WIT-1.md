# WORK PACKET WIT-1 — runtime witnesses at the sites the linter lists: injectivity, margins, fallback firing

Status: **READY** (EC-1 merged 8cef5a65). Was: **BLOCKED until EC-1 merges** (same files). Owner 2026-11-05:
"this seems to be the most important one … yeah send it". The design and
the evidence for it are in `loop/audits/2026-11-05_linter_and_witness_proposal.md`
§4 and §6 step 2. Read those first.

**Compute budget: ≤ 2 h, a hard stop.** Never run the full suite. One real
monocoque realize run (about 5 min) plus one gm4 dump (about 7–15 min) is the
whole real-geometry budget.

```yaml
id: WIT-1
class: measurement
crates: [truck-shapeops, truck123d]
needs: [EC-1]
links: [R2-contact, R3-split, R4-classify]
target_level: 2
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/witness.rs
  - vendor/truck/truck-shapeops/src/boolean/mod.rs
  - vendor/truck/truck-shapeops/src/boolean/float_cover.rs
  - vendor/truck/truck-shapeops/src/boolean/face_arrangement.rs
  - vendor/truck/truck-shapeops/src/boolean/geomap.rs
  - truck123d/tests/wit1_mono_witnesses.rs
  - loop/geomap/f1__monocoque/wit1.json
  - loop/registry/**
budget: {turns: 70, ctx_tokens: 260000}
```

House rules:
- Every cargo invocation goes through the queue (`python loop/cargoq/cargoq.py
  ...`). `CARGO_BUILD_JOBS=2`. Run every test with `--profile quick`.
- **No behaviour change.** A witness only records. It never changes a value,
  a branch, a grade or a refusal. The G-line outputs (`G-2 `, `G-3C cover:`,
  `G-3C2 `, `G-3B R3:`, `G-8 `) must be byte-identical to EC-1's on the real
  cut, apart from the new `G-WIT` line.
- **Each witness is one line at its site,** a call into `witness.rs`, with
  `// @witness(<name>)` on the same line. Logic goes in `witness.rs` (a new
  module, under G9's 1500-line cap, with `#![deny(clippy::unwrap_used)]`
  (H-1)). `float_cover.rs` and `face_arrangement.rs` grow only by those single
  lines.
- `nary.rs` and `nclassify.rs` are over their G9 cap: do not edit them.
- `// H-3` on the same line as any float literal.
- rustfmt changed files only. RESULT.json at the worktree root, **not
  committed**. Commit your work.

## The mechanism (`boolean/witness.rs`)

A process-wide registry behind a `Mutex<BTreeMap<..>>`, the same pattern as
`DCEL_CHAINED_TOTAL`, with:
- `witness::event(site: &'static str, what: &'static str)`: count an event;
- `witness::margin(site: &'static str, gap: f64, tol: f64)`: record `gap / tol`
  into log bins `[0, 0.1)`, `[0.1, 1)`, `[1, 10)`, `[10, ∞)`, and keep the
  per-site minimum of `|gap/tol − 1|` (how close any decision came to the cliff);
- `witness::snapshot() -> WitnessSnapshot` (deterministic order) and
  `witness::reset()`;
- `witness::g_line(&WitnessSnapshot) -> String`, rendering one line:
  `G-WIT <site>.<what>=<n> ... margin <site>=[b0,b1,b2,b3] min_cliff=<x> ...`.

Unit tests in the module: event counting, margin binning at the bin edges,
deterministic snapshot order, reset.

## The sites (first batch, all from the scanner's own output)

| name | where | records | the past failure it watches for |
|---|---|---|---|
| `dcel.dup_vertex_ids` | `face_arrangement.rs` `build_dcel`, where EC-1's `duplicate_vertex_identities` is accumulated | event per duplicated identity | the slit, G-3C |
| `dcel.merge_margin` | `canonical_points` / `close_points` tolerance comparison | `margin(gap, POINT_TOL)` per merge decision | the slit (1.09e-12 against 1e-12) |
| `dcel.bridge_skipped` | `build_dcel`'s endpoint-to-boundary bridge, the `continue` when `distance > tolerance` | event: an arc end left off the boundary | dangling ends (became slits) |
| `dcel.bridge_inserted` | the same block, when a bridge segment is pushed | event, plus `margin(distance, tolerance)` | an interior seed wired to the boundary |
| `cover.vertex_second_identity` | `float_cover.rs` `canonical_vertices`, the arc-point `entry(vertex).or_insert` | event when the vertex already holds a **different** identity (the second is dropped) | G-3B's two-id corners; TOP-007 |
| `cover.cell_key_miss` | `cell_vertex_key`, the `?` on the bits lookup | event when a vertex misses the map (the cell loses its seed) | silent seed loss |
| `cover.rebuild_fallback` | `remap_float_cell`, each fallback path (rejected rebuild, raw cell kept) | event per path | G-3B's rebuild fallback (1,366 foreign ids) |
| `cover.rebuild_certified` | `remap_float_cell`, the `P2Grade::Certified => certified_with_cell` arm after a rebuild | event | a stale certificate (§30) |
| `cover.certified_fallback` | the call to `append_certified_fallback` in `float_cover` | event per call, plus the arcs appended | a fallback graded certified (FV-1 class) |
| `cover.slit_dropped` | the existing slit-drop counter's increment site | event | G-3B's silent 259 drops |
| `seed.owned_residual` | EC-1's residual comparison (`seed_uv.rs`, if present there) | events `owned_better` / `arc_better` / `equal` | EC-1's 14-vs-14 tie |

If an anchor below doesn't match, or a site's code differs from this
description, STOP for that site and report it. Do not guess at a nearby line.

Print the `G-WIT` line once after the cover is built, next to the `G-3C
cover:` line. Add a `witness` section (the snapshot) to the gm4 dump.

## Tests

- **Module unit tests,** as above.
- **Planted events, one per site class,** in `truck123d/tests/wit1_mono_witnesses.rs`
  or as module tests: a synthetic input that fires each witness at least once,
  and a control that fires none. A witness that can't be made to fire is
  reported as `UNTESTED`, not shipped silently.
- **The real cut:** `#[ignore = "measurement tier: WIT-1 real monocoque cut"]`.
  Run `realize_tree` on the monocoque cut, print the `G-WIT` line and the
  `G-3C cover:` line, and write the snapshot to
  `loop/geomap/f1__monocoque/wit1.json`.

## Formal model

- **H1 (neutrality):** with witnesses compiled in, the five G-line prefixes
  are byte-identical to EC-1's, and `realize_tree`'s outcome is unchanged
  (constructed).
- **H2 (every witness can fire):** each site has a planted test that fires it,
  and a control that doesn't.
- **H3 (the measurement):** on the real cut, each site's count is recorded.
  No hypothesis about the values; that is the outcome table's job.

## Pre-registered outcome table (the real cut, after EC-1)

| Observation | Meaning | Next |
|---|---|---|
| `dup_vertex_ids` = 0, `merge_margin` has no decisions in `[1,10)` | EC-1 holds; no seed is near the cliff | none |
| `merge_margin` has decisions in `[0.1,10)` | non-seed points (crossings) sit near the 1e-12 cliff: G-3C's class is live | report the sites; a crossing-identity follow-up |
| `vertex_second_identity` > 0 | two identities share one vertex and one is silently dropped (TOP-007) | report the faces and identities; refuse-on-conflict packet |
| `bridge_skipped` > 0 | arc ends left dangling | report the faces; compare with CORR-1's bin C faces |
| `bridge_inserted` margins near 1 | ends bridged at the edge of the tube radius | report |
| `cell_key_miss` > 0 | cells silently lose their seed | report the faces |
| `rebuild_fallback` > 0 | G-3B's fallback still fires | report the paths and faces |
| `rebuild_certified` > 0 or `certified_fallback` > 0 | certified grades on rebuilt or fallback geometry | report counts; the grade-honesty packet (CheckerVerdict) |
| `owned_residual` reproduces 14/14 | the stored inversion is not better than the corrected start | report; the Inversion{uv,residual} follow-up |
| all zero | the sites are dormant on this row | report; they still guard future rows |
| H1 fails (a G-line differs) | a witness is not neutral | STOP; fix the experiment |
| a value outside every enumerated class | the map is incomplete | STOP; report |

## Callers (traced 2026-11-05 on packet/EC-1 at 2521e1fe)

- **Link:** R3-split. `realize_tree` (`truck123d/src/realize/mod.rs:93`) →
  the float cover → `trace_face_arcs` (`float_cover.rs`) → `build_dcel`
  (`face_arrangement.rs`) via `canonical_points` / `close_points`; then
  `canonical_vertices`, `cell_vertex_key` and `remap_float_cell`
  (`float_cover.rs`) per face.
- **Dump:** `gm4_cover_dump` (`geomap.rs:6342`).

## Anchors (verified 2026-11-05 on packet/EC-1 at 2521e1fe; count exact, `rg -c`)

| file | pattern | expect |
|---|---|---|
| `vendor/truck/truck-shapeops/src/boolean/float_cover.rs` | `fn canonical_vertices\(` | 1 |
| same | `fn cell_vertex_key\(` | 1 |
| same | `fn remap_float_cell\(` | 1 |
| same | `fn append_certified_fallback\(` | 1 |
| `vendor/truck/truck-shapeops/src/boolean/face_arrangement.rs` | `fn build_dcel\(` | 1 |
| same | `fn canonical_points\(` | 1 |
| same | `fn close_points\(` | 1 |
| same | `fn duplicate_vertex_identities\(` | 1 |
| `vendor/truck/truck-shapeops/src/boolean/geomap.rs` | `pub fn gm4_cover_dump\(` | 1 |

If a count differs, STOP: `ANCHOR_MISMATCH`.

## Done-when

- `witness.rs` with its unit tests.
- Every site in the table carries a one-line witness with `// @witness(name)`,
  or is reported as STOPPED with the reason.
- Each witness fires on a planted input, or is reported UNTESTED.
- H1 holds on the real cut.
- The `G-WIT` line and `wit1.json` are recorded.
- The outcome row is reported in RESULT.json.
- `cargo check --profile quick -p truck-shapeops -p truck123d --all-targets`
  passes; rustfmt clean; work committed; ≤ 2 h of compute.
