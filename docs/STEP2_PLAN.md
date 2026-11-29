# Step 2 plan: composing curved solids exactly (edge cells, miters, corner blends, collapsed boundaries)

**Status:** in progress, 2026-11-29 (owner go-ahead: "pick up from state.md
and keep it all moving", then "finish the overall plan in one sweep without
intermediate building"). Phases 1a/1b, 3, 4 and 2 (circular sections) are
implemented on `session/cover-domain`; Phase 5 (loft apex) is implemented
opt-in (§11.5); Phase 1c and the row census of Phase 6 are open. §10
records the problem-set answers, §11 the results. Revision 2 folded in an
external review (nine points) and two follow-up notes; §9 logs each decision.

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
- Circular arc-piece sweeps that can form one tube are the default after the
  Phase 2 row guard. `LOOK_NO_ARC_PIECES=1` restores station lofts.
  `LOOK_ARC_PIECES=1` also allows sweeps emitted as separate touching pieces.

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

## 10. Problem-set answers (external reviewer, relayed by the owner 2026-11-29)

All gating items answered; the numeric checks in §11 confirm each one on
real recordings.

| Item | Answer |
|---|---|
| 1 Miter partition | Holds for every convex angle: A ∪ B = (A ∩ {u ≤ v}) ∪ (B ∩ {v ≤ u}); needs one removal function f_r for both zones. |
| 2 Miter extent | No extension past the corner: the miter recedes into the edge, x = u cot(θ/2), at most r cot(θ/2). |
| 3 Shared curve | Both cylinders meet the bisector plane in one ellipse, semi-axes r / sin(θ/2) and r. |
| 4 Reflection | Reflection in the bisector plane maps one cell's parametrization onto the other's; build the interface once, reference it twice. |
| 5 Cancellation | Correct for a conforming decomposition (the boundary operator is linear on chains); disjoint interiors alone are not enough: every positive-area contact must be represented with matching subdivision. |
| 6 Manifold checks | Every edge used twice with opposite orientation, every vertex link one cycle, valid faces (one component). Euler characteristic is a cross-check, not a proof. |
| 7 Three layouts | Manifold by construction under the stated admissibility; keep the cheap checks anyway. Tubes need a < R locally; global non-intersection is separate. |
| 8 Rolling-ball corner | Exact for equal radii and a perpendicular top: edge cells trimmed by the planes through the ball centre, plus the corner cell minus the ball sector over azimuth π − θ. |
| 9 Corner cell | Kite prism, V_cell = r³ cot(θ/2); removed = r³ (cot(θ/2) − (π − θ)/3). |
| 10 Oblique band | Exact degree-(p,1) rational patch: project control points along d, weights unchanged. |
| 11 Volume | V = A λ(c_D) for affine λ; two oblique ends: A [λ1(c) − λ0(c)]. |
| 12 Obtuse extension | E = w max(0, −cot θ), sufficient and necessary. |

## 11. Results (2026-11-29)

### 11.1 Phase 1a: OCC reference grid

`benchmarks/step2_occ_grid.py` (build123d 0.11.1) fillets regular n-gon prisms
(θ = 60/90/120/150°, side 10, height 8) at three radii in five layouts (one
edge, two top edges at a vertex, top + vertical, three at a corner, whole top
rim) and compares OCC's removed volume with the closed forms of §10 (a free
end at a vertex of angle θ contributes −cot(θ) I). Output:
`loop/geomap/step2/occ_grid.csv`. Bins: MATCH 30, DIFF 21, REFUSE 9.

- Every 90° cell matches to ≤ 1.3e-7 relative, the rolling-ball corner to
  1e-14: OCC's three-fillet corner is the construction of item 8, and OCC's
  two-fillets-plus-sharp-edge corner is the intersection (miter) model
  (open question 3: yes).
- Every rim ring (pure miters) matches at all four angles.
- All 21 DIFF cells, and only they, contain a free fillet end at a non-90°
  vertex; the relative difference is constant per angle (about 1.3e-6 at
  60°, 3e-6 at 120°, 2.4e-5 at 150°) and scales as r². Classified as OCC
  approximating a fillet surface trimmed by an oblique face; not forced.
- REFUSE: top + vertical edge at θ ≠ 90° (unequal dihedral angles), outside
  the construction by design (item 1 needs one removal function).

### 11.2 Phase 1b: why two cutters failed

Two fillet cutters on edges sharing a box corner, subtracted one after the
other, refuse at R6 assembly (`AssemblyNonManifold`), for top-top and
top-vertical pairs alike; the surface cover completes (151 fragments, 0
unpaired). Single, corner-disjoint and two chamfer cutters assemble. H1
(tracing at the tangent point) is refuted; the failure is in assembling the
two cutters' faceted walls where they cross. Not pursued further: the
composite cutter never asks the boolean to cross two cutters. Repro:
`diag_crossing_cutters` (ignored) in `truck123d/tests/step2_composite_cutters.rs`.

