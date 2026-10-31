# WORK PACKET G-3B — R3's identity and incidence contract: one identity namespace per vertex, every 1-cell used exactly twice, checked

You are implementing one item from a formal kernel specification. Everything you
need is in this document. Do not redesign it: the defect has been measured and
the fix decided by the orchestrator. If something you need is genuinely missing,
that is a SPEC_GAP: stop and report it in RESULT.json.

```yaml
id: G-3B
class: design
crates: [truck-shapeops, truck123d]
needs: [G-3A]
links: [R3-split]
target_level: 3
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/nsplit.rs
  - vendor/truck/truck-shapeops/src/boolean/float_cover.rs
  - vendor/truck/truck-shapeops/src/boolean/contact.rs
  - vendor/truck/truck-shapeops/src/boolean/face_arrangement.rs
  - vendor/truck/truck-shapeops/src/boolean/nassemble.rs
tests_required:
  - r3_refuses_a_foreign_identity_naming_the_face
  - r3_refuses_an_unpaired_cell_naming_the_cell
  - r3_accepts_a_plane_cut_box_with_every_cell_used_twice
budget: {turns: 60, ctx_tokens: 250000}
```

House rules: every cargo invocation goes through the queue (the `cargo` on PATH
IS the queue shim). Build with `CARGO_BUILD_JOBS=2`. Do NOT run
`cargo test -p truck123d --lib`. Never report a FloatDecided decision as
Certified. Never compare coordinates with a tolerance to decide identity: R6
welds by exact bits, and so does this packet. `// H-3` goes on the SAME line as
any float literal in a test. rustfmt on changed files only. RESULT.json at the
worktree root. Commit your work.

## Problem (measured by the orchestrator, 2026-10-31 — do not re-diagnose)

After G-3A, R4 refuses `SeedUncertified`: leaf 0's fragment graph has two
components (2960 fragments, plus an island of 2: fragments 3836/3922).
**Lemma (connectivity).** If ∂L_i is a connected closed surface and R3's
postcondition holds (spec §5: every undirected 1-cell of leaf i is used by
exactly two fragments of leaf i, with opposite orientation), the fragment graph
of leaf i is connected. *Proof:* the fragments with their shared 1-cells form a
cell decomposition of ∂L_i; its dual graph is connected because ∂L_i is, and
every 1-cell contributes a dual edge. ∎ So the island means R3's postcondition
is broken.

The orchestrator's probe (`loop/probes/unpaired_cells_probe.patch`, an
uncommitted diagnostic — read it, do not commit it) measured on the real cut:
- 1-cell use histogram `{1: 117, 2: 18060, 3: 48, 4: 258, 5: 84, 6: 40, 7: 3,
  11: 15, 12: 19}`: 584 1-cells are not used exactly twice.
- **Identity audit:** 1366 fragment vertex ids on **14 FloatDecided faces** are
  *foreign*: the id is below the owning leaf's authored vertex count, but the
  vertex coordinate is not that authored vertex's coordinate. Example: 1-cell
  `(0, 1)` of leaf 0 is used by 6 fragments on faces 0, 2788, 1258, 1324, 2213,
  2278, with six different coordinate pairs. The 14 faces:
  leaf 0 faces 1258, 1324, 2213, 2278; leaf 1 faces 0, 4, 5, 7, 37, 38, 140,
  153, 154, 924. (1258, 2278, 0, 924 are the faces of G-2D's four degree-3
  edge–edge corner seeds.)
- Arc vertex ids are correctly namespaced (`SHARED_ID_BASE`); the float path's
  `remap_float_cell` always assigns authored / shared / local ids. So the
  foreign ids come from **a regular-cell producer that bypasses that remap**.
  R3 (`nsplit.rs`) copies `cell.ids()` verbatim, so it does not create them.

## The design — decided

**Identity invariant (I-ID).** Every vertex id of every regular cell R3
receives is in exactly one namespace:
- AUTHORED: `id < leaf.boundary().vertices().len()` and the coordinate is
  bit-equal to `leaf.boundary().vertices()[id]`;
