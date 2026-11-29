# Step 2 plan: composing curved solids exactly (edge cells, miters, corner blends, collapsed boundaries)

**Status:** plan, 2026-11-29. Not started. Owner go-ahead required before
implementation (owner instruction: check in before step 2; no build/test runs
before then). Revision 2: folds in an external review (nine points) and two
follow-up notes; §9 logs each decision.

**Context in one paragraph.** Primitive solids are closed, oriented boundary
representations whose topology is authored explicitly (vertices, edges and
faces; shared edges identified by vertex pairs, never by distance). Each face
carries an exact patch (plane, degree-(2,1) rational band, spline net); curved
boundaries are subdivided at fixed angular steps for topology and measurement.
The boolean is a fixed pipeline: pairwise surface intersection by seeded
tracing, face splitting, inside/outside classification, selection, and
assembly into a closed oriented boundary. No fitting or healing; every
tolerance decision is graded (Certified / Snapped / FloatDecided). A fillet is
currently "solid minus cutter": a prism along the edge whose section is
bounded by the edge, the two tangent points and the tangent arc. Single
cutters and corner-disjoint cutters are exact. **Two cutters on edges sharing a
corner fail assembly (non-manifold)**; three filleted edges at a corner refuse
by design.

## 1. Governing principle

**Partition, author, assemble.** Partition the material to remove into cells
with disjoint interiors whose boundaries are known in closed form; author all
cells into ONE topology so every interface (shared face, its boundary edges,
vertices and subdivision) exists once and is referenced by both cells with
opposite orientation; cancel paired interfaces combinatorially; subtract the
single resulting cutter solid once. When the boundary of a would-be boolean is
known by construction, author that boundary directly instead of computing it.

Consequences:
- Building the cutter never intersects two curved surfaces. The one remaining
  subtraction (solid minus composite cutter) meets the solid's own faces only
  in deliberate coplanar contacts, which already work exactly (chamfers).
- Isolated corner tangencies are represented as existing vertices.
  Cylinder-plane and sphere-cylinder tangencies along seams remain and are
  authored edges, not computed intersections.
- The same machinery builds curved sweep tubes (line and arc pieces sharing
  circular caps), which currently refuse when their pieces are separate
  solids inside a larger boolean.

## 2. Architecture constraint (decided in Phase 1)

New constructors should target ONLY the authoritative realization; the render
mesh and the facts (volume, bbox) should consume it, not re-implement it.
Today the render (GLB) goes through a separate legacy mesher and facts through
a separate legacy evaluator, so each new primitive would otherwise need three
implementations that can disagree. Phase 1 decides whether new primitives can
be realize-only (render tessellates the realized boundary; facts come from the
constructor's closed forms or from realize's measurement). Existing legacy
constructors are untouched; no migration is part of this step.

## 3. Phases

