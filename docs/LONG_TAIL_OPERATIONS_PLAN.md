# Long-tail operations plan: sweep, fillet/chamfer, shell/offset/thicken, draft

**Status:** proposal, revision 2 (2026-11-29). Not adopted and not booked.

**Evidence:** read on `session/cover-domain` at `b777011f` (worktree slot 10),
read-only. Nothing was built or run.

**Conventions:** claims marked *(H)* are hypotheses for the auditor to prove or
refute; everything else cites code.

**Revision 2:** folds in an external review of revision 1. §8 records each
suggestion and what was decided.

---

## 0. Progress (2026-11-29, branch `session/cover-domain`)

| Plan item | Status | Commit |
|---|---|---|
| Bug D1 (taper ignored), D2 (FilletPolyline z=0), D3 (sweep frame options), D4 (fillet mesh unfilleted) | Fixed | `1985d390` |
| Kernel bug: `rewrite.rs` blend face inverted on non-z edges (left-handed frame) | Fixed (found by the D4 known-answer test) | `1985d390` |
| A1 contact risk | Box minus fillet-corner prism: exact (coplanar and through caps). Slab ∪ internally tangent cylinder: exact on the faceting. Not yet: a merged curved band is under-measured by the census measure (a measurement gap, see STATE) | `1985d390` |
| K1 `LatheEdge::Arc` | Landed (facts exact; leaf chorded at 11.25°) | `91ea5cae` |
| S1 line/arc/spline chain sweeps; ThreePointArc, CenterArc | Landed as one loft through stations (faceted exactly like the revolve). Found and fixed: circle-section lofts twisted through bends (−1.4 %) | `39f255d7` |
| F1 straight-edge fillets on boxes in realize | Landed for vertex-disjoint edge sets (box minus corner-region prisms) | `e1991d49` |
| 2-D vertex fillet of a face; arcs in revolve profiles | Landed; matches OCC's fillet delta on hypercar brakes and suspension_front | `e04dfd19` |
| Non-uniform `scale` | Landed (realize, mesh, GLB; rigid-only paths refuse) | `2a857a8f` |
| H1 for primitives: `offset(solid, -t, openings)` on boxes/cylinders; primitive face vocabulary | Landed (part − inner; box shells exact) | `21bb05cb` |
| D1 tapered extrude (`extrude(taper=)`) | Landed (exact frustum / cone) | `7d9bcce6` |
| O1 2-D `offset(face, amount, kind)` | Landed (ARC and INTERSECTION; line loops) | `3b22002a` |
| S2 RIGHT (miter) transition | Landed for line-loop sections; ROUND, TRANSFORMED refuse | `5280ab2e` |
| T1 thicken | Planar faces only (= extrude) | `43b5a04a` |
| Spline sweep paths at arc density: stations every ≤11.25° of tangent turn, each on the recorded interpolant (were only its 3–10 samples, up to 69° per joint). Rollback `LOOK_NO_SPLINE_DENSIFY` | Landed; all 11 tube rows still construct, volumes move toward OCC (feed 0.981 → 0.991) | (this commit) |
| C-a biarc paths + doubly curved torus patches | Decided, not started. Both outputs facet the path at the stations: the GLB mesh path rules a band between consecutive stations (`bd_bridge/mesh.rs` `loft_mesh`, sections at 64 segments), and realize leaves are authored cells (torus and revolve leaves are 12/32-chord in the profile direction). So on screen biarcs equal dense stations until both paths build arc pieces as torus surfaces (a (2,2) rational net in realize; a revolved mesh in `mesh.rs`); they also pay off when the exact carried surface matters (booleans, STEP, certification) | — |
| C-c quarantine | Landed (`quarantined` feature) | `1df99a9c` |
| F2 rim fillets, F3 vertex stars, E1 general edge selection, H1 on ∩-forms beyond primitives, H2 metric shell, curved thicken, post-hoc draft, S2 ROUND | Not started | — |

## 1. Why the first estimates were low confidence

The first audit located code but did not read what it guarantees. The inventory
in §2 settles most of the unknowns, and mostly against reusing that code.

- **New surface types cannot enter realize.**
  - R2–R6 dispatch over a closed `CarrierFamily {Analytic, BSpline, Sweep}`
    (`truck-shapeops/src/boolean/nary.rs:3280`).
  - Every leaf face is either a `RationalNet`, or a shape that the analytic
    recognizer rebuilds from the boundary (`carrier_analytic.rs:208`).
  - `Sweep` is a bilinear chart rebuilt from the face loop
    (`carrier_sweep.rs:1-35`). It is not `SpineFrameSurface`.
  - No converter exists between a truck `Solid` and a `LeafSolid`, in either
    direction.
