# WORK PACKET LP-ADM-2M-CHART-JACOBIAN — subdivision-tightened Jacobian enclosures + graduated MIN_BOX so the R^4 chart certificate closes on production splines

Chain: ... 2I -> 2J -> 2K -> 2L -> **2M (this)**. LP-ADM-2L landed the
R^4 trichotomy and recorded the measured honest stop: the front end
fires (127,377 boxes excluded) but the chart certificate NEVER closes
on production spline carriers — `charted=0` at `MIN_BOX=1e-2`. The
formal obstruction: the Krawczyk contraction factor is governed by the
enclosure width of `D_yG(B)^[]`, and a control-hull Jacobian enclosure
of a degree-d spline over a box of diameter h overestimates the true
derivative range so severely that `|I - R D_yG(B)^[]| >= 1` at
h = 1e-2 — containment is arithmetically impossible at that granularity
regardless of how much empty space the (working) exclusion removes.
This is the SAME disease 2K cured at the residual level, one level up:
the enclosure, not the search, is what fails. The fix is therefore the
proven technique applied at the Jacobian level.

Scope guard: ~250-450 production LOC.

```yaml
id:          LP-ADM-2M-CHART-JACOBIAN
contract:    [LP-ADM-2M-CHART-JACOBIAN]
class:       design
crates:      [truck123d]
depends_on:  [LP-ADM-2L-R4-CHARTS]
write_allow:
  - truck123d/src/atlas/chart4.rs
  - truck123d/src/atlas/coverage4.rs
  - truck123d/tests/lpadm_2m_chart_jacobian.rs
read_allow:
  - loop/results/LP-ADM-2L-R4-CHARTS.json
  - loop/results/LP-ADM-2K-BERNSTEIN-PRUNE.json
  - docs/CONTACT_ATLAS_SPEC.md
tests_required: [truck123d/tests/lpadm_2m_chart_jacobian.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'pub trait ContactSystem4' truck123d/src/atlas/chart4.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'pub fn certify_chart4' truck123d/src/atlas/chart4.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'pub fn cover_projection4' truck123d/src/atlas/coverage4.rs"}
budget:      {turns: 40, ctx_tokens: 130000}
```

## Pre-made judgements

1. **The technique is 2K's, applied at the derivative level.** The
   Krawczyk preconditioner and containment test stay; the Jacobian
   enclosure `D_yG(B)^[]` is computed from SUBDIVIDED Bernstein forms:
   de Casteljau-split each patch to the sub-box, then enclose the
   derivative of the tightened form. The subdivision derivative bound
   shrinks with the sub-box diameter in the graph coordinates, so the
   contraction factor goes below 1 as subdivision proceeds — the
   certificate closes at a *computable* box size instead of never.
   Soundness is inherited: exact splits + outward rounding, or typed
   refusal.
2. **Graduated MIN_BOX, never a global loosening.** The terminal-box
   floor becomes a per-depth graduated schedule (recorded, content
   -derived) so the coverage subdivides deeper ONLY where the tightened
   Krawczyk is close to closing — funded by the LANDED exclusion front
   end (127,377 exclusions keep the surviving set small). A box that
   bottoms out at the deepest floor refuses typed
   (`projection_incomplete`), counted in the census — never widened
   into a guess.
3. **Continuation-first coverage is preserved** (the 2L R2 owner
   amendment): the tightened certificate applies to the seed chart;
   neighbor admission through certified minor continuity covers the
   branch; rediscovery stays the recorded exception.
4. **Budget honesty at corpus scale**: per-leaf subdivision walls and
   node counts recorded; engine_cover's 6479 transversal pairs behind
   the judgement-5 style rule. The 120 s ceiling is the acceptance
   bound; a budget stop is the honest alternative.
5. **Determinism**: subdivision schedule and graduation are canonical;
   identical input gives identical charts, census, fingerprints.

## Done-when

1. check/fmt green; the new suite green on BOTH dev and
   `--profile quick`.
2. `truck123d/tests/lpadm_2m_chart_jacobian.rs` green (NEW FILE):
   (a) the tightened Jacobian enclosure contains the point derivative
       on sampled roots and is strictly tighter than the control-hull
       enclosure on subdivided boxes (measured, per 2K's (a) pattern);
   (b) a synthetic transversal pair certifies a chart at a recorded
       box size where the pre-2M certificate failed at the same box
       size (the direct reproduction of the 2L honest stop as a
       fixture);
   (c) the full chain end to end: seed -> chart4 -> coverage4 -> march
       -> project -> `run_candidate_ssi` fragments -> 2C stitch;
   (d) graduated-floor exhaustion refuses typed with counters —
       bounded work, no hang;
   (e) determinism across repeated runs.
3. Existing suites green unmodified (`lpadm_2l_chart4`,
   `lpadm_2k_bernstein_prune`, `lpadm_2j_seed_isolation`,
   `lpadm_2h_trace_march`, `lpadm_2c_stitching`).
4. **Corpus census** (LOOK_TRACE; staged release pyd built fresh from
   HEAD, installed pyd untouched): `f1/monocoque` records charted
   counts at each graduated floor, seeds, projected traces, stitched
   components/closed loops, walls. Expected honest shape: NON-ZERO
   charted boxes and stitched components. A typed refusal naming the
   stage is the honest alternative and re-opens the owner
   adjudication. Door runs serial, fresh python per row, 120 s cap;
   `f1/cockpit` unregressed (bit-identical).
5. `cargo clippy -p truck123d --lib --locked` clean on the diff.
6. `RESULT.json` at the worktree root. **COMMIT BEFORE RESULT.**

## House rules

cargoq shim; H-3 same-line opt-outs; no `vendor/truck/**` or
`corpus/ttc/**` edits; door runs serial, never concurrent; determinism
discipline. Adapt to the LANDED representation and record the
adaptation. A repeated honest stop WITH the tightened Jacobian (the
graduation exhausted and phi/containment still failing) is an owner
adjudication — the worker's fallback is the typed refusal, never a
pivoted design.