| Phase | Content | Est. |
|---|---|---|
| 1. Semantics, references, diagnosis | (a) Closed forms (§5) and an independent OCC reference (build123d/OCCT on the same recipes: volume, area, face count) over a grid: boxes and straight prisms with interior angles 60/90/120/150 deg; corner types: one fillet ending at a sharp corner, two meeting, three meeting; r in {0.05, 0.2, 0.45} x shortest adjacent face size; predefined outcome bins. (b) Find the first failing pipeline stage for two crossing cutters (decision log); hypotheses: H1 tracing fails at the isolated tangent point where both cylinders touch the top plane; H2 overlap of two subtrahends' coplanar faces (unlikely: chamfers have the same overlap and work); H3 the two cutters' independently subdivided arcs do not lie on the exact intersection curve, so fragments fail to pair; H4 other. (c) Classify the real-row refusals: f14d inlets (non-manifold), f14d nozzles (winding audit), motorbike exhaust. (d) Decide §2: can the render path mesh a node from its realized boundary? | 1 day |
| 2. Composite authored solids | A spec form for a solid given as cells; author the cells into one topology; cancel internal faces that pair with opposite orientation; audit the exterior (every edge used exactly twice, consistent orientation, no pinched vertex, Euler characteristic). First validation: sweep tubes (line pieces = two-section ruled bands, arc pieces = partial revolves of the section) on the motorbike frame, handlebar and centre-stand rows. | 2-3 days |
| 3. Generalized edge cells | The prism constructor with oblique end planes: for end plane n.x = b and axis d, the far boundary of a section point q is q + lambda(q) d with lambda(q) = (b - n.q)/(n.d), affine in q. A circular arc's rational quadratic control points map by the same affine projection with the same weights, so the band stays an exact degree-(2,1) rational patch S(t,s) = q(t) + s lambda(t) d; volume = section area x lambda(centroid). Miters: two edge cells cut by the bisector plane, authored into one composite (no boolean). | 1-2 days |
| 4. Corner blends | Definition: equal-radius rolling-ball blending of a convex polyhedron is the opening (P erode B_r) dilate B_r; locally the ball centre is the intersection of the three inward-offset face planes, faces stay planes, edges become cylinders, vertices sphere patches. Construction for corners whose top face is perpendicular to the side faces (all box and straight-prism corners): author the corner cell's boundary directly (retained planar regions, interfaces with the adjoining edge cells, and the reversed sphere band over angle pi - theta generated by the revolve band routine) into the same composite. Fallback if the revolve builder cannot emit a band into a shared topology cheaply: cell minus revolved wedge as a local boolean. Unequal radii and non-perpendicular top faces are outside the implemented construction (typed refusal). | 1-2 days |
| 5. Collapsed parametric boundaries | Loft to a point (build123d `Vertex` sections; 3 f14d rows): the apex band is the ruled cone from the apex to each section span; in homogeneous coordinates the near-side control points are all the apex, with the far side's weights. Reuse the revolve builder's pole convention (one shared vertex, triangular faces) rather than an exemption. Separate acceptance. | 1-2 days |
| 6. Validation | Closed forms; OCC per configuration (disagreements investigated as semantic or implementation differences, never forced); f14d, motorbike and the 11 tube rows (no constructed row may stop constructing); full suite against the 204-failure baseline; construction time and number of surface-intersection calls before/after. | 1 day |

Estimate: 7-11 days; ~3,200-3,750 lines production + ~1,750 tests (§2 being
realize-only would remove ~900-1,100 of the production lines).

## 4. Acceptance

- Every supported, geometrically valid configuration constructs within a
  derived chord allowance (§5 item 7) of its closed form.
- Every unsupported or invalid configuration refuses with a named reason.
- Mathematical and OCC references stay independent; every discrepancy is
  recorded and classified.
- No regression: real rows that construct today still construct; suite
  failures stay within the baseline list.

## 5. Problem set (offline proofs; gate Phases 2-4)

Notation: corner at the origin; u, v = distances to the two side faces, w =
depth below the top face; removal width at depth w is
f_r(w) = r - sqrt(r^2 - (r - w)^2) for 0 <= w <= r.

1. **Miter partition.** For equal radii, both side faces perpendicular to the
   top, any convex interior angle: A union B = (A and {u <= v}) union
   (B and {v <= u}), since A = {u <= f_r(w)}, B = {v <= f_r(w)} and
   A union B = {min(u, v) <= f_r(w)}. Also state the longitudinal extent each
   cell needs. (Short.)
2. **Shared interface curve.** Both cylinders meet the bisector plane in the
   same ellipse, and reflection in that plane maps one parametrization onto
   the other, so both cells can share one curve record and subdivision.
3. **Interface cancellation.** With disjoint interiors and every internal
   face present twice with opposite orientation, the cancelled chain is the
   boundary of the union (chain additivity). Give a checkable combinatorial
   condition for the result to be a 2-manifold, proven for the three layouts
   used: edge-edge miter, edges meeting a corner cell, tube pieces.
4. **Rolling-ball corner decomposition.** For three equal-radius fillets at a
   corner with the top perpendicular to the sides (interior angle theta):
   removal = edge cells cut at the corner cell's planes + corner cell minus
   the quarter disc revolved by pi - theta; derive the corner cell for
   theta != 90 deg.
