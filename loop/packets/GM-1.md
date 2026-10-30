# WORK PACKET GM-1 — the monocoque cut's geometry map: measure every enumerated pattern and the R4 hand-off, before G-3 is authored

Status: **READY** (authored 2026-10-30 under ORCHESTRATOR "Directive: measure
the possibility space first"). Base: integration/kernel-bg at or after the
commit that adds `loop/GEOMETRY_PATTERNS.md`. Read that file first: every row
whose status is `booked (GM-1)` is a field this packet must produce.

**Measurement only.** Production behaviour must not change: the g2 real-cut
test's output (all `G-2 ` lines) must be byte-identical before and after your
change. That identity is a done-when.

```yaml
id: GM-1
class: measurement
crates: [truck-shapeops, truck123d]
needs: [G-2D]
links: [R0-normalize, R2-contact, R3-split, R4-classify]
target_level: 3
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/geomap.rs
  - vendor/truck/truck-shapeops/src/boolean/mod.rs
  - vendor/truck/truck-shapeops/src/boolean/float_trace.rs
  - vendor/truck/truck-shapeops/src/boolean/float_cover.rs
  - vendor/truck/truck-shapeops/src/boolean/nclassify.rs
  - truck123d/src/realize/mod.rs
  - truck123d/tests/gm1_mono_geometry_map.rs
  - loop/geomap/f1_monocoque.json
```

House rules: all cargo invocations go through the queue (the `cargo` on PATH
IS the queue shim). New modules carry `#![deny(clippy::unwrap_used)]` (H-1).
`mod.rs` changes by exactly one line (`pub mod geomap;`). In
`float_trace.rs`, `float_cover.rs`, `nclassify.rs` and
`truck123d/src/realize/mod.rs` you may ONLY add read-only accessors or a
non-refusing census function next to the production one; the production
functions' bodies and outputs are unchanged. **Do NOT run the full
`cargo test -p truck123d --lib` suite** (~72 min). Test scope:
`cargo test -p truck-shapeops --lib boolean`, the g2 real-cut test (before
and after, outputs compared), the new gm1 test (twice),
`cargo check -p truck-shapeops -p truck123d --all-targets`. Commit your work.

## Why

Two weeks of packets (`loop/GEOMETRY_PATTERNS.md`) stalled on facts about
the input that one measurement would have shown in advance; the worst sat
under three packets (trim loops transposed against their surface, edge-side
gap ~1e2). The row is now at R4. Before G-3 is written, we measure the whole
enumerated possibility space for this row once, and the R4 hand-off in
detail.

## Formal model

**Objects.** The cut `mono_skin - mono_cavity` from the recorded fixtures
(as in `truck123d/tests/g2_mono_cut_graded_cover.rs`): its leaves
(`LeafSolid`), their faces, shared edges, operand pairs, G-2D's traced arcs,
R3's 4152 fragments, R4's classification.

**Invariants the map checks (each a field; each a known value if the theory
holds):** every leaf closed with every undirected edge used by exactly two
faces; every shared edge evaluates to the same model curve from both faces
(side gap ~1e-12 after G-2D); every traced arc is transversal; every
fragment's seed lies strictly inside its own fragment; T3: adjacent fragments
of one leaf ACROSS AN ORIGINAL EDGE classify identically, while fragments
across an INTERSECTION ARC may differ in the other leaf's bit.

**Hypotheses of this measurement (instrument soundness):**
- H1 each field's formula is implemented as stated: a known-answer control
  on synthetic geometry (box, cylinder, a plane-cut box) per field family,
  positive and negative — L0 measured.
- H2 the hooks do not change production: g2 output byte-identical — L0
  measured.
- H3 the map is deterministic: two fresh runs byte-identical — measured.

**Enumerated hypotheses for R4 (the map must decide each one; G-3 is
written from the answer).** R4 refuses: "fragments 3836 and 3922: adjacent
fragments classify different sides". Reading `nclassify.rs`:
- R4-a **seed reuse**: the first seed candidate is
  `eval_fragment_face(leaf, provenance, [0.5, 0.5])`, i.e. possibly the
  centre of the whole authored face, so every piece of a split face may
  get the SAME seed. Measure (geomap): per split face, the number of
  distinct seeds among its pieces, and whether each piece's seed lies
  inside that piece's own sub-loop.
- R4-b **adjacency across intersection arcs**: `adjacency_pairs` joins any
  two fragments of one leaf that share an undirected 1-cell, including a
  1-cell lying ON a traced intersection arc, across which the other leaf's
  bit legitimately flips. Measure (geomap): for every adjacent pair, whether
  the shared 1-cell is an original authored edge or an intersection arc;
  disagreeing pairs by that class.
- R4-c **faceted membership**: `ray_parity` casts against a triangle fan of
  each authored face loop's VERTICES, not the curved surface. A seed close
  to a curved face of the other leaf can get the wrong parity. Measure
  (geomap): per seed, the distance to the other leaf's exact surface and to
  its fan; count seeds whose parity differs between the fan and an exact
  ray cast (exact ray–NURBS hits by Newton, float, FloatDecided). Also fan
  validity: faces whose loop is non-convex in its own plane (a fan
  triangulation is then wrong).
- R4-d **seeds on or near the boundary**: count seeds within the
  `BOUNDARY_BAND` and within `tau_in` of the other leaf.
- R4-e **an implementation bug elsewhere**: if R4-a..d all read clean on
  every disagreeing pair, itemize the pairs with full geometry.

For each of the 3836/3922 pair AND every other disagreeing adjacent pair
(run a non-refusing census of the classifier, not the first refusal only):
which of R4-a..e applies.

## What you measure (the map: `loop/geomap/f1_monocoque.json`)

One JSON with a header (`base` sha, fixture file hashes, command, wall,
`tau_in`) and these sections; every field gives counts, min / median / max
and the worst items with identities `(leaf, face[, edge])`:

- **faces** (P1–P8): `kind` histogram (net / quad / triangle / ngon /
  spline_netless); `trim_surface_corner_gap` (each loop vertex vs the surface
  at its trim corner parameter); `bbox_vs_net_hull` excess; `trim_is_simple`,
  `trim_vertex_count`; `net_periodic_closure_gap`; orientation (parameter
  normal vs outward normal from loop order, at the face centre and corners);
  `min_jacobian`, `collapsed_edges`.
- **edges**: `side_gap` (each shared edge sampled from both faces, model
  units); `orientation_agrees`; edge-use histogram per leaf.
- **leaves**: closed, Euler characteristic, face/edge/vertex counts.
- **tree** (T1): duplicate leaf digests before interning.
- **pairs** (C1–C3), over G-2D's 160 traced arcs: `normal_angle_along_curve`
  (min per arc; counts below 1, 5, 15 degrees); `curve_to_trim_distance` (min
  per arc, excluding the arc's own end seeds); `coincidence_candidates`
  (operand face pairs with sampled two-sided distance below `tau_in` over a
  positive area).
- **seeds** (C4, C5): copy G-2D's degree histogram and items.
- **fragments**: count by grade; area min / median / max; pieces per split
  face; adjacency pairs by shared-1-cell class (original edge / intersection
  arc).
- **handoff.R4**: the classifier census: sides per fragment, every
  disagreeing adjacent pair with its R4-a..e attribution.
- **handoff.R6 (S3, prediction for G-3)**: for each traced arc, the model
  gap between the arc as bounded by the pieces on face A and on face B
  (sampled); and whether R3's 1-cells on the two sides of an arc share
  vertex ids (one topological edge) or are separate.

## Controls (binding)

- A unit box, a cylinder, and a box cut by a plane: each field family reads
  its known answer (side gap 0, orientation agrees, angles 90 degrees, Euler
  characteristic 2, ...).
- **Negative:** a fixture with one face's trim loop deliberately transposed
  reads a large `trim_surface_corner_gap` and `side_gap`; a fixture with a
  flipped face reads `orientation_agrees = false`.
- The production g2 output before/after is byte-identical.

## Pre-registered outcome table

| Observation | Meaning | Next move |
|---|---|---|
| R4-a dominates (pieces of a split face share one seed) | the classifier seeds faces, not fragments | G-3 item 1: seed each fragment inside its own sub-loop |
| R4-b dominates (disagreements across intersection arcs) | T3 adjacency must exclude arc 1-cells | G-3 item 1: tag arc 1-cells at R3, adjacency over original edges only |
| R4-c dominates (fan vs exact parity differ) | membership must use the exact surfaces | G-3 item 1: exact (float-graded) ray parity |
| R4-d dominates | seeds too close to a boundary | G-3 item 1: seed selection away from boundaries |
| several apply | each counted | G-3 addresses them in count order |
| all hypotheses hold, conclusion fails (R4-a..d all clean, still disagreeing) | implementation bug | itemize the pairs with geometry; G-3 bisects the code against T3 |
| any face/edge/pair field reads a value outside every enumerated class | the map is incomplete | STOP; add a row to `GEOMETRY_PATTERNS.md`; report |
| any P/T/C field shows a large defect (e.g. side_gap > tau_in somewhere, orientation disagreements, netless faces on the cut) | a latent input fact the next stages will meet | itemize; becomes a named G-3 hypothesis |
| g2 output changes | the measurement leaked into production | STOP; reject |

## Cost model (stated BEFORE the run)

Per-face and per-edge sampling over a few thousand faces, 160 arcs, 4152
fragments: **under 3 minutes** per run at the quick profile. Exact ray casts
for R4-c only for seeds within a stated distance of the other leaf. Wall > 5x
-> STOP, report the time split.

## Done-when

- `loop/geomap/f1_monocoque.json` written by the gm1 test, deterministic 2x,
  every `booked (GM-1)` field of `GEOMETRY_PATTERNS.md` present.
- Controls green; `cargo test -p truck-shapeops --lib boolean` green; g2
  output byte-identical before/after; `cargo fmt` (rustfmt on changed files
  only) clean; scoped `cargo check`.
- RESULT.json AT THE WORKTREE ROOT: the outcome-table row filled from the
  map, R4-a..e counts, the largest defects per section, observations
  separated from hypotheses. Committed. No file outside write_allow touched.
