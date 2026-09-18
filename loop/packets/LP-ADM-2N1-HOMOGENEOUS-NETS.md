# WORK PACKET LP-ADM-2N1-HOMOGENEOUS-NETS — the exact homogeneous pair polynomial, derivative nets, cofactor tangent, and the corrected loop-free early exit

Implements primitives A–C and the corrected §6 early exit of the owner
spec **2N — Certified Pair Contact by Characteristic Seeding and
Tangent-Tube Continuation** (2026-09-17, supersedes 2M and 2L's
axis-chart discovery; the spec doc is the theory source and is cited
section-by-section below). The two counterexamples from the owner's
review — the same-side bump pair that refutes naive same-side
normal-cone separation, and the orientation-flip pair that refutes the
anti-separation fix — are negative fixtures here, recorded before any
production reliance.

Scope guard: ~450-650 production LOC.

```yaml
id:          LP-ADM-2N1-HOMOGENEOUS-NETS
contract:    [LP-ADM-2N1-HOMOGENEOUS-NETS]
class:       design
crates:      [truck123d]
depends_on:  [LP-ADM-2K-BERNSTEIN-PRUNE]
write_allow:
  - truck123d/src/atlas/homogeneous.rs
  - truck123d/src/atlas/tangent.rs
  - truck123d/src/atlas/mod.rs
  - truck123d/tests/lpadm_2n1_homogeneous.rs
read_allow:
  - loop/results/WAVE-3-DISCRIMINATOR.json
  - docs/CONTACT_ATLAS_SPEC.md
tests_required: [truck123d/tests/lpadm_2n1_homogeneous.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'pub struct TensorBernsteinPatch' vendor/truck/truck-certified/src/construct/patches.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'pub fn certify_chart4' truck123d/src/atlas/chart4.rs"}
  - {id: A3, min: 3, cmd: "grep -cE 'hull_contact_leaf_boxes' truck123d/src/bd_bridge.rs"}
budget:      {turns: 40, ctx_tokens: 130000}
```

## Pre-made judgements

1. **Spec §2 is implemented literally.** `F(u,v,s,t) = N_p W_q - N_q W_p`
   with the coefficient tensor of Lemma 2.3
   (`C_i[a,b,c,d] = phat_i[a,b] wq[c,d] - qhat_i[c,d] wp[a,b]`,
   multidegree `(d_p, d_p, d_q, d_q)` — 256 coefficients per component
   for bicubic). Theorem 2.2 is cited, not re-proven: zero sets and
   rank coincide with `G` on the domain under H0. The rational patches'
   numerator/weight nets come from the landed
   `TensorBernsteinPatch` admission substrate.
2. **Derivative nets (spec §3, primitive B)** by exact forward
   differences + outward rounding: first partials (multidegree
   `(2,3,3,3)` etc.) and the second-derivative Hessian net, cached once
   per pair (spec §18: `O(N_F)` objects).
3. **Cofactor tangent (spec §4, primitive C)**: `tau*(J)` as the signed
   3x3-minor vector of the 3x4 point/interval Jacobian, with Lemma 4.1
   cited. The zero-vector case (rank-2 signal) is a typed value, not an
   error — it feeds 2N2's rank-floor detector.
4. **The corrected §6 early exit — the owner's determinant criterion,
   NOT the spec's original Theorem 6.2.** The same-side normal-cone
   half-space test is REFUTED (counterexamples below) and must not be
   implemented. The criterion is: `exists d in R^3 with
   det[d, m, m'] != 0` for all `m` in `N_p(K)`, `m'` in `N_q(K)` —
   implemented as ONE outward-rounded sign check on the exact Bernstein
   coefficient hull of the bilinear product `d . (m x m')` over the
   cell (both normal fields are Bernstein; the product net is exact).
   Failure of the test proves nothing; the cell proceeds to the full
   critical solve (2N2). The two counterexamples are negative fixtures:
   (i) the same-side bump pair `P_p = (a, eps(c-|a|^2))`,
   `P_q = (a, 0)` must NOT prune (its normals are strictly same-side
   yet `Z` contains a closed transversal interior loop); (ii) the
   orientation-flip pair (cap outward normal up, plane outward normal
   down — they face each other) must likewise NOT prune.
5. **Registration follows the recorded `cfg(not(test))` adaptation**
   (the 2H/2I/2L precedent): the new leaves are additive and inert;
   no solver behavior changes; the `#[path]` spine harnesses stay
   unmodified.
6. **Determinism and outward rounding** throughout: coefficient
   assembly, differences, hull signs — all outward-rounded; identical
   input gives identical nets and signs.

## Done-when

1. check/fmt green; the new suite green on BOTH dev and
   `--profile quick`.
2. `truck123d/tests/lpadm_2n1_homogeneous.rs` green (NEW FILE):
   (a) the coefficient tensor matches the direct evaluation of
       `F = N_p W_q - N_q W_p` on sampled points (Theorem 2.2's zero-set
       claim, tested numerically);
   (b) the derivative nets contain the point derivatives on sampled
       points and the centered-form intersection of §3.3 is
       certificate-valid;
   (c) the cofactor tangent satisfies `J tau* = 0` on sampled Jacobians
       and vanishes exactly on a constructed rank-2 case (the 2N2
       detector's input contract);
   (d) the corrected early exit: the bump-pair and orientation-flip
       fixtures do NOT prune; a genuinely loop-free fixture (two
       opposing-facing planes, anti-separated normals) DOES prune;
   (e) determinism across repeated runs.
3. Existing suites green unmodified (the R^3 landed machinery —
   `certify_chart`, `cover_projection` — is untouched).
4. `cargo clippy -p truck123d --lib --locked` clean on the diff.
5. `RESULT.json` at the worktree root. **COMMIT BEFORE RESULT.**

## House rules

cargoq shim; H-3 same-line opt-outs; the new leaves carry the H-1
deny; no `vendor/truck/**` or `corpus/ttc/**` edits; determinism
discipline. The spec doc is the theory source — cite section numbers;
deviations from the spec text are recorded adaptations, never silent.
