# WORK PACKET LP-GATE-DIAG-1 — the pair-ledger + filter/fan-out/memo/region instrument that adjudicates what the gate cascade actually is

Status: **READY** (authored 2026-09-27 at HEAD 8f2e8551; registry row not yet
inserted — insert at book time, re-derive anchors at the then-HEAD). Class:
diagnosis (LP-RATFLUX-DIAG-1 precedent — the deliverable is a measured
attribution, recorded, never tuned).

## Question this packet answers (one sentence)

Is the 162s gate cascade (233 candidate pairs → 2.38M `ranges_separate` calls,
151,725 face-interval nodes, 130.6s dovetail) driven by a FEW hard pairs
(provenance/tangency routing is the main project) or spread evenly (the
mechanical filters — arithmetic, fan-out, memoization — are the main
project), and how far would 8,678 witness calls actually fall under
region merging?

## Background (substrate audit, 2026-09-27 — nothing here needs new machinery)

What already exists in `truck123d/src/bd_bridge.rs` (line numbers at HEAD
8f2e8551, re-derive before dispatch):

- **Per-pair ordered flush:** `run_pair_census` (20719) — E5's streaming
  in-candidate-order flush of per-pair census deltas + `LOOK_TRACE` lines.
  The kill-blindness fix (2026-09-19) is already paid. Any per-pair ledger
  line rides this pipe for free.
- **The pair body:** `pair_projection_census_body` (22536) — hull gate with
  per-depth histogram (`hull_sep_depths`), transversal verdict
  (`CandidateSsiVerdict`), sign-certificate closure (LP-L3-SIGN-TEST),
  per-leaf seed accounting, `face_memo_hits/misses` with the
  `format_face_memo_diag` line (19989), and the full stage timer set
  (LP-DIAG-1/DIAG-5). Per-pair totals exist for seed/tube/projection/stitch
  walls; a per-pair TOTAL wall does not (add one additive field — `started`
  is already a parameter).
- **The filter itself:** `ranges_separate` (16574) and its ranged variant
  (16596) ARE the control-point-hull test; the frontier
  (`cover_boxes_frontier_with_counts`, 16799) already computes the p-side
  range once per cell and returns `eval_counts` per opposing index. The hull
  is not missing — what is missing is the hit-rate measurement (at what depth
  the hull settles each consultation) and the fan-out histogram.
- **Restriction accounting:** `restriction_ns` is already split from the
  comparison inside `ranges_separate` (16584). Origin accounting
  (parent-cache vs fresh de Casteljau) is not.
- **Face memo:** LP-W3-FACE-MEMO landed hits/misses per pair. The
  distinct-to-total ratio IS derivable (`misses/(hits+misses)`); a face B&B
  DEPTH histogram is not (the hull-gate analog `hull_sep_depths` is the
  template).
- **Region machinery:** `dyadic_edge_adjacent` (17788) +
  `clear_region_components` (17812) + `witness_clear_region_flux` (17856)
  landed in A2. The component count of the cover partition is computable
  today; the seam-merged (cross-patch) variant is NOT (funnel rows are
  anonymous — the PROV-1 gap), so it must be approximated diag-only.
- **The E.2 merge** (`merge_partial_envelopes`, A4W) is irrelevant here — no
  summation order question arises; every field is a counter or a timer.

