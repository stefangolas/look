# A4S2 External Theory Problems — Solution Set (external agent, adjudicated)

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Provenance: solved by an external agent with no codebase access, against
`docs/A4S2_EXTERNAL_THEORY_PROBLEMS.md` (2026-09-26). Adjudicated by the
orchestrator 2026-09-26: **ACCEPTED** — all load-bearing proofs hand-checked
(B.1/B.2 entrywise exactness, B.3 Perron-Frobenius obstruction, B.5 Krawczyk
rows + pi/4 limit, D.1 partial fractions + Lindemann argument, D.3 tail
127.125/177147 term-by-term, E.2 directed-rounding counterexample, F.4 KKT
algebra, G.5 quadrature enclosure). Four orchestrator-spec errors corrected
by the solution (B.3 norm/block claim, B.5 infeasible box, D.3 spurious M_z,
F-floor conflation); two as-stated problems repaired (E.2 per-step rounding,
C smallest-index chart). Flags: R3 mixed-partial notation inconsistent (fix
before fixture encoding); E.1 correctness leans on cited iFastSum/xsum proofs
(declared in D4); G.3(ii) constants first-order (declared).

Per the consumption note: B + E + F complete with proofs = the three hardest
A4 stage 2 fixtures pre-made.

---

0. Summary of findings (read this first)

Several statements in the problem set are false or need an extra hypothesis as written. Each is proved wrong or repaired below; the repaired statements are what the packet fixtures should encode.

