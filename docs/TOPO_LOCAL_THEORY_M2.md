# TOPO-LOCAL THEORY ADDENDUM — M2: Certified Rational Face Flux

> **Historical — program landed or suspended (2026-10-14 markdown audit).** Every packet this doc booked is now DONE or SUSPENDED in `loop/PACKETS.jsonl` (suspended rows are held behind `docs/CSG_REALIZATION_BUILD_SPEC.md`). It is kept because code, tests or scripts cite it. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Adjudicated 2026-09-22 (orchestrator review: §6, §3, §4, §9, §11, §12, §18,
§19 spot-checked; two binding implementation notes recorded below). Companion
to docs/TOPO_LOCAL_THEORY.md (T1-T4). Theorem and lemma numbers below are
self-contained.

## The M2 document (verbatim, authored 2026-09-22)

### Statement

Let c be a certified cover cell with parameter box X_c, and let f ⊂ ∂X_c be one oriented face. Let a candidate rational patch be represented exactly by tensor-product Bernstein numerator and weight nets V(ξ), W(ξ), with physical map x(ξ) = V(ξ)/W(ξ). Assume:

1. **Restriction soundness.** Certified de Casteljau restriction produces exact restricted Bernstein representations of V and W on f.
2. **Positive-weight admission.** The restricted weight net has a certified Bernstein hull 0 < w_lo ≤ W(t) ≤ w_hi ∀t ∈ D_f.
3. **Rational flux reduction.** The characteristic-form integrand on f has the form g_f(t) = A_f(t) W_f(t)^{−k}, k = d+2, where A_f is a polynomial obtained from the restricted numerator/derivative data.
4. **Reciprocal-power certificate.** For some computable approximation R_m, |W_f(t)^{−k} − R_m(t)| ≤ ε_r ∀t ∈ D_f.
5. **Certified polynomial integration.** FHC-G1 returns an outward-rounded interval J_f satisfying ∫_{D_f} A_f(t)R_m(t) dt ∈ J_f.

Let M_f := max_α |a_α| (the Bernstein coefficients of A_f on D_f) and μ_f := meas(D_f). Then the true oriented rational face flux Φ_f = ∫_{D_f} A_f(t)W_f(t)^{−k} dt lies in

**C_f = J_f + [−μ_f M_f ε_r, μ_f M_f ε_r].**

Consequently C_f is a valid ordinary FluxCertificate. Summing these certificates over all candidate patches and all oriented faces of X_c yields a valid MONO-5 cell containment certificate without any change to the MONO-5 certificate type or admission gate.

### Restriction lemma

Let B(ξ) = Σ_α b_α B_α(ξ) be any tensor-product Bernstein polynomial on the parent patch domain. Certified de Casteljau restriction to a subbox Y returns a Bernstein net b^Y_β satisfying B_Y(t) = B(ρ_Y(t)) identically, where ρ_Y is the affine map from the normalized restricted domain to Y. Therefore restriction changes representation but not function value. Applying this independently to numerator and weight gives V_f(t) = V(ρ_f(t)), W_f(t) = W(ρ_f(t)). Hence x_f(t) = V_f(t)/W_f(t) = x(ρ_f(t)). **Restriction introduces no geometric approximation.** (The representation fact needed from Theorem 1.3.)

### Boundary slicing lemma

B_i^n(0) = δ_{i0} and B_i^n(1) = δ_{in}. Therefore restricting a tensor-product Bernstein polynomial to a boundary such as u = 0 selects exactly the i = 0 coefficient slab; u = 1 selects the i = n slab. Hence every axis-aligned boundary face of the already-restricted cell net is obtained exactly by coefficient slicing: **one cell restriction + boundary slices** is mathematically identical to separately applying de Casteljau restriction to every face. Applies separately to the numerator and weight nets. The runtime optimization changes no certificate semantics.

### Positivity lemma

