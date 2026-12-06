# Adversarial enumeration plan: testing the kernel by geometric strata

Status: plan, revision 1, 2026-12-06. It follows the adversarial generators
already in `truck123d/tools/adversarial/` (`adv.py`, `features.py`,
`allen.py`) and adopts an external review of the first draft (see
"Changes from the draft", at the end). Companion documents:
`docs/CORRECTNESS_SWEEP_PROPOSAL.md` (the authorities these tests exercise)
and `docs/KERNEL_CORRECTNESS_AUDIT_2026-12.md`.

---

## 1. Why

The LM2500 turbine and the first adversarial runs found bugs much faster
than broad corpus work did, because they hit special positions directly:
coincident faces, tangent contact, many surfaces through one point, parts
far from the origin. Almost every bug was a *general-position* failure: the
kernel computed one geometric fact in several places and the copies
disagreed (see the correctness sweep, section 3.6).

Random assemblies reach a given special position by accident. This plan
reaches every one of them on purpose, and states what "every" means.

## 2. Principle: test one point of every stratum

A Boolean or feature algorithm never sees coordinates. It sees the outcomes
of a finite set of geometric **predicates**: is this point on that surface,
do these curves cross or touch, is this edge convex, is this radius smaller
than that face. The space of inputs therefore splits into **strata**:
regions on which every predicate has the same sign. Within one stratum the
algorithm makes the same discrete decisions.

A test set is **complete relative to a predicate set** when it contains:

1. one representative of every open cell (generic configurations);
2. one representative of every boundary stratum, where one or more
   predicates are exactly zero (coincidence, tangency, concurrency);
3. the near-boundary neighbourhood of each boundary stratum, with the
   perturbations of section 4.

This is the cell structure of a cylindrical algebraic decomposition, used
as a test plan. We never compute the decomposition; we enumerate the strata
through combinatorial models that describe them exactly (section 3).

Completeness is always relative to a named predicate set. Each catalogue
below states its predicates, so a coverage report can say which strata
were tested and which were not.

## 3. Catalogues

### 3.1 Two boxes: Allen interval relations (complete)

On one axis, interval B stands to interval A in one of Allen's 13
relations: six strict (before, overlaps, during and their converses) and
seven with an endpoint equality (meets, starts, finishes, equals and
converses). Two axis-aligned boxes therefore have exactly 13^3 = 2,197
relative configurations.

Reflecting an axis maps each relation to its mirror (starts and finishes,
before and after), leaving 8 classes; with A a cube, permuting axes is also
a symmetry. The canonical set is the multisets of 3 classes:
C(10, 3) = 120 configurations, each under union, intersection and both
differences. Volumes are exact by inclusion-exclusion.

Implemented: `allen.py` (single-endpoint perturbations; section 4 adds
coupled ones).

### 3.2 Cylinder with cylinder, and box with cylinder

Predicates:

- axis relation: parallel, intersecting, skew;
- parallel axes: axis gap d against |r1 - r2| and r1 + r2 (contained,
  internally tangent, overlapping, externally tangent, separate), and the
  coaxial case;
- non-parallel axes: the shortest distance d between the axes against
  |r1 - r2| and r1 + r2. These equalities are the transitions between one
  intersection loop, two loops and tangency; d = 0 with r1 = r2 is the
  tangent-crossing (Steinmetz) case;
- the axis angle, including perpendicular;
- end caps: the position of each cap along the other body's extent, as
  Allen relations; a cap meeting the other's curved face; cap-cap
  coincidence;
- trimming: intersection branches crossing a periodic seam; branches ending
  on a face's trim boundary; several branches meeting one edge; a closed
  intersection loop wholly inside one face;
- carriers that intersect while their trimmed faces do not. This checks
  that the kernel separates carrier geometry from bounded faces.

### 3.3 Quadric pairs and the torus

Plane, cylinder, cone and sphere are quadrics. The intersection of two
quadrics is classified by the real pencil they span. The Segre
characteristic alone does not separate all real cases; it is supplemented
by the signature sequence of the pencil, with degenerate pencils handled
separately. Reference: C. Tu, W. Wang, B. Mourrain, J. Wang, "Using
signature sequences to classify intersection curves of two quadrics"
(2009), which lists the intersection types of non-degenerate real pencils
and gives a rational-arithmetic procedure. (Check the type count and
procedure against the paper before relying on them.)

Use of the reference:

- first, generate one pair for each listed type and record its expected
  curve topology (components, singular points, tangency);
- later, implement the classifier as an independent oracle for the
  analytic intersection layer.

The torus is quartic, not a quadric:
(x^2 + y^2 + z^2 + R^2 - r^2)^2 - 4 R^2 (x^2 + y^2) = 0. It gets its own
catalogue: torus with plane (including the bitangent plane, whose section
is a pair of Villarceau circles), torus with cylinder (coaxial and
offset), coaxial tori.