- SHARED: `nassemble::is_shared_identity(id)` (seeds and arc points);
- LOCAL: `id` has the `nassemble::LOCAL_ID_BASE` prefix (`local_vertex_identity`).
Nothing else is admitted.

**Incidence invariant (I-INC, spec §5 R3 postcondition).** Within each leaf,
every undirected 1-cell `(min id, max id)` of the fragments is used by exactly
two fragments, once in each direction.

Implement exactly:

1. **The checker** `fn check_r3_identities(leaves, &[Fragment]) -> Result<(),
   Cause>` in `nsplit.rs`, called at the end of `nary_split` before
   `Ok(Fragments::with_cover(..))`. It enforces I-ID then I-INC and refuses with
   the existing `not_built("R3-split")`-style typed cause, using the existing
   `RefusalKind` that `nary_split` already uses for incidence/cover defects (if
   none exists for incidence, use the one `incomplete_cover` uses), with an
   itemized detail: for I-ID, the count and the first 10 `(leaf, face, id)`; for
   I-INC, the use histogram and the first 10 offending cells `(leaf, a, b,
   uses)`. One summary line to stderr on success:
   `G-3B R3: fragments=<n> foreign_ids=0 unpaired_cells=0`.
2. **Find the producer** that emits foreign ids for the 14 faces. The
   candidates are the regular-cell constructors other than
   `remap_float_cell`'s (anchors below). Procedure, mechanical: run the real cut
   with the checker on; for each candidate, temporarily assert I-ID on the cells
   it returns (an `eprintln!` count is enough), rerun, and record which emits
   the foreign ids. Remove the temporary lines. Record the answer in
   RESULT.json (`producer`).
