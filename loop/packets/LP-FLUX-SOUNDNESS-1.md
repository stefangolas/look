# WORK PACKET LP-FLUX-SOUNDNESS-1 - close the audit's wrong-number classes: closed-only eligibility, consumed orientation, single-component-per-pair, the degree guard, doc honesty (amendment, evidence = LP-FLUX-THEOREM-AUDIT-1)

Status: **READY** (authored 2026-10-06 at HEAD 18156c57). Class:
design (soundness-tightening amendment; NO new integrability). This
packet is authored from a measured verdict table - the audit's 22
row survey (validate_survey 22/0) - per the audit-first rule. It
converts every class that could fold a WRONG NUMBER into a typed
refusal, and makes the doc's claims honest. The fold stays OFF on
real rows after this packet; that is the intended, honest state until
the edge-term integration and the overlap analysis land as their own
booked program.

## The evidence (LP-FLUX-THEOREM-AUDIT-1, each item maps to a verdict)

- **K2/K2-eligibility MISMATCH**: the line integral sums contact
  panels only; `G dv` vanishes on horizontal edges (dv=0) and u=0
  (G(0,v)=0) but NOT on a vertical edge at u!=0, notably u=1. The
  eligibility condition admits edge-terminal components whose u=1
  closing term the core drops. => Every edge-terminal fold would be
  a wrong number.
- **K1-orientation MISMATCH**: FluxProof.orientation is
  sign(u0+v0) of the first panel; `oriented_area` is stored but
  never consumed. The doc claims panels inherit the component's
  orientation. => The integral's sign is not the component's
  certified sign.
- **K6-production MISMATCH**: the install sums every component of
  every candidate with no dedup; two seeds tracing one contact curve
  would double the bracket. Mono: 534 traces -> 656 components over
  123 pairs.
- **K3-L MISMATCH**: `arc_length_upper` samples in f64 and multiplies
  a hard-coded Lebesgue constant asserted safe only for degree <= 8,
  with no guard. The "certified length bound" is a float estimate.
- **K5/K5-doc MISMATCH**: "EXACT polynomial integration" - exact only
  up to unaccounted f64 panel arithmetic (G composition, v',
  (b^p-a^p)/p are plain f64 outside the DD accumulation).
- **K7 MISMATCH**: no fixture exercises a domain-edge terminal
  (the terminal fixture's endpoints sit at +/-r ~ 0.089, not on the
  edge); edge_terminal=true is asserted FALSE in lp_bridge1.

## The amendment (pre-made; the worker churns)

1. **Condition 3 -> CLOSED-ONLY.** In `curve_flux_eligible`
   (bd_bridge.rs) and everywhere `boundary_closed_or_edge_terminal`
   is computed: an edge-terminal component now makes the task
   INELIGIBLE (`CurveFluxIneligibility::OpenBoundary` - the variant
   exists; its meaning narrows from "not closed-or-terminal" to
   "not certified-closed"). Update the field's doc comment to state
   WHY (the u=1 edge term does not exist yet; cite the audit). The
   eligibility rule becomes: every component of every candidate pair
   is certified-CLOSED.
2. **Orientation consumed.** The per-pair producer records the
   component's `oriented_area` sign; a component with
   `oriented_area == 0.0` refuses the task (typed, counted); the
   panel integral's circulation sign must MATCH the component's
   orientation sign - a mismatch refuses the task (typed, counted).
   `FluxProof.orientation`'s construction is corrected to read the
   component's orientation (or the mismatch check subsumes it - the
   worker's one named judgement, recorded in RESULT notes).
3. **Single-component-per-pair (the conservative dedup).** A task is
   eligible only if EVERY candidate pair carries AT MOST ONE
   component. A pair with 2+ components makes the task ineligible
   (typed, counted - new `CurveFluxIneligibility::MultiComponent`).
   This over-refuses genuinely-disjoint multi-piece boundaries; that
   is the honest price until the overlap analysis (K6's real
   question) lands as its own booked packet. State this in the doc.
