# R2–R6 soundness audit (2026-11-16)

An audit of every topological decision on the boolean path (seeds to
assembly) against the theory of record
(`docs/EXACT_IDENTITY_AND_ARRANGEMENT_THEORY.md`). It answers the owner's
question: what is missing with respect to formally sound math and logic.

For each decision: what it means formally, what the code does, and a
verdict:
- **sound**: exact, or graded under a stated tolerance that can be justified;
- **graded-ok**: tolerance-based but bounded and recorded;
- **unsound**: proximity or heuristic standing in for a decision that has a
  formal answer.

Evidence level:
- **[traced]**: verified today by following a real failure through the code;
- **[read]**: assessed from the code and constant inventory, not traced.

## Summary: the eight structural gaps

| | Gap | Where | Explains |
|---|---|---|---|
| G1 | No single identity authority: "same point" is decided in about 9 places | R2 seed union, 6 cover weld/snap passes, DCEL vertex merge, R6 weld | m009, m017, drivetrain slits, the two-table bug |
| G2 | The 2D arrangement uses float intersections, endpoint snapping and ignored overlaps; no exact predicates | `build_dcel_with`, `intersect_segments` | m025 triple points, m017 duplicate lines, stray local ids |
| G3 | A curve's end is *matched* to a nearby seed by distance instead of *computed* as the root of the crossed boundary edge against the other surface | `match_exit_seed` (16 tolerance branches) | m017 (13 um skew edges), m017 mirror (no seed on a flush cap) |
| G4 | A march runs over the whole parameter square, not the face's trim | `march_intersection` domain | corner m003 (overshoot past a triangle's diagonal) |
| G5 | Fabricated topology patches missing incidences: bridges to the boundary, 1e-6 "spike" stubs | `build_dcel_with` bridges; `border_split_spike`, `edge_split_spike`, `point_contact` | m017 R4 (partnerless spikes) |
| G6 | Curve uniqueness (one curve traced once) is decided by geometric similarity ratios, not by construction | retrace drops (`INTERIOR_RETRACE_RATIO` 5e-2, tail 1e-2), `drop_coincident_runs` (5e-2 coplanar) | m003 arc 369 (a retrace survived), duplicate traversals |
| G7 | Near-degenerate incidences (vertex/edge/face nearly touching, 1e-6 to 0.1 mm) have no classified policy; whichever pass's tolerance fires first decides | spread over G1–G6 | m001, m003, m009, m028, m002 |
| G8 | Coplanar faces go through a separate imprint path whose points are not in the identity table | `coplanar_imprint`, the coplanar seed skip | m017 mirror (flush caps) |

G7 is the configuration space the owner asked about. There are seven
incidence types: V≈V, V≈E, V≈F, E≈E, E≈F, F≈F and tangency. The 1e-6 to
0.1 mm band is where none of them is decided in one place. G1–G6 are why
each fix so far looked specific: a consequence of one G7 cell surfaces in
whichever of G1–G6 handles it, and was patched there.

## R2: seeds and the trace (`float_trace.rs`)

| Decision | Formal meaning | Code | Verdict |
|---|---|---|---|
| Edge × face root | A point of `E ∩ F` inside both domains; for a straight edge against a flat facet, an LPI (exact) | Newton roots, dedup on the edge parameter `ROOT_TAU_TOL` 1e-7, uv snap onto the square 1e-9 | graded-ok for transversal roots. **Unsound near a trim boundary:** inside/outside is decided by tolerance, so a skew edge pair (E≈E) can leave seeds on both neighbours, or on neither [traced: m017, m003] |
| Coplanar seed skip | F≈F: the crossing is decided in the plane | Seeds against coplanar faces are dropped; the imprint handles them later | **Unsound as a split responsibility:** the trace needs those points at march ends and cannot see them (G8) [traced: m017 arc 6464] |
| March domain | The curve on the *trimmed* face | Stops at the unit square or the partner's domain | **Unsound on trimmed faces:** runs past a triangle's diagonal (G4) [traced: m003 arc 369] |
| End of a march | The root of the crossed boundary edge against the other surface | `match_exit_seed`: the nearest seed within tau_in = 0.1 mm, with pair, other, neighbour, mirror and ridden special cases (1.5 steps) | **Unsound (G3).** A proximity match at 0.1 mm, larger than the features it must separate; sensitive to 1e-9 overshoot [traced: 2aa87684] |
| Exact planar path | The chord between the two LPIs | `LOOK_PLANAR_PATH` (off) | sound in itself; inconsistent with marched neighbours until G1/G2 are fixed |

## R3: cover passes (`float_cover.rs`, in pipeline order)

