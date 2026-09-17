# WORK PACKET LP-ADM-2H-TRACE-PROJECTION — stage H: the certified patch-to-ChartProjection trace projection

Chain: 2A -> 2B -> 2C -> 2D -> 2E, **2H (this)**. LP-ADM-2C's honest
finding: the landed patch-level `candidate_ssi` is a per-pair verdict
plus a certified fragment-COUNT proxy — no geometric `PairFragment`
reaches the stitcher, because no code projects a candidate pair's
certified contact geometry into a `ChartProjection`. Real rows stitch
zero components (recorded 0/0 on f1/monocoque and f1/engine_cover).
2H is that projection: the booked corpus enabler. For each transversal
candidate patch pair it builds the CT-402c projection coverage, marches
the certified graph charts into `ProjectedTrace` polylines with
CERTIFIED half-widths, assembles the `ChartProjection`, runs the landed
`run_candidate_ssi`, attaches certified endpoint provenance (the patch
-seam identities the 2C stitcher requires), and reports the row-level
stitched census. No new SSI theory: composition of landed certificates
(addendum section 24-C, the CT-500 composition step).

Scope guard: ~300-500 production LOC (the marching leaf and the
bd_bridge wiring; the suite is extra).

```yaml
id:          LP-ADM-2H-TRACE-PROJECTION
contract:    [LP-ADM-2H-TRACE-PROJECTION]
class:       design
crates:      [truck123d]
depends_on:  [LP-ADM-2C-CERTIFIED-STITCHING]
write_allow:
  - truck123d/src/atlas/trace_march.rs
  - truck123d/src/atlas/mod.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lpadm_2h_trace_march.rs
read_allow:
  - docs/CONTACT_ATLAS_SPEC.md
  - docs/LP_ADM_1A_TOPOLOGY_ADDENDUM.md
  - loop/results/LP-ADM-2B-PARALLEL-CANDIDATE-SSI.json
  - loop/results/LP-ADM-2C-CERTIFIED-STITCHING.json
tests_required: [truck123d/tests/lpadm_2h_trace_march.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'pub fn certify_chart' truck123d/src/atlas/chart_inclusion.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'pub fn cover_projection' truck123d/src/atlas/coverage.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'pub fn run_candidate_ssi' truck123d/src/atlas/arrangement.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'pub fn stitch' truck123d/src/atlas/arrangement.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn candidate_ssi' truck123d/src/bd_bridge.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

## Pre-made judgements

1. **2H is composition, not new theory.** Every geometric fact must come
   from a landed certificate: `cover_projection` totality (CT-402c),
   `certify_chart`'s Krawczyk containment (spec section 8),
   `candidate_pair_verdict`'s transversality floor, and 2C's
   certified-evidence join rule. No approximate spatial join may be
   introduced at any level (addendum section 6: proximity never
   certifies).
2. **The CT-500 registration edit is part of this packet.** The Wave-4
   leaves (`margin`, `chart_inclusion`, `coverage`, `arrangement`) are
   NOT declared by the frozen CT-000 spine (`truck123d/src/atlas/mod.rs`
   declares only `contract`, `refusal`, `scheduler`), so nothing outside
   `#[path]` suites can reach them. The end-to-end wiring this packet is
   REQUIRES declaring the composed leaves plus the new `trace_march`
   leaf: additive `pub mod` lines ONLY — no reorder, no deletion, no
   solver-path change. The wired path stays inert outside LOOK_TRACE
   (the 2B census precedent): the production boolean funnel is
   untouched, and nothing new runs without the trace.
3. **The trace tube is certified, never fitted.** A marched vertex is
   the nominal graph point; its `half_width` is the certified
   graph/krawczyk-box bound carried through the projection with outward
   rounding (spec section 10: the projection to the source plane is
   non-expansive, so the 3-D certified radius bounds the projected one).
   A chart whose certificate does not bound the emitted vertex refuses
   typed — no silent widening, no fitted tolerance.