4. **The degree guard.** `arc_length_upper`'s Lebesgue constant is
   asserted safe for degree <= 8 (the audit's number); a panel
   request above degree 8 refuses typed (`TubeRefusal::PanelFit`
   with a doc note citing K3-L) instead of using an unguarded
   constant. PanelConfig::default() is degree 3 - production is
   unaffected.
5. **Doc honesty (K5).** The module doc's "EXACT polynomial
   integration" claim is restated as a declared-approximation
   contract (the SWEEP-RESAMPLE-1 pattern): the DD accumulation is
   exact to its low-word rounding; the panel-node composition
   (G, v', the closed-form differences) is f64 and NOT in the error
   term; the bracket bounds the DD accumulation, not the exact line
   integral. Scope: the module doc + the FluxProof doc.
6. **The theory home (META SPEC_GAP).** Add
   `docs/SEED_BOTTLENECK_THEORY.md` section 14: the flux theorem AS
   LANDED - the Green reduction on a certified-CLOSED boundary, the
   strip bound with the degree-8 guard, the orientation contract,
   and the NAMED OPEN CELLS: (a) the u=1 (and general vertical-edge)
   domain-edge term, (b) the multi-seed overlap/dedup analysis,
   (c) a certified length bound. This doc section is where the next
   packets anchor.
7. **Fixtures** (`truck123d/tests/lp_flux_soundness1.rs`): (i) an
   edge-terminal component now refuses (the flipped lp_bridge1
   assertion - UPDATE that assertion in lp_bridge1.rs too, one line,
   outside write_allow, legitimate ripple: record it); (ii) an
   orientation-mismatch refuses; (iii) a zero-orientation component
   refuses; (iv) a two-component pair refuses; (v) degree-9 refuses
   PanelFit at the guard; (vi) a fully-closed single-component task
   still installs end-to-end (the golden path stays green); (vii)
   disarmed byte-identity.

8. **A4 joins the prerequisites (LP-AUDIT-ATOMS-1).** The audit found
   integrand_upper is a monomial majorant over the NOMINAL panel
   box, not rho-inflated and rounded once - neither rigorous nor a
   whole-strip bound - and the Stokes swap consumes it, so bracket
   widths can be UNDER-reported even on closed components. Until the
   certified-width program lands, the fold re-opening requires THREE
   named prerequisites, not two: (a) the edge term (K2), (b) the
   overlap/dedup analysis (K6), (c) the certified sup|g| + certified
   length bound (A4/K3-L). State this in the section-14 doc and in
   the module doc.

## Validation (ORCHESTRATOR, not the worker)

Post-merge: mono + EC armed. EXPECTED: zero leaves fold (real rows
have edge-terminal and multi-component populations) and every refusal
is now TYPED and COUNTED - the armed path is sound-by-construction.
The fold re-opens only via the booked follow-on program (the edge
term + dedup), never by loosening these conditions.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets`
   green; clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums`.
2. `cargo test -p truck123d --locked --test lp_flux_soundness1` green
   AND `--test lp_bridge1 --test lp_bridge2 --test lp_curveflux1
   --test lp_curveflux_wire1` green (with lp_bridge1's one-line
   assertion flip).
3. All cargo through the queue. RESULT.json at the WORKTREE ROOT,
   status `"done"`, notes naming: the orientation-mismatch check's
   site, the MultiComponent variant's count site, the degree guard's
   constant name.

```yaml
id:          LP-FLUX-SOUNDNESS-1
contract:    [LP-FLUX-SOUNDNESS-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-FLUX-THEOREM-AUDIT-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/curve_flux.rs
  - truck123d/tests/lp_flux_soundness1.rs
  - docs/SEED_BOTTLENECK_THEORY.md
  - probe_out/flux_soundness1/
  - loop/results/LP-FLUX-SOUNDNESS-1.json
read_allow:
  - loop/results/LP-FLUX-THEOREM-AUDIT-1.json
  - loop/results/LP-FLUX-THEOREM-AUDIT-1-REPORT.md
  - truck123d/tests/lp_bridge1.rs
  - truck123d/tests/lp_curveflux1.rs
tests_required: [truck123d/tests/lp_flux_soundness1.rs]
anchors:
  - {id: N1, min: 1, cmd: "grep -cE 'fn curve_flux_eligible' truck123d/src/bd_bridge.rs"}
  - {id: N2, min: 1, cmd: "grep -cE 'enum CurveFluxIneligibility' truck123d/src/bd_bridge.rs"}
  - {id: N3, min: 1, cmd: "grep -cE 'fn arc_length_upper' truck123d/src/atlas/curve_flux.rs"}
  - {id: N4, min: 1, cmd: "grep -cE 'fn install_curve_flux_task' truck123d/src/bd_bridge.rs"}
  - {id: N5, min: 1, cmd: "grep -cE 'oriented_area' truck123d/src/atlas/curve_flux.rs"}
budget:      {turns: 18, ctx_tokens: 95000}
```
