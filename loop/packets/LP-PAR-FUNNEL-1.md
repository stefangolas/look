# WORK PACKET LP-PAR-FUNNEL-1 â€” cap the funnel's data-parallel width; make the scheduler term measurable

Status: **SUPERSEDED** (folded into LP-PAR-ENV-1, 2026-10-01) (authored 2026-09-30 at HEAD bea880c5). Class: design
(perf + telemetry). Evidence: the H5 RIP-sampler batches â€” ~96% of
thread samples were foreign (wait/interpreter) across ~45 funnel
threads on a machine with far fewer logical cores; pair `seed_diag`
elapsed carries a queue-inflation term (candidate 230: 89.8s elapsed,
<0.5s of named-timer work). The funnel oversubscribes and the wall
carries an unquantified scheduler term.

## Design (pre-made; the worker churns)

1. **Find the parallel site.** The funnel's candidate-level data
   parallelism (the ~45 threads â€” locate the rayon pool / spawn site
   that owns it; the landed precedent is `cover_jobs`' rayon usage,
   bd_bridge.rs ~17550, and the TOPO-PAR-1 conventions).
2. **The cap.** Bound the funnel's parallel width to
   `min(available_parallelism, cap)` where `cap` comes from
   `LOOK_FUNNEL_THREADS` (env-tunable; default = available_parallelism,
   i.e. BEHAVIOR-PRESERVING unless the env is set). Implementation via
   the landed rayon-pool pattern (a scoped ThreadPoolBuilder around the
   funnel's parallel section) â€” never a global pool mutation.
3. **The measurement.** A `funnel_par_diag` LOOK_TRACE line at the
   funnel end: `threads_used`, `pair_wall_sum_us`, `funnel_wall_us`,
   `effective_parallelism = pair_wall_sum / funnel_wall` â€” the
   oversubscription term becomes a number.
4. **Thread-count independence is the pass bar.** The landed invariant
   (TOPO-PAR-1: counters thread-count-independent by construction) must
   hold for the WHOLE funnel: every door counter, every certificate
   field, every typed outcome IDENTICAL across
   `LOOK_FUNNEL_THREADS=1,2,4,default`. If any counter varies with the
   cap, that is a latent nondeterminism the packet must FIX (order the
   accumulation deterministically), not paper over â€” record which
   counters were order-sensitive and the fix.
5. **Scope guard.** No certification change, no schedule change, no
   counter semantics change beyond the new diag line. The cap is a
   scheduling resource bound (the PAR-1/cover-work-budget class:
   compute allowance, never a certificate predicate).

## Cost model

If H-wait is right, capping does not speed the funnel by itself â€” it
makes the WAIT visible and bounded, and the fixture suite's
`LOOK_FUNNEL_THREADS=1` run gives the true serial wall (the number the
RAM-cap arithmetic has been missing). Predicted: effective_parallelism
> logical cores today (the oversubscription smoking gun); pair elapsed
distribution tightens under a cap. FALSIFIER: the funnel_par_diag line
itself.

## Pass criterion

Fixtures green + determinism across cap settings + the post-fix census
reading `funnel_par_diag` with the oversubscription quantified (and, if
the census sets the cap, the wall delta recorded).

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   qtest green; clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` â€” does
   not block (recorded in the LEDGER).
2. Fixtures in `tests/lp_par_funnel1.rs`: (i) counters identical across
   LOOK_FUNNEL_THREADS=1/2/default on a fixed pair set (the pass bar);
   (ii) funnel_par_diag renders and effective_parallelism is computed;
   (iii) the cap is honored (threads_used <= cap); (iv) unset env â‡’
   byte-identical to landed behavior (equal-or-grown); (v) determinism.
3. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   The RESULT.json `"status"` field MUST be exactly `"done"` (lowercase)
   â€” the operator's landable-status list is closed. All cargo
   invocations go through the queue (the `cargo` on PATH IS the queue
   shim). Do not invoke cargo by absolute path; do not unset the shim.
   Write RESULT.json at the WORKTREE ROOT, not loop/results/.

```yaml
id:          LP-PAR-FUNNEL-1
contract:    [LP-PAR-FUNNEL-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-SEED-CLOSE-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_par_funnel1.rs
  - probe_out/
  - loop/results/LP-PAR-FUNNEL-1.json
read_allow:
  - loop/results/LP-FLUX-WAVE-CENSUS.json
tests_required: [truck123d/tests/lp_par_funnel1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn cover_jobs' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'trace_projection candidate_pairs' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn integrate_patches_global' truck123d/src/bd_bridge.rs"}
budget:      {turns: 20, ctx_tokens: 90000}
```
