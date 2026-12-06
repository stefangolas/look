# Correctness sweep proposal: shared authorities for the boolean kernel

Status: proposal, revision 3, 2026-12-06. Revision 2 adopted an external
review; revision 3 adds the evidence of the LM2500 turbine fixes (section
3.6) and an eighth authority, incidence and subdivision (A8). The changes
are listed in section 10. This document is written for an
agent or engineer who has not worked in this codebase before. Line numbers
refer to commit `687fa6b4` on branch `session/cover-domain` and may drift.
Find code by the quoted names, not by line number alone.

Companion document: `docs/KERNEL_CORRECTNESS_AUDIT_2026-12.md`, the itemised
audit with every finding and its status.

---

## 1. Summary

`look` contains a constructive-geometry kernel. It turns a tree of solid
operations (box, cylinder, union, subtract, fillet, ...) into an exact
boundary-representation solid. Three bugs found on one real model, and a
follow-up review of the whole pipeline, show a recurring defect. **Geometric
meaning is not preserved as information moves between stages.**

Several stages each answer the same question with a private, partial rule.
When the question becomes more general, only some of the copies are updated.
A question becomes more general when, for example:
- a curve lies on several solids at once;
- faces have holes or are non-convex;
- one shape is placed at several positions.

The stale copies fail silently: they truncate, drop, or take the first
candidate. The damage surfaces at the final assembly stage, mislabelled as a
proven defect and far from its cause.

None of the confirmed defects is a limit of the underlying geometric
algorithms (surface intersection, root finding, certification). Every one
is a failure to carry an answer that was already computed correctly through
a later transformation. That makes the problem tractable.

This proposal:

1. **Gives each such question one owner (an authority).** There are eight:
   crossing transitions, leaf identity, enumeration completeness, face region
   and orientation, entity identity, error and tolerance semantics, refusal
   subjects, and incidence and subdivision. Each has a written mathematical
   contract.
2. **Makes authority outputs typed objects passed between stages.** A later
   stage consumes them and never re-derives them. Each stage output carries
   its value, its evidence and its unresolved obligations. Construction is
   never blocked on those obligations; they are carried, not gated.
3. **Gives special-case rules complete or partial outcomes.** A rule that
   answers part of a question hands the generic path only the unresolved
   remainder.
4. **Adds equivalence testing.** Algebraically equivalent CSG trees must
   denote the same solid. The comparison oracle is independent of the
   kernel's own B-rep pipeline.
5. **Checks every remaining audit finding** against the code and fixes it in
   the authority that owns its question.

Ten defects are confirmed (one already fixed). About 35 more are reported and
plausible but unchecked. One was refuted by measurement.

---

## 2. Terms

**Solid, B-rep.** A boundary representation describes a solid by its
boundary: faces (pieces of surfaces), edges (pieces of curves where faces
meet) and vertices. A valid closed solid has every edge shared by exactly two
faces (it is "manifold").

**Regularized Boolean.** Union, intersection and difference followed by
taking the closure of the interior, so the result has no dangling faces or
edges. The kernel's Booleans are regularized. Under these semantics,
`A - A` is the empty set and `A - (A & B)` equals `A - B`.

**CSG tree.** Constructive solid geometry: a tree whose leaves are primitive
solids and whose internal nodes are Boolean operations or features such as
fillets. Models arrive as JSON trees from a Python adapter
(`corpus/ttc/door.py`) that mimics the build123d CAD API. build123d normally
runs on the OpenCASCADE (OCC) kernel.

**Leaf.** One primitive solid in the tree, after placement (translation,
rotation, mirror, scale). Leaves are numbered in tree order, so later
operations have higher indices.

**Characteristic function.** χ_A(x) is 1 if point x is in solid A and 0
otherwise.

**Boolean function.** The tree reduces to a function f of its leaves.
For example `A - B` is `A AND NOT B`. The result is the regularization of
{x : f(χ_A1(x), ..., χ_An(x)) = 1}.

**Polarity.** Whether a leaf occurs negated in f. In `A - B`, B is negated.

**Interning.** Making two leaves that denote the same solid into one Boolean
variable.

**Pipeline stages.** Each stage reports failure as a typed refusal (below):
- **R0, normalize:** simplify the tree (fold mirrors, flatten, intern).
- **R1, leaves:** build each leaf's B-rep.
- **R2, trace:** find where leaf surfaces intersect, as polylines called
  **arcs**. Detect **contact**: touching without crossing (tangency) and
  overlap (coplanar faces).
- **R3, split / cover:** cut every face along the arcs crossing it, giving
  **fragments** (cells). Each fragment is a piece of one leaf's face. This
  stage reconciles duplicate and coincident arcs and builds a 2-D arrangement
  per face in parameter (uv) space. The arrangement is a DCEL, a doubly
  connected edge list.
- **R4, classify:** give each fragment a **signature** σ ∈ F₂ⁿ, one bit per
  leaf: inside or outside that leaf. Then evaluate f to decide which
  fragments bound the result.
- **R6, assemble:** stitch the kept fragments into closed, oriented shells.
- **R8, tessellate:** triangulate for rendering and measurement.

**1-cell.** An edge of a fragment, identified by its two end-vertex ids.
- An **authored** 1-cell lies on an original face boundary.
- A **trace** 1-cell lies on an intersection arc.

**Crossing set, δ(e).** For a 1-cell e between two fragments of one leaf's
face, the set of other leaves whose side changes across e. Written as a
vector in F₂ⁿ. Today's code stores the first such leaf as
`partner: Option<usize>` and any others in a side channel called `also`.

**Propagation.** R4 labels one **seed** fragment per connected component by a
direct point-membership test. It then spreads labels by
σ(F_b) = σ(F_a) ⊕ δ(e) across each shared 1-cell e. A **vote** pass labels
fragments that propagation did not reach, from their labelled neighbours.

**Identity.** Deciding that two computed points, curves or leaves are the
same entity. The project's rule is **identity by construction**: decide from
why the entities exist (same source edge, same recipe), not from distance.
Distance is used only with a recorded grade.

