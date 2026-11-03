# Audit brief: the monocoque "slit" failure — evidence, ruled-out causes, open hypotheses

Prepared 2026-11-03 for an external auditor with no prior context. Every
number below is a FloatDecided diagnostic (computed in floating point, not
certified) unless marked otherwise. Sources are listed per claim, with
reproduction steps in §7.

## 1. System and operation

- **Kernel:** a boundary-evaluation Boolean on B-rep solids with trimmed NURBS
  faces (Rust: `vendor/truck/truck-shapeops/src/boolean/`, plus
  `truck123d/src/realize/`).
- **Pipeline stages:**
  - R0 normalize;
  - R1 build leaf solids (operands) from a recorded modelling tree;
  - R2 contact (surface/surface intersection (SSI) curves and edge/face
    points, called *seeds*);
  - R3 split: a per-face planar arrangement (DCEL) in parameter space, cut
    into cells (*fragments*), then each cell lifted to model space and
    rebuilt;
  - R4 classify: inside/outside labels propagated over fragment adjacency
    with a ℤ₂ parity rule. Crossing an SSI edge flips the label; crossing
    an authored edge does not. A cycle with nonzero parity is a refusal;
  - R5 select; R6 assemble (weld by shared vertex identity, exact bits).
- **Failing operation:** the row `f1/monocoque`, cut `skin − cavity`.
  - Leaf 0, the skin: 2,920 faces.
  - Leaf 1, the cavity (cockpit trough cutter): 1,088 faces.
  - Working tolerance τ_in = 0.1 model units (mm).
- **Observed failure:** R4 refuses with a parity-cycle conflict at fragments
  3992 and 3993/3994. R3 removes 158 out-and-back edge pairs, called
  *slits*.

## 2. The failing site (where everything concentrates)

- **The 2 failing seed ends** are a mirror pair:
  - seed 83 on cavity edge 182–183, between cavity faces 140 and 182;
  - seed 85 on cavity edge 195–196, between faces 153 and 195.

  Source: GM-4 M1 / GM-2A M6.
- **Edge 182–183:**
  - vertices (−565.92, 107.08, 633.92) and (−565.92, 107.08, 675.95);
  - a vertical wall span at loft station x = −565.92, the 5th of 25
    stations from the cavity's rear end at x = −500;
  - the stations are cosine-clustered towards the ends.
- **Construction** (`corpus/ttc/trees/f1/src/lib/mono_tub.py`):
  - the wall is written as **collinear** defining points,
    `(cw, z0 … 760)` in `_cavity_pts`;
  - but `surfaces.half_section_face` passes the whole outline through one
    **periodic interpolating spline**, so between collinear points the
    realized wall bulges;
  - sagitta of span 182–183: **0.3352**. The seed lies 0.3354 from the
    chord;
  - the build script's own comments document near-tangent intersection
    failures at the trough ends (`_CAV_GRAZE`, `_CAV_CLEAR`, `_CAV_MIN_W`,
    cosine clustering).