- **Nothing is fitted during realization.** V2 spec D9
  (`docs/CONSTRUCTIVE_GEOMETRY_KERNEL_SPEC_V2.md:52`): "No surface fitting,
  Newton iteration, sewing, healing, Boolean, or generic surface–surface
  intersection appears in the constructive realization path."
- **Most of the existing exact code cannot be reused as it stands.**
  - `SpineFrameSurface` is not exact on curved spines. It uses a 64-station
    transport grid, and `uder` drops the frame-twist term
    (`decorators/spine_frame.rs:479`).
  - `rewrite.rs` fillet requires every face of the whole solid to be a convex
    planar polygon (`rewrite.rs:224-256`). Its arc frame silently assumes 90°
    (`:548`).
  - The certified `construct/blend*`, `setback`, `offset_strata` and `shell`
    modules are checkers over affine supports. They do not construct anything
    (`blend.rs:22-32`, `shell.rs:69-76`).
- **Edges after a boolean.**
  - Face provenance survives realize (`nary.rs:3766`, `nassemble.rs:609`).
    Edge identity does not.
  - Realized curved edges are chord runs: `RING_SEGMENTS = 32`,
    `realize/leaf/mod.rs:936`.
  - Selectors are flattened to script indices (`csg/normalize.rs:211-229`).
  - `Recipe::Filleted` accepts only a leaf (`normalize.rs:84-92`).
- **Still open:** whether the boolean pipeline handles the coincident and
  tangent contacts these reductions create (§6, A1).

**Consequence.** Each operation is lowered at recipe level to leaf classes that
realize already builds exactly, combined with the existing graded booleans.
Outside the class where that lowering is exact, the op either declares a
surrogate whose fidelity to the request is recorded, or refuses.

## 2. Inventory

| Area | Code (LOC) | What it provides | Production caller |
|---|---|---|---|
| Realize leaves | `realize/leaf/{mod 2814, loft 4291, prism 2270, lathe 397, member 338, analytic 323, fillet 267}` | Exact `AuthoredK` leaves. **Prism** profiles take `Line`, `Arc`, `Circle`, `Ellipse` and `Spline` edges, and holes (`bd_bridge.rs` `ProfileEdge`; `prism.rs:9-13`). **Lathe** profiles take `Line` and `Spline` only, and a holed partial arc refuses (`lathe.rs:17`, `:80`). Loft is ruled or multi-span G¹. Screw sweep is a chorded loft. The Minkowski box fillet. | Yes |
| Explicit-incidence builder | `AuthoredK` (`leaf/mod.rs:120`, `face_with_net_and_carrier` :252) | Shared edge interner and D7 edge identity. `boundary()` emits `holes: Vec::new()` (:667). | Yes |
| Leaf seam | `nary.rs` `LeafSolid` :994, `LeafFaceInput` :342 (holes supported), `RationalNet` :143 | — | Yes |
| Realized subtree as a leaf | `realize/materialize.rs` 567, `nassemble::realized_to_leaf_solid` :985 | Works only when every face has a verified net. Drops provenance. | Opt-in |
| Spine sweep stack | `truck-geometry/src/constructive/*` (~2.5k), `decorators/spine_frame.rs` 1116, `truck-modeling/src/spine_sweep.rs` 504 | Procedural and not exact on curves | Showcases only |
| Door sweep | `corpus/ttc/door.py:5472-5577` | Ruled loft through transported stations. Takes a single line or spline edge. | Yes |
| Kernel fillet | `truck-shapeops/src/rewrite.rs` 2029 | Cylinder, sphere and torus blends on all-planar convex solids, at 90° only | Tests only |
| Certified blend and offset | `truck-certified/src/construct/{blend, blend_varradius, setback, offset_strata, stars, shell, thickness}`, `kernel/{canal, selfint}` (~12k) | Certificates, including the `t_safe` thickness bound (`thickness.rs:272`) | `certified_profile_solve` only |
| Selectors | `truck-modeling/src/selectors.rs` 704 | Axis sort, group and filter | Tests only |
| Taper and 2-D offset | `truck-modeling/src/extrude.rs` (`extrude_profile_taper` :127, `offset_profile_for_taper` :1056), `truck-geometry/src/arrange.rs` | Plane and cone walls; miter offset of line profiles | Tests only |

`docs/OP_CAPABILITY_MATRIX.md:35-36` describes fillet and chamfer as
"certified". That overstates what exists.

## 3. Governing constraints

- **C1 (D9).** No fitting, Newton iteration or healing inside realization. Any
  approximation happens at record or lowering time, as an explicit surrogate
  recipe.
