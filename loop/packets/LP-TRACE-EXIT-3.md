# WORK PACKET LP-TRACE-EXIT-3 - name the other=152; per-site attribution; fix scoped by site

Status: **READY** (authored 2026-10-02 at HEAD f839c820). Class: design
(diagnosis-first + fix). Evidence: the LP-TRACE-EXIT-CENSUS on
f1/monocoque - `exit_seal_reasons: ordering_empty=13, other=152` with
`trace_exit_seeds=0`. The `Other` bucket is the DOMINANT failure mode
(152/165) and the door mirror aggregates by REASON only, so the site
tags (which already exist on every `exit_seal_diag` line and at every
increment site) never reached the dump. The known `Other` sites:
characteristic.rs `e4_gradient_unavailable` / `e4_tangent_degenerate` /
`e4_propose_failed` (bootstrap side, ~2444-2469) and tangent_tube.rs
`cofactor_tangent` degeneracies (~1125, ~1201) + `rank_deficient`
(~1159) (trace side).

## Design (pre-made; the worker churns)

1. **The mirror (the gap).** Extend the seed census with a per-site
   histogram for unresolved exits (`sites: BTreeMap<String, u64>`, the
   landed EnvelopeCensus sites-map pattern; Serialize + PartialEq),
   recorded in `note_trace_exit_unresolved` alongside the reason, merged
   componentwise, mirrored into the door counters, and rendered on the
   `exit_seal_diag`/bd_facts dump path in bd_bridge.rs. Unarmed runs
   byte-identical.
2. **The attribution run.** Arm the route on the monocoque row (the
   census recipe) and RECORD the per-site histogram in RESULT.json. If
   the worker environment cannot stage the row, construct fixture
   die-hards per the LP-TRACE-EXIT-2 authorized fallback and attribute
   on those; say so explicitly.
3. **The fix, scoped by site:**
   - `e4_gradient_unavailable` or `e4_propose_failed` DOMINATES -> the
     die-hard pairs lack a usable E4 net/proposal basin: the trace-exit
     route is structurally inert for them. That is a DESIGN question
     (a different bootstrap or a net extension) - STOP with SPEC_GAP
     and the per-site counts. Do NOT hack a proposal.
   - `cofactor_tangent` degeneracy DOMINATES -> if the degenerate point
     is an ANCHOR a certified step away from a regular point, a
     deterministic single-point resume (re-derive at the anchor's
     neighbor, certified before use) is IN SCOPE; if the degeneracy is
     the geometry, SPEC_GAP.
   - `rank_deficient` DOMINATES -> detection-class (LP-TRACE-EXIT-2's
     precedent): the rank test or its slab acceptance is mis-naming
     regular crossings. FIX IN SCOPE with the landed soundness
     invariants.
   - Mixed -> split the record honestly and scope each part; SPEC_GAP
     the design-class parts.
4. **Scope guard.** The certification chain (e4_propose /
   certify_direction_root / continue_trace structure) is FROZEN except
   where the attribution names it. THE BAR: on the attributed
   population, either >=1 formerly-unresolved leaf seals a TraceExitSeed
   (fixture or row), or the packet is an honest SPEC_GAP with the
   counts. A fix that changes no outcome is not a fix.

## Cost model

152/165 share the Other tag but almost certainly not one cause; the
per-site split is expected to concentrate (the census's every systematic
signature so far has). One dispatch names it; the fix-or-escalate
decision is mechanical from there.

## Pass criterion

Per-site histogram landed + mirrored + the attribution recorded + (if
in-scope) the bar met or an honest SPEC_GAP.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   the required suite green; clippy clean on the diff. Known
   pre-existing failure: `atlas_integrate_fold::two_cluster_union_decomposes_and_sums`
   does not block.
2. Fixtures in `tests/lp_trace_exit3.rs`: (i) the per-site histogram
   records and mirrors; (ii) the rendered dump names the dominant site;
   (iii) the attributed fixture's site class asserted; (iv) if in-scope,
   the seal bar; (v) unarmed byte-identity; (vi) determinism.
3. RESULT.json at the worktree root (per-site counts inline). COMMIT
   BEFORE writing RESULT.json. Status exactly `"done"`. All cargo
   through the queue shim. RESULT at the WORKTREE ROOT.

```yaml
id:          LP-TRACE-EXIT-3
contract:    [LP-TRACE-EXIT-3]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-TRACE-EXIT-2]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/atlas/tangent_tube.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_trace_exit3.rs
  - probe_out/
  - loop/results/LP-TRACE-EXIT-3.json
read_allow:
  - loop/results/CENSUS-TRACE-EXIT.json
tests_required: [truck123d/tests/lp_trace_exit3.rs]
anchors:
  - {id: A1, min: 6, cmd: "grep -cE 'note_trace_exit_unresolved' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 2, cmd: "grep -cE 'ExitSealReason::Other' truck123d/src/atlas/tangent_tube.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'exit_seal_reasons' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 24, ctx_tokens: 110000}
```
