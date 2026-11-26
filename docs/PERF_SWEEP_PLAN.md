# Performance sweep plan (2026-11-25)

Status: **current**. Owner asked for one audited sweep. Every item names the
measurement that justifies it, the mechanism, whether results stay
identical, and how it is checked. Measurements are release builds run alone
(`LOOK_STAGE_TIMING=1 LOOK_TABLE_TIMING=1`, `loop/scripts/session/work/funnel.py`).

## Where the time is (fix3 baseline, each row alone)

| set | total | largest funnels |
|---|---|---|
| hypercar body | 577 s | R3 arrangements 23%, cover main loop 15%, R4 conflict fallback 13%, weld 10%, drop runs 7% |
| hypercar heavy 4 | 892 s | arrangements 20%, cover main loop 13.5%, drop runs 9.5%, R4 conflict 9.2%, weld 9.1% |
| F1 top-20 | 260 s | R2 21.6%, trace root solves 15.5%, edge-list samples 13.3%, R4 seeds+on-surface 12%, overlay 6.6% |
| monocoque | 10.8 s | R2 26% (2.7 s of it unproven separations), R4 28%, R1 12% |

Body's arrangement (135.9 s): DCEL 76 s (timed sections 33.6 s, the rest ~42 s
around hole handling), lift 24.2 s, post-assembly 22.8 s.

## Already landed in this sweep's builds

| change | result |
|---|---|
| weld_coincident_arc_points: 3D grid instead of an x sweep (O(m^2) on constant-x planes) | body 60.1 -> 6.7 s, identical |
| drop_coincident_runs: id-set prefilter (O(A^2 L^2) -> O(A^2 L)) | body 42.8 -> 29.3 s, identical |
| edge-list samples on worker threads | identical; F1 effect to be measured |
| complete_foreign_runs: ordinal -> copies index (runs x arcs -> runs + arcs) | perf4, to be measured |
| n-ary sharing of R2-R4 across group members sharing >= 4 leaves | perf4, to be measured on body |
| hole_cuts edge grid | **reverted**: +10 s on brakes, 0 on body (long cuts cover the grid; the cost is elsewhere in hole handling) |

## Batch A: exact (results identical by construction)

A1. **R2 broadphase sort-and-sweep.** The candidate loop is a double loop over
every face pair of every leaf pair, O(sum Fi*Fj). Monocoque: 1.6 of R2's
2.05 s broadphase is this loop. Sweep along x over face boxes, then sort
candidates into the canonical (left leaf, left face, right leaf, right face)
order: same set, same order.

A2. **Cover `edge_points` section** (body 39.8 s):
- an edge -> faces adjacency per leaf (built once) replaces, for every
  listed edge, a scan of all the leaf's faces and their loops;
- the placement fallbacks are evaluated lazily: `on_segment.or(own).or(first)`
  computed all three (225 surface evaluations, an arc scan and an unhinted
  Newton) for every point; the chosen uv is the same;
- an id -> uv index per face for the hint lookup (was a scan of all arcs).

A3. **`face_surface` / `authored_loop_uv` memo** keyed by (leaf witness, face):
both are pure functions of the leaf and face; 20+ call sites rebuild the NURBS
and rerun the L1 identity check per call. Counter added to measure hits.

