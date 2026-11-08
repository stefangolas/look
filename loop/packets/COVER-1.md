# WORK PACKET COVER-1 — cover termination: a proven non-contacting face is decided whole, never refused

Status: **READY** (2026-11-06). Supersedes HEADREST-2, the wb_upper_aft packet,
the track_rod_left packet and the hoop/wishbone cover repairs as separate
packets: they are test cases of one stage rule. Owner: "do whatever you need
to solve these"; "ensure proper identity provenance is enforced".

Why: 24 of the 27 refusing rows are R3 `cover_complete` with
`carrier-refused` cells and no grade. The dumps show the residual class after
HEADREST-1 is **`no_arcs`** (headrest 3: leaf 0 face 2132 / mirror 2151, leaf 1
faces 216/217), plus whole-leaf populations (`wb_upper_aft` 18 faces,
`track_rod_left` 1, `engine_cover_sheets` 2, hoop 22, lower wishbone ~4). The
cut already restores no-curve faces whole as `FloatDecided` (C-29/G-2); what is
missing is the **predicate** that says when that is sound, and its application
to every row.

The predicate is strict: whole-face classification is allowed only when the
face is **proven non-contacting** against every other leaf. "No certified
contact" is not enough — a search-budget pair is an unknown, not a no-contact,
and belongs to CONTACT-1. The census's `proposed_disposition` is advisory;
re-bin `cover_whole` at adjudication to require `pair_contact_search_budget = 0`
and `pair_no_contact` for every pair touching the face.

**Compute budget: ⏱ 2 h, a hard stop.**

```yaml
id: COVER-1
class: geometry
crates: [truck-shapeops, truck123d]
needs: [CENSUS-1, RELWARN-1]
links: [R2-contact, R3-split, R4-classify]
target_level: 2
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/nsplit.rs
  - vendor/truck/truck-shapeops/src/boolean/nary.rs
  - vendor/truck/truck-shapeops/src/boolean/select.rs
  - vendor/truck/truck-shapeops/src/boolean/cover_term.rs
  - vendor/truck/truck-shapeops/src/boolean/mod.rs
  - truck123d/tests/cover1.rs
  - loop/geomap/cover1/**
  - loop/registry/**
budget: {turns: 90, ctx_tokens: 320000}
```

House rules:
- Every cargo invocation goes through the queue. `CARGO_BUILD_JOBS=2`. Run tests
  with `--profile quick`. Never run the full suite.
- **G9:** `nclassify.rs` and `geomap.rs` may not grow; new logic lives in
  `boolean/cover_term.rs` (H-1: `#![deny(clippy::unwrap_used)]`), with a
  one-line call from `nsplit.rs`. Reuse `seed_float::point_in_solid`; never
  copy it.
- `// H-3` on the same line as any float literal.
- **Identity by construction.** The whole-face fragment takes the face's own
  authored loop/ids through `FragmentGeometry`; the point test is only a
  membership oracle for the grade. No identity is created from a coordinate.
- **Grades:** a whole-face decision is `FloatDecided`, recorded with the three
  ray votes, the sample, and the explicit unresolved region. Never certified.
- **Never loosen a gate to get green.** A cell outside the predicate keeps its
  typed refusal. A point inside the boundary band refuses.
- **Must not regress the cut:** `f1/monocoque` and `f1/ladder/00_cut` keep
  3,570 faces, 18,038 triangles, volume 607,077,601.69.
- **Registry:** after your last code change, run `cargo build --profile quick -p
  repscan`, then `repscan --check`. Review each new site in RESULT.json; then
  `--write-counts`, `--emit-dataflow`, `--emit-boolean-census`, `--emit
  loop/registry/registry.json`; commit `loop/registry/`.
- RESULT.json at the worktree root, **not committed**. Commit your work.

## The rule

In `nary_split` the cover may be `Incomplete` with excluded cells. Today an
excluded cell with no grade and no singular witness refuses the row
(`incomplete_cover`, `nsplit.rs:361`). Add a decided class:

For each excluded cell on `(leaf, face)`, it is **decidable whole** iff:
1. every R2 pair touching that face is *proven no-contact* (no pair at all also
   qualifies); no pair is certified-transversal, search-budget, or unknown;
2. the cover has no usable trace arc on the face (the cell's cause is `no_arcs`
   or the face is trace-free);
3. the three-axis point test at an interior sample is **unanimous**, the sample
   is outside the boundary band, and the answer is recorded.

Then emit the whole authored face as one `Fragment` with grade `FloatDecided`,
the face's incident signature, and a `WholeFaceDecision` record in the cover:
`{leaf, face, cause, sample, votes, answer, grade}`. The cover stays
`Incomplete` (it is honest), but the cell is **decided**, not bare-excluded.
Everything else keeps the typed refusal; the refusal names the undecided
cells.

Do not use this for a face with a certified contact and no arc: that is a
trace failure (START-1/TRACE-1), not a no-contact face.

## Steps

**Stage 0: apply the census.** Read `loop/geomap/census1/cells.csv`; re-bin to
the strict predicate above; record the counts per row in
`loop/geomap/cover1/stage0.json`. The headrest, `wb_upper_aft`, `track_rod_left`
and `engine_cover_sheets` rows are the primary population; the cut must have
zero candidates.

**Stage 1: the rule.** Implement `cover_term.rs` + the `nsplit` call + the
`WholeFaceDecision` record. Run the primary rows and record first refusing
stage, the decided-cell count, and the remaining refusals.

