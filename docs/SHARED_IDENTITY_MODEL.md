# A shared identity model for Boolean B-rep construction

Status: **proposal, 2026-11-22**. This is a generic design, independent of
any one codebase. `INCIDENCE_AUTHORITY_PLAN.md` maps it onto this kernel.

## 1. Principle

A Boolean of boundary representations needs a fixed set of geometric facts:
- which points are the same point;
- which curves are the same curve, and where they are split;
- which surfaces coincide;
- which entity lies on which;
- which side of what is inside.

The model rests on four rules:

1. **Every fact has exactly one owner.** The fact is decided once, by one
   authority, from one representation of the geometry. Every consumer
   queries the owner and never re-derives the fact.
2. **Every fact carries its evidence.** That evidence is how it was decided,
   with what tolerance, and its residuals. No consumer may treat a fact as
   more certain than its evidence.
3. **Facts are frozen before they are consumed.** A later discovery creates
   a new revision explicitly; nothing silently re-decides.
4. **Carriers and cells are distinct.** Carriers are geometry; cells are
   topology that references carriers. Identity is decided on cells and
   classes of cells. Carriers may be shared.

Most failures of Boolean kernels on degenerate input come from breaking
rule 1. The same incidence gets decided several times, with different
proxies for the geometry (a chord for a curve, a polygon for a face, a mesh
for a surface), and the answers disagree.

## 2. Carriers (geometry)

| Carrier | Definition | Notes |
|---|---|---|
| Surface carrier `S` | An exact map `S: D -> R^3` from a 2-D parameter domain (rational tensor patch, plane, quadric) | Evaluation, derivatives, projection `p -> (uv, distance)` |
| Curve carrier `C` | An exact map `C: [0,1] -> R^3` | For every surface the curve lies on, it also carries a **restriction map** `g_S: [0,1] -> D_S` with `S(g_S(t)) = C(t)` |
| Point | A position in `R^3` | Always derived from a reference; never free-standing |

The restriction maps are what make a curve shared:
- An edge between two faces is **one** curve carrier with **two**
  restriction maps, one into each face's domain.
- The **same-parameter property** must hold: for all `t`,
  `S1(g_1(t)) = S2(g_2(t)) = C(t)` within a recorded bound. OCCT calls this
  SameParameter.
- It is checked once, when the edge is built, and is an invariant after
  that.

## 3. Cells (topology)

| Cell | Content |
|---|---|
| Vertex | A point class (section 4) |
| Edge | A curve class plus a parameter interval `[t0, t1]` and its two end vertices |
| Face | A surface carrier plus a **trim**: oriented loops of edges, each expressed through that edge's restriction map into this face's domain |
| Shell / region | An oriented set of faces; membership is the region a closed shell bounds |

A cell refers to carriers by handle. Two cells may share a carrier, for
example coplanar faces on one plane, or two edges on one circle. Sharing a
carrier is itself an identity fact (section 4.3).

## 4. Identity classes, one per dimension

Each dimension has an equivalence relation, kept as **classes with
evidence**.

### 4.1 Point class (0-cells)

- **Members** are references, each one of:
  - an authored vertex;
  - a point on a curve: `(curve class, t)`;
  - the crossing of two curves: `(curve1, curve2, branch)`;
  - a point on a surface: `(surface, uv)`;
  - the meeting of three surfaces.
- **Canonical position.**
- **Realizations:** for every cell the point is incident to, the local
  parameter (`t` on a curve, `uv` on a face) and the residual against the
  canonical position.
- **Evidence:**
  - the rule that merged each member;
  - the class diameter (the largest distance between members), which must
    stay within the class's declared tolerance;
  - a grade.

### 4.2 Curve class (1-cells)

- **Members** are curve references, each one of:
  - an authored edge;
  - the intersection curve of a surface pair `(S_i, S_j, branch)`;
  - a recipe curve (a section, a sweep path).
- **One canonical curve carrier** and, for each member, a
  **reparameterization** `phi_k: t -> t_k`. The intersection of two lofts'
  coincident rims is then one class with two members, not two curves that
  have to be reconciled later.
- **Subdivision:** the ordered list of point classes that split the curve,
  each with its canonical parameter. Every face incident to any member of
  the class consumes **this** list. A boundary therefore cannot be split
  `(A,B),(B,C)` on one side and `(A,C)` on the other.
- **Contact type** for each surface the curve lies on (section 5).

### 4.3 Surface class (2-cells)

- **Members** are faces whose carriers coincide on a region: the same
  plane, the same cylinder, the same loft section surface.
- **One canonical carrier**, and for each member a domain map
  `psi_k: D -> D_k` (the identity map for shared carriers, affine for
  re-framed planes, a reparameterization for curved surfaces).
- **Overlap arrangement:** the members' trims are mapped into the canonical
  domain and arranged there once. The result is a set of 2-cells, each
  labelled with the members it belongs to and their relative orientation
  (same or opposite normal).
- This is the only object that may decide a coincident-face question.
  Coplanar faces are the special case where the carrier is a plane.

### 4.4 Region membership (3-cells)

- For every cell `c` and every operand solid `L`, `side(c, L)` is one of
  `in`, `out` or `on(orientation)`, with a grade.
- It is decided by one oracle that works on the exact carriers. It refuses
  to decide when the evidence is inside its bound, and never guesses from a
  proxy.
- The value of `on` comes from the surface classes of 4.3, never from rays.
- Crossing a 1-cell flips exactly the solids recorded on that cell's curve
  class (section 5). A curve shared by several solids flips the whole set.

## 5. Incidence and contact

