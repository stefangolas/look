# WORK PACKET TOPO-A12-ROLLE — the Rolle ladder fold certificate (A12.1/A12.2)

Status: **READY (dependency-gated on TOPO-T3-P2-G1's landing; write sets clash)**.
Theory of record: `docs/RECURSIVE_TOPOLOGY_ADDENDUM_A12.md` (owner-authored,
adopted after orchestrator verification; supersedes the deflation sketch for
degenerate folds). The leaf's arc-count certificate becomes the Rolle ladder:
for g = d·τ and g_m = L_τ^m g (polynomial composition, m capped at 3-4), the
test "2k certified transversal crossings + ⟦g_m⟧ ∌ 0" certifies exactly k arcs,
no closed components. Handles m=1 (subsumes T3's nondegenerate fold, no
Krawczyk), B1 (m=2 in the same direction), B2 (higher m, any direction), and
fails correctly (typed fall-through) on the non-isolated g ≡ 0 class.

## Segments

1. **The g_m composition**: L_τ^m g as Bernstein grid composition from the
   landed cofactor machinery. Grid sizing per addendum A12.3:
   N_m = ∏_j(deg_j g_m + 1), for d = e_k bidegree ≤ (9+8m, 8+8m, 8+8m, 8+8m)
   (m=3: ≈ 1.22M coefficients — size the composition buffers against N_m, and
   record the measured coefficient counts in the census). Interval enclosure
   of g_m over a box via the landed hull devices. Cap A12_M_MAX = 4 — a COST
   cap (A12.4's multiplicity cap M = 5346/5832 is the soundness dichotomy;
   the operational cap is justified only by the overestimation crossover).
2. **The ladder verdict**: at a leaf with certified crossings (G1 store),
   try m = 1..cap: ⟦g_m⟧ ∌ 0 ⇒ FOLD-ROLLE verdict with the arc count k
   (k = 0 ⇒ the certified-empty record). First m that certifies wins;
   the m-value joins the census. Exhausting the cap ⇒ typed fall-through to
   the next certificate in the composition order (T3-D direction change,
   then subdivide per TOPO-GATE-BUDGETS's routing rule). **Semantics note
   (A12.4): the fall-through is sound as ROUTING, not a degeneracy
   certificate** — failing every rung up to the cost cap proves nothing about
   the fold order; only exhausting m ≤ M would, and M is not reachable.
3. **The depth-prediction calibration (A12.6 — the falsifying counter the
   doctrine demands)**: for each rung m attempted on a leaf, Krawczyk-certify
   the regular root q of (G, g_{m−1}) in the leaf (it exists and is regular
   for an order-exactly-m critical point; g_j(p*) = 0 for j < m); any
   order-m fold in the box equals q; compute the predicted certification
   depth k_m = log₂(w₀·L_m/|g_m(p*)|) with |g_m(p*)| ≥ min|⟦g_m⟧(B)|. The
   census records predicted ⌈k_m⌉ vs the depth at which the ladder actually
   certified. A box certifying DEEPER than ⌈k_m̂⌉ is the falsifying event
   (E3, hypothesis (H), or the implementation is broken — the packet stops
   and records which).
3. **The locating fallback (optional, reporting only)**: (G, g_{m−1}) has a
   regular root that ordinary Krawczyk certifies — keep the landed
   H-Krawczyk T3 path as the locating instrument behind the ladder
   (T3-P2-G1's machinery, unchanged).
4. **Census**: `rolle_ladder` counters (m per leaf, arcs certified, fall-
   throughs by stage). Append-only key order; the sanctioned-counter-
   semantics rule for landed counter-expectation suites.
5. **Acceptance**: the f1/monocoque census recipe, 2 runs, bit-identical
   counters excluding wall-clock; the falsifying comparison vs the
   T3-P2-G1 acceptance: R-leaf counts must not grow, leaves newly closed by
   the ladder recorded per pair (the B1/B2 detection record).

## Hard constraints

The dovetail is never edited; determinism (canonical order, no wall clock in
counters); typed refusals only (never an abort); cargo via cargoq; long runs
detached from script FILEs; ASCII prints.

## Done-when

1. fmt green; lib check green; new suite `lp_topo_a12_rolle` green: (a) the
   composition fixture — g_m matches the iterated flow derivative on a
   synthetic arc (the analytic oracle); (b) m=1 subsumes a T3 fixture;
   (c) a B1-shaped fixture (κ ≠ 0, coordinate d ⊥ κ) certifies at m=2 in the
   same direction; (d) a B2-shaped fixture (κ = 0) certifies at the cap;
   (e) the g ≡ 0 fixture falls through typed; (f) k=0 certifies empty;
   (g) the A12.6 calibration — on a fixture with known fold order, the
   predicted ⌈k_m̂⌉ is an upper bound on the actual certification depth (the
   (H)-monotonicity assertion, machine-checked).
2. Scoped landed suites green: lp_gate1_recursive, lp_topo_t3_p2_g1,
   lp_topo_s1_dodge, lp_topo3_ledger, lp_topo_local_m12.
3. The acceptance census committed as `loop/results/TOPO-A12-ROLLE-ACCEPT.json`
   with the falsifying comparison stated.
4. RESULT.json AT THE WORKTREE ROOT. COMMIT BEFORE writing RESULT.json.

```yaml
id:          TOPO-A12-ROLLE
contract:    [TOPO-A12-ROLLE]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-T3-P2-G1]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_topo_a12_rolle.rs
  - docs/RECURSIVE_TOPOLOGY_ADDENDUM_A12.md
read_allow:
  - loop/results/TOPO-T3-P2-G1-ACCEPT.json
  - docs/RECURSIVE_TOPOLOGY_ADDENDUM_A12.md
  - docs/RECURSIVE_TOPOLOGY_SPEC.md
tests_required: [truck123d/tests/lp_topo_a12_rolle.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn recursive_gate_partition' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'A12.1' docs/RECURSIVE_TOPOLOGY_ADDENDUM_A12.md"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn krawczyk_certifies' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn residual_box_around' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 25, ctx_tokens: 100000}
```
