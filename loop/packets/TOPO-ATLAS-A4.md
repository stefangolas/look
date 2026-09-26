# WORK PACKET TOPO-ATLAS-A4 — exact flux reduction: tubes first, then line integration (contact-atlas Parts X-XIII)

Status: **READY (dependency-gated on TOPO-ATLAS-A2 for stage 1; TOPO-ATLAS-A3 for stage 2)**. Theory: `docs/CONTACT_ATLAS_ADMISSION_THEORY.md` Theorems 14-18, Cor 14.1, 15.1, 17.1, 18.1.

## Design (pre-made)

**Stage 1 (ships first — does not wait for A3):**
1. The Bernstein antiderivative (Theorem 15): H from rho by the cumulative recurrence h_{i+1,j} = h_ij + b_ij/(n+1) — exact, over the landed Rat/Bernstein arithmetic in `flux_rational.rs`.
2. **Transverse-first splitting** (Cor 18.1): contact cells split normal to the certified arc direction (the gate's seeds supply the direction), producing thin arc-aligned rectangles; the landed `contact_bracket`/`density_interval` machinery evaluates on them unchanged.
3. Tube bound (Theorem 18): |flux| <= M_i · area(T_i) per tube — the contact contribution becomes certified thin-envelope sums instead of isotropic 2D refinement.

**Stage 2 (after A3):**
4. The line integral (Theorem 16): I_gamma = ∫ H(u(tau),v(tau)) v'(tau) dtau over the certified graph arcs, with validated Taylor quadrature (Cor 17.1: the integrand enclosed via the landed interval inverse pattern; higher derivatives recursive).
5. Region assembly: resolved regions contribute the exact boundary integral (Theorem 14); unresolved tubes contribute outward envelopes; canonical summation (Theorem 23E).

## Cost model

The dimension change (Theorem 21): contact work O(L/eps) -> O(L/h) (stage 1) -> 1D quadrature (stage 2); integrated remainder O(h^{r+2}) (T22). Falsifying counters: `contact_cell_count` and `integration_work_units` against the 1.12e8 baseline — if the tube stage does not cut the contact-refinement unit count by >=5x, FAILED_FITNESS is recorded.

## Done-when

fmt + lib check green; fixtures in `lp_topo_atlas_a4`: the antiderivative identity on a synthetic polynomial rho (exact oracle, T15), the tube bound vs the exact integral on a known region, stage-2 line-integral identity vs the exact region integral on a synthetic graph, determinism across 3 runs; scoped landed suites green (the standard 12); the census reports `contact_cell_count`/`integration_work_units` deltas. RESULT.json at the worktree root, committed before writing.

```yaml
id:          TOPO-ATLAS-A4
contract:    [TOPO-ATLAS-A4]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-ATLAS-A2]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/flux_rational.rs
  - truck123d/tests/lp_topo_atlas_a4.rs
  - probe_out/
  - loop/results/TOPO-ATLAS-A4-ACCEPT.json
read_allow:
  - docs/CONTACT_ATLAS_ADMISSION_THEORY.md
  - docs/CONTACT_ATLAS_BUILD_SPEC.md
  - loop/results/TOPO-ATLAS-A1-ACCEPT.json
tests_required: [truck123d/tests/lp_topo_atlas_a4.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn certified_face_flux' truck123d/src/atlas/flux_rational.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn density_interval' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'Theorem 15' docs/CONTACT_ATLAS_ADMISSION_THEORY.md"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn contact_bracket' truck123d/src/bd_bridge.rs"}
budget:      {turns: 35, ctx_tokens: 140000}
```
