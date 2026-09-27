# WORK PACKET TOPO-ATLAS-COMPOSE-1 — wire the certified composition edges (region merging + arc arming)

Status: **READY (dependency-gated on TOPO-ATLAS-A2/A3/A4W, all landed)**.
Theory: `docs/CONTACT_ATLAS_ADMISSION_THEORY.md` Theorems 2 (cross-patch
adjacency certificate), 11-13 + Cor 11.1 (witness per true region), 8 (graph
certificate), Cor 18.1 (transverse refinement) + Theorem 19 (conservative
composition). Measured context (census CENSUS-ROW.json, HEAD 533e10aa, quiet
host): B = 8,678 witnesses × Θ(m) ≈ 42s (partition fragmented by
same-patch-only adjacency), C = 41s isotropic contact refinement (transverse
routing inert — zero certified arcs armed), A ≈ 162s per-pair gate (open per-op
term, NOT this packet).

## Design (pre-made)

1. **Cross-patch component merging (Theorem 2, second certificate):** the
   landed `clear_region_components` merges clear cells under same-patch
   same-depth dyadic edge adjacency only. Add the cross-patch adjacency
   certificate: two clear cells on patches p, p′ are adjacent when p and p′
   share a certified B-rep edge with parameter correspondence φ, the cells
   contain boundary segments τ ⊆ p, τ′ ⊆ p′ with φ(τ) ∩ τ′ ≠ ∅, and the
   shared-edge contact is certified non-transversal-free (the edge is a
   certified boundary edge of BOTH patches — reuse the landed
   membership/escalation evidence). Corner-only touches do NOT merge (a
   contact curve can pass through the corner). Merging is a union-find over
   the canonical cell order (Lemma 2.2/4.3 determinism); one witness per
   merged component via `witness_clear_region_flux`, unchanged.
2. **Arc arming (Cor 18.1 via Theorem 8):** route the per-pair gate's
   certified regular-arc output (`certify_regular_arc` + `continue_arcs`)
   into the transverse-split arming (`arm_certified_arc_direction`) so a
   certified arc direction arms `transverse_split` for the contact cells the
   arc crosses. Where no arc is certified, the landed isotropic schedule is
   untouched. The schedule is never a predicate: every certified bracket,
   verdict and golden is identical wherever both schedules complete
   (Theorem 19 posture).
3. **No change to A:** the per-pair gate bodies, the SegBound gate and the
   E.2 aggregation are landed and stay untouched.

## Cost model

Census baseline (quiet host, HEAD 533e10aa): witness_calls_total = 8,678
(baseline 10,001 pre-A2); contact_cell_count = 42,092 with zero arcs armed.
Prediction: (i) witness_calls_total falls to the true cross-patch component
count — predicted a large cut, exact value an output; (ii) on any pair where
an arc certifies, the crossed contact cells refine transversely —
contact_cell_count falls; where no arc certifies (the current f1/monocoque
state) the transverse gain is definitionally zero and this packet's value is
the proven arming pathway. Falsifiers: `region_witness_diag
witness_calls_total`; `arc_atlas_diag arc_boxes > 0` on the synthetic
transversal fixture through the production path; `flux_reduction_diag
contact_cell_count` on arming. FAILED_FITNESS records, never tunes.

## Honest scope note

The f1/monocoque `E_UNSUPPORTED_ENVELOPE / deviation_uncertified` refusal is
NOT this packet's target: it is an admission-coverage gap (a carrier deviation
class the kernel cannot certify), owner-adjudicated separately. This packet
changes the cost and arming structure of the funnel that runs BEFORE that
refusal.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green.
2. Fixtures in `lp_topo_atlas_compose1`: (a) two patches sharing a certified
   B-rep edge merge their clear cells into ONE component with ONE witness
   (cross-patch identity); (b) a corner-only touch does NOT merge
   (soundness); (c) a synthetic transversal pair's certified arc direction
   arms `transverse_split` through the production path and the transverse
   refinement's certified brackets equal the isotropic ones (Theorem 19
   identity); (d) `arc_atlas_diag arc_boxes > 0` on that fixture; (e)
   witness_calls_total determinism across 3 runs.
3. Scoped landed suites green (the standard 12); golden brackets unchanged.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
5. The f1/monocoque census is booked (TOPO-ATLAS-COMPOSE-1-F1-MONOCOQUE,
   quiet host) — do NOT run it in the worker environment.

```yaml
id:          TOPO-ATLAS-COMPOSE-1
contract:    [TOPO-ATLAS-COMPOSE-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-ATLAS-A2, TOPO-ATLAS-A3, TOPO-ATLAS-A4W]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_topo_atlas_compose1.rs
  - probe_out/
read_allow:
  - docs/CONTACT_ATLAS_ADMISSION_THEORY.md
  - docs/A4S2_EXTERNAL_THEORY_SOLUTIONS.md
  - loop/results/CENSUS-ROW.json
  - loop/results/TOPO-ATLAS-A2.json
tests_required: [truck123d/tests/lp_topo_atlas_compose1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn clear_region_components' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn witness_clear_region_flux' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn certify_regular_arc' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'arm_certified_arc_direction' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn transverse_split' truck123d/src/bd_bridge.rs"}
budget:      {turns: 40, ctx_tokens: 150000}
```
