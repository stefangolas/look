# Point identity as a single authority: a proposition for external audit

Status: proposal, 2026-11-16. Written for a computational geometry reviewer
who does not know this codebase. Every claim is marked **proven**, **sketch**
(an argument given, not checked formally) or **open**. File and function
names are given only so the claims can be checked against the code.

Companion documents in the repository:
- `docs/EXACT_IDENTITY_AND_ARRANGEMENT_THEORY.md`, the theory of record;
- `docs/R2_R6_SOUNDNESS_AUDIT.md`, the audit of the current code.

---

## 1. Setting

The system evaluates an n-ary Boolean expression (union, intersection,
difference) over solids called **leaves**. Each leaf is a closed, oriented
boundary representation (B-rep):
- **vertices** (points in R^3);
- **edges** (curves between vertices, straight or curved);
- **faces**, each a parametric surface `S: [0,1]^2 -> R^3` (planar bilinear
  patches, NURBS, lofts), restricted to a trim region in its parameter
  square.

Arithmetic is IEEE double precision unless stated otherwise. Inputs are
industrial CAD parts (an F1 car: 815 members, each one Boolean expression).

The pipeline stages that matter here:

| Stage | Computes |
|---|---|
| R2 seeds | **Seeds**: points where an edge of one leaf meets a face of another (an edge-face root) |
| R3 trace | **Arcs**: face-face intersection curves, marched between seeds, as polylines in both faces' parameters |
| R3 cover / arrangement | Per face, the planar arrangement (a DCEL) of its trim boundary and the arcs on it; its bounded cells are **fragments** |
| R4 classify | Each fragment: inside or outside each other leaf |
| R5 select | Fragments kept by the Boolean expression |
| R6 assemble | The kept fragments are glued into a closed, oriented boundary |

R6 glues fragments along shared edges. Two fragments on different faces
share an edge only if both name its endpoints with **the same point
identifiers**. So topological correctness of the output rests on one
question being answered consistently everywhere: **which point references
denote the same point?**

## 2. The problem

Today that question is answered in about nine places (audit gap G1), each
by its own proximity rule:
- the seed union (tolerances 1e-6 mm to 0.1 mm);
- six cover passes that weld, snap or unify points (1e-9 to 0.1 mm);
- the arrangement's vertex merge (1e-12 in parameter space);
- the final assembly's positional weld (2e-9 to 2e-6 mm).

These rules are not transitive-safe or order-independent, and they need not
agree. Observed failures:
- a fallback stage built a second identity relation that disagreed with the
  first;
- two faces split their shared edge at two different identifiers 13 um
  apart, leaving a gap (a "slit") that makes the assembly non-manifold.

## 3. Definitions

**D1. Point reference.** A syntactic name for a point produced by some stage:
- `Seed(e, f)`: the root of edge `e` against face `f` (for one root index);
- `Authored(l, v)`: vertex `v` of leaf `l`;
- `Crossing(a, b, f)`: a crossing of arcs `a` and `b` inside face `f`;
- `Triple(f1, f2, f3)`: a point on three faces.

Let `Ref` be the finite set of references in one evaluation.

**D2. Grade.** One of:
- `Certified`: equality proven exactly;
- `Snapped(eta)`: merged at measured distance `eta <= tau`, where `tau` is
  a declared policy tolerance;
- `FloatDecided`: decided by unguarded floating point.

Grades are ordered `Certified > Snapped > FloatDecided`. A merge may never be
reported above its grade.

**D3. Identity table.** For one evaluation, `T = (P, id, pos, grade, why)`:
- `P` is a partition of `Ref` (the classes);
- `id: P -> N` is injective (one identifier per class);
- `pos: P -> R^3` gives one model position per class;
- `grade(C)` is the weakest grade among the merges that formed class `C`;
- `why(C)` lists the merges, each with its rule, distance and grade.

The uv position of class `C` on face `f` is defined from `pos(C)` (D5).

