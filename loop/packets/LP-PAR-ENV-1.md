# WORK PACKET LP-PAR-ENV-1 - fold: cap the funnel's data-parallel width + instrument the facade envelope path

Status: **BOOKED** (authored 2026-10-01 at HEAD 49573e97, folding LP-PAR-FUNNEL-1
+ LP-ENV-1 - both are instrumentation-only with identical write sets, so one
dispatch replaces two; H7-RENDER-1 is the fold precedent). Class: design
(perf + telemetry). Reference: the superseded packets'
specs are preserved verbatim below as Part A / Part B; the archived
PAR-FUNNEL-1 attempt diff (`loop/slots/2/abandoned-20261001-203128.patch`
+ `-untracked/`, against base 1dbd62e3) is REFERENCE MATERIAL ONLY - the
fresh base (post ARM-2) may not apply it cleanly; re-implement on the
fresh base with the archive as the guide.

## Part A - the funnel cap + the scheduler term (was LP-PAR-FUNNEL-1)

Evidence: the H5 RIP-sampler batches - ~96% of thread samples were
foreign (wait/interpreter) across ~45 funnel threads on a machine with
far fewer logical cores; pair `seed_diag` elapsed carries a
queue-inflation term (candidate 230: 89.8s elapsed, <0.5s of named-timer
work). The funnel oversubscribes and the wall carries an unquantified
scheduler term.

1. **Find the parallel site.** The funnel's candidate-level data
   parallelism (the ~45 threads - locate the rayon pool / spawn site
   that owns it; the landed precedent is `cover_jobs`' rayon usage,
   bd_bridge.rs ~17550, and the TOPO-PAR-1 conventions).
