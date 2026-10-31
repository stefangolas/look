# WORK PACKET GM-3 — the R4 conflict site: measure the geometry and every possible cause of the out-and-back slits, and bound what a fallback could misclassify

Status: **READY** (authored 2026-10-31 under the stall review
`loop/STALL_REVIEW_2026-10-31.md`; owner: "measure the underlying geometry
and think broadly about the different possibilities"). Base:
integration/kernel-bg at or after the G-3C2 merge.

**Measurement only.** Production behaviour must not change: every `G-2 `,
`G-3C cover:`, `G-3C2 ` and `G-3B R3:` line of the g2 real-cut test must be
byte-identical before and after your change. That identity is a done-when.

```yaml
id: GM-3
class: measurement
crates: [truck-shapeops, truck123d]
needs: [G-3C2]
links: [R3-split, R4-classify]
target_level: 3
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/geomap.rs
  - vendor/truck/truck-shapeops/src/boolean/nclassify.rs
  - vendor/truck/truck-shapeops/src/boolean/float_cover.rs
  - vendor/truck/truck-shapeops/src/boolean/float_trace.rs
  - truck123d/src/realize/mod.rs
  - truck123d/tests/gm3_r4_conflict_site.rs
  - loop/geomap/f1__monocoque/gm3.json
budget: {turns: 80, ctx_tokens: 300000}
```

House rules: every cargo invocation goes through the queue (the `cargo` on
PATH IS the queue shim). Build with `CARGO_BUILD_JOBS=2`. In
`nclassify.rs`, `float_cover.rs`, `float_trace.rs` and
`truck123d/src/realize/mod.rs` you may ONLY add read-only accessors or a
non-refusing census function next to the production one. Production
function bodies and outputs stay unchanged. New code goes in `geomap.rs`.
**Do NOT run `cargo test -p truck123d --lib`** (~72 min). Never report a
FloatDecided value as certified. `// H-3` goes on the same line as any float
literal in a test. rustfmt changed files only. RESULT.json at the worktree
root. Commit your work.

## Why (measured, 2026-10-31 — G-3C2 RESULT, `loop/results/G-3C2.json`)

On the real cut (`mono_skin - mono_cavity`), R3 now passes
(`foreign_ids=0 unpaired_cells=0`). R4 refuses:

`R4-classify: fragments 3993 and 3992: T3 cycle conflict across trace 1-cell
(4611686018427387983, 5764607523185229825)`

In the same run, `slits_dropped=158`: **79 on leaf 1 face 140 and 79 on
leaf 1 face 153**. A slit is dropped by the backtrack loop in
`float_cover.rs` (`conformity.slits_dropped += 1`), wherever a face loop
walks A->B and then immediately B->A. The 158 lie on chains of ~0.5-unit
steps (march spacing), at distances 1.9e-4 .. 0.5. Per spec §19.3, a cycle
conflict falsifies A1, A2' or A3 in the data.

We do not know which case we are in. This packet tells us, before any fix
is designed. It also measures how much surface a FloatDecided
point-in-solid fallback could misclassify. The owner has not approved that
fallback and will decide on these numbers.

## The possibility space (enumerated; the result must place every observation in one row)

**Slit causes (S):**

| id | cause | signature in the data |
|---|---|---|
| S1 | dangling trace: the chain's far end is a free end in the face interior (incomplete trace) | far end > POINT_TOL from every face side and every other arc; no seed there |
| S2 | non-conforming endpoint: the true curve reaches the side, but the endpoint is off the side by more than POINT_TOL (a G-3C conformity miss) | far end within ~1e-6 of a side but > POINT_TOL |
| S3 | seam / periodic chart: the arc crosses the seam of a periodic surface and re-enters on the other side | face 140/153 surface periodic or closed in u or v; far end on or near the seam parameter |
| S4 | duplicate 1-cell: the same chain appears twice (two traces, or both operands' copies) with the same ids, so the walk is out-and-back | two arc records with the same id sequence (or reversed) on the face |
| S5 | tangential or branch point: the intersection is singular at the far end (curves meet or terminate) | min `|n0 x n1|` along the chain, near the far end, at or below `SINGULAR_SIN`; the diagnostic march stops `singular` |
| S6 | partner continuation missing: the true curve leaves partner face B through B's trim edge and continues against B's neighbour B', but no (A, B') arc exists (H-16 class) | far end on the partner's trim edge; the diagnostic continuation march (L4) carries on across B' |
| S8 | edge-hugging arc: the arc runs along (within tau of) a trim edge of the face or of its partner (GEOMETRY_PATTERNS "a curve hugging a face edge", RZ-75), so it lies on the boundary and the walk retraces it | max distance from chain points to the nearest trim edge (own face and partner) <= tau_in along most of the chain |
| S9 | shared ruling: both surfaces are ruled along the chain (the lofts are linear in one direction), so they meet along a straight line at a shallow or tangent angle | chain straightness (max deviation from its chord); the angle between each surface's ruling direction and the chain; `|n0 x n1|` along it |
| S7 | none of these | STOP and report |

**Measured before authoring (G-3C2 RESULT, slit coordinates):** the two
chains are exact mirror images across y = 0 (face 140: x -565.9..-539.4,
y 88.6..107.4, z 657.2..659.7; face 153: the same with y negated; 79 slits
and total length 32.65 each). Each is a **straight** ~32.6-unit segment,
direction (-0.81, +-0.58, 0.08): the total length equals the span. Straight
intersections between curved lofts are not generic, so S8 and S9 are the
leading candidates. L2 must report straightness, distance to trim edges
and ruling alignment for every chain.

**Conflict causes (C), from spec §19.3:**

| id | cause | signature |
|---|---|---|
| C1 | the conflict sits on a slit face: a non-separating trace 1-cell (A2' fails) | fragments 3992/3993 on leaf 1 face 140 or 153; the conflicting cycle crosses a slit chain's cell |
| C2 | an authored 1-cell whose interior touches the other leaf (A3 fails: coincident edge) | a cycle cell tagged authored with its midpoint within tau of the other leaf's boundary |
| C3 | a mis-tagged cell (trace tagged authored, or the reverse) | the cell's tag disagrees with its provenance (arc id vs source edge) |
| C4 | a fragment that is not one connected open 2-cell (A1 fails) | the fragment's loops enclose two separate regions, or it touches the other leaf's boundary in its interior |
| C5 | none of these | STOP and report |

## Observables

- **L0 (baseline identity).** Run the g2 real-cut test on your base. Record
  the `G-3C2 census:`, `G-3C cover:`, `G-3B R3:` and `G-2 L6 realize_tree:`
  lines verbatim. After your change, the same lines must be byte-identical.
- **L1 (the conflict).** For fragments 3992 and 3993: `(leaf, face)`, the
  fragment's area in uv and in model space (triangulated, with the
  triangulation's chordal bound stated), the conflicting cell's kind and
  provenance, and the **conflicting cycle**: the two propagation paths
  from the seed(s) that meet at the conflict, as a list of
  `(fragment, leaf, face, crossed cell, cell kind)` steps. Get it from a
  non-refusing census copy of `nary_classify`'s propagation that records
  each label's parent, without changing `nary_classify`. Place the
  conflict in C1..C5.
- **L2 (each slit chain).** For each maximal out-and-back chain on faces
  140 and 153: the number of segments; both ends in 3D and uv; each end's
  distance to the nearest face side (in uv and model space) and to the
  nearest other arc; the arc id(s) and the seed id(s) at each end; whether
  any end is a seed; the partner leaf and face; and whether a second arc
  record with the same id sequence exists (S4). Along the chain, give the
  min and max of `|n0 x n1|`, and their values at the far end. Give the
  surface type of faces 140 and 153 and whether each is periodic or closed
  in u or v, with the seam parameter (S3). Place each chain in S1..S7.
- **L3 (mirror).** Test whether faces 140 and 153 are mirror images:
  find the reflection plane that best maps 140's sampled points to 153's,
  and its max residual. Do the same for the two chains. Report whether
  the two chains fall in the same S row.
- **L4 (diagnostic continuation, read-only).** From each chain's far end,
  run `march_intersection` (float_march.rs) in both directions as a
  diagnostic only. When it stops `partner_domain`, restart it on the
  partner's adjacent face across that trim edge, up to 8 hops. Record the
  stop sequence, the total length, and where it ends (a seed, an existing
  arc, a face side, or a singular point), plus the max Newton residual.
  This march must NOT feed the cover or any production structure.
- **L5 (at-risk bound for the fallback).** For the connected component of
  fragment 3992 (the fragments R4 reaches before the conflict): the count
  and total model-space area. For each fragment in it, report three
  labels: the propagated label from each of the two conflicting paths, and
  a diagnostic point-in-solid label against the partner leaf. Use 3
  axis-direction rays from a point at least 1/4 of the fragment's inradius
  inside it, and report the agreement and the sample point's distance to
  the partner's boundary. Give the total area on which the labels
  disagree: that is the area a fallback could get wrong. If REF-1's STL
  (`loop/references/f1_monocoque_cut_occ.stl`) is readable, also report
  whether each fragment's sample point lies on OCC's result boundary
  (distance to the nearest STL triangle, against REF-1's tolerance).

Write all of L1-L5 to `loop/geomap/f1__monocoque/gm3.json`, deterministic.
Run it twice; the two outputs must be byte-identical.

**Reuse across rows (required).** Implement L1 and L2 (and L3's chain
comparison) as row-agnostic public functions in `geomap.rs`. They take the
leaves, the cover and R3's fragments, and know nothing about mono:
`slit_census(...)` places **every** face with dropped slits in S1..S9, not
only faces 140/153, and `r4_conflict_site(...)` returns the conflict path
and its C row, or `None` when R4 passes. The mono test calls them. GM-2
will call them on every row that reaches R3, so a slit or conflict cause
found here becomes a column in the coverage matrix and is not rediscovered
row by row. L4 and L5 may stay mono-specific.

## Formal model

- **Objects:** the cut's leaves, R3 fragments with their 1-cell tags (G-3B
  canonical ids), the float cover's face loops before and after the slit
  drop, G-2D's arcs and seeds, `march_intersection`, and the REF-1 STL.
- **Hypotheses to test, each bound to an observable:**
  - H-17 (L1) the conflict lies on a slit face (C1).
  - H-18 (L2) the 158 slits are two chains, one per face, in a single S row.
  - H-19 (L3) faces 140 and 153 are mirror images, and their chains are in
    the same S row.
  - H-20 (L5) the at-risk area is small next to the cut's surface area.
    Report the ratio; the owner sets the bar.
- **Grades:** everything here is diagnostic. The L4 marches and L5
  point-in-solid labels are FloatDecided and must be reported as such.
  Nothing is promoted.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| C1 + S1/S6, L4 reaches a seed/arc/side with no `singular` stop | the trace is incomplete and the true curve is traceable | design packet: complete the trace (from L4's continuation rule), re-run R4 |
| C1 + S2 | G-3C conformity miss | small amendment to G-3C's side placement |
| C1 + S3 | seam handling in the float chart | design packet: seam-aware arcs (split at the seam) |
| C1 + S4 | duplicate arc records | design packet: dedup arcs by identity at the source |
| C1 + S8 | the arc coincides with a trim edge | design packet: identify the arc with the existing edge (one 1-cell, tagged as both trace and authored) instead of inserting a second copy |
| C1 + S9 | shared ruling, shallow or tangent contact along a line | if `|n0 x n1|` is above SINGULAR_SIN, the transversal path; otherwise G-5 (TAN-SNAP) is on the critical path: owner decision |
| C1 + S5 (singular far end) | tangential contact | G-5 (TAN-SNAP) is on the critical path; owner decision |
| C2, C3 or C4 | the conflict is unrelated to the slits | design packet from the measured cause; the slits become their own item |
| L5 disagreement area is 0 | both propagations and the point test agree everywhere except the conflict cell | the fallback is low-risk; owner decision |
| S7 or C5 | the enumeration is incomplete | STOP; report everything measured |

## Anchors (verified 2026-10-31 at 7dcbc5bf; count exact, `rg -c`)

| file | pattern | expect |
|---|---|---|
| `vendor/truck/truck-shapeops/src/boolean/nclassify.rs` | `T3 cycle conflict across` | 1 |
| same | `fn nary_classify\(` | 1 |
| `vendor/truck/truck-shapeops/src/boolean/float_cover.rs` | `conformity.slits_dropped \+= 1` | 1 |
| `vendor/truck/truck-shapeops/src/boolean/geomap.rs` | `pub fn geometry_map\(` | 1 |
| `vendor/truck/truck-shapeops/src/boolean/float_march.rs` | `pub enum MarchStop` | 1 |

If a count differs, STOP: `ANCHOR_MISMATCH`.

## Done-when

- L0 identity holds (the listed g2 lines are byte-identical before and after).
- `gm3_r4_conflict_site` runs twice with byte-identical `gm3.json`.
- `slit_census` and `r4_conflict_site` are public in `geomap.rs`, carry no
  row-specific constants, and have one unit test each on a synthetic
  fixture: an out-and-back chain is placed in S1, a duplicate arc in S4, and an arc along a trim edge in S8.
- `cargo test --profile quick -p truck-shapeops --lib boolean` passes,
  apart from failures that also fail on base (list them).
  `cargo check -p truck-shapeops -p truck123d --all-targets` passes.
  rustfmt is clean on changed files.
- RESULT.json: L0-L5 summaries, the S and C row for every chain and the
  conflict, H-17..H-20 each marked held / failed / unmeasured, and the
  outcome-table row. Committed.
