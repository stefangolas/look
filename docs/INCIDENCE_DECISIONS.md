# Incidence decision inventory (X1)

Status: **current**, 2026-11-24 (session 2h, auth43 tree). Companion to
`docs/INCIDENCE_AUTHORITY_PLAN.md`. Reading only: nothing here changes
behaviour.

Purpose: every place in the boolean pipeline that decides an *incidence*
question (is this the same point, is this point on that edge, is this run that
edge, does this end meet that side, do these pieces pair), with the measure and
threshold it uses. Two sites answering one question with different measures are
a **disagreement**: geometry between their thresholds gets two answers, and
the pipeline refuses there (R3 unpaired cells, R6 non-manifold). The
independent deciders listed below are the work list for X2-X7.

Method: every comparison of a distance against a tolerance in the eleven
boolean source files (389 candidates; 322 in production code after removing
tests, audits and censuses), read and classified by function. Numeric guards
(Newton convergence, degenerate lengths such as `< 1e-300`, parameter-range
clamps) are listed only where they decide incidence.

## Tolerances in use

| name | value | scale | where |
|---|---|---|---|
| identity band `SAME_POINT * scale_of` | 1e-6 × (1 + max\|x\|) | **relative** (≈ 3.8e-3 mm at \|x\| ≈ 3800) | `incidence.rs` (the table), `identity_table.rs`, `membership.rs`, rule A/B/C |
| `SAME_POINT_ACROSS_LEAVES` | 1e-6 | **absolute** | `float_cover.rs` (≈ 30 sites) |
| `SAME_POINT` (plane overlay) | 1e-6 | absolute at 3 of 4 naming sites | `plane_overlay.rs` |
| `PLANAR_SAME_POINT` | 1e-6 | absolute | `float_trace.rs` seed dedup |
| `tau_in` | 0.1 mm | absolute | trace (15 sites), cover (15), R4 (1), R6 (1) |
| `POINT_TOL` | 1e-12 | **uv**, absolute | face arrangement, cover uv tests |
| uv side tests | 1e-9, 1e-6, 1e-4 | uv | cover, trace |
| exactness (tonight) | 1e-9 × scale | relative | foreign runs, rule B/join interior |
| `SAMPLE_SAG` | 1e-3 mm | absolute | border-arc chord midpoints |
| `ON_STRETCH` | 1e-3 | absolute | shared-edge flip |
| `ROOT_TAU_TOL` | 1e-7 | edge parameter | root dedup |

**Finding 1 (systematic).** The table's "same point" is scale-relative
(≈ 3.8e-3 mm on the F1 and hypercar coordinates); the cover's
`SAME_POINT_ACROSS_LEAVES` and the overlay's `SAME_POINT` are absolute 1e-6,
**about 3800× tighter there**. Between 1e-6 and the band, the table says one
point and these passes say two. This is why `unify_face_placements` never
repaired drivetrain m028's class 0x59 (four uvs, misses 5e-4 .. 4.4e-3 mm).

**Finding 2.** `tau_in` (0.1 mm) still decides identity in the trace (exit
matching, root acceptance, seed dedup) and in several cover and assembly
sites: two to five orders of magnitude looser than the band.

**Finding 3.** Identity decided in **uv** (1e-6, 1e-9, 1e-4 uv) in several
sites. A uv tolerance is not a distance: its 3D meaning varies with the face's
parameterization (m028 face 2:30: 8e-4 uv ≈ 4e-3 mm).

## Decisions by question

Class: **A** authority (the table, band), **R** reads an authority's answer,
**E** exactness predicate (consistent with any band), **I** independent
decider (its own measure: the work list), **N** numeric guard.

### Q1. Is an edge-face root real?

| site | measure | threshold | class |
|---|---|---|---|
| `float_trace.rs:707,942` `edge_face_roots` | edge point vs other surface | gap ≤ tau_in | **I** |
| `float_trace.rs:955` root dedup | edge parameter | ≤ 1e-7 | N |
| `float_trace.rs:580` `root_onto_side` | residual, move | 1e-9 × scale, 1.5e-8 × scale | E |
| `float_trace.rs:2385,3271` `trace_operands` | seed edge-side gap | > tau_in → refuse | **I** |

A root 0.05 mm off the other surface is accepted as a crossing. The band would
accept ≤ 3.8e-3.