**Grade.** How certain a decision is:
- `Certified`: proven, for example with interval arithmetic;
- `Snapped { eta <= tau_in }`: within a stated tolerance;
- `FloatDecided`: decided in floating point, unproven.

Construction proceeds on the best grade available. Reporting a decision as
more certain than its grade is a defect.

**Refusal and backing.** A typed failure, `Cause::Local { backing, kind, ... }`.
`backing` is one of:
- `NotBuilt`: no construction exists for this valid case;
- `Inconclusive`: the kernel could not decide;
- `Disproven`: a defect was proved.

**Residual.** A recorded, unresolved part of a problem. An example is a region
of a surface pair's parameter domain not yet searched for intersections.

**tau_in.** The kernel's input rounding band: 0.1 mm, absolute.

**Decision log.** Setting `LOOK_DIAG=<path>` writes one JSON record per
identity, incidence and refusal decision. `scripts/diag.py` queries it.

**Witness events.** Named counters (for example `r4.partner_set_cells`)
printed in the `G-WIT` stderr line. Many silent drops are visible only as a
witness count.

**Known-answer set.** About 200 small cases with analytically known volumes,
binned as exact, close, faceted, refused or wrong. The harness is `known.py`.
These bins are harness classifications, not certifications.

**Rows / corpus.** Real models used as regression inputs:
- internal sets (F1 car, hypercar), which grew up with the kernel;
- text-to-cad (`stefangolas/text-to-cad`), external models written for OCC.

---

## 3. Motivation: what happened

One external model, the w16 engine block (`models/w16/src/block.py` in
text-to-cad), refused three times in succession. Each fix exposed the next.
All three bugs had been present for weeks, and the internal corpus caught
none of them.

### 3.1 Tangent ruling on a non-convex cap (fixed, 5ec043ec)

A cylinder's seam line lay tangent along a planar prism cap. A special rule
should have clipped the contact line (a **ruling**) to the cap's boundary
(its **trim**) and recorded a non-crossing contact. The clip handled only
convex trims. On this cap, which had reflex corners, it returned `None`. The
caller then traced the tangent as an ordinary crossing, once from each
adjacent face. The result was two copies of one edge (124 bad edges at R6,
about 1.6e-6 apart). The fix clips to non-convex and holed trims
(`clip_segment_to_trim`).

### 3.2 Mixed-polarity duplicate leaves (fixed, f68d93bb)

`body - machined_skin(body)`, with `skin = body & slab`, contains `body`
both positive and negated. Interning had deliberately kept mixed-polarity
duplicates apart, to match OCC's order-sensitive results. R3 then had to
classify two identical, exactly coincident solids, and refused. The fix
interns by identity regardless of polarity, so `A - (A & B)` evaluates as
`A AND NOT B`. As a related change, an empty result now refuses `NotBuilt`
instead of `Disproven`: the empty set is valid but has no representation.

### 3.3 Crossing sets truncated at 128 leaves (fixed, 687fa6b4)

The front skin slab is leaf about 266 of 267. It lies exactly on the block's
front face, and the main bore pierces that face. The circle where they meet
therefore crosses two leaves. Crossing sets were `u128` bitmasks written with
`if p < 128 { 1u128 << p } else { 0 }`, so the slab's bit was dropped. Every
bore fragment past that circle got the wrong bit, giving 3,952 bad edges
along the bore.

A delta-debugging bisect over the cutters showed that refusal tracked leaf
count, not geometry: more than 128 leaves refused, fewer passed. The fix is a
growable `LeafSet` (`nary.rs`).

### 3.4 Why only this model

Each bug needs an input feature the internal corpus lacks:
- more than 128 leaves in one boolean;
- a shape reused with both polarities;
- exact coplanar finishing cuts late in the tree;
- exact tangencies from spec-table dimensions.

The internal corpus was developed together with the kernel, and refactors
were verified as "0 diffs across N rows". That preserves latent limits along
with behaviour. The 128 cap arrived with crossing sets in f413bfe3 and was
carried through a performance rewrite (8058c84e) reported as 828/828
identical.

### 3.5 The follow-up audit

Six read-only reviews covered the CSG front end, R2, R3 arc reconciliation,
R3 arrangement, vertex/edge identity, and R4/R6. Findings were re-read in the
code or reproduced before being counted as confirmed.

| # | Location | Defect | Mathematical failure | How confirmed |
|---|---|---|---|---|
| C1 | `truck123d/src/realize/leaf/mod.rs:2192` | Every placed copy of one fillet/shell result gets digest `revision + 1`; interning merges copies at different positions | Invalid equivalence relation | Run: two disjoint filleted boxes union to one copy's volume (991.416) |
| C2 | `incidence.rs:2113` `CurveGrid::new` | Edges spanning more than 4096 grid cells are indexed nowhere | Incomplete candidate enumeration | Read |
| C3 | `incidence.rs:3540` edge-list merge | Same-id and exact tests compare only against the first nearby point; one id can be listed twice | Failed canonicalization | Read |
| C4 | `nclassify.rs:731`, `:869` R4 votes | Votes apply only `partner`, not `also` | Incorrect state transition | Read |
| C5 | `membership.rs:119` `Region::build` | Holes are treated as solid face | Incorrect domain representation | Read |
| C6 | `float_cover/arc_postpass.rs:1600` `drop_duplicate_arcs` | A dropped arc's `also` entries are lost | Information loss under a quotient (merge) | Read |
| C7 | `face_arrangement.rs:3397` | A DCEL edge keeps the first arc landing on it | Information loss under a quotient | Read |
| C8 | `float_cover/trace_reconcile.rs:2595` and 4 copies | "Inward" side oriented toward the vertex centroid; wrong on non-convex faces | Invalid orientation predicate | Read |
| C9 | `float_trace.rs` `common_root` (about 1915-1990) | A cubic section's double root is accepted as tangency without checking for another root in [0,1]; the pair is skipped and a crossing is lost | Incomplete solution enumeration | Read |
| C10 | crossing-set masks | 128-leaf truncation | Representation not closed over admissible inputs | Fixed in 687fa6b4 |

Refuted: "filleting all 12 box edges builds a faceted solid". It measures
exactly (99821.074 for a 100x100x10 box, r = 1), because R0 rewrites that
case exactly.