**D4. Representation registry.** A static, build-time catalogue of the
*source code*. Every program item (field, function result) that holds
geometric data carries a tag `(entity, form, role, from)`:
- `entity` is a kind (vertex, seed, arc, face, ...);
- `form` names the representation (model position, uv on a face, identifier,
  ...);
- `role` is `authoritative` or `derived`;
- `from` names the source form when `role = derived`.

A checker (`tools/repscan`, a syntax-tree scanner, intra-procedural) fails
the build on untagged geometric items and on tags that do not resolve. The
registry holds no geometry; `T` holds no code. The registry constrains
which code may produce or consume `T`.

**D5. Per-face position.** For class `C` and face `f` incident to it,
`uv(C, f)` is the parameter of `pos(C)` on `f`. For an exactly planar affine
face this is exact; otherwise it is computed once by inversion and recorded
with its residual.

## 4. Propositions

### P1. Single authority (an invariant of the code)
Every point identifier consumed by R3 cover, the R3 arrangement, R4 and R6
is `id(C)` for some class `C` of `T`. No stage creates an identifier or
decides that two references are equal except by reading `T`.

*Enforced by:* registry constraints C1–C3 (§5) statically, and runtime
check K1 (§6). *Status:* **open**, not yet true of the code. Audit gap G1
lists the nine sites that violate it.

### P2. Equivalence by construction
"Same point" is an equivalence relation on `Ref`.

*Status:* **proven** from D3. `P` is a partition, so the relation it
induces is reflexive, symmetric and transitive. (Under P1 no stage can
assert a non-transitive relation.)

### P3. One place
Each class has exactly one model position and, per incident face, exactly
one uv position (D5). Every arc and arrangement vertex with identifier
`id(C)` on face `f` uses `uv(C, f)`.

*Enforced by:* runtime check K2. *Status:* **open** for the code; it is
partly implemented as a per-face uv table.

### P4. Honest grading
`grade(C) = Certified` only if every merge in `why(C)` was decided by an
exact predicate (P5). Any merge decided by a distance test is at most
`Snapped(eta)`, with the measured `eta` recorded.

*Status:* **sketch**. It holds by construction if merges are only performed
inside `T`'s builder, which records the rule (P1 is needed).

### P5. Exactness on planar input
Restrict to a straight edge and an exactly planar face, whose vertices are
exact doubles. Then:
- a seed is the line-plane intersection point (LPI) of the edge's line
  with the face's plane;
- a point on three faces is a three-plane intersection point (TPI).

Both have exact homogeneous coordinates that are polynomials in the input
doubles: LPI numerators of degree 4 over a denominator of degree 3; TPI
degree 7 over degree 6. Two such references are equal iff their
cross-multiplied coordinates agree. That is an exact sign test, decidable
with Shewchuk-style expansion arithmetic.

*Status:* **proven** for the predicate; this is standard (Attene 2020; Cherchi
et al. 2020). It is implemented: `truck_certified::formal::implicit`, with
`same_point` and `orient3d` on implicit points, plus falsification tests at
one ulp.

The pipeline uses it so far only to *refuse* merges of planar seeds that are
farther apart than rounding. The full use, where planar classes are exactly
the equality classes, is **open**.

### P6. Finiteness of decisions on planar input
For input made only of planar faces and straight edges, every topological
decision in R2–R6 (identity, crossing, side, incidence) is a function of the
signs of a finite set of polynomial predicates. These are orientation tests
on input vertices and on LPI/TPI points. Degenerate configurations are
exactly the zero signs, finitely many kinds, and a symbolic perturbation
(simulation of simplicity, Edelsbrunner and Mücke 1990) resolves all of
them consistently.

*Status:*
- For planar arrangements in general this is a **known result**.
- That *this pipeline's* decisions are such functions is **open**. It
  becomes true only when P1 holds and the arrangement uses exact predicates
  (audit gap G2).
- We have not written the reduction out for our stages.

### P7. Curved input
For faces that are not planar, the corresponding questions involve roots of
non-linear systems, tangential contact of varying order, and singular or
self-intersecting surfaces.

