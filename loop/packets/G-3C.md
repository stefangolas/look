# WORK PACKET G-3C — boundary-seed conformity: every edge seed on its exact chart side, one shared id per edge–edge corner

You are implementing one item from a formal kernel specification. Everything you
need is in this document. Do not redesign it: the defect has been measured and
the fix decided by the orchestrator. If something you need is genuinely missing,
that is a SPEC_GAP: stop and report it in RESULT.json.

```yaml
id: G-3C
class: design
crates: [truck-shapeops, truck123d]
needs: [G-3B]
links: [R3-split]
target_level: 3
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/float_cover.rs
  - vendor/truck/truck-shapeops/src/boolean/float_trace.rs
tests_required:
  - edge_seed_endpoint_lands_exactly_on_its_chart_side
  - edge_seed_on_a_non_axis_side_is_counted_not_snapped
  - edge_edge_corner_seeds_share_one_identity
  - corner_rule_rejects_seeds_whose_faces_are_not_incident
budget: {turns: 60, ctx_tokens: 250000}
```

House rules: every cargo invocation goes through the queue (the `cargo` on PATH
IS the queue shim). Build with `CARGO_BUILD_JOBS=2`. Do NOT run
`cargo test -p truck123d --lib`. Never report a FloatDecided decision as
Certified. Identity is decided by provenance and exact bits, never by a
coordinate tolerance (the one tolerance below only selects WHICH chart side an
edge lies on; it never decides identity). `// H-3` goes on the SAME line as any
float literal in a test. rustfmt on changed files only. RESULT.json at the
worktree root. Commit your work.

## Problem (measured by the orchestrator, 2026-10-31 — do not re-diagnose)

G-3B (merged `924e848f`) made every vertex id canonical (foreign ids 0) and its
R3 checker now refuses `r3_incidence`: **53 1-cells used once**, histogram
`{1: 53, 2: 18589}`. The orchestrator itemized all 53 with two uncommitted probes
(`loop/probes/g3b_tjunction_probe.patch`; table `loop/probes/g3b_unpaired_53.tsv`,
one row per unpaired cell per fragment using it). Every one is in one of two
measured classes:

- **C-place (off-side endpoint), 49 cells.** An edge–face seed `S` on authored
  edge `e` is an arc endpoint in both faces `f, f'` incident to `e`. In one face
  its uv lies exactly on the chart side of `e` (e.g. `u = 1.0`); in the other it
  is off the side by 1e-18 .. 1.8e-13 (measured: face 37 `u = 4.42e-12`, face 72
  `v = 8.28e-13`, face 1323 `u = 1.00000000000018`, face 1324 `u = 1.38e-17`,
  leaf-1 face 4 `u = -1.03e-12`, face 2213 `u = 2.78e-17`). The arrangement then
  either (a) does not split the side at all and the arc ends in a dangling slit
  (G-3B's backtrack drop deletes it: the face keeps `e` whole -> the AA rows), or
  (b) inserts a second, snapped boundary vertex with a LOCAL id joined to the
  seed by a tiny edge (the AL rows). Either way `e` is split at `S` in one face
  and not (or at a different id) in the other.
  **Cause (read, not guessed):** `float_trace.rs` gives the canonical incident
  face the edge-parameter lerp (exact on the side), but every *other* incident
  face gets `closest_on_edge(side_surface, from, to, canonical_model)`, whose
  `from/to` are `corrected_loop_uv` corners — not bit-equal to the arrangement
  chart's side value. The arrangement domain is the exact unit square
  (`assemble_float([[0,0],[1,1]], ..)`) and its authored corners sit at exact
  `0.0/1.0` (dump: face 1323 corners `(0,0)`, `(1,0)`, ...).
- **C-corner (two ids for one point), 2 corners, 4 cells.** At the two
  edge–edge corners measured by GM-1/G-2D (leaf 0 faces 1257/1258 x leaf 1 faces
  41/0; leaf 0 faces 2277/2278 x leaf 1 faces 965/924), the curve Z crosses an
  edge of leaf 0 and an edge of leaf 1 at one point. It carries two seed ids:
  `S_a` (leaf-0 edge, other face in leaf 1) and `S_b` (leaf-1 edge, other face in
  leaf 0) — shared ids `0x4000_0000_0000_0001` / `..._0030` and `..._002d` /
  `..._007f`. In faces 1258 and 0 (resp. 2278 and 924) the arc ends at the
  *other* seed's id, at a `uv_other` projection 1e-18 .. 1e-16 off the side, and
  dangles as in C-place.

## The design — decided

**Lemma (conformity).** Fix a leaf `i` and an authored edge `e` with incident
faces `f, f'`. Assume
(S1) every arc endpoint in `f` that is a point of `Z` on `e` has the chart
coordinate of `e`'s side bit-equal to that side's value (`0.0` or `1.0`);
(S2) each point of `Z` on the 1-skeleton carries exactly one SHARED id;
(S3) every arc endpoint is a seed (G-2D: no `UnmatchedExit` on covered faces);
(S4) every seed on `e` is an arc endpoint in both `f` and `f'` (transversality,
GM-1 minimum contact angle 80 deg).
Then (a) no arc of `f` has a free end, so every trace 1-cell of `f` borders two
distinct bounded DCEL faces (a free end is the only way a planar arrangement
edge has the same face on both sides); and (b) the side of `e` is cut in `f`
and in `f'` at exactly the id set `V(e)` = {shared ids of the seeds on `e`}, so
each sub-segment of `e` is one 1-cell used by one fragment of `f` and one of
`f'`, in opposite directions (G-3B's authored-direction lift). Authored edges
without seeds stay whole in both faces. Hence I-INC holds for leaf `i`. ∎
*Proof sketch of (a):* by (S1) an endpoint on a side is a vertex of that side
(degree >= 3 after insertion); by (S3) every other endpoint is a seed shared with
another arc. So no vertex has degree 1. *Of (b):* by (S2) the cut points in `f`
and `f'` are named by the same ids; by (S4) both faces contain all of them; by
(S1) each is inserted into the side, not beside it.

Implement exactly:

1. **Corner unification (S2)** in `float_cover.rs::trace_face_arcs`, where
   `seed_ids` is built. Two seeds `S_a`, `S_b` form an **edge–edge corner** iff
   all hold: `S_a.id.edge_leaf != S_b.id.edge_leaf`;
   `(S_a.id.other_leaf, S_a.id.other_face)` is one of `S_b.uv_incident`'s faces;
   `(S_b.id.other_leaf, S_b.id.other_face)` is one of `S_a.uv_incident`'s faces;
   `distance(S_a.model, S_b.model) <= tau_in`. This is a product-space
   (incidence) test plus a recorded snap, NOT a model-space proximity merge:
   seeds that are merely close but whose faces are not mutually incident are
   never unified. Unify each corner pair (union-find; representative = the
   smaller `SeedId::key()`): both seeds map to the representative's shared id,
   and both endpoints' canonical coordinate is the representative's `model`.
   Record `eta = distance(S_a.model, S_b.model)` per corner.
2. **Exact side placement (S1)** in `trace_face_arcs`, for each arc endpoint
   (first/last point of `left_points` on `pair.0`, of `right_points` on
   `pair.1`) whose seed (after unification: either member of the corner) has
   its edge in the boundary of that face (`face` is one of the seed's
   `uv_incident` keys, or the partner seed's for a corner): take the face's
   arrangement-chart corners `c_lo, c_hi` of the edge's endpoints
   (`authored_loop_uv(leaf, FaceRef)` zipped with the face's authored loop, the
   same corners `canonical_vertices` places). For each coordinate `k` such that
   both `c_lo[k]` and `c_hi[k]` are within `POINT_TOL` of the same bound
   `b in {0.0, 1.0}`, set the endpoint's `uv[k] = b` exactly. If no coordinate
   qualifies (a non-axis side), do NOT snap: count it (`non_axis`) and leave
   the point. Record `|Δuv|` per snap. If a snap would move the point by more
   than `POINT_TOL` in uv, do not snap and count it (`snap_refused`).
3. **No silent cover repair.** In `remap_float_cell`, count (do not change) the
   immediate-backtrack drops (`slits_dropped`) and the
   `rebuilt.unwrap_or_else(|| cell.clone())` fallbacks (`rebuild_rejected`).
   Thread the counts through a `static` `AtomicUsize` pair or the existing
   report struct — your choice — and print once per `float_cover` call:
   `G-3C cover: corners=<n> corner_eta_max=<e> snapped=<n> duv_max=<e> non_axis=<n> snap_refused=<n> slits_dropped=<n> rebuild_rejected=<n>`.
4. **Run the real cut** and report that line, `G-3B R3:` (or the itemized R3
   refusal), `G-3A R4:` and `G-2 L6 realize_tree:` verbatim. Do NOT fix R4/R5/R6
   if they refuse: that verdict is the next packet's input.

## Anchors (verified 2026-10-31 at the G-3B merge, `924e848f`; count exact)

| file | `rg` pattern | expect |
|---|---|---|
| `vendor/truck/truck-shapeops/src/boolean/float_cover.rs` | `shared_seed_identity\(` | 1 |
| same | `dedup_face_arc\(polyline\)` | 1 |
| same | `rebuilt\.unwrap_or_else\(\|\| cell\.clone\(\)\)` | 1 |
| same | `edges\.remove\(high\);` | 1 |
| same | `fn authored_loop_uv\(` | 1 |
| same | `fn canonical_cell_identity\(` | 1 |
| `vendor/truck/truck-shapeops/src/boolean/float_trace.rs` | `closest_on_edge\(side_surface, from, to, canonical_model\)` | 1 |
| same | `pub struct EdgeFaceSeed` | 1 |

If a count differs, STOP: `ANCHOR_MISMATCH`. Do not edit `float_trace.rs`'s
seed computation; it is in `write_allow` only so you may add `pub(crate)`
accessors if `trace_face_arcs` needs one.

## Formal model

- **Lemma (conformity)** as above; consequence: I-INC on each leaf, hence (G-3B's
  connectivity lemma) one fragment-graph component per leaf for G-3A's R4.
- **Hypotheses, bound to measurements:**
  - H1 (map: `loop/probes/g3b_unpaired_53.tsv` + the DCEL dump) every one of the
    53 unpaired cells is C-place or C-corner; the off-side distances are
    1e-18 .. 1.8e-13 in uv, far below `POINT_TOL`.
  - H2 (measured: DCEL dump) authored corners sit at exact unit-square corners
    in the arrangement chart, so every quad edge is an axis side.
  - H3 (GM-1 map: 2 edge–edge corners, degree-3 seeds on faces 1258, 2278, 0,
    924) exactly 2 corner pairs satisfy the corner rule; their `eta` <= `tau_in`.
  - H4 (geomap contacts: min contact angle 80 deg; measured DCEL dump shows the arc end present in
    both incident faces for all 53) (S4) holds.
- **Grades:** a side snap moves a point by <= 1.8e-13 in uv and is a
  provenance correction (the seed is a root ON `e` by construction); the
  decision grade of the seed is unchanged. A corner unification is
  `Snapped { eta }` and must be reported as such, never Certified.

## Observables

- **L0** on your base, before editing: the real-cut R3 refusal line
  (expect `unpaired_cells count=53 histogram={1: 53, 2: 18589}`).
- **L1** the `G-3C cover:` line (expect `corners=2`, `non_axis=0`,
  `snap_refused=0`, `slits_dropped=0`, `rebuild_rejected=0`, `snapped` >= 25).
- **L2** the `G-3B R3:` line (expect `foreign_ids=0 unpaired_cells=0`) or the
  itemized refusal.
- **L3** the `G-3A R4:` line and the `G-2 L6 realize_tree:` line verbatim.

Run the real cut with
`CARGO_BUILD_JOBS=2 cargo test --profile quick -p truck123d --test g2_mono_cut_graded_cover -- --nocapture 2>&1 | grep -E "G-3C cover|G-3B R3|G-3A R4|G-2 L6|unpaired_cells"`
— grep it; never paste the whole output into your context. The test prints each
line twice (two realize calls); report one.

## Tests required (in `float_cover.rs`'s test module)

- `edge_seed_endpoint_lands_exactly_on_its_chart_side`: chart corners `(0,0)`
  and `(1,0)`, endpoint `(0.3, 4e-12)` -> `(0.3, 0.0)` bit-exact.
- `edge_seed_on_a_non_axis_side_is_counted_not_snapped`: corners `(0,0)` and
  `(1,1)` -> point unchanged, `non_axis` incremented.
- `edge_edge_corner_seeds_share_one_identity`: two synthetic `EdgeFaceSeed`s on
  different leaves whose other faces are each in the other's `uv_incident`, 1e-12
  apart -> one shared id, the representative's model, `eta` recorded.
- `corner_rule_rejects_seeds_whose_faces_are_not_incident`: same two seeds but
  one `other_face` not in the partner's `uv_incident` -> two ids.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| L1 as expected, L2 0/0, L3 R4 passes, R5/R6 verdict reported | **R3 contract holds; R4 passes on the cut (row R4 -> R5/R6)** | G-3D from R6's verdict |
| L2 0/0, R4 refuses | R3 is sound; R4's own defect | next packet from R4's verdict |
| L1 corners != 2 | the corner census differs from GM-1 | report every pair (ids, faces, eta); STOP before snapping |
| L1 non_axis > 0 | an edge seed on a non-axis chart side (triangle chart) | report faces; residual cells listed in L2 |
| L1 slits_dropped > 0 or rebuild_rejected > 0 | a dangling arc remains: (S3) or (S4) false on that face | report the faces |
| L2 unpaired > 0 with L1 all zero | a third class | itemize by cell (first 10 + histogram) |
| all hypotheses hold, conclusion fails | implementation bug | report the failing invariant |
| a value outside every enumerated class | the measurement is incomplete | STOP; report |

## Stop conditions

`ANCHOR_MISMATCH`, SPEC_GAP, or the budget: stop and write RESULT.json with what
you have.

## Done-when

- The 4 tests pass; `cargo test --profile quick -p truck-shapeops --lib
  boolean::float_cover boolean::nsplit boolean::float_trace` pass (scoped: the
  full boolean suite runs at merge); `cargo check -p truck-shapeops -p truck123d
  --all-targets` passes; rustfmt clean on changed files.
- RESULT.json at the worktree root: L0–L3 verbatim, the outcome row. Committed.
  The probe patches are NOT committed.