### 11.3 Phases 3 and 4: composite fillet cutters (implemented)

The existing single-edge cutters were already faceted prisms (the realize
prism drops the arc carrier and authors chord walls), so the composite is
authored the same way: one `SolidSpec::Polyhedron` per connected set of
filleted edges, built by the door (`_fillet_composites`):
- edge cell = the chorded fillet section swept between two end planes; free
  ends keep the old perpendicular cap with the obtuse extension (item 12);
- two edges at a vertex: both cells end on the bisector plane of their
  unshared faces (items 1-4); refused typed when the dihedral angles differ
  or the shared face is not perpendicular to that plane;
- three edges at a vertex: the rolling-ball corner cell (items 8, 9) for a
  corner with one face perpendicular to the other two (all box and straight
  prism corners); the sphere sector is chorded on the same π/16 grid as the
  edge arcs, so the interfaces share vertices;
- interface vertices are created once under construction keys (never by
  distance); a cell computing a different coordinate for a key refuses;
  interface faces are omitted from both cells; the result is audited (edge
  used once each way, every vertex link one cycle) in the door and again by
  the realize leaf (`polyhedron_validate`, convex planar faces).

The oblique-ended exact band (item 10) was not needed: chorded cutters have
planar trapezoid walls at an oblique end. It stays the construction for a
future exact-carrier cutter. Facts (volume, bbox) and mesh are closed forms
of the polyhedron, so the §2 three-engine question does not arise for it.

Checks (all against closed forms, `step2_composite_cutters`): two top
fillets and top + vertical at a box corner equal the chorded closed form
A(L1 + L2) − 2I to 1e-9; the whole box rim (χ = 0) A·P − 8I; hexagon rim
A·P − 2 Σ cot(θ/2) I; three at a box corner and at a 120° hexagon corner
within the chord allowance of the smooth form (rims, vertical section,
corner cell, free-end term); unequal dihedrals refuse typed. Two old refusal
pins in `long_tail_cutters` (hexagon top rim, three fillets at a box corner)
now assert construction.

### 11.4 Phase 2: tubes (implemented for circular sections)

`SolidSpec::Tube {radius, x_dir, pieces}`: a circle swept along a G1 chain of
line and arc pieces, frame carried exactly (constant on lines, turned about
each arc axis). The realize leaf authors one ring of 32 vertices per station
(line ends, every π/16 of an arc), shared by both neighbouring bands; line
bands carry the exact degree-(2,1) ruled conic net, arc bands the exact
degree-(2,2) torus net (section quarter revolved, weights w_section·w_turn),
caps the conic O-grid. Facts: Pappus π r² L exactly; bbox from station disks
plus the sagitta. A circular section centred on the path records one tube.
Other sections use the station loft unless separate pieces are enabled with
`LOOK_ARC_PIECES=1`. Checks: the arc and spline-biarc sweep tests, and
a quarter-bend tube inside a block: the cut constructs (the motorbike
refusal mode), keeps all 50 tube faces, and removes exactly the tube under
the same measure; the union is the block.

Measure finding: realize's 3-D ear-clipping face measure under-reads thin
curved bands (a torus band 11.25° wide projects to a sliver): the tube reads
14,921.6 by its parameter strips (0.9925 of Pappus, the 32-gon) and 13,098.7
by 3-D ear clipping. Boolean result faces carry no loop parameters, so their
volume comes out of the 3-D path. Any census of curved rows inherits this
(the "faceted measure under-measures merged curved bands" caveat).

### 11.5 Phase 5: loft apex (implemented, opt-in)

Owner decision 2026-11-29: fold the apex into the identity authority, not
into each cover pass. The apex face is a normal triangle `[a_i, a_j, apex]`
(topology consumers see nothing new); the collapse lives in the net: the
degenerate-row cone patch (the ring segment's control row and a row of apex
copies with the same weights) is entered at uv (1,1) and left at (0,1).

- `RationalNet` carries an optional pole (loop position, departure uv);
  admission checks that the side collapses; `map_points` and
  `reversed_loop(keep_first)` keep it; `trim_uv()` is the face's domain
  polygon and `side_start_uv()` the uv each side starts at (both identical
  to `loop_uv` without a pole).
- Deciders routed through it: `face_trim` (trim polygon),
  `triangulate_leaf_face`, and the tracer's three side reconstructions
  (`edge_uv`, `uv_on_authored_edge`, the boundary-seed walk).
  `authored_loop_uv` answers None for pole faces (no per-vertex view), so
  the remaining cover passes skip them instead of misreading them.
