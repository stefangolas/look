# Step 3 plan: selection and analytic boundary rewriting

**Status:** Step 3 selection & analytic boundary rewriting landed on `session/cover-domain` (2026-11-30): P0c (`ResultTable`), P0d (`bd_realize_facts` + `bd_realize_glb`), P0e (`TreeNode::BlendRewrite` / `Recipe::BlendRewrite` re-entering Booleans), P1 (`bd_realize_edges`/`faces` + `door.py` selectors), P2–P5 (`blend_rewrite.rs`: planar convex/concave arbitrary-dihedral fillets & chamfers, all 4 perpendicular plane–cylinder rim cases, deg-1/2/3 joint vertices, §7 admissibility), verified 11/11 in `step3_selection_and_rewrite.rs` + 4/4 `sweep_row` pins. Deferred follow-ons (curved-support rolling-ball migration, curved 2-D offsets, guide-rail lofts, curved tangencies, general shelling) are specified in `docs/CONSTRUCTIVE_FEATURES_BUILD_SPEC.md`.
Contact rules remain on by default since 2026-11-30 (`LOOK_NO_RULED_TANGENCY=1` turns them off).
Revision 4 adds §14 (what f14d changed: tangent contact first in P0) and what is already built (§14.2). Revision 3 adds the reuse audit (§13). Revision 2: the owner's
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
| P0 | In this order: contact typing with tangent contacts (§14.1); grazing-intersection tracing (§14.1); a realized-facts entry (§14.1); verify and complete P2-P5; the persistent result-level table (§13.1); render from realize; rewritten results as operands |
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

## 13. Reuse audit (2026-11-29)

Read-only audit of the authority, rewrite, mesh, door and pyo3 code (three
parallel reads, key claims re-checked by hand; file:line references are at
the time of writing). "Reuse" names the code a phase builds on; "new" is what
does not exist.

### 13.1 Findings that change the plan

1. **The incidence table does not outlive R6.** It is built per evaluation,
   keyed by input-leaf edges (`EdgeKey{leaf, lo, hi}`), mutable
   (`EdgeLists::add_point`, `table_point_rules(&mut ..)`), unversioned, and
   dropped after assembly. R6 authors every result face with `net: None` and
   every edge carrier as `Line` (`nassemble.rs` `make_face_inputs`,
   `nary.rs::assembled_carriers`). The assembled `LeafBoundary` is a faceted
   vertex-loop boundary with no edge entity. Selection (§3) and the rewrite
   (§4) both need a **persistent result-level table**: vertex, edge and face
   classes with exact carriers and parameter domains, content-id provenance,
   a revision stamp, and a transactional replace. This is the largest new
   piece of Step 3.
2. **The table is already the default decider for I1, I2/I5 and I6**
   (`IdentityTable::build`, P2 table mode in `trace_reconcile.rs`).
   `LOOK_INCIDENCE_SHADOW` only prints censuses. Still re-deciding: I3
   sameness and part of I4 (`weld_triple_points_with`,
   `weld_coincident_arc_points`, `insert_arc_t_junctions` twice,
   `unify_coincident_shared_points`, `clamp_arc_points_onto_domain`). P0a is
   therefore small.
3. **Realize produces no render triangles.** `observe/mesh.rs` `Mesh` holds a
   triangle count and a watertight flag only. The GLB comes from recipe
   meshing (`bd_bridge/mesh.rs`, truck boolean + `robust_triangulation`).
4. **`rewrite.rs` is a reference, not a module.** About 1,500 of its 2,038
   lines are truck `Solid`/`Wire`/`EdgeID` glue; about 180 lines are portable
   geometry. Its envelope is convex, 90-degree, single-wire planar faces and
   z-axis outer rims; it matches edges by endpoint proximity (forbidden by
   §3).
5. **The CSG IR has no post-boolean feature node.** `Csg` is
   `Leaf | Op | Compound`, `Recipe` is `Solid | Filleted`; normalize N3
   accepts `Fillet{base: Part}` only.
6. **Recording.** `EdgeSelectorRow` is `deny_unknown_fields` with required
   `a`, `b`, so handles need a selector enum (old rows keep parsing). The
   recorder never realizes (`door._REALIZE = False`); corpus rows call
   `edges()` outside their `_safe` try blocks, so a realize-backed `edges()`
   must be lazy or answer empty on refusal, never raise.
7. **No surface-versus-surface interference predicate exists** (§7). The
   certified primitives (`enclosure::point_on_curve`, `curves_meet` on
   straight-uv side curves, `point_on_surface`, `FaceEncloser`) are the base
   for one.

### 13.2 Reuse map and measured estimate (new production lines)

