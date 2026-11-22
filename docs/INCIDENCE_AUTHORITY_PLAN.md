# Incidence and membership as single authorities: plan

Status: **proposal, 2026-11-22**, for owner approval. It extends
`docs/IDENTITY_AUTHORITY_PROPOSITION.md`. That document made **point
identity** one authority (identity table, K1-K6X). Its revision-1 steps R3
(boundary subdivision) and R4 (freeze, then build) are only partly built.
This plan covers the two fact classes that still have no authority,
**curve incidence** and **membership**. Every hypercar body/glazing failure
of 2026-11-22 was in one of these two classes.

## 1. The problem, measured

Two read-only audits on 2026-11-22 inventoried every decision site. Their
reports are summarized here; the full tables are in the session record.

**Incidence.** The facts are:

| Code | Fact |
|---|---|
| I1 | A point or curve lies on authored edge E, at some parameter |
| I2 | An arc runs along a face's border, crosses its interior, or lies outside its trim |
| I3 | Two arcs are the same curve, or one is a piece of the other |
| I4 | A point lies on a face's surface and inside its trim |
| I5 | An arc is a face's own edge |
| I6 | Where an authored edge must be split |

These are decided in about 40 places. Each place uses one of five stand-ins
for the geometry:
- the exact surface on the edge's uv segment;
- the 3D chord between the edge's two vertices;
- sampled polylines at 1e-3 mm;
- marched trace points;
- topology only.

Split points (I6) come from seven independent producers. The 17 cover passes
then re-decide what earlier code decided:
- I1 is re-decided in passes 4, 5, 6, 7, 8, 11, 12, 14 and 17.
- I3 is re-decided in passes 3, 8, 13 and 16.
- I4 is re-decided in passes 9, 14 and 15.

The final arrangement uses a uv tolerance of 1e-12. So every upstream
disagreement must be snapped away exactly, which is why the repair passes
exist.

**Membership.** The facts are:

| Code | Fact |
|---|---|
| M1 | A point is inside, outside or on a leaf |
| M2 | A fragment is coincident with another leaf's face |
| M3 | Which leaf bit flips across a cell |
| M4 | How undecided bits are filled |

The same point is judged against four different geometries:
- corner-fan distance bands (1e-9 of the extent);
- 12x12 surface-mesh rays;
- fan-consensus rays;
- on-surface checks (fan first, exact only on a retry).

The bands disagree with each other:
- coincidence uses at least 1e-6 mm;
- rays use 1e-9 of the extent;
- the near-vote uses 1 mm.

Two conventions for which coincident copy to keep are opposite. One is
the signature side rule, which keeps the lower-index leaf's copy; the
other is `on_boundary_inside`, which uses `owner < other`. A second
oracle, `leaf_membership`, also disagrees with `point_in_solid`. The answer
depends on whether the facets-only first pass refused.

**Why the fixing stalled.** Each local fix guesses what other passes will
do. On 2026-11-22 the ends-only chord-on-border rule had two consequences:
- it wrongly dropped gridshell body_shell's inner rim;
- it rightly, by accident, dropped a curve on hypercar glazing.

Every local rewrite fixed one of these and broke the other.