*Status:* **open.** We know of no result bounding the configuration space as
in P6.

Our proposed substitute is a *declared* finite set of graded predicates:
- an edge-surface root, with a containment certificate when available;
- a surface-surface curve branch point;
- a tangency test.

The claim would then be the weaker, code-level P1 for curved input: every
decision is a function of those predicates' graded outputs. That is a
property of the code, not of curved geometry.

### P8. Near-degenerate policy (the tolerance band)
Between rounding (`1e-6 mm`) and the policy tolerance (`tau = 0.1 mm`), there
is no mathematical fact to compute: two distinct points at 50 um are
distinct. Merging them is a **choice**, graded `Snapped(eta)`. The design
rule is:
- (a) merges are applied most certain first: all `Certified`, then all
  rounding-level, then by increasing `eta`;
- (b) for each incidence type (vertex-vertex, vertex-edge, vertex-face,
  edge-edge, edge-face, face-face, tangency) there is one declared policy
  (merge, or keep the sliver), applied only inside `T`'s builder.

*Status:*
- (a) is implemented, and measured to help (no regressions on 815 members,
  +2 constructed).
- (b) is **open**.
- One rule was tried and refuted: "two seeds joined by a traced arc are
  distinct". At 1.3 um the arc was an artefact and the ends had to merge;
  at 40-100 um the arcs were real and had to stay apart. Distance alone
  does not separate the cases.

### P9. Slit freedom (the main claim; conditional)
Assume:
- P1 and P3;
- every authored edge split is recorded by identifier, so that the faces on
  both sides of an authored edge split it at the same set of classes;
- the arrangement creates no vertex outside `T`.

Then no fragment boundary is a slit caused by identity disagreement.

*Status:* **sketch.**
- *Argument:* a slit of this kind is an authored edge split at class `C` on
  one face and not on the other (or at `C` vs `C'`, with `C != C'`, for one
  geometric point). Under the assumptions both faces' split sets are the
  same set of classes, read from `T`. So the boundary edges they produce
  have equal identifier sequences, and R6 pairs them.
- *Gaps in the argument:*
  - it does not cover slits from *geometric* errors (an arc missing on one
    face);
  - "every split is recorded by identifier" is itself an invariant of
    several passes that is not yet established.

## 5. Static enforcement: registry constraints

The four constraints are checked by the build gate:

- **C1. One authority.** For the identity form of the point entities
  (vertex, seed, arrangement vertex), exactly one item is tagged
  `authoritative`: the table.
- **C2. Derivation.** Every other item that carries a point identifier is
  tagged `derived, from = <the table>`. The data-flow checker verifies,
  intra-procedurally, that the value flows from a call that reads `T`.
- **C3. No minting.** Outside the table's builder, flag:
  - any construction of a point identifier;
  - any comparison of a distance with a tolerance whose result selects an
    identifier or merges two.
- **C4. Ratchet.** The current violations of C1–C3 are listed in a count
  file that may only decrease. The checker can therefore land before the
  code is fixed, and each fix removes entries.

*Limitations, for the auditor:*
- The checker is syntactic and intra-procedural, so code can evade it, for
  example by laundering a value through a helper of another module.
- Each rule ships with fixtures, including adversarial ones (shadowing,
  conditional reassignment, renamed helpers), that must fail.
- An earlier version of related rules was found to rely mostly on name
  heuristics. Each new rule is to be shown to fail on a deliberately broken
  input before it is trusted.

## 6. Runtime enforcement: invariant checks

Run on real inputs after each cover pass; they report the first pass that
breaks one.

- **K1.** Every identifier on every arc and arrangement vertex is `id(C)`
  for some class of `T`.
- **K2.** For every face `f` and class `C`, all occurrences of `id(C)` on `f`
  have the same uv, equal to `uv(C, f)` (P3).
- **K3.** Both copies of each arc (one per incident face) carry the same
  identifier sequence.