This packet is a diagnosis PRECEDING the booked LP-GATE-S1 fix packet
(the process correction: no fix dispatch while the target stage is merely
suspected — S1's premise is currently theory, not measurement).

## Design (pre-made, five instruments, all additive and inert)

### Instrument 1 — the per-pair ledger

One new `LOOK_TRACE` line per candidate pair, emitted through the existing
`run_pair_census` flush (candidate order, byte-exact):

```
pair_ledger candidate=<i> a_row=<r> b_row=<r> verdict=<v> pair_wall_us=<w> \
  cells=<n> face_nodes=<f> dovetail_us=<d> net_gap=<g>
```

- `verdict` ∈ `hull_excluded | sign_closed | disjoint | transversal |
  refused:<code>` — all already decided in the body; this only names them.
- `pair_wall_us` — NEW additive `PairProjectionCensus` field
  (`u64`, `+=` fold), captured in the body from the existing `started`.
- `cells` — the pair's own delta: `seed_leaf_boxes` + carrier cells
  (`cells_loop_free_pruned`) + `fragments`.
- `face_nodes`, `dovetail_us` — existing per-pair delta fields.
- `net_gap` — NEW `min_control_net_gap(p, q)`: minimum Euclidean distance
  over control-point pairs of the two cleared control nets (`build_pair_net`
  / the E2(4) cleared net is already built once per pair as `gnet`; reuse
  it — do not rebuild). HONEST LABEL: a control-net gap is an UPPER BOUND on
  surface distance, so near-zero flags a coincidence/seam SUSPECT, it never
  certifies one; large gap with a non-transversal verdict is the tangency
  signature instead. `INFINITY` when nets are unavailable (non-bicubic /
  non-positive-weight); MIN-accumulate with the infinity sentinel preserved
  (the `rank_floor_minimum` fold rule — NOT additive).
- The results artifact sorts the ledger by `pair_wall_us` DESCENDING in the
  summarizer; the binary itself never reorders (the byte-exact contract).

### Instrument 2 — the filter hit rate

Two counters, no filter implementation:

- **Hull-settled depth (the `ranges_separate` question):** in
  `q_has_contact_ranged`, record per consultation whether the hull test
  settled at depth 0 (no descent), at depth k, or at the cap. New additive
  `Phase0Census` fields: `hull_settled_depth0`, `hull_descended`,
  (`separation_cap_hits` already exists). The control-point hull ALONE
  deciding a call == depth 0. Emitted as census-summary fields, plus one
  `filter_diag` line per kept patch summarizing the rates.
- **f64 shadow sign (the γₙ question):** at the sign decisions the
  LP-RATFLUX-DIAG-1 stage trace already instruments (`cell_flux_stage_trace`
  hook), shadow-evaluate the same numerator sign in plain f64 with the
  static rounding bound γₙ = n·u/(1−n·u) (n = the degree, u = unit roundoff)
  and compare against the certified verdict. New additive counters:
  `f64_sign_agree`, `f64_sign_disagree`, `f64_sign_indeterminate` (within
  γₙ of zero). The shadow path is NEVER consumed by any verdict — it runs
  alongside and dies.

### Instrument 3 — restriction origin + call fan-out

- **Origin:** per `ranges_separate_ranged` call, one bit from the caller:
  was the q-side net produced by subdividing an already-restricted parent
  (incremental de Casteljau in place) or freshly restricted from the root
  net? Additive counters `restriction_from_parent` /
  `restriction_from_root`. This answers "is incremental de Casteljau already
  in place" with a number instead of a guess (the A1 frontier p-side-once
  optimization is the existing half-answer).
- **Fan-out histogram:** `cover_boxes_frontier_with_counts` already returns
  `eval_counts` per opposing index; aggregate per cover cell into buckets
  {1, 2–4, 5–16, 17–64, >64} plus the max, and record `m` (the number of
  opposing rows) alongside. New additive `Phase0Census` field
  `range_calls_per_cell_hist: BTreeMap<&'static str, usize>` merged by
  BTreeMap-extend (the `seed_codes` fold rule). One `fanout_diag` line per
  kept patch.

### Instrument 4 — face duplication ceiling

- The distinct-to-total ratio is already measurable:
  `face_memo_misses/(face_memo_hits+face_memo_misses)` — emit it in the
  summarizer as the memoization speedup CEILING (the ratio is the ceiling,
  not a prediction; the tube addendum demoted FACE-MEMO, this re-adjudicates
  the demotion with data).
- NEW: face B&B depth histogram `face_depth_hist: BTreeMap<u32, usize>`
  (the `hull_sep_depths` template, same fold rule) + `face_max_depth`.
  Deep trees concentrated on a few faces point at tangency, not per-node
  cost — cross-check with Instrument 1's `net_gap`.

### Instrument 5 — region counts (the witness prediction)

After the cover partition of each kept patch, run the LANDED
`clear_region_components` and emit one line:

```
region_diag patch=<k> cover_cells=<n> m=<opposing_rows> \
  components_seamed=<c1> components_merged=<c2> witnesses_now=<8678>
```

- `components_seamed` = the landed component count (seams are boundaries;
  same-patch dyadic edge adjacency only — the recorded A2 degradation).
- `components_merged` = DIAG-ONLY approximation: additionally join cover
  cells across the pair whose image control hulls touch (control-range
  overlap on all three axes). This is an approximation, never a
  certificate — cross-patch seam identity is exactly the PROV-1 substrate
  that does not exist yet, and this instrument must NOT be readable as
  implementing it.
- `witnesses_now − components_seamed` is the A2-reachable win;
  `components_seamed − components_merged` sizes what PROV-1/COMPOSE-2 could
  buy. These are the two numbers COMPOSE-1's rescope was missing.

## Decision rules (the falsifiers, all census-summary fields)

- **F1 (the main project):** sort the ledger by `pair_wall_us`. If the
  non-transversal pairs hold the decisive share of summed wall and cells
  (top decile ≥ 50%), provenance/tangency routing IS the main project —
  sequence PROV-1/COMPOSE-1 ahead of GATE-S1. If time is spread evenly, it
  is not, and Instruments 3/4 (GATE-S1 mechanicals) take priority. A
  near-zero `net_gap` on a non-transversal pair is a coincident/seam-pair
  finding — record the pair ids as PROV-1 evidence (R1–R5 addendum).
