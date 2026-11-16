# Exact identity and arrangement for the realization pipeline: theory

Status: **theory of record for the identity-table and robust-arrangement
work** (owner request, 2026-11-16). It extends
`docs/CSG_REALIZATION_BUILD_SPEC.md` §16 (graded realization) and the S9a
identity rule of `docs/CONSTRUCTIVE_GEOMETRY_KERNEL_SPEC_V2.md` (as amended
2026-11-15). It reuses the predicate discipline of
`docs/SOLVER_FAMILY_PLAN.md` §2 ("topology-changing predicates are never
naked f64 comparisons"). Session evidence behind each claim is in
`loop/STATE.md` (2026-11-15..16) and `loop/scripts/session/IDENTITY_TABLE.md`.

---

## 0. Why this document exists

The pipeline (R1 leaves -> R2 roots -> R3 trace, cover and arrangement ->
R4 classify -> R5 select -> R6 assemble) decides **topology** (which points,
curves and faces are the same, which cell lies on which side) in many
places, each with its own floating-point test and tolerance. The 2026-11-15/16
sessions showed:

1. Almost every refusal is one geometric object carried twice, with the two
   copies decided differently (two ids at one point, one id at two places,
   two curves for one curve, a merge the next stage does not see).
2. The tolerances conflict. The 0.1 mm corner snap is load-bearing for
   corner m003 (it collapses 13-87 um faceting near-misses) and wrong for
   corner m009 and suspension_rear m006 (it fuses distinct points 16-94 um
   apart). No single distance separates the two populations (STATE,
   "the 0.1 mm corner snap is the core tolerance knot").
3. When one decision is made exactly, its disagreement with the remaining
   tolerance decisions surfaces elsewhere. The exact planar path is correct,
   but it exposes the corner snap's moved points.

The fix is architectural: **decide topology exactly, once, from the input,
and let every stage read that decision.** This document states what "exactly"
means here, how to achieve it for the geometry the pipeline actually
carries, and which claims carry which grade.

---

## 1. The correctness statement

### 1.1 Input

A realization takes a Boolean function f over leaves L_1..L_n (spec §3).
Each leaf is a closed, oriented, manifold boundary B_i whose faces carry:

- **planar facets**: polygons whose vertices are f64 points, coplanar to
  rounding (R1 builds prisms, revolves and caps as planar polygons; the
  `planar_polygon_net` carrier); or
- **parametric patches**: bilinear and rational nets (loft and spline
  faces), each a polynomial or rational map of degree <= 3 per parameter.

Leaf vertices are f64 numbers after placement. **The input is the leaves
as built, not the recipe.** The recipe is a pre-screen (§5), never a source
of truth for topology.

### 1.2 What "correct" means

**Definition 1 (exact result).** Let the solid of leaf i be the closed
region S_i it bounds. The exact result is R = f(S_1, ..., S_n) with
regularization (closure of interior), and its boundary dR is a cell complex:
0-cells (vertices), 1-cells (edges) and 2-cells (faces), each 2-cell a
connected piece of exactly one input face's carrier, oriented outward.

**Definition 2 (combinatorially exact output).** The pipeline's output is
combinatorially exact when its cell complex is isomorphic to dR's, and each
output cell is labelled with the input carrier it lies on (face of leaf i,
or intersection of carriers). Coordinates may then be rounded for display
(§7). Only the combinatorics is claimed.

**Definition 3 (grades; spec §16).** Every topological decision carries one
grade:

- `Certified`: decided by an exact or certified predicate on the input.
- `Snapped{eta}`: decided exactly for an input perturbed by at most eta at
  named entities. The perturbation is **recorded and applied consistently
  everywhere** (§4.4).
- `FloatDecided`: decided in floating point with no error bound.

**Theorem target.** If every decision is `Certified`, the output is
combinatorially exact (Definition 2). If decisions are `Certified` or
`Snapped`, the output is combinatorially exact for an input within the
recorded perturbation set. `FloatDecided` decisions carry no claim, and
counts never report them as either.

Two refinements matter:

- **Thin features are part of dR.** A 13 um sliver between a faceted wheel
  and a pocket is a real 2-cell of the exact result. Removing it is a
  separate, explicit operation (§7.2), never an implicit merge.
- **Exactness is relative to the faceted input.** That the faceted input
  differs from a smooth design intent by facet sag is R1's concern, not the
  Boolean's.

---

## 2. Exact predicates on planar input

### 2.1 The predicate base

Every topological decision over planar facets reduces to the sign of a
polynomial in input coordinates:

| Predicate | Meaning | Degree |
|---|---|---|
| `orient2d(a,b,c)` | side of c w.r.t. line ab (in a chart) | 2 |
| `orient3d(a,b,c,d)` | side of d w.r.t. plane abc | 3 |
| point comparisons | x/y/z order of two points | 1 |

`truck_base::pred::orient2d` already implements the discipline: a float
filter with an error bound, escalating to Shewchuk expansion arithmetic
(`truck_certified::formal::exact::Expansion`) when the filter cannot decide.
`orient3d` follows the same pattern (Shewchuk 1997). These are `Certified`
whenever they return `Proven`.

### 2.2 Implicit points

Intersection points of planar facets are generally **not representable** in
f64. `truck_geometry::arrange` v1 refuses exactly this ("the algebraic
intersection-vertex case is a documented refusal"). The standard remedy
(Attene 2020, *Indirect predicates for geometric constructions*; Cherchi,
Livesu, Scateni, Attene 2020, *Fast and robust mesh arrangements using
floating-point arithmetic*) is to keep such points **implicit**:

- **LPI(e, P)**: the intersection of the line through edge e = (p, q) with
  the plane through facet P = (a, b, c). Its homogeneous coordinates are
  polynomials of degree 4 (numerators) and 3 (denominator) in the inputs.
- **TPI(P, Q, R)**: the intersection of three planes (a triple point).
  With each plane through three input points (normal of degree 2, offset of
  degree 3), Cramer's rule gives numerators of degree 7 and a denominator of
  degree 6.

An implicit point is a symbolic record (its defining entities) plus a
cached f64 approximation with an error bound. A predicate whose argument is
an implicit point substitutes the homogeneous form and multiplies through by
the denominator, whose sign is known. The result is still a polynomial in
input coordinates, so its sign is computed exactly by the same
filter-then-expansion scheme. Degrees grow, but the published filters keep
the exact path rare.

**Proposition 1.** For planar facets, every point the pipeline creates is
an input vertex, an LPI or a TPI, and every topological predicate the
pipeline needs (point on which side of a segment or plane; point order along
a line; segment-segment crossing; point equality) is a sign of a polynomial
in input coordinates. Hence it is decidable exactly by expansion arithmetic.

*Proof sketch.* Seeds are edge-facet intersections (LPI). Curve ends on a
third face are TPI. Within a face's plane, segments join such points and
their crossings are TPI (the two partner planes and the face plane).
Equality of two implicit points is the vanishing of the 2x2 minors of their
homogeneous coordinates: polynomial identities. Orientation in a chart is
`orient2d` on projected homogeneous coordinates (a projection drops one
coordinate, chosen from the face normal's dominant axis; signs are preserved
after the denominator sign correction). []

### 2.3 Identity is equality, decided exactly

**Corollary 1.** For planar input, "are these two points the same?" has an
exact answer with no tolerance: equality of implicit points. Seed identity,
triple points, curve ends and arrangement crossings all reduce to it.
Today's union rules (corner snap at 0.1 mm, rounding at 1e-6, same-edge
merges) become a single exact equality test (`Certified`). Where the
geometry is genuinely coincident by construction (coaxial walls, coplanar
caps), equality holds exactly: the census found such coincidences exact or
within 1 ulp, and the ulp case is an input-rounding issue addressed in §4.3.

This is the formal content of "no identity by proximity" (S9a original).
The 2026-11-15 amendment (1e-6 rounding is one point) becomes a `Snapped`
input repair (§4.3), not an identity rule.

---

## 3. The arrangement within a face

### 3.1 Requirements

For each face F, the cover stage builds the arrangement A(F) of the curves
lying on F (its boundary plus every intersection curve with other leaves).
A(F) is correct when:

- (A1) every crossing of two curves on F is a vertex of A(F), and no other
  point is;
- (A2) collinear or overlapping pieces are merged, one edge per maximal
  overlap, carrying the **set** of partner carriers (the partner set);
- (A3) every vertex has one identity, the one the identity table gives
  (§4), on every face that sees it;
- (A4) the face cycles of A(F) are the connected components of F minus the
  curves, each with its boundary cycle.

### 3.2 Today's arrangement against the requirements

`face_arrangement.rs` (`build_dcel_with`) uses f64 segment intersection with
exact-zero parallel tests. It:

- ignores collinear overlaps (`Hit::Overlap => {}`), violating A2 and
  producing slits;
- computes each crossing once per segment pair, without re-checking the
  split pieces;
- merges vertices within 1e-12 in uv (`close_points`).

For nearly parallel twin curves, the drivetrain and corner cases, this
produces spurious crossings and local ids (A1, A3).

### 3.3 The exact construction

On planar faces, curves are straight segments between implicit points
(§2.2), so A(F) is a planar segment arrangement:

1. Candidate pairs via boxes (as today).
2. The crossing test for two segments uses four `orient2d` signs on implicit
   endpoints (exact). Collinear overlap is detected exactly (all four signs
   zero) and resolved by merging along the overlap, with the union of the
   partner sets (A2).
3. A proper crossing is a TPI of (F's plane, partner A's plane, partner B's
   plane). Its identity comes from the table (§4): if the TPI equals an
   existing point exactly, it is that point (A3).
4. Point order along a segment uses exact comparisons of implicit points.
5. Cycles and holes as today (the face-tracing rule of
   `truck_geometry::arrange`, which already uses `orient2d`).

**Proposition 2.** With exact predicates, steps 1-5 yield an arrangement
satisfying A1-A4 for planar faces. *Standard;* see Cherchi et al. 2020 for
the triangle case. The polygon case follows by triangulating F or by the
same sweep over F's segments.

### 3.4 Curved faces

On parametric patches, intersection curves are algebraic of higher degree
and are traced numerically. Exactness is not available in general. The
theory here is the certified-enclosure one already in the repo
(`docs/TOPO_LOCAL_THEORY.md` T1-T4, Krawczyk; `truck-evidence` enclosures):

- each traced curve carries a **tube**: a certified radius r containing the
  true curve (eta = r);
- two curves' tubes that are disjoint are `Certified` non-crossing;
- tubes that intersect at an isolated certified crossing (Krawczyk
  uniqueness) give a `Certified` vertex;
- otherwise the decision is **unresolved**. It is either refined
  (subdivision) or made `Snapped{eta}` by an explicit, recorded identity
  decision in the table (§4.4), applied consistently. It is never decided
  locally by a stage.

The tube radius must be smaller than the local feature size (the distance to
the nearest non-incident curve) for the arrangement to be correct. This is
the formal version of "every decision's error must be smaller than the
feature it decides about". Where it is not, the slice is unresolved, not
guessed.

---

## 4. The identity table

### 4.1 Definition

The identity table T is a partition of the set of **entity references**:

- points: input vertices (leaf, v); LPI (edge, facet); TPI (facet, facet,
  facet); curve-sample points (curved case only);
- curves: intersection carriers (facet pair), with collinear unions;
- faces: carriers, with coplanar or coaxial unions.

Each class has one identity, one representative geometry, a grade and a
reason.

### 4.2 Construction rules

1. **Exact equality** (planar): classes are equivalence classes of exact
   equality (Corollary 1). Grade `Certified`, reason `Exact`.
2. **Certified incidence** (curved): equal by a certified uniqueness proof
   (both in the same Krawczyk-unique box). `Certified`.
3. **Recipe pre-screen**: the recipe (or R1 provenance) proposes candidate
   coincidences (shared axis, datum, profile point). It only nominates
   candidates or accelerates rule 1. **It never forces a merge the geometry
   does not support** (owner, 2026-11-16: "anything can happen accidentally;
   it is a good pre-screen").
4. **Recorded snap** (§4.4): an explicit decision to treat entities within
   eta as one. `Snapped{eta}`, applied by perturbing the input consistently.
   Used only where exactness is unavailable (§3.4) or for input repair
   (§4.3).

### 4.3 Input repair (the ulp problem)

Placement in f64 can leave intended-coincident vertices one ulp apart.
Exact equality then correctly says "different", and a 1e-16 sliver results.
The repair is a **pre-pass on the input**, not an identity rule: vertices of
different leaves within delta_rep (1e-9 relative) are moved to a common
representative. The moved input is the input from then on, and the move is
recorded as `Snapped{eta}`. Everything downstream is exact on the repaired
input. This keeps the exact-equality rule pure and makes the snap visible
and auditable.

### 4.4 Why snaps must be global and consistent

**Proposition 3 (non-transitivity).** A local proximity rule "merge if
d(a,b) <= tau" is not transitive: d(a,b), d(b,c) <= tau does not give
d(a,c) <= tau. Two stages applying it to different pairs can produce
incompatible identities: a in one class at stage 1, separated from c at
stage 2, while b links both.

**Proposition 4 (consistency).** If snapping is performed once, on the
input, by a union-find over a recorded relation, and the snapped input is
then processed exactly, the output is combinatorially exact for the snapped
input (Theorem target, case `Snapped`). Its distance from the true input is
bounded by the maximum class radius.

These two facts explain the session evidence. The corner snap merged ids
but left positions per face (one id, two places); the merge was decided in
R2 while later stages decided their own. Moving the snap into the table and
applying it to positions everywhere is the consistent form.

### 4.5 What the table removes

The union rules in `seed_identities` and the welds and snaps of the cover
passes (`IDENTITY_TABLE.md` steps 2, 3, 6, 7) become table lookups. R6's
position weld (`shared_at`) becomes unnecessary. R4's sampled coincidence
(`coincident_leaves`) becomes a lookup in the face classes.

---

## 5. Coincident faces and classification

### 5.1 Coincident cells (exact)

Two planar facets of different leaves are coplanar iff `orient3d` of
each's vertices against the other's plane is zero (exact). Their overlap is a
2-cell of both. With a, b the owning leaves and n_a, n_b the outward
normals:

- **same-facing** (n_a = n_b): on the side the normals point to, the point
  is outside both a and b; on the other side, inside both;
- **back-to-back** (n_a = -n_b): on one side inside a and outside b, on the
  other the reverse.

**Proposition 5.** The two side signatures of a coincident cell are
determined exactly as above; the bits of other leaves are constant across
the cell. Selection keeps the cell iff f differs between its two sides, and
then exactly one copy (the cell is one cell; which leaf's copy carries it is
a labelling choice, not a geometric one).

This is the rule already implemented at R4's end (`nclassify`, coincident
sides from normals). 4ed61b02 made propagation defer to it. The theory says
it is exact when the coincidence itself is decided exactly (§5.1 orient3d
test plus the arrangement's overlap merge), so no tie-break is needed. A
simulation-of-simplicity tie-break (Edelsbrunner and Mucke 1990) is only for
`Unresolved` coincidences on curved faces.

### 5.2 Classification of ordinary cells

Every other cell's side bits follow from:

- **propagation** (T3): crossing a curve with partner set P flips exactly
  the bits of P. That is exact given exact partner sets (A2);
- **seeds**: one exact point-in-solid decision per connected component of
  cells. For planar leaves, point-in-polyhedron is exact with `orient3d` on
  a ray-free formulation (winding number via the solid angle signs, or a
  generic-direction ray whose degeneracies are resolved symbolically).

The sample point must be strictly inside its cell. On planar cells, take an
interior point of a triangle of the cell's triangulation (rational, exact).
This is what makes **thin cells safe**: no sample is ever taken "near the
centroid" of a sliver.

---

## 6. Proof obligations (to be discharged per landing)

| ID | Obligation | Discharge |
|---|---|---|
| PO-1 | `orient2d` and `orient3d` on f64 and implicit points return the true sign or `Unresolved` | filter error bounds (Shewchuk); expansion exactness (`exact.rs`); unit tests with adversarial near-degenerate inputs |
| PO-2 | LPI/TPI homogeneous forms are correct, with the denominator sign tracked | symbolic derivation in the module doc; tests against exact rationals |
| PO-3 | Point equality on implicit points is exact | minors vanish iff equal (projective); tests on coincident-by-construction fixtures (coaxial walls) |
| PO-4 | The arrangement on planar faces satisfies A1-A4 | per-face checker: Euler characteristic, every crossing a vertex (exact recheck), no unsplit overlap |
| PO-5 | The identity table is a partition, used by every stage (no stage mints identity) | audit: LOOK_IDENTITY_TABLE_AUDIT shows two_places = 0 and no local ids |
| PO-6 | Input repair records every moved vertex with eta | census of repairs; eta <= delta_rep |
| PO-7 | Coincident cells are decided by exact coplanarity and exact overlap | coincidence census against arrangement overlaps |
| PO-8 | Seeds' sample points are strictly interior | rational interior point plus exact point-in-cell check |
| PO-9 | Curved-face decisions are either certified (tube or Krawczyk) or recorded `Snapped`/`FloatDecided` | grade census per member; no unrecorded decision |

**Falsifiers** (each must be able to fail, per the "prove fixtures fail
without the fix" rule):

- an arrangement with two segments 1e-15 from collinear;
- two LPIs equal by construction but computed from different edges;
- a TPI on a face border;
- a coplanar same-facing and a back-to-back overlap;
- a 1e-6 sliver between two faceted solids;
- corner_fl m003 and m009 together (one needs the near-miss kept as a
  sliver, the other separated).

---

## 7. Output and slivers

### 7.1 Coordinates

Implicit points are rounded to f64 only at output. Rounding can create
crossings between output segments that the exact arrangement did not have.
If the consumer needs an f64 polygon set with the same topology, apply
**snap rounding** (Hobby 1999; Guibas and Marimont 1998; iterated snap
rounding, Halperin and Packer 2002): it preserves the arrangement's
combinatorics up to collapsing features smaller than the snap grid, with
guaranteed bounds. For rendering (`look`'s purpose), plain rounding is
acceptable when the result is graded and the triangles stay valid. Snap
rounding is booked for when a downstream consumer needs a valid B-rep in
f64.

### 7.2 Sliver cleanup

A separate, explicit post-boolean operation: remove 2-cells narrower than
w_min (a stated, scale-aware tolerance) by collapsing them onto a neighbour.
It is valid only if the result stays a closed oriented manifold without new
self-intersections (checked exactly), and it is recorded per cell. This is
where today's implicit 0.1 mm merges belong when a consumer wants them.

---

## 8. Mapping to the code and order of work

| Theory | Code today | Change |
|---|---|---|
| exact predicates (§2.1) | `truck_base::pred::orient2d`, `truck_certified::formal::exact` | add `orient3d`; implicit-point forms (LPI, TPI) in an evidence-layer crate (keep `truck_base::evidence` frozen) |
| identity by equality (§2.3, §4) | `seed_identities` union rules; cover passes | identity table (slices in `IDENTITY_TABLE.md`); planar seeds as LPI |
| planar curves (§3.3) | marcher for every pair; held planar path | exact planar path (straight segments between implicit points) |
| arrangement (§3) | `face_arrangement::build_dcel_with` (f64) | exact segment arrangement for planar faces; overlap merge with partner sets; crossings registered as TPI |
| coincident cells (§5.1) | `nclassify` end rule plus 4ed61b02 | coincidence from exact coplanarity |
| curved faces (§3.4) | marcher, float | tubes (`truck-evidence`) where available; else recorded `Snapped`/`FloatDecided` |
| input repair (§4.3) | rounding union at 1e-6 in R2/R3 | a pre-pass on the leaves |
| sliver cleanup (§7.2) | implicit (0.1 mm corner snap) | explicit post-pass, optional |

**Order:**
1. `orient3d` plus LPI/TPI and equality (PO-1..3).
2. The identity table on planar seeds (PO-5).
3. The exact planar path, with segments between implicit points.
4. The exact planar arrangement (PO-4).
5. Coincident cells from exact coplanarity (PO-7) and interior samples (PO-8).
6. Curved-face grading (PO-9).
7. Sliver cleanup if needed.

Each step lands behind a switch with the full bar (all members, the 69-row
guard, IE audit). A step that regresses a member is fixed, never accepted by
loosening a gate (house rule).

---

## 9. Scope and honest limits

- Exactness covers **planar facets**, which are most F1 geometry (prisms,
  revolves, caps, faceted cylinders and cones). Loft and spline faces
  (bilinear/rational nets) get certified tubes where the enclosure
  machinery reaches, and graded decisions otherwise.
- The input itself is f64. "Exact" means exact on the f64 input. The
  repair pre-pass (§4.3) is the only place geometry moves before the output,
  and it is recorded.
- Implicit-point predicates have higher-degree polynomials. With float
  filters the exact path is rare (the published arrangement work reports
  floating-point speeds), but the cost must be measured on the monocoque
  rows before any claim.
- Snap rounding and sliver cleanup change the output's geometry within
  stated bounds. They are not part of the exact Boolean, and every change
  they make is reported as such.

## References

- J. R. Shewchuk, *Adaptive Precision Floating-Point Arithmetic and Fast
  Robust Geometric Predicates*, DCG 18 (1997).
- M. Attene, *Indirect predicates for geometric constructions*, CAD 126
  (2020).
- G. Cherchi, M. Livesu, R. Scateni, M. Attene, *Fast and robust mesh
  arrangements using floating-point arithmetic*, ACM TOG 39(6) (2020).
- H. Edelsbrunner, E. P. Mucke, *Simulation of simplicity*, ACM TOG 9(1)
  (1990).
- J. D. Hobby, *Practical segment intersection with finite precision
  output*, CGTA 13 (1999).
- L. J. Guibas, D. H. Marimont, *Rounding arrangements dynamically*, IJCGA
  8 (1998).
- D. Halperin, E. Packer, *Iterated snap rounding*, CGTA 23 (2002).
- W. Bieri, W. Nef, *Elementary set operations with d-dimensional
  polyhedra* (1988); the CGAL Nef_3 implementation (Granados et al., 2003).
