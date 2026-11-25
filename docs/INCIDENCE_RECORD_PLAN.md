# Incidence record plan: incidence by provenance, not proximity

Status: **current**, written 2026-11-25 (session 2i). Phase 3 implemented
the same day (section 7 lists what was built, what changed from the design,
and what was deferred). Follows
`docs/INCIDENCE_RECONCILIATION_PLAN.md` (W1-W8, executed this session) and
`docs/INCIDENCE_DECISIONS.md` (X1 inventory). Phase 1 (audit) and Phase 2
(design) are in this document; Phases 3-4 (one implementation sweep, then one
build and guard) follow it.

## 1. The class of error

Every refusal traced in sessions 2h-2i reduces to one inference: **close
implies the same, or close implies incident.** Two points within the identity
band ε = 1e-6 x (1 + max|x|) (3.8e-3 mm at |x| ~ 3800) are made one name; a
point within ε of an edge is listed on that edge. It is wrong in thin geometry,
which these models have everywhere (fans into a vertex, near-miss edges, thin
wedges, sub-ε strips):

- drivetrain m028 (confirmed 2026-11-25, auth52): seed 0x59 is the root of edge
  0:25-31 against face 2:30 at t = 0.9797. The edge lists also put it on edges
  26-31, 27-31 and 28-31 (the fan into vertex 31) because it is within ε of
  them; faces 0:91-93 each bound by two of those edges place it twice: one
  name, two places, R3.
- near-miss edge-edge crossings (m028, 4 pairs at 0.8-3 um): the corner seed
  union merged two distinct points because each lay within ε of the other's
  edge.
- point unify at the band (auth46): renamed distinct points, 102 F1 refusals.

The reconciliation sweep (W1-W8) made the deciders agree on ONE measure (the
band). That removed disagreement but kept distance as the judge. This plan
changes the judge: **incidence and identity come from provenance (what
constructed the point) or from a certificate, never from closeness alone.**

The second half: when upstream stops collapsing thin geometry, downstream
must carry it. The exact-only border dropper (the policy-correct rule) fixes
corner m003 x2, power_unit m012/m013, suspension_rear m000/m001 and two grid
cases, and refuses drivetrain m022/m023 at R3 because the face arrangement
attaches the strip's ends to the boundary by uv distance (bridges, minted
local vertices), not by name.

## 2. Phase 1: audit of proximity decisions

Method: every comparison of a distance with ε, tau_in or a uv tolerance in
`truck-shapeops/src/boolean` outside tests, mapped to its function (script:
session scratchpad `sites.py`; 2026-11-25 tree), then read. Classes:

- **P (provenance available)**: the point's constructor already knows the
  answer (a seed knows its edge, parameter, face; a vertex its edges; an
  overlay node its support side; a trace exit the side it left through).
  Replace the distance test with the recorded fact.
- **C (certificate needed)**: no constructor knows; decide with a certified
  predicate (exact, separated, or unresolved).
- **R (reconciler, retire)**: exists only to repair disagreements the P/C
  rules prevent by construction. Delete after the census confirms.
- **K (keep)**: a numeric guard or a classification predicate, not identity
  or incidence.

### 2.1 Identity (Near => Same)

