# WORK PACKET LP-ENV-1 â€” instrument the facade envelope path; attribute the monocoque's E_UNSUPPORTED_ENVELOPE

Status: **SUPERSEDED** (folded into LP-PAR-ENV-1, 2026-10-01) (authored 2026-09-30 at HEAD bea880c5). Class: design
(telemetry + attribution). Evidence: the monocoque row completes
553s of funnel work and refuses at the facade with
`E_UNSUPPORTED_ENVELOPE` (`Refusal::UnsupportedEnvelope`,
bd_bridge.rs â€” 61 sites, `EnvelopeCase` 59 uses), and the path emits
ZERO trace diagnostics â€” the terminal gate for every corpus row is
completely dark. No fix is claimed in this packet: the deliverable is
the named case.

## Design (pre-made; the worker churns)

1. **Site instrumentation.** Every `Refusal::UnsupportedEnvelope(...)`
   construction site (~866, ~902, ~1727, ~1815, ~2371, and any others
   the grep finds â€” enumerate them) gains a LOOK_TRACE-gated diag line
   BEFORE the return:
   `envelope_refuse site=<file:line-token> case=<EnvelopeCase debug>
   detail=<the case's payload>`, where detail carries whatever the site
   has locally (patch degrees, carrier class, weight signs, the
   digest/id of the offending input â€” copy the landed diag-line
   conventions; exact keys, stable order).
2. **The census.** An `EnvelopeCensus` (thread-local, the landed
   pattern): per-`EnvelopeCase` counters + a sites-hit map, rendered on
   a `envelope_diag` line at the bd_facts end-of-run dump (trap 4:
   rendered, or it does not exist). Serde + PartialEq per the door
   conventions.
3. **The attribution run.** Stage the row (the 2B recipe: release build
   via the queue, pyd staged, `python corpus/ttc/door.py` on
   f1/monocoque with LOOK_TRACE=1, ONE run, ceiling 900 â€” the driver
   script `loop/scripts/census_row_driver.py --runs 1` or the direct
   door invocation through the queue shim) and RECORD in RESULT.json:
   the firing `EnvelopeCase`(s), the site(s), and the detail payloads.
   If the worker environment cannot run the row, the instrumentation
   still lands and RESULT.json says `attribution: deferred to census`
   â€” the post-landing census reads it.
4. **Scope guard.** NO behavior change: every refusal kind, every
   control flow, every acceptance unchanged. The instrumentation is
   additive and LOOK_TRACE-gated. Do NOT fix or extend any envelope
   case â€” the fix is a separate packet authored against the attribution.

## Cost model

Trivial. The value: converts the terminal gate from a mystery into a
named case with a site and a payload â€” the input to the fix decision.

## Pass criterion

Fixtures green; the instrumentation renders on the door dump; the
attribution (worker-run or census) names the case.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   qtest green; clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` â€” does
   not block (recorded in the LEDGER).
2. Fixtures in `tests/lp_env1.rs`: (i) each instrumented site renders
   its diag line under LOOK_TRACE when the refusal fires (drive the
   landed refusal paths â€” reuse the existing envelope fixtures if any;
   otherwise construct the minimal failing input per site); (ii) the
   census renders per-case counts; (iii) LOOK_TRACE unset â‡’ zero
   overhead and zero lines (byte-identical outputs); (iv) determinism.
3. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   The RESULT.json `"status"` field MUST be exactly `"done"` (lowercase)
   â€” the operator's landable-status list is closed. All cargo
   invocations go through the queue (the `cargo` on PATH IS the queue
   shim). Do not invoke cargo by absolute path; do not unset the shim.
   Write RESULT.json at the WORKTREE ROOT, not loop/results/.

```yaml
id:          LP-ENV-1
contract:    [LP-ENV-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-SEED-CLOSE-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_env1.rs
  - probe_out/
  - loop/results/LP-ENV-1.json
read_allow:
  - loop/results/LP-FLUX-WAVE-CENSUS.json
tests_required: [truck123d/tests/lp_env1.rs]
anchors:
  - {id: A1, min: 50, cmd: "grep -cE 'UnsupportedEnvelope' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 50, cmd: "grep -cE 'EnvelopeCase' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'trace_projection candidate_pairs' truck123d/src/bd_bridge.rs"}
budget:      {turns: 20, ctx_tokens: 90000}
```
