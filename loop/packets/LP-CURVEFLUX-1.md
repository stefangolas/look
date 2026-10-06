# WORK PACKET LP-CURVEFLUX-1 - the certified curve-flux core: panel fitting + Krawczyk tube certification + exact polynomial line integration + the Stokes swap bound (the flux stage's dimension reduction)

Status: **READY** (authored 2026-10-05 at HEAD 1ec705ff). Class: design
(THE structural fix for the flux stage; the owner's adopted note, spine
folded in as the contract section; the reuse map is normative). THE
PROBLEM: the flux integrator's cost is the trimming-straddle cells -
per-cell bracket ~sup|g| h^2 with L/h straddling cells gives total
width ~sup|g| L h (first order), so N(tau) ~ C/tau (measured on the
real row: bracket/frozen-cell ratios stuck at 1.37x width per 1.46x
cells per level; the depth lift falsified at 9x remaining). THE FIX:
Green's theorem in parameter space turns the trimmed area integral
into a line integral over the boundary, whose trim component is the
(u,v) projection of the ALREADY-CERTIFIED contact curve:
    iint_Omega g du dv = oint_dOmega G dv,   G(u,v) = int_0^u g(s,v) ds
(d(G dv) = g du dv exactly). The line integral over a polynomial panel
approximation is EXACT polynomial integration; the curve-to-panel swap
is bounded by Stokes on the strip: |int_c G dv - int_c~ G dv| <=
sup|g| x strip area (+ interface loops of order rho^2).

## The reuse map (NORMATIVE - reuse these, do not reinvent)

| Component | Landed machinery | Reuse |
|---|---|---|
| Curve certification | the slab chain: `certify_direction_root` + the pivot-a exit seals (SLAB-CHAIN-1) - the tube test is a Krawczyk variant with the panel as moving center | the substrate |
| High-precision arithmetic | the double-double machinery: `det3_dd`/`det3_dd_residual` + the landed Iv ops (~1e-32; sufficient - the pipeline's rigor floor is 1.8e-14 M; NO Arb dependency) | exact |
| Exact integrand integration | the Green-moment engine (ENV-SPLINE-1 / LOFT-CARRIER-1: exact polynomial-atom integration incl. the verified exponent-3 rational reduction) | exact |
| Panel node polishing | the float proposer + Newton polish machinery | high |
| sup|g| on the tube | the control-hull machinery (`control_range`/`density_interval`) | trivial |
| Panel-to-curve correspondence | the exit-seal pivot-a enclosures (terminal-panel pinning) | high |

## The contract section (frozen by this packet)

1. `CurvePanel { coeffs: [[f64;2]; P+1], lambda_range: [f64;2],
   tube: TubeCert }` - a degree-P polynomial panel of the (u,v)
   projection with its certified tube.
2. `TubeCert { radius: f64, residual_bound: f64, sign_definite: bool }`
   - the parametric Krawczyk certificate: with C the
   midpoint-Jacobian inverse and X the tube box over the panel's
   sub-interval, `|C| r_bar + |I - C S'(X)| rho < rho` certifies the
   unique branch c(lambda) within ±rho of c~(lambda).
3. `curve_flux_panels(...) -> Result<Vec<CurvePanel>, Refusal>` - the
   entry: takes a certified contact component (the slab chain's
   output), fits panels through Newton-polished Chebyshev nodes,
   certifies each tube, returns the panel list. Refusal types:
   `TubeRefusal::PanelFit`, `TubeRefusal::KrawczykOpen` (the ladder
   splits the panel), `TubeRefusal::RankDeficient` (rank < 3 - the
   standing typed boundary).
4. `curve_flux_integral(panels, g) -> ([f64;2], proof)` - the exact
   polynomial line integral in double-double with the swap bound
   attached.

## Design (pre-made; the worker churns)

1. **The module.** `truck123d/src/atlas/curve_flux.rs`: the panel
   fitter (Chebyshev nodes, Newton polish through the landed proposer
   machinery), the tube certifier (Krawczyk with the panel center, the
   residual bound from exact polynomial composition via the net
   machinery), the exact line integration (the Green-moment engine on
   G(c~(lambda)) c~'(lambda) - polynomial in lambda), the swap bound
   (sup|g| x strip area from the hulls + interface loops).
2. **The soundness argument (the doc contract).** Each piece carries
   its proof sketch: the swap bound (d(G dv) = g du dv; Stokes on the
   strip), the tube test (the standard Krawczyk uniqueness, composed
   with the exact residual composition), the terminal panels (pinned
   on the exit-seal coordinates - the pivot-a enclosures), the
   orientation (one certified sign per component; a point covered
   exactly once rules out double traversal).
3. **The validation ladder (the worker runs it).**
   (a) The model problem: a warped bicubic sheet vs a bicubic bump
   whose contact is one closed loop - the bracket must contain the
   reference the owner's prototype computed (flux of P over the loop
   interior = 0.024814214554489765163819678531...; reproduce the model
   from the note's parameters and pin the reference as the fixture's
   golden). Convergence: width per panel-doubling ~2^(p+1).
   (b) An arc leaving through an edge (the terminal-panel case).
   (c) The corpus read: the four falcon tube() rows' margins are the
   WAVE's target - this packet does NOT have to close them (the
   sweep-carrier attribution runs parallel), but the fixture ladder
   must demonstrate the mechanism end to end on the model problem.