| site | today | class | target |
|---|---|---|---|
| `float_cover::seed_identities_with` Corner rule | each seed within ε of the other's edge (option 1: exact only, 2026-11-25) | P/C | same point iff both are roots of the SAME edge pair (edge-edge crossing found from both sides, certified by the edge-edge predicate) or exact |
| `seed_identities_with` SameEdgeOrVertex | same edge, same other leaf within tau_in; different edges at chart corners | P | same edge + same root parameter (dedup by t, exact); chart-corner seeds ARE the authored vertex (rename to the vertex class by construction) |
| `seed_identities_with` Round | any two seeds within ε (W2) | C | exact only |
| `identity_table` vertex classes | authored vertices of different leaves within ε | C | exact (station planes and mirrors are bit-exact by design); else two vertices |
| `identity_table::seed_vertex_renames` | seed within ε of a shared vertex | P | seed root at t = 0 or 1 of its edge, or exact |
| `EdgeLists::build` collisions | two names within ε on one list merge | P | two points on one edge with different root parameters stay distinct; merge only if exact |
| `EdgeLists::renamed` chain bound | refuses chains beyond ε | R | no chains once merges are exact |
| `float_trace::match_exit_seed` | own-pair seed within tau_in; cross-pair within ε (W1) | P | the exit's end is the root of (curve x the boundary side it crossed): solve that root, then it IS the seed of that edge with that parameter (exact t match) or a fresh name |
| `FallbackIds::end_identity` | seed within ε | P | as above |
| `table_point_rules` rule A | arc point within ε of exactly one corner -> vertex | P/C | an end whose root parameter is 0/1 is the vertex; else exact |
| `table_point_rules` rule C | misnamed boundary end | R | |
| `join_arc_ends_to_lists(_only)` | end within ε of a list point on its face's edge -> renamed | R | ends are named by their root at construction |
| `unify_coincident_shared_points` | exact (2026-11-25) | R | |
| `unify_face_placements` | moves a placement to another within ε | R | one placement per (name, face) by construction |
| `plane_consume` claims / `crossing_at` | within ε | P | overlay events carry (segment pair) or (support side, t) |
| `nassemble` weld | exact (W6) | K | |
| `nassemble` tau_in remap of bad vertices | repair | R | |

### 2.2 Incidence (Near => Incident)

| site | today | class | target |
|---|---|---|---|
| `EdgeLists::build` seeds | own edge + exact elsewhere (2026-11-25) | P | done |
| `EdgeLists::build` overlay nodes | support side + exact elsewhere (2026-11-25) | P | done |
| `EdgeLists::build` foreign vertices | any edge of another leaf within ε | C | certified point-on-curve; Snapped near-miss stays off the list |
| `vertices_on_other_leaves` | edge or face within ε | C | same predicate (curve), certified point-on-surface (face) |
| `table_point_rules` rule B | arc ends (and exact interior touches) within ε of an own edge -> listed | P | the end's exit side is known from the trace (the side the march crossed); list it there at its root parameter, nowhere else. **Today rule B re-adds the m028 fan point to 26-31 by proximity: the 2026-11-25 seed fix alone may not clear m028.** |
| `complete_foreign_runs` | partner-owned exact; third body within ε | C | `run_is_edge` Exact by certificate; Snapped keeps the traced run AND lists the run's points on the edge (so both sides agree) |
| `drop_border_arcs` | Exact only (W4, 2026-11-25) | C | as is, plus downstream support (2.3) |
| `place_on_edge` | uv quarter-diagonal + ε | P | placement by edge parameter from the record |
| `insert_named_on_edge`, `table_edge_chord`, `exact_curved_chord` | ε | P | read the list (record) |
| `trace_face_arcs` uv side tests (1e-9/1e-6/1e-4 uv) | uv distance | P | side index from the record |
| `membership` on-surface / coincident | ε | K | classification (Boundary/Unresolved), not identity |

### 2.3 Consumers

| site | today | class | target |
|---|---|---|---|
| `face_arrangement::build_dcel_with` ring attachment | end on the ring within 1e-12 uv, else BRIDGED to the nearest ring point up to the arc's tube radius | P | ends carry (side index, edge parameter) from the record; the ring is split at exactly those parameters; no bridges |
| `face_arrangement::vertex_index_in` | vertices merged by uv within 1e-12 | P | vertices by NAME; two names at one uv are two vertices joined by the zero-length relation the record states (or a refusal naming both) |
| R4 `nclassify` | T3 label propagation with conflict detection; rays only on contradiction; thin fragments (inradius < tau_in) voted by neighbours | K | already propagation-based; no X5 rewrite needed (correction to session 2i chat). Verify thin strips propagate without falling back |
| R6 `nassemble` | pairs by name, welds exact | K | |

## 3. Phase 2: design

### 3.1 The incidence record

One structure, built in R2/R3 before any arc is placed, read by every later
stage. For each named point:

```
NamedPoint {
    id,
    position: [f64; 3],                    // one model point
    provenance: Seed { edge, t, face } | Vertex { leaf, v }
              | OverlayNode { side, t } | ExitRoot { curve, side, t }
              | ArcInterior { arc, k },
    on_edges: Vec<(EdgeKey, t, Evidence)>, // every edge the point is ON
    on_faces: Vec<(FaceKey, uv, Evidence)>,// one uv per face (I-2 by type)
}
Evidence = Construction | Exact | Certified { bound } | Unresolved
```