### 3.6 The LM2500 turbine (2026-12-05 to 12-06)

Building an LM2500 gas turbine model on the kernel produced a second,
larger batch of failures. Turbine CAD is full of exact coincidences:
flanges seated on stepped walls, blades cut from one cylinder, many slots
starting from one point, parts placed 2 m from the origin. Each fix below
landed with a fixture that fails without it.

| Commit | Defect | Degeneracy | Revision 2 would have caught it? |
|---|---|---|---|
| cc5927a9 | Coplanar imprint clip assumed a convex host | Coplanar overlap, non-convex region | Yes: A4 reader |
| 3a61018f | Planar own-edge rule dropped a curve that only partly lay on the edge | Curve partly on an edge | Yes: A4 reader |
| 85c45ffe | Edge root scan missed two close roots where an edge grazes a surface | Near-tangent roots | Yes: A3 (C9's class) |
| 99acc4b6 | Cylinder flux origin term divided rounding noise by a near-zero step; 3 % low 2 m from the origin | Conditioning at large coordinates | Likely: 6.2 rigid motion, if translations are large |
| 99acc4b6 | Retrace test keyed anchors by raw `SeedId`; a curve reached from two members of one seed class was kept five times | One point, many names | Maybe: A5, but the anchors were not on its reader list |
| dcabec13 | Carrier coincidence decided from a sample on a chord, 0.25 mm off the cylinder | Coincident faces on narrow sectors | Maybe: no authority owned carrier coincidence |
| 99acc4b6 | `intersect_segments` intersected two near-collinear segments as lines and invented a vertex | Near-collinear segments | Maybe: an exact-zero test, which A6 would not flag |
| ce7a6407, 805ca7ea | Curve closure and border grazing decided by distance | Tangency at a boundary | Unlikely |
| 99acc4b6 | Points of a curve running along an edge split one face of the edge, not the other | Curve partly on an edge (T-junction) | **No**: no authority owned subdivision |
| 1a5536f1 | The same T-junction, caught at R6 | T-junction | **No** |
| open | Four or more surfaces through one point: the triple-point weld groups exactly three, so the point unfolds into several crossings 1e-12 apart | Point concurrency | **No** |

Three lessons:
- **One question had no owner.** The cluster revision 2 misses (border
  runs, T-junctions, the four-surface point) is one question: which
  accepted points lie on each shared curve or edge, in what order. Section
  5.2 adds A8 for it.
- **A test finds a bug only if some input reaches it.** The rows held no
  step-on-step flanges or concurrent caps. Section 6.2 adds a degeneracy
  grid that generates them.
- **Large coordinates are a degeneracy of their own.** Three of the failures
  appeared only away from the origin. Rigid-motion tests must translate far.

---

## 4. Diagnosis

Every confirmed defect is one or more of these patterns.

1. **A representation that does not close over its inputs.** A fixed-width
   mask, a single slot where a set is needed, or a size cap. Overflow becomes
   0, `None` or "first wins". (C1, C2, C3, C6, C7, C10)
2. **A special rule whose fallback is wrong.** A specialised rule declines,
   or answers only part of the question, and the generic path takes over
   where it is known to be wrong. (3.1, C5, C8, C9)
3. **One rule, several copies.** The rule is extended in one copy only. (C4)
4. **"Cannot decide" read as yes or no.** `Option`, `bool` and default
   returns. (Unverified items.)
5. **Tolerances whose meaning is lost.** Absolute and scale-relative bands are
   mixed, leaving dead zones. Different kinds of error (arithmetic, input,
   identity displacement) are treated as one number. (Unverified items.)
6. **Comments that overclaim.** "Exact", "asserted at build", "identity, not
   distance" where the code approximates.
7. **Non-general position resolved locally.** A coincidence (a point on four
   surfaces, a curve along an edge, two segments on one line) is computed
   independently by every consumer that meets it. Rounding makes the copies
   disagree, and the disagreement surfaces later as an unpaired cell.
   (Section 3.6.)

Stated as one principle: **every transformation of a geometric
representation must preserve its denotation and every piece of semantic
information a later stage needs.** Examples of such transformations are
merging arcs, building a DCEL, interning leaves and snapping vertices.

The violations happen where no single component owns that information. The
identity-by-construction work fixed this for point identity. The authorities
below fix it for the remaining questions.

---

## 5. Design

### 5.1 What an authority is

An **authority** owns one question. It has:
- **A complete answer type.** It represents every case, including partial
  answers and "cannot decide" with a grade. It has no caps, and no single
  slot where the domain is a set.
- **One implementation.** Readers call it; nothing re-derives the answer.
- **A contract.** A precise statement of what the answer means and what
  evidence backs it.
- **A checkable postcondition** where one exists. It is run as a debug assert
  and in the invariance harness, and recorded as evidence in production.

### 5.2 The authorities

#### A1. Crossing transitions

**Question.** Which leaves' membership changes across this 1-cell?

**Model.** The signature is σ(F) ∈ F₂ⁿ, and the crossing vector is
δ(e) ∈ F₂ⁿ. The propagation law is

    σ(F_b) = σ(F_a) ⊕ δ(e)

δ is a 1-cochain on the fragment adjacency graph, and σ is a 0-cochain whose
coboundary must equal δ.

**Representation.**
- One `LeafSet` (growable bitset, in `nary.rs`) carried as one field on arcs,
  cell segments, DCEL edges, fragment edges and R4 graph edges. It replaces
  `partner` and `also`.
- One function, `crossing(e) -> &LeafSet`, used by propagation, both votes
  and the census.

**Merge semantics.**
- Merging two descriptions of the same crossing unions their sets.
- Geometric coincidence alone does not put a leaf in the set. A leaf whose
  surface only touches the curve (tangency, one-sided contact) is recorded as
  contact, not as a crossing.

**Postcondition (cycle consistency).** For every cycle C in the adjacency
graph, the XOR of δ(e) over the edges of C is 0. Check it in linear time:
build a spanning forest, propagate along it, and verify every non-tree edge.

This catches a crossing that is present on one copy and missing on another
(C4, C6, C7). It does not catch a crossing that is consistently missing,
which is what happened in C10. That needs a completeness check: at a second,
independent sample point per component, compare the propagated σ with a
direct membership test, recorded as evidence.

R4's propagation already detects conflicting labels, but it resets and
re-decides them. Under this contract a conflict is a fault, attributed to the
1-cell and stage that produced it.

**Removes.** C4, C6, C7, the C10 class, and the unverified items: `also`
keyed by renamed ids, one host leaf per edge pair, pending chords keeping the
first partner, and `also_cells` keyed without the owner.

#### A2. Leaf identity

**Question.** Do two leaves denote the same solid, χ_A = χ_B?

**Three distinct notions.**

| Identity | Meaning |
|---|---|
| Construction | Same canonical recipe and full placement |
| Geometric | Same point set |
| Representation | Same B-rep structure and data |

Interning needs geometric identity. Construction identity is a sufficient
condition for it, given deterministic construction.

**Representation.**

```
struct LeafIdentity { fingerprint: u64, key: CanonicalLeafKey }
enum LeafEquivalence { Same(Witness), Distinct(Witness), Inconclusive }
```

- `CanonicalLeafKey` is the recipe plus the full placement (matrix, mirror,
  scale) for every leaf kind, including fillet and shell rewrites and their
  parameters (radius, chamfer versus fillet).
- The fingerprint is a hash of the key and is used only to index.

**Contract.**
- Equal keys imply the same point set.
- Equal fingerprints imply nothing: a fingerprint hit is confirmed by
  comparing keys.
- Different keys may still denote the same solid. Interning then does not
  merge them. That is allowed; it only means classification later sees two
  coincident leaves.

**Removes.** C1, and the unverified items: `has_coincident_leaves` using
bit-exact equality, and placement scale dropped by the mirror rewrite.

#### A3. Enumeration completeness

**Question.** Has every relevant candidate or solution been found?

**Contract.** For a query Q over entities E:

    { e ∈ E : e relevant to Q } ⊆ Candidates(Q)

False positives are allowed; later predicates reject them. Silent omission
is not.

**Applies to:**
- spatial indices (C2: oversized edges must go to an overflow list, as
  `BoxGrid` already does);
- root finding (C9: a tangent root does not discharge the remaining roots);
- interior-loop seeding (the unverified `interior_seeds` item);
- seed enumeration over hole loops.

Where completeness cannot be shown, the enumerator returns a residual, not a
smaller set.

#### A4. Face region and orientation

**Question.** Where does a parameter point lie relative to a face, and on
which side of a face boundary is material?

**Model.** A face is F = S(D). Here S : U ⊆ R² → R³ is the surface
parameterization and D ⊆ U is the trimmed domain. D has:
- an outer boundary;
- holes, which may nest;
- curved trim edges;
- periodic identifications (seams, S(u+2π, v) = S(u, v));
- singular points (poles).

**Representation.** One `FaceRegion` per face, with:

```
enum RegionLocation { Interior, Exterior, OnEdge(EdgeId), OnVertex(VertexId),
                      Inconclusive(Residual) }
```

It also gives the material side of every boundary edge, derived from loop
orientation (signed area), never from a centroid.

**Postcondition (R3 coverage).** The fragments of a face tile D: their
closures cover D, and their interiors are pairwise disjoint. Record this as
evidence first. Make it a gate only after the corpus shows it holds.

**Readers to migrate.**
- membership (C5);
- the trim clips;
- coplanar imprint;
- seed enumeration;
- the planar "own edge" rule;
- the "inward" computations (C8);
- the arrangement;
- every unit-square leftover.

There are 166 `loop_()` reads in 27 files. Most are legitimate uses of
authored loops; each must be classified.

**Coincident regions.** A face that coincides with another face over part
of its domain (coplanar overlaps, faces on one carrier) gets the overlap as
a region, not a whole-face yes or no. Carrier coincidence is decided from
the carriers, never from a sample of a face's tessellation or chords.

**Orientation.** The face-local material side lives here. Shell-level
orientation is checked at R6 with one rule: a fragment bounds the result iff
f(σ⁻) ≠ f(σ⁺), with σ⁻ and σ⁺ the signatures on its two sides. Its outward
normal points to the side where f = 0. If orientation bugs beyond C8 appear,
this becomes its own authority.

#### A5. Entity identity (exists; complete the migration)

**Question.** Are two vertices or curve pieces the same entity?

**Contract.**
- A canonical representative r with r(r(x)) = r(x).
- x ~ y implies r(x) = r(y).
- Every identity class has a bounded diameter. Proximity is not transitive,
  so the diameter limit is a postcondition, not a consequence. The existing
  vertex-class union already enforces it; the edge lists do not.

**Work.** Route the incidence edge-list merges (C3), the rename paths and the
weld passes through the identity table. Distance-only merges record `Snapped`
with the measured gap.

C2 belongs to A3, not here.

#### A6. Error and tolerance semantics

**Question.** What uncertainty is permitted in this comparison, and why?

Distinct quantities with distinct composition laws:

| Quantity | Meaning | Scales with |
|---|---|---|
| `ArithmeticBound` | Floating-point evaluation error | Coordinate magnitude × machine epsilon |
| `InputUncertainty` | Rounding in authored geometry (tau_in) | Fixed by the input contract |
| `RootEnclosure` | Size of a certified solution box | Solver output |
| `RealizationError` | Constructed geometry versus exact | Construction method |
| `IdentityDisplacement` | Movement allowed when realizing a shared entity | Feature size, not position |
| `BroadPhasePad` | Conservative search expansion | Free; must only widen |
| `TessellationError` | Mesh versus surface | Output tolerance |

**Representation.** Newtypes over a length, with explicit conversions where
the mathematics allows one (for example
`ArithmeticBound + InputUncertainty -> comparison band`). A comparison site
states which quantity it uses.

**Contract.** Geometric bands do not grow with distance from the origin: a
10 mm part placed 1 km away keeps its tolerances. Only `ArithmeticBound`
depends on absolute coordinate magnitude.

Many of today's bands use `1 + max|coordinate|` for all of these at once.

**Migration.** Incremental. Each tolerance decision site is classified when
its authority is worked on. The repository has about 1,750 floating-point
literals in scientific notation. Most are not tolerances, and the real
decision sites probably number a few hundred.

#### A7. Refusal subjects

**Question.** What exactly did a refusal establish?

A refusal records the proposition it is about:

| Proposition | Meaning |
|---|---|
| P1 | This candidate boundary is manifold |
| P2 | The requested solid is admissible |
| P3 | The kernel constructed the requested solid |

```
struct Refusal { subject: Proposition, backing: Backing,
                 origin: StageId, witnesses: WitnessSet }
```

R6 may disprove P1 for one candidate while saying nothing about P2. Today
every R6 failure is labelled `Disproven / AssemblyNonManifold`, which reads
as P2. Upstream inconsistencies are attributed to their stage, with ids from
the decision log. New vocabulary goes in an evidence-layer crate, because
`truck_base::evidence` is frozen.

The R6 sub-tolerance repair (an absolute 0.1 mm vertex merge) records a
`Snapped` grade. Before accepting a result it checks volume, connectivity,
and that no face collapsed.

#### A8. Incidence and subdivision

**Question.** Which accepted points lie on each shared curve branch or
authored edge, in what order, and which faces carry that curve?

**Model.** A curve C shared by faces F_1 ... F_m (an intersection branch on
its two faces, an authored edge on its incident faces, a coincident run on
the faces it lies on) has one ordered vertex sequence V(C). Each face's copy
of C is the restriction of V(C) to that face's domain, with orientation and
parameter mapped. A point on C comes from one of:
- an edge-face crossing (a seed);
- a crossing with another curve on a face, which is a point of three or
  more surfaces;
- the end of an overlap where a curve runs along an edge.

**Representation.**
- An incidence point carries the set of surfaces through it, of any size,
  with a grade. There is no triple type.
- An overlap interval records where a curve lies on an edge, with its two
  ends.
- Subdivision obligations ("V(C) gains v") are closed by a work queue until
  no face copy of any curve lacks a point of V(C).

**Contract.**
- Every face copy of C carries exactly V(C), restricted and mapped.
- A higher-order point is one vertex, not several. Proximity only proposes
  a cluster, because it is not transitive. A cluster is accepted when a
  least-squares solve over all its surfaces has a residual within the input
  tolerance (grade `Snapped`), or certified where an enclosure proves it.
  Otherwise it stays unmerged, with a residual.
- Merging vertices preserves the local embedding (postcondition in 6.3).

**Postcondition (restriction consistency).** For every shared curve, all
face copies carry the same vertex identity sequence. This is checked before
the face arrangements are classified. Today the same defect surfaces later,
as an R3 unpaired cell or an R6 non-manifold edge.

**Readers and writers to consolidate.**
- The frozen edge lists and `incidence::split_own_faces` (already one
  own-face splitter; it becomes the closure).
- The border-run phase in `split_own_faces`.
- `weld_triple_points_with`, generalised from triples to any arity.
- `insert_arc_t_junctions_with` and its late pass.
- The edge-chord path in `trace_face_arcs`.
- The R6 T-junction split in `nassemble`. It becomes a fallback that records
  each firing; once the closure holds it should not fire.

A8 depends on A5 for canonical representatives, and its coincident runs
share A4's overlap regions.

### 5.3 Rule outcomes

Every specialised rule (contact typing, exact chords, planar fast paths,
coplanar imprint, closed-form roots) returns:

```
enum RuleOutcome<T, R> {
    Complete(T, CoverageWitness),
    Partial { known: T, residual: R },
    NotApplicable,
    Unsupported(Reason),
    Inconclusive(Reason),
}
```

- **`Partial`:** the generic solver works only on `residual`. For R2 that is
  a subset of the pair's parameter domain U_A × U_B. Example: the tangent
  ruling is known, and the rest of the section still needs root finding.
- **`NotApplicable`:** the generic path is correct for this input.
- **`Unsupported` / `Inconclusive`:** the caller produces a typed refusal or a
  residual, never the generic path.

There are about 125 `return None` exits in the three main special-rule files
(`float_trace.rs`, `arc_postpass.rs`, `trace_reconcile.rs`). Each is
classified into one of these outcomes.

### 5.4 Stage interfaces

Each stage hands the next a typed object carrying three things:

```
struct StageOutput<T> { value: T, evidence: EvidenceSet, residuals: ResidualSet }
```

`T` is specific to the stage and holds that stage's invariants. For R3:

```
struct FaceArrangement {
    region: FaceRegionId,          // A4
    cells: CellComplex,
    incidence: CanonicalIncidence, // A5
    subdivision: SharedSubdivision, // A8
    transitions: CrossingCochain,  // A1
    coverage: CoverageEvidence,    // A4 postcondition
}
```

R4 consumes this object. It does not rebuild the face region, re-infer
crossings from raw arcs, or decide point identity itself.

Evidence is bound to the entities and revision it certifies. Modifying an
entity invalidates its evidence until the evidence is re-established.

**Composition.** Let X_k be the stage-k representation, with denotation
⟦X_k⟧. Each stage establishes a relation R_k(X_(k-1), X_k). For a certified
result, the conjunction of the R_k gives

    ⟦X_6⟧ = reg { x : f(χ_A1(x), ..., χ_An(x)) = 1 }

For snapped or float-decided results, the same structure carries weaker
evidence and the unresolved obligations, without claiming the equality.

**Build first.** Obligations are carried, not gated. Construction proceeds
on the best grade available, as the owner directive requires. The types make
it impossible to lose information silently. They do not make construction
wait for proofs.

**Adoption.** Each authority phase introduces the stage type its authority
feeds, carrying the new authority object alongside today's data. A final
phase removes the old fields and private derivations. There is no big-bang
interface rewrite.

---

## 6. Verification design

### 6.1 Oracle

Volume alone is a weak check: two different wrong solids can have the same
volume. The primary comparison is the symmetric-difference volume,

    d_V(A, B) = Vol(A △ B),

estimated **independently of the kernel's B-rep pipeline**. Do it by
sampling points and evaluating the CSG membership function directly from the
tree with analytic primitive tests (box, cylinder, cone, sphere, torus,
prism, placed). Leaves without a closed-form membership test, such as fillet
rewrites, use the kernel's R1 leaf boundary only. That component is checked
separately against analytic volume.

The secondary checks are:
- B-rep volume and area;
- bidirectional sampled boundary distance;
- shell count and Euler characteristic;
- validity.

OCC is a tertiary oracle where installed. Run one boolean per process; ask
before running chained OCC booleans on large models, which have crashed the
development machine.

### 6.2 Equivalence tests (metamorphic)

Each transform is applied to every row that constructs and to the
known-answer cases.

**Regularized Boolean laws.** Expected: d_V = 0 and the same
construct/refuse outcome.

| Transform | Expected |
|---|---|
| A ∪ A, A ∩ A | A |
| A − A | empty (typed `NotBuilt` "empty set") |
| A ∪ (A ∩ B), A ∩ (A ∪ B) | A |
| A − (A ∩ B) | A − B |
| A − (A − B) | A ∩ B |
| (A − B) − C | A − (B ∪ C) |
| A ∩ (B ∪ C) | (A ∩ B) ∪ (A ∩ C) |
| Operand permutation, re-association | Unchanged |
| T(A ∪ B) | T(A) ∪ T(B), for an admissible rigid motion or mirror T |

**Construction-specific transforms.**

| Transform | Expected |
|---|---|
| Add 150 small disjoint cutters inside material, away from all faces | Volume drops by exactly their volume; d_V against the analytic expectation is 0; faces outside the pockets unchanged |
| Add 150 cutters entirely outside the solid | Result geometrically identical |
| Subtract a 0.3 mm slab lying on a planar face, chosen where the solid is prismatic through the slab (the face's projection is constant across the thickness) | Volume drops by exactly that face area × 0.3 |
| Union two copies placed far apart | d_V against the two-copy expectation is 0 |
| Uniform scale by 1e-3 and 1e3, with tau_in scaled by the same factor, or restricted to cases far from tolerance thresholds | Same outcome; volume scales by the cube |

**Randomized equivalent trees.** Starting from a constructing model, generate
many trees that denote the same solid by:
- applying the laws above;
- duplicating leaves;
- re-associating and permuting operands;
- inserting redundant operations (∪ ∅, ∩ with an enclosing box).

All of them must give d_V = 0. This exercises normalization, leaf identity,
trace completeness, coplanarity, classification and assembly at once. It is
expected to be the strongest single bug-finder.

**Rigid motions translate far.** The rigid motions above include
translations of 10^3 to 10^4 mm and rotations by irrational angles, not only
small moves: three turbine failures (3.6) appeared only away from the origin.

**Degeneracy grid.** Captured rows contain few deliberate coincidences, and
a test only finds a bug some input reaches. A generator builds small
known-answer trees that each break general position in one way:

| Family | Cases |
|---|---|
| Point concurrency | k = 3, 4, 5, 6, 12 surfaces through one point (planes; cylinders sharing a start point) |
| Curve on edge | A curve running along part of an edge; steps aligned with steps |
| Coincident faces | Coplanar overlaps, convex and not; faces on one carrier, including narrow sectors |
| Near-collinear | Segments and edges on one line to rounding |
| Tangency | Grazing edges, tangent cylinders, near-tangent roots |
| Near but distinct | Nearly concurrent but distinct points; chains of close roots. These check that merging does not chain |

Each case runs at the origin and under the transforms above, and is judged
by the independent oracle (6.1). A failing case becomes a fixture.

**Pass rule.** A failure is a bug unless it is a typed refusal that also
occurs on the untransformed input. "Constructs but wrong" is always a bug.

**Coverage of the w16 bugs.** The inside-cutters, coplanar-slab and
equivalent-tree tests would have caught the 128-leaf bug, the
`A − (A ∩ B)` law would have caught the interning bug, and the placed-copies
test catches C1.

### 6.3 Postconditions in the pipeline

These run as debug asserts, as harness checks, and as recorded evidence in
production:

- A1 cycle consistency, plus a second-sample membership cross-check per
  component.
- A3 candidate completeness on the spatial indices (an overflow list is
  never empty-by-drop).
- A4 face tiling at R3.
- A5 identity class diameter, and no duplicate id on one edge list.
- A6 every comparison names its tolerance kind (compile-time once migrated).
- A8 restriction consistency: every face copy of a shared curve carries the
  same vertex sequence.
- Local embedding after a merge: when vertices, arcs or crossings are merged
  (A5 welds, A8 clusters, R6 repairs), the incident curves around the merged
  vertex keep their cyclic order and their material sides, and no edge or
  cell collapses. Where curves are tangent at the vertex, order them by
  stepping along each curve, not by first-order tangents.

### 6.4 Failure inventory and budget

The suites carry pre-existing failures:
- truck-shapeops lib: 8;
- truck123d `--tests --no-fail-fast`: 101;
- known-answer: 2 wrong, 18 refused.

Phase 0 records each failure with a cause class and an owning authority. The
budget then only shrinks: no phase may add a failure, and each phase reports
which inventoried failures it closed.

The two known wrong-result cases (`cone_bolt_union_ie`,
`m022_cone_cylinder_minus_touching_bolt`) were diagnosed on 2026-12-06. They
are relations between volumes, and `known.py` judges them on
`faceted_volume`, the only volume the `sweep_row` record carries. Sub-trees
are tessellated differently, so the gap is mesh error. On exact volume
(`bd_realize_facts`) both relations hold to about 1e-13. The fix belongs to
the harness: records carry exact volume, and relation cases are judged on
it. Until then they are not counted as kernel wrong results.

Phase 0 also inventories the repairs: every weld, snap, heal, T-junction
split, reconcile and post-pass. Each is mapped to the defect it repairs, the
stage where that defect originates, and the authority whose postcondition
would make it unnecessary. No repair is removed until that postcondition
holds on the corpus; until then it records every firing.

---

## 7. Plan and size estimates

Line counts are estimates of lines added or changed, from call-site counts
at `687fa6b4`. Production code and tests are listed separately. Where old
code is deleted the net change is smaller. The ranges are wide on purpose:
the low end assumes most call sites need only mechanical edits, the high end
assumes many need real redesign.

| Phase | Content | Production | Tests / tools | Sessions |
|---|---|---|---|---|
| 0. Instruments | Repair the known-answer harness (exact volume in records). Independent CSG membership oracle and d_V sampler. Equivalence-test generator and runner over captured trees. Degeneracy grid with far translations. Failure and repair inventories. Witnesses at the audited silent-drop sites. A8's restriction-consistency check in diagnostic mode. | 250-450 (witnesses, check) | 1,900-2,800 (Python harness, oracle, generators) | 2-4 |
| 1. A1 crossing transitions | One `LeafSet` field replacing `partner` + `also` (about 490 references, 32 files). `crossing()` used by propagation, votes and census. Crossing-versus-contact merge rule. Cycle-consistency check and second-sample cross-check. Introduce the `CrossingCochain` part of the R3→R4 type. | 1,200-1,800 | 500-700 | 2-3 |
| 1b. A8 incidence and subdivision | Incidence points of any arity with a graded solve. Overlap intervals. Subdivision closure over the edge lists and trace arcs. Generalise `weld_triple_points` and fold the arc T-junction passes into the closure. R6 T-junction split records each firing. Restriction consistency as recorded evidence. | 800-1,500 | 400-600 | 2-3 |
| 2. A2 leaf identity | `CanonicalLeafKey` for every leaf kind (4 witness construction sites, about 10 recipe kinds, rewrites with parameters). `LeafEquivalence`. Key comparison on fingerprint hits. Placement scale in the mirror rewrite. Cache-key update. | 500-800 | 250-400 | 1-2 |
| 3. A3 enumeration + rule outcomes | `CurveGrid` overflow list. Cubic remaining-root check. Interior-loop seeding residual. `RuleOutcome` with `Partial` residuals. Classify about 125 `return None` exits in the special-rule files. | 1,200-2,000 | 400-700 | 2-4 |
| 4. A4 face region and orientation | `FaceRegion` with holes, nesting, curved trims, seams, poles, real uv domain, `RegionLocation`. Edge material side from orientation. Migrate the classified share of 166 `loop_()` reads (27 files). R3 tiling evidence. Introduce the region part of the R3→R4 type. | 2,000-3,200 | 600-900 | 3-5 |
| 5. A5 entity identity + A6 error semantics | Route edge-list merges, renames and welds through the identity table; class-diameter postcondition. Tolerance newtypes and conversions; classify and migrate tolerance decision sites (estimated 200-400). | 2,000-3,500 | 500-800 | 3-5 |
| 6. Stage interfaces | `StageOutput<T>` for R0-R6. Remove old fields and private derivations. Bind evidence to entity revisions. | 1,500-2,500 (net may be negative after removals) | 300-500 | 2-4 |
| 7. A7 refusal subjects + R6 | `Proposition` subjects in an evidence-layer crate. Re-label R6 refusals with stage attribution. Graded, checked sub-tolerance repair. Update the loop tooling that counts refusals. | 500-900 | 200-350 | 1-2 |
| **Total** | | **9,900-16,650** | **5,000-7,700** | **18-32** |

**Ordering rationale.**
- Phase 0 comes first because every later phase is judged by its tools.
- Phase 1 closes the most confirmed defects, and its cycle check finds more.
- Phase 1b follows because the turbine showed its defects in production, and
  its check localises failures the other phases will meet. It uses A5's
  canonical representatives where they exist and extends them where it must.
- Phase 2 is small and fixes a reproduced wrong-result bug.
- Phase 3 is cheap for C2 and C9; the outcome type is the larger part.
- Phases 4 and 5 are the largest migrations and benefit from the harness
  being mature.
- Phase 6 finishes types that earlier phases introduced, so it removes old
  paths rather than designing from scratch.

**Throughout.** Each unverified audit item is checked against the code when
its authority's phase begins. It is then either fixed with a test that fails
before and passes after, or refuted with a recorded reason.

---

## 8. Rules that apply to this work

From `AGENTS.md`:

- Direct edits to `vendor/truck/**` and `truck123d/**` require the in-session
  exception file `loop/IN_SESSION_EDITS`, which names the branch and the paths
  in scope. Otherwise they go through the packet loop in
  `loop/ORCHESTRATOR.md`. Never commit to `main`.
- Never loosen a gate to get green. Never update golden images or performance
  claims to pass.
- Build first, certify as coverage. Construction may proceed on any grade;
  overstating a grade is forbidden.
- `truck_base::evidence` is frozen; add vocabulary in an evidence-layer crate.
- Code comments carry no document paths, model names, build tags or
  histories of past failures.
- Decision sites log through `boolean::dlog::record(..)`.
- Run `git worktree list` before deleting anything under `target/`.
- Recorded performance numbers come only from `target/release/`.

### 8.1 Generic fixes (owner directive, 2026-12-06)

The aim is correctness across the kernel, not passing rows. Every fix,
inside or outside an authority phase:

1. **Names the owner.** It states the single place that owns the decision
   it corrects (an authority, or the one function every reader calls).
2. **Changes the owner.** The rule is fixed where it is decided, never by
   adding a reconciling step where the symptom appears.
3. **Deletes copies and repairs.** Local copies of the decision and
   downstream repairs that compensated for it are removed in the same
   batch, not left beside the fix.
4. **Keeps a switch for one cycle only.** An opt-out switch (`LOOK_NO_*`)
   may stay for one regression cycle for A/B evidence; then it and the old
   path are deleted.
5. **Reports its net line count.** Each batch states production lines
   added and removed. A fix that only adds deserves a second look.

Fixes landed before this rule that reconcile or compensate are listed in
`loop/STATE.md` ("Debt to retire") and are removed by the phase whose
authority replaces them:

| Patch (2026-12-06) | Removed by |
|---|---|
| Local frame for far-placed trees | A6 (one exact band, independent of position) |
| Border-run splits; curved and straight R6 T-junction repairs; triple-point weld; one-place placement pass | A8 (shared-curve subdivision) |
| Identity-aware retrace anchors | A5 (class identity at creation) |
| Lathe turn and frame folds, circle-loft rewrite | One documented R0 normalization; canonical frame chosen in the lathe builder |
| Vanishing-face weld in the edge blend | A general zero-width face collapse in the shared topology step |

---

## 9. Verification procedure

### 9.1 Per change

- Fast profile: `cargo test --profile quick --locked -p <crate> --lib <filter>`,
  with a separate `CARGO_TARGET_DIR` when another build is running.
- Every fix gets a test that fails before and passes after. Prefer a
  real-geometry fixture: a captured tree in `truck123d/tests/fixtures/` loaded
  by a plain `cargo test`. Where a solid cannot reach the path cheaply, use a
  synthetic unit test and say so.
- Restore `truck123d/tests/realize_laws.proptest-regressions` after test runs,
  because proptest appends seeds to it.

### 9.2 Per phase (merge bar)

- `cargo fmt --all -- --check` and `cargo check --locked --all-targets`.
- Library tests A/B against the parent commit. Report new failures and newly
  passing tests by name against the inventory (6.4).
- Known-answer set A/B. Build `sweep_row` for both commits
  (`cargo test --profile quick -p truck123d --test sweep_row --no-run`), run
  `known.py EXE OUT.json [BASELINE.json]`, and diff the bins per case.
  Baseline at 687fa6b4: 202 cases, 165 exact / 17 close / 18 refused /
  2 wrong.
- Equivalence harness: no new failures; list newly passing cases.
- Real rows: text-to-cad parts that construct still construct, with
  d_V ≈ 0 against the previous result. Record the census in
  `loop/STATE.md`.
- Phases that touch hot paths: release-build timings before and after (see
  `AGENTS.md`, "Performance work").

### 9.3 Diagnosing a failure

```
LOOK_DIAG=out.jsonl <run>
python scripts/diag.py refusal out.jsonl    # each refusal cell, with its ids' history
python scripts/diag.py id out.jsonl 0x1b9   # one id across every stage
```

For failures that depend on the input as a whole (3.3 did), run a delta
bisect over the leaves of the captured tree. Keep tree structure. Treat
`blend_rewrite` nodes as opaque, because their handles name faces of their
base.

---

## 10. Changes from revision 1

Adopted from an external review:

- The overall principle is stated as semantic preservation, not only
  deduplication.
- **A1:** formulated as a cochain, with a cycle-consistency postcondition and
  its stated limit; crossing distinguished from contact when merging.
- **A2 (leaf identity):** the incorrect "equal digest implies same point set"
  replaced by a key/fingerprint split and three notions of identity.
- **A3 (enumeration completeness):** new. C2 moved here from point identity.
- **A4:** extended to holes and nesting, curved trims, seams, poles,
  `OnVertex`, R3 tiling evidence, and face-local orientation.
- **A6:** a typed error algebra instead of one `scale_band` function, with
  translation invariance of geometric bands.
- **A7 (refusal subjects):** new; replaces "relabel R6".
- **Rule outcomes:** gain `Partial` with residuals, and `Inconclusive`.
- **Stage interfaces:** typed and introduced incrementally.
- **Invariance tests:** corrected (cutter placement, prismatic slab, scaled
  tolerance), extended with the regularized Boolean laws and randomized
  equivalent trees, and judged by an independent symmetric-difference oracle
  rather than volume.
- **Failures:** a shrinking failure budget, with the two wrong cases
  prioritised.

Not adopted, or adopted in reduced form:
- A separate orientation authority. It is folded into A4 until more than one
  orientation defect is confirmed.
- R3 tiling as a hard gate. It starts as recorded evidence.
- Stage-level proof obligations that block construction. They are carried,
  per the build-first directive.

### Changes in revision 3

From the LM2500 turbine fixes (3.6):
- **A8 incidence and subdivision:** new. It owns shared-curve subdivision,
  points of any arity and curve-on-edge overlaps. It absorbs the triple-point
  weld, the border-run splits and the arc T-junction passes, and demotes the
  R6 T-junction repair to a recorded fallback.
- **A4:** coincident faces get the overlap region, not a whole-face answer;
  carrier coincidence is decided from carriers, never from chords.
- **Diagnosis:** pattern 7, non-general position resolved locally.
- **Postconditions:** A8 restriction consistency, and local embedding after
  any merge.
- **Verification:** a degeneracy grid, and far translations in the
  rigid-motion tests.
- **Phase 0:** a repair inventory and exact volume in the harness. The two
  wrong-result cases are diagnosed as harness measurements.

Considered and not adopted:
- A separate contact authority. Curve-on-edge contact belongs to A8 and
  region coincidence to A4.
- A formal theorem registry for textbook results (quotients, common
  refinement, monotone closure, the boundary of a boundary). They are cited
  where used. Results a kernel decision depends on are stated with their
  assumptions: non-transitivity of proximity, identity of one isolated root,
  and preservation of the local embedding under a merge.

---

## 11. Risks and open questions

- **Corpus behaviour will change.** Rows that construct by accident may
  refuse. Explain each such change; do not hide it.
- **Performance.** `LeafSet` allocates only when non-empty. Holed and
  periodic regions cost more per query. Measure release timings per phase.
- **Oracle independence.** Leaves without a closed-form membership test
  (fillet and shell rewrites, lofts) lean on the kernel's R1. Validate R1
  against analytic volumes separately.
- **OCC parity.** The adapter's `intersect(*tools)` may differ from OCC's
  grouped Common. It needs an OCC check, done one boolean per process and
  only after asking.
- **Unverified items.** One of ten checked reports was wrong. Check before
  building on any item.
- **A8 merge band.** A cluster band that is too loose merges distinct close
  points (a thin feature's two triple points). The "near but distinct" grid
  family must pass before clusters merge in production.
- **Owner decisions needed:**
  - Does A2's key change invalidate on-disk caches?
  - How should the loop tooling count A7's re-labelled refusals?
  - Is a 16-28 session programme acceptable, or should it stop after
    Phases 0-3, which hold most of the confirmed defects?
