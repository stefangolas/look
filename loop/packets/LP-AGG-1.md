# WORK PACKET LP-AGG-1 — per-funnel-call summary lines: split the row-level counter aggregates

Status: **READY** (authored 2026-09-30 at HEAD bea880c5). Class:
mechanical (telemetry). Evidence: the standing accounting trap — the
door counters aggregate across the SEVERAL funnel calls a model build
makes (STATE: "the E4 proposal counter 9,720 aggregates across multiple
funnel calls; per-call accounting is not separated"; 141 totality vs the
cut's own distribution; the seeds_certified-vs-pairs confusions of
session 65 were all aggregation artifacts). The per-pair `pair_ledger`
lines exist, but there is no per-FUNNEL-CALL roll-up.

## Design (fully mechanical)

1. **The funnel-call ordinal.** The candidate loop that owns
   `stage_seed_begin` (bd_bridge.rs ~24582) gains a monotonically
   increasing `funnel_call_ordinal` (a thread-local or a counter on the
   enclosing scope — the build's ops are serial per the door; the
   ordinal is stable within a run).
2. **The roll-up line.** At each funnel call's end, emit ONE
   `funnel_diag` LOOK_TRACE line:
   `funnel_diag op=<ordinal> candidates=<n> hull_excluded=<n>
   seed_certified=<n> seed_certified_empty=<n> seed_refused=<n>
   refusal_codes=<histogram> seed_us=<us> projection_refused=<n>
   certified_curve_free=<n>` — every field sourced from counters that
   already exist at that scope (reuse; do not duplicate counting logic).
   Exact keys, stable order (the door conventions).
3. **Scope guard.** No behavior change; the line is LOOK_TRACE-gated;
   existing keys untouched (append-only conventions everywhere). This
   makes the 9,720-E4 / 141-totality aggregates decomposable per call
   in every future census, retroactively explaining the session-65
   confusions.

## Cost model

Trivial. Value: every aggregate in every future census decomposes per
op; the arithmetic-identity provenance discipline gets its per-call
grain.

## Pass criterion

Fixtures green + the next census: one `funnel_diag` line per funnel
call, sums matching the door totals (the identity check is the pass
bar: per-op sums == the aggregate, exactly).

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   qtest green; clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` — does
   not block (recorded in the LEDGER).
2. Fixtures in `tests/lp_agg1.rs`: (i) a multi-op build emits one
   funnel_diag per call with ordinals 0..N-1; (ii) the per-op sums equal
   the door aggregate for every rendered field (the identity); (iii)
   LOOK_TRACE unset ⇒ byte-identical; (iv) determinism.
3. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   The RESULT.json `"status"` field MUST be exactly `"done"` (lowercase)
   — the operator's landable-status list is closed. All cargo
   invocations go through the queue (the `cargo` on PATH IS the queue
   shim). Do not invoke cargo by absolute path; do not unset the shim.
   Write RESULT.json at the WORKTREE ROOT, not loop/results/.

```yaml
id:          LP-AGG-1
contract:    [LP-AGG-1]
class:       mechanical
crates:      [truck123d]
needs:       []
depends_on:  [LP-H7-RENDER-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_agg1.rs
  - probe_out/
  - loop/results/LP-AGG-1.json
read_allow:
  - loop/results/LP-FLUX-WAVE-CENSUS.json
tests_required: [truck123d/tests/lp_agg1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'trace_projection candidate_pairs' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'stage_seed_begin' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn emit_pair_ledger' truck123d/src/bd_bridge.rs"}
budget:      {turns: 12, ctx_tokens: 60000}
```
