# WORK PACKET TOPO-ATLAS-A4W — wire the exact flux reduction into production (A4 stage 2)

Status: **READY (dependency-gated on TOPO-ATLAS-A3 + TOPO-ATLAS-A4, both landed)**.
Theory: `docs/CONTACT_ATLAS_ADMISSION_THEORY.md` Theorems 16/18/21/22/23(E) +
`docs/A4S2_EXTERNAL_THEORY_SOLUTIONS.md` Theorems B.2/B.4 (gate), E.2/E.5
(aggregation), F.0–F.5 (budget). Measured context: PAR-1's census names the
serial remainder — classify_point 108 s + clear_flux 134 s on f1/monocoque —
which this packet attacks by wiring the landed primitives instead of refining
2-D contact cells.

## Design (pre-made)

1. **Transverse-first contact refinement (Cor 18.1):** route the global
   residual scheduler's contact-cell splits through the landed
   `transverse_split` when the gate's certified arc direction is available at
   the cell, falling back to the landed isotropic `split` otherwise. The
   schedule is never a predicate: every certified bracket, verdict and golden
   is unchanged wherever both schedules complete; only the refinement
   geometry moves (children shrink normal to the arc).
2. **Arc line integral in the resolved path (Theorem 16):** a contact region
   whose boundary is fully covered by A3 certified graph arcs
   (`certify_regular_arc` + `continue_arcs`) integrates its flux by
   `contact_arc_line_integral` over the stitched arcs instead of cell-wise
   refinement; unresolved arcs keep the landed tube envelope (`tube_flux_
   envelope`, Theorem 18) and the budget refuses typed (Theorem F.2,
   `BudgetRefusal{per-arc floors}`) when the absolute budget
   `Σ w_i <= eps·|V|` cannot be met (floors from F.0).
3. **Order-independent aggregation (Theorem E.2):** the sum over resolved
   contributions + tube envelopes accumulates lower and upper endpoints
   EXACTLY (Shewchuk expansion or fixed-point superaccumulator over the
   landed `Expansion` machinery; no per-step directed rounding) and rounds
   once: `[RD(Σlo), RU(Σhi)]`. No HashMap feeds any reduction; bit-identity
   across thread counts is a fixture, not an argument.
4. **Pre-continuation gate (Theorems B.2/B.4):** where continuation of A3 arc
   boxes enters the production path, segment width is gated by the a priori
   SegBound computed ONCE on a fixed reference box (β₀, φ₀ carried); the
   gate's ACCEPT still runs the Krawczyk check — the gate only predicts.

## Cost model

PAR-1 measured: classify_point 108 s + clear_flux 134 s serial (the
integration/classify path). Prediction: routing contact refinement through
the transverse split cuts `flux_reduction_diag contact_cell_count` and the
contact-refinement share of `integration_work_units` by >= 5x on the same
row (the A4 falsifier rule, inherited unchanged); wall falls accordingly on
the quiet-host census. Falsifier: `flux_reduction_diag` counters against the
A4 baseline; the >= 5x rule records FAILED_FITNESS, never tunes.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green.
2. Fixtures in `lp_topo_atlas_a4w`: (a) schedule-is-not-a-predicate —
   transverse-split refinement produces certified brackets identical to the
   landed isotropic schedule on every fixture where both complete; (b) the
   stitched-arc region flux via Theorem 16 equals the independently
   integrated region integral on the synthetic graph fixture (the A4
   163/192 identity, now through production wiring); (c) aggregation
   bit-identity across insertion orders and 1/4/N threads (Theorem E.2
   fixture); (d) BudgetRefusal fires typed when floors exceed the budget
   (Theorem F.2 fixture) and asserts nothing geometric; (e) SegBound gate
   accepts the corrected B.5 example and refuses past the rotation
   counterexample's limit (w in (pi/4, ...) with a single C).
3. Scoped landed suites green (the standard 12), golden brackets unchanged.
4. Counters deterministic across 3 runs. The f1/monocoque census is booked
   (TOPO-ATLAS-A4W-F1-MONOCOQUE, quiet host) — do NOT run it in the worker
   environment.
5. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.

```yaml
id:          TOPO-ATLAS-A4W
contract:    [TOPO-ATLAS-A4W]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-ATLAS-A3, TOPO-ATLAS-A4]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/flux_rational.rs
  - truck123d/tests/lp_topo_atlas_a4w.rs
  - probe_out/
read_allow:
  - docs/CONTACT_ATLAS_ADMISSION_THEORY.md
  - docs/A4S2_EXTERNAL_THEORY_SOLUTIONS.md
  - loop/results/TOPO-PAR-1.json
  - loop/results/TOPO-ATLAS-A4.json
tests_required: [truck123d/tests/lp_topo_atlas_a4w.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn integrate_patches_global' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -rcE 'transverse_split' truck123d/src/atlas/flux_rational.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn contact_arc_line_integral' truck123d/src/atlas/flux_rational.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn canonical_envelope_sum' truck123d/src/atlas/flux_rational.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn certify_regular_arc' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 40, ctx_tokens: 150000}
```
