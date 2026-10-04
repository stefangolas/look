# WORK PACKET LP-TRACE-EXIT-4 - attribute and fix the two top seal-failure sites; the atlas write set runs parallel to the facade chain

Status: **READY** (authored 2026-10-03 at HEAD 39face37). Class: design
(attribution-first + fix; the die-hard chain, fourth packet). Evidence:
the live door histogram (CENSUS-LOFT-MATCH, the freshest run) -
`exit_seal_sites: cofactor_tangent_seed=107, exits_lt_2=135,
rank_deficient=79` with `trace_exit_seeds=0, unresolved=165`. WRITE-SET
NOTE: the seal machinery lives in the atlas modules
(characteristic.rs/tangent_tube.rs) - this packet does NOT write
bd_bridge.rs, so it dispatches IN PARALLEL with the facade-chain
packets (the LP-LOFT-MATCH-2 serial chain).

## The two sites, mathematically

1. **`cofactor_tangent_seed=107`.** The trace seed's tangent is the
   cofactor vector tau* = the signed 3x3 minors of DG (ker DG, the
   Seed_Bottleneck_Theory section 2 construction). The route only
   reaches the trace AFTER `certify_direction_root` certifies the
   bootstrap root - and the Krawczyk certificate ASSERTS rank DF = 3
   plus d^T tau != 0 on the whole box. A degenerate cofactor tangent
   AT A CERTIFIED ROOT contradicts the certificate: either the tangent
   is computed at a different point than the certified one, the
   zero/finite test is wrong, or the certificate is unsound. The first
   two are detection defects (in scope); the third would be a
   soundness hole (escalate loudly).
2. **`exits_lt_2=135`.** Leaves whose trace seals fewer than the two
   boundary exits the route requires. Attribute per direction: which
   direction terminated, at what, and why (budget / boundary reach /
   anchor degeneracy / the direction loop's early break).

## Design (pre-made; the worker churns)

1. **Sub-tag the cofactor site.** The `cofactor_tangent_seed` failure
   site (tangent_tube.rs, the leaf-trace entry) gains per-reason
   sub-tags on the existing `exit_seal_diag` line: `zero_norm`,
   `non_finite`, `computation_refused` - plus the certified root's
   distance from the point where the tangent was evaluated.
2. **The in-scope fix for site 1.** Evaluate the cofactor tangent AT
   THE CERTIFIED ROOT (the certificate's point - the landed
   `critical_seed_from_certificate` output), not the float proposal;
   if the certificate asserts d^T tau != 0 on the box, the tangent at
   the certified point is provably non-degenerate - compute it there
   and transport. A `zero_norm` AT the certified point is a SOUNDNESS
   event: refuse the whole route with the loudest typed marker and
   STOP (escalate; do not paper over a lying certificate).
3. **Attribute and fix site 2.** Instrument the direction loop's
   termination per direction; fix the in-scope class (the LP-TRACE-
   EXIT-2/3 precedent: mis-named rejections); a direction that
   legitimately reaches the leaf boundary with a sealed exit is
   SUCCESS (the exits>=1 case may be a valid leaf outcome - check the
   landed contract: the route comment says "sealed at least two
   exits"; if the true requirement is two, attribute why the second
   never seals).
4. **Scope guard.** The Krawczyk certification chain is FROZEN. No
   bd_bridge.rs changes (the write set is atlas-only - this packet
   MUST NOT touch bd_bridge.rs; the door mirror of any new sub-tag
   reuses the landed exit_seal histogram machinery unchanged). Branch
   guard: a genuine-geometry finding => SPEC_GAP with the counts.

## Cost model

107 + 135 = 242 site-events over 165 unresolved leaves; if the
certified-point fix seals even the cofactor class, the histogram moves
and some die-hard leaves close (the TRACE-EXIT-2/3 precedent). The
falsifier: the fixture die-hards' histogram shifts from
cofactor_tangent_seed to sealed, and the next census's
`trace_exit_seeds` count is the row-level verdict.

## Pass criterion

Sub-tags landed + the site-1 fix demonstrated on the fixture die-hards
(the LP-TRACE-EXIT-2 bar: at least one formerly-unresolved leaf seals a
TraceExitSeed) + site-2 attributed + determinism + the atlas-only write
set respected (bd_bridge.rs untouched - assert in the fixtures).

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_trace_exit4.rs`: (i) the sub-tags render;
   (ii) the certified-root tangent fix seals a formerly-unresolved
   leaf; (iii) a lying-certificate fixture (if constructible) refuses
   with the loud typed marker; (iv) the site-2 attribution recorded;
   (v) determinism; (vi) bd_bridge.rs unchanged (source-pinned).
3. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-TRACE-EXIT-4
contract:    [LP-TRACE-EXIT-4]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-TRACE-EXIT-3]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/atlas/tangent_tube.rs
  - truck123d/tests/lp_trace_exit4.rs
  - probe_out/trace_exit4/
  - loop/results/LP-TRACE-EXIT-4.json
read_allow:
  - loop/results/CENSUS-LOFT-MATCH.json
tests_required: [truck123d/tests/lp_trace_exit4.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn continue_trace_leaf' truck123d/src/atlas/tangent_tube.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'cofactor_tangent' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 5, cmd: "grep -cE 'trace_exit_unresolved' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 22, ctx_tokens: 105000}
```
