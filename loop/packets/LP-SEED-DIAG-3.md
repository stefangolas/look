# WORK PACKET LP-SEED-DIAG-3 — record the vetoed proposals, fold the origin counters (completing the census classification)

Status: **READY** (authored 2026-09-27 at HEAD fc136bbd). Class: diagnosis
instrument. The LP-SEED-DIAG-2-CENSUS run exposed two wiring defects that
blinded the decisive measurement; this packet fixes the instruments and
nothing else.

## The two defects (measured, HEAD fc136bbd)

1. **Probe records are pushed after the veto.** In `solve_direction_inner`
   (characteristic.rs), the accepted-proposal record sits at 7207 — AFTER
   the leaf-box containment gate at 7201-7203
   (`point_in_domain(&root, cell)` → `continue`). Census result: E4
   converged 9,720/9,720 on the cleared contact system, probes=0 on every
   pair — so EVERY accepted float root lies OUTSIDE the dyadic leaf box it
   started from, and the instrument never saw one. The record must move
   BEFORE the containment gate, with the veto itself recorded.
2. **Origin counters drain the wrong thread.** `GateDiagCensus` increments
   land on rayon WORKER threads inside the parallel cover batch
   (`cover_batch_parallel`); the per-kept-patch `origin_diag` emission
   drains the coordinator's thread-local → 0/0 despite 2,384,069 predicate
   calls. The PAR-1 per-job delta pattern (`phase0_delta`/`phase0_accumulate`,
   bd_bridge.rs) was never adopted for this census struct.

## Design (pre-made)

1. **Pre-containment probe record.** In `solve_direction_inner`, move the
   `push_seed_probe(build_seed_probe_record(...))` call to BEFORE the
   `point_in_domain` check, extending `build_seed_probe_record` with:
   `inside=<bool>` (the containment verdict itself) and
   `outside_rel=<f64>` (0.0 when inside; otherwise the max over the four
   axes of the root's displacement beyond the box face, relative to the
   box width on that axis). The `continue` (veto) semantics are
   byte-identical — this records the veto, never changes it. The per-pair
   `seed_probe_diag` aggregates gain `vetoed=<n>` and
   `outside_rel_hist=[..]`; existing fields keep their meanings so the
   DIAG-2 artifact schema stays comparable.
2. **Per-job origin fold.** Each cover job drains its own thread's
   `GateDiagCensus` origin delta (before/after on the job's thread — the
   landed `phase0_delta` pattern) and returns it with the job; the
   coordinator folds the returned deltas into the per-kept-patch
   emission. The counters, the delegate bit (still hardcoded `false`),
   and every certified value are untouched: this is plumbing for
   telemetry only.
3. **No behavior change.** The funnel is byte-identical without
   LOOK_TRACE; armed runs differ only in emitted lines and the two new
   aggregate fields. Nothing consumes the records (Theorem 19 posture).

## Falsifier / classification table this completes

The post-landing rerun completes the Phase-2.4 table over all accepted
float roots: true f-residual histogram, `⟦G⟧ ∋ 0` fraction, per-root
minors `|τ*ⱼ|`, normal angle, conditioning, inside/vetoed split, outside
displacement distribution, and per-class (disjoint / contact-conditioning
/ contact-width / near-degenerate) counts — plus the honest origin split
(expected: from_root = all 2.38M, from_parent = 0).

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green; qtest green.
2. Fixtures in `tests/lp_seed_diag3.rs`: (i) a root outside the leaf box is
   RECORDED with `inside=false` and the correct `outside_rel`, and the
   funnel verdict is unchanged; (ii) a parallel cover job's origin delta
   folds into the coordinator emission (nonzero from_root under the test
   hook); (iii) the DIAG-2 schema fields are unchanged for in-box probes.
3. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.

```yaml
id:          LP-SEED-DIAG-3
contract:    [LP-SEED-DIAG-3]
class:       diagnosis
crates:      [truck123d]
needs:       []
depends_on:  [LP-SEED-DIAG-2, LP-ORIGIN-EMIT-1]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_seed_diag3.rs
  - probe_out/
  - loop/results/LP-SEED-DIAG-3.json
read_allow:
  - loop/results/LP-SEED-DIAG-2-CENSUS.json
tests_required: [truck123d/tests/lp_seed_diag3.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn solve_direction_inner' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 3, cmd: "grep -cE 'point_in_domain\\(&root, cell\\)' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn gate_diag_mut' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn phase0_delta' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn cover_batch_parallel' truck123d/src/bd_bridge.rs"}
  - {id: A6, min: 1, cmd: "grep -cE 'fn build_seed_probe_record' truck123d/src/atlas/characteristic.rs"}
  - {id: A7, min: 1, cmd: "grep -cE 'fn seed_probe_diag_on' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 20, ctx_tokens: 90000}
```
