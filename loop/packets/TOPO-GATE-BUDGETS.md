# WORK PACKET TOPO-GATE-BUDGETS — adaptive per-pair gate budgets from the computed certificate radius (Outcome C's enabler)

Status: **READY (dependency-gated on TOPO-T3-P2-G1's landing; write sets clash)**.
Theory of record: `docs/RECURSIVE_TOPOLOGY_SPEC.md` — Lemma 9 + Theorem C (the
certificate scale r* and the leaf-count bound), section 8 item 3, and the
judgement-10 retuning rule ("h_min/N_max retuning requires a new packet" — this
is that packet). The measured motivation: PROBE-2 way-2 r* = 1.3e-4..2.7e-3 on
the hard pairs implies certification depths of ~35-52, while the enclosing
seed-local recursion caps depth at 6 (`SCT_SEED_SUBDIV_MAX_DEPTH`) and the gate
gave up at depth <= 3. Whatever T3-P2-G1 concludes, SOME monocoque geometry (and
generic near-coincident geometry generally — the Outcome C class) certifies only
at depth; the budget structure must allow reaching it, bounded by the theory.

## Design (no new theory)

1. **Computed r***: per pair, from the landed PairNet control net (E4-FLOATARM:
   `build_pair_net`), compute L_0, L_1, J-hat, L_tau (spec E3/E3' definitions)
   and r* = min(tau_min/(3 L_tau), min(sigma_3,1)/(20 L_1)) with tau_min,
   sigma_3 sampled at the pair's certified crossings and gate-visited centres.
   This replaces the fixed empirical h_T with a per-pair computed scale.
2. **Adaptive budgets**: depth ceiling and node ceiling derived from r* by the
   Theorem-4'/S3 shrink arithmetic (middle-half splits: width shrinks 3/4 per
   4 levels), capped by hard absolutes (depth <= 60, nodes <= 2^18 per pair)
   and by the enclosing recursion's ceiling being RAISED to match
   (`SCT_SEED_SUBDIV_MAX_DEPTH` 6 -> the computed bound; `SCT_SEED_SUBDIV_MAX_
   CHILDREN` rescaled). The gate refuses typed (`budget_exhausted`) exactly as
   today when caps fire — never a hang.
3. **The R-routing amendment (the Outcome C decision)**: a leaf whose faces
   are Tangential and whose width is still > r*-derived h_T is SUBDIVIDED
   (spec GATE pseudocode: no Tangential->R rule exists there), not routed to
   the dovetail. Tangential->R remains ONLY for width <= h_T (genuine
   fold/residual territory). This aligns the landed routing with the spec's
   algorithm and is the spec amendment recorded in the ledger with this
   landing.
4. **Census**: `budgets` record per pair (computed r*_bits, depth ceiling,
   node ceiling, widths at refusal); append-only key order. The falsifying
   acceptance: the f1/monocoque census, 2 runs, bit-identical excluding
   wall-clock; walls REPRICED honestly — certification at depth may cost more
   than the depth-3 refusals did; the Theorem-C leaf count is the prediction,
   not a gate.

## Hard constraints

- The dovetail is never edited; the 1.6 s figure stays a prediction, never a
  gate; determinism (canonical order, no wall clock); cargo via cargoq; long
  runs detached from script FILEs; ASCII prints.
- N_max/h_min hard absolutes are recorded in the ledger with this landing
  (the sanctioned-counter-semantics rule covers the landed budget-constant
  suites, updated inline with justification).

## Done-when

1. fmt green; lib check green; new suite `lp_topo_gate_budgets` green
   (fixtures: r* computation on a synthetic pair with known constants; a
   depth-ceiling case that subdivides past the old 6 and certifies; a
   budget-exhaustion typed refusal; the Tangential->h_T-only-R routing rule).
2. Scoped landed suites green (lp_gate1_recursive, lp_topo_t3_p2_g1,
   lp_topo_s1_dodge, lp_topo3_ledger, lp_topo5_subdiv, lp_topo_local_m12) —
   counter-expectation updates inline with justification.
3. The acceptance census committed as
   `loop/results/TOPO-GATE-BUDGETS-ACCEPT.json` with the repriced walls and
   the falsifying comparison vs TOPO-GATE-1-ACCEPT.json stated.
4. RESULT.json AT THE WORKTREE ROOT. COMMIT BEFORE writing RESULT.json.

```yaml
id:          TOPO-GATE-BUDGETS
contract:    [TOPO-GATE-BUDGETS]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-T3-P2-G1, TOPO-E4-FLOATARM]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_topo_gate_budgets.rs
  - docs/RECURSIVE_TOPOLOGY_SPEC.md
read_allow:
  - loop/results/TOPO-GATE-1-ACCEPT.json
  - loop/results/TOPO-S1-DODGE-ACCEPT.json
  - loop/results/TOPO-E4-FLOATARM-ACCEPT.json
  - docs/RECURSIVE_TOPOLOGY_SPEC.md
tests_required: [truck123d/tests/lp_topo_gate_budgets.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn build_pair_net' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'SCT_SEED_SUBDIV_MAX_DEPTH' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn recursive_gate_partition' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'Theorem C' docs/RECURSIVE_TOPOLOGY_SPEC.md"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn krawczyk_certifies' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 25, ctx_tokens: 100000}
```