3. **The fix rule.** That producer's cells must get their ids from the same
   canonicalizer the float path uses. Factor `remap_float_cell`'s identity
   assignment into `fn canonical_cell_identity(..)` in `float_cover.rs` and
   call it from the producer, so a coordinate that is bit-equal to an authored
   vertex gets that AUTHORED id, a coordinate bit-equal to a trace canonical
   point gets its SHARED id, and anything else gets `local_vertex_identity`.
   Coordinates are replaced by the canonical coordinate exactly as
   `remap_float_cell` does. **If the producer's cells are a second cover of
   faces the float path already covers** (two producers' cells on one face),
   do not canonicalize them: drop the duplicate producer's cells on crossed
   faces, so a crossed face is covered by the G-2D float trace only. Record
   which case it was.
4. **Then run the real cut** and report the R3 summary line, G-3A's `G-3A R4:`
   line, and the `G-2 L6 realize_tree:` line verbatim. Do NOT fix R5/R6 if they
   refuse: that verdict is the next packet's input.

## Anchors (verified 2026-10-31 at the G-3A merge, `ab421f74`; count exact)

| file | `rg` pattern | expect |
|---|---|---|
| `vendor/truck/truck-shapeops/src/boolean/nsplit.rs` | `FragmentGeometry::from_parts_with_sources\(` | 1 |
| same | `cell\.ids\(\)\.to_vec\(\)` | 1 |
| `vendor/truck/truck-shapeops/src/boolean/float_cover.rs` | `fn remap_float_cell\(` | 1 |
| same | `fn canonical_vertices\(` | 1 |
| `vendor/truck/truck-shapeops/src/boolean/contact.rs` | `RegularLeaf::graded_with_cell\(` | 1 |
| same | `RegularLeaf::certified_with_cell\(` | 1 |
| `vendor/truck/truck-shapeops/src/boolean/face_arrangement.rs` | `RegularLeaf::graded_with_cell\(` | 2 |
| same | `RegularLeaf::certified_with_cell\(` | 2 |
| `vendor/truck/truck-shapeops/src/boolean/nassemble.rs` | `pub fn local_vertex_identity\(` | 1 |
| same | `pub fn is_shared_identity\(` | 1 |

If a count differs, STOP: `ANCHOR_MISMATCH`.

## Callers

Link R3-split. `nary_split` is called from `realize_nary_from_contacts`
(`vendor/truck/truck-shapeops/src/boolean/nary.rs`, `rg "nary_split\(leaves,
&upgraded\)"`, count 1) on the production path from `realize_tree`. Its
signature is unchanged.

## Formal model

- **Lemma (connectivity)** as above. Consequence used: I-INC on each leaf
  implies one fragment-graph component per leaf (G-3A's H1).
- **Hypotheses, bound to measurements:**
  - H1 (measured by the orchestrator's probe, L0 of this packet) the foreign ids
    come from one regular-cell producer other than `remap_float_cell`; I-ID's
    violation is confined to the 14 listed faces.
  - H2 (geomap leaves) both leaves are closed with Euler characteristic 2 and
    every authored 1-cell used twice (GM-1), so all I-INC violations are on
    split faces.
  - H3 (geomap arcs; G-2D) every arc vertex already carries a SHARED id and a
    single canonical coordinate, so once I-ID holds, arc 1-cells pair across
    the pieces of a split face.
- **Grades:** unchanged; this packet changes identities, not decisions.

## Observables

- **L0** the probe's two numbers on your base (apply the probe patch in a
  scratch copy or temporarily, then revert): foreign ids 1366 on 14 faces;
  use histogram as above.
- **L1** `producer`: which constructor emitted the foreign ids, and whether it
  was case (canonicalize) or case (duplicate cover dropped).
- **L2** the `G-3B R3:` line on the real cut (expect foreign_ids=0,
  unpaired_cells=0), or the itemized R3 refusal.
- **L3** the `G-3A R4:` line (expect one component per leaf, conflicts 0) and
  the `G-2 L6 realize_tree:` line verbatim.

Run the real cut with
`CARGO_BUILD_JOBS=2 cargo test --profile quick -p truck123d --test g2_mono_cut_graded_cover -- --nocapture 2>&1 | grep -E "G-3B R3|G-3A R4|G-2 L6"`
— grep it; never paste the whole output into your context.

## Tests required (in `nsplit.rs`'s test module)

- `r3_refuses_a_foreign_identity_naming_the_face`: a regular cell whose vertex
  id 0 carries a coordinate different from leaf vertex 0 refuses, naming
  `(leaf, face, 0)`.
- `r3_refuses_an_unpaired_cell_naming_the_cell`: a cover where one 1-cell is
  used once refuses with the cell in the detail.
- `r3_accepts_a_plane_cut_box_with_every_cell_used_twice`: the existing
  plane-cut-box fixture (G-2D's `float_trace` tests) passes the checker.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| L2 0/0, L3 R4 passes, R5/R6 verdict reported | **R3 contract holds; R4 passes on the cut (row R4 -> R5/R6)** | the next packet from R6's verdict |
| L2 foreign 0 but unpaired > 0 | ids are canonical but some 1-cells still do not pair: T-junctions (an edge split at a seed on one face, not on the other) | itemize by cell; next packet: split both faces' edges at every seed |
| L1 two producers cover the same crossed faces | a stale TT-path cover overlaps the float trace | duplicates dropped (step 3); report counts |
| foreign ids remain after the fix | a second producer | report it; same fix rule |
| all hypotheses hold, conclusion fails | implementation bug | report the failing invariant |
| a value outside every enumerated class | the measurement is incomplete | STOP; report |

## Stop conditions

`ANCHOR_MISMATCH`, SPEC_GAP, or the budget: stop and write RESULT.json with what
you have.

## Done-when

- The 3 tests pass; `cargo test --profile quick -p truck-shapeops --lib
  boolean::nsplit boolean::nclassify boolean::float_cover` pass (scoped: the full
  boolean suite runs at merge); `cargo check -p truck-shapeops -p truck123d
  --all-targets` passes; rustfmt clean on changed files.
- RESULT.json at the worktree root: L0–L3 verbatim, `producer`, the outcome
  row. Committed. The probe patch is NOT committed.