**What already exists exactly** (the audits' list):

| Area | Exact pieces |
|---|---|
| Edge curve | One exact `CurveNet` per authored edge in R1 (`loft.rs` `SegmentNet`, `cap_edge`, `certify_edge_identity`). The face net restricted to the edge's uv segment (`eval_net`). E1 shows both faces of every edge give the same point at the same parameter (0 differ over 7,284 edges). |
| Point to edge | `side_param` and `closest_on_edge` (the same idea, duplicated). `edge_face_roots` gives exact seed parameters. |
| Surface and trim | `face_surface` (checked to 1e-12), `authored_loop_uv`, `realization::project_and_validate`, `solve_triple_point`. |
| Membership | `geomap::exact_parity` / `newton_ray_surface` (exact-surface ray parity, diagnostics only), `surface_distance_within`, `ray_cert` (certified ray crossings for planes and quadrics, not wired in), `surface_measure::invert` (the most robust inverter, private), the certified `Plane::side` / `orient2d`, `net_on_plane`. |
| Identity | `identity_table`, `Realizations`, `Plan.supports`. |

The work is mostly consolidation and routing, not new mathematics.

## 2. Canonical representation

**EdgeCurve**, keyed by `(leaf, lo, hi)`. It is built once, at R2 entry,
from R1's nets.
- The curve is the exact rational restriction of the face net to the edge's
  uv segment (a line for a straight carrier). Its parameter `t` runs from
  0 at `lo` to 1 at `hi`.
- E1 is asserted at build time: both incident faces must agree, or the
  edge refuses.
- Operations:
  - `eval(t)`;
  - `project(p) -> (t, gap_mm)`: one primitive replacing `side_param`,
    `closest_on_edge`, chord ratios and the 3D chord gates;
  - `uv_on(face, t)`: exact, because a face's side is a straight uv segment;
  - `is_straight`.

**FaceRegion**, one per authored face.
- Contents: the exact surface from `face_surface`, and the trim as the loop
  of its EdgeCurves.
- Each side is a straight segment in uv, so containment in the chart is an
  exact uv polygon test.
- Operations:
  - `project(p) -> (uv, gap_mm, in_trim)`, using the robust inverter from
    surface_measure;
  - `on_border(uv) -> Option<(edge, t)>`;
  - a plane certificate for planar faces (corners plus net on the plane).

**SupportPoint.** A point on a curve is named by `(support, parameter)`,
never by coordinates alone.
- A support is an EdgeCurve or a trace curve.
- This is the boundary-subdivision authority of the proposition (R3) given a
  concrete type.
- Every face incident to a support reads the same ordered list of
  SupportPoints. That is K6 by construction.

Every decision carries a grade (`Certified`, `Snapped{eta}`,
`FloatDecided`), as the build-first directive requires. Tolerances are in
millimetres and scaled by the model extent where the identity table already
does so; there are no bare uv tolerances.

## 3. The two authorities

**IncidenceTable** (new `incidence.rs`). It is built after the trace
(R3 step 1), before any cover pass. For every trace arc and every face the
arc touches, it decides once:
- the arc's points as SupportPoints;
- whether each run of the arc is on an edge (which edge, which t interval),
  in the face's interior, or outside its trim;
- whether two arcs are the same curve or one is a piece of the other;
- the split list of every authored edge, merging all seven producers.

The table is then **frozen** (proposition R4). Cover passes read it and do
not decide.

**Membership** (new `membership.rs`).
- `point_in_leaf(p, leaf) -> (verdict, grade)`:
  - an exact-surface ray parity: promote `exact_parity`, with planes and
    quadrics through `ray_cert`;
  - a boundary band measured on the TRUE surface (`FaceRegion.project`), so
    near-boundary points are refused honestly instead of guessed.
- `coincident(fragment, leaf) -> Option<orientation>`, from a FaceRegion
  plane certificate plus `FaceRegion.project` in-trim. It works for curved
  rims, and later for curved coincident faces.
- One convention for coincident copies.

Retired: fan bands, 12x12 mesh rays, fan consensus, skew rays,
`leaf_membership`, and the facets-first-then-exact retry.

## 4. Consumer migration

Every site in the audit tables is mapped to a query on an authority. These
are the ones that must change:

| Fact | Today's sites | Becomes |
|---|---|---|
| I1 | edge-chord merge ordering by 3D distance (FC:4978); the `snap_dangling_ends` 3D gate (FC:9760); `sync_arc_copies` chord placement (FC:8359); `along_support` / `subdivide` (plane_consume:816/904); `support_params` from samples (plane_consume:640); `border_chart_uv` | `EdgeCurve.project` / SupportPoint |
| I2 / I5 | topology-only `on_own_edge` (FC:3902); `on_own_curved_edge` on marched points; chord-on-border ends-only check (FC:5051); `exact_curved_chord` refusing non-square sides (FC:7064); `edge_side` / `border_both` on marched points | IncidenceTable runs |
| I3 | the retrace family (chord ratio 5e-2); `drop_coincident_runs`; `drop_duplicate_arcs` | IncidenceTable sameness |
| I4 / I6 | the seven split producers and passes 3–8, 11–12, 14–17 | lookups from the frozen table; each pass is deleted when it becomes a no-op |
| M1–M4 | every `point_in_solid` caller, `exact_coincident_leaves`, `sampled_coincident_leaves`, `fill_coincident_bits` | `membership.rs` |

**Shadow mode first.** Each authority first runs beside the existing code,
with a census of disagreements: the K-invariant style, deciding nothing.
A consumer switches only when its disagreements are explained.

## 5. Recipe-derived facts (owner decision)

Some facts are exact in the recipe and expensive or ambiguous to rediscover:
- lofts sharing station planes;
- identical sections;
- a half-loft lying on a full loft's band, which is gridshell
  `caps_subtract`, the coincident-curved class.

The booked constraint manifest (owner, 2026-11-16) would supply these to the
IncidenceTable as `Certified` facts. Geometric discovery remains for
everything else. **This needs the owner's go**; the plan works without it
except for coincident curved faces.

## 6. Verification

- **Known-answer grids.** gridshell (14 cases with exact surface volumes
  today, 13 ok) is expanded with the audit's missing cases:
  - an edge exactly on a cylinder;
  - mirrored spline halves;
  - offsets d = ±1e-3 and ±1e-1;
  - intersect modes;
  - non-square fan-diagonal sides;
  - arcs over 180 degrees and S-curves;
  - three leaves on one curve.

  It runs on every commit, together with the existing grids (grid,
  gridcaps, gridcaps3, gridcurved, known.py).
- **Corpus guard:** the F1 quickset, the 11 constructing hypercar rows plus
  glazing, the full F1 MEMALL at each milestone, and fresh-OCC fidelity per
  hypercar member.
- **Invariants:** K5–K9 from the proposition, plus:
  - I-K1: every arc's incidence is the same on all of its copies;
  - I-K2: every edge split list is consumed unchanged by all faces of the
    edge;
  - M-K1: two calls to the membership authority on the same point agree.
- **Types:** opaque `SupportPoint` and `PointId` handles, constructible only
  by the authorities (proposition R5). A consumer cannot decide incidence
  itself without a compile error.

## 7. Phases

| Phase | Work | Acceptance | Size |
|---|---|---|---|
| P0 | Commit the stable 2026-11-22 fixes; expand gridshell (section 6) | Grid rows in predefined bins, guard clean | 0.5 session |
| P1 | `EdgeCurve`, `FaceRegion`, `SupportPoint` and their primitives; no consumers | Unit tests against E1 and analytic circles; `project` agrees with `side_param` / `closest_on_edge` to 1e-9 mm | 1 session |
| P2 | IncidenceTable in shadow mode; then switch I1/I6 and I2/I5 consumers | Census of disagreements explained; gridshell body_shell/glazing-type cases pass **without** the opt-in border-chord rule; guard clean | 1.5 sessions |
| P3 | Membership authority in shadow mode; then switch; delete the fan, mesh and consensus paths | Same | 1 session |
| P4 | Freeze before cover; turn passes 3–17 into lookups or delete them | Each deleted pass shows zero census effect; guard clean | 1 session |
| P5 | Recipe constraints for lofts (if approved) | gridshell `caps_subtract` exact; body/glazing members match OCC within chord error | 0.5–1 session |
| P6 | Performance (the Krawczyk note in STATE) | — | — |

Total about 5–7 sessions. Each phase is independently mergeable behind the
guard. P2 and P3 are expected to unblock hypercar body and fix glazing's
windows; if they do not, the failing case becomes a new grid row first.

Performance should improve rather than regress:
- fewer passes;
- no re-marching;
- exact projections cached per (face, point);
- ray parity culled by face boxes, with certified planes.

## 8. Risks

- **Exact inversion cost and robustness on degenerate cap charts.** Use
  surface_measure's dense-sampled inverter; cache.
- **Shadow mode shows the old code was "right for the wrong reason" on
  F1 rows.** Explain each disagreement before switching; never loosen a gate.
- **Scope.** All of this is inside the IN_SESSION_EDITS scope (vendor/truck
  boolean, truck123d). The recipe manifest (P5) needs owner approval.
