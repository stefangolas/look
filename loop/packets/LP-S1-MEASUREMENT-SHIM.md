# WORK PACKET LP-S1-MEASUREMENT-SHIM — the frozen measurement contract for the exclusion-first wave

Section 2 of `docs/EXCLUSION_FIRST_BUILD_SPEC.md` (the spine - read it
first). This packet builds the wave's instrument layer: every Wave I/II/III
packet reads these counters, so the field names, the trace-line shapes, and
the absence predicate are FROZEN HERE. This is a contract packet: normal
loop, full verify, lands before the wave.

Three instruments, one predicate:

1. **G1** - per-census weight/degree histogram (numerator bidegrees, weight
   range per patch class), emitted once on `LOOK_TRACE`. Settles the
   unit-weight branch behind the RES-POLY regression attribution.
2. **A3(iii) exhaustiveness** - the resolution-floor drop in the interval
   B&B (characteristic.rs:1252-1254: a node past `max_depth` or below
   `min_width` hits `continue` and is counted as NOTHING - neither root nor
   certified-empty, an uncountered soundness hole) becomes a counted,
   visible class, and the derived `exhaustive` flag is born.
3. **G5 yield counters** - parent-level NLT pass rate, certified boundary
   root count, and the headline A5 fraction. Plus the dead-end surfacing:
   `face_interval_nodes`/`face_interval_capped`/`face_newton_*` currently
   die in `SeedCensus` (characteristic.rs:443-446 set, :798-799 copied, no
   consumer) - surface them through `PairProjectionCensus` /
   `merge_pair_census` (bd_bridge.rs:17147) and the trace emission.

```yaml
id:          LP-S1-MEASUREMENT-SHIM
contract:    [LP-S1-MEASUREMENT-SHIM]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  []
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_s1_measurement_shim.rs
read_allow:
  - docs/EXCLUSION_FIRST_BUILD_SPEC.md
  - loop/scripts/census_row_driver.py
  - truck123d/tests/lp_diag_1_stage_counters.rs
  - truck123d/tests/lp_e5_pair_census_par.rs
  - truck123d/tests/lp_seed_leaf_accounting.rs
tests_required: [truck123d/tests/lp_s1_measurement_shim.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'pub struct FaceSolveCensus' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 5, cmd: "grep -cE 'face_interval_capped' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn merge_pair_census' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'trace_projection candidate_pairs=' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 4, cmd: "grep -cE 'seed_diag' truck123d/src/bd_bridge.rs"}
  - {id: A6, min: 1, cmd: "grep -cE 'seed_diag' loop/scripts/census_row_driver.py"}
budget:      {turns: 35, ctx_tokens: 110000}
```

## Pre-made judgements (the frozen contract - do not relitigate)

1.  **Field names are frozen exactly.**
    - `FaceSolveCensus` gains `nodes_pruned_certified: usize`,
      `nodes_dropped_at_floor: usize`, and a method `exhaustive() -> bool`.
    - `SeedCensus` gains `face_nodes_pruned_certified`,
      `face_nodes_dropped_at_floor`, `nlt_consults`, `nlt_passed`,
      `boundary_roots_certified` (all `usize`, all `#[serde(default)]`).
    - `PairProjectionCensus` gains the same five names plus
      `face_interval_nodes`, `face_interval_capped`,
      `face_newton_proposals`, `face_newton_converged`,
      `face_newton_containment_failed`.
    - Free function `pub fn absence_certificate(census: &SeedCensus) -> bool`
      in characteristic.rs. No other spelling is acceptable.
2.  **Counter semantics are frozen.** `nodes_pruned_certified` counts B&B
    nodes closed by a certified-empty / certified-pruned verdict;
    `nodes_dropped_at_floor` counts exactly the resolution-floor `continue`
    (neither root nor certified-empty). `FaceSolveCensus::exhaustive()` is
    `interval_capped == 0 && nodes_dropped_at_floor == 0`. The
    SeedCensus-level exhaustiveness is: every face's census exhaustive AND
    `boundary_nontransverse == 0`. `nlt_consults`/`nlt_passed` are counted
    at the loop-free-prune (NLT/T2) consultation site - alongside the
    existing `seed_prune_consults` counter; the pass/fail of the CURRENT
    criterion is what is counted (no strengthening here, that is Wave II.2).
    `boundary_roots_certified` counts certified boundary roots admitted at
    the boundary-solve site.