| Decision | Formal meaning | Code | Verdict |
|---|---|---|---|
| Seed identity | Exact equality (planar), or a graded near-miss policy per G7 cell | Union rules: corner, same-edge and vertex-on-face up to tau_in, rounding 1e-6; planar pairs exact (a356e07a); applied most certain first (slice 2) | improving; **still unsound for curved pairs** (a 0.1 mm transitive snap) [traced] |
| A second identity table | Must not exist | The fallback built its own without leaves | **unsound**, fixed in slice 2 [traced] |
| Retrace / duplicate drops | One curve, one 1-cell, by construction | Similarity ratios 5e-2 / 1e-2, the first-segment skip (now by identity) | **unsound (G6)** [traced: m003; read: ratios] |
| `weld_triple_points` | One TPI on three faces | A float crossing per face, grouped "within one segment", welded at the mean | **unsound (G2)**; the multi-crossing fix 08ae2839 [traced: m025] |
| `weld_coincident_arc_points` (1e-6), `weld_arc_points_onto_seeds` (1e-9), `unify_coincident_shared_points` (1e-6), `snap_arc_points_onto_corners` (1e-6 / 2e-5) | Lookups in the identity table | Proximity re-decisions after identity was decided | **unsound (G1):** order-dependent and not transitive-safe [read] |
| `snap_dangling_ends_onto_shared_edges` | An end is on an edge iff it is that edge's root | Moves an end up to **tau_in** onto an edge | **unsound (G1/G3):** a 0.1 mm move hides an unmatched end [read] |
| `insert_arc_t_junctions` | Every arc end incident to another arc's interior | uv gap 1e-9, or for coplanar tags a chord ratio of 5e-2 × segment; had to be run twice (6f5cc4bc) | **unsound (G2):** incidence belongs in the arrangement with exact predicates; the order dependency shows it [traced] |
| `share_edge_splits` / partner cut | A split of an authored edge is shared by both its faces | Propagates non-seed ends on an edge to the other face | graded-ok in intent; its on-edge test is by uv tolerance [read] |
| `coplanar_imprint` | F≈F: an exact 2D overlay in the shared plane | Exact chords, uv snap 1e-9 | **mostly sound**; its crossing points are not registered (G8) [traced] |
| `drop_coincident_runs` | Two curves on one face are one 1-cell iff the same carrier between the same ends | Same ids plus a 1e-6 ratio (5e-2 for coplanar tags) | graded-ok at 1e-6; **unsound at 5e-2** [read] |

## R3: arrangement (`face_arrangement.rs`)

| Decision | Formal meaning | Code | Verdict |
|---|---|---|---|
| Segment crossing | orient2d signs (exact) | Float parameters, clamped; `close_points` 1e-12 snaps to endpoints | **unsound (G2)** [read] |
| Collinear overlap | A shared 1-cell (theory A2) | `Hit::Overlap` → nothing | **unsound (G2)** [traced] |
| Vertex merge | Identity from the table | `canonical_points` / `DcelVertexIndex` merge margins; crossings get new face-local ids | **unsound (G1/G2):** the source of stray local ids [read] |
| Arc end not on the boundary | A dangling end is an error to report | A **bridge** segment to the nearest boundary point within the tube radius | **unsound (G5):** fabricates topology [read] |
| Ring split at boundary ends | The ring is split at every incident end | `ring_ends` within 1e-12 | graded-ok [read] |

## R4 / R6 (`nclassify.rs`, `nassemble.rs`)

| Decision | Formal meaning | Code | Verdict |
|---|---|---|---|
| Coincident fragment with another leaf | Exact coplanarity / face classes | Sampling with bands 1e-9, floor 1e-6, sine 1e-6; the exact normal rule at the signatures (4ed61b02) | graded-ok; should read the coincidence classes [read] |
| T3 propagation | The partner leaf is known on every trace 1-cell | Refuses partnerless cells (spikes, some fallbacks) | sound as a check; the failures are G5 upstream [traced: m017] |
| R6 vertex weld | Identity from the table | Position weld `SHARED_CELL` 2e-9 / `AUTHORED_CELL` 2e-6 | **unsound (G1):** a weld at the end means stages upstream disagreed [read] |

## What a sound pipeline needs (the fix list)

In dependency order. Each closes gaps, not cases.

1. **Identity table as the only authority (G1).** One object built once, passed to every stage. The weld/snap/unify passes become lookups or are retired. Any proximity decision after the table is built is a bug. Includes registering imprint points (G8) and crossings (G2).
2. **Computed curve ends (G3) and trim-aware marches (G4).** A march stops at the face's trim. Its end is the root of the crossed trim edge against the other surface: a seed by construction, found or created there, never matched by distance.
3. **Exact arrangement (G2, G5).** orient2d-based crossing and incidence; overlaps merged; crossings registered in the table; no bridges and no spikes. Ring vertices are inserted directly. An end off the boundary is a reported error.
4. **Uniqueness by construction (G6).** Each curve component is traced once from a seed, and consumed seeds are marked. Retrace similarity ratios are retired.
5. **A G7 policy table.** For each incidence type and distance band: merge (graded Snapped) or keep (a sliver, handled by 1–3). Decided in the identity table, tested by a synthetic fixture grid (7 types × distances 1e-9 to 1e-1).

Items 1–3 are the theory doc's §8 steps 2–4, extended by G3–G5, which that
doc did not list. They come from this audit.
