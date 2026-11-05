# The monocoque slit: a causal account in computational-geometry terms

Prepared 2026-11-04 for an external reader who knows the mathematics
(planar arrangements, B-rep Booleans, floating-point predicates) but not this
codebase. It supersedes the open hypotheses in
`loop/audits/2026-11-03_slit_evidence.md`, which it summarises.

All numbers are floating-point measurements on one input. None is
certified. Statements marked **Lemma** or **Proposition** are proved here in
the abstract. Statements marked **Observation** are measured. Statements
marked **Judgement** are the author's assessment of how the two fit together.

---

## 1. The setting, abstractly

A Boolean `A − B` of two solids bounded by trimmed parametric surface
patches is evaluated in six stages.

1. **Contact.** Compute the surface/surface intersection (SSI) curves between
   faces of A and faces of B. Each curve is traced between **seeds**: points
   where it meets a face boundary. Each seed carries a stable integer
   **identity**.
2. **Split.** For each face `F` with parameter domain `D_F ⊂ ℝ²`, build the
   planar arrangement (a DCEL) of `∂D_F` together with the uv images of the
   SSI arcs crossing `F`. The bounded faces of this arrangement are the
   **cells**, the pieces the face is cut into.
3. **Classify.** Label each cell inside or outside the other solid. The
   label is propagated over cell adjacency with a ℤ₂ rule:
   - crossing an SSI edge flips the label;
   - crossing an original (authored) edge does not.

   An adjacency cycle whose flips sum to 1 mod 2 is a contradiction, and the
   stage refuses.
4. **Select, assemble.** Keep the cells the operation needs, and weld them
   along shared vertices matched by exact identity.

The failing instance:
- The input row is `f1/monocoque`, a racing-car tub, cut as `skin − cavity`.
- The skin has 2,920 faces and the cavity 1,088.
- The model-space working tolerance is τ = 0.1 mm.
- Before this work, stage 3 refused with an odd parity cycle, and stage 2
  removed 158 "slits": out-and-back edge pairs that a cell walk traverses
  in both directions.

## 2. The decisive data structure: vertex identification in the arrangement

To build `F`'s arrangement, every arc contributes its endpoints as uv points.
Points from different arcs that represent the same vertex must become **one**
DCEL vertex. This implementation identifies them by **coordinate
proximity**. Two uv points `p, q` are merged iff

    ‖p − q‖_∞ ≤ δ,   δ = POINT_TOL = 1e-12        (merge rule M_δ)

`canonical_points` and `close_points` apply this rule. The rule is not keyed
on the seed identity, even though every endpoint carries one.

### Lemma 1 (tolerance identification has an empty safe window in general)

Let the true vertices on `D_F` be `V`. Each producer `k` returns an image
`v̂_k = v + e_k` with `‖e_k‖_∞ ≤ ε`. Let `σ = min_{v≠w∈V} ‖v − w‖_∞`.
M_δ yields exactly one DCEL vertex per true vertex for every admissible
error if and only if

    2ε ≤ δ   and   δ < σ − 2ε.

*Proof.*
- **Sufficiency.** Two images of the same vertex are at distance at most
  `2ε ≤ δ`, so they merge. Images of distinct vertices are at distance at
  least `σ − 2ε > δ`, so they don't.
- **Necessity.** If `δ < 2ε`, take `e_1 = −e_2` with `‖e_1 − e_2‖ = 2ε > δ`:
  one vertex splits. If `δ ≥ σ − 2ε`, push two distinct vertices towards
  each other by `ε` each: they merge. ∎

**Corollary.** Merging by proximity is correct only while the producers'
error ε stays below δ/2. Nothing in the pipeline bounds ε against δ.
Raising δ trades split vertices for merged ones without removing the
failure mode. Merging by identity has no such window, because it doesn't
depend on ε at all. Since ‖·‖_∞-proximity is not transitive, a merge rule
based on it is also not an equivalence relation: chained near-points can
merge or not depending on processing order.

**Observation 1 (ε is not small against δ here).**
- The arc-start corrector described in §3 moves a stored seed uv by about
  1.09e-12.
- The cover stage's deliberate side-snap moves endpoints by up to
  `duv_max = 4.42e-12`.

So the producers in this pipeline perturb uv by about 1–4 × 10⁻¹² against
`δ = 1e-12`. By Lemma 1, the safe window is not guaranteed even before
looking at `σ`.

## 3. The defect: one seed, two vertices

**Observation 2 (site).**
- In the arrangement of cavity face 140, the seed with identity
  `4611686018427387908` appears as **two** DCEL vertices.
- They have identical model points, each has degree 1, and they are
  `|Δu| = 1.08e-12` apart (`Δv` = 1.5e-13).
- Cavity face 153, its mirror image, has the same defect at its own seed
  (1.09e-12).
- No other face of the 158 arrangements has a duplicated vertex.

**Observation 3 (perfect separation).** 48 seeds lie in the interior of a
partner face, where two arcs share the face and so must share one vertex.
Their uv gaps:

| gap | count |
|---|---|
| exactly 0 | 46 |
| in (1e-13, 1e-12] | 0 |
| above 1e-12 | 2 (exactly the two failing seeds) |

**Observation 4 (provenance of the two images; EC-0 arm 0).** The two
images do not come from two independent inversions. Both start from one
stored value, the multi-start Newton inversion of the seed onto face 140 (4
function evaluations). They then diverge:
- arc 44's endpoint uses the stored uv unchanged;
- arc 40's start is the **corrected start** of the step-wise curve tracer,
  which re-projects the stored point and moves it by 1.09e-12.

At the three control seeds, the corrector leaves the stored uv
bit-identical. A neutrality check confirmed the instrumentation changed no
pipeline output: 23 diagnostic lines, sha256 identical.

So the defect is: **a point that has one identity gets two coordinates from
two producers, and the arrangement trusts the coordinates rather than the
identity.**

## 4. Why a split vertex produces both reported symptoms

### Proposition 2 (a split interior vertex destroys separation and forces bridges)

Let `γ` be a simple arc chain across `D_F` from one boundary point to
another, made of arcs `γ_1, …, γ_m` meeting at interior vertices. If one
interior vertex is replaced by two distinct vertices of degree 1, then:

1. `γ` no longer separates `D_F`. The two halves are trees attached to the
   boundary, and a tree adds no faces to a connected planar graph (Euler:
   `V − E + Fc` is unchanged when a pendant edge and its endpoint are
   added). So the cells on the two sides of `γ` become one cell `C`.
2. Every edge of the two halves is a **bridge** with `C` on both sides. A
   boundary walk of `C` traverses each of these edges once in each
   direction: these are the out-and-back "slits".

*Proof.* Part 1 is Euler's formula applied edge by edge, plus the Jordan
curve theorem for the intact chain (which does separate). Part 2: an edge
of a plane graph has the same face on both sides iff it is a bridge, and a
face walk traverses a bridge twice, once in each direction. ∎

### Proposition 3 (the bridge cell makes the ℤ₂ labelling inconsistent)

Suppose the true intersection curve, of which `γ` is the uv image,
separates `D_F` into the side inside the other solid and the side outside
it. Then the merged cell `C` meets authored (non-flipping) edges on both
sides, and the ℤ₂ propagation admits no consistent labelling.

*Proof.*
- `C` touches the face boundary on both sides of `γ`.
- Across those boundary edges lie cells of neighbouring faces whose correct
  labels differ, because they lie on opposite sides of the intersection
  surface.
- Crossing an authored edge does not flip the label. So `C` would have to
  equal both labels, and the stage refuses.
- In cycle form: neighbour on the inside side → `C` → neighbour on the
  outside side, closed through any path that crosses the intersection
  surface once elsewhere. The flips along it sum to 1. ∎

**Observation 5 (matches both propositions).**
- **The slits:** 158 slit drops, 79 on face 140 and 79 on face 153.
- **The odd cycle:** the minimal odd cycle found by parity union-find has
  length 5 and parity 1. Its single anomalous edge is an authored edge of
  the merged cell, between fragments 3992 and 3994.

## 5. The interventions (EC-0): a causal test

Each arm is a separate commit on a branch that is never merged, rerun on the
unchanged input.

