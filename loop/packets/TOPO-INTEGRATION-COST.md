# WORK PACKET TOPO-INTEGRATION-COST — the admission-layer (B1–B4) runtime plan

Status: **READY (dependency-gated on TOPO-ADM-WIRE-1 — landed; write set blocked by TOPO-E4-A12-LEAF until it lands)**.
Plan body OWNER-AUTHORED 2026-09-25, adopted after orchestrator code
verification (the A12 addendum precedent). Owner directive: **the 600 s census
ceiling STAYS; the layer is slow and gets optimized.** This packet owns the
transferred TOPO-ADM-WIRE-1 acceptance.

## Context

On cut(monocoque_A, B), the membership/admission layer in bd_bridge.rs takes
~600 s. It was never optimized.

- `is_clear` (bd_bridge.rs:15466) scans all 1092 B-patches for every p-cell.
- It calls `q_has_contact` (:15444), which calls `ranges_separate` (:15427).
- Measured: one cover phase = 9,208,514 node visits, 0 exhausted, 3,505 clear
  cells. That is ~2.4 nodes per q per cell: nearly every q separates at the
  root or depth 1. The linear scan is the op-count cost.
- **Unresolved (the decision this packet exists for):** 9.2M visits × ~30
  flops is well under a second, so 600 s implies ~5 µs per unit, or time
  spent outside the cover loop. Phase 0 settles this. Orchestrator-verified
  allocation suspects (static read): `q_has_contact` allocates its stack
  `Vec` per call (bd_bridge.rs:15448); `contact_cover` calls `parse_patch`
  on ALL 1092 others per call, each a full control-net copy into fresh
  `Vec`s (bd_bridge.rs:10962-11005); `cover_boxes` allocates stack + output
  `Vec`s per call.
- Patch degrees (PROBE-1 dump, verified): A side 2788 bicubic (3,3) + 136
  (3,1); B side 1008 bicubic (3,3) + 84 (3,1). Control nets 4x4 / 4x2 —
  fixed-size stack arrays are exact in Phase 2.

## Hard constraints

- The contact cover, the witness verdicts, and the flux brackets must stay
  bit-identical to the current output. Only work counters may change, and
  every counter delta gets documented and rebaselined.
- Determinism: census counters stay bit-identical across runs and thread
  counts. Parallel work follows the LP-E5-PAIR-CENSUS-PAR pattern:
  thread-local `Cell` counters plus an order-preserving indexed collect.
- Do not iterate a HashMap in any path that feeds a reduction.
  The LP-W4-BASELINE-REANCHOR drift is still open.
- Soundness contracts stay one-sided, exactly as documented. No change to
  what a certificate means.
- **Every new wall-clock timer key MUST be suffixed `_us`** — the driver's
  bit-identical-excluding-wall-clock gate excludes timers by that key
  convention; an unsuffixed timer breaks every future acceptance.
- The cost-model law applies at the Phase 0 gate: the Segment-2 optimization
  states `per-op cost x op count = predicted wall` and names the falsifying
  counter BEFORE the machinery ships.

## Phase 0: Measure (do this first; the decision gate is at the end)

1. Add wall-clock stage timers, accumulated per stage and reported in the
   census (keys suffixed `_us`), around:
   - `cover_boxes` total
   - `is_clear`
   - `ranges_separate`, with the net-restriction step timed separately if
     feasible
   - `classify_point` / `classify_point_rational`, including retry counts
   - `cell_flux_certified` / `clear_flux`
   - the ADM-WIRE-1 ladder
2. Add counters:
   - total p-nodes visited in `cover_boxes`
   - contact leaves at max depth
   - per-call `SEPARATION_BOX_CAP` hits
   - `ranges_separate` calls per cover phase
3. Reconcile the 9.2M visits in one cover phase with the 112M total units:
   number of phases, and any other charged work.
4. Sampling profile of the full cut. This host is x86_64-pc-windows-gnullvm:
   `perf`/`cargo-flamegraph` do NOT work (no PDB). Use
   `loop/scripts/native_rip_sampler.py` (SuspendThread/GetThreadContext ->
   module offsets) + llvm-mingw `addr2line` on the staged pyd; diagnostic
   rebuild (`strip = false`, `debug = "line-tables-only"`) is TEMPORARY and
   reverted after — recorded numbers always come from the stripped release.
   Specifically check for heap allocation inside `ranges_separate` / the
   restriction path, and check which interval representation it uses. The
   static allocation inventory above names the first suspects.
5. Deliverable: a table of wall time per stage plus the sampling attribution
   (sampler + code-route read TOGETHER). Gate: if `cover_boxes` is <50% of
   the 600 s, report back before doing Phase 1. The dominant stage becomes
   the target instead.