Rules:
1. An incidence is recorded only with evidence. Construction: the
   constructor's own edge or face. Exact: on it to 1e-9 of scale. Certified:
   a predicate proved the gap is zero within its error bound.
2. **Unresolved is a recorded outcome**, counted and printed; it never
   becomes "on" or "off" silently. A refusal caused by one names it.
3. Two names are one point only by construction (same edge and same root
   parameter, a root at an edge end = that vertex, an edge-edge crossing
   certified from both sides) or exact coincidence. Everything else within
   ε is Snapped: two points, both kept.
4. `on_faces` holds one uv per face (I-2 by construction). A point ON two
   edges of one face is at their common vertex; otherwise the record refuses
   at build time with both edges named (the m028 shape can no longer reach
   R3 silently).

### 3.2 Certified predicates

- **Point on curve** (edge): projection plus an error bound from the curve's
  Bernstein/control-hull enclosure on the bracketing span. gap <= exact ->
  Exact; gap - bound > exact -> Off; otherwise refine (subdivide the span);
  after the refinement budget, Unresolved.
- **Edge-edge** (near-miss vs crossing): minimum distance of the two curves
  over enclosure pairs with subdivision (Bernstein box pruning). Proven > 0 ->
  separated (two points); proven contact within exact -> one crossing;
  else Unresolved. Newton convergence is not a certificate.
- **Point on surface**: as point on curve, on the patch's control net.
- Straight edges and planar faces use the exact planar path already in the
  kernel (identity-by-construction plan).

STATE booked items #3 (certified rejection before Newton) and #4 (membership
grade) are the same machinery; build it once here.

### 3.3 Producers

- **Trace exits** name their end by solving the root of (traced curve x the
  boundary side the march crossed), then matching that root to a seed of the
  same edge by parameter (exact). Replaces `match_exit_seed`'s distance
  windows, `end_identity`, rule C, the end-uv sync and the late join.
- **Seed classes** per 3.1 rule 3. The Corner rule becomes the certified
  edge-edge predicate.
- **Edge lists** are the record's `on_edges`, inverted: per edge, its points
  ordered by `t`. No collisions merge names; two points with different `t`
  are two list points even within ε.
- **Rule B** reads the exit side and root parameter; it no longer projects
  arc points onto every edge of the face.
- **Foreign runs**: Exact -> the run is the edge (collapse); Snapped -> the
  run stays traced AND its points are listed on the edge with their own
  names (both sides split at the same names, I-4).

### 3.4 Consumers

- **Face arrangement**: the ring is split at the record's list points for
  each side (by `t`); an arc end with an `on_edges` entry for one of the
  face's sides attaches at exactly that ring vertex (by name). No bridging.
  Vertices are identified by name; uv only embeds them. Two names at one uv
  are a recorded zero-length incidence or a named refusal.
- **R4**: unchanged (propagation). Add the check that thin fragments
  propagate without the ray fallback (witness the fallback rate on thin
  fragments).
- **R6**: by name; delete the tau_in remap.

### 3.5 Invariants (checked at every stage boundary, counted in G-WIT)

- I-1 a name's members are one point (exact, or by construction).
- I-2 one uv per (name, face) (by type in the record; checked on arcs).
- I-4 every copy of an arc carries the same names.
- I-5 every arc end on a face side has an `on_edges` entry for that side.
- I-6 no incidence without evidence; Unresolved counted.
- R4: no propagation contradiction on constructing members.

### 3.6 Predictions (to be checked against the Phase 4 census)

| member | today | expected after the sweep | by |
|---|---|---|---|
| drivetrain m028, m024, m029, m032 | R3 (two places) | construct | 3.1 rule 4, 3.3 lists/rule B (fan point on its own edge only) |
| drivetrain m022, m023 | R3 with exact border drop | construct | 3.4 attachment by name (no bridges) |
| corner m003 x2, power_unit m012/m013, suspension_rear m000/m001 | construct (exact border drop) | construct | unchanged |
| grid refusals (11) | | at least 2 fewer; any left name an Unresolved incidence or a stated gap | 3.2-3.4 |
| monocoque | 12.4-13.4 s, 6866 faces | same faces and volume | |