| Phase | Reuse (what, where) | New | Lines |
|---|---|---|---:|
| P0a authority to default | `incidence.rs` EdgeCurve/FaceRegion/EdgeLists, `IdentityTable`, census tooling | Move I3/I4 into the table; delete the weld/T-junction/unify/clamp passes (1-2k lines rewired or deleted) | 300-600 |
| P0b recipe manifest | identity-table classes; R1 leaf builders as emitters | Manifest types, per-family emission, table consumption (not audited) | 500-1,200 |
| P0c persistent result table + revisions | `LeafBoundary::from_face_inputs` audit, `nassemble::homology_passes`, the seam-quotient transaction and rollback (`seam_quotient.rs::apply_seam_quotient`), net recovery in `realized_to_leaf_solid` | Result-level vertex/edge/face classes, exact carriers and domains carried through R6, content-id provenance (today `source_leaf` is an index), revision stamp, replace transaction | 1,500-2,500 |
| P0d render from realize | `nassemble::triangulate_leaf_face`, `carrier_bspline::RationalPatch::eval`, `glb_emit` | Faceted GLB of the realized boundary (~150); render quality: parameter-domain refinement by deflection, crack-free shared edges, normals (+350-550) | 150-700 |
| P0e results as operands | `LeafSolid::from_boundary`, `from_face_inputs` | `Csg`/`Recipe` variant carrying a boundary or a rewrite node, normalize N3 relaxed, content-id encoding, leaf dispatch | 200-300 |
| P1 selection | `_EdgeSelection` sort/group/extreme logic, `_safe` ladders, `realize_refusal_to_pyerr`, the `realize/mod.rs` memo | Realized edge/face provider and JSON adapter; selector ops on a `geom_type`/`direction` interface (Plane, position, SortBy, more GeomTypes, `face.edges()`); `bd_edges`/`bd_faces`; entity JSON; selector enum, serde, hash; handle resolution in replay | 800-1,250 |
| P2 rewrite engine | `from_face_inputs`, `AuthoredK` validate/euler, the seam-quotient transaction shape; `rewrite.rs` `Rebuild` as pattern | Face replacement and trim rebuild over the result table, index-based cut map, chord-station matching, atomic publish | 600-800 |
| P3 planar fillets and chamfers | `rewrite.rs` `cut_on_segment`/`trim_face`/`rolling_center` (~120, generalized to `s = r cot(φ/2)`), `conic_ruled_arc_net`, door `_cutter_profile` | Common section constructor, signed (concave) offsets, chamfer sections, terminal trims | about 400 |
| P4 rims | torus arithmetic from `fillet_circle_once` (~30), revolve and torus nets (`revolve_profile`, the tube leaf's `torus_band_net`) | Hole rims (`R + r`), placed axes, periodic edges | about 350 |
| P5 miters and corners | Step 2's door cell code (`_miter_junction`, `_corner_junction`, closed forms and the OCC grid as references), `triple_offset`, `corner_tangent`, `RationalNet::from_parts_with_pole` | Rust port authoring only the surviving boundary | about 500 |
| §7 admissibility | `enclosure.rs` predicates, `FaceEncloser`, `membership.rs`, `polyhedron_validate`, the `LeafBoundary` audit | Surface-versus-surface interference test on `FaceEncloser` | 300-600 |
| Door recording | `fillet()`/`_blend_by_cutters` flow, record-mode stubs | Fillet on non-part bases, a chamfer row, recorder stubs (Python 80-150); `Chamfer` node or verb with its match arms (Rust 150-250) | 230-400 |

**Total: about 5,800-9,600 new production lines**, plus tests at roughly a
third of that, offset by 1-2k lines deleted in P0a.

### 13.3 What the audit changes in the estimate

- The reuse is real but sits in **mathematics and validation**, not in
  modules: the certified predicates, the audit and transaction patterns, the
  nets, Step 2's cell math. About 600-900 lines carry over directly; the rest
  is pattern.
- P0a is smaller than first estimated; most consumers already read the
  table.
- The persistent result table (P0c) is larger and is the critical path: no
  selection or rewrite can be built on the authority without it.
- Render from realize is new work, not a configuration of existing code.
- P0b (manifest) was not audited; its range is the widest that remains.

## 14. What f14d changed (2026-11-29)

### 14.1 Findings and plan changes

f14d airframe refused at R3 with traces stopping at the step floor. Measured
(`LOOK_MARCH_FLOOR`): it was NOT tangent or grazing contact; every stop sat on
a crease inside one merged fuselage face (a ruled band whose stations change
parametric speed by different ratios at a knot), fixed in `ac00adc1`, after
which airframe passed R3 and refused at R4 (`SeedUncertified`). R4 now
reads the parameter trim of collapsed sides, and the full airframe constructs
with `LOOK_LOFT_APEX=1` (`f4353346`). The tangent case comes from the blends
this step builds, which are tangent to their supports by construction:

1. **Tangent contact first in P0.** A fillet is tangent to both supports
   along its contact curves. Today's door cutters are chorded and meet the
   faces at a small angle, which is why they survive later booleans. Exact
   blends introduce exact tangencies for booleans on rewritten results (P0e).
   P0 starts with contact typing in the incidence table: tangent contacts
   decided explicitly (a tangency solve: the surface equations plus
   `n1 x n2 = 0`, graded), membership not flipping across them
   (`SHARED_IDENTITY_MODEL.md` §5). Known-answer test: fillet a box edge,
   then cut through the fillet with a plane; the volume against the closed
   form. Until contact typing lands, exact blends do not enter later
   booleans (the chorded cutters stay the default there).

   The first known-answer fixture extrudes a square with one circular corner.
   Its prism leaf facets the arc, so it serves as the faceted control. A
   transverse plane halves its volume, a tangent plane leaves it whole,
   and a shallow plane removes the analytic circular segment within the
   faceting error.

   For the curved case, the incidence shadow pass solves the two quadratic
   plane equations at the ends of a ruled patch for a common double root.
   It checks both trims, the model gap and the cross product of the normals,
   then records the pair and sample as `FloatDecided`. The exact cylinder
   fixture records contact at a model gap below 2e-15. A 0.02-unit cut has
   no tangent record. A second contact angle and a rounded loft with a
   rational quadratic side show the same distinction.

   With the contact rules on (the default since 2026-11-30), the trace clips an affine contact ruling to
   both convex, hole-free trims and uses it as a non-crossing contact.
   A certified intersection graph takes precedence. A neighbouring planar
   face also treats its starts as touches when the shared authored rim edges
   identify them all with the same ruling end. This removes the false cap
   traces on the 45° cylinder and the open edges on the 38° cylinder. Both
   full rulings and a partial ruling preserve the analytic cylinder volume
   and produce zero invalid boundary edges. The 0.02-unit cut still follows
   the transverse path and matches the analytic circular-segment volume.
   General tangencies and trims outside this scope remain part of P0.
2. **Grazing-intersection tracing.** A corrector conditioned on the contact
   angle, or certified walking (the Krawczyk step of incidence P6), so
   transversal intersections at small angles trace instead of stalling.
   Needed by any boolean that later cuts a blend shallowly and by the
   deferred curved-support blends; it becomes a named P0 item, not P6
   performance.
3. **A realized-facts entry.** f14d empennage constructs but its volume
   cannot be compared with OCC (5.48154e9, 184 solids): `bd_realize` returns
   a witness only and the legacy facts path refuses the tree. §10's OCC
   acceptance needs volume, area and bbox of a realized result through pyo3
   (part of P0d).
4. **Local rewrites, measured support.** The f14d author records that each
   boolean tool forces a full classification of the 4,900-control-point skin
   (44 cutters ran over seven hours). §4's local rewrite (no boolean to
   rediscover authored contacts) is the design that avoids that cost.