### Q2. Are two seeds the same point?

| site | measure | threshold | class |
|---|---|---|---|
| `float_cover.rs:2234` `seed_identities_with` corner rule | 3D distance | ≤ tau_in, then each on the other's edge within band (auth35) | I → A |
| `float_cover.rs:2261,2405,2443` unions | 3D distance | 1e-6 absolute | **I** |
| `float_cover.rs:2520` union diameter (auth42) | class diameter | band | A (never fired on the refusals) |
| `float_cover.rs:1651,1687` `seed_groups_agree` | uv | 1e-6 uv | **I** (uv identity) |
| `float_trace.rs:1158-1160` `interior_seeds` | 3D and uv | tau_in and 1e-6 uv | **I** |
| `float_trace.rs:2646` | 3D | `PLANAR_SAME_POINT` 1e-6 abs | **I** |
| `float_trace.rs:2765` | 3D | tau_in | **I** |
| `float_trace.rs:3212,3241,3323` free-seed dedup | 3D | 1e-6 × tau_in = 1e-7 abs | **I** |
| `identity_table.rs:400` `seed_vertex_renames` | 3D | band | A |
| `identity_table.rs:481,492` vertex classes | 3D | `SAME_POINT` 1e-6 abs | **I** (the table's own vertex classes are absolute) |
| `incidence.rs:2112,2236,2445` list collisions | 3D | band | A |
| `incidence.rs:2145` `renamed` (auth43) | 3D, to final winner | band | A |

Seven different measures of "same seed". Only the table's are the band.
Pairwise rules chain through union-find and renames (m028: one class over
6e-3 mm). The auth42 diameter rule never fired, and the chain was in the
table's renames (auth43 bounds it).

### Q3. Which seed does a traced exit end at?

| site | measure | threshold | class |
|---|---|---|---|
| `float_trace.rs:3567,3602,3651,3685` `match_exit_seed` | 3D | ≤ tau_in | **I** |
| `float_trace.rs:3600` riding exit | 3D | 1.5 × march step | **I** |
| `float_trace.rs:3704` near-seed report | 3D | 10 × tau_in | diagnostic |
| `float_trace.rs:3501-3589` | uv boundary | 1e-9 uv | E |
| `float_cover.rs:1334` `end_identity` (fallback ends) | 3D | tau_in | **I** |
| `float_cover.rs:10305` `fallback_end_edge_without_seed` | 3D | tau_in | **I** |
| `incidence.rs` rule C (auth35) | name off the edge, exit on it | band | A (repair of Q3) |

Root of corner m015 (seed 3.82e-3 off, band 3.77e-3) and of m028's name
spread. The trace names an end after any seed within 0.1 mm.

### Q4. Is a point on an edge, and on which list?

| site | measure | threshold | class |
|---|---|---|---|
| `incidence.rs:1962-1983` `EdgeLists::build` | projection gap, ends | band | A |
| `incidence.rs:1413` `on_edges` | projection gap | band | A |
| `incidence.rs:1459` `vertices_on_other_leaves` | band, ends | band | A |
| `incidence.rs:2969,3106-3109` rules A, B | band | band | A |
| `incidence.rs:3093,3283` interior points (auth40) | exact or uv on side | 1e-9 × scale or 1e-12 uv | E |
| `incidence.rs:3276` join | band | band | A |
| `float_cover.rs:2051,2055` `cross_leaf_missing_splits` | uv foot | 1e-9 uv | **I** |
| `float_cover.rs:7209,7226` `insert_named_on_edge` | 3D | 1e-6 abs | **I** |
| `float_cover.rs:7282,7307` `table_edge_chord` | band | band | R |
| `plane_overlay.rs:642` `side_is_straight` | 3D | 1e-6 abs | **I** |
| `plane_overlay.rs:826` `edge_curve_agreement` | 3D | 1e-6 × scale | A-consistent |

### Q5. Is a run (an arc stretch) the edge?

| site | measure | threshold | class |
|---|---|---|---|
| `incidence.rs:3530,3552` `drop_border_arcs` | points and chord midpoints | band, max(band, 1e-3) | **I** vs Q5b |
| `incidence.rs:2804` `complete_foreign_runs` (partner owns edge, auth39) | every run point | exact 1e-9 × scale | **I** vs Q5a |
| `incidence.rs:1832,1872` `runs_along_edges`, `run_hints` | probe points | band | A |
| `incidence.rs:668,698` `run_along`, `chord_cuts` | band | band | A |
| `float_cover.rs:3704` `shared_edge_flip` | 3D | `ON_STRETCH` 1e-3 abs | **I** |
| `float_cover.rs:3888,4068,5410-5431` (`trace_face_arcs`) | uv on side | 1e-9 / 1e-6 / **1e-4** uv | **I** |
| `float_cover.rs:4005` | plane offset | 1e-9 × extent | E |

**Finding 4 (I-3).** One question, two answers: the border dropper says "the
edge" by band and sag; the foreign-run rule says "the edge" only if exact.
m028's first reading and the grid slivers sit between them.

### Q6. Are two placements of one name on one face one place?

| site | measure | threshold | class |
|---|---|---|---|
| `float_cover.rs:7504-7519` `unify_face_placements` | image miss | 1e-6 abs | **I** |
| `float_cover.rs:7071` `unify_coincident_shared_points` | 3D | 1e-6 abs | **I** |
| `float_cover.rs:4484-4491` end uv sync (auth41) | projection gap | band | A |
| `float_cover.rs:6721,6731` one-name-two-places check (auth42) | uv spread, image miss | 1e-12 uv, 1e-6 abs | diagnostic |
| `float_cover.rs:8517-8531` `affine_chart_uv` | off-plane, uv | 1e-6 abs, 1e-9 uv | **I** |
| `float_cover.rs:8593` `imprint_bow_split` | 3D | 1e-6 abs | **I** |
| `float_cover.rs:7368-7404` `exact_curved_chord` | 3D | 1e-6 abs | **I** |
| `incidence.rs:3594` `place_on_edge` | uv and 3D | 0.25 × uv diagonal, band | **I** (uv heuristic) |
| `incidence.rs:3414` `split_own_faces` "carries" | uv | 1e-9 uv | E |
| table passes moving 3D without uv | — | — | I-2 breach (see below) |

`apply_renames`, rule A (faces without the corner) and
`join_arc_ends_to_lists` change a point's 3D position and leave its uv (found
in the m028 audit; uv sync drafted, not applied).

