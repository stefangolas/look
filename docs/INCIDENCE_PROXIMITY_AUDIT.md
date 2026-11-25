# Proximity audit: identity and incidence decided by distance

Status: **current**, 2026-11-25 (session 2i, after auth56). Read-only: nothing
here changes behaviour. Companion to `docs/INCIDENCE_RECORD_PLAN.md`.

## The rule each site is checked against

Every decision "these are one point" (identity) or "this point is on that
edge / face" (incidence) compares data of one of two kinds:

- **Exact data**: authored vertices, authored edges and faces evaluated on
  their own exact surfaces. Two such quantities that are equal by design
  agree to rounding (~1e-15 relative). Exact coincidence (1e-9 of scale) or
  a certified predicate is the right test.
- **Computed data**: Newton roots (seeds), march points, projections,
  overlay events. Two computed values of one geometric point agree only to
  the solver's accuracy (measured 4e-8 .. 3e-7 at |x| ~ 10-100 for two
  roots of one edge-edge crossing). Neither exact coincidence (splits real
  coincidences) nor the band alone (merges real near-misses) is right.
  Identity needs a **reason** (a shared construction: the same edge and
  root, a root at an edge end, a certified crossing of the exact edges) or
  a **certified error bound**.

Verdicts: **F** inconsistent now, fix; **R** computed data decided by raw
distance (risk of the m028 / auth54 kind); **OK**.

## Findings

### F: inconsistent after the record sweep

| site | decision | issue |
|---|---|---|
| `EdgeLists::build` (every list add) | a point within the band of an edge END is that vertex (dropped from the list) | the seed-to-vertex rename is exact-only; a seed 3e-6 from a vertex is neither renamed nor listed: its name is orphaned on the edge |
| `table_point_rules` rule A | an arc point within the band of exactly one corner is that vertex | same inconsistency with the exact rename |
| `identity_table::seed_vertex_renames` | exact-only | computed seed vs exact vertex: needs the construction reasons (vertex is an end of the seed's edge; vertex is a corner of the seed's other face), not exactness |

### R: computed data decided by raw distance

| site | data | test | consequence of error |
|---|---|---|---|
| `float_trace::edge_face_roots` (root acceptance) | edge point vs other surface | gap <= tau_in (0.1 mm) | a near miss up to 0.1 mm accepted as a crossing |
| `float_trace::interior_seeds` dedup | two interior seeds | 3D tau_in and uv 1e-6 | two closed loops within 0.1 mm seeded once |
| trace start "close to an existing closed loop" | start vs traced loop points | tau_in | a second loop within 0.1 mm never traced |
| trace free-seed dedup, chord-pair coincidence, deferred-singular coverage | two seeds | band | a near-miss pair treated as one point: the short curve between them is not produced |
| `match_exit_seed` own-pair match | exit vs seed | tau_in | (by reason: own-pair root; acceptable) |
| `float_cover::clip_and_join` | curve end vs face boundary | tau_in | an end 0.05 mm inside the face joined to the boundary |
| `float_cover::arc_covers_point` | point vs marched curve | tau_in | a distinct nearby curve considered covered |
| `fallback_end_edge_without_seed` | fallback end vs seed | tau_in | |
| `seed_groups_agree` | two seeds' uv on a face | 1e-6 uv | a uv tolerance as identity (parameterisation dependent) |
| `plane_consume` support / crossing claims | overlay events vs points | band | |
| `place_on_edge` | placements | quarter uv diagonal + band | |
| `face_arrangement` vertex merge, ring attachment, bridges | uv points | 1e-12 uv; bridges up to tube radius | merges by uv, not name |
| `nassemble` bad-vertex remap | assembly vertices | tau_in | repair on the failure path |

### OK

- Certified predicates (`enclosure.rs`) and their callers.
- Exact coincidence of exact data: cross-leaf authored-vertex classes;
  `add_point` / join of points already named by construction.
- Seed classes: same-edge-same-leaf roots (construction); corner / round
  merges by certified edge crossing (auth56).
- Run grading (`run_is_edge` + exact-geometry re-grade with certified ends).
- Numeric guards (Newton convergence, degenerate lengths) and membership
  classification (Boundary / Unresolved is a classification, not identity).

## Diagnostics gap

The invariant checks (I-1, I-2, I-4, I-5) catch disagreement between stages,
not a consistently wrong decision: splitting two roots of one crossing is
consistent and passed every check until a known-answer volume failed.

Proposed: every identity / incidence decision records its gap in predefined
bins, separately for merged and kept apart:

| bin | range (per unit of scale) |
|---|---|
| exact | <= 1e-9 |
| solver | 1e-9 .. 1e-6 |
| snapped | 1e-6 .. band |
| near | band .. tau_in |
| far | > tau_in |

A kept-apart count in the solver bin, or a merged count in the snapped bin
without a reason, flags the site before any refusal. Plus a per-member A/B
listing (`LOOK_LEGACY_INCIDENCE` vs record) of the names decided differently.

## Proposed order

1. The three F sites, together (they are one decision: "is this point the
   vertex"): by reason (root at the edge end, vertex a corner of the other
   face) or exact; the end exclusion and rule A read the same predicate.
2. The decision-histogram witness, so 3-4 are measured before and after.
3. R sites in the trace (root acceptance by certified point-on-surface;
   seed dedups by reason), then the cover's tau_in joins.
4. The arrangement (by name) last: largest change, no current refusal
   traced to it.