### 14.2 Already built (2026-11-29)

| Step 3 need | Built | Where |
|---|---|---|
| Vertex cells (miters, rolling-ball corners) authored into one topology under construction keys, against closed forms and OCC | Step 2 composite cutters | door `_fillet_composites`; P5 ports it |
| Exact torus net (rim blends, P4) | `torus_band_net`: any section revolved by any angle | `realize/leaf/tube.rs` |
| A face side that is not a vertex pair: the rolling-ball sphere patch's pole, like the cone apex | `RationalNet` pole (`from_parts_with_pole`, `trim_uv`, `side_start_uv`, `reversed_loop`) | `boolean/nary.rs` |
| One decider for face sides, read by consumers (the P0a migration's shape) | `face_trim`, the tracer's side queries, R4 membership on pole faces | `float_cover/trim_domain.rs`, `float_trace.rs`, `float_cover/surface.rs`, `membership.rs`; remaining passes are the work list |
| Exact curve splitting at a parameter (contact points, sub-spans) | `CurveNet::eval`, `CurveNet::subspan` (rational de Casteljau) | `realize/leaf/loft.rs` |
| Robust recorded sections | ring chaining on exact coincidence (`f86d7bb2`); line-chord nets (`0de0da5d`) | door, `realize/leaf/loft_nets.rs` |
| Real-row harness and diagnostics | upstream row harness; `diag_uncarried_spline_faces`; `LOOK_MISSING_SEGMENT_TRACE` | scratchpad harness, `step2_composite_cutters` |

Effect on §13.2: P0 gains contact typing, grazing tracing and the facts
entry (estimate pending the airframe classification); part of P4 and P5 is
already written. The order changes more than the total: contact typing
comes before the result-level table, because without it every exact blend
fails the next boolean the way airframe does.