A4. **`drop_coincident_runs` id -> arcs index**: candidates for arc b are the
earlier arcs sharing >= 2 ids, found by counting hits in the index (rebuilt
when a cut changes the face's arc list), visited in ascending order; replaces
the remaining A^2 pair loop.

A5. **Node-level parallelism for group members**: members of a compound that
are not in a shared group are independent; realized on worker threads,
consumed in recorded order (SolidSet order unchanged). Audit first: thread-
local caches (membership region cache, witness capture) and the realize memo.

## Batch B: needs a decision or a measurement first

B1. **R2 unproven separation proofs** (owner decision open in STATE):
monocoque 2.73 s CPU on 3222 pairs, 0 verified. Options: skip the proof for
pairs the float trace handles anyway, or a cheap control-hull pre-test.
First verify whether R3 consumes R2's certified charts on the production path.

B2. **Certified exclusion before root solving**: m013 174,144 candidates, the
existing 3-level box screen rejects 41k (24%, 0 violations); 102k rootless
candidates survive and cost ~34 projections + solves each (73 s CPU). A
certified exclusion (control-hull / Bernstein subdivision, or a Lipschitz
bound on the distance along the edge with a global, not local, projection)
prunes them. A missed root is wrong topology: design note + known-answer
grid + full census before default-on.

B3. **Planar fast path**: exists behind `LOOK_PLANAR_PATH=1` (default off;
earlier correctness evaluation only). Measure its speed on m013 and the
monocoque with no build.

B4. **Hole handling** (~42 s on body): the perf4 `LOOK_DIAG` run records each
`hole_cuts` call (time, ring, outer, edges). Fix after reading those numbers.

B5. **R4 conflict fallback** (body 75 s, 17 of 26 nodes): a propagation parity
conflict across a trace 1-cell triggers reclassification of every fragment of
the leaf. Trace the defect with the decision log; the fix is correctness.

## Batch S2 (the next sweep; owner: one batch, not atomic fixes)

Status: S2-1, S2-2, S2-4 implemented in the working tree (unit suite 379
pass, 5 known failures); S2-3 hypothesis refuted, moved to the next batch; one build,
A/B set and census for the whole batch (perf2-perf5 + S2) before commit.
perf5 measured (each row alone, volumes identical): body 577 -> 291 s,
brakes 79 -> 36 s, m013 40 -> 29 s, monocoque 10.8 -> 9.3 s; F1 815/815
and hypercar 13/13 identical to perf2.

S2-1. **Co-occurrence n-ary sharing.** The shared R2-R4 pass over a group's
leaves refused at R3 on body (coincident boundaries between different
panels' regions, 24 OVERLAYCOINCIDENT) and cost ~21 s of R2 (379k pairs).
Only leaf pairs that co-occur in some member's function interact: a mask
from the members' leaf sets, applied to R2's candidates, every all-leaves
site in R3 (plane overlay, cross-leaf vertex classes, foreign-vertex
promotion, coplanar face pairs, edge lists), and R4 (bits of a
non-co-occurring leaf are don't-care: not propagated, not checked). The
per-member fallback stays. Until it lands, sharing is off by default.

S2-1 design. One process-wide mask "do leaves a and b interact", set by the
shared pass for its duration (shared groups run before the parallel
members, so one at a time) and read through `leaves_interact(a, b)`, true
outside a shared pass. Sites: (1) R2 candidate pairs - the R3 tracer takes
its face pairs and partner leaves from R2's contacts, so this also masks
the trace; (2) plane overlay coplanar groups; (3) `coplanar_face_pairs`;
(4) `vertices_on_other_leaves`; (5) `authored_vertex_classes`; (6) R4: a
bit of a leaf that does not interact with the fragment's owner is
don't-care (not propagated, not checked), filled with `false` for R5 - a
member's function never reads a leaf it does not contain, and the
fragments it selects belong to its own leaves, whose bits against its other
leaves are real.

S2-2. **R2 certification out of the construction path.** A certified chart
is not consumed by the float path (the pair is traced either way), so the
certification attempt is overhead at any success rate (monocoque 2.7 s
CPU, 0 of 3222; body shared pass 167 s CPU). Disproofs (Refused: keeps
faces out of the cover) stay inline. The attempt moves behind a switch for
an explicit certify-as-coverage pass (owner directive: build first,
certify as coverage).
Exact cut (`carrier_bspline::certify_intersection`): (1) the budgeted quick
separation stays (success = Refused); (2) the Newton search - up to 540
starts per pair; a found root already returns "certification deferred"
- and (3) the unbudgeted full separation proof run only when Newton finds
nothing are skipped: an unseparated pair goes to R3 as unresolved.
Trade-off: pairs only the full proof separated now mark their faces as
crossed (R3 finds no curve; some extra cover work). Default on;
`LOOK_R2_FULL_CONTACT=1` restores (1)-(3). The A/B set decides.

S2-3. **R4 propagation conflict** (body 75 s, 17 of 26 nodes): on leaf 1's
edge 711-712 a sag sample (t = 1/32) lies just before seed 0x1ef
(t = 0.0368); hypothesis: the sample-to-seed 1-cell is a run piece on one
face and not on the other. Confirm on faces 1:683 / 1:746, then fix how
samples outside a run's extent are treated.
**Refuted (dump on perf5, body):** both faces carry identical spikes at seed
0x1ef and sample 0xcc0138:2 (the edge is split the same on both sides), and
no traced arc on 1:683 / 1:746 reaches that stretch. The trace 1-cell lies
on leaf 0's faces (the seed's own edge 0:704-711; faces 0:736, 0:738,
0:745, 0:746) running along leaf 1's edge 711-712 (a coincident run).
Next: dump those leaf-0 faces. Moved to the next batch.

S2-4. **Arrangement remainder** (body: splits 22 s, lift 24 s,
post-assembly 23 s). Audited; all exact, implemented in the S2 tree:
- lift (`lift_float_leaves`, `lift_regular_leaves`): `dcel_edge_between`
  was a linear search over all edges per cell boundary step, O(E^2) per
  face (body's big face: ~57k lookups x 28.7k edges per build). Now an
  edge map built once (first index per unordered pair, as the scan found);
  `represented.contains` inside `arcs.any` is a hash set.
- every boundary test (`on_boundary`, `nearest_boundary_point`) scanned the
  whole trim ring: once per arc endpoint and per ring end in the build,
  once per DCEL vertex in post-assembly (big face ~28k x 10k), once per
  boundary trim entry in lift. Now `RingIndex`: a grid of ring segments
  answering exactly what the scan answers (smallest distance, lowest index
  on ties); rings under 64 segments keep the scan (no setup on small faces).
- the ring-end split loop tested every ring segment per end; now the
  segments within tolerance from the same index, ascending.
- not done: the second full DCEL build after hole cuts (insert the two
  cuts incrementally); only worth it if the big face still dominates.

S2-5. **Cover `trace_arcs` section** (body 33 s). Audited: the per-arc loop
calls `face_surface` for both faces of every arc, i.e. rebuilt two NURBS
surfaces and reran the L1 identity check per arc until the perf5 memo; no
superlinear loop otherwise. Re-measure on perf5 before adding anything.

## Batch S3 (audit 2026-11-25 evening; ranked against perf8's serial body run)

Rule for this batch (lessons of S1/S2: the hole_cuts grid and the
drop_coincident_runs id index both lost on input shapes not considered):
every item states its worst-case input and cost before it is written, and
the A/B set includes a small-face row (brakes) and a single-solid F1 row.

S3-1. **Edge-sample host pre-test** (m013: 4810 edges, 222,240 (edge, host)
pairs, ~46 hosts per edge, up to ~98; 86% of hosts get the 65-point run
scan; 10.5M of 14.6M inversion calls are rejected one sample at a time by
the host's padded control box; the slowest edges scan ~98 hosts and yield
0 samples). If the edge's bounding box misses the host's padded box, every
sample is rejected by that same box: skip the host. Exact. Worst case: an
edge whose box meets every host box (long diagonal edge) costs what it does
now plus one box test per host.

S3-2. **Chart samples per host face, once**: 289 surface evaluations per
(edge, host), ~64M on m013, rebuilt for the same face on every edge. Memo
per face region (content-keyed). Exact. Worst case: memory, 289 points per
face of the node.

S3-3. **Presearch nearest on the best axis or a 3D grid**: 51x51 grid per
face, sorted along x and searched outward; a constant-x face (stations,
mirror planes) makes every query a 2601-point scan. m013: 4.5M queries,
28.5 s CPU (~6.3 us each). Sort along the face's largest-extent axis
(trivial) or a 3D grid; both answer exactly what the scan answers (ties to
the lowest index). Worst case for the axis fix: a face extended equally in
all axes (no worse than today).

S3-4. **Shared R4 caches**: membership region cache and surface index are
thread-local; with member threads each worker rebuilds them (body R4 75 s
serial -> 148 s summed under 4 threads). A process-wide content-keyed cache
(Arc, read-mostly lock, same budget). Exact. Worst case: lock contention on
misses (rare after warm-up).

S3-5. **Arrangement segment pairs on the better axis**: `overlapping_pairs`
sweeps along x only; long near-horizontal segments overlap everything in x.
Sweep along the axis with the smaller total extent per face, or a 2D grid.
Exact (same pair set, sorted). Worst case: segments long in both axes.

S3-6. **Incremental cut insertion** (body's big face is built twice: before
and after its hole cuts): insert the two cut segments into the existing
DCEL. Only if perf8's serial run still shows the big face dominant.

S3-7. **R4 conflict** (S2-3, carried; also what refuses the masked shared
pass on body: T3 conflict, then 224 bits undecided). Dump of leaf 0's faces
(perf8, body, serial): all points on the plane x = -2400; on face 0:736 a
chain of traced arcs runs along leaf 1's edge 711-712 (coincident run):
0x1fc -> sample 1 -> seed 0x4c4 -> sample 2 -> seed 0x1ef; the conflict
cell is the last link (sample 2 at t = 1/32 -> seed 0x1ef at t = 0.0368).
Hypothesis 2: whether crossing a run piece flips leaf 1's bit is decided per
piece (between consecutive split points, sag samples included), from the
host chords' coverage (`edge_pairs` in the cover's edge_points section); a
coverage ending at sample 2 rather than at the transition seed 0x1ef flips
the last piece on leaf 0's face and not on leaf 1's. Check: log `edge_pairs`
/ `edge_hosts` for leaf 1 edge 711-712. Fix if confirmed: decide crossing
vs touching once per stretch between transition seeds; samples inherit.

S3-8. **Cover state (Batch C)**: design and staging; the systematic form of
S1/S2's per-pass indices (would have prevented the drop-runs regression).

## Batch S4 (2026-11-25 night: measure once, then one batch)

Measured on perf10 (body serial, sharing off, section timers):

- **R4 conflict, root cause (confirmed)**: `edge_hosts` kept ONE host leaf
  per authored edge E (last insert wins) while `edge_pairs` gathered the
  chord pairs of every host. Leaf 1's edge 711-712 lies on hosts of leaf 0
  (faces 733-744, 160 chords) and leaf 14 (face 25); leaf 14 came last, so
  all 128 trace cells on 1:683/1:746 were tagged host 14 and bit 14 flipped
  where bit 0 should. Fix: the host leaf is kept per chord pair (witness
  `cover.edge_pair_two_host_leaves` when one pair has two). perf11 body
  serial: direct_fallback lines 42 -> 10, "R4 until conflict_report"
  75 s -> 6 s, volume identical. One conflict left (leaves {0,2}); the
  shared pass still conflicts elsewhere (next: LOOK_T3_ALL on both).
- `foreign_runs:collect` 16.4 s: `on_edges` per arc point, every point asked
  twice (each trace arc has a copy per face). Memo per call (exact).
- `arcs:tail` 32.8 s of `main:trace_arcs` 34 s: the per-arc emission after
  the overlay; sub-ticks added (edge_side, both_border, edge_side_arc).
- `edge lists: other` 23-26 s is outside `EdgeLists::build`'s laps: its
  inputs (`runs_along_edges`, `run_hints`) project probes onto every edge
  of the arc's face. Now laps of their own; a probe outside the edge's
  certified box (memoized) skips the projection (exact: the box holds every
  point within the band).
- Rule B (`table_point_rules`, 15 s) and `join_arc_ends_to_lists` (4.8 s):
  every arc point x every edge of its face, two map lookups per pair before
  the box test. Per-face edge list plus `BoxGrid` (returns exactly the boxes
  a scan finds, in order; known-answer test against the scan).
- `drop_coincident_runs` (29-42 s): earlier-arc candidates from an id ->
  earlier-position index grown as `index` advances (a cut only edits at
  `index`, so earlier positions never move; same candidates, same order).
- R2 tests: the build-first deferral and the 2026-11-14 inline-verify gate
  are parameters of `certify_intersection_with`, so the full certifier keeps
  its tests. Pre-existing failures left: `step_import` (fixture path),
  `r3_to_r6_sources_never_dispatch...` (a `CarrierClass::Line` constructor
  in nsplit), `grade_census_keeps_float_decided...` (unpaired cells at HEAD).

## Batch S5 (2026-11-25 late; S4 committed as a4885f2b)

perf13 body serial 289 s. perf14 (measurement) split the two big unknowns:

- `arcs:endpoint_dup_check` 29.7 s = the whole of the arc loop: per arc,
  two full O(La x Lb) `chord_ratio`s against every kept arc with the same
  endpoint pair. The verdict is min(left, right) <= 0.05; a running max
  above the bound can stop (`chord_ratio_up_to`, same verdict and same
  reported ratio; tested against the full ratio on 3000 random cases).
- Arrangement split step: `overlapping_pairs` 17.0 s for 11.5M box pairs,
  while the 11.5M intersection tests take 77 ms. The pad was recomputed
  from 8 coordinates per comparison (twice); now each box's reach once,
  `BOX_PAD x (1 + max)` (bitwise the same pad). Counter `compared` (1D
  sweep steps) added to tell sweep overshoot from real pairs.
- R4 propagate: `blocked` looked up the 1-cell per bit; the mask lock was
  read per bit outside a shared pass. Both hoisted (same values).
- Counters for the next decision: R4SEEDS (seeds by disjoint box vs by
  `choose_seed` rays, and their ms), DCELSPLIT.
- R4 conflict 2:345 (bit 5): the fallback rays say face 345 has inside and
  outside cells for leaf 5 (fragments 1565/1567 in, 1566 out); finding the
  wrong flip needs a propagation trace, not the fallback's view.

## Batch S6 (S5 committed as 35209c9e; perf15 body serial 264 s)

perf15 counters: `overlapping_pairs` 4.8 s after S5 but 2.4e9 sweep steps
for 1.15e7 pairs; R4 seeds 16.4 s, all in 188 `choose_seed` searches (the
5024 disjoint-box seeds cost 7 ms); the retrace check still 29.6 s
(bounding did not move it, so its cost is comparisons that stay within
the bound for long stretches - counted now).

- `component_seed` projected EVERY fragment's sample onto the surface
  before sorting by inradius (which uses the polygon sample) and trying at
  most 16: only the tried ones are projected now (same order, same seeds).
- `run_hints`: the model points of an arc side only when an edge passes
  the three-probe test (the probes are the same evaluations).
- `overlapping_pairs_grid` (n >= 256, finite boxes): the sweep's stop per
  box is found exactly (the pair pad lies between the box's own pad and
  the largest pad, so only boxes starting in that sliver need the pair's
  pad), and a 2D grid supplies the candidates before the stop. Equal to
  the sweep on 40 adversarial random sets (test).
- Counters: RETRACECOST (comparisons, sum La x Lb, within bound), HINTCOST.

## Batch S7 (S6 committed as ba19419a; perf16 body serial 247 s)

perf16 counters: R4 seeds 16.4 -> 0.18 s; the retrace check makes 11,690
comparisons, 8,819 of them true duplicates (computed in full), sum
La x Lb = 8.0e9, so the cost is the per-point nearest-segment scan;
`run_hints` projects 3.3M points (14 s); the pair grid's remaining 4.6 s is
per-call setup over ~52k arrangements, not comparisons.

- `chunked_chord_ratio_up_to` (anchored > 64 points, finite): chunks of 32
  segments in order of their box's distance; the scan's pick is the
  lexicographic least (distance, index); a chunk is passed over only when
  its box is farther than the best by 1e-9 x (1 + coordinate scale), far
  above the rounding of either distance. Bitwise equal to the scan on 200
  cases x 3 bounds (exact duplicates, zero-length segments, zig-zags).
- `golden_section` helper at all five golden-section loops (projection,
  float_cover's 80/90-step searches): a probe bitwise equal to one of the
  previous step's two (35% measured in a float simulation) reuses its
  value; bitwise the same interval (test, 2000 cases incl. plateaus).

## Batch S8: parallel scaling (S7 committed as 4eb45fa4)

perf17: body serial 217 s, but the default run (4 member threads) stays at
~105 s. The row is 26 independent members (R0 flattens each chain to one
n-ary node; 16 of them 10-18 s), so the ideal at 4 threads is ~55 s.
Measured scaling: 1 -> 216 s, 2 -> 126, 4 -> 105, 6 -> 101, 8 -> 102:
worse than a fixed serial fraction, i.e. contention on shared state.

Shared state on the hot paths, all made lock-free without changing a value:
- witness events: one global Mutex + two BTreeMap lookups per event (tens
  of millions per row). Now one AtomicU64 shard per (site, what) per
  thread; snapshot sums the shards, reset zeroes them (same counts).
- diag::on/face/number: a global Mutex per query and a Vec clone. Now a
  per-thread copy of the process cache (Arc).
- 139 `std::env::var_os("LOOK_*").is_some()/is_none()` reads in the boolean
  module (on Windows each takes the process PEB lock) route through the
  cached diag lookup (no test sets one of them at runtime; LOOK_TRACE,
  which truck123d tests toggle, is left alone).
- face_surface / authored_loop_uv / membership regions: per-thread front
  caches over the global memo (immutable values keyed by content; regions
  keep the face budget per thread).

## Body row: reuse like build123d (2026-11-26)

### Measured
- OCCT (build123d 0.11.1, one thread): body 27.1 s as written (smooth
  lofts), **9.7 s with ruled lofts** (our geometry). Ours (perf18): 215 s
  serial, 104 s at 4 member threads. Volumes: ours 290,014,149, OCC ruled
  294,439,980 (-1.5%, an open fidelity question; OCC is non-additive here).
- Why: `lib/body.py` builds `skin` once (shell minus cutters) and makes 16
  panels as `skin & region`. The exported tree inlines `skin` per panel and
  R0 flattens each panel into one 18-leaf n-ary node, so we build the shell
  16 times: 330 leaf uses / 58 distinct; 2,639 leaf pairs / 532 distinct;
  192 of 304 boolean ops lie in subtrees repeated across members. Same
  pattern: aero 39/62, glazing 23/36, hinge 6/6; other rows none.
- Region of interest census (perf19): member_k's result lies inside its
  box; faces whose certified box misses the region bound none of it.
  74,096 faces over the 26 members, 49,073 prunable before counting the
  shell's own faces; with them (estimated from the inner shell's rate)
  ~19% of faces survive overall and ~7.6% in the 16 panel members.
- Face fast path: faces with no arcs already skip the DCEL. The ~52k DCEL
  calls are faces with arcs; the suspected waste is spike-only faces (every
  arc a two-point spike from an edge split). Counter ARRCAT added.

### Lever A: materialization (shared prefix, build123d's model)
Verified: `Realized` holds `assembled: Option<LeafBoundary>`, but R6 mints
faces with `LeafBoundary::from_parts` (no nets) and `assembled_carriers`
tags every edge Line, so a realized result is all net-less faces at level 2.
1. IR (~200 LOC): `Csg::Shared { id, inner }` emitted by R0 for a Boolean
   subtree repeated across members (content hash, identical placement); N1
   flattens below it, never across it.
2. Driver (~80 LOC): `collect_uninterned` arm realizes `inner` through
   `realize_csg` (memo hit after the first member) and injects the result
   as a leaf (witness derived from the subtree NodeId); falls back to
   flattening when the conversion refuses.
3. R6 emits leaf-grade faces (~400 LOC): carry each fragment vertex's uv
   on its source face through lift -> FragmentGeometry -> R6; emit the
   source face's net with `loop_uv` (polyline trims in uv, Line carriers);
   holes bridged (one loop per face). Risk: vertex count, seams.
4. Grades (~150 LOC): per face/edge/vertex grades on the leaf; level-2
   consumers take the minimum instead of assuming Certified.
5. Validation: shared vs flat on a panel fixture and on body/aero/glazing
   (volume, census, V6).

### Lever B: region of interest (per member)
Prune faces certified disjoint from the region implied by the Boolean
function (`BoolFn::implied_vars`), before R2. R4 must seed the remaining
regions (the disjoint-box seed scan covers most). Measure the corrected
census first (perf20).

### Lever C: spike-only face fast path
If ARRCAT shows spike-only faces are a large share: emit one cell (the
authored loop with the edge points inserted by edge parameter, ids from the
arc records, retag as `remap_float_cell` does) instead of the DCEL. A/B by
fragment ids, loops and R4 signatures.

## Batch C: one cover state with maintained indices (after this sweep)

The cover's global state is `BTreeMap<(leaf, face), Vec<FaceArc>>`; most
passes either scan it or build a private index and discard it (foreign runs:
ordinal scan; edge_points: face scan per edge; drop runs: earlier-arc scan;
the edge-point hint: arc scan per id; weld, triple weld, T-junctions and
unify: one point grid each). One `CoverState` owning the arcs plus indices
kept current as passes mutate it - id -> occurrences, ordinal -> copies,
authored edge -> faces, one 3D point grid, per-face arc boxes - lets passes
query instead of scan. Ordered maps only where iteration order decides a
result; hash lookups elsewhere. The incidence authority answers from the
same state. Lands with the pass consolidation in the cleanup phase.

## Measured in this sweep

- hole_cuts on body: 4 calls of a 2832-vertex hole in a 10155-vertex face
  (28,738 edges), ~10 s each (39.6 s): the cost was forming and sorting the
  28.8M (hole, outer) candidate pairs plus a linear `ring.contains` per pair.
  Fixed by a banded grid search in the same key order (exact).

## Deferred, with reasons

- **Rigid-motion instancing**: no boolean subtree repeats with only a
  different placement within any row (F1: 121 placed, 0 repeated; hypercar:
  a few, 0 repeated). Repeats (F1 corners, mirrored body panels) differ in
  leaf placements or are separate rows. Needs leaf-level rigid matching.
- **Region of interest for big operands**: counters first (cost of untouched
  faces per stage).

## Check for every batch

A/B set run alone against the previous build: hypercar body, brakes, F1
drivetrain m013, monocoque. Then the F1 census (outcomes, volumes, hashes)
and the hypercar comparison. A slower row in the A/B set blocks the batch
until explained.