### 3.4 Junctions of several surfaces

A junction is a point p where k surfaces meet. Counting surfaces and
noting pairwise tangency does not classify it: three planes through a
common line and three planes through a single point are both pairwise
transverse but differ in the dimension of their common intersection.

Classification, first order: collect the unit normals n_1 .. n_k at p and
record, for every triple, chi(i, j, l) = sgn det(n_i, n_j, n_l). The sign
vector is the chirotope of the normals' oriented matroid. It captures the
rank of the arrangement, linear dependencies (surfaces sharing a line) and
the cyclic order of material sectors.

Higher order, for tangent configurations:

| Local structure | Predicates |
|---|---|
| First-order intersection | normal rank, determinant signs |
| Tangency | relative second fundamental forms |
| Higher-order contact | first non-vanishing relative derivatives |
| Junction topology | branch count and cyclic order |
| B-rep incidence | trim sectors and material occupancy |
| Root identity | which independently computed roots are one point |

Oracle, the local link: intersect a small sphere centred at p with the
incident surfaces. The arcs and sectors on the sphere give the expected
branches through p, their cyclic order, the occupied material sectors and
whether the boundary is a manifold near p. The kernel's assembled result
must reproduce this link.

Priority: exhaust the meaningful k = 4 arrangements before larger k.

### 3.5 Features

Each feature is a small product of predicates, each taken below, at and
above its critical value:

| Feature | Predicates |
|---|---|
| Fillet, chamfer | edge convexity (convex, concave, tangent); the two adjacent surface types; radius against each adjacent face's width; number of filleted edges meeting at the end vertex and whether their radii are equal; whether the edge ends on a hole, a seam or another blend; blends on edges between two curved faces |
| Shell | each face's type; thickness against each face's smallest curvature radius (inner offset turning inside out); thickness against feature widths (ribs vanishing); number and adjacency of openings; inward or outward |
| Loft | section topologies (equal or different edge counts, circle and polygon, a point section); section alignment (coaxial, offset, tilted, twisted); spacing against section size; closed lofts |
| Sweep | path curvature against section size; helix pitch against section height |
| Pattern, mirror | copy spacing against copy size (disjoint, touching, overlapping); reflection, rotation or translation |

Implemented in part: `features.py` (single features on single primitives
at their limits).

### 3.6 Composition

Feature-on-Boolean and Boolean-on-feature combinations are too many to
enumerate. They are covered pairwise: every pair of strata from two
catalogues appears in at least one case (a covering array). Most
interaction faults need only two factors.

## 4. Perturbations

1. **Single predicates.** Each equality also at +-delta.
2. **Coupled predicates.** Where a stratum is defined by two or three
   equalities, all 3^n sign combinations, not only the axial ones. Two
   equalities have nine neighbours; one-at-a-time reaches four.
3. **Unequal magnitudes.** Coupled perturbations also with different
   delta per predicate.
4. **Normalised size.** delta = L * 10^-k, with L the configuration's
   characteristic length, k from 2 to 12.
5. **Kernel thresholds.** Cases just below and just above each actual
   decision threshold: the identity band, the input tolerance, the exact
   band. These are known; bracketing them directly finds threshold
   inconsistencies.
6. **Geometric directions.** Where it matters, perturb along meaningful
   directions (along a normal, along an axis, in angle).
7. **Realised, not intended.** Every case records the perturbation after
   floating-point construction. A 1e-12 offset placed far from the origin
   may round away; the record then shows that the case realised a
   different stratum, and it is reported as such.

## 5. Representation invariance

Two equal solids can be represented differently. Each case also runs with
its representation changed while its point set is unchanged, and the
results must agree:

[[A]] = [[A']]  implies  [[op(A, C)]] = [[op(A', C)]].

| Change | Exercises |
|---|---|
| Move a revolution's seam (start angle) | intersection branches across the seam, uv continuity |
| Reverse a surface's parameterisation; exchange u and v | orientation and material-side handling |
| Split one planar face into several (a box as two joined boxes) | same-surface handling, imprint |
| Split one edge into several | vertex identity, attachment |
| Insert knots; elevate degree; rescale a parameter domain | spline subdivision, solver conditioning |
| Reorder faces, wires, operands | order dependence |
| Build one solid by another history (box, prism, lathe) | provenance, identity |

Tree-level changes first (seam, face splitting, histories, order); spline
changes need spline leaves and come later.

## 6. Oracles

Volume and random sampling are weak: a misplaced hole has the right volume,
and a defect of 1e-6 of the sampling box needs about three million uniform
samples to be seen with 95 % confidence. Oracles are organised in four
groups.