4. **Scope guard.** Polynomial unit-weight pairs only in this packet
   (the rational Gauss-Legendre case is the follow-on). The existing
   cell scheduler is UNTOUCHED - the curve-flux entry is additive
   behind its own door (a test-reachable entry + a trace line); wiring
   it into the production scheduler's decision path is the FOLLOW-ON
   packet after the mechanism is proven. vendor/truck untouched.
   Every numeric claim outward-rounded or double-double with a
   rigorous residual; no tolerance decisions.

## Cost model

The prototype's measured rates: 84 evaluations vs 680,293 cells for
the same bracket; each further digit ~14 Newton solves. The falsifier:
the fixture ladder's convergence rates match 2^(p+1) per panel
doubling, and the model-problem bracket contains the 40-digit
reference. If the certified width does NOT converge geometrically, the
tube test or the swap bound is wrong - STOP and report.

## Pass criterion

The four contracts landed + the fixture ladder green (closed loop +
edge-exit arc, convergence rates as predicted, the 40-digit reference
contained) + the reuse map honored (the landed machinery called, not
copied) + determinism + the existing suites byte-identical.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_curveflux1.rs`: (i) the model-problem closed
   loop contains the golden reference; (ii) the edge-exit arc case;
   (iii) the convergence-rate assertion (2^(p+1) within tolerance);
   (iv) a rank-deficient construction refuses typed
   (`TubeRefusal::RankDeficient`); (v) a panel that fails the tube
   test splits and retries per the ladder; (vi) determinism; (vii)
   the existing suites byte-identical.
3. The fixture evidence filed to `probe_out/curveflux1/`.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-CURVEFLUX-1
contract:    [LP-CURVEFLUX-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-CORPUS-RESIDUALS-1]
write_allow:
  - truck123d/src/atlas/curve_flux.rs
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/atlas/tangent_tube.rs
  - truck123d/tests/lp_curveflux1.rs
  - probe_out/curveflux1/
  - loop/results/LP-CURVEFLUX-1.json
read_allow:
  - docs/SEED_BOTTLENECK_THEORY.md
  - loop/results/LP-SLAB-CHAIN-1.json
  - loop/results/LP-CORPUS-RESIDUALS-1.json
tests_required: [truck123d/tests/lp_curveflux1.rs]
anchors:
  - {id: L1, min: 1, cmd: "grep -cE 'fn certify_direction_root' truck123d/src/atlas/characteristic.rs"}
  - {id: L2, min: 1, cmd: "grep -cE 'fn det3_dd' truck123d/src/atlas/tangent_tube.rs"}
  - {id: L3, min: 1, cmd: "grep -cE 'fn seed_pair' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 26, ctx_tokens: 130000}
```