4. **Endpoint provenance is the deliverable the stitcher lacked.** A
   trace endpoint whose chart box touches an operand's patch-boundary
   face emits `FragmentEndpoint::on_seam` with a deterministic,
   content-derived seam identity for the shared boundary curve (operand
   tag + the two patch indices sharing the edge + the shared parameter
   edge). Fragments from DIFFERENT candidate pairs certify-join across
   that boundary ONLY through this identity; a pair-local closed
   component's interior endpoints are `bare`; `on_curve` keeps 2C's
   within-pair parametric meaning. If the landed endpoint vocabulary
   needs an adaptation to carry cross-pair seam identity, adapt to the
   LANDED shape and record it — the semantics (certified incidence only)
   are the contract, not the prose.
5. **Determinism.** Charted boxes chain by marching-coordinate interval
   adjacency in canonical (interval, box id) order; components are
   numbered by their smallest member; the row-level census carries the
   2C-style content fingerprint. Identical input gives identical output.
6. **Honest reporting.** The row-level report extends the landed 2B
   census additively (new fields or a new report struct — adapt to the
   landed shape). Zero stitched components on a real row is a REPORT,
   never a loosened join rule; the 2C negative tests stand verbatim.

## Done-when

1. check/fmt green; the new suite green on BOTH dev and
   `--profile quick`.
2. `truck123d/tests/lpadm_2h_trace_march.rs` green (NEW FILE):
   (a) a synthetic transversal patch pair (known crossing) ->
       `cover_projection` -> certified charts -> marched traces ->
       `ChartProjection` -> `run_candidate_ssi` produces certified
       `PairFragment`s (non-empty crossings) -> `stitch()` yields at
       least one component;
   (b) two synthetic pairs sharing one operand patch-boundary curve
       join into ONE component through the `on_seam` identity — the
       load-bearing cross-pair join;
   (c) two endpoints coinciding by proximity WITHOUT the seam identity
       still refuse (2C's negative test holds end to end);
   (d) a tangential candidate (below the landed transversality floor)
       produces no trace — the refusal is typed and propagates;
   (e) a non-total coverage refuses typed (`ProjectionRefusal`
       propagates; no partial trace is fabricated from a refused
       coverage);
   (f) determinism: identical input gives identical graph, census, and
       fingerprint across repeated runs.
3. Existing suites green unmodified (`lpadm_2b_candidate_ssi`,
   `lpadm_2c_stitching`, `atlas_arrangement`, `atlas_coverage`,
   `atlas_events`, `atlas_chart_inclusion` — whatever the registered
   names are, they must pass unmodified).
4. **Corpus census** (LOOK_TRACE; staged release pyd built fresh from
   HEAD, the installed pyd untouched): `f1/monocoque` and
   `f1/engine_cover` record per-row stitched component and closed-loop
   counts, charted/excluded/junction box counts, and the march cost.
   The expected honest shape is non-zero components (2B: 179/6479
   transversal pairs, 495/30263 fragment proxy); a zero is reported
   honestly with the blocking stage named, never manufactured. Door
   runs serial, fresh python per row, 120 s cap; `f1/cockpit`
   unregressed (bit-identical).
5. `cargo clippy -p truck123d --lib --locked` clean on the diff.
6. `RESULT.json` at the worktree root. **COMMIT BEFORE RESULT.**

## House rules

cargoq shim; H-3 same-line opt-outs; no `vendor/truck/**` or
`corpus/ttc/**` edits; door runs serial, never concurrent; determinism
discipline. Adapt to the LANDED representation and record the
adaptation: the certificate chain (coverage -> chart -> verdict ->
join) is the contract, not the spec prose's variable names. If the
landed `ContactSystem` coordinate convention makes the 2-D projection
ill-defined (e.g. the marching coordinate coincides with a projection
axis), record the derivation and adapt — refuse rather than guess.