### Q7. Does an arc end meet the face boundary?

| site | measure | threshold | class |
|---|---|---|---|
| `face_arrangement.rs:2564,2590` `build_dcel_with` | uv | `POINT_TOL` 1e-12, bridges up to tube radius | **I** |
| `face_arrangement.rs:3053,3295` vertex merge | uv | 1e-12 | **I** (merges by uv, not name) |
| `float_cover.rs:684,695` `clip_and_join` | uv, 3D | 1e-12 uv, tau_in | **I** |
| `float_cover.rs:730-733` `uv_on_square_boundary` | uv | 1e-12 | E |
| `float_cover.rs:2656` `snap_endpoint_to_side` | uv | 1e-12 | E |
| `float_cover.rs:2898,2906,3304` corners, border segments | uv | 1e-9 | E |
| `float_cover.rs:10287` fallback ends | 3D | 1e-12 → tau_in | **I** |
| overlay `reconcile_endpoint` | 3D | (inside the overlay plan) | **I** |

**Finding 5.** The arrangement merges vertices by **uv position** (1e-12) and
names its own local vertices where names disagree. It never reads the table.
Every I-2 breach upstream becomes a local vertex here.

### Q8. Does a curve stay on its face?

| site | measure | threshold | class |
|---|---|---|---|
| `float_cover.rs:644,654` `clip_and_join` | leaves the domain by | tau_in | **I** |
| `float_cover.rs:938,942` `arc_covers_point` | 3D | tau_in | **I** |
| `float_cover.rs:5079` | other-surface mid gap | 1e-6 abs | **I** |
| `float_cover.rs:11218` | | tau_in | **I** |

### Q9. Are two faces coplanar or coincident?

| site | measure | threshold | class |
|---|---|---|---|
| `float_trace.rs:296-428` planarity, coplanarity | net offsets | 1e-12, 1e-9 × scale | E |
| `float_cover.rs:7803-7867` `coplanar_face_pairs` | | 1e-9 × extent, normals 1e-12 | E |
| `plane_overlay.rs:291` | parallel, offset | 1e-12, 1e-9 × extent | E |
| `membership.rs:174,233` | plane offset | 1e-9 × scale | E |
| `membership.rs:1163,1221` `coincident`, co-surface | projection gap | band | A |
| `cover_term.rs:282` `planar_convex` | plane offset | 1e-6 abs | **I** |