- **C2 (build first).** Construction is never gated on certification.
  - Refuse only on a *certified* invalidity, or when a construction is not
    built.
  - Anything unresolved is constructed and graded `FloatDecided`.
  - Nothing is reported as more certain than its grade.
- **C3.** `truck_base::evidence` stays frozen. New vocabulary goes in an
  evidence-layer crate.
- **C4 (scope).** In-session edits cover `vendor/truck/**` and `truck123d/**`.
  Changes to `corpus/ttc/door.py` need a packet or an owner-approved scope
  change.
- **C5.** Existing rows stay byte-identical. New schema fields are optional.

## 4. Theory

### 4.0 Lowering, and the two kinds of evidence

Let **𝓛** be the exact leaf classes and **𝓑** the graded n-ary boolean over
them. A unary authoring op Op on a solid S lowers to:

```
LoweringResult { expression: Csg over 𝓛, fidelity: IntentFidelity }
IntentFidelity = Exact | HausdorffBounded { eta, object } | ApproximateUnbounded
```

The two kinds of evidence are kept apart:

- **Intent fidelity** answers: how close is the lowered expression to what the
  author asked for? The lowering records it, on the row result. It is not a
  face property.
- **Realization correctness** answers: did 𝓑 construct the lowered expression
  correctly? These are the existing R2–R6 grades, and they are unchanged.

Example: a biarc stand-in for a spline sweep can be
`HausdorffBounded{eta, object: swept set}` while its realization is
`Certified`.

**η has a scope.** η is a bound on the specific object it was certified for.
It is **not** propagated through later operations:

- erosion can delete a component under an arbitrarily small perturbation;
- fillets and booleans can amplify an input perturbation without bound.

Revision 1 claimed that Op(S̃) inherits η from S̃. That was wrong and is
withdrawn.

Lowering lives in `csg/normalize.rs`. The recorded row keeps the authoring
intent (`sweep{…}`, `fillet{…}`, `shell{…}`), so every rule can be audited and
replayed. Membership, volume brackets and the R0 round-trip all come from the
lowered tree.

### 4.1 Shared building blocks

Each block is used by at least two operations.

1. **Explicit-incidence assembly (extend `AuthoredK`; no new B-rep type).**
   - Add the following to the existing builder:
     - holes in `boundary()`;
     - glue cross-sections, i.e. identify a terminal profile with an initial
       one;
     - `close_boundary`.
   - Incidence is always *established*, never inferred from proximity.
   - **Obligation:** local incidence does not prove global embedding. A sweep
     that loops back through itself is one example.
   - Admission is therefore a bounding-volume plus certified-intersection check
     between non-adjacent bands. On failure, fall back to a regularized union
     in 𝓑.
2. **2-D corner replacement.**
   - Signature:
     `corner_replacement_2d(first: OrientedCurve2D, second: OrientedCurve2D, join: Circular{r} | Linear{d} | Intersection) -> Region2D`
     over the line and arc vocabulary.
   - Uses:
     - the fillet and chamfer profile (§4.3);
     - the joins of a 2-D offset (§4.6);
     - `FilletPolyline`.
3. **Oriented constraint region (lowering-time representation only).**
   - Definition: S = ⋂ᵢ {fᵢ ≤ 0}, where each fᵢ is an oriented analytic
     carrier: a plane, cylinder, sphere, cone or torus, interior or exterior.
   - Edits:

     ```
     CarrierEdit = Offset(d) | Draft{neutral, angle} | Replace(carrier) | Remove
     edit_constraints(region, edits) -> Result<ConstraintRegion, NotBuilt>
     ```

   - Compiled to bounded leaves by intersecting with an enclosing box. The box
     must be *proved* to contain S and its offset. Unbounded regions never
     enter 𝓑.
   - **Admissibility is syntactic on the recorded tree.** A subtree is an
     ∩-form when it is built only from:
     - convex-profile prisms, which are intersections of half-spaces;
     - analytic primitives;
     - differences with through-features, which are complements of cylinders
       or prisms;
     - intersections.

     **A union is never an ∩-form.**
4. **Edge selection.** See §4.3, "Selection".
5. **Radius admission.**
   - Signature:
     `RadiusAdmission = CertifiedSafe | CertifiedInvalid(witness) | Unresolved`.
   - Built over the existing `t_safe` (regularity, local feature clearance,
     separation).
   - Per C2:
     - `Unresolved` constructs, graded `FloatDecided`;
     - only `CertifiedInvalid` refuses.

     Revision 1 refused whenever t exceeded t_safe. That violated C2 and is
     withdrawn.

### 4.2 Sweep