- **Representation:** R1 stores each authored edge as the straight chord
  between its vertices, while each face's surface boundary follows the
  spline (G-8, merge 91269f90: "a section spline span stored as a straight
  chord").
- **Slit concentration:** all slit removals happen on cavity faces 140 and
  153, 79 each, which accounts for all 158. Every other face has 0. Source:
  GM-4 dump, `slit_drops_at_face`.
- **Slit arcs** (exporter flag `arc.slit`) are all on **skin** faces, each
  paired with cavity face 140 or 153:

  | arc | skin face | length |
  |---|---|---|
  | 10 | 1256 | 3.2 |
  | 44 | 1324 | 16.5 |
  | 40 | 1323 | 12.9 |
  | 38, 45, 46 | 1259, 1327, 1328 | mirror images |
- **The SSI chain across cavity face 140 runs:**
  1. seed 80, on cavity edge 140–182 (faces 139/140, chord distance 0),
     at (−539.38, 88.56, 657.22);
  2. seed 3, on skin edge 1324–1325;
  3. seed 4, on skin edge 1324–1392;
  4. seed 83, on cavity edge 182–183 (chord distance 0.335).

  The curve therefore enters face 140 on one edge and leaves on the
  adjacent edge, cutting off the corner at vertex 182.
- **The continuation exists:** arc 41 (skin 1323 ∩ cavity face 182, length
  23.6) leaves seed 83 onto the neighbouring cavity face and is **not** a
  slit.

## 3. Measurements (values, then where each comes from)

**Population:** 132 seed-face arc ends whose nearest authored side image is
"E2" (GM-4 M1's population); 2 of them are slit ends.

**Per-end fields at the slit ends (M1, M6):**
- identity on face f equals identity on face g: **true**;
- model gap between the two faces' computed seed points: 1.1e-13 /
  2.3e-13;
- identity drops / conflicts / local collisions / relabels / rebuild
  fallbacks at the face: **0** each; seed-group diameter 0;
- seed degree 2; distance to the nearest vertex 16.25;
- crossing angle between the SSI tangent and the edge: **85.617°**;
  `|n_A × n_B|` = **0.99720** (far from tangency);
- `in_sliver` = true: the SSI curve's closest interior approach to the true
  edge lies between the chord and the curve. Definition: the first and last
  2 arc samples are excluded;
- `bulge_toward_partner` = true;
- τ along the edge: 0.606 / 0.394. Distance to the nearest spline control
  point 2.87; to the nearest inflection 19.1;
- carrier `spline_span`, carrier label `band`;
- the slit arcs have **no interior turning points**. Arc 40's minimum
  distance to edge 182–183 is 3.9e-4, at its end (τ = 1); its maximum is
  12.9, at τ = 0.

**The 130 non-slit ends, for comparison:**

| field | non-slit range | non-slit ends ≥ the slit ends' value |
|---|---|---|
| gap to chord | 0.018 – 2.004 | **74** |
| sagitta | 0.114 – 7.506 | 98 |
| distance to nearest vertex | 0.45 – 30.2 | 38 |

**M6 transversality bins** (thresholds: T-GRAZE angle < 10°, T-DEG
|n×n| < 1e-3):

| bin | slit ends | non-slit ends |
|---|---|---|
| T-GRAZE | 0 | 0 |
| T-DEG | 0 | 0 |
| T-SLIVER | **2** | **53** |
| T-CROSS | 0 | 77 |

**M1/M6 separating-rule search:**
- M1 (GM-4's fields) found **none**.
- M6 found `0.997184 ≤ |n_A×n_B| ≤ 0.997324`. This is an interval fitted
  around the single value shared by the mirror pair, and judged an overfit,
  not a mechanism. The search allowed two-sided intervals on continuous
  fields.

**M4, the minimal parity-inconsistent cycle** (parity union-find, so the
answer is independent of BFS order):
- 5 edges, cycle parity 1;
- 4 are `W-CLEAN`: the edge kind matches its provenance, with no
  reconstruction flag;
- 1 is `W-SLIT`: an authored edge on cell 182, between fragments 3992 and
  3994, adjacent to removed backtracks.

**M3, independent label oracle** (3-axis ray-parity point-in-solid against
the other leaf, plus containment in OCC's reference STL of the same cut):
- B (oracle and STL agree, propagated label differs): **1** fragment, 3992,
  inside the conflict;
- C (all three PIP axes agree but disagree with the STL): **24** fragments,
  42,556 u², **0.57%** of 7.42 M u². They touch shared edges whose
  surface-to-surface gap exceeds τ;
- E (sample on the STL boundary): 130. F (unlabelled, because R4 stopped):
  3,954. A (all agree): 55.

**M5, weld preconditions:**
- W1: 5,642 of 5,642 SSI vertices are shared by both operands;
- W2: 158 of 158 seeds appear on both faces of their edge.

**Shared edges:** 7,910 in total.
- 414 have a surface-to-surface gap > 1e-3;
- **356 exceed τ**, the largest being 126.08;
- only the one site above fails.

**M2-lite:** 34 face pairs whose bounds overlap but that have no SSI arc,
clustered at skin faces 1255–1260 / 1323–1328 against cavity faces 139–154.

**Symmetry:**
- a mirror plane is detected;
- 74 broken orbits (mirror pairs in different bins), traced to the skin's
  floor closing chord being off-centre by construction;
- the slit site is **symmetric**: both mirror faces fail identically.

**Orchestrator checks** (ad hoc, over GM-2A's gm4/1.1 dump in
`loop/slots/9/wt`; GM-2A was unmerged at the time of writing):
- **The two arcs meeting at seed 83 on skin face 1323 (arcs 40 and 41) join
  exactly:** uv gap 0 in the skin face's parameters, model gap 1.1e-13.
- Their uv images on the cavity side differ by 1.0, because they're on
  different cavity faces (140 vs 182, at opposite parameter sides). This is
  also true at 106 of 150 non-slit seeds, so it isn't anomalous.

## 4. Ruled-out causes

| # | Hypothesis | Test | Result |
|---|---|---|---|
| R1 | The two faces sharing the edge assign the seed different identities (I-SEED) | M1 bin Q1 | refuted: identities equal, gap 1e-13 |
| R2 | A silent fallback identity, dropped identity, slot collision, relabel or rebuild fallback | GM-4 identity audit | refuted: 0 at the site |
| R3 | A union-find chain moved a seed past tolerance | seed-group diameter | refuted: 0 |
| R4 | Chord deviation magnitude is the cause | M1 distribution | refuted as sufficient: 74 non-slit ends deviate more |
| R5 | A grazing or tangential SSI–edge contact (H-27) | M6 | refuted: 85.6°, \|n×n\| = 0.997, no turning points |
| R6 | The continuation arc on the neighbouring face is missing | seed 83's arcs | refuted: arc 41 exists, not a slit |
| R7 | The two arcs at the seed fail to join in the skin face | uv/model end gaps | refuted: gap 0 / 1e-13 |
| R8 | Classification itself is wrong (silent mislabels) | M3 bin B | refuted outside the conflict (B = 1, inside it) |

## 5. Open hypotheses

| # | Hypothesis | For | Against / gap | Test |
|---|---|---|---|---|
| **A** | The cavity face's chord-bounded cell representation can't hold a curve end lying in the chord–curve sliver on the partner side; the end isn't on the cell boundary, so the arc is traced out and back | both slit ends are T-SLIVER, on the partner-bulge side; the slit removals are all on the two faces next to this edge; R1 stores the chord | 53 harmless ends are also T-SLIVER, so A needs a second factor | **EC-0 (causal):** subdivide edge 182–183 / 195–196 along the true curve with k ∈ {1, 2, 4, 8, 16}, so the sagitta goes 0.335 → ~0.0013. Rerun the unchanged cut. k = 1 must reproduce GM-2A. Negative control: subdivide one harmless T-SLIVER edge |
| **B** | The second factor is topology: the curve connects **adjacent** edges of face 140 (cutting off the corner at vertex 182, next to the bulging edge) | the chain runs from edge 140–182 to edge 182–183 | not yet checked for the 53 harmless ends | script over the dump: classify each sliver end's face curve as adjacent-edge vs opposite-edge |
| **C** | R3's backtrack removal / cell rebuild (`remap_float_cell`) produces or worsens the slit | 79 removals on each of faces 140/153 and 0 elsewhere; code review found two rebuild paths that could drop real edges (identity-only backtrack match; a rejected rebuild falling back to the unrepaired cell) | the audit counted the drops but did not record which edges they removed | script over the dump: per removed backtrack, its two edges' arc ids and geometry; whether any removed edge is not a true retrace |
| **D** | Face 140's chart is poorly conditioned (it's near the cavity end, where the section changes fastest: half-width 107 → 87 between adjacent stations) | location | none measured yet | script over the dump: `faces[].degeneracy` (min \|S_u×S_v\|) and `proxy_deviation` for faces 140/153 vs the population |

Hypotheses B–D refine A and are not alternatives to it. EC-0 tests A
causally, whichever of them is the second factor.

## 6. Known limitations of the evidence

- **One row:** every number is from the monocoque cut. Breadth comes later
  (GM-2B).
- **Instruments were written by a worker model.** Each script has a
  `--selftest` with known-answer controls that passed. Rule searches use
  curated predicate fields (identity, index and coordinate columns are
  excluded).
- **Definitions matter:**
  - "slit" (`arc.slit`, and `slit_drops_at_face` from the backtrack
    removal);
  - `in_sliver` (end samples excluded);
  - the T-bin thresholds (10°, 1e-3).
- **Conflict fragment numbering:** STATE records 3993/3992, and M4's
  witness edge is 3992↔3994. Both are consistent with one conflict
  component, but the auditor should check this.
- **R1 vs the reference:** M3 bin C shows our faceted operands differ from
  OCC's solid on 0.57% of fragment area. That's a separate construction
  error, which could itself perturb the slit site.
- **Draft status:** the ad hoc checks in §3 ran on an unmerged dump
  (GM-2A, slot 9). Re-run them after GM-2A merges.

## 7. Reproduction

- **Dump:** `cargo test --profile quick -p truck123d --test gm4_cover_dump
  -- --nocapture`. It writes
  `loop/geomap/cache/f1__monocoque/gm4_dump.json.gz`: 44–48 MB, about 10
  min per fresh process, deterministic across two processes (sha256
  match).
- **Scripts** (≈1 s each):
  `python loop/geomap/gm4/m{0,1,3,4,5}_*.py` and
  `m6_transversality.py` (GM-2A). Results go to
  `loop/geomap/f1__monocoque/gm4.json`.
- **Packets** (all in `loop/packets/`):
  - GM-3 (merge 42a798aa);
  - GM-3B;
  - G-8 (merge 91269f90);
  - GM-4 (merge 8ae69acc, verified at e3c0abb8);
  - GM-2A (branch `packet/GM-2A`, head bc2aed75, verify pending);
  - EC-0 (queued).
- **Worker results:** `loop/results/GM-4.json`;
  `loop/slots/9/wt/RESULT.json` (GM-2A).

## 8. Questions for the auditor

1. Is hypothesis A's mechanism plausible as stated? In particular, can a
   chord-bounded cell lift turn a transversal end inside the sliver into an
   out-and-back edge, given that the seed lies **on** the uv side
   (`side_gap_uv` = 0)?
2. Is EC-0's intervention sound? Does subdividing the edge along the true
   curve change anything other than the sliver, for example the arrangement's
   topology or the station spacing?
3. Which second factor (B, C or D) would you check first, and is there a
   candidate missing from §5?
4. Is any "ruled out" verdict in §4 weaker than stated?

## 9. ADDENDUM (2026-11-03, later the same day): the break is a duplicated arrangement vertex, not the chord

Found by following an external reviewer's point that A needs a
downstream operation that actually consumes the bad geometry.

- **Face 140's arrangement has two vertices for one point.** In cavity face
  140's DCEL:
  - there are 85 vertex entries but only 84 distinct ids;
  - the identity 4611686018427387908 (seed index 4, on SKIN edge 1324–1392,
    lying in the interior of cavity face 140) appears as two vertices,
    index 51 and index 52;
  - each has degree 1 (arc only); the model points are bit-identical;
  - u = 0.3931633307150721 vs 0.39316333071615456 (|Δu| = 1.08e-12),
    v differs by 1.5e-13.
- **Face 153 is identical in mirror:** seed index 6, |Δ| = 1.09e-12.
- **No other face has a duplicated vertex** (0 of the other 156 DCELs).
- **Why the vertex splits:** `build_dcel` → `canonical_points` merges two
  points only if each coordinate differs by at most `POINT_TOL = 1e-12`
  (`face_arrangement.rs:41`, `close_points` at :2482). Each arc meeting at
  the seed (arc 44 from skin face 1324, arc 40 from skin face 1323)
  computed its own uv image of the seed on cavity face 140, and those
  images differ by 1.08e-12, so the merge fails.
- **The consequence:**
  1. the SSI chain across face 140 is split into two dangling halves;
  2. the chain no longer separates face 140 into two cells (all its edges
     border cell 3994 and nothing);
  3. the cell walk traces both halves out and back: these are the 79
     backtrack removals on face 140;
  4. R4 then sees an inconsistent adjacency (the M4 W-SLIT edge).
- **Separation over the population:** of the 48 seeds lying inside a partner
  face (where two arcs share that face and must share one vertex):
  - 46 have a uv gap of exactly 0 (bit-identical);
  - **0** have a gap in (1e-13, 1e-12];
  - **2** have a gap > 1e-12: exactly the two failing seeds, at 1.082e-12
    and 1.089e-12.

  A deterministic, mechanistic rule.
- **Why M1/M6 missed it.** They examined the chain's endpoints on cavity
  edge 182–183 (seeds 83/85), comparing each seed on the two faces of its
  own edge. The break is mid-chain, at a skin-edge seed, in a THIRD face
  (the cavity face it pierces).
- **Revised assessment:**
  - **E (new, leading):** the arrangement decides vertex identity by uv
    distance against a fixed 1e-12, while the two per-arc uv inversions of
    one model point differ by about 1e-12. One seed becomes two vertices,
    and the chain breaks.
  - **A (chord–curve sliver) is now most likely co-located, not causal.**
    The failing chain happens to end on the bulging edge, but the break is
    elsewhere.
  - **C:** `rebuild_fallbacks` = 0. The backtrack removals are downstream
    of E and cleaning up its symptom, not its cause.
- **Open:** why these two seeds' per-arc uv images are not bit-identical
  when the other 46 are (a different inversion route or starting point for
  one of the arcs?).