| arm | intervention | duplicate vertices (faces 140/153) | slit drops | classify stage | whole operation |
|---|---|---|---|---|---|
| base | none | 1 / 1 | 158 | refuses (odd cycle) | refused |
| 1 | δ := 2e-12 (a causal probe, not a fix) | 0 / 0 | **0** | **passes** | **constructs** (311 s) |
| 2 | merge all endpoints that carry one seed identity to one uv (the seed's stored uv) | 0 / 0 | 30, moved to faces 0 and 924 | not reached | refused at split (6 unpaired cells) |
| 3 | subdivide the bulging cavity edges into 8 spans along the true curve (tests the earlier "chord sliver" hypothesis) | 1 / 1 | 158 | refuses, same edge | refused |

"Constructs" means the top-level evaluation returned a solid and not a
refusal: select and assemble both completed.

**Judgement (causation).** The duplicated vertex is the cause of the slits
and of the classification refusal.
- **Arm 1:** removing the duplicate, and nothing else at this site, removes
  every symptom, and the operation completes.
- **Arm 3:** the chord intervention leaves the duplicates and every symptom
  unchanged. The bulging-edge geometry (sagitta 0.335 mm, chord-stored
  edges) is co-located with the failing chain's end but not causal.

Confidence is high for this input. The interventions are clean, the
separation in Observation 3 is perfect, and Propositions 2–3 derive the
exact symptoms from the defect. It is one input, so it is not a population
claim.

## 6. Why the naive identity merge fails (arm 2), and what the fix must be

**Observation 6.**
- Two seed-identity groups sit at **corners**, on the boundary shared by
  both operands' faces: seeds 1/48, identity …905, and seeds 45/127,
  identity …949.
- At these, one endpoint is **snapped exactly** onto a parameter side of its
  face (for example `u = 0.0` bit-exactly), because split-stage incidence
  tests "lies on side `u = 0`" by exact equality.
- Arm 2 replaced that snapped value with the seed's stored inversion uv,
  `u = 3.2e-16`. That took the endpoint off the side, broke incidence at
  split (6 unpaired cells), and created 30 new slits on the corner faces.

### Lemma 4 (identification must respect every exact constraint on the vertex)

Let a vertex `v` be constrained by a set of exact predicates `P(v)`: an
identity equality and, when it lies on a side `s`, the incidence predicate
`π_s(v) = c_s`. A choice of representative `r` among the images `{v̂_k}` is
sound only if `r` satisfies all of `P(v)`. If the images disagree in a
constrained coordinate, no representative chosen only by identity is sound
in general.

*Proof.* Arm 2 is a constructive counterexample. The identity-chosen image
violates `π_s(r) = c_s` by 3.2e-16, and the incidence test is exact, so the
vertex leaves the side. Conversely, for a vertex on side `s` take `r` with
`π_s(r) = c_s` and the remaining coordinate from the identity's stored value:
it satisfies both predicates. ∎

**Consequence (the specification for the fix, EC-1).** Vertex identification
in the arrangement must be:
- **keyed by identity**, not by proximity (Lemma 1);
- **role-aware:** coordinates fixed by an exact incidence (side or axis
  snap) keep the snapped value, and only the free coordinates take the
  identity's single stored value (Lemma 4).

Equivalently: unify first by identity, then apply the side snap to the
unified point, so that the two operations commute. The tracer's corrected
start must not become a second, competing image of a seed that already has
an owned uv. The tolerance δ is then needed only for points that have no
identity, if any.

Raising δ (arm 1) is rejected as a fix. By Lemma 1 it only moves the cliff,
and Observation 1 shows that producer perturbations of up to 4.4e-12 already
exist.

## 7. What is not established

1. **Correctness of the constructed solid.** An independent oracle combines
   three-axis ray parity against the other operand with containment in a
   reference mesh of the same cut from OCC, a reference kernel. Bin C is
   "the three parity axes agree with each other but disagree with the
   reference".
   - Before the fix, bin C covered 0.57% of fragment area. That figure was
     taken while 3,954 fragments (most of the area) were unlabelled because
     classification had refused.
   - Under arm 1, with every fragment labelled, bin C is **28.96%** of area.

   The operation completes, but **whether its result is the right solid is
   unknown and possibly materially wrong.** Candidate explanations, none
   tested:
   - (a) the operands themselves differ from the reference: authored edges
     are stored as chords while surfaces follow a spline, and 356 of 7,910
     shared edges have surface-to-surface gaps above τ, the largest
     126 mm;
   - (b) the oracle is unreliable near those gaps;
   - (c) a real classification error elsewhere.
2. **Generality.** One input. Any input where a seed's two images straddle
   δ would fail the same way. The population rate is unmeasured. EC-1 is
   to count duplicate vertices across the corpus.
3. **Which image is better.** Arm 0 shows the stored inversion and the
   corrected start differ, not which has the smaller residual. EC-1 must
   compare residuals before making the stored value canonical.
4. **Arm 1's side effects.** Raising δ globally could also merge distinct
   vertices elsewhere. The operation completed, but no audit of
   newly-merged pairs was made, which is another reason not to adopt it.

## 8. A note on the static analysis (context only)

A source-level linter, REP-2, flags comparisons between values that two
different producers computed for one entity. In principle that is exactly
the pattern of §3. Once its hard-coded list of function names was removed,
it could **not** see this site. The per-arc uv values carry no provenance
annotations, so the comparison's operands are untracked. This is recorded
as a coverage gap of the tool, not as evidence about the geometry, and
EC-1 adds the annotations.

## 9. Summary of judgement

| claim | status |
|---|---|
| One seed becomes two arrangement vertices on faces 140/153 | measured, deterministic |
| Cause of the split: the tracer's corrected start versus the stored inversion, differing by about 1.09e-12 against δ = 1e-12 | measured |
| The split implies the slits and the odd parity cycle | proved (Props. 2–3), and matches the observations |
| The split causes the failure | interventional, high confidence on this input |
| The chord/sliver geometry is not causal | interventional (arm 3) |
| Proximity identification is unsound without an error bound | proved (Lemma 1) |
| The fix: identity-keyed, role-aware vertex identification | derived (Lemmas 1, 4) and partly tested (arm 2 shows identity alone is insufficient) |
| The constructed result is geometrically correct | **open; evidence against it (29% of area in bin C)** |
| The defect occurs on other inputs | open |

## Sources

- EC-0 result: `loop/results/EC-0.json`; per-arm measurements in
  `loop/geomap/ec0/arm{0..3}.json` on branch `packet/EC-0` (3c5913bc).
- Prior evidence and the measurement definitions:
  `loop/audits/2026-11-03_slit_evidence.md`.
- Code:
  - `vendor/truck/truck-shapeops/src/boolean/face_arrangement.rs`:
    `POINT_TOL` at :41, `canonical_points` at :2259, `close_points` at
    :2482;
  - the tracer and corrector: `float_trace.rs`;
  - the seed inversion: `edge_face_roots`.
