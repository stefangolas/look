# Kernel correctness audit, 2026-12-04

Scope: the CSG front end (`truck123d/src/realize`) and the boolean pipeline
(`vendor/truck/truck-shapeops/src/boolean`: R2 trace and contact, R3 cover and
arrangement, vertex and edge identity, R4 classify, R6 assemble). It was a
read-only review split by stage. Every finding marked **confirmed** below was
re-read in the code or reproduced by running it. **Unverified** findings are
plausible reports that have not been checked yet.

It was prompted by three bugs found on the text-to-cad w16 block (5ec043ec,
f68d93bb, 687fa6b4). All three had the same shape: a local rule hit a case
outside an assumption nobody had written down, lost information without
recording it, and the damage only appeared at R6, labelled
AssemblyNonManifold (Disproven).

## Recurring patterns

1. **A representation narrower than the problem, with silent overflow.** A
   fixed-width mask, a single slot where a set is needed, a cell-count cap.
   The overflow becomes 0, `None`, or the first entry.
2. **A special case whose fallback is wrong.** A specialised rule declines
   (non-convex trim, holes, a split interval) and the caller runs the generic
   path. But the generic path is the one the special rule exists to avoid.
3. **One rule implemented in several places.** The rule is extended in one
   copy and the others are left unchanged (partner sets: propagation updated,
   neighbour votes and census not).
4. **"Cannot decide" read as yes or no.** `Option`, bool, or default returns,
   with no grade recorded.
5. **Tolerances on mismatched scales.** Absolute millimetres beside
   scale-relative ones, or a ratio defined per step applied to a whole run.
   That leaves dead zones where neither pass acts.
6. **Comments that overclaim.** "Exact", "asserted at build", "identity, not
   distance", "certified" where the code approximates or only counts.

Why the corpus did not catch these: refactors and performance passes were
verified as "0 diffs" on rows that grew up with the kernel. None of those rows
exceeds 128 leaves, reuses a result negated, or puts exact coplanar finishing
cuts late in the tree.

## Confirmed

| # | Location | Defect | Pattern | How confirmed |
|---|---|---|---|---|
| C1 | `truck123d/src/realize/leaf/mod.rs:2192` | Every placement of one blend/shell rewrite gets witness `revision + 1`, so interning merges moved copies. | 1 | Run: two disjoint filleted boxes unioned = 991.416, the volume of one copy |
| C2 | `incidence.rs:2113` (`CurveGrid::new`) | Edges whose box covers more than 4096 cells go in no cell and are never found by `on_edges` / `on_foreign_edge_interior`. `BoxGrid` keeps an `always` list for this case. | 1 | Read |
| C3 | `incidence.rs:3540` (edge-list merge) | Same-id and exact-merge tests run only against the first point within the band, so one id can be listed twice. Possibly related to the exhaust duplicate vertices. | 1 | Read |
| C4 | `nclassify.rs:731`, `:869` (neighbour votes) | The vote flips only `partner` and ignores `also_flips`, which propagation honours. | 3 | Read |
| C5 | `membership.rs:119` (`Region::build`) | Face regions use the outer loop only, so holes are treated as solid face in ray parity and projection. | 2 | Read (no `hole` reference in the file) |
| C6 | `float_cover/arc_postpass.rs:1600` (`drop_duplicate_arcs`) | Only the dropped arc's `partner` moves to the survivor; its `also` entries are lost. | 1 | Read |
| C7 | `face_arrangement.rs:3397` | A DCEL edge keeps the first arc that lands on it; a second arc with another partner is dropped. | 1 | Read |
| C8 | `float_cover/trace_reconcile.rs:2595` and 4 copies | The "inward" normal is oriented toward the vertex centroid, which is wrong for some edges of a non-convex loop. | 2 | Read |
| C9 | `float_trace.rs:1915-1990` (`common_root`) | A cubic section with a double root is accepted as tangent contact without checking for a further simple root in [0, 1]. The pair is then skipped entirely, so a real crossing is lost. | 2 | Read |
| C10 | `float_trace.rs` / `float_cover` / `nclassify.rs`, fixed in 687fa6b4 | Partner sets as u128 lost leaves >= 128. | 1 | Fixed |

