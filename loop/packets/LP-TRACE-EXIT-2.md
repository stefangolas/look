# WORK PACKET LP-TRACE-EXIT-2 - why does the exit bisection never seal? diagnose, then fix per attribution

Status: **BOOKED** (authored 2026-10-02 at HEAD fbca1564). Class: design
(diagnosis-first + fix). Evidence: the LP-TIER1-WAVE-CENSUS on
f1/monocoque - `trace_seed_attempts=165, trace_seed_certified=165,
trace_exit_seeds=0, trace_exit_unresolved=165`. The trace-exit route
(landed H7-RENDER-1 Part B: e4_propose -> certify_direction_root ->
continue_trace from the certified interior root -> generalized
exit_face/bisect_exit with h-ENCLOSURE straddle detection) bootstraps
the interior root on EVERY die-hard leaf and then seals ZERO exits -
every leaf lands in typed `trace_exit_unresolved`. The route's last
link is the only broken link; nothing upstream.

## Design (pre-made; the worker churns)

1. **Instrument the seal failure (the deliverable that cannot be
   skipped).** The route machinery lives in the atlas modules, NOT
   bd_bridge.rs: the five `trace_exit_unresolved` increment sites
   (characteristic.rs ~2424-2460) and the seal machinery
   (tangent_tube.rs: exit_face ~121, bisect_exit ~774/1031,
   continue_trace ~803, continue_trace_leaf ~1073). Each increment site
   gains a reason tag on a LOOK_TRACE-gated `exit_seal_diag` line:
   `straddle_min_width` (the graze-at-minimum-width refusal),
   `straddle_after_budget` (bisection budget exhausted while still
   straddled), `contraction_refused` (certify_direction_root refused
   the exit-time system), `no_face_solution` (exit_face found no
   candidate face), `ordering_empty` (branch ordering produced no
   candidate), `other` (counted, with the literal site tag). Mirror the
   histogram into the door census and render it on the
   seed_route_diag/bd_facts dump path in bd_bridge.rs (the landed
   mirror_seed_census componentwise pattern - trap 4: rendered, or it
   does not exist).
2. **The attribution run.** Arm the route on the monocoque row (the
   census recipe) and RECORD the histogram in RESULT.json. If the
   worker environment cannot stage the row, construct the die-hard
   fixture pair from the landed census fixtures and attribute on that.
3. **The fix, scoped by attribution:**
   - `straddle_after_budget` -> raise/order the bisection per the
     landed branch-ordering contract and re-run; a budget fix is
     IN SCOPE.
   - `contraction_refused` / `no_face_solution` on leaves whose
     bootstrap certified -> a real defect class: the exit-time system
     is built from a certified root, so a systematic refusal is a
     construction bug (wrong frame, wrong face normal, ordering
     inverted). FIX IN SCOPE.
   - `straddle_min_width` on all/most leaves -> STOP: that is the
     gauge-class geometry the session-65 DIAG-2 record already named;
     it is a DESIGN project (subdivision of the graze at the exit
     face), not a bug. Write SPEC_GAP with the histogram and the
     per-leaf widths. Do NOT force it.
4. **Scope guard.** No change to the certification chain
   (e4_propose/certify_direction_root/continue_trace are FROZEN by this
   packet - they certify 165/165). The exit-sealing layer and its
   counters are the write surface. Every counter bit-identical when the
   route is unarmed.

## Cost model

165/165 with 0 sealed is a systematic signature, not a geometric spread:
a systematic signature has a systematic cause, and the histogram names
it. If the histogram comes back mixed, the residual splits honestly and
SPEC_GAP says so.

## Pass criterion

Histogram recorded + (if in-scope class) sealed exits on the fixture
die-hards with the landed soundness invariants (enclosure, ordering,
never-dropped) intact + determinism. THE BAR: at least one formerly
`trace_exit_unresolved` die-hard leaf closes with a sealed TraceExitSeed
on the fixture suite - a fix that changes no outcome is not a fix.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   the two required suites green; clippy clean on the diff. Known
   pre-existing failure: `atlas_integrate_fold::two_cluster_union_decomposes_and_sums`
   does not block.
2. Fixtures in `tests/lp_trace_exit2.rs`: (i) the histogram renders per
   reason under LOOK_TRACE; (ii) the fixture die-hard pair's unresolved
   reason is attributed (assert the exact reason class); (iii) for the
   in-scope class: the leaf seals >=1 TraceExitSeed post-fix with the
   enclosure/ordering invariants asserted; (iv) unarmed byte-identity;
   (v) determinism.
3. RESULT.json at the worktree root (the histogram inline). COMMIT
   BEFORE writing RESULT.json. Status exactly `"done"`. All cargo
   through the queue shim. RESULT at the WORKTREE ROOT.

```yaml
id:          LP-TRACE-EXIT-2
contract:    [LP-TRACE-EXIT-2]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-ENV-SPLINE-1]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/atlas/tangent_tube.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_trace_exit2.rs
  - probe_out/
  - loop/results/LP-TRACE-EXIT-2.json
read_allow:
  - loop/results/CENSUS-TIER1-WAVE.json
tests_required: [truck123d/tests/lp_trace_exit2.rs]
anchors:
  - {id: A1, min: 5, cmd: "grep -cE 'trace_exit_unresolved' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn bisect_exit' truck123d/src/atlas/tangent_tube.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'certify_direction_root' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 24, ctx_tokens: 110000}
```