A refusal after the sweep that contradicts this table means the design is
wrong at the named rule; diagnose it against the prediction, not by switch
flipping.

## 4. Phase 3: implementation order (one sweep, `LOOK_LEGACY_INCIDENCE=1` restores the old path)

1. Certified predicates (3.2) with unit tests that prove each can return all
   three outcomes.
2. The record (3.1), built from seeds, vertices, overlay nodes; invariants
   I-1/I-6 checked at build.
3. Trace exit roots (3.3); seed classes; edge lists from the record.
4. Rule B / foreign runs / placements read the record.
5. Arrangement attachment and vertex identity by name (3.4).
6. Delete the R-class sites of section 2 (behind the legacy switch until the
   census confirms, then physically).

## 5. Phase 4: build and test once

fmt (touched files), check, unit suite, full guard (ladder, F1, grid,
hypercar), invariant table. Acceptance: F1 >= 805, grid >= 102, hypercar 13/13,
monocoque same faces and volume, zero I-2 on constructing members, every
refusal names an Unresolved incidence or a stated gap.

## 6. Open questions for the owner

- Certified predicates need an enclosure library for rational B-splines;
  `truck-certified` has interval pieces, and BG-ENC-005 (inari trig) is not
  available. Bernstein enclosures need no trig: proposed.
- Vertex classes across leaves by exact coincidence only (3.1 rule 3) may
  split vertices that today merge within ε on imported (non-constructed)
  geometry. F1/hypercar are constructed; the corpus is not. Measure before
  extending to STEP import.

## 7. Phase 3 as implemented (2026-11-25)

Built (one sweep, no intermediate builds):
- `boolean/enclosure.rs`: rational Bézier decomposition of a face, de
  Casteljau restriction to a uv rectangle, box of the projected control
  points (rational convex-hull property, positive weights required) with a
  rounding pad; branch-and-bound predicates `point_on_curve`,
  `curves_meet`, `point_on_surface` returning On / Off / Unresolved. Unit
  tests for each outcome.
- `EdgeCurve::certified_on`, `FaceRegion::certified_on_surface` (cached
  enclosers); `Evidence` {Construction, Certified, Legacy}; the edge lists
  record evidence per (edge, name) and count Unresolved candidates (I-6).
- Edge lists: seeds on their own edge by construction, elsewhere only by
  certificate; overlay nodes likewise; foreign vertices by certificate;
  named points within the band but not exact stay two list points;
  `add_point` refuses only the same name or an exact coincidence.
- Rule B: an arc point is on an edge when its uv lies on that edge's own
  side (construction) or by certificate. The join renames only on exact
  coincidence.
- Seed unions: Round and Corner merge only on exact coincidence. Seed at a
  shared vertex and cross-leaf vertex classes: exact.
- Runs: a run Snapped by its marched points is re-graded on exact geometry
  (the edge sampled and certified on the partner face); used by the border
  dropper and the partner-owned foreign-run branch.
- Check I-5 (`check.i5_end_unattached`) with a failability test.
- `LOOK_LEGACY_INCIDENCE=1` restores the band rules everywhere above.

Changed from the design, on evidence read before implementing:
- §3.4 arrangement: the m022/m023 logs show no bridges inserted; the
  failure is the border runs kept as Snapped strips whose marched points
  wobble across the side. Addressed by re-grading runs on exact geometry
  (above); the arrangement is unchanged.
- §2.3 R4: already classifies by propagation; no X5 rewrite.

Deferred, with reasons:
- §3.3 trace exits named by solving the exit root: a side-based exit rule
  tried earlier in the session broke edge chords that run into a corner;
  the exit-root design needs corner handling worked out first. W1's
  cross-pair band rule and rule C stay.
- Deleting the R-class reconcilers (rule C, joins, unify passes, rename
  chain bound, R6 remap): after a census shows them inert under the record.
- `curves_meet` is tested but not wired: seed classes decide edge-edge
  identity by exact coincidence of the two roots.