5. **Oblique-ended band.** Exactness of the degree-(2,1) form, the far
   boundary is exactly the projected arc, volume = area x lambda(centroid).
6. **Closed-form volumes** (computer-algebra check): two-fillet overlap
   r^3 (5/3 - pi/2); revolved wedge (pi - theta) r^3 / 3 (octant pi r^3 / 6
   at 90 deg); corner cell for theta; rounded box with a' = a - 2r etc.:
   a'b'c' + 2r(a'b' + b'c' + c'a') + pi r^2 (a' + b' + c') + (4/3) pi r^3;
   chamfered convex prism rim: P d^2 / 2 - (sum cot(theta_i / 2)) d^3 / 3.
7. **Chord-allowance bounds.** Exact volume gap between each curved face and
   its subdivided measurement (cylinder band with n chords, revolve rings,
   sphere band) so test tolerances are derived and constructions can carry
   the Certified grade.
8. **Obtuse-corner extension.** A cutter of width w ending at a convex corner
   of interior angle theta > 90 deg must extend w cot(pi - theta) past it;
   prove sufficient and necessary.
9. **Cone to an apex.** For a simple closed planar section and an apex off its
   plane, the ruled cone is embedded and its Jacobian vanishes only at the
   apex.
10. **Biarc error bound** (later; upgrades the sampled biarc record to
   Certified): explicit centreline deviation bound in span length and
   curvature variation; tube radius below every arc radius excludes local
   self-intersection.

Not provable offline: whether OCC's two-fillets-plus-sharp-edge corner equals
the intersection model (empirical, Phase 1a); the cause of the crossing-cutter
failure (Phase 1b).

## 6. Owner decisions already taken

- Step order: step 1 (door vocabulary) -> step 2 (this plan) -> step 3 (edge
  vocabulary on booleaned/lofted/revolved parts) -> 4 (section, Text, 2-D arc
  offset, ROUND) -> 5 (general shell, offset_3d) -> 6 (OCP surfaces).
- The loft apex moved from step 1 into step 2 (Phase 5).
- Arc-piece sweeps stay opt-in (`LOOK_ARC_PIECES=1`) until Phase 2 lands.

## 7. Open questions for an auditor

1. Problem-set items 1-5 and 8 (correctness gates).
2. Is "retained planar regions + reversed sphere band" exactly OCC's rolling
   ball corner for equal radii and a perpendicular top?
3. Does OCC produce the intersection-model corner for two fillets meeting at
   a sharp third edge?
4. Which tangencies, if any, does the final subtraction still compute rather
   than receive as authored edges?

## 8. Out of scope

Unequal radii, non-perpendicular tops, general spherical-triangle corners,
variable-radius fillets, fillets on curved/lofted/booleaned parts (step 3).

## 9. Review log

| Suggestion | Decision |
|---|---|
| Partition-and-assemble as the central abstraction | Adopted (§1) |
| Construct mitred cutters directly (oblique-ended band) | Adopted (Phase 3); a generalization of the prism constructor |
| Monotonicity proof of the miter | Adopted (§5.1) |
| Offset-skeleton definition of corner blends | Adopted as the definition; revolve band as implementation |
| Cancel interfaces before the boolean | Adopted, via one authored topology for all cells |
| Shared-interface identity | Adopted; free inside one topology, no separate registry |
| Precision corrections (tangency wording, acceptance, OCC independence, rounded-box formula) | Adopted (§1, §4, §5.6) |
| Separate loft-to-point as collapsed boundaries | Adopted (Phase 5) |
| Reorganized phases | Adopted, with diagnosis kept first |
| Follow-up 1: resolve the three-engine problem first | Adopted as a Phase 1 decision (§2); new constructors realize-only if the render can consume realize |
| Follow-up 2: author the corner cell boundary directly | Adopted (Phase 4) with a local-boolean fallback |
