# WORK PACKET TOPO-E4-A12-LEAF — the R-leaf certificate upgrade, combined: e4 entry wiring (phase 1) + the Rolle ladder fold certificate (phase 2)

Status: **READY (dependency-gated on TOPO-ADM-WIRE-1's landing; write sets clash until it lands)**.
This packet COLLAPSES the booked TOPO-E4-ENTRY and TOPO-A12-ROLLE (both rows
SUPERSEDED by this one; write sets collided on `characteristic.rs` and the two
concerns meet at the same R-leaf routing site). Two phases, **phase-gated
commits**: phase 1 is mechanical and COMMITS before phase 2 starts, so a
phase-2 SPEC_GAP strands nothing — the branch carries phase 1 adjudicable on
its own.

Theory of record: `docs/RECURSIVE_TOPOLOGY_SPEC.md` section 8 item 7 + the
E4-FLOATARM landing (phase 1); `docs/RECURSIVE_TOPOLOGY_ADDENDUM_A12.md`
(owner-authored, adopted after orchestrator verification; phase 2). Base
facts: the gate residual is 0 (TOPO-GATE-BUDGETS), the e4 float-Newton
proposal arm engages ONLY on the gate-bypass class 89/119 (16620/14960
proposals, 100% converged) while the R-leaf pairs 105/147/108/144 showed
proposals = 0 — their leaves enter the dovetail through
`interior_critical_seeds` with K-tagged reordered directions, and that entry
path never reaches the e4 arm.

## Phase 1 — the e4 entry wire (mechanical; commit before phase 2)

1. Trace the R-leaf entry: from `recursive_gate_partition`'s Residual verdict
   through the `interior_critical_seeds` interface into the per-direction
   dovetail; identify where the bypass-class path invokes `e4_propose` and
   why the R-leaf path does not (cite file:line for both paths).
2. Wire the e4 proposal arm at the shared proposal site so BOTH entries
   propose identically (same iteration constants, same acceptance thresholds;
   direction order still C1-canonical). The Krawczyk acceptance path is
   untouched. The certified interval path is untouched — float/proposer
   wiring only (soundness-neutral, choose-then-verify).
3. Census: `e4_proposals_by_entry` (gate-bypass vs R-leaf counts) — new named
   fields, append-only key order.
4. **Phase-1 acceptance** (committed before phase 2 starts): the f1/monocoque
   census recipe, 2 runs, bit-identical counters excluding wall-clock;
   R-leaf pairs 105/147/108/144 show nonzero proposals OR the phase records
   FAILED_FITNESS honestly — if proposals flow and Krawczyk still does not
   close, that is the certified-radius question, recorded, not hidden.
   (With GATE-BUDGETS landed the residual is 0; the falsifying comparison
   then runs against the GATE-BUDGETS acceptance counters and the leaf
   composition of the recorded hard pairs.)

## Phase 2 — the Rolle ladder fold certificate (A12.1/A12.2)

The leaf's arc-count certificate becomes the Rolle ladder: for g = dA·I, and
g_m = L_I,^m g (polynomial composition, m capped at 3-4), the test
"2k certified transversal crossings + ‖∇g_m‖ ≩ 0" certifies exactly k arcs,
no closed components. Handles m=1 (subsumes T3's nondegenerate fold, no
Krawczyk), B1 (m=2 in the same direction), B2 (higher m, any direction), and
fails correctly (typed fall-through) on the non-isolated g ≡ 0 class.

1. **The g_m composition**: L_I,^m g as Bernstein grid composition from the
   landed cofactor machinery. Grid sizing per addendum A12.3:
   N_m = Π_j(deg_j g_m + 1), for d = e_k bidegree ≈ (9+8m, 8+8m, 8+8m, 8+8m)
   (m=3: ~1.22M coefficients — size the composition buffers against N_m, and
   record the measured coefficient counts in the census). Interval enclosure
   of g_m over a box via the landed hull devices. Cap A12_M_MAX = 4 — a COST
   cap (A12.4's multiplicity cap M = 5346/5832 is the soundness dichotomy;
   the operational cap is justified only by the overestimation crossover).
2. **The ladder verdict**: at a leaf with certified crossings (G1 store),
   try m = 1..cap: ‖∇g_m‖ ≩ 0 ⇒ FOLD-ROLLE verdict with the arc count k
   (k = 0 ⇒ the certified-empty record). First m that certifies wins; the
   m-value joins the census. Exhausting the cap ⇒ typed fall-through to the
   next certificate in the composition order (T3-D direction change, then
   subdivide per TOPO-GATE-BUDGETS's routing rule). **Semantics note
   (A12.4): the fall-through is sound as ROUTING, not a degeneracy
   certificate** — failing every rung up to the cost cap proves nothing about
   the fold order; only exhausting m ≤ M would, and M is not reachable.
3. **The depth-prediction calibration (A12.6 — the falsifying counter the
   doctrine demands)**: for each rung m attempted on a leaf, Krawczyk-certify
   the regular root q of (G, g_{m−1}) in the leaf (it exists and is regular
   for an order-exactly-m critical point; g_j(p*) = 0 for j < m); any
   order-m fold in the box equals q; compute the predicted certification
   depth k_m = log₂(w·Λ·L_m/|g_m(p*)|) with |g_m(p*)| ≥ min‖∇g_m‖(B). The
   census records predicted |k_m| vs the depth at which the ladder actually
   certified. A box certifying DEEPER than |k_m|+1 is the falsifying event
   (E3, hypothesis (H), or the implementation is broken — the packet stops
   and records which).
4. **The locating fallback (optional, reporting only)**: (G, g_{m−1}) has a
   regular root that ordinary Krawczyk certifies — keep the landed
   H-Krawczyk T3 path as the locating instrument behind the ladder
   (T3-P2-G1's machinery, unchanged).
5. **Census**: `rolle_ladder` counters (m per leaf, arcs certified,
   fall-throughs by stage). Append-only key order; the sanctioned-counter-
   semantics rule for landed counter-expectation suites.
6. **Phase-2 acceptance**: the f1/monocoque census recipe, 2 runs,
   bit-identical counters excluding wall-clock; the falsifying comparison vs
   the GATE-BUDGETS acceptance: R-leaf counts must not grow, leaves newly
   closed by the ladder recorded per pair (the B1/B2 detection record).

## Hard constraints

The dovetail is never edited (phase 1 wires its proposal site only);
determinism (canonical order, no wall clock in counters); typed refusals
only (never an abort); no unwrap/expect/panic on new paths (H-1); float
assertions in the new test files need the same-line `// H-3` opt-out; cargo
via cargoq; long runs detached from script FILEs; ASCII prints.

## Stop conditions

1. Phase 2's composition would need new math beyond the addendum (not a
   re-entry into landed machinery) -> SPEC_GAP; commit phase 1 and stop.
2. The A12.6 falsifying event fires on real geometry -> stop and record
   (E3 vs (H) vs implementation defect — the adjudication routes, never the
   worker).
3. Any landed test flip that contradicts the phase-1 "both entries propose
   identically" contract -> stop; that is a wiring defect, not an
   expectation update.

## Deliverables

- Phase 1 commit: the shared-proposal-site wiring in
  `truck123d/src/atlas/characteristic.rs` (+ `bd_bridge.rs` if the trace
  shows the bypass path's `e4_propose` call lives there), the
  `e4_proposals_by_entry` census fields, new suite
  `truck123d/tests/lp_topo_e4_entry.rs` (R-leaf entry proposes on a
  synthetic residual fixture; bypass path unchanged; regression assertions
  on the landed counters).
- Phase 2 commit: the g_m composition + ladder verdict + calibration in
  `characteristic.rs`, `rolle_ladder` counters, new suite
  `truck123d/tests/lp_topo_a12_rolle.rs`: (a) the composition fixture —
  g_m matches the iterated flow derivative on a synthetic arc (the analytic
  oracle); (b) m=1 subsumes a T3 fixture; (c) a B1-shaped fixture
  (∇²g ≇ 0, coordinate d ∉ ∇²g) certifies at m=2 in the same direction;
  (d) a B2-shaped fixture (∇²g = 0) certifies at the cap; (e) the g ≡ 0
  fixture falls through typed; (f) k=0 certifies empty; (g) the A12.6
  calibration — on a fixture with known fold order, the predicted |k_m| is
  an upper bound on the actual certification depth (the (H)-monotonicity
  assertion, machine-checked).
- `docs/RECURSIVE_TOPOLOGY_SPEC.md`: the composition-order amendment (the
  leaf certificate order is now: e4-proposal → Rolle ladder m=1..cap →
  T3-D direction change → subdivide) — one subsection, phase-2 commit.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green.
2. Both new suites green (`lp_topo_e4_entry`, `lp_topo_a12_rolle`, all
   fixtures a–g).
3. Scoped landed suites green: lp_gate1_recursive, lp_topo_t3_p2_g1,
   lp_topo_t3_d, lp_topo_gate_budgets, lp_topo_s1_dodge, lp_topo3_ledger,
   lp_topo_local_m12, lp_topo_e4_float, lp_topo_local_c.
4. Both acceptance censuses committed (`loop/results/TOPO-E4-ENTRY-ACCEPT.json`,
   `loop/results/TOPO-A12-ROLLE-ACCEPT.json`) with the falsifying
   comparisons stated, phase 1's committed before phase 2 starts.
5. RESULT.json AT THE WORKTREE ROOT (one RESULT, both phases' notes,
   phase-2 anomalies explicit). COMMIT BEFORE writing RESULT.json.

```yaml
id:          TOPO-E4-A12-LEAF
contract:    [TOPO-E4-A12-LEAF]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-ADM-WIRE-1]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_topo_e4_entry.rs
  - truck123d/tests/lp_topo_a12_rolle.rs
  - docs/RECURSIVE_TOPOLOGY_SPEC.md
  - loop/results/TOPO-E4-ENTRY-ACCEPT.json
  - loop/results/TOPO-A12-ROLLE-ACCEPT.json
read_allow:
  - loop/results/TOPO-E4-FLOATARM-ACCEPT.json
  - loop/results/TOPO-GATE-BUDGETS-ACCEPT.json
  - docs/RECURSIVE_TOPOLOGY_SPEC.md
  - docs/RECURSIVE_TOPOLOGY_ADDENDUM_A12.md
tests_required: [truck123d/tests/lp_topo_e4_entry.rs, truck123d/tests/lp_topo_a12_rolle.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn interior_critical_seeds' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'e4_newton_proposals' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn dovetail_directions' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn krawczyk_certifies' truck123d/src/atlas/characteristic.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'A12.1' docs/RECURSIVE_TOPOLOGY_ADDENDUM_A12.md"}
  - {id: A6, min: 1, cmd: "grep -cE 'fn recursive_gate_partition' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 40, ctx_tokens: 160000}
```