- Loft leaf: a zero-length line section at either end is an apex, closed by
  the exact cone. Legacy facts: exact cone volume (area x height / 3 for a
  planar section), bbox widened by the apex, mesh fan.
- Door: build123d `Vertex`; an apex section records under
  `LOOK_LOFT_APEX=1`, refuses typed otherwise.

Checks (`step2_composite_cutters`): square apex loft = pyramid on prism
exact to 1e-9, also as a block subtraction; circle apex loft within 2% of
the exact cone and cylinder (faceted measure); a plane cutting through the
apex faces gives the exact frustum (46) after the tracer fix (side gap 0.87
mm -> 1.8e-14). The remaining cover passes that read per-vertex uv are the
incidence plan's consumer migration (P2/P4); f14d results are in STATE.

The f14d airframe exposed another consumer: R4 membership had no parameter
region for a collapsed side and returned `SeedUncertified`. Using the existing
face trim in membership lets the full airframe construct with
`LOOK_LOFT_APEX=1`. The airframe also produced an isometric PNG from its
realized boundary (4,856 faces, 64,382 triangles). Apex stays opt-in pending
the remaining collapsed-side consumers.

### 11.6 Open

- Phase 1c: classify the f14d inlet/nozzle and motorbike exhaust refusals,
  and re-record the motorbike frame/handlebar/centre-stand rows with
  `LOOK_ARC_PIECES=1` (the harness needs the upstream clone with imports
  rewritten to `cadgen.build123d`).
- Phase 6: real-row census (hypercar, falcon, f1) for the fillet change; the
  full-suite comparison is in STATE.

### 11.7 Conformance with the shared identity model

Checked against `SHARED_IDENTITY_MODEL.md` (one owner per fact, evidence on
every fact, freeze before use, distance never decides identity).

Conforms:
- Interfaces inside a composite cutter are recipe facts (source 1): each
  shared vertex is created once under a construction key and named by both
  cells; coordinates are only cross-checked.
- A tube's joint circles exist once inside one leaf, so the boolean is never
  asked whether two pieces' caps are the same circle.
- Tilted tube sections are represented exactly, not snapped.

Fixed in this pass (door only):
- Junction corners were found by rounding coordinates to 9 digits, and faces
  by rounded unit normals. Both now use the base's authored ids: a box corner
  is its sign triple and a face its (axis, sign); a prism vertex is (level,
  ring index) and a face is the cap or side i.
- The chorded fillet carried no evidence. Every fillet result now carries an
  `_intent_fidelity` record (`chorded_blend`: arc step π/16, closed-form
  bound r (1 − cos(π/32)) on the surface deviation).

Open:
- The cutter's strips lie on the base's faces, its edges along the base's
  edges, and its corner vertices are base vertices. All of that is known by
  construction, but nothing declares it, so `base − cutter` rediscovers it
  through the tolerance band (Snapped where it could be Certified). Closing
  this needs the recipe manifest (P5) or, better, the local rewrite of
  `STEP3_PLAN.md` §4, which removes the second boolean.

### 11.8 Volume references for the production guard

The Hypercar ruled tub skin exposes a large bias in OCC's default volume
integration. For the same OCC solid, the default gives 179.11 million units³,
adaptive Gauss gives 246.60 million across three tolerances, and a fine OCC
triangulation gives 246.93 million. Look gives 253.07 million by triangulation
and 243.34 million by surface flux, with 82 unverified pieces. The old default
OCC volume substantially overstated the difference on this skin.

The completed tub still differs. The source leaves the tunnel separate in
OCC and fuses it in Look. Adaptive OCC volumes are 277.76 million for the tub
and 56.43 million for the tunnel. Separating the tunnel in the Look recording
gives 345.17 million faceted and 309.64 million by surface flux for the tub.
The Look flux still has 4,845 unverified pieces. The OCC source produces
extra positive and negative solids in the aperture cuts before its final
recovery, so a matching construction history is still needed for this guard.
Rerunning the whole OCC chassis with `LOOK_REFERENCE_CONVERGED=1` changes
the reference from 497.16 to 553.54 million. Look's 593.65 million faceted
volume is 7.25% higher than the adaptive reference, with 128 components in
Look and 129 solids in OCC.

The F1 sidepod panel recordings differ only by a mirror placement. Look
reflects the realized boundary exactly, then triangulates each reflected face
again. The per-face signed volume differences add to 57,957.02 units³, the
entire measured difference between the two panels. The absolute OCC gap is
a separate check. One adaptive reference attempt returned a null shape during
a panel fuse, and a serialized retry ran for nine minutes without a result.
The engine-cover core OCC build hit a 300-second watchdog.