#	Where	Issue	Repair
1	B.1	"Y a box with ρ = ‖r‖∞" — inclusion needs the smallest radius, and C = (mid A)⁻¹ is never exact in floating point	Use a cube Y = y ± ρ (or a weighted norm), and replace κδ by β := ‖ |I − C·mid A| + |C|Δ ‖∞
2	B.2	δ ≤ L_xx ρ + L_xτ w holds only for a centred (mean-value) enclosure of D_xF; φ ≤ g w needs F(y, τ₀) = 0	Use centred forms; carry residual φ₀ = ‖F‖ and β₀ = ‖I − C D_xF(y,τ₀)‖
3	B.2/B.4	SegBound is circular (κ, g, L depend on the box being chosen)	Evaluate all bounds on a fixed reference box X₀ ⊇ candidate boxes with C fixed; then SegBound is a genuine a priori gate
4	B.3	R_z(π) = diag(−1,−1,1), not −I, so "‖I + C‖ < 1" is wrong; also the ∞-norm is not what Krawczyk forces	Correct obstruction via Perron–Frobenius weighted norm (Theorem B.3) — conclusion survives
5	B.5	Y = [0.9,1.1]³ contains no zero (x₃ = 0 on the arc)	Worked on the centred box y = (1,0,0)
6	C.1/C.2	"smallest certified index" is not stable under refinement (a smaller-index minor can become certified in a child)	Sticky rule: inherit the parent's chart; smallest index only at the root of a chart lineage
7	C.2	Monotonicity fails for floating-point de Casteljau enclosures (rounding can push a child hull outside the parent's)	Intersect every child enclosure with the parent's (sound)
8	C.5	Dyadic grid boxes may never pass Krawczyk even at a regular point (zero on a grid face)	Arc boxes must be centred on approximate zeros; completeness theorem stated for that strategy
9	D.1	H is not rational in general — explicit counterexample with a ln 2 flux value	Hermite decomposition: H = A/W² + (log part); log part vanishes iff an explicit polynomial B ≡ 0
10	D.2	The hoped-for form "(poly)·(W∘γ)^(−k)" is false in general	Cell-wise polynomial truncation of W⁻³ makes every boundary integrand polynomial (k = 0) with a 2-D area tail; Hermite part gives k = 2 exactly
11	D.3	Tail bound has a spurious factor M_z (dimensionally wrong)	|tail| ≤ c⁻³ S_K(ρ); S_K(1/2) = (K²+7K+14)/2^(K+1) verified exactly
12	E.1	"Add components in any order, then round once" is not a correct-rounding procedure	Final step must be a proved correct-rounding routine (e.g. Zhu–Hayes iFastSum, Neal xsum)
13	E.2	Running outward accumulation with per-step directed rounding is order-dependent (explicit counterexample)	Accumulate lo's and hi's exactly, round once (RD / RU)
14	F floor	f = rad·L·sup|integrand| is an upper (achievable) width; the information-theoretic floor uses ∫|∫ρ dv| (inf-type)	Two-sided floor theorem F.0
15	F.1	Feasibility is B > Σ f_i (strict): the floor is only reached as h → 0	Stated and proved
16	F.3	Max-width-first is not optimal when floors differ	Max-excess-first (w_i − f_i) is optimal; coincides when floors are equal
17	G.4	"as rad φ → 0 … dominated by the floor" is backwards	As h → 0 at fixed rad φ the floor dominates; as rad φ → 0 at fixed h the quadrature dominates

Consumption note: B (repaired), E (repaired) and F (repaired) are complete with proofs, which per the orchestrator's note suffices for the three hardest fixtures.

Conventions used throughout
|X| (magnitude) = max{|x| : x ∈ X}; rad X, mid X as usual; for vectors and matrices componentwise. For a matrix M, ‖M‖∞ = max_i Σ_j |m_ij|, and ‖|M|‖∞ = ‖M‖∞.
Weighted norm. For r > 0 componentwise, ‖x‖_r = max_i |x_i|/r_i and the induced ‖M‖_r = max_i (Σ_j |m_ij| r_j)/r_i = ‖D_r⁻¹ |M| D_r‖∞.
Tensor norms. For derivative tensors, L_xx := max_i Σ_{j,k} |∂²F_i/∂x_j∂x_k| (sup over the box, enclosed), L_xτ := max_i Σ_j |∂²F_i/∂x_j∂τ|. With this definition ‖D²F[a,b]‖∞ ≤ L_xx ‖a‖∞ ‖b‖∞. (The problem's "operator norm" of a 3-tensor is ambiguous; this is the one the proofs need.)
Two elementary interval facts (proved inline because they are used everywhere):
(IF1) For intervals a, b: rad(a·b) ≥ |a|·rad(b). Proof: pick a* ∈ a with |a*| = |a| (an endpoint). a*·b ⊆ a·b and rad(a*·b) = |a*| rad b. ∎
(IF2) For intervals a, b: a·b ⊆ mid a·mid b ± (|a| rad b + rad a |mid b|), hence rad(a·b) ≤ |a| rad b + rad a |b|. Proof: for x ∈ a, y ∈ b, xy − x̌y̌ = x(y − y̌) + (x − x̌)y̌. ∎
rad is additive under interval addition; outward rounding only enlarges.
Problem B. A priori segment-width bound
B.1 Sufficient condition (repaired)

Setting. Y = y + [−ρ, ρ]³ (a cube; see Remark B.1b for boxes), x₀ = y, T ∋ τ₀, A ⊇ {D_xF(x,τ) : (x,τ) ∈ Y×T} an interval matrix, C a real nonsingular matrix, κ = ‖C‖∞,

β := ‖ |I − C·mid A| + |C|·rad A ‖∞, φ := ‖F‖∞.

When C = (mid A)⁻¹ exactly, β = ‖|C|Δ‖∞ ≤ κδ, which recovers the problem's statement.

Theorem B.1. If β < 1 and κφ/(1 − β) < ρ, then K(Y,T) ⊆ int Y.

Proof. Write Z = Y − y = [−ρ,ρ]³. Since C is a point matrix, the interval product C·A equals C·mid A + |C|·[−Δ,Δ] entrywise (exact in real interval arithmetic: a point times an interval is exact, and sums of intervals add radii), so every entry of I − CA has magnitude at most the corresponding entry of |I − C mid A| + |C|Δ. Therefore for each row i,

|(K − y)_i| ≤ |(CF)_i| + Σ_j |(I − CA)_ij| ρ ≤ κφ + βρ.

The first term uses |C f| ≤ |C||f| and ‖|C||f|‖∞ ≤ κ‖f‖∞. Now κφ + βρ < ρ ⇔ κφ < (1 − β)ρ ⇔ κφ/(1−β) < ρ (using β < 1). Hence every component of K lies strictly inside y ± ρ. Outward rounding in the computed K is covered because the bound is applied to the computed enclosures [F] and A themselves. ∎

Remark B.1a (the "classic error"). The contraction condition β < 1 is dimensionless: it does not contain diam Y. The size of Y enters in two places only: through the residual term (the right-hand side ρ), and implicitly through δ = rad A, which grows with Y (B.2). A version that writes "κδ·diam Y < 1" is wrong: it would certify arbitrarily large boxes for any δ once Y is small, and misses that δ itself scales with ρ.

Remark B.1b (non-cubic Y). For a general box Y = y ± r, the same proof with the weighted norm ‖·‖_r gives: β_r := ‖ |I − C mid A| + |C|Δ ‖_r < 1 and ‖C[F]‖_r < 1 − β_r ⇒ K ⊆ int Y. With ρ = ‖r‖∞ = max r_i (as in the problem) the stated condition is not sufficient (the thinnest direction decides).

B.2 Derivative bounds and SegBound (repaired)

Centred enclosures. Let τ₀ = mid T, w = rad T. Define

A := D_xF(y,τ₀) + D²_xF·Z + D_xτF·(T − τ₀), F := F(y,τ₀) + F_τ·(T − τ₀).

Both are valid enclosures by the mean-value theorem applied entrywise (F is polynomial, hence C^∞).

Lemma B.2. With these enclosures, (a) rad A ≤ (componentwise) the matrix whose row sums are at most L_xx ρ + L_xτ w; hence δ := ‖rad A‖∞ ≤ L_xx ρ + L_xτ w; (b) φ ≤ φ₀ + g w, with φ₀ = ‖F(y,τ₀)‖∞ (φ₀ = 0 iff y is an exact zero at τ₀).

Proof. (a) The (i,j) entry of the second-order part is Σ_k [∂²F_i/∂x_j∂x_k]·[−ρ,ρ] + [∂²F_i/∂x_j∂τ]·[−w,w], whose radius is at most Σ_k |∂²F_i/∂x_j∂x_k| ρ + |∂²F_i/∂x_j∂τ| w. Summing over j gives row sums ≤ L_xx ρ + L_xτ w. (b) |F(y,τ₀) + F_τ(T − τ₀)| ≤ φ₀ + g w componentwise in ∞-norm. ∎

For a natural (non-centred) interval extension of D_xF the inequality (a) is false in general (the extension has an overestimation term independent of how the box is centred); the fixture must use centred forms.

Theorem B.2 (SegBound). Fix C and let κ = ‖C‖∞, β₀ = ‖I − C D_xF(y,τ₀)‖∞. Suppose

β₀ + κ(L_xx ρ + L_xτ w) < 1/2 and ρ ≥ 2κ(φ₀ + g w), ρ > 0.

Then K(Y,T) ⊆ int Y. In particular, with φ₀ = β₀ = 0 and ρ = 2κ g w (g > 0), the condition reduces to

w < 1 / ( 2κ (2κ g L_xx + L_xτ) ). (SegBound)

Proof. With the centred A, I − CA = (I − C D_xF(y,τ₀)) − C·(second-order part), so β ≤ β₀ + κ(L_xx ρ + L_xτ w) < 1/2 by Lemma B.2(a). Then κφ/(1−β) < 2κφ ≤ 2κ(φ₀ + g w) ≤ ρ if φ > 0 (strict because 1/(1−β) < 2); if φ = 0 the left side is 0 < ρ. Apply Theorem B.1. For the reduced form: β₀ = 0, ρ = 2κgw gives β ≤ κ(2κ g L_xx + L_xτ) w < 1/2 ⇔ SegBound. ∎

Algebra check: 2κ·w·(2κgL_xx + L_xτ) < 1 ⇔ κ·(L_xx·2κgw + L_xτ·w) < 1/2 ✓. The problem's "≤" versions give only κφ/(1−κδ) ≤ ρ; strictness needs the strict "< 1/2" (or ρ slightly larger than 2κgw).

Hypotheses used, step by step: (i) C fixed and nonsingular (κ finite); (ii) centred enclosures (Lemma B.2); (iii) all derivative bounds valid on a box containing Y × T — this is what makes the gate a priori (next paragraph); (iv) y a floating-point approximate zero at τ₀ (φ₀ small but carried explicitly).

Removing the circularity. κ, g, L_xx, L_xτ as defined in the problem depend on the box (Y, T) that SegBound is supposed to select. Fix instead a reference box X₀ = Y₀ × T₀ with Y₀ ⊇ y ± ρ_max and T₀ ⊇ candidate segments, fix C (e.g. C ≈ D_xF(y,τ₀)⁻¹ computed once), and compute g, L_xx, L_xτ over X₀. By inclusion-monotonicity they are valid for every sub-box, so the SegBound test is a true a priori predictor for all w ≤ rad T₀ with 2κ(φ₀ + g w) ≤ ρ_max.

B.3 Necessity of narrowing (corrected proof)

Lemma B.3a (Krawczyk forces a weighted contraction). If K(Y,T) ⊆ int Y with r = rad Y > 0, then |I − CA| r < r componentwise; consequently ‖I − CM‖_r < 1 for every point matrix M ∈ A, and the spectral radius ϱ(|I − CA|) < 1.

Proof. rad K ≥ rad((I − CA)(Y − x₀)) (rad is additive and the other summand has rad ≥ 0). Row i of that product is a sum of products (I−CA)_ij·(Y_j − x₀_j); by (IF1) each has rad ≥ |(I−CA)_ij| r_j. So rad K ≥ |I − CA| r. K ⊆ int Y gives rad K < r. For M ∈ A, |I − CM| ≤ |I − CA| entrywise, so ‖I − CM‖_r = max_i (|I−CM| r)_i/r_i < 1. Perron–Frobenius (Collatz–Wielandt bound: |B| r < r with r > 0 ⇒ ϱ(|B|) < 1) gives the last claim. ∎

Theorem B.3. Let F(x,τ) = R_z(τ)x − c. For any T containing τ₁, τ₂ with τ₂ − τ₁ ≡ π (mod 2π) — in particular any T ⊇ [0, π] — no nonsingular C and no box Y admit K(Y,T) ⊆ int Y.

Proof. D_xF = R_z(τ), det = 1, so F is regular everywhere. Suppose the inclusion held. A contains M₁ = R_z(τ₁) and M₂ = R_z(τ₂) = M₁ D with D = diag(−1,−1,1). By Lemma B.3a, ‖I − CM₁‖_r < 1 and ‖I − CM₁D‖_r < 1. Put E = CM₁. Since D² = I, I − ED = (D − E)D, and right-multiplying by the signed identity D does not change absolute values, so ‖D − E‖_r < 1. Then

‖I − D‖_r ≤ ‖I − E‖_r + ‖E − D‖_r < 2.

But I − D = diag(2,2,0), and ‖diag(d)‖_r = max|d_i| = 2 for any weights. Contradiction. ∎

Remarks. (i) The problem's version ("‖I−C‖ < 1 and ‖I+C‖ < 1") is only correct for the xy-block, and argues in the ∞-norm, which the Krawczyk inclusion does not force when Y is not a cube; the proof above covers arbitrary boxes. (ii) The obstruction is about a single C per box; it is the reason continuation methods with interval step control split T (Kearfott & Xing, SIAM J. Numer. Anal. 31 (1994) 892–914; Martin, Goldsztejn, Granvilliers & Jermann, "Certified parallelotope continuation for one-manifolds", SIAM J. Numer. Anal. 51 (2013) 3373–3401). (iii) For this example with C = I the exact limit is sharper: rows 1–2 of |I − CA| r < r force sin w + (1 − cos w) < 1 when r₁ = r₂, i.e. w < π/4; confirmed numerically below.

B.4 Gate algorithm
GATE(X0 = Y0×T0, y, τ0, C, target segment [τa, τb] ⊆ T0):
  # all quantities are outward enclosures, computed ONCE on X0
  κ  ← ‖C‖∞ (rounded up);  β0 ← ‖I − C·D_xF(y,τ0)‖∞ (up);  φ0 ← ‖[F](y,τ0)‖∞ (up)
  g  ← ‖[F_τ](y,T0)‖∞;  Lxx ← tensor norm of [D²_xF](X0);  Lxτ ← of [D_xτF](X0)
  ρmax ← min_i rad(Y0)_i
  w ← (τb − τa)/2
  loop:
    ρ ← 2κ(φ0 + g·w)                                  (rounded up)
    if ρ ≤ ρmax and β0 + κ(Lxx·ρ + Lxτ·w) < 1/2:      # certified comparison of certified bounds
        return ACCEPT(w, ρ)                            # Krawczyk check still runs
    if w < w_min: return REFUSE("segment below w_min") # typed refusal
    w ← w/2                                            # split T (both halves queued)

Theorem B.4. (i) ACCEPT(w, ρ) implies: for the cube Y = y ± ρ and any T = τ₀' ± w ⊆ T₀ centred at a point where the approximate zero y has residual ≤ φ₀, the exact-arithmetic centred Krawczyk operator satisfies K ⊆ int Y. (ii) If β₀ < 1/2 and ρmax > 2κφ₀, the loop returns ACCEPT after at most max(0, ⌈log₂(w_init/w*)⌉) halvings, where w* = min{ (1/2 − β₀ − 2κ²φ₀L_xx) / (κ(2κgL_xx + L_xτ)), (ρmax/(2κ) − φ₀)/g }. If β₀ ≥ 1/2 or ρmax ≤ 2κφ₀ it returns REFUSE after at most ⌈log₂(w_init/w_min)⌉ halvings.

Proof. (i) is Theorem B.2 applied to the sub-box (bounds on X₀ are valid on sub-boxes by inclusion monotonicity). Floating-point evaluation of K adds O(u) inflation; the implementation must leave a margin (e.g. test < 1/2 − η), otherwise acceptance implies only real-arithmetic certifiability — which is exactly what the problem asks. (ii) Both accept conditions are affine in w with nonnegative slope, so they hold for all w ≤ w*. Halving from w_init reaches w ≤ w* after ⌈log₂(w_init/w*)⌉ steps. If w* ≤ 0 no w passes and the w_min guard fires. ∎

Note: the problem's version (inputs κ, g, L only) omits β₀ and φ₀; these are necessary because C and y are computed in floating point.

B.5 Worked example

The stated box is infeasible. On the zero set, R_z(τ)x = c gives x = (cos τ, −sin τ, 0). Over Y = [0.9,1.1]³, F₃ = x₃ ∈ [0.9, 1.1] ∌ 0, so Y contains no zero and no Krawczyk certificate can exist (if it did, a zero would exist). The same holds for x₂ ∈ [0.9,1.1] vs −sin τ ∈ [−0.0999, 0.0999].

Corrected example. y = (1,0,0), τ₀ = 0, C = I (exact inverse of D_xF(y,0) = I), reference T₀ = [−0.1, 0.1].

quantity	value (outward)	reason
κ	1	‖I‖∞
β₀, φ₀	0, 0	C exact; F(y,0) = 0 exactly
L_xx	0	F is linear in x
L_xτ	≤ 1.0998335	row sums of R_z'(τ): sup|sin| + sup|cos| = 0.09983341… + 1, rounded up
g	1	F_τ(y,τ) = (−sin τ, cos τ, 0)
SegBound	w* ≥ 1/(2·1.0998335) = 0.4546143 (rounded down 0.45461)	Theorem B.2

Since w* > rad T₀ = 0.1, the gate accepts w = 0.1 with ρ = 2κgw = 0.2. Interval Krawczyk check (C = I):

K₁ = [0.97903414, 1.02596169] ⊂ (0.8, 1.2) K₂ = [−0.12079927, 0.12079927] ⊂ (−0.2, 0.2) K₃ = [0, 0] ⊂ (−0.2, 0.2) → certified.

Widest predicted segment. Recomputing the bounds on T₀ = [−w, w] (L_xτ = 1 + sin w), SegBound becomes the fixed-point condition w(1 + sin w) < 1/2, whose root is w* = 0.36777214…. With w = 0.3677 (rounded down), ρ = 0.7354:

K₁ = [0.68648903, 1.38035438] ⊂ (0.2646, 1.7354), K₂ = [−0.67298110, 0.67298110] ⊂ (−0.7354, 0.7354) → certified.

So the widest segment predicted by SegBound is T = [−0.3677, 0.3677]. The true single-C Krawczyk limit for this problem is w < π/4 ≈ 0.785 (numerically: w = 0.78 certifies for some ρ, w = 0.79 does not), so SegBound is conservative by a factor ≈ 2.1 here — expected from the two factors of 2 in its derivation.

Problem C. Canonical chart selection

Throughout, enclosures are parent-intersected: for a child box B' ⊂ B, f := [f]_raw(B') ∩ f. This is sound (true range on B' ⊆ true range on B ⊆ f) and makes enclosures inclusion-monotone along any refinement chain regardless of rounding. Without it, C.2 is false in floating point: de Casteljau with outward rounding produces child coefficient enclosures that can exceed the parent's convex hull by O(u).

Margin. For an enclosure [lo, hi] of M_k on B, μ_k(B) := lo if lo > 0; −hi if hi < 0; 0 otherwise. M_k is certified on B iff μ_k(B) > 0; its sign is sgn(lo) (= sgn(hi)).

C.1 The rule

Boxes live in a canonical refinement tree (dyadic bisection of a root box, split coordinate chosen by a deterministic rule on certified data, e.g. the coordinate of largest width, ties → smallest index). Each node has a unique ancestor chain.

Sticky-minimal rule. chart(B) :=

chart(parent(B)) if B has a parent whose chart is k ≠ ⊥ (inherit);
otherwise min{k ∈ {1,2,3,4} : μ_k(B) > 0};
⊥ (exceptional) if the set in 2 is empty.

Theorem C.1. chart is a total function on tree nodes, depends only on certified enclosures and the (deterministic) tree position, and involves no comparison of uncertified floating-point quantities.

Proof. Totality: cases 1–3 are exhaustive and each defines a value in {1,2,3,4,⊥}. Case 1 is well-defined: by C.2 the inherited k is still certified on B. Data dependence: the only predicates are "μ_k(B) > 0", i.e. lo > 0 or hi < 0 on an outward enclosure — a certified strict sign — and the minimum over a finite index set (canonical tie-break). Determinism: enclosures are deterministic functions of the box (fixed evaluation order), and the tree is canonical. ∎

Why not the problem's "smallest certified index" alone: a box B with M₁ uncertified and M₂ certified gets chart 2; a child can have M₁ certified (its enclosure shrank) and would get chart 1 — chart thrash inside a certified region. The sticky rule removes this.

Why not "largest margin": margins change under refinement, so the argmax can oscillate between siblings; it is deterministic but not stable.

C.2 Stability under refinement

Lemma C.2. If μ_k(B) ≥ μ > 0 and B' ⊆ B is a descendant, then μ_k(B') ≥ μ with the same sign.

Proof. Parent-intersection gives [lo', hi'] ⊆ [lo, hi]. If lo ≥ μ then lo' ≥ lo ≥ μ; symmetric for hi ≤ −μ. ∎

Corollary C.2. Under the sticky rule, chart is constant along every refinement chain below any node whose chart is k ≠ ⊥. Charts can only be assigned (⊥ → k) at nodes all of whose ancestors are exceptional, i.e. at the frontier of the certified region. ∎

C.3 Compatibility on overlaps

Lemma C.3a (kernel formula). For a 3×4 matrix J of rank 3, the vector n = ((−1)^(k+1) M_k)_{k=1..4} spans ker J, where M_k is the minor with column k deleted.

Proof. For row a_i of J, Σ_k a_ik (−1)^(k+1) M_k is the Laplace expansion along the first row of the 4×4 matrix [a_i; J], which has a repeated row, so it is 0. Rank 3 ⇒ some M_k ≠ 0, so n ≠ 0 and dim ker J = 1. ∎

Hence along the solution curve the tangent is parallel to n: the chart coordinate x_k is strictly monotone wherever M_k ≠ 0, which is exactly why the certified minor M_k licenses τ = x_k.

Lemma C.3b (zeros are interior). On a certified arc box, F⁻¹(0) ∩ (Y×T) ⊆ int(Y) × T.

Proof. Standard Krawczyk property: if F(x,τ) = 0 with x ∈ Y, then by the mean-value theorem F(x,τ) − F(x₀,τ) = J(x − x₀) with J ∈ A (row-wise mean values), so x = x₀ − CF(x₀,τ) + (I − CJ)(x − x₀) ∈ K(Y,T) ⊆ int Y. ∎

Theorem C.3. Let X₁, X₂ be certified arc boxes (any charts) with Z ∩ X₁ ∩ X₂ ≠ ∅, where A_i := Z ∩ X_i. Then A₁ ∪ A₂ is a single embedded C¹ arc or a C¹ closed curve, both graph representations parametrize the same points on the overlap, and the transition map between the two chart parameters is a C¹ diffeomorphism with nonzero derivative.

Proof. Each A_i is the graph of a continuous φ_i on a compact interval (given theorem), hence a compact connected arc. On X_i every Jacobian in A_i's interval enclosure is nonsingular in the chart columns (Lemma B.3a: ‖I − CM‖r < 1 ⇒ CM invertible), so rank DF = 3 at every point of A₁ ∪ A₂. By the implicit function theorem there is an open U ⊇ A₁ ∪ A₂ with Z ∩ U an embedded C¹ 1-manifold. A₁ ∪ A₂ is compact and connected (two connected sets with a common point) inside Z ∩ U. A compact connected subset of a 1-manifold is a point, an arc, or a whole circle component (classification of 1-manifolds; e.g. Milnor, Topology from the Differentiable Viewpoint, Appendix). It contains the arc A₁, so it is an arc or a circle, and it is C¹-embedded as a subset of the C¹ submanifold Z ∩ U. On the overlap both parametrizations describe the same point set Z ∩ X₁ ∩ X₂ (by the given theorem, Z ∩ X_i equals the graph). The transition τ₂ = x{k₂}(φ₁(τ₁)) has derivative equal to the k₂-component of the tangent (normalized so the k₁-component is 1), which by Lemma C.3a is ±M_{k₂}/M_{k₁} ≠ 0 since both minors are certified nonzero on the respective boxes. ∎

Same-chart corollary (connected overlap). If k₁ = k₂ = k and A₁ ∩ A₂ ≠ ∅, then φ₁ = φ₂ on all of T₁ ∩ T₂ and Z ∩ X₁ ∩ X₂ is the graph over the whole T₁ ∩ T₂. Proof: S = {τ ∈ T₁∩T₂ : φ₁(τ) = φ₂(τ)} is closed and nonempty. If τ ∈ S then φ₁(τ) ∈ int Y₁ ∩ int Y₂ (Lemma C.3b), so for τ' near τ, φ₁(τ') ∈ Y₂ is a zero at τ', hence equals φ₂(τ') by uniqueness in Y₂. So S is open in the interval T₁ ∩ T₂, hence all of it. ∎

