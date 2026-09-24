# WORK PACKET TOPO-T3-D — directional d for the fold leaf (the B1 rescue, generalized)

Status: **READY (dependency-gated on TOPO-T3-P2-G1's landing; write sets clash)**.
Theory of record: `docs/RECURSIVE_TOPOLOGY_SPEC.md` — T3 is stated for GENERAL
d ("Let g = d·τ"), section 0.2 makes the direction a parameter (soundness holds
for every d), and the spec's own remark: "A fold that is degenerate in direction
d is avoided by changing d." TOPO-T3-P2-G1's judgement 1 pins d = e_k* (best
coordinate) to stay in the landed vocabulary. This packet generalizes: the fold
leaf's H-Krawczyk is attempted first in the best coordinate, then (on a
NonContraction diagnostic) in direction d = float(Dτ·τ*)(c) normalized — the
tangent-turning direction, which escapes coordinate degeneracy unless the
tangent field is stationary to first order (the genuine B2 class, booked
separately).

## Why this is sound without new theory

- d·τ is a cofactor combination of the landed minors: d·τ = Σ d_k(−1)^k M_k
  (spec Lemma 0.1(1)); the interval enclosure of d·τ composes from the LANDED
  ⟦M_k⟧ enclosures — no new evaluation machinery (vendor precedent:
  `kernel/minor_algebra.rs:112 a_dot_m`).
- Direction choice is a float parameter (§0.2 choose-then-verify): it affects
  only whether the certificate succeeds, never soundness. The degenerate-fold
  condition in direction d is ∇(d·τ)·τ* = d·(Dτ·τ*) = 0 — a codimension-1
  condition; the float estimate of Dτ·τ* at the leaf centre comes from the
  E4 second-difference machinery (landed: `eval_second`/`rational_second_e4`).
- Fallback chain: e_k* → Dτ·τ*-direction → R (typed, K-tagged, exactly today's
  path). A leaf that fails in every attempted direction is recorded with the
  direction list in its census record — that record is the B2 detector.

## Segments

1. Generalize the fold-leaf H-system construction to arbitrary d (the H=(G,g)
   assembly parameterized; ⟦∇g⟧ via the same interval linear combination).
2. The direction ladder: e_k* first (unchanged), then the float
   Dτ·τ*-direction, capped at 2 attempts per leaf (budget: each attempt costs
   one Krawczyk step; the cap is a typed dodge-budget-class refusal).
3. Census: `fold_direction_ladder` counters (attempts, which direction
   certified). Append-only key order.
4. Tests: a synthetic leaf whose fold is degenerate in every coordinate but
   nondegenerate in the Dτ·τ*-direction (constructible: a planar cubic arc
   with an inflection in the parameter domain), plus the both-directions-
   degenerate case asserting the typed R fallback with the direction record.

## Done-when

1. fmt green; lib check green; new suite `lp_topo_t3_d` green; scoped landed
   suites green (lp_gate1_recursive, lp_topo_t3_p2_g1, lp_topo_s1_dodge,
   lp_topo_local_m12).
2. Acceptance: the f1/monocoque census recipe, 2 runs, bit-identical counters
   excluding wall-clock; the falsifying comparison vs the T3-P2-G1 acceptance:
   R-leaf counts must not grow, and any leaf newly closed by the ladder is
   recorded per pair.
3. RESULT.json AT THE WORKTREE ROOT. COMMIT BEFORE writing RESULT.json.

```yaml
id:          TOPO-T3-D
contract:    [TOPO-T3-D]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-T3-P2-G1]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_topo_t3_d.rs
  - docs/RECURSIVE_TOPOLOGY_SPEC.md
read_allow:
  - loop/results/TOPO-T3-P2-G1-ACCEPT.json
  - docs/RECURSIVE_TOPOLOGY_SPEC.md
tests_required: [truck123d/tests/lp_topo_t3_d.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn residual_box_around' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn recursive_certified_gate' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn krawczyk_certifies' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'Theorem C' docs/RECURSIVE_TOPOLOGY_SPEC.md"}
budget:      {turns: 20, ctx_tokens: 80000}
```
