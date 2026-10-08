# WORK PACKET LP-FLUX-THEOREM-AUDIT-1 - the theorem<->code correspondence audit for the certified curve-flux chain (survey; read-only; every claim gets a verdict with file:line evidence)

Status: **READY** (authored 2026-10-06 at HEAD 19ac36ce). Class:
survey (NO kernel writes; the deliverable is the correspondence
report). Precedent: docs/AUDIT_MATH_CODE_CORRESPONDENCE.md (M1-M12).
Trigger: three producer packets landed green synthetic fixtures with
both real rows bit-identical to disarmed; the owner directs a full
correctness audit - the theorems must be correct AND the code must
implement them. This packet audits the MATH; LP-FLUX-INSTALL-AUDIT-1
(slot 0, in flight) audits the WIRING. The two reports together are
the diagnosis.

## The claims to audit (each gets: (T) is the theorem true - check the derivation line by line; (C) does the code at its site implement exactly this - file:line; (F) does a fixture test the theorem's actual content or only a happy path)

**K1. The Green reduction.** Claim (atlas/curve_flux.rs module doc +
line_integral): `iint_Omega g du dv = oint_dOmega G dv` with
`G(u,v) = int_0^u g(s,v) ds`, exact for polynomial g. (T) verify the
identity and its orientation convention (the sign of the circulation
matches the component's `oriented_area` sign); (C) read
`line_integral`'s moment construction against the closed form;
(F) which fixture pins the sign, and does any fixture pin an
edge-terminal (open) component?

**K2. THE EDGE-TERM COMPLETENESS QUESTION (highest priority).** For
an edge-terminal component, the trim region Omega's boundary is the
contact-curve SEGMENT PLUS domain-edge segments of the patch. The
core integrates G dv over the contact components only. Either (a)
the domain-edge terms are present somewhere (find the site), (b) there
is a theorem that they vanish (state it precisely - does G dv
vanish along a domain edge? under what orientation?), or (c) they are
MISSING and every edge-terminal fold would be wrong - in which case
the eligibility condition "closed-or-edge-terminal" admits a class
the core cannot yet integrate. Enumerate which of (a)/(b)/(c) holds,
with the derivation. This question decides whether the entire
edge-terminal eligibility arm is sound.

**K3. The Stokes swap bound.** Claim: `|oint_c G dv - oint_c~ G dv|
<= sup|g| * (2 L rho + pi rho^2)`, outward-rounded, L a certified
length bound, sup|g| from the control-hull machinery. (T) verify the
strip majorization; (C) verify `integrand_upper`'s hull bound is
outward-rounded and is sup|g| for the code's g (unit weight);
verify L's computation is a certified bound, not a float estimate;
(F) is the bound's WIDTH ever asserted against a known-excess case?

**K4. The Krawczyk tube test.** Claim: `|C| r_bar + |I - C S'(X)|
rho < rho` certifies the unique branch within +/- rho, evaluated by
the landed `certify_direction_root` machinery; the residual bound is
the exact polynomial composition's enclosure over panel points
(tube_samples). (T) standard test, verify the strict-inclusion
premise; (C) read `certify_tube`/`try_fit`'s actual C, r_bar, rho
against the doc; (F) does a fixture exhibit a Krawczyk-open panel
being split by the ladder and then certifying?

**K5. The DD line-integral exactness.** Claim: "the Green reduction
exact in double-double" (LEDGER LP-CURVEFLUX-1). (T/C) the line
integral accumulates G moments and panel integrals in DoubleDouble -
what exactly remains inexact (the panel-to-curve swap is the Stokes
bound; the polynomial integration is exact up to DD rounding; the
node positions are float)? State the honest error budget as the code
implements it, and check the doc contract says the same thing.

**K6. Orientation and single coverage.** Claim: one certified sign
per component; a point covered exactly once rules out double
traversal; panels inherit the component's `oriented_area` sign. (C)
where is single-coverage enforced or checked in the LIFT (the lift
produces one component per trace - but two traces of the same contact
curve from different seeds produce two components over the SAME
boundary: does the install's component concatenation DOUBLE-COUNT
shared boundary segments? This interacts with K2 and could silently
double a bracket.) Enumerate: do real rows produce overlapping
components from multi-seed traces, and does anything deduplicate?

**K7. The model-problem golden.** The 40-digit fixture
(0.024814214554489765163819678531...) - (F) does it exercise the
whole chain (fit -> certify -> integrate -> bound) on a CLOSED curve
only? If yes, state explicitly that no fixture exercises the
edge-terminal chain end-to-end (this is K2's fixture gap).

## Method

- Read the module doc contract, THEORY docs
  (docs/SEED_BOTTLENECK_THEORY.md section 12, the CURVEFLUX-1
  landing), and the implementation side by side.
- Every verdict carries file:line and a one-sentence reason; a claim
  you cannot resolve is `SPEC_GAP` (the most valuable output), never
  a guess.
- Do NOT propose fixes; enumerate. The fix packets are authored from
  this report plus LP-FLUX-INSTALL-AUDIT-1's wiring table.

## Deliverable

`SURVEY.json` at the worktree root (rows: claim id, verdict
theorem_correct / code_matches / fixture_sufficient / MISMATCH /
SPEC_GAP, file:line evidence, one-sentence reason, confidence) plus a
human-readable `report.md`. The survey is validated at filing
(`validate_survey.py`); the orchestrator adjudicates MISMATCH/GAP
rows and authors the fix wave from the two audit reports.

```yaml
id:          LP-FLUX-THEOREM-AUDIT-1
contract:    [LP-FLUX-THEOREM-AUDIT-1]
class:       survey
crates:      [truck123d]
needs:       []
depends_on:  [LP-SEPARATED-RECORDS-1]
write_allow:
  - probe_out/flux_theorem_audit1/
  - loop/results/LP-FLUX-THEOREM-AUDIT-1.json
read_allow:
  - truck123d/src/atlas/curve_flux.rs
  - truck123d/src/atlas/tangent_tube.rs
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_curveflux1.rs
  - truck123d/tests/lp_bridge1.rs
  - truck123d/tests/lp_bridge2.rs
  - docs/SEED_BOTTLENECK_THEORY.md
  - docs/AUDIT_MATH_CODE_CORRESPONDENCE.md
  - loop/results/LP-CURVEFLUX-1.json
  - loop/results/LP-ELIGIBILITY-BRIDGE-1.json
tests_required: []
anchors:
  - {id: T1, min: 1, cmd: "grep -cE 'fn curve_flux_panels' truck123d/src/atlas/curve_flux.rs"}
  - {id: T2, min: 1, cmd: "grep -cE 'fn curve_flux_integral' truck123d/src/atlas/curve_flux.rs"}
  - {id: T3, min: 1, cmd: "grep -cE 'fn line_integral' truck123d/src/atlas/curve_flux.rs"}
  - {id: T4, min: 1, cmd: "grep -cE 'fn certified_component_from_trace' truck123d/src/atlas/curve_flux.rs"}
  - {id: T5, min: 1, cmd: "grep -cE 'oriented_area' truck123d/src/atlas/curve_flux.rs"}
budget:      {turns: 20, ctx_tokens: 100000}
```