The stitching bookkeeping therefore needs only: (a) certified non-emptiness of the overlap of the two arcs (e.g. a common certified point from a thin Krawczyk box inside X₁ ∩ X₂), and (b) matching orientation, read off from the certified signs of M_{k₁}, M_{k₂}.

C.4 Ties

Theorem C.4. If M_{k₁} and M_{k₂} (k₁ ≠ k₂) are both certified on a box X and X admits certified arc boxes in both charts, then both graph representations equal Z ∩ X as sets in R⁴.

Proof. The given theorem says F⁻¹(0) ∩ (Y_k × T_k) = graph φ_k, and Y_k × T_k = X (same box, coordinates merely permuted). So both graphs equal Z ∩ X. ∎

Consequence: the choice of chart affects the conditioning of C, the enclosure widths and the cost of later steps, never the certified point set. A canonical tie-break is needed only because downstream numbers (enclosures, bits) differ between charts and the determinism convention requires bitwise reproducibility.

C.5 Exceptional frontier and completeness

Hypotheses: (H1) convergent enclosures: for each polynomial f among F, M_k there is L_f with rad f ≤ L_f · diam B (true for centred forms and for Bernstein enclosures after subdivision, which converge quadratically — Garloff, and Farouki, "The Bernstein polynomial basis: a centennial retrospective", CAGD 29 (2012)); (H2) the root domain D is compact.

Trivial covering. At every stage the leaves of the refinement tree cover D. A leaf is (a) certified arc box, (b) certified empty (0 ∉ F), (c) refused (no certified minor), or (d) charted but not yet arc-certified. Solutions lie only in (a), (c), (d). This is the problem's covering statement (with (d) added — omitting pending boxes makes it false).

Theorem C.5. Run exhaustive refinement (split every (c) leaf). Then: (i) every infinite nested chain B₁ ⊃ B₂ ⊃ … of refused boxes with diam → 0 converges to a point z ∈ Z with M_k(z) = 0 for all k, i.e. a point where rank DF(z) < 3 (a tangential contact); (ii) consequently, if rank DF = 3 on all of Z ∩ D (the transversal regime), exhaustive refinement terminates: every leaf is certified empty or charted after finitely many levels.

Proof. (i) ∩B_j = {z} by compactness and diam → 0. If F(z) ≠ 0, then by (H1) 0 ∉ F for large j, so B_j would be certified empty, not refused — contradiction; so z ∈ Z. If M_k(z) ≠ 0 for some k, then |M_k| ≥ |M_k(z)| − L′ diam B_j on B_j and rad M_k → 0, so M_k is certified for large j — contradiction. (ii) The refinement tree is finitely branching; if it were infinite, König's lemma gives an infinite branch of refused boxes, contradicting (i). ∎

Theorem C.5′ (arc coverage of charted boxes). In the transversal regime, for a charted box B with chart k, the arc Z ∩ B (a union of graphs over x_k) is covered by finitely many centred certified arc boxes produced by GATE + Krawczyk continuation.

Proof sketch, complete for the gate part. At each point of the arc, choose y a Newton approximation (fixed iteration count; see A.3) and a reference box around it; D_xF is invertible along the arc with ‖D_xF⁻¹‖ ≤ κ̄ uniformly by compactness, so Theorem B.4(ii) gives a positive segment width w* bounded below uniformly on the arc (all bounds are continuous on a compact set). Finitely many segments of width ≥ w*/2 cover the chart interval. ∎

Warning (why centring is needed). A dyadic grid box containing a zero on one of its faces never satisfies K ⊆ int Y (Lemma C.3b says zeros of certified boxes are interior). So "keep bisecting until Krawczyk succeeds" on a fixed grid is not complete even at regular points; arc boxes must be centred on approximate zeros, and grid boxes are used only for exclusion/charting.

Pseudocode: per-box chart decision (≤ 20 lines)
CHART(B):
  if B.parent ≠ None and B.parent.chart ≠ ⊥:
      return B.parent.chart                         # sticky (Lemma C.2 guarantees still certified)
  E ← [F](B) ∩ [F](B.parent)                        # parent-intersected
  if 0 ∉ E: return EMPTY                            # certified emptiness
  for k in 1..4:                                    # canonical order
      [lo,hi] ← [M_k](B) ∩ [M_k](B.parent)
      if lo > 0 or hi < 0: return k                 # certified strict sign
  if depth(B) ≥ D_max: return REFUSE("no certified minor at depth D_max")
  return ⊥                                          # exceptional; caller subdivides
Problem D. Rational weights: how far does exactness go?

Notation: D(u,v) := (1/3) det(Q, Q_u, Q_v), so g = D/W³ (the background fact is verified: P − a = Q/W, P_u = (Q_uW − QW_u)/W², and column operations give det(P−a, P_u, P_v) = W⁻⁵ det(Q, WQ_u, WQ_v) = det(Q,Q_u,Q_v)/W³).