**Stage 2: outcome.** Run the cut and `ladder/00_cut`; counts identical. If the
whole monocoque row's parts move, record which. OCC volume comparison is
adjudication, not the worker's.

## Tests (`truck123d/tests/cover1.rs`)

- **Outside, whole:** a face wholly outside the other leaf, no pair contact →
  one `FloatDecided` fragment; the face's ids/loop are the authored ones.
- **Inside, whole:** same for wholly inside.
- **Crossed, no arc:** a face with a certified contact but no usable arc → still
  refuses `cover_complete`; the `WholeFaceDecision` must not be minted.
- **Search-budget pair:** a face whose only pair is a search-budget outcome →
  still refuses; CONTACT-1 owns it.
- **Boundary band:** a sample on the face's boundary band → no unanimity → still
  refuses.
- **Determinism:** two runs byte-identical; the record is deterministic.
- **Real rows,** `#[ignore = "measurement tier"]`: headrest grown, mirror,
  `wb_upper_aft`, `track_rod_left`, `engine_cover_sheets`, cut.

## Formal model

- **Objects and invariants.** A cell is whole-decidable when its face has no
  certified contact, no search-budget/unknown contact, no usable arc, and a
  unanimous interior point answer. Identity comes from the authored face; the
  grade is `FloatDecided`; the cover records the unresolved region explicitly.
- **H1 (measured at L0: the census):** the primary cells are proven
  non-contacting with unanimous points (the `cover_whole` bin after re-binning).
- **H2 (measured at L1):** the primary rows lose their excluded cells; any
  remaining refusal is `need_arc`/`identity`/`contact_search`, named.
- **H3:** the cut is bit-identical (it has zero whole-decidable cells).

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| the primary rows construct or move past R3 | the cover-termination rule was the blocker | merge; re-sweep; the remaining cells go to START-1/TRACE-1/CONTACT-1 |
| some cells remain `need_arc` | the trace is missing, not the rule | report them; merge; START-1 |
| a cell is search-budget | the contact is unknown | report it; CONTACT-1 |
| the cut changes | the predicate reached a contacting face | STOP; explain the cell |
| a value outside every class | the map is incomplete | STOP; report |

## Callers (traced 2026-11-06 at 8991f65b)

- R3: `nary_split` `vendor/truck/truck-shapeops/src/boolean/nsplit.rs:45`;
  source copy `:79`; graded fragment `select.rs:88`; refusal
  `incomplete_cover` `nsplit.rs:361`.
- Cover: `IntersectionCover::excluded/regular` `nary.rs:2464`/`:2469`;
  `ExcludedLeaf` `nary.rs:2299`, `grade` `:2346`; `RegularLeaf` graded
  constructor `nary.rs:2100`.
- The point oracle: `seed_float::point_in_solid`
  `vendor/truck/truck-shapeops/src/boolean/seed_float.rs:113`.
- Row dumps and the fixture pattern: `truck123d/tests/seedfloat1_r4.rs`.

## Done-when

- `cover_term.rs`, the call, the record and the test are committed; Stage 0/1
  /2 JSON under `loop/geomap/cover1/`.
- The reachable rows' outcomes are recorded; the cut's counts hold; the
  registry regenerated; `repscan --check` green.
- RESULT.json at the worktree root; ⏱ 2 h.

## REWORK 1 (2026-11-08, orchestrator after attempt 1 at e3fb5936)

Attempt 1 (`e3fb5936`) is NOT landable: **G9 FAILS**. `loop/verify.py --only G9
--base cd6d2d1` says `vendor/truck/truck-shapeops/src/boolean/nary.rs: new file
4242 > 1500` - nary.rs grew 4139 -> 4242 (+103). nary.rs is not in
`loop/file_ratchet.json`, so the gate treats it as a new file over the 1500 cap
and charges ANY growth past its base length. The +103 is the whole-face record:
`WholeFaceDecision` + its impl (~85 lines) and the `IntersectionCover::whole_face`
field + its two accessors (~16 lines).

Fix (mechanical; the gate is right - do not touch `lib.rs`, the ratchet, or any
gate): **make nary.rs end at <= 4139 lines.** Preferred shape:
- move `WholeFaceDecision` and its impl into `boolean/cover_term.rs`;
- the record does NOT have to be a field on `IntersectionCover`: return the
  decisions from `cover_term` and emit/record them the way the stage JSON and
  the refusal witness already do (the packet's "record" is satisfied by the
  stage output + the witness, not necessarily a cover field). If a cover
  accessor is kept, it must fit in the net-zero budget;
- if a cover field is kept, compensate line-for-line by moving existing nary
  code to the module it belongs in (the ratchet's own rule: "shrink the file or
  split it"); the target stays `nary.rs <= 4139`.

Already verified by the orchestrator at `e3fb5936` (do not redo, keep them
green): `cargo test --profile quick -p truck123d --test cover1` 6/6 (2 ignored);
the real-cut control `render1_mono_glb --ignored`: constructed, faces 3570,
vertices 9021, triangles 18038, volume 607077601.6857116; `repscan --check`
green (1363 items, 539 geometric). Also fix the RESULT.json write: attempt 1
never wrote one (a stale 2026-10-10 RESULT.json sat at the worktree root); the
orchestrator reconstructed it. Write RESULT.json explicitly and check its
mtime/content before finishing.
