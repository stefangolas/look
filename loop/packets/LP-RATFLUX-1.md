# WORK PACKET LP-RATFLUX-1 — rational-weight cell flux (closes the §1 gap and the monocoque deviation_uncertified root cause)

Status: **READY**. Theory: `docs/A4S2_EXTERNAL_THEORY_SOLUTIONS.md` Problems
D.1–D.4 (Hermite decomposition, exact/enclosed split, cell-wise polynomial
truncation, decision rule) — solved and adjudicated, unlanded. Measured
context: the f1/monocoque `spline_loft*spline_loft` cut refuses at admission
with witness `deviation_uncertified`, which maps from
`BooleanVolumeRefusal::RationalFluxInconclusive | BudgetExceeded` (FHC-G1
arms) — the rational-flux stage ran and could not close. The gap register §1
records the funnel consumes unit-weight patches: `cell_flux_exact` integrates
a polynomial flux valid for `w(u,v) = const`.

## Design (pre-made)

1. **Cell-wise polynomial truncation (Theorem D.2b):** on each parameter
   cell Γ with certified weight enclosure [W_lo, W_hi], W_lo > 0: c = mid,
   z = W − c, ρ_c = (W_hi − W_lo)/(W_hi + W_lo) < 1 automatic; replace
   W⁻³ by the truncated negative-binomial series
   `c⁻³ Σ_{k≤K} (−1)^k C(k+2,2) (z/c)^k` — a POLYNOMIAL — so the cell flux
   integrand and its Bernstein antiderivative stay exact; the Green
   boundary assembly is unchanged from the landed unit-weight path.
   Certified error: `|E| ≤ Σ_c area·sup|D|·c⁻³·S_K(ρ_c)` with the closed
   form `S_K(ρ) = ρ^{K+1}[C(K+3,2)/(1−ρ) + (K+3)ρ/(1−ρ)² + ρ²/(1−ρ)³]`
   and `S_K(1/2) = (K²+7K+14)/2^{K+1}` (Theorem D.3, verified exactly).
2. **Exact branch (Theorem D.2a/D.1):** when the Hermite remainder B ≡ 0
   (checked by exact rational polynomial arithmetic on the exact nets — a
   decision on exact data, never a float comparison), the contribution is
   computed with NO truncation. Unit weights are the trivial B ≡ 0 case,
   so the landed path is the degenerate instance.
3. **Decision rule (Theorem D.4):** per cell — EXACT (B ≡ 0 or W
   u-independent) / SERIES(K, tail) / REFUSE typed
   (`WeightPositivityUncertified`) when W_lo > 0 cannot be certified at
   depth cap. Every branch predicate is exact-equality or certified strict
   sign (no-hidden-decision lemma A.3).
4. **K selection:** the tail fits the caller's width-budget share
   (Theorem F: absolute budget semantics unchanged); K_ε =
   O(log(1/ε)) per D.3's order bound.
5. **Wiring:** `cell_flux_exact` gains the rational arm behind the landed
   `WeightRange` certificate (CERT-ATLAS); the `RationalFluxInconclusive`
   refusal arm remains for the REFUSE case; `RationalWeights` (pre-screen)
   is retired where the new arm supersedes it. Aggregation via the landed
   E.2 exact-endpoint accumulation — unchanged.

## Cost model

The rational stage previously refused (inconclusive) or pre-screened away;
prediction: rows in gap-register §1 (airbox, details, drivetrain, nose,
sidepod×2) move from E_UNSUPPORTED_ENVELOPE to certified volume or a DEEPER
typed stage; f1/monocoque's refusal moves stage (its splines carry rational
weights from arc-bearing profiles). Falsifier: the per-row door refusal
payload `carrier`/`witness` — recorded, never tuned. K per cell is an
output of the budget share; bit-identity of the unit-weight path is a
fixture (B ≡ 0 reduces exactly to the landed coefficients).

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green.
2. Fixtures in `tests/lp_ratflux1.rs`: (a) the D.1 counterexample patch
   `P = (u, v, u²)/(1+u)` — flux equals (5/8 − ln 2)/3 within the
   certified enclosure (the ln 2 irrationality fixture, hand-checked
   numbers from the solution doc); (b) unit-weight identity: B ≡ 0
   reproduces the landed polynomial cell flux bitwise; (c) tail-bound
   fixture: S_K(1/3), S_K(1/2) closed forms vs brute force (K ≤ 10);
   (d) the WeightPositivityUncertified refusal fires typed on a
   weight-to-zero fixture; (e) determinism across 3 runs.
3. Scoped landed suites green (the standard 12); unit-weight golden
   brackets unchanged.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
5. Row censuses are booked (LP-RATFLUX-1-CENSUS, quiet host) — do NOT run
   the door in the worker environment.

```yaml
id:          LP-RATFLUX-1
contract:    [LP-RATFLUX-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-ATLAS-A4W]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/flux_rational.rs
  - truck123d/tests/lp_ratflux1.rs
  - probe_out/
read_allow:
  - docs/A4S2_EXTERNAL_THEORY_SOLUTIONS.md
  - docs/F1_HYPERCAR_GAP_REGISTER.md
  - loop/results/CENSUS-ROW.json
tests_required: [truck123d/tests/lp_ratflux1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn cell_flux_exact' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 3, cmd: "grep -rcE 'RationalFluxInconclusive' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 3, cmd: "grep -rcE 'WeightRange|weight_range' truck123d/src"}
  - {id: A4, min: 1, cmd: "grep -cE 'Theorem D' docs/A4S2_EXTERNAL_THEORY_SOLUTIONS.md"}
budget:      {turns: 40, ctx_tokens: 150000}
```