## Phase 1: Cached-hull prefilter (output-identical)

1. Compute each B-patch's root hull once per cut. Use the *same*
   `control_range` computation that `ranges_separate` applies to the unit
   cell (the restriction of a net to the unit cell is the net), so the
   values are bit-identical to the root test. Store them in a `Vec` indexed
   by patch index.
2. In `is_clear`, compute the p-cell hull once per p-cell, not once per
   (q, q-node).
3. Before calling `q_has_contact(p, pc, q, ...)`, test the cached p-cell
   hull against q's cached root hull. If they are disjoint, skip q. This is
   exactly the root prune that `q_has_contact` would have done, so results
   are unchanged.
4. Pass the cached p-cell hull into `q_has_contact` / `ranges_separate` so
   the p-side restriction is never recomputed inside the q walk.
5. Optional, only if the profile shows the depth-1 walks matter: also cache
   each q's depth-1 and depth-2 hulls, since the typical walk depth is ~2.4.
6. Count prefilter skips in a new counter. Rebaseline the work counters and
   write down the before/after values.

Acceptance:
- a per-patch hash of the cover output is identical before and after
- membership verdicts and flux brackets are identical
- counters are deterministic across 3 runs
- the cover-phase wall time is reported

## Phase 2: Remove allocation from the inner loop (only if Phase 0 implicates it)

- Replace any heap allocation in the net-restriction / `control_range` path
  (and the per-call stack `Vec`s of `q_has_contact` / `cover_boxes`, and the
  per-call `parse_patch` copies) with fixed-size stack arrays or pre-parsed
  once-per-run storage. All nets are 4x4 (bicubic) or 4x2 ((3,1)).
- Same acceptance criteria as Phase 1.

## Phase 3: Parallelize the cover across A-patches

- `cover_boxes` per A-patch is independent. Run it on the existing rayon
  pool with thread-local counters and an indexed ordered collect.
- Any cross-patch reduction (the volume sum) must run in a fixed order.
- Acceptance: outputs and counters are bit-identical for 1, 4, and N
  threads; the 4-thread run is part of the acceptance battery.

## Phase 4: Conditional, driven by the Phase 0 profile

- If witnessing dominates: witness once per connected clear region instead
  of once per cell. Edge-adjacent clear cells form a connected,
  boundary-disjoint union with constant membership, so this is sound.
  Handle mixed-size quadtree adjacency, and define what an `Indeterminate`
  result means for a whole region before implementing: **a region-level
  `Indeterminate` falls back to the existing per-cell witnesses (the
  ADM-WIRE-1 ladder per cell, semantics untouched)**, so per-cell verdicts
  and records are preserved exactly; only the certified-witness count
  changes, covered by the counter rebaseline.
- If flux dominates: profile `flux_rational` separately and report back
  before changing it.

## Out of scope for this packet

- Using the CT-200 BVH in `is_clear`. Only do this if, after Phase 1, the
  linear scan over cached boxes still shows up in the profile. Unlikely at
  3.5k cells x 1092 patches.
- Reusing the gate's Box4 partition, dual-tree frontier inheritance,
  k-DOP separation. All three target deep walks, which the measurements
  show aren't the cost.

## AMENDMENT (orchestrator, 2026-09-25, after attempt 0001 STOPPED_AT_PHASE0_GATE)

The Phase 0 gate fired and the re-scope is decided by the measured stage
table (`probe_out/2026-09-25/PHASE0-STAGE-TABLE.md`, canonical clean runs):

- **Cover is NOT the cost** (21 s, 11% of the funnel, 3.5% of the ceiling).
  Phases 1-3 of the original plan are RETIRED (the cached-hull prefilter is
  superseded by this amendment; do not build it).
- **The dominant stage is the witness path**: 93-121 s by subtraction
  (49-59% of membership). `classify_point`/`classify_point_rational` are
  called >=10,001 times and EACH call re-parses the full patch set (1092 /
  2924 patches) through `parse_patch` into fresh `Vec`s, via
  `compound_indicator` inside `integrate_patches_global`.
- **Measured per-op cost is 2.29 us/box** (9,208,514 / 21.086 s), so the
  ADM-WIRE-1 worker's 112M-unit / 580-650 s extrapolation was ~2x
  conservative: at the measured per-op the integration completion is
  ~256 s - plausibly UNDER the 600 s ceiling once the witness path stops
  re-parsing.

**Revised phases:**