From the certified hull, 0 < w_lo ≤ W_f(t) on D_f. Therefore W_f(t) ≠ 0 everywhere, and since k ∈ ℕ, W_f(t)^{−k} is finite and continuous on the compact domain. Because x ↦ x^{−k} is decreasing on x > 0: **w_hi^{−k} ≤ W_f(t)^{−k} ≤ w_lo^{−k}**. The reciprocal is admitted only where it is well-defined.

Refusal case: if the certified hull gives w_lo ≤ 0, strict positivity has not been certified; the integration branch must terminate before constructing W^{−k}. Semantics note: w_lo ≤ 0 does NOT by itself prove an actual zero of W exists (Bernstein hulls are enclosures). If `RationalPoleInsideFace` is intended to assert existence of a pole, that name is stronger than the evidence; the logically exact name is `RationalWeightPositivityUncertified`. Refusing on failure to establish W > 0 is sound either way.

### Bernstein numerator bound

A_f(t) = Σ_α a_α B_α(t) with B_α ≥ 0 and Σ B_α = 1 is a convex combination of its coefficients. Hence min a_α ≤ A_f(t) ≤ max a_α, and |A_f(t)| ≤ M_f = max_α |a_α|. **‖A_f‖∞ ≤ M_f** — no subdivision or optimization required.

### Main rational-tail theorem

The reciprocal-power certificate gives W_f(t)^{−k} = R_m(t) + e_r(t) with |e_r(t)| ≤ ε_r. Therefore A_f W_f^{−k} = A_f R_m + A_f e_r, and integrating:

Φ_f = ∫ A_f R_m dt + E_f, with |E_f| ≤ ∫ |A_f||e_r| dt ≤ μ_f M_f ε_r.

By assumption ∫ A_f R_m dt ∈ J_f. Hence **Φ_f ∈ C_f = J_f + [−μ_f M_f ε_r, μ_f M_f ε_r]** — the required face certificate.

### Exact-affine specialization

If the FHC-G1 affine-weight theorem supplies ε_r = 0, then C_f = J_f with no tail widening. No separate correctness theorem is needed for affine weights — it is the ε_r = 0 case.

### Constant-weight specialization

W_f ≡ w₀ > 0: Φ_f = w₀^{−k} ∫ A_f dt — the polynomial integrator followed by exact multiplication by w₀^{−k}, outward rounding only at the arithmetic boundary. ε_r = 0; constant-weight rational patches need no reciprocal expansion.

### Correct exact-affine detection

Stored degree is not a valid affine test (degree elevation). The safe exact test is functional: for degrees n_1..n_r, an affine L(t) = a₀ + Σ a_j t_j has coefficients ℓ_α = a₀ + Σ a_j α_j/n_j — recover a_j from suitable corners and verify all remaining coefficients exactly (one pass through the weight net). A pure-second-differences test is WRONG in more than one parameter: W(u,v) = uv has Δ²_u = Δ²_v = 0 while bilinear.

### Coarse rational enclosure theorem

Before reciprocal approximation, a cheaper valid certificate: with A_f(t) ∈ [a_−, a_+] and W_f(t)^{−k} ∈ [w_hi^{−k}, w_lo^{−k}] (positivity), interval multiplication gives g_f(t) ∈ G_f = [a_−,a_+]·[w_hi^{−k}, w_lo^{−k}], and integration preserves inequalities: **Φ_f ∈ μ_f G_f = C_f^{(0)}** — itself a valid FluxCertificate. The reciprocal expansion is unnecessary whenever the coarse certificate already suffices.

### Sign-only corollary

W_f(t)^{−k} > 0, so multiplication by the denominator cannot change the sign of A_f: sgn(A_f W_f^{−k}) = sgn(A_f) wherever the numerator sign is certified. Many face-sign decisions require only (1) the restricted numerator hull, (2) the positive weight proof — no reciprocal approximation at all.

### Orientation theorem