D.1 Structure of the Green primitive

Work over the field K = R(v) and treat g as a rational function of u.

Theorem D.1. Suppose W is squarefree as a polynomial in u over R(v) (generic; otherwise replace W by its squarefree factors). Then there are unique polynomials A, B ∈ R[u,v] ⊗ R(v) with deg_u B < deg_u W such that

D/W³ = ∂_u( A/W² ) + B/W + P₀, P₀ ∈ R(v)[u], (Hermite)

and the Green primitive is

H(u,v) = A/W² + ∫₀^u P₀ dξ + L(u,v) − (value at u = 0), L(u,v) = Σ_{α: W(α,v)=0} c_α(v) log(u − α), c_α = B(α,v)/W_u(α,v). (Rothstein–Trager)

H is rational in (u,v) iff B ≡ 0, in which case H = A/W² + polynomial (denominator W², i.e. exactly "one power less" than g).

Proof. Hermite reduction for rational functions with squarefree denominator factor (Hermite 1872; Bronstein, Symbolic Integration I, 2nd ed., §2.2) gives the decomposition, with A, B computed by the extended Euclidean algorithm in R(v)[u] (W squarefree ⇒ gcd(W, W_u) = 1). The remaining integral ∫B/W du with deg B < deg W and W squarefree equals Σ c_α log(u − α) (partial fractions over the algebraic closure; the Rothstein–Trager theorem, Bronstein §2.5). The functions log(u − α_j) with distinct α_j are linearly independent over the rational functions, so the log part is rational iff every c_α = 0 iff B vanishes at every root of W iff W | B, which with deg B < deg W means B ≡ 0. Any other choice of H differs by a function of v only, so rationality does not depend on the normalization. ∎

Counterexample (H is not rational). P(u,v) = (u, v, u²)/(1+u), a = 0. W = 1+u has Bernstein weights (1, 2) > 0. Q = (u, v, u²), Q_u = (1, 0, 2u), Q_v = (0,1,0); Q_u × Q_v = (−2u, 0, 1); det(Q,Q_u,Q_v) = −2u² + u² = −u². So

g = −u²/(3(1+u)³) = (1/3)[ −1/(1+u) + 2/(1+u)² − 1/(1+u)³ ], H = (1/3)[ −ln(1+u) − 2/(1+u) + 1/(2(1+u)²) ] + const.

Here B = −1/3 ≢ 0. The flux over R = [0,1]² is (5/8 − ln 2)/3 = −0.022715726853…, which is irrational (ln 2 is transcendental, Lindemann), so no rational H with rational coefficients evaluated at the rational corners can produce it — independent confirmation.

What is lost relative to unit weights. (1) Closed form: the log part is transcendental and involves the (complex) roots α(v) of W(·,v), which are algebraic functions of v. (2) Degree control: A has degree ≲ deg D + deg W in u; the "cumulated Bernstein coefficient" recursion has no analogue. (3) Exactness: the only exact pieces are the rational part A/W² and the polynomial part.