1. **Phase 1 (new) — parse-once witness substrate (output-identical).**
   Parse the patch set once per run into shared, immutable storage (the
   landed `Patch` structs or equivalent), and make
   `classify_point` / `classify_point_rational` / `compound_indicator` /
   `integrate_patches_global` consume the cached parse instead of
   re-parsing per call. Deterministic parse => bit-identical values by
   construction. The `with_hierarchies` rebuild per call, if it is also
   per-call, joins the same cache (the BVH is deterministic; rebuilt
   identical). Counters: `witness_parse_cache_hits`, `_misses`.
2. **Phase 2 — the acceptance census on a QUIET host.** The attempt 0001
   instrumented census was ~10x host-contaminated (2.1 GB free RAM,
   co-resident agents; 0xC0000409 aborts). The census requires the
   quiet-machine discipline (close co-resident load; verify free RAM and
   the seed stage's stage timer against the canonical ~75 s before
   trusting any wall number — if the seed timer reads >2x canonical, the
   run is contaminated; rerun, do not report it). Acceptance unchanged:
   monocoque 2 runs, row admits within the 600 s ceiling,
   `membership_indeterminate` gone, `membership_cells_certified > 0`,
   outputs bit-identical.
3. **Phase 3 (conditional) — if the census still breaches the ceiling**,
   the stage table from the quiet run names the next dominant stage;
   report back before optimizing it (the same gate discipline).

The falsifying cost model for Phase 1: per-call parse cost x call count =
predicted wall saved (measure the per-parse cost in Phase 0's data or one
micro-fixture; >=10,001 calls x (1092 or 2924)-patch parse is the count).

## Stop conditions

1. Phase 0's gate fires (cover_boxes < 50% of the 600 s): stop, report the
   stage table; the dominant stage is re-scoped by the orchestrator.
2. Any change would alter a certificate's meaning or a one-sided soundness
   contract: SPEC_GAP, never force.
3. The bit-identical check fails on outputs (not counters) at any phase:
   stop and report; the phase's identity argument was wrong.

## Deliverables

- Phase 0: the stage timer table + sampling attribution, committed to
  `probe_out/<date>/`.
- Phases 1-3: the mechanisms in `truck123d/src/bd_bridge.rs`, new suite
  `truck123d/tests/lp_topo_integration_cost.rs` (per phase: a work-saving
  fixture that proves the certified verdict is preserved on a case that
  certifies, and the typed refusal preserved on a case that must refuse).
- The acceptance census (below) as `loop/results/TOPO-INTEGRATION-COST-ACCEPT.json`.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green.
2. New suite `lp_topo_integration_cost` green; scoped landed suites green:
   lp_topo_adm_wire, lp_gate1_recursive, lp_topo_t3_p2_g1, lp_topo_t3_d,
   lp_topo_gate_budgets, lp_topo_s1_dodge, lp_topo3_ledger,
   lp_topo_local_m12, lp_topo_e4_float, lp_topo_probe3, lp_topo_local_c.
3. The acceptance census (the transferred ADM-WIRE-1 done-when): monocoque
   2 runs bit-identical excluding `*_us`, **row admits within the 600 s
   ceiling**, `membership_indeterminate` GONE, `membership_cells_certified
   > 0`; a downstream refusal with a DIFFERENT typed witness is a SUCCESS
   (record it, do not chase it); nose recorded or honestly `not-run`.
4. The Phase 0 stage table + the per-phase wall-time deltas and counter
   deltas in the RESULT.
5. RESULT.json AT THE WORKTREE ROOT. COMMIT BEFORE writing RESULT.json.

```yaml
id:          TOPO-INTEGRATION-COST
contract:    [TOPO-INTEGRATION-COST]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-ADM-WIRE-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_topo_integration_cost.rs
  - probe_out/
  - loop/results/TOPO-INTEGRATION-COST-ACCEPT.json
read_allow:
  - loop/results/TOPO-ADM-WIRE-1.json
  - loop/results/TOPO-ADM-WIRE-1-ACCEPT.json
  - probe_out/2026-09-25/
  - docs/RECURSIVE_TOPOLOGY_SPEC.md
  - docs/F1_HYPERCAR_GAP_REGISTER.md
tests_required: [truck123d/tests/lp_topo_integration_cost.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn cover_boxes' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn contact_cover' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn is_clear' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn q_has_contact' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'cover_work_budget' truck123d/src/bd_bridge.rs"}
  - {id: A6, min: 1, cmd: "grep -cE 'TOPO_PROBE' truck123d/src/bd_bridge.rs"}
  - {id: A7, min: 1, cmd: "grep -cE 'SuspendThread' loop/scripts/native_rip_sampler.py"}
budget:      {turns: 40, ctx_tokens: 160000}
```
