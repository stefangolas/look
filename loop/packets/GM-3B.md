# WORK PACKET GM-3B — H-21: is each slit arc's free end an image of an L0 edge/surface disagreement, and how many arc ends on the cut are in that cell?

Status: **READY** (authored 2026-11-01; owner: "do H-21 and all that").
Base: integration/kernel-bg at or after the GM-3 bookkeeping (7bf4c037).

**Measurement only.** Production behaviour must not change: every `G-2 `,
`G-3C cover:`, `G-3C2 ` and `G-3B R3:` line of the g2 real-cut test must be
byte-identical before and after your change.

```yaml
id: GM-3B
class: measurement
crates: [truck-shapeops, truck123d]
needs: [GM-3]
links: [R1-leaf, R3-split, R4-classify]
target_level: 3
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/geomap.rs
  - vendor/truck/truck-shapeops/src/boolean/float_cover.rs
  - truck123d/src/realize/mod.rs
  - truck123d/tests/gm3b_edge_surface_images.rs
  - loop/geomap/f1__monocoque/gm3b.json
budget: {turns: 60, ctx_tokens: 250000}
```

House rules: every cargo invocation goes through the queue. Build with
`CARGO_BUILD_JOBS=2`. In `float_cover.rs` and `realize/mod.rs` you may
ONLY add read-only accessors or census functions next to the production
ones. New code goes in `geomap.rs`, next to GM-3's `gm3_measure`,
`slit_census` and `r4_conflict_site`, and reuses them. **Do NOT run
`cargo test -p truck123d --lib`.** FloatDecided values are never reported
as certified. `// H-3` goes on the same line as any float literal in a
test. rustfmt changed files only. RESULT.json at the worktree root.
Commit your work.

## Why (measured: GM-3, `loop/results/GM-3.json`, merge 42a798aa)

The 158 slits are two complete, mirrored, transversal arcs on leaf 1 faces
140 and 153. They run seed to seed, with |n0 x n1| large, not near the
trims, not duplicated, not periodic. Each arc's **end 1** has
`side_distance_uv = 0.0` but `side_distance_model = 0.335` (> tau_in =
0.1), at the seed on leaf 1 edge 182–183 (partner leaf 0 face 1323). Spec
§18.3: GM-1 found trims transposed against their surfaces on netted faces
(raw side gap median 71.2). G-2D corrected the order only inside
`float_trace.rs`; every other consumer of `loop_uv` still sees the raw
order.

**H-21:** end 1 is a free vertex (degree 1) in face 140's float-cover
arrangement because the face's authored edge 182–183 and the surface's
uv side disagree in model space. The DCEL is built against the trim
(`loop_uv`), while the seed was placed on the surface's side.

## The possibility space (atlas cells; every observation lands in exactly one)

**E (per arc end that lies on a uv side, `side_distance_uv <= POINT_TOL`):**

| id | cell (atlas) | signature |
|---|---|---|
| E0 | agreement | the parametric gap and the geometric (Hausdorff) gap between the surface side and the authored edge are both <= tau_in |
| E1 | parameterization-only disagreement (L0 `edge.agreement` AMBIG) | geometric gap <= tau_in, parametric gap > tau_in: the same curve at a different speed |
| E2 | geometric disagreement (L0 `edge.agreement` = disagree) | geometric gap > tau_in |
| E3 | chart relation not `id` (L0 `face.chart_relation` ∈ D4 \ {id}) | the loop_uv corners map to the surface corners by a non-identity D4 element (P1 is `transpose`) |
| E-OUT | none of these | STOP, report |

**V (the DCEL vertex at that end):** `free` (degree 1) / `on_trim`
(degree >= 3, on a trim segment) / `near_trim` (degree 1, within tau_in of
a trim segment in model space) / `V-OUT`.

E3 and E1/E2 can co-occur; report E3 as a separate column. For each end,
report its (E, E3, V) triple.

## Observables

- **L0 (baseline identity):** the g2 lines verbatim before; byte-identical
  after.
- **L1 (faces 140 and 153):** for each of the face's 4 surface sides:
  the authored edge that trims it (vertex ids), the **parametric gap**
  (max over 33 samples of |S(side(t)) − E(t)|, edge linearly
  parameterized), the **geometric gap** (max over the same samples of the
  distance from S(side(t)) to the nearest point of E's polyline, and the
  reverse; take the max of both: Hausdorff), and the face's **D4 chart
  relation** (corner matching of `loop_uv` to the surface's (0,0), (1,0),
  (0,1), (1,1), with the max corner residual; `AMBIG` if two elements are
  within 2x of each other). Do the same for edge 182–183 evaluated from
  BOTH of its faces (leaf 1 faces 140 and 141, or whatever the incidence
  says), and for the mirror edge on face 153.
- **L2 (both slit arcs, both ends):** the (E, E3, V) triple. For V, the
  DCEL vertex degree, the nearest trim segment in uv and in model space,
  and whether the arc's end vertex id appears in any trim loop of the
  face.