## Refuted

- "Filleting all 12 box edges builds a faceted `rounded_box`." Running it gives
  99821.074 for Box(100,100,10) r=1, which is exactly the analytic volume. That
  case takes the exact normalize rewrite, not `leaf/fillet.rs::rounded_box`.
  `rounded_box` may still be reachable some other way: unverified.

## Unverified (reported, plausible, to check)

Partner sets and identity:
- `also` is looked up by pre-arrangement segment id pairs (`arrangement_snap.rs:995`). Renames, authored-corner overrides, dedup and DCEL splits make the lookup miss without a record.
- `edge_pairs` / `edge_traces` keep one host leaf per id pair (`trace_reconcile.rs:4982`, `5789`). Only the `cover.edge_pair_two_host_leaves` witness counts the conflict.
- Pending edge chords mix edge faces of different leaves and keep the first leaf's partner (`trace_reconcile.rs:4669-4703`).
- The coplanar run merge applies a per-step sag ratio (5e-2) to the whole run's chord (`arc_postpass.rs:281`), so the first match wins across branches.
- `weld_coincident_arc_points` is not transitive (`arc_postpass.rs:3240`), so one point can end up with two names. It also uses an absolute 1e-6.
- `also_cells` is keyed without the owner (`nclassify.rs:156`), so another leaf's partner set can suppress a partnerless-trace refusal.
- Rule C applies fresh names by (ordinal, first/last) without checking for reversed copies or pieces (`incidence.rs:5540`).
- Table rule A renames to a corner by distance with no grade, using the member coordinate rather than the class coordinate (`incidence.rs:5191`).
- `seed_vertex_renames` treats an Unresolved certificate as yes (`identity_table.rs:509`).
- Two rename authorities disagree, and the first one wins (`incidence.rs:3657`).
- `place_uv` gives a Snapped second point the vertex's corner uv, and may take the wrong seam side (`incidence.rs:1367`, `uv_on` at 450).
- The E1 "edge whose faces disagree refuses" claim is false by default (`incidence.rs:9` vs `1219-1243`).
- `EdgeCurve::bounds` is called an enclosure but is sampled, so it misses arcs over about 180 degrees (`incidence.rs:317`). `certified_box` exists.

Special-case fallbacks:
- The tangent contact holds one interval. Two spans (slot under the ruling, U-shaped trim) fall back to the generic march (`float_trace.rs:1806`, `2046`, `2097`).
- `ruled_pair_tangent_sample` requires the whole contact inside the second trim (`float_trace.rs:2312`), so staggered touching cylinders fall back.
- `coplanar_imprint` skips non-convex hosts with `continue` and ignores holes (`arc_postpass.rs:2304`). `clip_segment_to_trim` could replace its clip.
- The planar `on_own_edge` drop assumes a convex host (`trace_reconcile.rs:3542`). The curved variant checks `covered_by_uv_edges`.
- `interior_seeds` samples 13 fixed u-lines but its doc claims extrema (`float_trace.rs:1374`), so small closed loops are lost with no residual.
- Seed enumeration and `uv_on_authored_edge` scan only `loop_()`, not holes (`float_trace.rs:3190`).
- The float-cover arrangement ignores trim holes (`arrangement_snap.rs:1647`, `trim_domain.rs:899`).
- The tangent boundary-touch drop treats any u = v point as a chart border, on every chart (`float_trace.rs:4916`).
- `exact_curved_chord` / `insert_named_on_edge` assume a unit uv domain (`arc_postpass.rs:826`, `604`). There are other unit-square leftovers in `float_trace.rs` (643, 678, 1049, 4567, 5237, 6365).

