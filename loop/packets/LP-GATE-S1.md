# WORK PACKET LP-GATE-S1 — gate-stage mechanical wins: preconditioner reuse radius, restriction caching, cell-level candidates

Status: **READY (dependency-gated on TOPO-ATLAS-A4W)**. Theory:
`docs/GATE_STAGE_RUNTIME_PROBLEM.md` P-1/P-2 + the adjudicated tube-architecture
addendum (§4 preconditioner-reuse lemma, §10 restriction discipline, §11
cell-level candidates). Measured context: stage A ≈ 162s — 2.38M
separation calls (~7µs) over 6,378 cover cells from 233 candidate pairs (a
~10⁴ ratio of predicate invocations to geometrically interesting pairs).

## Design (pre-made)

1. **Preconditioner certified reuse radius (§4 lemma):** C ≈ inverse
   computed at a certified segment/box, reused while
   `‖I − C·J₀‖ + ‖C‖·L_J·r < 1` holds, with the certified Lipschitz bound
   `‖J − J₀‖ ≤ L_J·r` from the landed derivative enclosures. A cheap
   residual re-test at each new box (`ρ = ‖I − C·D_xF(mid)‖`) decides
   reuse vs recompute — the recompute count is a census counter
   (`preconditioner_recomputes`), never a tuning knob.
2. **Restriction discipline (§10):** child control nets come from de
   Casteljau linear combinations of the PARENT's coefficients (flat
   fixed-degree arrays, precomputed derivative nets) — never a fresh
   polynomial evaluation on the child domain. Where the current path
   re-evaluates, it switches to parent-coefficient restriction; a
   fixture pins child-net equality against fresh evaluation.
3. **Cell-level persistent candidates (§11):** within a surviving pair,
   the per-cell opposing-candidate set inherits monotonically
   (`C(U_child) ⊆ C(U)` — Cor 3.1/20.1 semantics the frontier already
   guarantees at pair level), carried as bitsets over the pair's patch
   list; sibling cells intersect. The 2.38M pairwise separation calls
   become per-cell candidate-list scans; the certificate atlas (landed)
   keys the per-node facts.
4. **No verdict changes (Theorem 19 posture):** the cascade's soundness
   and completeness are predicate-level and untouched; only cost moves.
   SegBound-sufficiency caveat respected: a failed cheap test never
   suppresses an expensive certificate attempt — it only orders it.

## Cost model

Baseline (quiet host, HEAD 533e10aa): stage A ≈ 162s; 2.38M separation
calls; preconditioner recomputes unmeasured (counter lands with this
packet). Predictions: candidate-list filtering cuts separation calls by
the accidental-overlap factor (the §13 O(ρr³) localization term);
restriction caching cuts per-node evaluation cost; reuse cuts 3×3
inversions to ~one per arc-neighborhood. Falsifiers (all census counters,
never tuned): ranges_separate_calls, preconditioner_recomputes,
seed_elapsed_us certified wall keys.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green.
2. Fixtures in `tests/lp_gate_s1.rs`: (a) reuse-radius soundness — a
   reused C certifies exactly the boxes the fresh C certifies on a
   synthetic arc (the reuse lemma's inequality verified on certified
   bounds); (b) child-net equality: de Casteljau restriction == fresh
   evaluation, bitwise, on subdivided nets; (c) candidate-set monotonicity
   `C(child) ⊆ C(parent)` pinned on a subdivision chain; (d) counter
   determinism across 3 runs.
3. Scoped landed suites green (the standard 12); golden brackets unchanged.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
5. Census booked (LP-GATE-S1-CENSUS, quiet host) — do NOT run the door in
   the worker environment.

```yaml
id:          LP-GATE-S1
contract:    [LP-GATE-S1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-ATLAS-A4W]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_gate_s1.rs
  - probe_out/
read_allow:
  - docs/GATE_STAGE_RUNTIME_PROBLEM.md
  - loop/results/CENSUS-ROW.json
tests_required: [truck123d/tests/lp_gate_s1.rs]
anchors:
  - {id: A1, min: 3, cmd: "grep -rcE 'fn krawczyk' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 2, cmd: "grep -rcE 'fn contract_square4' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 10, cmd: "grep -rcE 'FaceKey' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'de_casteljau|deCasteljau' truck123d/src/bd_bridge.rs"}
budget:      {turns: 40, ctx_tokens: 150000}
```