- **L3 (population, whole cut):** for EVERY arc end on the cut whose
  `side_distance_uv <= POINT_TOL`: its (E, E3, V) triple. Report the
  histogram of triples, the count and the list of faces with any
  `E2`, `E3` or `V = free`, and the histograms of parametric and geometric
  gaps in units of tau_in. Use `slit_census` / the GM-3 arc and seed
  structures; do not re-trace.
- **L4 (known-answer controls, instrument rule I1):** a synthetic unit
  face with an authored edge equal to its side (expect E0); the same edge
  reparameterized as t² (expect E1); the edge offset by 0.5 (expect E2);
  the face's loop_uv transposed (expect E3 = transpose). All four must
  land in their bins before L1–L3 enter any claim.

Write L1–L4 to `loop/geomap/f1__monocoque/gm3b.json`, deterministic. Run
it twice; the outputs must be byte-identical.

## Formal model

- **Objects:** the leaves (`LeafSolid`), each face's surface (G-2's
  `face_surface`) and trim (`face_trim`, the raw `loop_uv`), the authored
  edges, G-2D's arcs and seeds, the float cover's per-face DCEL (GM-3's
  accessors).
- **Hypotheses, bound to measurements:**
  - H-21 (L2) both slit arcs' end 1 is `V = free`, with E ∈ {E1, E2} or
    E3 ≠ id.
  - H-22 (L1) the 0.335 is the image of a trim transposition (E3 =
    `transpose` on face 140 or 153), the §18.3 class.
  - H-23 (L3) the population of `V = free` ends on the cut equals the
    slit arcs' ends: no other face carries a free end today (R3 passes,
    so any other is hidden by the slit drop).
- **Grades:** all values are FloatDecided diagnostics. Nothing is
  promoted.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| H-21 + H-22 hold | the §18.3 trim transposition reaches the float cover through `loop_uv` | **G-8** (fix the trim order at the leaf builder; `check_leaf` gains the side gap and corner gap), then re-run the cut: expect slits 158 -> 0 and R4 to pass or move |
| H-21 holds with E2, E3 = id | a genuine geometric edge/surface gap of 0.335 on these faces | design packet: snap the seed to the authored edge (`Snapped{eta = gap}`, atlas §10d) or repair the leaf; owner decision if gap > 3 tau_in |
| H-21 holds with E1 only | a parameterization mismatch: the seed is placed parametrically | design packet: place seeds by nearest point on the authored edge, not by parameter |
| H-21 false (`V != free`) | the slit has another cause | STOP; report the DCEL neighbourhood of both ends |
| H-23 false (more free ends) | the class is wider than these two arcs | report the list; G-8's scope is the list |
| all hypotheses hold, conclusion fails (G-8's prediction is not met) | implementation bug in this instrument or the hypothesis chain | report the failing link |
| a value outside every enumerated class (E-OUT, V-OUT, a control misbinned) | the map is incomplete | STOP; report |

## Anchors (verified 2026-11-01 at 7bf4c037; count exact, `rg -c`)

| file | pattern | expect |
|---|---|---|
| `vendor/truck/truck-shapeops/src/boolean/geomap.rs` | `pub fn gm3_measure\(` | 1 |
| same | `pub fn slit_census\(\|pub fn r4_conflict_site\(` | 2 |
| `vendor/truck/truck-shapeops/src/boolean/float_cover.rs` | `conformity.slits_dropped \+= 1` | 1 |
| `truck123d/src/realize/mod.rs` | `pub fn gm3_measure\(` | 1 |

If a count differs, STOP: `ANCHOR_MISMATCH`.

## Done-when

L0 identity holds; the four L4 controls land in their bins;
`gm3b_edge_surface_images` runs twice with byte-identical `gm3b.json`;
`cargo test --profile quick -p truck-shapeops --lib boolean` passes apart
from the 2 known base failures; `cargo check -p truck-shapeops -p truck123d
--all-targets` passes; rustfmt clean; RESULT.json with L0–L4, the
(E, E3, V) triples, H-21..H-23 held/failed, and the outcome row.
Committed.

## RESUME NOTE (attempt 2, 2026-11-01, orchestrator)

Session 1 wrote ~1,040 lines (geomap.rs +840, float_cover.rs +183,
realize/mod.rs, the gm3b test). It then hung in a model call for 39 min,
right after `cargo test --profile quick -p truck123d --test
g2_mono_cut_graded_cover -- --nocapture` **exited 101 after 28 s** (likely a
compile error, not a test result). Its work is committed verbatim on
`wip/GM-3B` (32e9e033).

Your first actions:
1. `git cherry-pick 981583ff..wip/GM-3B`.
2. Re-run that g2 command and read the first error. Fix it within
   write_allow.
3. Continue from L0 (the identity check), then L4's controls, then L1-L3.
Do not rewrite the WIP from scratch.