"Cannot decide" read as yes or no:
- A face whose surface cannot be built drops all of its pairs' starts with only a counter recorded (`float_trace.rs:4449`).
- The chord side test reads an empty or noise offset as "crossing" (`trace_reconcile.rs:4851-4946`).
- `face_seed` can return a centroid outside its cell, and `nclassify::seed_candidates` uses it first without a check (`face_arrangement.rs:4134`, `nclassify.rs:1590`).
- When some but not all cells of a face fail to lift, no residual is recorded. The `@allow` at `face_arrangement.rs:1261` does not hold.
- A rejected rebuild passes the raw cell on with provisional ids, so the later refusal names the wrong cause (`arrangement_snap.rs:1069`).
- A "certified" box seed rests on corner-hull boxes of net-less curved faces (`nary.rs:1387`, `nclassify.rs:291`).
- Reseed and fallback samples are not projected onto curved fragments (`nclassify.rs:544`, `623`, `811`). `component_seed` fixed this only for itself.

Tolerance scale:
- The T-junction window is relative (1e-6 of a segment) while the point weld is an absolute 1e-6, which leaves a dead zone (`arc_postpass.rs:1761` vs `3112`).
- Bridging an arc end to a non-axis trim side uses 1e-12 while border snapping uses 1e-9 (`face_arrangement.rs:3202`).
- The R4 direct-fallback bands are absolute millimetres (`nclassify.rs:635`, `661`).
- The R6 subtolerance merge is an absolute 0.1 mm with no grade recorded (`nassemble.rs:859`).
- `seed_groups_agree` uses absolute bounds although its comment says scale-relative (`trace_reconcile.rs:251`).

Labels and grades:
- R6 labels every assembly failure Disproven, including upstream inconsistencies (`nassemble.rs:1556`).
- `shell_contact::separate` is skipped when any face has holes (`nassemble.rs:837`).
- R4 FloatDecided seeds are never recorded in the result grade.

Front end:
- Mirrored and symmetry-cloned members lose their ResultTable, so facts become a polygon approximation with edges = 0 (`solid_set.rs:662`, `query.rs:191`).
- Mirroring a rewrite leaf shifts edge carriers by one (`leaf/mod.rs:2131`). `transform_realized` does it correctly.
- `surface_tol` is not forwarded to member threads, and the `realize_csg` memo ignores tol (`solid_set.rs:295`, `mod.rs:632`).
- Caches ignore `LOOK_*` environment switches (`query.rs:55`).
- The mirror rewrite drops `scale` (`mod.rs:204`).
- door `intersect(*tools)` may not match OCC's grouped Common semantics (`door.py:4838`).
- `has_coincident_leaves` matches only bit-identical leaves (`contact.rs:984`).

## Structural remedies

Superseded in detail by `docs/CORRECTNESS_SWEEP_PROPOSAL.md` revision 2
(seven authorities, rule outcomes with partial residuals, typed stage outputs,
an independent symmetric-difference oracle). The summary below is kept for
reference.

1. **One crossed-leaf set.** Replace `partner: Option<usize>` plus the `also`
   side channel with a single `LeafSet` on arcs, segments and cells, so that
   no pass can carry one and drop the other (C4, C6, C7 and the keyed-lookup
   item).
2. **One rule per question.** For example, a single "what does crossing this
   1-cell flip" function shared by propagation, the votes and the census.
3. **Typed "unsupported" from special-case rules.** A fallback to the generic
   path is allowed only where the generic path is known correct for the
   excluded case. Otherwise the result is a typed refusal or an Inconclusive
   residual.
4. **Invariance tests on every constructing row**, which must leave the
   result unchanged:
   - adding 150 disjoint pockets far away;
   - rewriting `A - B` as `A - (A & B)`;
   - adding a coplanar skin slab and checking that it removes exactly that
     layer;
   - unioning two placed copies against two times the volume;
   - uniform scaling by 1e-3 and 1e3;
   - mirroring.
