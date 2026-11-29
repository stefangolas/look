# Step 3 plan: selection and analytic boundary rewriting

**Status:** proposal, 2026-11-29. Not started. Revision 2: the owner's
notes (2026-11-29) replace revision 1; §12 lists what was added to them and
what they corrected. Governing model: `SHARED_IDENTITY_MODEL.md`; authority
plan: `INCIDENCE_AUTHORITY_PLAN.md`.

## 1. Objective

Make edges and faces selectable on any realized solid (boolean, loft and
revolve results), and extend fillets and chamfers to those results wherever
the local support geometry admits an analytic construction.

- **Selection is a query over the shared identity authority.**
- **Feature construction is an atomic boundary rewrite of that authority.**

No secondary topology, geometric identity system or boolean-based
rediscovery of authored contacts is introduced.

## 2. Prerequisites (P0)

P2-P5 of the identity authority, verified rather than assumed:

- the incidence table is authoritative, default and frozen;
- curve, surface and vertex classes own their canonical geometry,
  restrictions, subdivisions and incidence;
- consumers read identity and sidedness decisions instead of recomputing
  them;
- the recipe manifest provides authored feature ids and replayable handles;
- a boundary replacement can be published as one validated revision (§7.6).

State at writing: the table runs in shadow mode; no revision transaction or
manifest type exists in code. Step 3 must not work around incomplete
coverage with an independent selection or realization path.

Two further prerequisites:
- **Render and facts from realize.** The GLB render and the facts path read
  recipes; a rewritten result has no recipe twin, so the render must
  tessellate the realized boundary (STEP2_PLAN §2).
- **Rewritten results as operands.** A rewritten revision must re-enter a
  later realize as a leaf boundary with its nets and classes intact.

## 3. Selection

Expose the frozen table through the existing selection vocabulary:
`edges()`, `faces()`, `vertices()`, incidence queries such as
`face.edges()`, `filter_by`, `sort_by`, `group_by`, and geometry type,
endpoints, centre, length, tangent and normal.

- Selectable entities are active topological restrictions of authoritative
  classes. A carrier with several disconnected surviving restrictions
  exposes distinct entities, with identities established by the authority.
- Canonical carriers, restriction maps and evidence are read from the table.
  Artificial subdivisions (chord stations) and parameterization seams are
  excluded from logical selection by their authoritative classification.