| Group | Checks |
|---|---|
| Geometric | exact volume where known; boundary-directed membership (below); probing expected intersection curves for missing boundary; surface residuals |
| Topological | closed and oriented shell, local manifoldness, component count, Euler characteristic |
| Algebraic | Boolean identities, commutativity, idempotence, distributivity; invariance under rigid motions, mirroring, operand order and representation (section 5) |
| Epistemic | a result reported as certified meets its certification obligations; branch completeness; incidence identity; refusals justified by their grade |

**Boundary-directed membership.** For every output face, take interior
points p with outward normal n and evaluate the CSG membership function
independently at x- = p - eps n and x+ = p + eps n: the expression must be
1 at x- and 0 at x+. This checks the two-sided material state of every
face. Faces that should exist but are missing are found by probing the
expected intersection curves and fragments of the inputs (from the
catalogues' analytic intersections) and checking that the output has
boundary there. Extra probes go to both sides of intersection curves,
slivers, near-tangent regions, junction neighbourhoods, seams, narrow
gaps and every material component.

**Refusal consistency.** A case that builds untransformed must build
under every transform and representation change; a refusal must state its
proposition and grade truthfully.

## 7. Coverage, triage, shrinking

- Every case carries its stratum label: catalogue, predicate signs,
  realised perturbations, transform, representation change.
- The report gives pass and fail counts per stratum and lists strata never
  reached.
- Failures are bucketed by stratum and by the earliest failing pipeline
  stage (decision-log signature), so one root cause is one bucket.
- Each failure is shrunk automatically (drop leaves, move delta toward the
  passing side, undo transforms) and the minimal case is written out as a
  fixture with its oracle value.

## 8. Current state (2026-12-06)

| Tool | Content | Result |
|---|---|---|
| `adv.py` | six Boolean families, delta ladder, far/rotated/permuted transforms, closed-form or Monte Carlo reference, leaf-dropping shrinker | 363 / 384 after the first fixes |
| `features.py` | nine feature recipes at their limits, exact references | 375 / 404 after the first fixes |
| `allen.py` | the 120 canonical box-box configurations, 4 operations, single perturbations | written, not yet run |

Fixed from these runs so far: coordinate-scaled tolerance (local frame),
offset-plane mirrors, the shared angle lattice for revolutions, exact
circle lofts, closed-form flux applied only where it fits, refusal grades,
curved T-junction chains. Open: fillet and shell limit cases (a vanishing
planar face is refused, not dropped), refusals at delta ~ 1e-6, a thin
shell wall far from the origin.

## 9. Plan

| Step | Content | Python LOC | Cases | Time (quick build) |
|---|---|---|---|---|
| 1 | Allen enumeration with coupled and threshold-bracketing perturbations, realised-gap records; boundary-directed oracle | 250-400 | ~4-6k | 15-30 min |
| 2 | Representation invariance, tree level | 150-250 | x2-3 on existing | 15-30 min |
| 3 | Four-surface junctions by chirotope, with the local-link oracle | 250-400 | ~1-2k | 15 min |
| 4 | Cylinder-cylinder and box-cylinder catalogues with the section 3.2 predicates | 250-400 | ~3-5k | 20-40 min |
| 5 | Quadric pairs by signature-sequence type; torus catalogue | 250-400 | ~2k | 15-30 min |
| 6 | Feature catalogues, pairwise composition | 400-600 | ~3-5k | 30-60 min |
| 7 | Topological and epistemic oracles; coverage report; shrinker upgrade | 200-350 | | |
| | **Total** | **about 1.8k-2.8k** | **about 15-20k** | **about 2-4 h; overnight** |

Each step ends with a run, its failures bucketed and shrunk to fixtures,
and fixes batched per the usual rules (one build and test cycle per batch;
the known-answer set, the production rows, the suites and the LM2500 sweep
as the regression check).

## 10. Rules

- Expected values come from outside the kernel: closed forms, the
  independent membership oracle, invariance, or OCC (one boolean per
  process, only with the owner's agreement).
- A wrong answer outranks a refusal.
- A test never loosens a gate or adjusts a reference to pass. A reference
  found wrong is corrected with its derivation recorded, as the
  generator's own bugs were.

## Changes from the draft

Adopted from an external review:

- non-parallel cylinders: axis distance against |r1 - r2| and r1 + r2, and
  the list of trimming and carrier-versus-face predicates;
- the torus is quartic: a separate catalogue; quadric pairs by signature
  sequence, not the Segre characteristic alone;
- junctions classified by the signs of the normals' triple determinants,
  with the local link as oracle; k = 4 before larger k;
- coupled, unequal, normalised and threshold-bracketing perturbations, and
  realised-versus-intended records;
- representation invariance as its own test category;
- boundary-directed oracles, and oracles grouped as geometric,
  topological, algebraic and epistemic.

Deferred: the rational-arithmetic quadric classifier as a full oracle;
spline representation changes; second-order (tangent) junction
classification beyond the first-order chirotope.