Remark (general 1-forms). Allowing α = H₁ du + H₂ dv with rational coefficients can succeed where H dv fails: for g = 1/(1+u), α = −v du/(1+u) works. The obstruction is the class of g du∧dv in the algebraic de Rham cohomology H²(C² \ {W = 0}) (Grothendieck's comparison theorem). For W = 1+u the complement is C* × C with H² = 0, so a rational primitive always exists; for W = (1+u)(1+v) the class of du∧dv/W is nonzero. Whether actual flux densities from positive-weight patches hit nonzero classes is left as Conjecture D.1 (below).

D.2 The exact / enclosed split (centerpiece, repaired)

The form claimed in the problem (every boundary integrand = polynomial × (W∘γ)^(−k)) is false in general, because of the log part. Two correct theorems replace it.

Theorem D.2a (exact rational part, k = 2). With the Hermite decomposition, for any region R with piecewise-C¹ boundary,

∫∫R g = ∮{∂R} (A/W²) dv + ∮_{∂R} Π₀ dv + ∫∫_R (B/W) du dv,

where Π₀ = ∫₀^u P₀ dξ is polynomial. The first two terms are boundary integrals with integrands (polynomial)·(W∘γ)^(−2)·v′ and (polynomial)·v′; the last term is a genuine 2-D integral with simple-pole integrand, zero iff B ≡ 0.

Proof. Green's theorem for α = (A/W² + Π₀) dv, which is C^∞ on D_p since W > 0, gives dα = (∂_u(A/W²) + P₀) du∧dv = (g − B/W) du∧dv. ∎

Theorem D.2b (cell-wise polynomial reduction; all boundary integrands polynomial). Partition D_p into axis-aligned cells Γ_c. On each cell let [W_lo, W_hi] be a certified enclosure of W with W_lo > 0, c := (W_lo + W_hi)/2, z := W − c, ρ_c := (W_hi − W_lo)/(W_hi + W_lo) < 1. Define the polynomial

g_K := D · c⁻³ Σ_{k=0}^{K} (−1)^k C(k+2,2) (z/c)^k

and its cell primitive H_{K,c}(u,v) = ∫_{u_c}^{u} g_K(ξ,v) dξ (u_c = left edge of the cell; exact Bernstein antiderivative). Then

∫∫R g = Σ_c [ Σ{vertical edges e of ∂(R∩Γ_c)} ∫e H{K,c} dv + Σ_{arc pieces γ ⊂ ∂(R∩Γ_c)} ∫ H_{K,c}(γ) v′ dτ ] + E,

|E| ≤ Σ_c area(R ∩ Γ_c) · sup_{Γ_c}|D| · c⁻³ · S_K(ρ_c),

with S_K from D.3. Every boundary integrand is a polynomial (k = 0); horizontal cell edges contribute nothing (dv = 0).

Proof. On Γ_c, W = c(1 + z/c) with |z/c| ≤ ρ_c < 1, so W⁻³ = c⁻³ Σ_k (−1)^k C(k+2,2)(z/c)^k converges absolutely and |g − g_K| ≤ |D| c⁻³ S_K(ρ_c) pointwise (D.3). Apply Green to α = H_{K,c} dv on each R ∩ Γ_c (piecewise-C¹ boundary; H_{K,c} is a polynomial) and sum; the error is the integral of g − g_K. ∎

The choice c = midpoint is what makes ρ_c < 1 automatic: the only admission condition is W_lo > 0 on each cell. This beats the problem's "W ≥ w₀ on a tube around the arc": a tube is not enough, because the Green primitive integrates from the cell's left edge, so W must be certified on the whole cell strip covering R.

Which k appear. k = 2 (Theorem D.2a, exact rational part), k = 0 (Theorem D.2b, after truncation). An integrand with k = 3 never needs to be integrated along a boundary.

D.3 Reciprocal expansion and tail

Theorem D.3. If W = c + z with c > 0 and |z| ≤ ρc, ρ < 1, then

| W⁻³ − c⁻³ Σ_{k=0}^{K} (−1)^k C(k+2,2)(z/c)^k | ≤ c⁻³ S_K(ρ),

S_K(ρ) = Σ_{k>K} C(k+2,2) ρ^k = ρ^n [ C(n+2,2)/(1−ρ) + (n+2)ρ/(1−ρ)² + ρ²/(1−ρ)³ ], n = K+1.

In particular S_K(1/2) = (K² + 7K + 14)/2^(K+1).

(Correction: the problem's bound "M_z · c⁻³ · T_K(ρ)" has an extra factor of |z|, which makes it dimensionally inconsistent; the verified closed form T_K(1/2) = (K²+7K+14)/2^(K+1) is exactly S_K(1/2) without that factor. The coefficients C(k+2,2) are exact integers; z/c enters only through ρ.)

Proof. (1+x)⁻³ = Σ_k (−1)^k C(k+2,2) x^k for |x| < 1 (binomial series). With x = z/c, the tail is bounded termwise by Σ_{k>K} C(k+2,2)ρ^k. For the closed form, write C(n+2+j, 2) = C(n+2,2) + (n+2)j + C(j,2) (Vandermonde) and use Σ_j ρ^j = 1/(1−ρ), Σ_j jρ^j = ρ/(1−ρ)², Σ_j C(j,2)ρ^j = ρ²/(1−ρ)³. At ρ = 1/2, n = K+1: 2^(−K−1)[(K+3)(K+2) + 2(K+3) + 2] = (K²+7K+14)/2^(K+1). ∎ Checked exactly in rational arithmetic for K = 0…7 and against brute force for ρ ∈ {1/3, 1/5, 1/7}.

Order bound. Each bracketed term is ≤ (K+3)²/(1−ρ)³, so S_K(ρ) ≤ 3(K+3)²ρ^(K+1)/(1−ρ)³. Let λ = ln(1/ρ), Λ = ln(3/(ε(1−ρ)³)). Sufficient: λ(K+1) ≥ Λ + 2 ln(K+3). Using ln m ≤ (λ/4)m + ln(4/λ) − 1 (tangent line of ln at m = 4/λ), it suffices that K ≥ K_ε := ⌈(2/λ)(Λ + 2 ln(4/λ))⌉ + 1. Hence K_ε = O(log(1/ε)) for fixed ρ (which is ⊆ the requested O(log(1/ε) + log log(1/ε))). The sharp asymptotic is K_ε = (ln(1/ε) + 2 ln ln(1/ε) + O(1))/λ.

D.4 Decision rule

Inputs (certified data only): the exact rational control points (floats are exact rationals), and per-cell enclosures [W_lo, W_hi].

Exact. If W is independent of u (then g = D/W(v)³ and H = (∫D du)/W(v)³ is rational), or if the Hermite remainder B ≡ 0 — checked by exact rational polynomial arithmetic, a decision on exact data, not a floating comparison — the contribution is computed by Theorem D.2a with no truncation (outward rounding only).
Enclosed with explicit tail. Otherwise, if every cell meeting R has W_lo > 0 certified, use Theorem D.2b with K chosen so the tail fits the budget share (F); the result is certified with error term E.
Refused. If W_lo > 0 cannot be certified on some cell at the maximum refinement depth, refuse that cell's contribution (typed refusal: "weight positivity not certified on cell c"). By the admission hypothesis W > 0 on D_p and (H1), this cannot happen for sufficiently fine cells, so the refusal indicates a precision/depth limit, not geometry.

Proof of correctness. Case 1 is Theorem D.2a with the 2-D term absent. Case 2 is Theorem D.2b. Case 3 asserts nothing. Every branch predicate is exact equality of exact polynomials or a certified strict sign. ∎

Worked example (D.3 numbers)

P = (u, v, u²)/(1+u), R = [0,1]², true flux (5/8 − ln 2)/3 = −0.0227157268533.

cells	ρ per cell	K	polynomial part	tail bound	certified enclosure
1 ([0,1])	1/3	10	−0.0227169517352	7.0876e−5	[−0.0227878282139, −0.0226460752566]
2 ([0,½],[½,1])	1/5, 1/7	10	−0.0227157279552	4.5879e−8	[−0.0227157738342, −0.0227156820763]

Hand-checkable tail for the 1-cell case: c = 3/2, ρ = 1/3, n = 11: S₁₀(1/3) = 3⁻¹¹[78·(3/2) + 13·(3/4) + 3/8] = 127.125/177147 = 7.17625e−4; bound = area 1 × sup|D| (1/3) × c⁻³ (8/27) × 7.17625e−4 = 7.0876e−5 (rounded up). Both enclosures contain the true value.

Problem E. Order-independent aggregation

Standing assumptions: IEEE-754 binary64, round-to-nearest-even (RN) unless directed; no overflow; no FMA contraction or extended-precision registers in the error-free transformations (compile flags must enforce this).

E.1 Exact summation with a single final rounding

Theorem E.1. Let x₁,…,x_n be floats and S = Σ x_i (real). Let ALG be any procedure that (1) maintains a data structure whose exact real value equals the sum of the inputs consumed so far, and (2) finishes with a routine proved to return RN(value). Then the output is RN(S) for every input order and every partition of the work across threads; hence it is bitwise order-independent.

Proof. Step (1) invariant: TwoSum(a,b) returns (s,e) with s + e = a + b exactly in RN without overflow (Knuth, TAOCP vol. 2, §4.2.2, Thm B; Møller 1965), and it remains exact under gradual underflow (sums of floats are exact when the result is subnormal). Shewchuk's Grow-Expansion applies TwoSum repeatedly, so the expansion's components sum exactly to the inputs consumed (Shewchuk, "Adaptive precision floating-point arithmetic and fast robust geometric predicates", DCG 18 (1997), Thm 10). Merging two expansions from different threads (Expansion-Sum) is likewise exact. So the final structure's exact value is S, regardless of order — even though the components themselves may differ between orders. Step (2): RN is a function of the real number S alone (ties-to-even makes it single-valued), so the output is the same bit pattern. ∎

The required final-rounding step (correction). "Add the expansion components in any order, then round once" is not a correct-rounding procedure: floating-point addition of the components rounds at each step, and Shewchuk's own approximation (sum of the compressed components) is only faithful — within one ulp — not correctly rounded, and near halfway cases it can differ between two expansions with the same exact value. Acceptable final steps with published correctness proofs:

iFastSum (Zhu & Hayes, "Correct rounding and a hybrid approach to exact floating-point summation", SIAM J. Sci. Comput. 31 (2009) 2981–3001), or OnlineExactSum (Algorithm 908, ACM TOMS 37 (2010));
NearSum (Rump, Ogita & Oishi, "Accurate floating-point summation part II", SIAM J. Sci. Comput. 31 (2009) 1269–1302);
a superaccumulator (Kulisch long accumulator; Neal, "Fast exact summation using small and large superaccumulators", arXiv:1505.05571, 2015), which stores S exactly as a fixed-point integer and rounds it once.

For enclosures, replace RN by RD (for lower endpoints) or RU (for upper); the same argument applies since RD, RU are also functions of S alone.

E.2 Interval accumulation (as stated: false; repaired: true)

Counterexample. Stepwise directed rounding is order-dependent. In binary64 with RD: RD(RD(1 + 2⁻⁶⁰) − 2⁻⁶⁰) = RD(1 − 2⁻⁶⁰) = 1 − 2⁻⁵³, but RD(RD(2⁻⁶⁰ − 2⁻⁶⁰) + 1) = 1. Both are valid lower bounds of the exact sum 1, but they differ bitwise (verified in verify_a4.py). So "running outward enclosure, rounded at each step" violates the determinism convention.

Theorem E.2 (repaired). Accumulate the lower endpoints a_i^lo exactly (expansion or superaccumulator) and the upper endpoints a_i^hi exactly, and output [RD(Σ a_i^lo), RU(Σ a_i^hi)]. This interval (i) contains Σ t_i for any true values t_i ∈ [a_i^lo, a_i^hi], and (ii) is bitwise independent of order and thread count.

Proof. (i) Σ a_i^lo ≤ Σ t_i ≤ Σ a_i^hi and RD(x) ≤ x ≤ RU(x). (ii) By Theorem E.1 each endpoint is a function of an exact real sum only. ∎

E.3 Pairwise reduction tree

Theorem E.3 (error bound). If the n summands are combined by any binary tree of depth d (d = ⌈log₂ n⌉ for a balanced tree), the computed sum ŝ satisfies |ŝ − S| ≤ γ_d Σ|x_i|, γ_d = du/(1 − du), u = 2⁻⁵³, provided du < 1.

Proof. Each leaf passes through at most d additions, each introducing a factor (1 + δ) with |δ| ≤ u (standard model). So ŝ = Σ x_i Π_{j≤d_i}(1 + δ_ij) with d_i ≤ d, and |Π(1+δ) − 1| ≤ γ_{d_i} ≤ γ_d (Higham, Accuracy and Stability of Numerical Algorithms, 2nd ed., Lemma 3.1 and §4.2). ∎

Determinism: proved only under a scheduler constraint. The result is a function of the tree shape and the leaf order. It is independent of thread count iff (a) the leaves are placed in a canonical order (e.g. sorted by a canonical item_id — the input container is unordered), and (b) the tree shape is a function of n alone (e.g. fixed chunks of 2^m leaves, then a balanced tree over chunks), with threads only choosing who evaluates each node. Common runtime reductions violate (b): work-stealing reducers (e.g. Rayon's adaptive splitting, OpenMP reduction) choose split points from the runtime schedule. So (b) cannot be proved thread-count independent without constraining the scheduler; with the explicit fixed-shape construction it is trivially deterministic, but it is not an enclosure (an outward version needs directed rounding at every node plus the γ_d bound) and costs a sort.

E.4 Attribution diagnostic

Theorem E.4. Assume item ids are canonical (a deterministic function of the geometry, e.g. the refinement-tree path of the box — not addresses or hash order). Let M_run be the multiset {(id, bits(lo), bits(hi))} of contributions entering aggregation. (i) If M_run is identical across all runs and the aggregator is a function of the multiset (disciplines E.1/E.2, or E.3 with canonical sort and fixed shape), the totals are bitwise identical. If totals nevertheless differ, the aggregator is not multiset-determined: the nondeterminism is confined to aggregation. (ii) If M_run differs between two runs, some stage upstream of aggregation is nondeterministic (an item present in one run only, or the same id with different bits). No aggregator that is a sound, exact-sum-faithful function of the multiset (E.1/E.2) can guarantee equal outputs in that case; equal totals can still occur by coincidence (two different exact sums rounding to the same float), so equality of totals is not evidence of upstream determinism.

Proof. (i) A function of the multiset gives equal outputs on equal inputs. (ii) Differing multisets have differing exact endpoint sums in general; e.g. change one item by one ulp at the scale of the total and the RD/RU results change. Coincidental equality is possible, hence the one-way implication. ∎

Diagnostic protocol: compare multisets first (sort by id, compare bits); only if equal, investigate the aggregator.

E.5 Recommendation

Use Theorem E.2 with a superaccumulator (two per run: Σlo, Σhi). Reasons: interval inputs require directed final rounding, which expansion methods support only with extra care, while a fixed-point superaccumulator holds S exactly and rounds once in any direction; accumulators merge by exact integer addition, which is associative and commutative, so per-thread partial accumulators combine in any order with no scheduler constraint and no sort.

Cost: Neal (2015) reports that exact summation of large arrays with the combined small/large superaccumulator takes less than twice the time of plain ordered summation (serial), and that a parallel implementation on a few cores is memory-bandwidth bound. Per term: one exponent extraction, one 64-bit integer add into a chunk selected by the exponent, a counter update; rounding once at the end costs O(number of chunks) ≈ 67·64-bit words. Two accumulators (lo, hi) double this. At millions of terms this is noise relative to the quadrature that produced the terms. Binned reproducible summation (Demmel & Nguyen, "Parallel reproducible summation", IEEE TC 64 (2015) 2060–2070; Ahrens, Demmel & Nguyen, ACM TOMS 46 (2020)) is cheaper still but reproducible-not-exact, so an enclosure would need its error bound added — more proof surface for little gain.

Proof of the determinism convention. By Theorem E.2 the output is [RD(Σlo), RU(Σhi)], a function of two exact real numbers, hence of the multiset only; by E.4 with canonical ids the multiset is thread-count independent whenever the upstream pipeline is. ∎

Problem F. Tolerance budget allocation
F.0 The floor theorem (repaired, two-sided)

The statement "the enclosure cannot be tighter than rad(φ)·L·sup|integrand|" is not a theorem about the true value (a single real number admits zero-width enclosures); it is a statement about enclosures computed from the certificate alone. Formalize that.

Setting. Chart τ = u (the case τ = v is symmetric; for τ ∈ {s,t} see the remark). The certificate yields, for each u ∈ T = [u⁻, u⁺], an enclosure V(u) = [v̲(u), v̄(u)] of v(u), and endpoint values v(u^±) (shared with neighbouring pieces). Let Γ be the set of C¹ functions v on T with v(u) ∈ V(u) and the given endpoint values ("paths consistent with the certificate"). For v ∈ Γ, I(v) = ∫_T H(u, v(u)) v′(u) du.

Theorem F.0. Let Ω = {(u,v): u ∈ T, v ∈ V(u)} be the tube. (a) (achievable) For all v₁, v₂ ∈ Γ, |I(v₁) − I(v₂)| ≤ ∫∫_Ω |ρ| du dv ≤ sup_Ω|ρ| · ∫_T (v̄ − v̲) du = sup_Ω|ρ| · 2 r̄ |T|, with r̄ the mean path radius. (b) (floor) sup_Γ I − inf_Γ I ≥ ∫T | ∫{V(u)} ρ(u,v) dv | du. In particular, if ρ has certified constant sign with |ρ| ≥ ρ_min on Ω, sup − inf ≥ ρ_min · 2 r̄ |T|. Hence every enclosure valid for all certificate-consistent paths has width at least the floor (b), and a certificate-only method can achieve width (a) plus quadrature error; the two differ by at most the factor sup|ρ|/inf|ρ|.

Proof. Green: for v₁, v₂ ∈ Γ with common endpoints, the region between their graphs, oriented as a chain (points where v₁ and v₂ cross split it into pieces with signs), satisfies I(v₂) − I(v₁) = ∫∫ (sign) ρ du dv, since ∮ H dv around each piece equals ∫∫ ρ and the vertical sides are absent (common endpoints). This region lies in Ω, which gives (a). For (b), for η > 0 choose v^± ∈ Γ that, except on sets of u-measure < η near the endpoints and near the (finitely many, after approximation) points where s(u) := sgn ∫_{V(u)} ρ dv changes, satisfy v⁺ within η of v̄ where s = +1 and of v̲ where s = −1, and v⁻ the opposite. Then I(v⁻) − I(v⁺) ≥ ∫T |∫{V(u)} ρ dv| du − O(η)·sup|ρ|·(|T| + sup(v̄ − v̲)), and η → 0 gives (b). ∎

Remarks. (1) "Integrand" in the floor is the flux density ρ, not H(u,v)·v′ — the latter depends on the (arbitrary) base point u = 0 of H; only ρ is intrinsic. (2) L is the chart-parameter length |T|; for a chart τ ∈ {s,t} replace 2r̄|T| by the area of the projected tube in (u,v) and the proof is identical. (3) Using derivative information from G does not beat (b): the extremal paths above have |v′| ≤ 2r/η₀ only near the transitions, so they stay consistent with any derivative enclosure of width ≥ O(r/|T|).

Define f_i^low := value in (b), f_i := sup|ρ|·A_tube,i (achievable floor of the pipeline). The problem's f_i corresponds to f_i (upper).

F.1 Allocation and feasibility

Model (from G.4): the pipeline's width on arc i at step h is w_i(h) = f_i + a_i h^p, p = r+1, a_i ≥ 0 (integrated remainder Σ_seg O(h^{r+2}) = |T_i|·O(h^{r+1})), cost c_i = k_i/h. Eliminating h: cost_i(w) = k_i (a_i/(w − f_i))^{1/p} for w > f_i, +∞ at w = f_i.

Theorem F.1. The problem min Σ cost_i(w_i) s.t. Σ w_i ≤ B, w_i ≥ f_i has a finite-cost feasible point iff B > Σ f_i; if B > Σ f_i it has a unique minimizer (F.4). If B = Σ f_i, the only feasible point is w = f, which costs +∞ whenever some a_i > 0.

Proof. If B > Σ f_i take w_i = f_i + (B − Σf)/N: finite cost. If B < Σ f_i the constraint set is empty. If B = Σ f_i then w = f is forced, and cost_i(f_i) = +∞ for a_i > 0. Existence and uniqueness of the minimizer follow from continuity and strict convexity of cost_i on (f_i, ∞) and coercivity (cost → ∞ at the floor), on the compact set {w: Σw ≤ B, w_i ≥ f_i + ε} for small ε. ∎

F.2 Floor infeasibility

Theorem F.2. If B < Σ f_i^low, no integration discipline whose output depends only on the certificates (tubes, derivative enclosures, endpoint enclosures) can guarantee Σ w_i ≤ B. If Σ f_i^low ≤ B ≤ Σ f_i, the present pipeline cannot, but a sharper certificate-only method might (gap of factor ≤ sup|ρ|/inf|ρ|).

Proof. By F.0(b) each certificate-valid enclosure of arc i has width ≥ f_i^low; sum. The second statement is F.0(a) vs F.1. ∎

Sound moves: (θ1) re-certify — tighten φ enclosures (more Krawczyk iterations on thinner T, or higher precision), which shrinks rad φ and hence both f_i^low and f_i linearly; this acts on certificates, not quadrature. (θ2) typed refusal:

BudgetRefusal{requested B, Σf_low, Σf, per-arc (f_i^low, f_i, w_i)} asserts: "from the current certificates, no enclosure of total width ≤ B is certifiable [strictly: if B < Σf_low; pipeline-relative: if B ≤ Σf]." It does NOT assert anything about the flux value, the geometry, or that a tighter certificate is impossible. The best enclosure already computed remains certified and may be reported alongside the refusal.

F.3 Greedy optimality (corrected rule)

Unit-cost model: one refinement step on arc i multiplies its excess by q_i ∈ (0,1) (halving h: q = 2^(−p)), at unit cost. Excess e_i = w_i − f_i. The gains of arc i's successive steps are G_i(j) = e_i⁰(1 − q_i) q_i^(j−1), j = 1,2,…, strictly decreasing in j. The floors are respected automatically (excess never becomes negative).

Rule. Max-excess-reduction-first: at each step refine the arc with the largest next gain G_i(j_i + 1) (ties → smallest id). When all q_i are equal this is max-excess-first (largest w_i − f_i). It is max-width-first only when all floors are equal — max-width-first is suboptimal otherwise: an arc with large width but width ≈ floor yields almost no gain.

Theorem F.3. For every m, the greedy set of m steps maximizes total gain among all m-step schedules; hence greedy reaches Σ w_i ≤ B with the minimum number of steps (if B > Σ f_i; otherwise never, which F.2 detects).

Proof (exchange). A schedule of m steps is a prefix-closed set S (step j of arc i is only available after steps 1..j−1). Let G be the greedy set (the m largest gains with the canonical tie-break); because each arc's gains are decreasing, G is prefix-closed. Suppose S ≠ G, |S| = |G| = m. Pick an arc a with a step in G \ S, and let g′ be the first step of arc a not in S; its index is ≤ that of the G-step, so g′ ∈ G (prefix-closure of G) and G(g′) ≥ that step's gain. Pick an arc b with a step in S \ G, and let s* be the last step of arc b in S; since G is prefix-closed and some earlier-or- equal step of b is ∉ G, s* ∉ G. Then a ≠ b (if a = b, g′ would come right after s*, and g′ ∈ G would force s* ∈ G). Since g′ ∈ G and s* ∉ G, G(g′) ≥ G(s*) by definition of G. S′ = S − {s*} + {g′} is prefix-closed and has total gain ≥ that of S, and |S′ Δ G| < |S Δ G|. Iterate to reach G. ∎

F.4 Unequal costs (KKT)

With x_i = w_i − f_i > 0, B′ = B − Σ f_i > 0, minimize Φ(x) = Σ k_i a_i^{1/p} x_i^{−1/p} s.t. Σ x_i ≤ B′.

Theorem F.4. The unique optimum is x_i = B′ β_i / Σ_j β_j with β_i = k_i^{p/(p+1)} a_i^{1/(p+1)}, and the optimal cost is (Σ β_j)^{(p+1)/p} B′^{−1/p}. Floors hold strictly (x_i > 0).

Proof. Φ is strictly convex and decreasing in each x_i, so the budget constraint is active; Slater's condition holds (B′ > 0), so KKT is necessary and sufficient: (1/p) k_i a_i^{1/p} x_i^{−1/p−1} = λ for all i, i.e. x_i ∝ (k_i a_i^{1/p})^{p/(p+1)} = β_i. Normalizing to Σx_i = B′ gives the formula; substituting, k_i a_i^{1/p} = β_i^{(p+1)/p}, so each cost term is β_i (Σβ)^{1/p} B′^{−1/p}; summing gives the optimal cost. ∎

Comparison with F.3. Greedy max-excess-first drives excesses toward equality, which is the KKT allocation exactly when all β_i are equal (k_i a_i^{1/p} equal across arcs). In general the KKT excesses are proportional to β_i, and the greedy rule must be replaced by "largest marginal gain per unit cost": at each step refine the arc maximizing G_i(next)/cost_i(next).

F.5 Termination

Loop: (1) if Σ f_i ≥ B → F.2 refusal (checked before the loop — the floors are known from the certificates); (2) choose the arc by the F.3/F.4 rule; (3) halve its h; (4) recompute its enclosure and intersect with the previous one (sound; makes widths nonincreasing); (5) stop when Σ w_i ≤ B, or refuse if every arc has h_i < h_min.

Theorem F.5. The loop terminates after at most N_max = Σ_i ⌈log₂(h_i⁰/h_min)⌉ iterations. If the model bound w_i(h) ≤ f_i + a_i h^p holds and B > Σ f_i + Σ a_i h_min^p, it terminates with Σ w_i ≤ B within Σ_i ⌈(1/p) log₂(N e_i⁰/(B − Σ f))⌉₊ iterations (greedy uses at most this many, by F.3 optimality).

Proof. Each iteration halves one h_i and no h_i goes below h_min, so the potential Σ_i log₂(h_i/h_min) decreases by 1 per iteration from ≤ N_max. For the success bound, the uniform target x_i = (B − Σf)/N is reached on arc i after ⌈(1/p) log₂(e_i⁰/x_i)⌉ halvings (e_i shrinks by 2^(−p) per halving); greedy needs no more steps than this particular schedule (Theorem F.3). ∎

Problem G. Certified derivative recursion
G.1 Recursion for φ^(j)

Let Φ(τ) = (φ(τ), τ) ∈ R⁴; Φ′ = (φ′, 1), Φ^(m) = (φ^(m), 0) for m ≥ 2.

Lemma G.1 (Faà di Bruno, set-partition form). For F: R⁴ → R³ of class C^j and Φ: R → R⁴ of class C^j,

(d/dτ)^j F(Φ(τ)) = Σ_{π ∈ Π_j} D^{|π|}F(Φ)[Φ^(|B|) : B ∈ π],

where Π_j is the set of set partitions of {1,…,j} and D^kF[·] is the symmetric k-linear derivative. (Hardy, "Combinatorics of partial derivatives", Electron. J. Combin. 13 (2006) #R1; classical for a scalar inner variable.)

Apply to F(Φ(τ)) ≡ 0. The one-block partition contributes DF[Φ^(j)] = D_xF φ^(j) for j ≥ 2 (τ-component of Φ^(j) is 0), and D_xF φ′ + F_τ for j = 1. Hence

D_xF φ′ = −F_τ, D_xF φ^(j) = −R_j, R_j := Σ_{π ∈ Π_j, |π| ≥ 2} D^{|π|}F(Φ)[Φ^(|B|)] (j ≥ 2).

R_j involves only φ′,…,φ^(j−1) and partials of F of order ≤ j. Explicitly:

R₂ = D²_xF[φ′,φ′] + 2 D_xτF φ′ + F_ττ R₃ = 3 D²_xF[φ″,φ′] + 3 D_xτF φ″ + D³_xF[φ′,φ′,φ′] + 3 D²_xτF[φ′,φ′] + 3 D_xττF φ′ + F_τττ

(check: the 5 partitions of {1,2,3} give 1 + 3 + 1 terms; the 3-block term expands D³F[Φ′,Φ′,Φ′] with Φ′ = (φ′,1) into the four x/τ slot types with binomial weights 1,3,3,1). [Orchestrator adjudication note: the middle terms' mixed-partial symbols are inconsistent — the second and fifth terms should carry third-order mixed partials (∂³F/∂x²∂τ, ∂³F/∂x∂τ²) per the convention where D_xτF = ∂²F/∂x∂τ; the binomial structure 1,3,3,1 is correct. Fix notation before fixture encoding.]

Enclosed solve (one fixed C). Let A ⊇ D_xF over the segment box (from the certificate), C the certificate's matrix, r = rad Y the certificate's radius vector, and β_r := ‖ |I − CA| ‖_r < 1 (guaranteed by Lemma B.3a).

SOLVE(A, [R]): y_c := −C·[R]; e := ‖y_c‖_r/(1 − β_r) (rounded up); return y_c + (I − CA)·[−e r, e r].

Theorem G.1. For every J ∈ A and R ∈ [R], the solution of Jy = −R lies in SOLVE(A,[R]). Consequently the recursion

[φ′] = SOLVE(A, F_τ), [φ^(j)] = SOLVE(A, [R_j]) with [R_j] evaluated by interval arithmetic from ∂^αF, |α| ≤ j, and [φ′],…,[φ^(j−1)],

produces valid outward enclosures of φ^(j)(τ) for every τ in the segment.

Proof. J ∈ A is nonsingular (‖I − CJ‖_r < 1). The identity y = −CR + (I − CJ)y holds for the true y. Taking ‖·‖_r: ‖y‖_r ≤ ‖CR‖_r + β_r‖y‖_r, so ‖y‖_r ≤ e, i.e. y ∈ [−er, er]. Substituting back, y ∈ −C·[R] + (I − CA)·[−er, er] by inclusion isotonicity. For the recursion: at each τ in the segment, (φ(τ),τ) ∈ X, so D_xF(φ(τ),τ) ∈ A and the true R_j(τ) ∈ [R_j] by induction (products and sums of enclosures of the true factors). ∎

G.2 Derivatives of the flux integrand

h(τ) = η(τ)·v′(τ), η(τ) = H(u(τ), v(τ)), with (u,v) the p-coordinates of Φ.

Theorem G.2.

h^(j) = Σ_{i=0}^{j} C(j,i) η^(i) v^(j−i+1), η^(0) = H, η^(i) = Σ_{π ∈ Π_i} Σ_{σ: π → {u,v}} (∂{σ} H)(u,v) · Π{B ∈ π} σ(B)^(|B|) (i ≥ 1),

where ∂_σ H = ∂_u^{#σ⁻¹(u)} ∂_v^{#σ⁻¹(v)} H and σ(B)^(m) denotes u^(m) or v^(m). h^(j) involves H's partials of order ≤ j and u, v derivatives of order ≤ j+1 (the term i = 0 contributes v^(j+1)), and no other terms.

Proof. Leibniz rule for the product, and Lemma G.1 applied to H∘(u,v) with the k-linear form D^kH[w₁,…,w_k] = Σ_{σ: [k]→{u,v}} ∂σH Π_b (w_b){σ(b)}. Both are identities, so the expansion is exact and exhaustive. If the chart is τ = u, then u′ = 1 and u^(m) = 0 for m ≥ 2, which deletes every term with a u-labelled block of size ≥ 2. The number of terms is Σ_i C(j,i) Σ_k S(i,k) 2^k (S = Stirling numbers of the second kind). ∎

H's partials: by the Bernstein derivative identity, ∂_u^a∂_v^b H has Bernstein coefficients given by a-th/b-th forward differences times falling factorials; enclose over the (u,v) enclosure by de Casteljau subdivision and the coefficient hull (parent-intersected, as in C).

G.3 Enclosure composition and width growth

Validity: every factor is an outward enclosure of the true factor at every τ in the segment; interval products and sums are inclusion-isotone; so [h^(j)] ∋ h^(j)(τ). ∎

Width growth. Let M bound the tensor norms of all F-partials of order ≤ j+1 on X (as in B.2), κ′ = κ/(1 − β_r) (‖·‖r-sense), Λ = max(1, κ′M), and a_j the numbers defined by a₁ = 1, a_j = Σ{π∈Π_j, |π|≥2} Π_{B} a_{|B|} (the total-partition numbers, OEIS A000311: 1, 1, 4, 26, 236, 2752, …).

Theorem G.3. (i) |[φ^(j)]| ≤ a_j Λ^{2j−1}. (ii) Define the relative width ϑ := θ_F + θ_S, where θ_F is the largest relative width rad/|·| of the F-partial enclosures and θ_S := β_r/(1 − β_r). Then rad[φ^(j)] ≤ (2j − 1) ϑ · a_j Λ^{2j−1}·(1 + O(ϑ)). Since on a segment box of path radius rad φ and half-width h both θ_F and β_r are O(rad φ + h) (Lipschitz enclosures), rad[φ^(j)] = O((2j−1) a_j Λ^{2j−1} (rad φ + h)): linear in the certificate radius and the segment width, with combinatorial growth a_j ~ c·j!·(2 ln 2 − 1)^(−j)·j^(−3/2).

Proof. (i) Induction: ‖SOLVE(A,R)‖ ≤ κ′|R| (from e and the solve formula); each term of R_j is bounded by M Π_B |Φ^(|B|)| with |Φ′| ≤ max(1,|φ′|) ≤ Λ and |Φ^(m)| ≤ a_m Λ^{2m−1}; a partition with k ≥ 2 blocks gives exponent Σ_B(2|B| − 1) = 2j − k ≤ 2j − 2; multiplying by κ′M ≤ Λ gives Λ^{2j−1} a_j. (ii) By (IF2), the relative width of a product is at most the sum of the factors' relative widths (to first order); relative width of a sum is at most the max over terms when bounded against the majorants of (i). SOLVE adds θ_S (the (I − CA)[−er, er] term has radius β_r e r ≤ θ_S κ′|R| r-weighted). So c_j := (relative width)/ϑ satisfies c₁ ≤ 1 and c_j ≤ 1 + max_π Σ_B c_{|B|}; with c_m = 2m − 1, Σ_B (2|B| − 1) = 2j − |π| ≤ 2j − 2, so c_j ≤ 2j − 1. ∎

The same argument applied to Theorem G.2 gives rad[h^(j)] = O(Σ_i C(j,i)(i+j)·(rad φ + h)) times the corresponding majorants.

G.4 Quadrature theorem and error budget

On a segment S = [τ_c − h/2, τ_c + h/2], Taylor's theorem with Lagrange remainder gives, for each τ ∈ S, h(τ) = Σ_{j≤r} h^(j)(τ_c)(τ−τ_c)^j/j! + h^(r+1)(ξ_τ)(τ−τ_c)^{r+1}/(r+1)!. Integrating (odd powers vanish over the symmetric segment):

∫S h ∈ Σ{j ≤ r, j even} [h^(j)(τ_c)] · 2(h/2)^{j+1}/(j+1)! + [−1,1]·|h^(r+1)| · 2(h/2)^{r+2}/(r+2)!,

where the point enclosures [h^(j)(τ_c)] use thin Krawczyk boxes at τ_c (T = {τ_c}) and h^(r+1) uses the segment box. (If r+1 is even, the remainder factor (τ−τ_c)^{r+1} ≥ 0 and h^(r+1) may be used instead of [−1,1]|·|.)

Theorem G.4. The enclosure is valid, and its width on S is at most

W_S ≤ Σ_{j even ≤ r} w([h^(j)(τ_c)]) · 2(h/2)^{j+1}/(j+1)! + 4|h^(r+1)| (h/2)^{r+2}/(r+2)!.

Summed over |T|/h segments: total width ≤ |T|·sup_c w([h(τ_c)])·(1 + O(h))

O(|T| h^{r+1}). The first term is the evaluation floor (proportional to the point-enclosure radius of φ, cf. F.0); the second is the quadrature remainder — local O(h^{r+2}), global O(h^{r+1}).

Proof. Validity: termwise, since ∫_S (τ−τ_c)^{r+1} dτ-weighted means of h^(r+1)(ξ) lie in the magnitude bound. Width: widths add; the j = 0 term contributes h·w([h(τ_c)]). ∎

Consistency with F (corrected direction). At fixed certificate radius, as h → 0 the quadrature term vanishes and the total width tends to the evaluation floor, which is ≥ f^low (F.0(b)) — the floor dominates. As rad φ → 0 at fixed h, the floor vanishes and the quadrature remainder dominates. The crossover is h* ≈ (f/(a|T|))^{1/(r+1)}. The problem's phrasing "as rad(φ) → 0 … dominated by the floor" has these reversed.

G.5 Worked example

F(x,τ) = R_z(τ)x − c, c = (1,0,0), segment T = [−0.1, 0.1], C = I. Path enclosure from Krawczyk (three tightening passes, intersected with Y = y ± 0.2):

Φ₁ = [0.98975893, 1.01526199], Φ₂ = [−0.10187750, 0.10187750], Φ₃ = [0,0].

For linear-in-x F: D²_xF = 0, D_xτ^kF = R_z^(k)(τ), so R₂ = 2R′φ′ + R″φ, R₃ = 3R′φ″ + 3R″φ′ + R‴φ. β = ‖|I − A|‖∞ ≤ 0.10482925 (rows 1–2: sup(1−cos) + sup|sin| over T).

enclosure	component 1	component 2	truth on T
[φ′]	[−0.32331819, 0.32331819]	[−1.14551639, −0.85455986]	(−sin τ, −cos τ) ✓
[φ″]	[−1.54266124, −0.44887653]	[−1.24030859, 1.24030859]	(−cos τ, sin τ) ✓
[φ‴]	[−6.36663429, 6.36663429]	[−2.25771976, 4.23826074]	(sin τ, cos τ) ✓

The growth of widths with j (0.32 → 1.2 → 6.4) is the (2j−1)a_jΛ^{2j−1} effect of Theorem G.3 — here dominated by the SOLVE inflation θ_S = β/(1−β) applied to magnitudes, not by the path radius.

Order-2 quadrature (midpoint rule, r = 1) of the sample flux integrand h = u·v′ with (u,v) = (x₁,x₂), i.e. H(u,v) = u, exact value ∫_T cos τ·(−cos τ) dτ = −(0.1 + sin(0.2)/2) = −0.19933466539753.

h(0) = φ₁(0)·φ₂′(0) = 1·(−1) = −1 (thin certificate at τ = 0 is exact), h″ = Φ₁[φ₂‴] + 2[φ₁′][φ₂″] + [φ₁″][φ₂′] ⊆ [−2.71061384, 6.87211741], ∫_T h ∈ h(0)·0.2 + [h″]·0.2³/24 = [−0.20090354, −0.19770929] ∋ exact ✓.

Width 3.19e−3, entirely the remainder term (the midpoint value is exact here, so the floor is 0). By Theorem G.4 the remainder term scales as O(h²) globally under subdivision (not computed here beyond the single segment).

Problem A. Minimal certified-primitive inventory
A.1 Inventory
#	Primitive	Input contract	Output contract	Failure mode	Cost	Justified by
P1	PolyEnclose(f, B, parent)	Bernstein coeffs of polynomial f (exact floats), box B, parent enclosure	[lo,hi] ⊇ f(B), ⊆ parent's	never fails	O(deg²) per subdivision per variable, O(#coeffs) hull	Classical: convex-hull property; outward-rounded de Casteljau; parent-intersection (C)
P2	SignCert(f, B)	as P1	+, −, or UNDECIDED	UNDECIDED (not a refusal of geometry)	P1	P1
P3	Exclude(F, B)	box B	EMPTY or UNDECIDED	UNDECIDED	P1 ×3	P1
P4	Transversal(B)	box B in R⁴	certified rank DF = 3 on B, or UNDECIDED	UNDECIDED	P1 on det(d,n_p,n_q)	§1 given; P2
P5	Chart(B)	tree node B	k ∈ {1..4}, EMPTY, ⊥, or REFUSE(depth)	⊥/REFUSE	≤ 4 P1	C.1–C.2
P6	Gate(X₀, y, τ₀, C, T)	reference box, approx zero, fixed C	ACCEPT(w,ρ) or REFUSE	REFUSE below w_min	O(1) enclosures on X₀	B.2, B.4
P7	KrawczykArc(Y, T, y, C, k)	centred cube, chart k	CERTIFIED arc box (φ ⊂ int Y, β_r) or REFUSE	REFUSE (caller splits T)	O(1) P1 + 3×3 interval matvec	§1 given; B.1
P8	Stitch(X₁, X₂)	two certified arc boxes	ONE-ARC(orientation) or DISJOINT or REFUSE	REFUSE if overlap point not certifiable	thin Krawczyk in X₁∩X₂	C.3, C.4
P9	ArcDerivs(X, j_max)	certified arc box / segment	[φ^(j)], j ≤ j_max	never (widths may be large)	O(Bell-type(j_max)) interval ops	G.1, G.3
P10	ArcFlux(arc, h, r)	certified arc with P9	[I_γ] ⊇ true arc integral	never	(	T
P11	GreenPrimitive(ρ)	Bernstein coeffs of ρ	coefficients of H as intervals (division by n+1 is inexact in floats)	never	O(#coeffs)	§1 given; outward rounding
P12	EdgeIntegral(u₀, [v_a], [v_b])	vertical domain/cell edge with endpoint enclosures	[∫ H(u₀,v) dv] via antiderivative in v at interval endpoints; horizontal edges → 0	never	O(deg)	Classical: Bernstein antiderivative; interval evaluation
P13	BoundaryAssembly(R)	labelled region, certified arcs with endpoint enclosures on ∂D_p or stitched	ordered, oriented list of edge pieces and arc pieces forming ∂R	REFUSE if arc endpoints/crossings not certified disjoint	O(#pieces log)	input (iii); C.3; certified disjointness of tubes
P14	Aggregate(items)	multiset of (canonical id, [lo,hi])	[RD Σlo, RU Σhi]	never	≈ 2× naive (superaccumulator)	E.2, E.5
P15	Budget(widths, floors, B)	per-arc widths/floors	allocation or BudgetRefusal	BudgetRefusal	O(N log N) per iteration	F.0–F.5
P16	RationalWeight(cell)	exact N, W; cell enclosure of W	EXACT (B≡0) / SERIES(K, tail) / REFUSE	REFUSE if W_lo ≤ 0	exact poly arithmetic; series degree ~ deg D + K deg W	D.1–D.4

"Exact" edge integrals (P12) are exact polynomial antiderivatives evaluated at interval endpoints — the endpoints are arc endpoints known only as enclosures. Their width is ~|H|·rad(endpoint); in the sum it pairs with the arc piece sharing the endpoint (interval arithmetic treats them independently, which is sound but not optimal).

A.1 Decomposition theorem

Theorem A.1. Let R be a fully resolved region, i.e. P13 returned an oriented boundary ∂R = (e₁,…,e_m, γ₁,…,γ_n) (edges and arcs, each with orientation sign). Then

∫∫_R ρ du dv ∈ Σ_i s_i·P12(e_i) + Σ_j s_j·P10(γ_j) (interval sum, then P14),

and the total Boolean flux lies in P14 applied to all such contributions over the kept regions.

Proof. (1) Green's theorem for a compact region with piecewise-C¹ boundary (finitely many C¹ pieces, oriented positively; e.g. Apostol, Mathematical Analysis, 2nd ed., Thm 10.43) applied to α = H dv with H ∈ C^∞ gives ∫∫R ρ = ∮{∂R} H dv. The hypotheses hold: arcs are C¹ embedded (C.3), they meet ∂D_p or each other only at certified endpoints (P13 contract), and H is polynomial. (2) Line integrals are additive over a subdivision of the boundary into pieces, with sign flipping under reversal. (3) On a vertical edge u = u₀, ∫ H dv is P12's antiderivative difference; on a horizontal edge dv = 0. On an arc piece, ∫ H dv = ∫_T H(u(τ),v(τ)) v′(τ) dτ = I_γ, enclosed by P10 (G.4). (4) Interval addition is inclusion-isotone, and P14 returns an outward enclosure of the exact endpoint sums (E.2). Each step uses only the stated contract of its primitive. The total flux is the sum over kept regions of region fluxes (additivity of the integral over a disjoint union up to measure-zero boundaries). ∎

Unresolved pieces: any region for which P13 or a constituent primitive refused contributes a typed refusal instead of an interval; the contract's "every unresolved piece covered by a typed refusal" is P14's input being partitioned into certified items and refusals (completeness bookkeeping: the region labels from (iii) index the partition).

A.3 No-hidden-decision lemma

Admissible predicates: (a) certified strict sign (lo > 0 or hi < 0 on an outward enclosure); (b) certified inclusion (K ⊆ int Y tested endpoint-wise with strict inequalities); (c) certified emptiness (0 ∉ enclosure); (d) canonical tie-break on certified data (minimum index, canonical id order, fixed-shape loops); (e) typed refusal; plus (f) exact equality of exact rational data (D.4's B ≡ 0) and integer counters (depth, iteration count).

Lemma A.3. If every approximate (uncertified) computation in the pipeline is branch-free — fixed iteration counts for Newton refinement of approximate zeros, fixed-size linear solves for C — then every branch in P1–P16 is one of (a)–(f).

Proof. By inspection of each primitive's pseudocode: P2/P3/P4/P5 branch on (a),(c),(d) and depth (f); P6 on comparisons of certified upper bounds against constants (a) and w_min (f); P7 on (b); P8 on (b),(c); P9–P12, P14 contain no branches on data; P13 on (a)/(c) for disjointness and (d) for ordering; P15 on comparisons of certified widths and floors (a) and iteration counts (f); P16 on (f) and (a). Approximate quantities (y, C, Newton iterates) enter only as inputs to certifiers: whatever values they take, the certifier's own predicate decides the claim, so they cannot cause a false claim; and because they are computed by branch-free fixed-length IEEE operations they are deterministic, so they cannot cause nondeterminism either. ∎

The one pattern to forbid in code review: convergence tests on uncertified iterates ("while ‖Δx‖ > tol") — replace with fixed counts or move the test behind a certifier.

D4 list — what is not proved (conjectures)
Conjecture D.1 (rational 1-form obstruction is realized). There exist positive-weight rational Bernstein patches whose flux 2-form g du∧dv has a nonzero class in H²_dR(C² \ {W=0}), so no rational 1-form primitive (in any form, not just H dv) exists. For: the class of du∧dv/((1+u)(1+v)) is nonzero, and bilinear weights of product type produce such denominators. Against: the numerator det(Q,Q_u,Q_v) is highly structured and might kill the relevant residues; no explicit patch computed.
Tightness of SegBound. The factor ≈ 2.1 gap to the true Krawczyk limit in B.5 is not proved to be the worst case; a sharper gate (optimizing ρ instead of fixing ρ = 2κgw) is conjectured to lose at most a factor 2 in general.
Faithful vs correct rounding in P14. Theorem E.1 relies on the correctness proofs of the cited algorithms (Zhu–Hayes; Neal); these were not re-derived here.
Width-growth constants in G.3(ii) are first-order (the (1 + O(ϑ)) factor is not made explicit); a fully explicit bound would need a second-order term from (IF2).
General-chart floor (F.0 remark 2) is proved for τ ∈ {u, v}; for τ ∈ {s, t} the proof uses the projected tube's area and assumes the projection of the arc box into (u,v) is injective (non-self-intersecting q), which is an admission hypothesis, not proved here.
Literature consulted
Kearfott & Xing, "An interval step control for continuation methods", SIAM J. Numer. Anal. 31(3) (1994) 892–914 — interval step control that never jumps paths; the ancestor of the B gate.
Martin, Goldsztejn, Granvilliers & Jermann, "Certified parallelotope continuation for one-manifolds", SIAM J. Numer. Anal. 51(6) (2013) 3373–3401 — certified curve tracking with parallelotope boxes; a drop-in upgrade for P7 if axis-aligned boxes prove too conservative.
Neumaier, Interval Methods for Systems of Equations, CUP 1990; Moore, Kearfott & Cloud, Introduction to Interval Analysis, SIAM 2009 — Krawczyk operator properties used in B.3/C.3.
Shewchuk, "Adaptive precision floating-point arithmetic and fast robust geometric predicates", DCG 18 (1997); Zhu & Hayes, SIAM J. Sci. Comput. 31 (2009) 2981–3001 and ACM TOMS 37 (2010) (Alg. 908); Rump, Ogita & Oishi, SIAM J. Sci. Comput. 31 (2008/09); Neal, arXiv:1505.05571 (2015); Demmel & Nguyen, IEEE TC 64(7) (2015) 2060–2070.
Higham, Accuracy and Stability of Numerical Algorithms, 2nd ed., SIAM 2002 — pairwise summation bound (E.3).
Corliss & Rall, "Adaptive, self-validating numerical quadrature", SIAM J. Sci. Stat. Comput. 8 (1987) 831–847 — Taylor-with-remainder validated quadrature (G.4); Johansson's ball-arithmetic integration is the modern alternative.
Bronstein, Symbolic Integration I, 2nd ed., Springer 2005 — Hermite reduction and Rothstein–Trager (D.1).
Hardy, "Combinatorics of partial derivatives", Electron. J. Combin. 13 (2006) — set-partition Faà di Bruno (G.1); OEIS A000311 (total partitions) for G.3.