- Measurements run on the canonical carrier over its active domain. Exact
  representation and numerical measurement accuracy are distinct properties
  (a faceted measure must not be reported as the carrier's).
- Feature nodes record manifest-backed handles: authored edges by authored
  feature id; intersection edges by their surface classes, branch and active
  restriction. Handles resolve within the right revision. Replay resolves
  each handle unambiguously or refuses typed: no positional indices,
  midpoint ordering or proximity recovery.
- One cached authoritative realization serves every selection consumer
  through pyo3; primitives and non-primitives use the same interface.

## 4. Boundary rewrite

A blend feature maps a frozen revision `I_k -> I_{k+1}` for the selected edge
set `E` and size `s` (fillet radius or chamfer setback):

1. Realize the base once; resolve the selected handles.
2. Query support surfaces, active restrictions, sidedness and vertex
   incidence.
3. Determine the complete affected region, including terminal faces and
   adjoining selected edges.
4. Construct blend surfaces, contact curves and vertex treatments
   analytically.
5. Author new classes and their restriction maps; rebuild the affected
   support-face trims.
6. Validate the replacement (§7).
7. Publish one frozen revision, preserving unaffected identities.

The operation is atomic: a refusal leaves the original revision unchanged.
Contact curves are authored once and referenced by both the support face and
the blend face; every restriction satisfies the same-parameter invariant.
Temporary construction plans may reference authoritative identities but must
not establish an independent incidence authority.

## 5. Analytic blend construction

Dispatch on the current support geometry, regardless of whether the edge came
from a primitive or a boolean. The rolling-ball centre locus is
`Γ_r = S_{1,r} ∩ S_{2,r}` (signed offsets); the admitted cases have it in
closed form.

| Supports | Fillet | Chamfer | Construction |
|---|---|---|---|
| Two nonparallel planes | Cylinder | Plane | Extrude the section |
| Plane perpendicular to a cylinder axis | Torus | Cone (or planar degenerate) | Revolve the section |

Section construction is separate from transport: a circular section meeting
radius and tangency (fillet) or a linear section meeting the setback
(chamfer), transported by the existing extrusion and revolution
constructors. Convex and concave edges share the machinery; signed offsets
and the authority's material-side verdict choose the geometry. For a convex
planar corner of dihedral φ: setback `s = r cot(φ/2)`, centre distance
`d = r csc(φ/2)`, in one common section constructor. Reuse Step 2's
geometry, the prism and lathe constructors and the mathematics of
`rewrite.rs`; no parallel geometry for boolean, loft or revolve results.

## 6. End and vertex treatment

Selected edges form an incidence graph; vertex treatments are decided jointly
before authoring.

| Selected edges at a vertex | Treatment |
|---:|---|
| 1 | Terminal trim |
| 2 | Miter |
| 3 | Rolling-ball spherical corner |
| more than 3 | Refuse |

Closed circular edges are periodic (no terminal faces). Reuse Step 2:
oblique terminal planes by affine projection of rational control points,
equal-radius miters by nearest-side partition, rolling-ball corners by the
intersection of inward-offset planes, shared ellipses and circles authored
once. Step 2's cell decompositions give the intended geometry and the
analytical volume references; the rewrite authors only the surviving
boundary. Unequal radii, unsupported terminal stars and general setback
blends refuse typed.

## 7. Admissibility and validation

Before publication:
- contact curves and strips lie within their support domains;
- terminal and vertex treatments satisfy their assumptions;
- blend surfaces meet the radius, tangency or setback;
- new restriction maps satisfy the authority's invariants;
- new geometry does not meet unrelated faces or incompatible blend regions;
- the boundary is closed, oriented, embedded and manifold;
- unaffected identities and geometry are unchanged.

Use analytic conditions, domain containment and existing enclosure
predicates; expensive predicates only for unresolved interference
candidates. **Do not rediscover intended incidence; validate the absence of
unintended incidence.**

## 8. Deferred (refuse initially)

- Curved-edge chamfers without an established exact contact construction
  (the equal-setback contact curve on a curved face depends on the distance
  definition and is not a conic in general).
- Oblique plane–cylinder, general cylinder–cylinder and spline-support
  rolling-ball blends.
- Unequal-radius and unsupported setback corners.

Approximating a constrained rolling-ball spine (for example by biarcs) does
not preserve support contact: unlike approximating an authored sweep path,
it can invalidate the blend's incidence. A recorded same-parameter residual
or a FloatDecided grade alone is not enough; approximate blends need their
own admissibility contract (contact residual, radius error, tangency error,
topology preservation, interference) and must respect D9 when revisited.

## 9. Order

| Phase | Work |
|---|---|
| P0 | Verify and complete P2-P5; render from realize; rewritten results as operands |
| P1 | Selection and measurement as read-only authority queries |
| P2 | Atomic local boundary replacement on one convex straight-edge fillet |
| P3 | Planar fillets and chamfers, convex and concave, with terminal trims |
| P4 | Circular rims by exact revolution |
| P5 | Step 2 miters and spherical corners |
| P6 | Replay, correctness, corpus coverage, performance |

Each phase reuses the previous machinery; no feature-specific topology path.

## 10. Acceptance

Every admitted construction against independent analytical references and
OCCT; semantic disagreements are investigated, never resolved by changing the
reference. Tests: selection on primitives, boolean results, lofts and
revolves; disconnected restrictions, periodic edges, artificial
subdivisions; deterministic replay and typed refusal of ambiguous handles;
unaffected identities preserved across revisions; exact contact
restrictions, radius, tangency and setback; convex and concave material;
terminal trims, miters, spherical corners; oversized blends, interference,
unsupported configurations; atomic refusal without partial mutation; full
corpus regression against the baseline. The same local geometry reached by
different modelling histories must dispatch to the same constructor.

Measure wall time, base realization count, surface-intersection calls,
affected-region size and revision cost. A supported local rewrite never
invokes a general boolean to rediscover authored contacts.

## 11. Invariant

`Query(I) -> properties` and `Rewrite(I, feature) -> I'`. Queries read
established identities; rewrites establish new identities once and publish
them atomically; constructors supply analytic geometry and evidence.

## 12. Review log

| Change against revision 1 | Source |
|---|---|
| Whole structure (query/rewrite, atomic revisions, interference validation, active restrictions, periodic edges, joint vertex treatment, history-independence test) | Owner notes 2026-11-29 |
| Biarc-spine fillets withdrawn: a residual does not restore contact | Owner notes (corrects rev 1 §3) |
| Oblique chamfers withdrawn as "exact via conic contact curves" | Owner notes (corrects rev 1 §3) |
| Render and facts from realize; rewritten results as operands; P0 as verification with current state | Added in review |
