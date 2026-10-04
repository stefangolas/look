# WORK PACKET LP-MIRROR-HYG-1 - the mirror-hygiene packet: diag summaries on the refusal path (trap 13), the soundness-marker wording restatement, the counter-mirror audit

Status: **READY** (authored 2026-10-04 at HEAD ad611aa6). Class: design
(hygiene: instrumentation placement + doc precision + a mirror audit; no
decision path changes). Evidence: (a) trap 13 - the seed-stage refusal
path exits BEFORE the bd_facts end-of-run dump renders, so the last
three censuses lost the refusal-site `envelope_diag` (the monocoque's
loft site was recovered only from the driver log's stderr tail; engine
cover's first census rendered NO envelope_diag at all); (b) the
session-67 diagnosis precision - the die-hard finding is that the SLAB
TRACER's regular-tangent assumption fails at rank-2 points, NOT that the
certificate lies, and the landed marker wording still says "contradicts
the certificate's rank assertion"; (c) the horizontal-spaces audit
(docs/CARRIER_COVERAGE_MATRIX.md section 3, item 3) - the observability
mirror: every counter mirrored + rendered + per-call attributed.

## Design (pre-made; the worker churns)

1. **Part A - the refusal path renders the diag summaries.** The
   end-of-run summaries (`emit_envelope_summary`, the exit_seal
   histogram mirror, `emit_net_memo_summary`, and any sibling emit_*
   functions that only render at the bd_facts end-of-run dump) must ALSO
   render when the run REFUSES: locate the door-level refusal return
   path (the seed-stage refusal that exits before the end-of-run dump)
   and call the same emit functions there, in the SAME stable order.
   Trace-off = no-op unchanged. The bar: a run that refuses still prints
   `envelope_diag` with the refusal-site attribution (the trap-13
   reproduction is engine cover's 0/506 run - its next census must carry
   the dump).
2. **Part B - the soundness-marker wording restatement.** The doc
   comments on the `soundness` field and the
   `certified_root_cofactor_zero` marker (tangent_tube.rs ~1133-1136 and
   ~1421-1425) say a zero cofactor tangent AT the certified root
   "contradicts the certificate's rank assertion". That is WRONG as
   stated: `certify_direction_root` certifies an isolated root of the
   *d-pinned* system, which is sound EVEN AT A TANGENCY (the pinning row
   regularizes it; it asserts rank of the PINNED system, not rank DF =
   3). What rank DF <= 2 at the root means is that the SLAB TRACER's
   regular-tangent assumption fails there. Restate both doc sites
   accordingly (the marker VALUE string stays byte-identical - the
   fixture and the door match on it; only the prose changes). No code
   behavior changes.
3. **Part C - the counter-mirror audit.** Sweep the census structs for
   counters that are INCREMENTED but never RENDERED on any diag line
   (the trap-4 class: a counter that reaches no reader is invisible
   work). For each: mirror it onto its family's diag line (or file it as
   a named vocabulary gap in the RESULT if rendering it is a design
   decision, never silent). Deliverable: the audit table (counter ->
   render site / gap) in RESULT.json notes + the missing mirrors landed.
   Scope: counters only - no new counters, no decision-path reads.
4. **Scope guard.** The atlas certification chain, the slab-chain
   machinery, and every refusal vocabulary stay UNCHANGED. vendor/truck
   untouched. All behavior with LOOK_TRACE unset is byte-identical. The
   marker value string `certified_root_cofactor_zero` is UNCHANGED
   everywhere it is matched.

## Cost model

Trap 13 cost three censuses their refusal-site evidence; Part A makes
that class structurally dead. Falsifier: a constructed refusal-path
fixture renders `envelope_diag` with the site attribution, and a
refusing scoped corpus run carries the dump (the engine-cover class).

## Pass criterion

Part A demonstrated on a refusing run (fixture + one scoped corpus
refusal), Part B landed with the marker string bit-identical, Part C's
audit table complete (every census counter accounted rendered-or-named),
determinism, byte-identity with the trace off.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_mirror_hyg1.rs`: (i) a refusal-path run renders
   the diag summaries (captured trace contains `envelope_diag` after the
   refusal); (ii) the summaries render in the same order on the refusal
   path as at end-of-run; (iii) the marker string
   `certified_root_cofactor_zero` is unchanged (source-pinned +
   behavior-pinned); (iv) the Part C audit table cites a render site for
   every counter in the swept structs (asserted over the census structs
   reachable from the emit functions); (v) trace-off no-op; (vi)
   determinism.
3. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-MIRROR-HYG-1
contract:    [LP-MIRROR-HYG-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-SLAB-CHAIN-1, LP-REFINE-ATTRIB-1, LP-PERF-INSTR-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/tangent_tube.rs
  - truck123d/tests/lp_mirror_hyg1.rs
  - probe_out/mirror_hyg1/
  - loop/results/LP-MIRROR-HYG-1.json
read_allow:
  - docs/CARRIER_COVERAGE_MATRIX.md
  - loop/results/CENSUS-ENGINE-COVER.json
  - docs/SEED_BOTTLENECK_THEORY.md
tests_required: [truck123d/tests/lp_mirror_hyg1.rs]
anchors:
  - {id: M1, min: 1, cmd: "grep -cE 'fn emit_envelope_summary' truck123d/src/bd_bridge.rs"}
  - {id: M2, min: 2, cmd: "grep -cE 'certified_root_cofactor_zero' truck123d/src/atlas/tangent_tube.rs"}
  - {id: M3, min: 1, cmd: "grep -cE 'pub soundness' truck123d/src/atlas/tangent_tube.rs"}
  - {id: M4, min: 5, cmd: "grep -cE 'exit_seal' truck123d/src/bd_bridge.rs"}
budget:      {turns: 16, ctx_tokens: 80000}
```