Incidences are the relations between classes. They are stored once, in an
**incidence table** keyed by class handles:

| Relation | Payload |
|---|---|
| point-on-curve | `t`, residual |
| point-on-surface | `uv`, residual, whether it is inside the trim |
| curve-on-surface | restriction map `g_S`, the parameter intervals inside the trim, and which interval runs along which boundary edge |
| curve-along-edge | interval correspondence (the curve **is** that edge there) |
| surface-coincident-surface | the surface class of 4.3, with orientation |

**Contact type** is recorded on every curve-on-surface and surface-surface
incidence:
- *transversal*: crossing flips membership;
- *tangent*, of order k: touching does not flip it;
- *overlapping*: coincident, handled by the overlap arrangement.

A contact type must be a decision with evidence, never inferred from a
numeric march failing. A march that stops singular is a symptom; the
tangency decision has to be made explicitly.

**Sidedness and orientation** are part of the incidence: the face normal
relative to the solid, and whether two coincident faces have the same or
opposite orientation. A single convention decides which copy of a coincident
face survives a given operation (union, subtract, intersect), and it is
applied in one place.

## 6. Sources of facts and evidence

The same table is filled from three sources, in priority order:

1. **Recipe constraints:** facts true by construction.
   - Examples: these two sections are the same; these faces share a datum
     plane; this edge is the image of that edge under a mirror.
   - Grade: `Certified` by construction. They cost nothing to verify and
     are immune to tolerance.
2. **Exact predicates on carriers:**
   - orientation tests;
   - exact rational restrictions and their equality;
   - certified interval root isolation.
   - Grade: `Certified`, or `Unresolved` when the predicate cannot decide.
3. **Numeric discovery with bounds:**
   - marching, Newton, sampling.
   - Grade: `Snapped{eta, rule}` or `FloatDecided{bound}`.
   - These are always validated against the carriers before they are
     accepted.

A merge in the tolerance band is accepted only if it does not change
topology:
- it must not collapse an edge that separates distinct cells;
- it must not change the cyclic order around a vertex;
- it must not merge distinct intersection branches;
- it must not change incidence multiplicity.

Distance alone never decides identity. It only nominates candidates.

## 7. Lifecycle

1. **Discover** the references and constraints: recipe facts, carrier
   intersections, incidences.
2. **Resolve** the classes in dimension order: points, then curves (with
   their subdivisions), then surfaces (with their overlap arrangements),
   then membership.
3. **Validate** the invariants (section 8).
4. **Freeze** a revision. Every handle is stamped with it.
5. **Build:** per-face arrangements from the frozen subdivisions and
   overlaps, then classification from the frozen memberships, then assembly
   by pairing oriented edge uses through the curve classes.
6. A **later discovery** opens a new revision explicitly. Everything that
   depends on it is recomputed. A handle from an older revision is rejected.

There are no repair passes after freezing. A disagreement found while
building is a missing or wrong fact upstream, never something to snap away
locally.

## 8. Invariants (checked at runtime, cheap)

| Code | Invariant |
|---|---|
| E | Every class is an equivalence: reflexive, symmetric, transitive by construction |
| D | Class diameter is within the declared tolerance; residuals are within bounds |
| SP | Same-parameter: every curve class's restriction maps agree with its carrier |
| SUB | Every curve class has one subdivision, and every incident face consumes it unchanged |
| COPY | Every copy or use of a curve on any face carries the same points at the same parameters |
| OV | Every surface class's overlap arrangement is consumed unchanged by its members |
| MEM | The membership oracle is deterministic on a point, consistent across a transversal 1-cell (flips exactly the recorded set), and constant across tangent cells |
| ORI | Every assembled edge has two uses of opposite orientation |
| REV | Every handle in use belongs to the current revision |

**Opaque handles** enforce ownership through types: a point, curve or
surface class can only be created by the authority. A consumer that tried to
decide identity itself would not compile.

## 9. Interfaces (sketch)

```text
point_class(ref)                -> PointId
curve_class(ref)                -> CurveId
surface_class(face)             -> SurfaceId

curve.eval(t), curve.project(p) -> (t, dist)
curve.on(surface)               -> RestrictionMap g_S
curve.subdivision()             -> [(PointId, t)]

surface.project(p)              -> (uv, dist, in_trim)
surface.overlap()               -> [(Cell2, members, orientation)]

incidence(point, curve)         -> Option<(t, residual, grade)>
incidence(curve, surface)       -> Option<(intervals, along_edges, contact, grade)>
side(cell, solid)               -> In | Out | On(orientation) | Unresolved, grade
```

Every answer carries `(value, grade, evidence)`.

## 10. Relation to established practice

- **Same-parameter edges** with one 3-D curve and per-face p-curves:
  OCCT's SameParameter / SameRange, and tolerant edges in other kernels.
  This model makes the property an identity invariant rather than a repair
  step.
- **Fuzzy or tolerant Booleans and gluing** assume a coincidence tolerance
  globally. Here tolerance is per class, with evidence and topology checks,
  and recipe facts bypass it.
- **Simulation of simplicity** gives consistent tie-breaking, but not design
  intent. Deliberately coincident geometry is handled by the overlap
  arrangement of surface classes instead.

## 11. What is hard

- **Curved coincidence:** deciding that two curved surfaces are the same
  carrier on a region, and building the overlap arrangement in a curved
  domain. Recipe constraints make the common cases exact.
- **Tangent contact:** certifying tangency rather than inferring it.
- **Completeness:** proving that discovery found every incidence the
  arrangement needs. Exact predicates prove each decision correct, not that
  every needed decision was made. Known-answer grids of degenerate
  configurations are the practical check.