2. **The cap.** Bound the funnel's parallel width to
   `min(available_parallelism, cap)` where `cap` comes from
   `LOOK_FUNNEL_THREADS` (env-tunable; default = available_parallelism,
   i.e. BEHAVIOR-PRESERVING unless the env is set). Implementation via
   the landed rayon-pool pattern (a scoped ThreadPoolBuilder around the
   funnel's parallel section) - never a global pool mutation.
3. **The measurement.** A `funnel_par_diag` LOOK_TRACE line at the
   funnel end: `threads_used`, `pair_wall_sum_us`, `funnel_wall_us`,
   `effective_parallelism = pair_wall_sum / funnel_wall` - the
   oversubscription term becomes a number.
4. **Thread-count independence is the pass bar.** The landed invariant
   (TOPO-PAR-1: counters thread-count-independent by construction) must
   hold for the WHOLE funnel: every door counter, every certificate
   field, every typed outcome IDENTICAL across
   `LOOK_FUNNEL_THREADS=1,2,4,default`. If any counter varies with the
   cap, that is a latent nondeterminism the packet must FIX (order the
   accumulation deterministically), not paper over - record which
   counters were order-sensitive and the fix.
5. **Scope guard.** No certification change, no schedule change, no
   counter semantics change beyond the new diag line. The cap is a
   scheduling resource bound (compute allowance, never a certificate
   predicate).

Cost model: capping does not speed the funnel by itself - it makes the
WAIT visible and bounded, and the `LOOK_FUNNEL_THREADS=1` run gives the
true serial wall (the number the RAM-cap arithmetic has been missing).
Predicted: effective_parallelism > logical cores today; pair elapsed
distribution tightens under a cap. FALSIFIER: the funnel_par_diag line
itself.

## Part B - the envelope attribution (was LP-ENV-1)

Evidence: the monocoque row completes 553s of funnel work and refuses
at the facade with `E_UNSUPPORTED_ENVELOPE` (`Refusal::UnsupportedEnvelope`,
bd_bridge.rs - 61 sites, `EnvelopeCase` 59 uses), and the path emits
ZERO trace diagnostics - the terminal gate for every corpus row is
completely dark. NO fix is claimed: the deliverable is the named case.

1. **Site instrumentation.** Every `Refusal::UnsupportedEnvelope(...)`
   construction site (~866, ~902, ~1727, ~1815, ~2371, and any others
   the grep finds - enumerate them) gains a LOOK_TRACE-gated diag line
   BEFORE the return:
   `envelope_refuse site=<file:line-token> case=<EnvelopeCase debug>
   detail=<the case's payload>`, where detail carries whatever the site
   has locally (patch degrees, carrier class, weight signs, the
   digest/id of the offending input - copy the landed diag-line
   conventions; exact keys, stable order).
2. **The census.** An `EnvelopeCensus` (thread-local, the landed
   pattern): per-`EnvelopeCase` counters + a sites-hit map, rendered on
   an `envelope_diag` line at the bd_facts end-of-run dump (trap 4:
   rendered, or it does not exist). Serde + PartialEq per the door
   conventions.
3. **The attribution run.** Stage the row (the 2B recipe: release build
   via the queue, pyd staged, `python corpus/ttc/door.py` on
   f1/monocoque with LOOK_TRACE=1, ONE run, ceiling 900 - the driver
   script `loop/scripts/census_row_driver.py --runs 1` or the direct
   door invocation through the queue shim) and RECORD in RESULT.json:
   the firing `EnvelopeCase`(s), the site(s), and the detail payloads.
   If the worker environment cannot run the row, the instrumentation
   still lands and RESULT.json says `attribution: deferred to census`
   - the post-landing census reads it.
4. **Scope guard.** NO behavior change: every refusal kind, every
   control flow, every acceptance unchanged. All instrumentation is
   additive and LOOK_TRACE-gated. Do NOT fix or extend any envelope
   case - the fix is a separate packet authored against the attribution.

Cost model: trivial. The value: converts the terminal gate from a
mystery into a named case with a site and a payload - the input to the
fix decision.

## Pass criterion

Part A fixtures green + determinism across cap settings; Part B fixtures
green + the instrumentation renders on the door dump + the attribution
(worker-run or census) names the case. Parts adjudicate independently:
a Part A failure does not block landing Part B green and vice versa
(record the split in RESULT.json; status stays exactly `"done"` only if
BOTH parts' done-when bars hold, else the failing part is recorded and
the packet does not land - no partial status tokens).

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   qtest green; clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` - does
   not block (recorded in the LEDGER).
2. Fixtures in `tests/lp_par_funnel1.rs` (Part A): (i) counters
   identical across LOOK_FUNNEL_THREADS=1/2/default on a fixed pair set
   (the pass bar); (ii) funnel_par_diag renders and
   effective_parallelism is computed; (iii) the cap is honored
   (threads_used <= cap); (iv) unset env = byte-identical to landed
   behavior (equal-or-grown); (v) determinism.
3. Fixtures in `tests/lp_env1.rs` (Part B): (i) each instrumented site
   renders its diag line under LOOK_TRACE when the refusal fires (drive
   the landed refusal paths - reuse the existing envelope fixtures if
   any; otherwise construct the minimal failing input per site); (ii)
   the census renders per-case counts; (iii) LOOK_TRACE unset = zero
   overhead and zero lines (byte-identical outputs); (iv) determinism.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   The RESULT.json `"status"` field MUST be exactly `"done"` (lowercase)
   - the operator's landable-status list is closed. All cargo
   invocations go through the queue (the `cargo` on PATH IS the queue
   shim). Do not invoke cargo by absolute path; do not unset the shim.
   Write RESULT.json at the WORKTREE ROOT, not loop/results/.

```yaml
id:          LP-PAR-ENV-1
contract:    [LP-PAR-ENV-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-FLUX-ARM-2]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_par_funnel1.rs
  - truck123d/tests/lp_env1.rs
  - probe_out/
  - loop/results/LP-PAR-ENV-1.json
read_allow:
  - loop/results/LP-FLUX-WAVE-CENSUS.json
  - loop/slots/2/abandoned-20261001-203128.patch
tests_required: [truck123d/tests/lp_par_funnel1.rs, truck123d/tests/lp_env1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn cover_jobs' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'trace_projection candidate_pairs' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn integrate_patches_global' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 50, cmd: "grep -cE 'UnsupportedEnvelope' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 50, cmd: "grep -cE 'EnvelopeCase' truck123d/src/bd_bridge.rs"}
budget:      {turns: 30, ctx_tokens: 140000}
```
