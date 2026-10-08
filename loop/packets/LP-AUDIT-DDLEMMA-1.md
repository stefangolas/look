# WORK PACKET LP-AUDIT-DDLEMMA-1 - theorem<->code correspondence: the compensated double-double determinant and the section-13 soundness lemma (survey, read-only)

Status: READY (2026-10-06, HEAD 19ac36ce; wave member of the
correctness-audit program - the owner directive: theorems correct AND
code matching). The lemma's AUTHOR is the orchestrator; this packet
exists because author-reviewing his own soundness argument is the
failure mode of the last three rounds. Independent review, verdicts
with file:line evidence, SPEC_GAP over guess.

## Claims (each: (T) derivation re-derived line by line; (C) code matches; (F) fixture tests the content)

- **D1. two_sum / two_prod exactness.** (T) Knuth two-sum is exact for
  finite non-overflow operands; two_prod via one fused mul_add
  residual is exact under the RESTRICT_ETA discipline (one fma, no
  double rounding). (C) tangent_tube.rs two_sum/two_prod - verify the
  err expressions are the exact residuals (quick_two_sum's
  precondition |a| >= |b|: find every call site and check it holds or
  is irrelevant). (F) does lp_cofactor_dd1 pin exactness on
  adversarial operands (cancellation, asymmetric magnitudes)?
- **D2. The DoubleDouble add/mul chains.** (T/C) each carries ONE
  low-word rounding at scale eps^2 * running magnitude - read add()
  and mul() operation by operation and verify the error term the doc
  claims is the only discarded one. (F) coverage of the chains.
- **D3. det3_dd exactness + det3_dd_residual bound.** (T) six triple
  products accumulated: |c - det(m)| <= 1024 * eps^2 * S(m) with S the
  float sum of absolute triple products (a valid upper bound by the
  triangle inequality?). Is 1024 conservative for the actual chain
  length? (C) read the accumulation against the claim; the
  non-finite INFINITY escape. (F) adversarial-magnitude fixtures.
- **D4. compensated_det3_interval = the section-13 lemma.** (T) the
  segment-integral mean-value argument: g(t) = det(m + t(M*-m)),
  g' = sum (M*_ij - m_ij) cofactor_ij(m + t(M*-m)) EXACTLY (partials
  of a multilinear function), |integral g'| <= integral |g'|, the
  segment lies in the box, the interval 2x2 cofactor over-encloses
  sup|cofactor|. Re-derive INDEPENDENTLY - do not trust the doc's
  prose. (C) the hw_ij half-width computation (asymmetric intervals
  handled?), the radius accumulation's next_up discipline, the
  final two_sum residual capture, outward-rounded endpoints.
  (F) a fixture whose exact minor is known in closed form.
- **D5. The consumption order.** (C) compensated_cofactor_tangent's
  sign convention vs interval_cofactor_tangent's (-1)^axis parity;
  compensated_certified_tangent_over's placement in
  continue_trace_leaf_certified_enclosed_compensated (BEFORE the
  interval fallback ladder, per the landing claim).

## Deliverable

SURVEY.json (rows: claim, verdict theorem_correct / code_matches /
fixture_sufficient / MISMATCH / SPEC_GAP, file:line, reason,
confidence) + report.md. No fixes proposed.

```yaml
id:          LP-AUDIT-DDLEMMA-1
contract:    [LP-AUDIT-DDLEMMA-1]
class:       survey
crates:      [truck123d]
needs:       []
depends_on:  [LP-SEPARATED-RECORDS-1]
write_allow:
  - probe_out/audit_ddlemma1/
  - loop/results/LP-AUDIT-DDLEMMA-1.json
read_allow:
  - truck123d/src/atlas/tangent_tube.rs
  - truck123d/tests/lp_cofactor_dd1.rs
  - docs/SEED_BOTTLENECK_THEORY.md
tests_required: []
anchors:
  - {id: D1, min: 1, cmd: "grep -cE 'fn det3_dd' truck123d/src/atlas/tangent_tube.rs"}
  - {id: D2, min: 1, cmd: "grep -cE 'fn compensated_det3_interval' truck123d/src/atlas/tangent_tube.rs"}
  - {id: D3, min: 1, cmd: "grep -cE 'fn two_sum' truck123d/src/atlas/tangent_tube.rs"}
  - {id: D4, min: 1, cmd: "grep -cE 'section 13|## 13' docs/SEED_BOTTLENECK_THEORY.md"}
budget:      {turns: 14, ctx_tokens: 70000}
```
