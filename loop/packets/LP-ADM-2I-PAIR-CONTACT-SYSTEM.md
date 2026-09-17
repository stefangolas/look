# WORK PACKET LP-ADM-2I-PAIR-CONTACT-SYSTEM — the certified R^4 pair contact system and its reduction to the landed chart machinery

Chain: 2A -> 2B -> 2C -> 2D -> 2E, 2H -> **2I (this)**. LP-ADM-2H landed the
full projection->march->provenance->stitch composition and named its own
blocker: the landed `ContactSystem` is `F : R^3 -> R^2` (two equations,
three variables), while a candidate patch pair's contact system is
`G(u,v,s,t) = P_p(u,v) - P_q(s,t) : R^4 -> R^3` (three equations, four
variables). This packet supplies the missing piece: a certified reduction
of `G` to the landed `ContactSystem` shape, certified seed sourcing per
pair, and the LOOK_TRACE census wiring that runs the whole projection
arm on real rows. Deliverable: non-zero stitched components on
`f1/monocoque` (and `f1/engine_cover` within budget) — or the honest
typed refusal naming the exact blocking stage. No new SSI theory: one
certified scalar elimination, composed with the landed certificates.

Scope guard: ~300-500 production LOC.

```yaml
id:          LP-ADM-2I-PAIR-CONTACT-SYSTEM
contract:    [LP-ADM-2I-PAIR-CONTACT-SYSTEM]
class:       design
crates:      [truck123d]
depends_on:  [LP-ADM-2H-TRACE-PROJECTION]
write_allow:
  - truck123d/src/atlas/pair_system.rs
  - truck123d/src/atlas/trace_march.rs
  - truck123d/src/atlas/mod.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lpadm_2i_pair_system.rs
read_allow:
  - docs/CONTACT_ATLAS_SPEC.md
  - docs/LP_ADM_1A_TOPOLOGY_ADDENDUM.md
  - loop/results/LP-ADM-2H-TRACE-PROJECTION.json
  - loop/results/LP-ADM-2D-CUT-GRAPH-REGIONS.json
tests_required: [truck123d/tests/lpadm_2i_pair_system.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'pub trait ContactSystem' truck123d/src/atlas/chart_inclusion.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'pub fn project_pair' truck123d/src/atlas/trace_march.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'pub fn cover_projection' truck123d/src/atlas/coverage.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'SeamIdentity' truck123d/src/atlas/trace_march.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn candidate_ssi' truck123d/src/bd_bridge.rs"}
  - {id: A6, min: 1, cmd: "grep -cE 'pub fn certify_chart' truck123d/src/atlas/chart_inclusion.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

## Pre-made judgements

1. **The reduction is a certified scalar elimination, not a
   generalization of landed code.** Primary route: pick the elimination
   equation component `e` (canonical first whose interval partial
   `dG_e/dt` excludes zero over the working box) and eliminate `t` by the
   implicit function theorem — the scalar equation `G_e(u,v,s,t) = 0`
   defines `t = phi(u,v,s)`, certified over a box by one
   interval-Newton/Krawczyk step on the scalar equation (the house
   `certify_chart` preconditioner style). The reduced system
   `F(u,v,s) = (G_a(u,v,s,phi), G_b(u,v,s,phi))` for the remaining two
   components is `R^3 -> R^2` — exactly the landed trait — with phi's
   certified range carried into every interval evaluation with outward
   rounding. Generalizing the chart machinery itself to R^4 is the
   recorded alternative and is OUT OF SCOPE; take it only if the
   elimination fails its derivation on the tested regime, and record why.
2. **Seeds are certified, never approximated.** Candidate seeds come
   from the landed broad-phase evidence (the `hull_contact_fragments`
   leaf boxes behind the certified fragment-count proxy): refine each
   candidate by a certified interval-Newton solve of the reduced system
   with one coordinate fixed by the canonical order (a 2x2 square
   solve), keep it only if the Krawczyk certificate proves a root. A
   pair with no certified seed refuses typed — a guessed seed poisons
   every certificate downstream.
3. **The projection plane convention carries through:** the reduced
   coordinates are `(u, v, s)` and the source operand's `(u, v)` is the
   projection plane (2H's fixed axes-0,1 convention); `t` is recovered
   through phi. A chart whose marching coordinate is inconsistent with
   this plane refuses `MixedMarching` (the landed refusal, not a new
   one).
4. **The census is additive and LOOK_TRACE-gated** (the 2B precedent):
   after a candidate pair's transversal verdict, the projection arm runs
   `project_pair` with the reduced system, collects row-wide
   `PairSsi`s, and reports the stitched census through `stitch_pairs`.
   The production boolean funnel is untouched; nothing new runs without
   the trace.
5. **Budget honesty at corpus scale.** engine_cover has 6479 transversal
   pairs; the addendum's P1 parallelism is permitted at the pair level
   but is an option, not an obligation. If the summed projection wall
   threatens the 120 s door ceiling, record the measured per-pair walls
   and the total, and report the scheduling blocker — never truncate the
   census silently.
6. **Determinism:** pair order is the landed CT-200 candidate order;
   seeds are tried in canonical (box, coordinate) order; the row census
   carries the content fingerprint. Identical input gives identical
   output.

## Done-when

1. check/fmt green; the new suite green on BOTH dev and
   `--profile quick`.
2. `truck123d/tests/lpadm_2i_pair_system.rs` green (NEW FILE):
   (a) a synthetic transversal patch pair reduces through the
       elimination, certifies a chart, covers, marches, and stitches —
       end to end through the LANDED 2H interface;
   (b) the reduced system's residual/jacobian are sound: the interval
       evaluations contain the point evaluations on sampled roots;
   (c) an elimination whose interval partial contains zero refuses
       typed (the canonical next component is tried; all-refused
       propagates);
   (d) a pair with no certifiable seed refuses typed
       (`SeedUnavailable` class), and no approximate seed is ever
       consumed;
   (e) determinism: identical input gives identical projection,
       fragments, census, and fingerprint.
3. Existing suites green unmodified (`lpadm_2h_trace_march`,
   `lpadm_2d_regions`, `lpadm_2c_stitching`, `lpadm_2b_candidate_ssi`,
   `atlas_arrangement`).
4. **Corpus census** (LOOK_TRACE; staged release pyd built fresh from
   HEAD, the installed pyd untouched): `f1/monocoque` records per-row
   stitched component and closed-loop counts and per-pair projection
   walls — the expected honest shape is NON-ZERO components (2B: 179
   transversal pairs). `f1/engine_cover` recorded within the budget
   rule (judgement 5). `f1/cockpit` unregressed (bit-identical).
5. `cargo clippy -p truck123d --lib --locked` clean on the diff.
6. `RESULT.json` at the worktree root. **COMMIT BEFORE RESULT.**

## House rules

cargoq shim; H-3 same-line opt-outs; no `vendor/truck/**` or
`corpus/ttc/**` edits; door runs serial, never concurrent; determinism
discipline. Adapt to the LANDED representation and record the
adaptation — the certificate chain (reduction -> seed -> coverage ->
chart -> march -> join) is the contract, not the spec prose's variable
names. If the elimination route fails its derivation on the tested
regime, STOP and record the derivation attempt; do not silently switch
to generalizing the chart machinery (judgement 1's alternative is an
owner adjudication, not a worker choice).

## R2 AMENDMENT (orchestrator, 2026-09-17) — per-leaf elimination; the unit-box route is falsified by measurement

Measured at merged HEAD 51aebfa1
(`loop/results/LP-ADM-2I-CORPUS-CENSUS.json`): ALL 179 transversal
monocoque pairs refuse `NoElimination` — over the pair's unit parameter
box, every component's interval `dG_e/dt` contains zero (real spline
patches' tangents span every axis across the full box), so the
canonical elimination cannot certify at pair granularity.
`seeds_certified=0`, `march_us=0`: seeds and marching are never
reached. The landed r1 machinery is correct and stays; this r2
re-scopes the WORKING GRANULARITY from the pair's unit box to the
landed broad-phase leaf boxes.

Fresh dispatch from current HEAD — do NOT continue the r1 branch.
Consume the LANDED r1 machinery under its landed names; the r1
elimination/seed/coverage components become per-leaf steps:

1. **Per-leaf elimination.** For each leaf box from the landed
   `hull_contact_leaf_boxes`, choose the elimination component
   canonically over THAT leaf's box (first component whose interval
   partial excludes zero over the leaf box — different leaves may
   eliminate different components; the choice is per-leaf and recorded
   in the fragment's evidence). A leaf where no component certifies is
   a typed-refused leaf (`NoElimination`), counted in the census and
   skipped — never a pair-level refusal unless EVERY leaf refuses.
2. **Per-leaf seeds and coverage.** The 2x2 Krawczyk seed solve and the
   projection coverage run over the leaf's reduced box (MIN_BOX
   unchanged). Per-leaf walls are recorded; the judgement-5 budget rule
   now applies to the summed per-leaf walls.
3. **Cross-leaf joining is certified parametric incidence.** The leaf
   boxes partition the pair box, so two adjacent leaves' fragments lie
   on the same contact branch with OVERLAPPING parameter intervals of
   the reduced coordinates: join them through 2C's `on_curve` incidence
   with the leaf's parameter interval carried in the endpoint evidence
   (the landed parametric-incidence rule) — never through proximity.
   Cross-PAIR joining stays on the landed `SeamIdentity` seam path,
   unchanged. A leaf whose fragments cannot certify their endpoint
   intervals refuses typed and is skipped.
4. **Census honesty.** The row census counts, per class: leaves
   eliminated, leaves seed-certified, leaves marched, fragments,
   leaves refused per typed class, pairs fully refused. A row whose
   every pair fully refuses still reports honestly (zero components is
   a report, never a loosened rule). The expected honest shape on
   monocoque is now NON-ZERO: the 2x2-Krawczyk seed solve succeeded on
   every synthetic fixture, and the leaf boxes are the granularity the
   certified fragment-count proxy already resolves.
5. **No other judgement changes.** The reduction derivation, the seed
   law, the projection-plane convention, the LOOK_TRACE gating, and
   the determinism discipline stand verbatim from r1.