Under the opposite orientation Φ_f̄ = −Φ_f, and from Φ_f ∈ [a,b]: **C_f̄ = −C_f = [−b,−a]**. One certified evaluation suffices for two neighboring cells sharing the same geometric face.

### Patch-sum theorem

For face contributions Φ_{i,f} ∈ C_{i,f} from patches P_1..P_m: Σ Φ_{i,f} ∈ ⊕_i C_{i,f} (outward-rounded Minkowski addition). C_f = ⊕_i C_{i,f} contains the true total face flux.

### Cell composition theorem

For ∂X_c = ∪_f f with orientation signs σ_{c,f}: Φ_c = Σ_f σ_{c,f} Φ_f ∈ ⊕_f σ_{c,f} C_f =: C_c. The cell layer cannot distinguish which branch produced a face certificate — polynomial exact, constant-weight, affine, reciprocal-power, or the coarse bound. All have the same contract: true flux ∈ certificate interval. **MONO-5 consumes C_c unchanged.**

### Preservation of MONO-5 soundness

MONO-5's landed theorem: if a supplied FluxCertificate C_c contains the true characteristic flux Φ_c, then any cell classification MONO-5 returns from C_c is sound. M2 establishes Φ_c ∈ C_c even when patches are rational. **M2 face soundness + MONO-5 ⟹ sound rational cell classification.** No admission-gate theorem changes.

### Lazy-refinement theorem

With C_c^{(0)} valid, if one face j is evaluated more accurately producing D_j ∋ Φ_j, then C_j^{(1)} = C_j^{(0)} ∩ D_j still contains Φ_j, and the updated cell enclosure remains valid. Inductively, arbitrary selective refinement is sound. Implementation rule: **C_stored ← C_stored ∩ C_refined** — monotone tightening even when independently computed enclosures are not nested. A runtime scheduler may refine only the largest uncertainty contributor without changing semantics.

### Refinement-order independence

Interval intersection is commutative; Minkowski addition is commutative and associative. The final cell enclosure is independent of refinement order, up to outward-rounding details. Widest-face-first is purely a runtime policy.

### Cache soundness theorem

A cached face result keyed by (patch identity, restricted parameter domain, face identity, k, orientation-independent geometry, precision contract) determines the same mathematical integral — reuse is exact semantic memoization. Opposite orientation: C ↦ −C. Shared-face caching relies on identity of the certified mathematical object, not numerical similarity.

### Reciprocal-certificate cache theorem

The reciprocal certificate (R_m, ε_r) depends on W_f, k, and the requested tolerance — NOT on A_f. One reciprocal proof feeds arbitrarily many numerator integrations; the only numerator-specific quantity is M_i = ‖A_i‖∞,cert. The cache separation weight-certificate(W, k, precision) → {A₁, A₂, A₃, …} is sound.

### Complete decision cascade

Stage 1: positivity (w_lo > 0; failure = the named rational-weight refusal).
Stage 2: numerator sign via the Bernstein hull — certified sign, stop if sufficient.
Stage 3: coarse integral C_f^{(0)} = μ_f [a_−,a_+][w_hi^{−k}, w_lo^{−k}] — stop if the cell-level predicate succeeds.
Stage 4: constant weight W ≡ w₀ — polynomial integration × w₀^{−k}.
Stage 5: exact-affine weight — the zero-tail FHC-G1 branch.
Stage 6: general positive rational weight — (R_m, ε_r), return J_f + [−μ_f M_f ε_r, μ_f M_f ε_r].

Every stage returns a certificate proven to contain the true value, or a named refusal before making an unsupported assertion. The dispatcher is sound.

### Manufactured fixture

For the cylinder-plane/parabolic fixture with reference flux Φ_f*: the theorem proves Φ_f* ∈ C_f; additionally 0 ∉ C_f certifies the sign. The fixture tests both enclosure correctness and useful sign resolution.

### Monocoque acceptance theorem

