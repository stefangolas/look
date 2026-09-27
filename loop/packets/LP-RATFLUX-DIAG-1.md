# WORK PACKET LP-RATFLUX-DIAG-1 â€” diagnose the monocoque rational-flux refusal through the landed six-stage cascade

Status: **READY**. Class: diagnosis (LP-ADM-2P-SEED-DIAGNOSIS precedent â€”
the deliverable is a named stage and hypothesis, recorded, never tuned).

## Background (substrate audit, 2026-09-26)

The rational-flux machinery is LANDED. Superseded packet LP-RATFLUX-1
(withdrawn before dispatch â€” the orchestrator's substrate audit failed and
was corrected) would have rebuilt it. What exists:

- **TOPO-LOCAL-M12 (eb980afb):** `certified_face_flux` six-stage cascade â€”
  positivity / sign / coarse / constant / exact-affine coefficient-pattern /
  reciprocal-power tail; `cell_flux_exact` preserves the actual restricted
  weight net; generalized bivariate `reciprocal_power_net` in the
  Green-trim channel; `RationalWeightPositivityUncertified` alias at 9 sites.
- **FHC-G1 (c40dfd9):** two-channel certificate, reciprocal-power kernel,
  rational surface arm, MONO-9 fold; the `RationalFluxInconclusive` arm.
- **RI1A/B/C/D (chain complete):** flux numerator conditioning, reciprocal
  Horner series + exact Bernstein convolution numerator + exact Green
  antiderivative Q, boundary operators + ambiguity cells E_tan, tube
  contract port (megaport).
- **CT-405B:** resolved rational flux (`atlas/flux_rational.rs`).
- **CERT-ATLAS:** `WeightRange` per-node certificate.

The measured fact this packet explains: the f1/monocoque
`spline_loft*spline_loft` cut (verb `cut`, phase `admission`) refuses with
witness `deviation_uncertified`, which maps from
`BooleanVolumeRefusal::RationalFluxInconclusive | BudgetExceeded` â€” the
cascade RAN and declined, with `kappa = 0/0/0` in the payload (which
solver-budget counters, if any, actually moved is part of the diagnosis).

## Design (pre-made)

1. **Stage-trace instrument:** for the refusing pair(s), record per
   `certified_face_flux` invocation the six-stage decision path â€” which
   stage declined, with its hypothesis values (weight range, positivity
   margin, coarse width, coefficient-pattern class, tail K and the budget
   share it was granted vs the tail it needed). Emitted as a per-pair
   diag artifact, not a LOOK_TRACE change unless free.
2. **Budget attribution:** FHC-G1's note says "the budget schedules did
   not reach their gate". Reconstruct, from the landed budget constants
   and the actual row geometry, whether the K the tail stage needed
   exceeded the K the budget granted â€” and by what factor â€” or whether a
   different stage (positivity/coarse/pattern) declined first.
3. **Classification, one of:** (a) BUDGET â€” the machinery closes with a
   larger/differently-allocated budget (name the constant and the fixture
   that proves it closes); (b) STAGE-GAP â€” a hypothesis of a landed stage
   fails structurally on these weights (name the stage and the failing
   inequality); (c) THEORY-GAP â€” no landed stage covers the case; name
   the missing certificate against the A4S2 Problem-D material (the
   Hermite exact branch D.2a is the known unlanded candidate) and record
   it as the SPEC_GAP.
4. **No behavior change.** The landed funnel is byte-identical without the
   diag flag. Any counter added is additive and inert (Theorem 19).

## Cost model

Not applicable (diagnosis). The falsifier of the DIAGNOSIS itself: the
named stage must reproduce the refusal when individually forced â€” the
packet proves its own attribution by re-running the cascade with the named
stage's hypothesis asserted false and observing the same typed refusal.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green.
2. The stage-trace instrument lands (additive); the diagnosis artifact
   `loop/results/LP-RATFLUX-DIAG-1.json` records: per refusing pair â€”
   six-stage path, declining stage, hypothesis values, budget
   reconstruction, and the (a)/(b)/(c) classification with evidence.
3. The self-attribution check passes (forced-hypothesis rerun reproduces
   the refusal).
4. Fixtures in `tests/lp_ratflux_diag1.rs`: the stage-trace on a synthetic
   rational pair with a controlled declining stage.
5. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.

```yaml
id:          LP-RATFLUX-DIAG-1
contract:    [LP-RATFLUX-DIAG-1]
class:       diagnosis
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-ATLAS-A4W]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_ratflux_diag1.rs
  - probe_out/
  - loop/results/LP-RATFLUX-DIAG-1.json
read_allow:
  - docs/A4S2_EXTERNAL_THEORY_SOLUTIONS.md
  - docs/F1_HYPERCAR_GAP_REGISTER.md
  - loop/results/CENSUS-ROW.json
  - loop/results/TOPO-ATLAS-A4W.json
tests_required: [truck123d/tests/lp_ratflux_diag1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn cell_flux_exact' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn certified_face_flux' truck123d/src/atlas/flux_rational.rs"}
  - {id: A3, min: 10, cmd: "grep -cE 'RationalFluxInconclusive' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 3, cmd: "grep -cE 'RationalWeightPositivityUncertified|reciprocal_power_net' truck123d/src/atlas/flux_rational.rs"}
budget:      {turns: 35, ctx_tokens: 140000}
```