- **K4.** For every authored edge, the identifier sequence of its splits is
  equal on its two incident faces (P9's assumption).

## 7. Evidence to date

Measured on the 815-member F1 corpus, release build:

| Change | Members constructed | Regressions |
|---|---|---|
| Planar seeds merge only to rounding (P5 used to refuse merges) | 796 -> 797 | 0; volume self-consistency improved on 13 members, worse on 0 |
| Merges most certain first; one table for a fallback stage; arc truncation decided by identity | 797 -> 799 | 0; no volume changed |
| A rejected "distinct arc ends" rule | +2 / -1 | refuted (P8) |

The 69-row integration guard (whole assemblies) was unchanged in outcome
for both landed changes.

## 8. Questions for the auditor

1. Is P9's sketch complete for slits caused by identity disagreement? What
   other mechanisms produce unpaired boundary edges when P1 and P3 hold?
2. For P6, is there a standard reduction we should cite for *multi-stage*
   pipelines (seeds, then traced curves, then per-face arrangements)?
3. For curved input (P7), is a declared set of graded predicates the right
   framing, or is there a better-known approach, such as certified
   intersection with isolating intervals, or exact algebraic methods
   restricted to low degree?
4. For the tolerance band (P8), should near-degenerate merges be replaced
   entirely by keeping slivers and making the downstream stages exact, with
   an optional cleanup afterwards? Or is a per-incidence merge policy
   sound if it is applied once and transitively?
5. Can C1–C4 plus K1–K4 be expected to catch identity disagreement in
   practice, given the checker is intra-procedural? What would you add?

---

## 9. Revision 1, after external review (2026-11-16)

An external computational geometry review assessed this proposal: about 9/10
architecturally, with P9 at 6/10 as stated. The points below supersede the
corresponding parts of §§3–6. Each item records the change and its status.

**R1. Identity is separate from geometric realizability (supersedes D5).**
When two references on different carriers are merged under a snapping
policy, no single point need lie on both. "One `pos(C)` and its inverse on
every face" therefore hides a residual. A class `C` now has:
- **identity**: its membership, as in D3;
- **realizations**: for each incident face `f`, `uv(C, f)` with residual
  `r(C, f) = ||S_f(uv(C, f)) - pos(C)||`, or a containment certificate
  where one exists;
- **reconciliation evidence**: why treating these realizations as one
  topological vertex is permitted (policy, measured residuals).

For certified planar classes (P5) all realizations are one exact point and
`r = 0`.

**R2. A class-level geometric invariant.** P2 is algebraic only: it proves
the relation is an equivalence, not that a class means one place. A chain of
merges each within `tau` (0, 0.09, 0.18 mm with `tau = 0.1`) gives a class
wider than `tau`. Every class must satisfy
`diam(C) = max over p, q in C of ||p - q|| <= tau_C`, with `tau_C`
recorded, plus bounds on its maximum displacement and residuals (K5).
- *Measured 2026-11-16* on five members (corner_fl m003, drivetrain m012 and
  m017, suspension_front m000, power_unit m039): no class exceeds 0.1 mm.
- That is an observation, not a guarantee; the invariant enforces it.

**R3. A second authority: boundary subdivision (strengthens P9).** Shared
endpoint identities do not imply paired boundaries:
- one face may split an edge `(A,B),(B,C)` while the other uses `(A,C)`;
- two edges with the same endpoints may follow different curves;
- an edge may be claimed by the wrong number of fragments.

Each shared boundary support (an authored edge, or a trace curve) gets one
**authoritative ordered subdivision**: canonical vertices in order, the
edges between them, and incidence and orientation metadata. Every incident
face consumes it.

*Restated P9:*
- *Assume:*
  - every pair of fragments on opposite sides of a shared support consumes
    that support's authoritative subdivision;
  - R6 pairs corresponding, oppositely oriented edge uses.
- *Conclusion:* no unpaired boundary edge arises from disagreement in point
  identity or boundary subdivision.
- *Excluded:* missing intersections, wrong classification, invalid input.

*Status:* **sketch**, much nearer complete than the original P9.
Counterexample A is the observed drivetrain m017 slit shape (two copies of
one line split differently). That explains why identity work alone kept
leaving slits.

**R4. Lifecycle: freeze, then build.** The current pipeline builds the
table, then six cover passes re-decide identity (welds, snaps, unify). That
is exactly the stale-revision problem. The required order is:
1. discover references and constraints;
2. resolve identities and validate merges;
3. **freeze** the partition revision;
4. build the authoritative subdivisions;
5. arrange, classify and assemble.

A later discovery must invalidate the revision explicitly and recompute what
depends on it. No structure may silently survive an identity change (K8).
The weld, snap and unify passes become lookups or are retired.

**R5. Enforcement through types first.** An opaque `PointId` with a private
field, constructible only by the identity module, makes "identity created
outside the table" a compile error. The registry rules C1–C4 become a
supplementary audit. Known gaps remain: unsafe code, serialization, and
stale handles (K8).

**R6. Separate soundness from completeness (refines P6 and P7).**
- **P6a**, algebraic decidability: every local decision on non-degenerate
  planar input has an exact predicate. Supported by standard results.
- **P6b**, enumeration completeness: R2/R3 discovers every intersection and
  incidence the arrangement needs. Specific to this implementation; open.
- **P6c**, topological realization: arrangement and assembly consume those
  decisions consistently. Open; it depends on R3 and R4.
- Exact predicates do not prove that every needed predicate was evaluated.
  The R2 seed missing on a flush cap (drivetrain m017) is a completeness
  failure, not a soundness failure.
- Planar additions:
  - a construction contract: an LPI equality does not show both roots lie
    inside their trimmed entities;
  - undefined constructions (parallel, contained, non-unique) are separate
    verdicts, not negative answers;
  - the predicate closure R2–R6 needs: equality, sidedness, incidence,
    ordering along shared edges, overlap;
  - simulation of simplicity gives consistent tie-breaking, not CAD intent;
    deliberately coincident faces need explicit overlap handling.
- For curved input, each predicate returns `CertifiedYes`, `CertifiedNo`,
  `ApproximateWithBound` or `Unresolved`. Completeness is certified per
  search region or intersection component, not per root.

**R7. Merge acceptance needs topology checks (refines P8).** Distance is
shown not to be the deciding variable (§7: 1.3 um artefact vs 40–100 um real
arcs). A merge in the band is accepted only if it does not:
- collapse an edge that separates distinct cells;
- change cyclic order around a vertex;
- merge distinct intersection branches;
- change connectivity or incidence multiplicity;
- break a boundary subdivision.

The class records its diameter, maximum displacement, and constraints
discharged or violated, not only its weakest grade.

Default:
- exact construction: preserve topology (keep slivers), with optional
  certified simplification afterwards;
- inexact or incompatible input: an explicit reconciliation policy, with
  realizability and topology checks.

**R8. Additional runtime checks.**
- **K5:** every class within its declared diameter, displacement and
  residual bounds.
- **K6:** every shared support has one ordered subdivision, used by all
  incident faces.
- **K7:** every assembled edge has the right incidence multiplicity and
  opposite orientations.
- **K8:** every stored identifier and subdivision belongs to the current
  table revision.
- **K9:** every merge has a recorded rule and evidence, and no class's grade
  exceeds its evidence.

**R9. Evidence categories.** Evidence is reported in three categories:
- *construction success*;
- *internal consistency* (manifold, volume self-consistency,
  representation checks);
- *geometric correctness* (agreement with an independently justified
  Boolean result).

§7 supports the first two only. Acceptance experiment for R3 and R4:
reproduce the 13 um two-split slit, show which invariant (K4/K6) catches
it, then show it is structurally impossible under the subdivision
authority.

**Revised implementation order:**
1. Opaque `PointId` and freezing the table (R4, R5).
2. Runtime checks, with K5 and K6 first.
3. The boundary subdivision authority (R3).
4. Realizations with residuals (R1).
5. Registry rules C1–C4, supplementary.

---

## 10. Design: the boundary subdivision authority (R3), 2026-11-17

This is a design, not yet implemented. It is written after per-pass
patches failed to converge on power_unit m003 (patches v6/v7 in the
session work directory).

### 10.1 Observed failures it must cover

Each case is a stretch of curve shared by two faces, subdivided
differently on the two:

| Case | Where | What differs |
|---|---|---|
| Coplanar overlap outline | power_unit m003, faces 0:65 / 1:58 and three other pairs | Each face draws only the *other* face's edges as imprint chords and uses its own border for the rest, so the vertex lists along the shared outline differ (`seed0 -> 0x7c816..` vs `seed0 -> 0x8c`) |
| Cross-leaf edge-on-face | drivetrain m031, faces 6:344 / 11:60 | 6:344 has a two-point chord along leaf 6's edge; 11:60's border, which is the same stretch, is split at an arrangement vertex with no identity |
| Same-leaf shared edge | (K6 census: rare, m017 / m029) | Handled today by share_edge_splits |

### 10.2 Definitions

- **Support:** a geometric segment that at least two face boundaries or
  arcs run along. Kinds:
  - an authored edge of a leaf;
  - a stretch of one leaf's authored edge lying in another leaf's face
    (edge-on-face; it shows up as an edge chord or an imprint chord);
  - a traced curve (its two face copies).

  Supports are keyed by identity, not position. An authored-edge support
  is `(leaf, lo, hi)`. A guest-edge-on-host support is the guest edge's
  key plus the host face. A traced curve is its origin ordinal.
- **Subdivision of a support:** the ordered list of point identities on
  it, from end to end. Each identity is a class of the identity table or
  an in-plane crossing identity (v6), and is ordered by its parameter
  along the support, computed once from the canonical coordinate.

### 10.3 The rule

1. **Collect.** After every arc producer has run (trace, edge chords,
   imprint, spikes) and before the arrangement, gather every point every
   producer placed on each support. A point is on a support if it is a
   seed of that support's edge, or an in-plane crossing involving that
   edge, or a point whose canonical coordinate lies on the support's
   segment within rounding (S9a, 1e-6 mm).
2. **Order.** Sort each support's points by the parameter of their
   canonical coordinate. Ties within rounding are one identity (the table
   has already merged them, or the subdivision refuses with a typed
   error: never a silent merge).
3. **Impose.** Rebuild every arc copy and every face border segment that
   runs along a support from that support's subdivision. Each consumer
   inserts the missing points at its own uv: its chart segment
   interpolated by the canonical parameter for a border or a straight
   chord, the inverse projection for a curved arc copy.
4. **Freeze.** After step 3 no pass adds a point to a support (R4). A
   later pass that would split a support is a bug, caught by check K6
   (extended to every support kind, not only same-leaf edges).

### 10.4 What it proves (restated P9)

If every pair of fragments on opposite sides of a support consumes that
support's subdivision (step 3), and R6 pairs oppositely oriented edge
uses, then no unpaired boundary edge arises from point identity or from
subdivision. Still excluded:
- missing intersections (completeness, P6b; e.g. airbox's coincident
  boundary line);
- classification errors (R4).

### 10.5 Implementation plan

1. **K6 extended to all support kinds** (diagnostic first). It reports,
   per member, which supports disagree between their consumers.
   Acceptance: it flags the m003 outline and the m031 edge-on-face case.
2. **Support index.** Built from the identity table plus the
   producers' records. Each producer records which support each arc runs
   along (today it is lost: chord origins carry only the guest face, not
   the guest edge).
3. **Impose and freeze** as in 10.3, behind a switch.
4. **Test:**
   - a synthetic coplanar overlap fixture (two coplanar quads offset
     diagonally), whose outline must be identical on both;
   - then power_unit m003 and drivetrain m031;
   - then the full sweep and guard.
