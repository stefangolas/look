# WORK PACKET LP-REFINE-ATTRIB-1 - sub-tag and fix refine_curved_loops's failure modes on the mono_tub stacks

Status: **READY** (authored 2026-10-04 at HEAD 368d4895). Class: design
(attribution-first + fix; the facade walk, next packet after LP-LOFT-MATCH-2).
Evidence: `loop/results/CENSUS-MATCH-2.json` (LP-MATCH-2-CENSUS, HEAD
48711ae6): f1/monocoque refused with
`envelope_diag total=7 cases=[NonCanonicalCarrier=7]`, every event
`detail=LoftSectionMismatch` at the loft stack site (then numbered
bd_bridge.rs:5928; at the authoring HEAD the surfaces are the substation's
span check at ~5871 and the `loft_sections` wrappers at ~6067/6080). The
session-67 attribution: `refine_curved_loops` ITSELF fails on the
mono_tub stacks. No per-reason evidence exists yet - this packet names it.

## The three failure-mode hypotheses (pre-made; attribute first, fix per attribution)

1. **H1 - polygon-mixed stacks skip refinement.** The refinement gate in
   `loft_sections` keys on STATION 0 only
   (`if loops[0].kind == LoopKind::Curved`). A stack whose station 0 is
   polygon/circle with curved later stations never refines; the guard's
   station-0 kind branch then refuses (a polygon branch demanding equal
   vertex counts against curved stations, or the curved branch entered
   with unrefined unequal counts). The diag must carry the full station
   kind vector + per-station segment counts, so H1 is visible
   immediately.
2. **H2 - seam misalignment.** `loop_join_fractions` is computed per
   station from the station's recorded seam. Misaligned seams shift a
   station's join fractions, and the union join set can then fail the
   span check (`unique.len() < 2 || unique[0] != 0.0 ||
   unique[last] != 1.0`) inside `refine_curved_loops` - the
   `LoftSectionMismatch` refuse at ~5871. The diag must carry the
   per-station join-fraction summary (count, min, max) and the failing
   span evidence.
3. **H3 - join parameters out of segment range.** The refinement's
   inner loop maps a union join fraction to a station segment via
   `segment_index_at(fractions, g0)`; a fraction at/after a station's
   final fraction (numerical, or an H2 shift) indexes the wrong segment
   or runs out of range. The diag must name the offending fraction and
   the station's last fraction when this class fires.

## Design (pre-made; the worker churns)

1. **Per-event sub-tag lines, at the refuse sites.** Every refusal path
   in `refine_curved_loops` and `loft_sections` emits its own
   `[trace] loft_refuse_diag reason=<tag> ...` line ADJACENT TO the
   refuse (the `envelope_refuse!` per-event precedent - the evidence
   must survive the early exit; trap 13). Tags: `segments_missing`,
   `empty`, `join_fractions_none`, `join_span_degenerate` (with
   unique.len/unique[0]/unique[last]), `refine_skipped_kind0_not_curved`
   (H1: the 6066 gate skipped refinement and the guard refused after -
   include the station kind vector), `guard_refused_after_refine`,
   `index_out_of_range` (H3, with the fraction and the station's last
   fraction). Each line also carries the station kind vector and the
   per-station segment counts - one line names the failing stack's
   shape. Trace-off = no-op (the landed `emit_net_memo_summary` pattern:
   the production path allocates nothing).
2. **The fix, scoped to the attribution.** Exactly one hypothesis will
   dominate the mono_tub stacks; fix that one:
   * H1: extend the refinement gate to ANY stack containing at least one
     Curved station (polygons join as line segments - a line splits
     exactly at a join fraction, the same exactness law as
     LP-LOFT-MATCH-1), and admit the refined mixed stack through the
     curved-branch guard rules. All-polygon/circle stacks keep the
     landed fast path bit-identically.
   * H2: normalize each station's join fractions to a canonical seam
     (the landed `loft_seam_mismatch` alignment applied before the union)
     so misaligned seams cannot corrupt the join set.
   * H3: derive the segment index by membership over the station's own
     fraction list (monotone search with the last-segment closed), and
     refuse typed with the diag tag only when a fraction is genuinely
     outside [0,1].
   The other two hypotheses get their sub-tags and stay un-fixed unless
   the attribution names them too.
3. **Scope guard.** The atlas certification chain is FROZEN - no
   atlas/*.rs changes. vendor/truck untouched. Every stack that is
   admitted TODAY must remain admitted with BIT-IDENTICAL output (the
   fix only moves refuses into admits; it never changes an admitted
   stack's geometry). Escalate loudly (SPEC_GAP) if the attribution says
   the failing stacks are genuinely non-canonical (the capability
   boundary is a legitimate product state - do not approximate).

## Cost model

7 envelope_refuse events on the monocoque row, all one site: if the
attributed fix un-refuses the mono_tub stacks, the row's next verdict
moves off `refused` at the loft gate (census 7 reads the prism facts
after). The falsifier: the `loft_refuse_diag` line fires on the live
corpus fixture and names ONE tag; after the fix the same run shows zero
loft-site envelope events.

## Pass criterion

The sub-tag lines landed + the attribution named on the live fixture
(scoped census-driver run of f1/monocoque with LOOK_TRACE=1 - the driver
and row config are in read_allow) + the scoped fix demonstrated (a
fixture reproducing the attributed class un-refuses with exact output) +
already-admitted stacks byte-identical + determinism.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_refine_attrib1.rs`: (i) each sub-tag fires on a
   constructed stack of its class; (ii) the attributed mono_tub class
   (whatever the scoped run named) un-refuses with exact geometry;
   (iii) an already-admitted stack is bit-identical pre/post (pin with a
   golden digest); (iv) the diag is a no-op with the trace off; (v)
   determinism.
3. The scoped census-driver run's diag line (the attribution evidence)
   filed to `probe_out/refine_attrib1/`.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-REFINE-ATTRIB-1
contract:    [LP-REFINE-ATTRIB-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-LOFT-MATCH-2]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_refine_attrib1.rs
  - probe_out/refine_attrib1/
  - loop/results/LP-REFINE-ATTRIB-1.json
read_allow:
  - loop/results/CENSUS-MATCH-2.json
  - loop/scripts/census_row_driver.py
tests_required: [truck123d/tests/lp_refine_attrib1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn refine_curved_loops' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn loft_sections' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn loft_match_guard_refined' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 5, cmd: "grep -cE 'LoftSectionMismatch' truck123d/src/bd_bridge.rs"}
budget:      {turns: 22, ctx_tokens: 100000}
```