**Model.** The profile is carried by a one-parameter rigid motion,
P(s) = g(s)·P₀ with g(s) ∈ SE(3). The exact motion vocabulary is:

```
SweepMotion = Translation{displacement} | Rotation{axis, angle}
```

A path is a chain of motions. Each motion builds one band and passes its
terminal placement on to the next motion. Shared cross-sections inherit their
identity at the gluing step (§4.1.1).

- **Line → `Translation`.** The band is a prism wall, or a prism leaf when
  the whole path is one line.
- **Arc → `Rotation`** about the arc axis through the arc angle.
  - Proof: on a curve of zero torsion, the rotation-minimizing frame (RMF)
    has angular velocity T×T′ = κB. On an arc that is constant, so the motion
    is a fixed-axis rotation.
  - The band is a partial revolve.
  - **Gap:** `LatheEdge` has no `Arc` or `Circle`. A circular profile on an
    arc (a bent tube, i.e. a torus segment) needs a `LatheEdge::Arc`, or a
    partial-torus leaf, before this works.
- **Non-planar chains** compose naturally: each arc is planar, and the motions
  compose in SE(3).
- **Frame law.**
  - build123d's default `is_frenet=False` is taken as the RMF *(H, check
    against OCC CorrectedFrenet; §6 B2)*.
  - With `is_frenet=True`, the frame matches the RMF within each line or arc,
    but can rotate about the tangent at a joint. Treat that as exact only for
    profiles invariant under the rotation, such as circles. Otherwise refuse.
- **Corners (G⁰).**
  - **RIGHT:** each band is clipped by the bisector plane, a ∩ with a
    half-space box. Theorem T7 gives the validity condition
    (`docs/BC_THEORY_NOTES_T1_T9.md` ~637-672).
  - **ROUND:** a `Rotation` motion about the axis through V along t₁×t₂
    *(H, check OCC semantics)*.
  - **TRANSFORMED:** refuse.
- **Helix.** `Screw` motion stays on the existing chorded loft, graded and
  unchanged.
- **Spline spines: deferred.** Keep the landed chorded-station stand-in, with
  `ApproximateUnbounded` fidelity. Measure coverage before building the biarc
  stand-in (Appendix A).

### 4.3 Fillet and chamfer

**Straight edge between planar faces.** For an edge with interior dihedral
angle θ:

- Build the 2-D corner region in the plane normal to the edge, using
  `corner_replacement_2d` (§4.1.2): `Circular{r}` for a fillet, `Linear{d}`
  for a chamfer.
- Extrude it as an **ordinary prism leaf**. The prism already accepts `Arc`
  profile edges, so no new leaf family is needed.
- Apply it as S − W for a convex edge, and S ∪ W for a concave edge.
- Exact geometry:
  - the contact lines are at r·cot(θ/2) from the edge;
  - the cross-section area removed is r²(cot(θ/2) − (π−θ)/2).

**Oblique end caps.**

- Clip: W = W^∞ ∩ H_start ∩ H_end, where W^∞ is the infinite prism and the
  half-spaces are bounded as half-space boxes.
- Admission is an affine test on the cross-section Q.
  - Write the prism as x = q + s·d.
  - The cap position is s(q) = (h − n·q)/(n·d).
  - The caps are ordered correctly iff min_Q (s_end − s_start) > 0. It is
    enough to evaluate this at the vertices of Q and at the linear extrema
    along each arc.

**Circular rim between coaxial carriers.**

- Build the same 2-D corner region in the meridian plane and **revolve** it
  (lathe).
- This needs `LatheEdge::Arc`, the same gap as in §4.2.

**Contact containment.**

- Each contact strip must lie inside its face.
- Convex planar faces: an O(n) half-plane test on the strip endpoints.
- Otherwise: classify the strip against the face's boundary arrangement.
- **Caveat:** realized boundaries are chorded. Use the recorded exact geometry
  when the base is a leaf, and the carrier-tagged runs when it is a realized
  boolean.

**Vertex stars.** The unit of construction is the vertex star, not the single
edge.

- For three convex, equal-radius planar fillets, solve the offset-plane system
  nᵢ·c = dᵢ + r for i = 1, 2, 3. Then:
  - c is the sphere centre;
  - the pairwise intersections of the offset planes are the cylinder axes.

  Each pair of offset planes meets in a line through c. So the three axes
  always meet at c whenever the planes are independent, and revision 1's
  "intersection of the axes" was not wrong. The offset-plane statement is
  adopted as the authoritative definition because it states the tangency
  directly.
- Wedges are trimmed against the star.
- Overlap of wedges inside one star is expected and allowed.
- Non-adjacent replacements must not intersect. Check with bounding boxes
  first, then certified intersection.