3.  **The absence predicate is frozen.** `absence_certificate(census)` is
    `census-level exhaustive && boundary_roots_certified == 0 &&
    nlt_consults > 0 && nlt_consults == nlt_passed`. The `nlt_consults > 0`
    conjunct is deliberate: a leaf that never consulted the gate cannot
    claim its premise. This boolean is implemented NOW, before anything
    gates on it (spec section 4, contract 4).
4.  **Trace extension is append-only.** The `trace_projection` format! line
    (bd_bridge.rs:~19148) gains these keys APPENDED AT THE END, in this
    exact order: `face_interval_nodes=`, `face_interval_capped=`,
    `face_newton_proposals=`, `face_newton_converged=`,
    `face_newton_containment_failed=`, `nlt_consults=`, `nlt_passed=`,
    `boundary_roots_certified=`. Every EXISTING key keeps its position and
    spelling; the landed suites assert per-key containment and the
    byte-exact LOOK_TRACE ordering (the E5 streaming-flush contract) must
    survive.
5.  **Per-pair counters ride their OWN line** (the LP-SEED-LEAF-ACCOUNTING
    precedent: landed line shapes stay byte-identical). New head
    `face_census_diag`, emitted per-pair-IMMEDIATELY as the pair completes
    (the streaming-flush pattern - a killed run keeps every line), with
    keys in this order: `candidate=`, `code=`, `exhaustive=` (0/1),
    `absence=` (0/1), `face_interval_nodes=`, `face_interval_capped=`,
    `face_newton_proposals=`, `face_newton_converged=`,
    `face_newton_containment_failed=`, `nlt_consults=`, `nlt_passed=`,
    `boundary_roots_certified=`. `census_row_driver.py` ignores unknown
    heads (measured :144-155) - the parser contract is untouched.
6.  **G1 emission is one-shot per census run, not per pair.** Head
    `trace_g1`, one line per patch class keyed by numerator bidegree:
    `trace_g1 class=<idx> numerator_bidegree=<du>x<dv> weight_min=<f>
    weight_max=<f> patches=<n>`, closed by one
    `trace_g1_summary classes=<n> unit_weight_classes=<k>`. The unit-weight
    branch (RES-POLY attribution) is read off `unit_weight_classes`.
7.  **All additions are additive through the existing folds.**
    `accumulate_seed_census` (characteristic.rs:1006) and
    `merge_pair_census` (bd_bridge.rs:17147) extend componentwise; every
    new serde-exposed field carries `#[serde(default)]` so old census JSON
    parses.
8.  **No new dependencies.** Cargo.toml / Cargo.lock are not in the write
    set. No new unsafe. No unwrap/expect outside tests.
9.  **Instruments change no verdicts.** Counters, flags, and lines only;
    zero control-flow changes (spec section 5). If a site cannot be
    counted mechanically, STOP - do not approximate.

## Done-when

1. `cargo fmt --all -- --check` exit 0; `cargo check -p truck123d --locked
   --all-targets` green.
2. New suite `truck123d/tests/lp_s1_measurement_shim.rs` green, covering:
   (a) serde backward-compat (a census JSON without the new fields parses);
   (b) accumulate/merge additivity for every new field; (c) the
   `absence_certificate` truth table (all premises -> true; each premise
   broken -> false; `nlt_consults == 0` -> false); (d) the source-scan
   pattern of lp_diag_1_stage_counters.rs: trace_projection contains each
   appended key, the face_census_diag renderer carries the frozen key
   order; (e) one small synthetic census fixture (reuse the L2/L3 fixture
   pattern) whose captured trace contains `trace_g1` lines, the summary,
   and `face_census_diag` lines with populated counters.