### Q10. Is a point inside a leaf (membership)?

| site | measure | threshold | class |
|---|---|---|---|
| `membership.rs:760,872,938,1052` on-surface tests | projection gap | band | A |
| `membership.rs:325-380,584-629` ray hits | | 1e-9..1e-12 × scale | N / E |
| `nclassify.rs:1698` `point_near_triangle` | offset | band | A |

Membership reads the band consistently. It does **not** read the table's
collapse decisions (X5).

### Q11. Is a fragment a sliver or a point contact?

| site | measure | threshold | class |
|---|---|---|---|
| `nclassify.rs:610` | inradius | < tau_in | **I** |
| `float_cover.rs:11778` | area | < tau_in² | **I** |
| `cover_term.rs:348-468` `zero_measure_contact`, `one_sided_touch` | | 1e-6 abs, 1e-9 | **I** |

### Q12. Do two R6 pieces pair?

| site | measure | threshold | class |
|---|---|---|---|
| `nassemble.rs:317` | 3D | 1e-6 abs | **I** |
| `nassemble.rs:414-416` | coordinates | 1e-9 abs | **I** |
| `nassemble.rs:702` | 3D | tau_in | **I** |
| `nassemble.rs:596` | x = −1700 trace filter | (diagnostic code in production) | debt |

## Measured: which disagreements the refusals carry (X0, auth44)

Full F1 census, 815 members (802 construct, 13 refuse), every check always
counted. The constructing members are the control: a check that fires as
often there is not a cause. Script: `loop/scripts/session/work/x0_table.py`.

| check | refusals with it | control with it |
|---|---|---|
| I-2 one name, two places on a face (`cover.one_name_two_places`) | **9/13** | 6/802 |
| rename chain refused (`incidence.rename_chain_refused`) | **6/13** | **0/802** |
| arc end uv moved > 1e-6 to its class point (`cover.end_uv_synced_far`) | **6/13** | 10/802 |
| I-4 arc copies differ (`check.i4_copies_differ`) | 2/13 | 3/802 |
| I-1 class wider than the band (`check.i1_class_over_band`) | 1/13 | 0/802 |
| arrangement-local ids, bridges | 0/13 | ~0/802 |
| edge nets disagree | 0/13 | 0/802 |

Reading: the refusals carry Q2/Q3/Q6 disagreements (identity in the trace and
the table; one place per name), not Q7 (the arrangement invents nothing: zero
bridges and local ids on the refusals). power_unit m012/m013 carry none of
these: they are plane-overlay cases, measured by `check.overlay_name_two_places`
from auth45 on.

## Work list (independent deciders), by expected effect

1. **The cover's absolute 1e-6 identity** (`SAME_POINT_ACROSS_LEAVES`,
   ≈ 30 sites, Q2/Q4/Q6/Q8) and the overlay's absolute `SAME_POINT` (Q4, Q7):
   replace with the band, or have them read the table. The largest single
   disagreement by site count, and the one that let m028 through.
2. **Trace identity at tau_in** (Q1, Q2, Q3: about 12 sites): candidates with
   distances; the table decides (X3).
3. **I-3** (Q5): one `run_is_edge` predicate for the border dropper, the
   foreign-run rule and the uv side tests (1e-4 uv in `trace_face_arcs`).
4. **The arrangement's uv merging** (Q7): attach by name from the record (X4).
   Measured low priority for the current refusals (0/13 carry a bridge or a
   local id); it remains a correctness hazard for any future I-2 breach.
5. **I-2 breaches in the table passes** (Q6): sync uv with every 3D move.
6. **uv-space identity** (Q2 `seed_groups_agree`, Q4 `cross_leaf_missing_splits`,
   Q6 `place_on_edge`): convert to 3D band tests.
7. **R6 and sliver thresholds** (Q11, Q12): read the record (X5, X6).

Counts: 322 production sites; about 75 independent incidence deciders across
the 12 questions; the rest are authority, readers, exactness predicates or
numeric guards. Line numbers are as of this tree (auth43) and drift with
edits; function names are the stable reference.
