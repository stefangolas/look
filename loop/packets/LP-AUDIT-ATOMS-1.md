# WORK PACKET LP-AUDIT-ATOMS-1 - theorem<->code correspondence: the Green-moment / trig-atom exact integration engine and the sup|g| hull bound (survey, read-only)

Status: READY (2026-10-06, HEAD 19ac36ce; wave member). The atom
engine is what makes "exact polynomial line integration" true; the
hull bound is what makes the Stokes swap bound computable. Both were
landing-tested but never correspondence-audited.

## Claims

- **A1. The trig-atom engine (LOFT-CARRIER-1).** (T) each segment of
  an ellipse/line+arc section is a finite sum of t^p cos/sin/1 atoms
  integrated in closed form - re-derive one atom family's antiderivative
  from the code's coefficients. (C) the integration routine's
  coefficient handling and outward rounding. (F) a fixture with a
  hand-computable segment.
- **A2. The polynomial-spline profile moments (ENV-SPLINE-1).** (T)
  Bezier decomposition + closed-form Green moments give exact
  planar-spline profile integrals. (C) the decomposition (exact?
  knot insertion vs approximation?) and the moment accumulation.
  (F) chord-polygon vs exact area (the landing's falsifier).
- **A3. line_integral's consumption (curve_flux.rs).** (C) the panel
  integral calls the atom/moment machinery with the panel's monomial
  coefficients - verify the composition is exact polynomial
  integration in DD (which parts are float? the node positions? the
  Chebyshev fit?) and the doc's "exact in double-double" claim is
  scoped honestly.
- **A4. integrand_upper (sup|g|).** (T/C) the control-hull bound:
  sup|g| over the tube from the patches' control nets - is it
  OUTWARD-ROUNDED, is it a valid bound for the code's g over the
  WHOLE strip (not just panel nodes), and does the Stokes bound in
  curve_flux_integral use THIS value? The swap bound's soundness
  stands or falls here.
- **A5. flux_poly.rs's role.** (C) enumerate which of the 48 public
  functions the curve-flux chain actually calls; flag any
  near-duplicate integration path that could shadow the audited one
  (two engines claiming the same name-space).

## Deliverable

SURVEY.json + report.md per the audit-wave contract. No fixes.

```yaml
id:          LP-AUDIT-ATOMS-1
contract:    [LP-AUDIT-ATOMS-1]
class:       survey
crates:      [truck123d]
needs:       []
depends_on:  [LP-SEPARATED-RECORDS-1]
write_allow:
  - probe_out/audit_atoms1/
  - loop/results/LP-AUDIT-ATOMS-1.json
read_allow:
  - truck123d/src/atlas/flux_poly.rs
  - truck123d/src/atlas/curve_flux.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_env_spline1.rs
  - truck123d/tests/lp_loft_carrier1.rs
  - truck123d/tests/lp_curveflux1.rs
tests_required: []
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn integrand_upper' truck123d/src/atlas/curve_flux.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn line_integral' truck123d/src/atlas/curve_flux.rs"}
  - {id: A3, min: 1, cmd: "grep -c 'pub fn' truck123d/src/atlas/flux_poly.rs"}
budget:      {turns: 16, ctx_tokens: 85000}
```