3. Existing suites green UNMODIFIED (`cargo test -p truck123d --lib` plus
   the landed lp_* suites the scoped run names).
4. clippy clean on the diff.
5. RESULT.json at the worktree root AFTER the code commit (COMMIT BEFORE
   RESULT).

## Stop conditions

- `anchor_mismatch`: any measured anchor below its min - STOP, record.
- `byte_drift`: any existing trace key reordered/renamed or any landed
  per-pair line shape changed - STOP (judgement 4/5 make this impossible
  if followed; a need to change one means the design is wrong - STOP).
- `name_drift`: any deviation from the frozen field/function/key names -
  STOP; the wave reads these names.
- `counter_ambiguity`: a required counter site where
  pruned-certified/dropped-at-floor/pass-fail cannot be distinguished
  mechanically - STOP with the exact site; do not guess.
- `scope_guard`: >550 production LOC - STOP and record.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the
queue shim). Do not invoke cargo by absolute path; do not unset the shim.
H-3 float-comparison opt-outs are SAME-LINE (`// H-3`), never the line
above. `vendor/truck/**` and `corpus/ttc/**` untouched. RESULT.json at the
worktree root, committed before writing it.

## AMENDMENT 2026-09-20 (orchestrator, per V5 REJECT at the full battery)

The full `cargo test -p truck123d --lib --tests --no-fail-fast` battery
(the authoritative gate, ~109 targets) REJECTED the branch on ONE root
cause, 8 test names, all corpus-volume exactness tests:

- `beam_wing_loft_identity` (tests/cert_cost_scale.rs:361) asserts the
  beam_wing certified volume is UNCHANGED (exact f64 equality against
  the recorded value). Observed: `2366637.6965246247` vs recorded
  `2366637.6965246294` - a ~2-ULP difference (~2e-15 relative). The
  volume bracket in the failing run is `[x, x]` (within-run
  deterministic). Seven sibling tests failed identically
  (crossing_contours_refuse_typed_nesting,
  curved_section_loft_boolean_refuses_typed_at_the_solver,
  depth_two_operand_with_uncertifiable_sub_result_refuses_typed,
  difference_transversal_overlap_refuses_extremes_gate,
  helix_fillet_polyline_and_make_hull_refuse_typed,
  intersect_transversal_overlap_refuses_extremes_gate,
  nested_group_is_one_row_with_its_aggregate).
- V5's baseline comparison says these PASSED at base (da6ed400) and fail
  on this branch: the delta is REAL and caused by this packet's diff.
- Your own contract says "instruments change no verdicts" and the
  trace/verdict shapes stay byte-identical. A ~2-ULP volume shift means
  something in the diff altered FLOAT ARITHMETIC or its ORDER, not just
  counting.

Required correction (analysis-first: identify the mechanism BEFORE
touching anything):

1. Read your own diff (characteristic.rs +102, bd_bridge.rs +254) and
   find every site where the new code can change float evaluation,
   evaluation ORDER, or control flow on the volume-computation path
   (certified region -> volume). Prime suspects: any counter increment
   placed inside a float-producing expression; any branch that now
   evaluates a subexpression that was previously short-circuited (or
   vice versa); any changed order of merge/accumulation reachable from
   the volume path; the G1 histogram's evaluation touching patch
   weights through a path that perturbs cached intervals.
2. Fix the mechanism so the counters are PURE observations (usize adds
   outside the float pipeline, or behind a cfg/flag the volume path
   never touches). Do NOT touch the test file cert_cost_scale.rs; do
   NOT loosen any assertion.
3. Re-run the 8 named tests scoped (`cargo test -p truck123d --locked
   --test cert_cost_scale -- beam_wing_loft_identity` etc. as needed)
   until exact-equality holds again, then the 14 landed lp_* suites.
4. Commit BEFORE RESULT.json as usual. Note the identified mechanism in
   RESULT notes - it is load-bearing for every future instrument packet.

House rules unchanged. Do not re-litigate the frozen field names or the
append-only trace contract - only the purity fix.