Before M2, `cell_flux_exact` replaces W_f by 1, so the generated integrand is generally not the integrand of the actual rational patch — the existing code has no theorem connecting its result to the true rational flux, and the rational containment branch must remain uncertified. After M2, every admitted rational face satisfies Φ_f ∈ C_f, hence every completed cell satisfies Φ_c ∈ C_c. The old terminal state `uncertified_containment` is no longer required merely because a participating patch is rational: each cell ends in exactly one of two exhaustive categories — a valid containment certificate, or a named certified refusal.

### Theorem M2 — Rational Face Flux Completion

For every certified cover cell c, every oriented face f, and every admitted rational candidate patch whose restricted weight satisfies 0 < w_lo ≤ W_f ≤ w_hi, the M2 evaluator returns an ordinary FluxCertificate C_f with Φ_f^true ∈ C_f. The evaluator may use, without affecting this theorem: cell-local restriction + face slicing; Bernstein sign tests; coarse reciprocal interval bounds; constant-weight reduction; exact-affine FHC-G1 integration; certified reciprocal-power truncation; shared-face memoization; reciprocal-certificate memoization; selective lazy refinement. For the general rational branch the certified truncation error is **E_f = μ_f ‖A_f‖∞,cert ε_r**. Summing all oriented face certificates: **Φ_c^true ∈ C_c**. The existing MONO-5 containment theorem applies unchanged; rational candidate patches require no separate or weaker containment path; the existing admission gate consumes the resulting FluxCertificate without modification. **The device is sound.**

### Implementation corollary

The minimal implementation change: `cell_flux_exact` stops manufacturing unit weights; preserves/restricts the actual weight net; calls `certified_face_flux` (coarse hull → constant → affine → reciprocal-power) → FluxCertificate → MONO-5. No new containment algebra, no new admission-gate semantics, no symbolic rational integrand. The only new analytic composition rule:

‖A_f(W_f^{−k} − R_m)‖∞ ≤ ‖A_f‖∞ ε_r, hence |∫ A_f(W_f^{−k} − R_m)| ≤ μ_f ‖A_f‖∞ ε_r.

That closes the rational face-flux hole.

## Binding implementation notes (orchestrator adjudication)

1. **T1-ε composition.** §1 hypothesis 1 assumes exact restriction. In
   floating point the restricted hulls absorb Theorem 1.3's outward ε:
   w_lo/w_hi and a_−/a_+ are computed OUTWARD from the rounded restricted
   nets using the landed η = 4u machinery from TOPO-LOCAL-A. Sound by T1;
   required for the certificate to be valid.
2. **Refusal-name alias.** The landed `RationalPoleInsideFace` (9 sites in
   flux_rational.rs) asserts pole existence; the evidence supports only
   pole-non-exclusion. Sanctioned: alias it as
   `RationalWeightPositivityUncertified` (recorded inline, old slug kept as
   the machine-checked alias) — the refusal fires on failure to establish
   W > 0, which is sound either way.

## Validity adjudication summary

- §6 tail bound: correct (triangle + uniform bounds).
- §3 slicing identity: correct — one cell restriction + coefficient-slab
  selection replaces per-face restrictions.
- §9: the uv counterexample is a real trap; the exact coefficient-pattern
  test is mandatory for the affine channel.
- §11 sign-only corollary: the dominant practical win — most membership
  face decisions need only the restricted numerator hull + positivity.
- §12/§18/§19: orientation negation, semantic face-cache identity, and the
  weight-certificate/numerator cache separation — sound, and directly
  reusable patterns (§12 composes with the landed FACE-MEMO).
- §22: the current `cell_flux_exact` weight overwrite has no theorem
  connecting its result to the true rational flux — matches the M0 read of
  bd_bridge.rs:13035.
- Citation flag: external references (Higham, Krawczyk, Moore, Neumaier,
  Rump, Milnor, Farin) remain to be verified before external citation.