- **F2 (filtered arithmetic):** hull-settled-at-depth-0 rate ≥ 95% → the
  filtered route delivers, S1 mechanicals proceed as booked. ≤ 70% → the
  calls are genuinely near-degenerate — the problem is pair content, back
  to F1's ledger (and expect the tangency signature in Instrument 4).
- **F3 (dual-tree traversal):** fan-out clustered near m → the dual-tree
  traversal / cell-level candidate bitsets (GATE-S1 §11) are worth building.
  A few cells holding most calls → those cells are near a tangency;
  route through the M2 tangency arm instead.
- **F4 (memoization):** distinct-to-total ≥ 4x → FACE-MEMO re-promotion
  evidence, with the depth histogram naming the faces that pay. Deep trees
  on few faces → tangency again (F1/F3 cross-check).
- **F5 (region propagation):** `components_seamed` vs 8,678 witnesses is
  the direct prediction of how far the witness count falls; the
  seamed↔merged gap is the PROV-1 sizing number.

Classification posture (LP-RATFLUX-DIAG-1 rule): if the measurement
contradicts the packet's own framing, the measurement wins and the
classification is recorded as MEASURED-DIFFERENT with the counter-fields
that prove it. Payload fields are claims; census counters are evidence
(trap 7).

## Invariants

- Additive-only (Theorem 19 posture): no bracket, verdict, golden, or
  schedule consumes any new field. The f64 shadow path and the merged-region
  approximation never produce a certificate.
- Determinism: candidate-order flush unchanged (the streaming flusher is
  reused verbatim); histograms are `BTreeMap`-keyed and BTreeMap-merged;
  `net_gap` MIN-accumulates with the infinity sentinel; the summarizer does
  all sorting.
- Output: `LOOK_TRACE` lines land on stderr → `run.stderr_full` inside the
  slot events JSON (trap 10 — grep stderr_full, not JSON fields). The
  falsifiers are census-summary fields (the process correction).
- No `loop/results/*.json` untracked collisions at merge time (trap 8): the
  worker commits the artifact itself.

## Cost model

Not applicable (diagnosis). Expected overhead: one distance scan per pair
(O(n_p·n_q) over control points, bounded by net sizes, once per pair), the
f64 shadow evaluations at already-instrumented sign sites, and counters.
Well under 1% of the 208–231s wall; record the paired-run delta anyway.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green;
   `cargo qtest` green.
2. The five instruments land additively; the artifact
   `loop/results/LP-GATE-DIAG-1.json` records: the pair ledger sorted by
   wall (with verdict, cells, face nodes, dovetail, net_gap), the filter
   hit rates, the restriction-origin split, the fan-out histogram, the
   face distinct-to-total ratio + depth histogram, the region counts per
   kept patch, and the F1–F5 classifications with the counter-fields that
   prove each.
3. Fixtures in `tests/lp_gate_diag1.rs`: (i) a synthetic pair with a known
   near-zero control-net gap renders `net_gap` ≈ 0 and the seam-suspect
   classification; (ii) a hull-settled-at-depth-0 synthetic renders the
   ≥95% counter behavior; (iii) the merged-region approximation on two
   touching synthetic covers joins exactly the touching components.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.

```yaml
id:          LP-GATE-DIAG-1
contract:    [LP-GATE-DIAG-1]
class:       diagnosis
crates:      [truck123d]
needs:       []
depends_on:  [LP-MONO-BUDGET-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_gate_diag1.rs
  - probe_out/
  - loop/results/LP-GATE-DIAG-1.json
read_allow:
  - docs/GATE_STAGE_RUNTIME_PROBLEM.md
  - loop/results/CENSUS-ROW.json
  - loop/results/LP-RATFLUX-DIAG-1.json
tests_required: [truck123d/tests/lp_gate_diag1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn run_pair_census' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 2, cmd: "grep -cE 'fn ranges_separate' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 5, cmd: "grep -cE 'face_memo_hits' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn clear_region_components' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn cover_boxes_frontier_with_counts' truck123d/src/bd_bridge.rs"}
  - {id: A6, min: 1, cmd: "grep -cE 'fn dyadic_edge_adjacent' truck123d/src/bd_bridge.rs"}
  - {id: A7, min: 1, cmd: "grep -cE 'fn sigma_min' truck123d/src/bd_bridge.rs"}
  - {id: A8, min: 3, cmd: "grep -cE 'format_face_memo_diag' truck123d/src/bd_bridge.rs"}
  - {id: A9, min: 1, cmd: "grep -cE 'fn pair_projection_census_body' truck123d/src/bd_bridge.rs"}
budget:      {turns: 35, ctx_tokens: 140000}
```