- Other stars refuse. These include unequal radii, k ≠ 3, mixed convex and
  concave edges, and selected and unselected edges at one vertex.

**All edges of a convex polyhedron.**

- The exact result is the morphological opening (S ⊖ B_r) ⊕ B_r.
- S ⊖ B_r is the constraint-region offset (§4.1.3).
- ⊕ B_r is the stratum neighborhood of §4.4.
- The landed Minkowski box is a special case of this.

**Other face pairs** produce canal surfaces. Those are not in 𝓛, so refuse.

**Selection** (replaces revision 1's persistent naming).

- **Identity.** Edge identity is local to the materialized child, for the life
  of one unary operation. Provenance is an optional attribute of a query, not
  part of identity.
- **Index.**
  - Build the edge-use index by one pass over the face loops.
  - Then **group chord segments into edges**: maximal runs that keep the same
    pair of adjacent faces and the same carrier class.
  - This step is needed because a realized circle is a run of 32 segments.
- **Query.** A recorded sequence of `Filter | Sort | Slice` steps, interpreted
  over the grouped edges.
- **Ambiguity.**
  - Refuse only when it changes the selected *set*.
  - For an unordered top-k selection, certify max over unselected edges <
    min over selected edges, using score intervals.

**Unary operation over a subtree.**

- `Csg::Unary{op, arg}` is a flattening barrier for N1, with stable N5 ids.
- Order: realize `arg`, select edges, lower the op, realize the result.

### 4.4 Shell and offset_3d

**Fast path: ∩-form solids** (§4.1.3).

- I = edit_constraints(S, inward offsets). This is the INTERSECTION join, and
  it is exact.
- Openings drop their constraint, or offset it outward.
- Shell = S − I.

**General ARC (metric) path: polyhedral solids.**

- Use the identity S ⊖ B_t = {x ∈ S : d(x, ∂S) ≥ t}.
- Equivalently, the closed shell is **Shell_t(S) = S ∩ N_t(∂S)**.
- This uses the realized boundary directly, so it is independent of how S was
  authored. It replaces revision 1's H-∪ provenance rule, which is withdrawn.
- N_t(∂S) is the union over boundary strata:
  - **faces:** a two-sided normal slab, i.e. a prism of the face polygon,
    with holes;
  - **edges:** a cylinder of radius t;
  - **vertices:** a sphere of radius t.
- **Pruning** *(H)*. Inside S, the neighborhood of a convex edge lies within
  the slabs of its two faces, so the cylinders of convex edges are redundant.
  So are the spheres at vertices whose incident edges are all convex.
  - Only reflex edges contribute cylinders, and only non-convex vertices
    contribute spheres.
  - Pruning reduces both the leaf count and the number of tangent contacts.
- **Risk:** at a reflex edge, the edge cylinder is tangent to the two
  adjacent slab faces along whole lines. That is the degenerate contact class
  (§6, A1).
- **Open shells.** Use S ∩ N_t(K), where K is ∂S minus the open faces' interiors.
  Rim semantics must be checked against OCC (§6, B4).
- **INTERSECTION mode on non-∩-form solids:** refuse. Sharp joins at
  non-convex corners are not given by metric erosion.

**Curved faces.** The face slab is the two-sided thicken of §4.5, which lies in
𝓛 for analytic faces bounded by principal curves. Otherwise refuse.

**Spline-face stand-ins: deferred** (Appendix B). The corpus already hollows
its lofts by hand, as outer loft − inner loft.

**Thickness and radius admission:** §4.1.5.

### 4.5 Thicken

thicken(F, t) is the region between F and offset(F, t), bounded by the surfaces
traced by the normals along ∂F. The same primitive is the face slab of §4.4.

- **Planar F:** a prism.
- **Analytic F with principal boundary curves:** lies in 𝓛 *(H)*.
  - Cylinder bounded by axial lines and cross-section circles: an annular
    sector, built with the lathe.
  - Sphere bounded by circles: the walls are cones through the centre.
- **Otherwise:** refuse.

### 4.6 Draft, tapered extrude, 2-D offset

- **Draft.** Applies to ∩-form solids only.
  - The selected face maps to its constraint through face provenance.
  - `Draft{neutral, angle}` then replaces that constraint.
  - A plane rotates about the neutral line. A cylinder with the neutral plane
    perpendicular to its axis becomes a cone.
  - Anything else refuses.
- **Tapered extrude:** draft of every lateral constraint of a prism, with the
  base plane as the neutral plane.
- **2-D offset.**
  - Construction: offset each line and arc analytically; joins come from
    `corner_replacement_2d`.
  - Admission only, at first:
    - pairwise bounding-box rejection, then line-line, line-circle and
      circle-circle predicates;
    - orientation, non-zero area and containment checks;
    - refuse collapsed or self-intersecting loops.
  - It lives in the Rust lowering, so it can reuse the arrangement
    predicates. It is not in the door.

## 5. Phases

| Phase | Content | LOC | Confidence | Acceptance (known answer) |
|---|---|---:|---|---|
| **I1** | `LoweringResult` and `IntentFidelity` on the row result | ~150 | high | Existing rows are byte-identical. A chorded sweep reports `ApproximateUnbounded`. |
| **I2** | `Csg::Unary` barrier; child-first realization through `materialize` | ~650 | medium | A unary identity op over a boolean gives the boolean, byte for byte |
| **K1** | `AuthoredK`: holes, gluing, closing, embedding admission; `LatheEdge::Arc` (exact rational arc) | ~550 | medium | A holed prism built through the builder equals the existing prism leaf. A lathe with an arc profile has the closed-form torus-segment volume π·r²·R·φ. |
| **C1** | `corner_replacement_2d` | ~300 | high | Region areas r²(cot(θ/2) − (π−θ)/2) and the chamfer triangle |
| **S1** | `SweepMotion` chain; door records multi-edge paths, ThreePointArc and CenterArc | ~700 | medium-high | Bent tube against Pappus; a non-planar FilletPolyline tube against OCC |
| **S2** | RIGHT and ROUND corners | ~350 | medium | Mitered L tube in closed form |
| **F1** | Straight-edge fillet and chamfer as a prism of C1, oblique-cap clipping, cap ordering, contact containment | ~600 | medium | Single-edge fillet volume at θ = 60°, 90° and 120° |
| **F2** | Rim fillets (lathe of C1) | ~250 | medium | Filleted cylinder rim in closed form |
| **F3** | Three-edge vertex stars; opening of convex polyhedra | ~450 | medium-low | Rounded box equals the landed Minkowski leaf; refusal battery |
| **E1** | Edge selection: incidence index, chord-run grouping, query interpreter, certified top-k | ~500 | medium | Box − cylinder: the rim and top edges by query; tie in a sort → typed refusal |
| **R1** | `RadiusAdmission` over `t_safe` | ~200 | medium | Thin-wall witness refuses; unresolved constructs `FloatDecided` |
| **H1** | Constraint region: shell fast path, draft, tapered extrude | ~800 | medium | box_shell and cylinder_shell hazard rows; tapered frustum volume |
| **O1** | 2-D offset, admission only | ~400 | medium | Offset areas of a convex and an L profile; refusal on collapse |
| **H2** | Metric shell through pruned stratum neighborhoods (polyhedral) | ~700 | medium-low | L block and glued boxes against OCC Kind.ARC |
| **T1** | Thicken of analytic faces (also the curved face slab) | ~400 | medium-low | Cylinder-patch thicken in closed form |
| **Active total** | | **~7,000** | | |
| *Deferred* | Biarc spine with residual certifier (App. A); spline-face offset stand-ins (App. B) | ~1,600 | low | — |

**Order:**
1. I1, I2, K1, C1.
2. S1, then F1.
3. E1.
4. H1 and O1.
5. F2, F3, S2, R1.
6. H2 and T1.

**Door recording for S1, F1 and O1 needs the C4 decision.**

## 6. For the auditor

### A. Risks to the approach

- **A1. Contact robustness.** Does 𝓑 realize these cases exactly?
  - S − W when W's faces are coplanar with S's faces by construction. This is
    the F1 prism of the corner region.
  - A union of slabs and cylinders that meet tangentially along lines. This is
    H2 at reflex edges.

  Find the coincident-cell path (the identity-by-construction work) and state
  whether partially coincident strips and tangent line contacts are covered.
- **A2.** Can `AuthoredK` glue mixed bands (planes, cylinder walls, torus
  bands) into one leaf? Does the analytic recognizer (`analyse_leaf_uncached`)
  or the B-spline carrier accept them?

  `face_local_patch` (`nary.rs` ~3413) builds one Bézier patch per net. Does
  that refuse multi-span torus nets?
- **A3.** Is an exact rational-arc `LatheEdge` compatible with the lathe's
  station and seam rules (`lathe.rs`)?
- **A4.** Is `Csg::Unary` compatible with N1–N5, `check_leaf` digests and
  interning?
- **A5.** Is chord-run grouping deterministic? (Two faces sharing a run;
  seam edges whose two uses lie on the same face.)

### B. Theory claims

- **B1.** The RMF on an arc is a fixed-axis rotation, so line/arc chains are
  exact SE(3) motion chains. This includes non-planar chains.
- **B2.** OCC's `CorrectedFrenet`, the default for build123d
  `is_frenet=False`, equals the RMF on lines and arcs. The ROUND and RIGHT
  transitions match §4.2. Check with STEP dumps from
  `benchmarks/occt_corpus_inner.py`.
- **B3.** The vertex-star construction matches OCC's three-edge corner on
  boxes and oblique trihedra.
- **B4.**
  - Shell_t(S) = S ∩ N_t(∂S) matches OCC Kind.ARC closed shells.
  - S ∩ N_t(K) matches OCC open shells at the rim.
  - The pruning rule (only reflex-edge cylinders, only non-convex-vertex
    spheres) is sound.
- **B5.** The ∩-form admissibility rule (§4.1.3) is sound. Inward offset
  commutes with ∩ for those constraints and gives OCC's INTERSECTION result.
- **B6.** Thicken walls lie in 𝓛 exactly when the boundary curves are
  principal curves.

### C. Owner decisions

- **C-a.** Does D9 allow a record-time *curve* fit (Appendix A)? This is
  deferred either way. **Decided 2026-11-29: yes, reframed.** Biarc
  conversion of a spline path is an explicit, recorded approximation
  operation, not a record-time loophole around D9: input spline, tolerance
  delta, output arc chain + source provenance + error record; realization
  then builds each arc piece exactly (a partial revolve of the section
  about the arc axis) with no fitting. Construction is closed form (the
  equal-d biarc: one quadratic per span); only the choice of split points
  is adaptive (bisect until the bound holds). Why: measured on the
  all_n7 trees, the current chorded spline sweep uses only the spline's
  interpolation points as stations, so 196 bent circular tubes are built
  from straight runs turning up to 69 degrees per joint (median 38); the
  Falcon feed line's chord strays about 43 mm from its path on a 34 mm tube.
  Chords err as L^2 kappa / 8; a biarc is exact on constant-curvature spans
  and much smaller elsewhere, so at equal piece count it is strictly closer
  to the spline. The error record must bound the swept solid, not only the
  centreline: surface deviation <= centreline Hausdorff + tube radius x
  tangent deviation, every arc radius must exceed the tube radius, and
  frame (section roll) deviation and global self-intersection are checked
  separately. Graded FloatDecided on a sampled bound until a certified
  bound lands.
- **C-b.** Door scope (C4).
- **C-c.** Retire or keep the spine-sweep stack, the upstream NURBS fillet and
  the certified blend/shell constructors. None of them is on this plan's
  critical path; `t_safe` is reused only as a guard. **Decided 2026-11-29:
  quarantine.** A `quarantined` cargo feature (off by default) gates
  truck-certified `construct::{offset_strata, stars, blend, blend_varradius,
  face_consumption, shell, thickness}` and truck-shapeops `fillet`. The
  spine-sweep stack is NOT unused (truck-evidence, canonical.rs, shapeops
  booleans and STEP export import it) and stays; setback/canal/contact3
  stay (certified_profile_solve). Revisit deletion after F3 and H2.
- **C-d.** Correct `docs/OP_CAPABILITY_MATRIX.md` rows 14–15 and
  `loop/STATE.md:71-74`. **Done 2026-11-29** (owner approved): the matrix
  header and cell notes now say the `certified` verdict is the facade's
  op-sequence check and list what is actually built; the STATE
  operation-family table is updated in place. The table verdicts stay,
  pinned by `pb_op_matrix.rs`.

### D. Known bugs to fix regardless

- **D1.** `door.extrude` ignores `taper=`.
- **D2.** `FilletPolyline` flattens its corner arcs to z = 0
  (`door.py:1845-1884`).
- **D3.** `sweep` ignores `is_frenet` and `transition` everywhere except the
  helix.
- **D4.** The fillet mesh path ships the base part without the fillet
  (`bd_bridge/mesh.rs:553`).
- **D5.** The `rewrite.rs` arc frame assumes 90° (`:548`). This is inferred
  and untested.
- **D6.** Bare `Cylinder`, `Cone`, `Sphere` and `Torus` `Transformed`
  implementations drop non-rigid transforms (`canonical.rs:494-550`).

## 7. Appendices (deferred designs, recorded so they are not lost)

**A. Biarc stand-in for spline spines.**

- **Construction:** a Hermite biarc per span (endpoint positions and tangents;
  deterministic balanced member), with adaptive subdivision under a budget.
- **Position error.** Use an explicit piecewise parameter correspondence.
  Then E_C = sup‖C − C̃‖, bounded by the Bernstein coefficients of
  (P·v − Q·w) divided by a lower bound on w·v.
- **Frame error.**
  - RMF angular velocity: ω = C′×C″ / ‖C′‖².
  - Relative rotation: δ_F ≤ ∫‖ω − ω̃‖, split at the biarc joints.
  - Requires non-vanishing derivatives on each interval.
- **Swept-set bound:** η ≤ E_C + 2·r_P·sin(min(δ_F, π)/2). This holds for the
  swept point set. Regularization and self-intersection need further
  conditions.
- **Prerequisite:** a generic parametric residual certifier (subdivision,
  exclusion and accumulation over the existing Bernstein and rational
  enclosures). Build it only when its first consumer is booked.

**B. Offset stand-ins for spline faces.**

- **Certify directly:**
  η = sup ‖S̃_t − S − t·N‖ over a common parameterization.
- **Decomposition:**
  η ≤ η_loft + 2|t|·sin(α_max/2), where α_max bounds the angle between the
  section normal and the surface normal.
  - The directional term does not shrink as stations are added. For example,
    t = 2 mm at 15° gives about 0.52 mm.
- **Two candidate constructions, one certifier:**
  - `SectionInsetLoft`;
  - `NormalDisplacedLoft`, which aims at the true normal offset.
- **For a whole solid,** the bound additionally requires boundary
  correspondence and the absence of topology-changing offset events.

## 8. Review log: external suggestions to revision 1

| # | Suggestion | Decision | Reason or modification |
|---|---|---|---|
| R1 | Oriented carrier constraints unify shell, draft, taper, thicken and chamfer | **Adopted, scoped** (§4.1.3) | Lowering-time only, bounded by a proven enclosing box. Admissibility is syntactic, and unions are excluded. Thicken uses the face slab instead, because a face op is not a constraint edit. Chamfer uses the corner replacement, because a clipping plane works only on ∩-forms. |
| R2 | Drop H-∪ and use exposed-boundary erosion | **Adopted** (§4.4) | Added pruning of convex-edge and convex-vertex strata, and named the tangent-contact risk this introduces (A1). |
| R3 | One constructive boundary assembler | **Adopted as an extension of `AuthoredK`** | `AuthoredK` already is the explicit-incidence builder (shared edge interner, D7). Kept the embedding obligation. |
| R4 | Simplify edge naming to local identity | **Adopted, with a correction** | Realized curved edges are 32-segment chord runs, so selection needs run grouping first (E1). |
| R5 | Separate intent fidelity from realization grade; η does not propagate | **Adopted** (§4.0) | The face-level grade field from revision 1 is dropped. The revision 1 propagation claim is withdrawn. |
| R6 | Sweep as an SE(3) motion chain; defer biarc | **Adopted** (§4.2) | Found a prerequisite gap: `LatheEdge` has no arcs (K1). |
| R7 | Fillet and chamfer from a 2-D corner replacement, extruded or revolved | **Adopted** (§4.3) | Verified that prism profiles accept `Arc`. The new F-wedge leaf family is dropped. Rim fillets wait on K1. |
| R8 | The sphere corner is wrongly defined through axis intersection | **Formulation adopted; premise rejected** | The three axes always meet at the offset-plane point when the planes are independent; the suggestion's own derivation shows this. The offset-plane system is the clearer authoritative statement. |
| Q1–Q2 | Hermite biarc with certified position and frame error | **Recorded, deferred** (App. A) | Formulas checked: ω = C′×C″/‖C′‖², and the relative-rotation bound. Deferred behind C-a and the coverage of the chorded stand-in. |
| Q3 | Fillet validity as a local boundary-replacement transaction | **Partly adopted** | Adopted the containment test, the affine cap-ordering test, vertex stars and the opening special case. Transaction machinery is deferred; it lowers to CSG for now. The cited vertex-star "previous discussion" is not part of this repo's record. |
| Q4 | Shell = S ∩ N_t(∂S) | **Adopted** | Same as R2. |
| Q5 | 2-D offset by line/arc arrangement, admission only first | **Adopted** (§4.6) | Placed in the Rust lowering, not the door. |
| Q6 | Incidence index and certified top-k selection | **Adopted** | Plus chord-run grouping. |
| Q7 | Tri-state radius admission | **Adopted, with C2 applied** | `Unresolved` constructs, graded `FloatDecided`, rather than refusing. |
| Q8 | Loft-of-insets residual certification | **Recorded, deferred** (App. B) | Low priority, because the corpus authors its own hollow lofts. |
| Q9 | Generic parametric residual certifier | **Deferred until a consumer exists** | Parsimony: build it over the existing enclosures, and not before a booked use. |
| Q10 | Common construction transaction | **Framing only** | No machinery until direct boundary rewriting is booked. |
