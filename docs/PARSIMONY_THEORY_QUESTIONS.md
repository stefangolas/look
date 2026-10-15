# Theory questions for external proof — certified-kernel parsimony program

*Issued 2026-10-14. Companion to `docs/KERNEL_PARSIMONY_BUILD_SPEC.md`
(TQ1–TQ17, §5 and §12.5) and `docs/CSG_REALIZATION_BUILD_SPEC.md`. This
document is **self-contained**: every object and procedure a question needs is
defined here. No source code is required to answer. Lines marked
"Internal reference" are for the commissioning team only.*

---

## 0. Instructions to the answering agent

For every numbered claim, return exactly one of:

- **PROOF** — a complete argument from the stated definitions;
- **COUNTEREXAMPLE** — explicit inputs (exact binary64 values where
  floating point is involved) and the resulting violation;
- **PROOF UNDER HYPOTHESES** — the minimal additional hypotheses you need,
  stated precisely, plus the proof, plus a counterexample showing each
  hypothesis is necessary when you can.

Where a question asks for a construction (an algorithm, a bound, a formula),
give it with its proof of correctness. Do not assume anything about an
implementation beyond what is stated. Where a question says "decide", the
answer is a yes/no with proof.

## 1. Common notation

- 𝔽: finite IEEE-754 binary64 numbers; 𝔽̄ = 𝔽 ∪ {±∞, NaN}.
- RN, RD, RU: round to nearest-even, toward −∞, toward +∞.
- u = 2⁻⁵³ (unit roundoff); ε = 2⁻⁵² (machine epsilon, `f64::EPSILON`).
- pred(x), succ(x): the largest float < x and the smallest float > x
  (`next_down`, `next_up`); pred(±0) = −(smallest subnormal).
- An **interval** is [a, b] with a ≤ b in 𝔽̄ ∖ {NaN}; 𝕀ℝⁿ denotes boxes.
  An **enclosure** of a set S is an interval/box E with S ⊆ E.
- For a box X: mid(X) is a float midpoint inside X, rad(X) its radius vector,
  int(X) its interior, w(X) its width vector.
- **Interval arithmetic families** (all operate on intervals of 𝔽):
  - **IA-D** (optimal directed rounding, IEEE 1788 style):
    [a,b] + [c,d] = [RD(a+c), RU(b+d)], products by corner extrema with
    RD/RU, division undefined when 0 ∈ denominator.
  - **IA-N1** (round-to-nearest plus one ulp, non-finite-safe):
    add: [pred(RN(a+c)), succ(RN(b+d))]; sub: [pred(RN(a−d)), succ(RN(b−c))];
    mul: corners p_k = RN(x_k·y_k), k = 1..4; if any p_k ∉ 𝔽 the result is
    (−∞, +∞), else [min_k pred(p_k), max_k succ(p_k)]; div: undefined if
    0 ∈ denominator or any corner quotient ∉ 𝔽, else as mul with quotients.
  - **IA-N2** (round-to-nearest plus one ulp, NaN-dropping):
    as IA-N1 except mul/div compute lo = minNum_k p_k, hi = maxNum_k p_k
    (IEEE `minNum`/`maxNum`: a NaN operand is ignored), then
    [pred(lo), succ(hi)].
- **Krawczyk operator.** For F: ℝⁿ → ℝⁿ of class C¹ on a box X, a point
  m ∈ X, a real matrix Y, an interval matrix 𝐉 ⊇ {DF(x) : x ∈ X} and an
  enclosure F_m ∋ F(m):
  K_Y(X) = m − Y·F_m + (I − Y·𝐉)·(X − m), evaluated in interval arithmetic.
  Background (Krawczyk; Moore; Rump): if K_Y(X) ⊆ int(X) then F has exactly
  one zero in X, and Y and every matrix in 𝐉 are nonsingular; if
  K_Y(X) ∩ X = ∅ then F has no zero in X.
- **Regularized Booleans.** reg S = closure(interior S). Leaves L₁…Lₙ ⊂ ℝ³
  are regular closed sets with closed oriented 2-manifold boundaries.
  χ(p) = (1_{L₁}(p), …, 1_{Lₙ}(p)). For f: {0,1}ⁿ → {0,1},
  ⟦f⟧ = reg{p : f(χ(p)) = 1}.

---

## Part A — Simplification questions

### TQ1 — One Krawczyk operator

**Setting.** Six procedures are in use. Each computes K over a box X and
decides by one or more tests. They differ only in the parameters below.

| Procedure | Arithmetic | Preconditioner | Centre term F_m | Tests | Search |
|---|---|---|---|---|---|
| K-gen | IA-D | float matrix Y ≈ DF(m)⁻¹ (any real matrix; may be absent) | point enclosure of F(m) | (S) strict inclusion ⇒ unique zero; (D) disjoint on some axis ⇒ no zero | worklist bisection (see TQ18) |
| K-c1 | IA-N1 | **interval** matrix 𝐀 ⊇ (enclosure of DF(m))⁻¹ (interval inverse of a 2×2/3×3/4×4 interval matrix) | point enclosure | (S); (D) ⇒ no zero; **(R)**: ρ ≤ ρ_max where ρ = maxᵢ (Σⱼ |(I − 𝐀𝐉)ᵢⱼ| rⱼ) / rᵢ, r = rad(X), |·| the interval magnitude, ρ_max < 1 a constant | one shot |
| K-ssi | IA-N1 | interval 𝐂 = adj(𝐉₀)/det(𝐉₀), 𝐉₀ the Jacobian enclosure at m | point enclosure | (S) only | one shot (see TQ2) |
| K-bez | IA-N1 | float Y | point enclosure | (S) with finiteness check | one shot |
| K-atlas | IA-N2 | float Y = Gauss–Jordan inverse (partial pivoting) of the float midpoint of 𝐉 | point enclosure | (S) | one shot |
| K-atlas-graph | IA-N2 | supplied float Y, supplied m | point enclosure | (S) | one shot |

**Claims.**

1.1 For every procedure whose arithmetic is an enclosure (IA-D, IA-N1),
test (S) ⇒ F has exactly one zero in X. For K-c1 and K-ssi, prove the
statement with an **interval** preconditioner: it suffices that
K_𝐀(X) := m − 𝐀·F_m + (I − 𝐀·𝐉)(X − m) ⊆ int(X).

1.2 (Monotonicity in the preconditioner.) If 𝐀 ∋ Y then K_Y(X) ⊆ K_𝐀(X)
(both evaluated in the same arithmetic). Hence acceptance by (S) with 𝐀
implies acceptance by (S) with any Y ∈ 𝐀.

1.3 (The ρ-test.) Decide whether (S) for K_𝐀 implies ρ < 1 for the ρ defined
in K-c1. If yes, (R) is a quantitative strengthening (a contraction-rate
certificate) only when ρ_max < 1 binds; state the exact relation between the
strict-inclusion margin and ρ. If no, give a counterexample.

1.4 (Unification.) Give one parameterized operator
K(arith, precond, centre, tests, search) and prove every procedure in the
table is an instance whose outputs are identical (same K enclosure, same
verdict) to the original for the same inputs, when the arithmetic and the
preconditioner coincide.

1.5 (Arithmetic.) IA-N2 is not an enclosure arithmetic (see TQ3.3). Decide
whether K-atlas's verdict (S) can be wrong, i.e. accept when F has zero or
two zeros in X, and give the input class where this can happen.

*Payoff:* one operator instead of 11 implementations (~−600 to −700 lines).
*Internal reference:* §4.2 of the parsimony spec.

### TQ2 — Slice operators

**Setting.** G: ℝ⁴ → ℝ³ of class C¹. A **slice certificate** fixes a
continuation coordinate t (one of the four) at t₀ = mid(T) and certifies a
zero of x ↦ G(x, t₀) on a box X ⊂ ℝ³ by:

- Precondition (P): an interval enclosure 𝐝 of det(D_x G) over X × T
  satisfies 0 ∉ 𝐝.
- 𝐉 ⊇ {D_x G(x, t) : (x, t) ∈ X × T} (Jacobian enclosed over the **whole**
  t-range), 𝐂 = adj(𝐉₀)/det(𝐉₀) with 𝐉₀ the enclosure at (m, t₀),
  G_m ∋ G(m, t₀), K = m − 𝐂 G_m + (I − 𝐂 𝐉)(X − m), test (S).

**Claims.**

2.1 This is exactly the TQ1 operator applied to the pinned map
x ↦ G(x, t₀) with a superset Jacobian enclosure; (S) ⇒ a unique zero of
G(·, t₀) in X.

2.2 (P) is implied by (S) when 𝐉 is enclosed over X × T. Decide whether (P)
is redundant, and whether it is redundant when 𝐉 is enclosed over X × {t₀}.

2.3 The certificate says nothing about t ≠ t₀. State the parameterized
Krawczyk variant (centre term enclosed over T: G(m, T)) that certifies, for
**every** t ∈ T, a unique zero x(t) ∈ X, and prove it.

2.4 A second slice form fixes one coordinate of a 2×3 system and certifies
the remaining 2×2 system by the TQ1 operator; prove it is the same
construction.

*Payoff:* slices become an adapter, not separate operators (~−200 lines).

### TQ3 — Interval refinement monotonicity

**Setting.** An **enclosure arithmetic** A assigns to each primitive
operation ∘ and input intervals an interval A(∘)(I, J) ⊇ {x ∘ y}. Write
A′ ⊑ A if A′(∘)(I, J) ⊆ A(∘)(I, J) for all ∘, I, J.

**Claims.**

3.1 Inclusion isotonicity: if every primitive of A is inclusion-isotone
(I ⊆ I′, J ⊆ J′ ⇒ A(∘)(I, J) ⊆ A(∘)(I′, J′)) and A′ ⊑ A, then for every
straight-line expression E, A′(E) ⊆ A(E). Prove IA-D ⊑ IA-N1 and that both
are inclusion-isotone.

3.2 (Acceptance monotonicity.) A **monotone predicate** is
P(E) ∈ {E ⊆ int B; 0 ∉ E; E > 0; E < 0; E ∩ B = ∅}. Prove that a decision
procedure which computes finitely many enclosures by straight-line
expressions and returns a Boolean combination **without negation** of
monotone predicates on them accepts under A′ whenever it accepts under A.

3.3 IA-N2 is not an enclosure arithmetic: give inputs where mul returns an
interval that does not contain the true product (hint: 0 × ∞).

3.4 IA-N1 and IA-N2 coincide on inputs whose corner products/quotients are
all finite. Include ±0 and subnormal cases. Precisely:
min_k pred(p_k) = pred(min_k p_k) for finite p_k.

3.5 (Non-monotone control.) Show by counterexample that each of the
following can make the **returned result** of a procedure differ (not only
add acceptances) when A is replaced by A′ ⊑ A: (a) bisection on the widest
axis where width is measured on a computed enclosure; (b) a threshold test
"w(E) < τ ⇒ stop"; (c) first-found return from a worklist (TQ18); (d)
budget exhaustion counted in bisections. Then state a sufficient condition
under which replacing A by A′ changes outputs only by adding certified
results.

*Payoff:* one interval type (~−1.0k to −1.8k) with a proof that the swap
cannot remove certifications; or a precise list of sites where it can.

### TQ5 — Count semantics in the selection rule

**Setting.** For a boundary fragment F with sides −, +, let
(m⁻, m⁺) ∈ ℕ² be the **coverage counts** c(p) = Σᵢ 1_{Lᵢ}(p) on the two
sides. Rule R: discard F iff m⁻ = m⁺; otherwise keep, and report
"orientation already toward void" iff m⁺ = 0.

**Claims.**

5.1 On {0,1}², R coincides with the regularized-union boundary rule
(keep iff [m⁻ ≥ 1] ≠ [m⁺ ≥ 1], oriented toward the side with 0).

5.2 For n ≥ 2 overlapping solids, R differs from the regularized union
(and from intersection, difference, symmetric difference). Characterize
the set of f for which "keep iff m⁻ ≠ m⁺" equals "keep iff
f(σ⁻) ≠ f(σ⁺)" for all count pairs reachable by n leaves.

5.3 When m⁻, m⁺ are both nonzero and unequal, R's orientation output is
meaningless. Prove there is no orientation rule depending only on (m⁻, m⁺)
that is correct for union over all reachable count pairs.

*Payoff:* either deletion of a duplicate (−30 lines) or confirmation of a
latent bug.

### TQ6 — Coincident-carrier atoms as the T2 selection theorem

**Setting.** Two solids A, B. A surface S (the **carrier**) carries a face
F_A ⊂ ∂A with trim domain D_A ⊂ S and a face F_B ⊂ ∂B with trim domain
D_B ⊂ S. Γ ⊂ S is a set of curves (tangential contact curves). An **atom**
is a 2-cell of the arrangement of ∂D_A ∪ ∂D_B ∪ Γ on S. Each operand has a
two-bit **side signature** on an atom α relative to S's normal:
σ_A(α) = (1_A just below S, 1_A just above S), similarly σ_B. The procedure
under study sets:

- σ_A(α) = the recorded trim-side signature of F_A if α ⊆ D_A,
  and σ_A(α) = **00** otherwise (likewise for B);
- decision = extract(op(σ_A, σ_B)), where op is applied bitwise
  (∪ = OR, ∩ = AND, ∖ = A AND NOT B), and
  extract(s⁻, s⁺) = discard if s⁻ = s⁺, else keep with orientation flipped
  iff s⁻ = 0.

**T2 (the selection theorem, for reference).** For an open 2-cell F of the
arrangement of ⋃ᵢ ∂Lᵢ with side signatures σ⁻, σ⁺ ∈ {0,1}ⁿ:
F ⊂ ∂⟦f⟧ ⇔ f(σ⁻) ≠ f(σ⁺), oriented toward f = 0.

**Claims.**

6.1 When the setting's σ assignments are correct, the procedure is exactly
T2 with n = 2 and f ∈ {∨, ∧, a ∧ ¬b}, restricted to cells lying on S.

6.2 Decide whether "σ_A(α) = 00 for α ⊄ D_A" is correct in general. (It is
not when S ∖ D_A passes through the interior of A, where σ_A = 11.) State
the exact hypothesis on (S, A, D_A) under which 00 is correct, and give a
procedure to determine σ_A(α) ∈ {00, 11} for α ⊄ D_A from point membership.

6.3 (Compound sensitivity.) For p ∈ ∂Lᵢ off every other ∂Lⱼ, define
sᵢ(p) = f(χ with bit i := 1) − f(χ with bit i := 0) ∈ {−1, 0, 1}. Prove that
for f equal to an n-ary union, an n-ary intersection, and L₁ ∖ (L₂ ∪ … ∪ Lₙ),
the following rule is equivalent to sᵢ(p) ≠ 0: "for every j ≠ i,
1_{Lⱼ}(p) equals r(i, j)", where r(i, j) = 0 for union; 1 for intersection;
and for the difference r(1, j) = 0, while for i ≥ 2, r(i, 1) = 1 and
r(i, j) = 0 for j ≥ 2.

*Payoff:* deleting a 1.1k-line module, or a precise statement of what the
CSG pipeline must add for coincident faces.

### TQ7 — Simple-polygon certification vs general arrangement

**Setting.** P is a closed polygon given by vertices v₀ … v_{k−1} ∈ 𝔽².

- **Procedure J** (simplicity certification): exact predicates decide, for
  every pair of segments, that adjacent segments meet exactly at their
  shared vertex and nonadjacent segments are disjoint; no vertex is ever
  inserted. On success, the material region is the bounded component of
  ℝ² ∖ P (when P is declared an outer boundary).
- **Procedure Arr** (general arrangement): input a set of line segments and
  circular arcs with 𝔽 data. It refuses up front if any crossing vertex has
  coordinates outside a fixed dyadic lattice. Otherwise it computes all
  crossings with exact orientation predicates and returns the planar
  subdivision: vertices, half-edges, and regions with winding numbers and
  boundedness.

**Claims.**

7.1 For polygons: J accepts P ⇔ Arr(P) succeeds and returns exactly two
regions (one bounded with winding ±1, one unbounded with winding 0) and
vertex set {v₀ … v_{k−1}}. Or give a counterexample in either direction:
for instance, consider whether Arr's lattice refusal can trigger on a simple
polygon, and collinear adjacent segments.

7.2 For a face with outer polygon P₀ and hole polygons P₁ … P_h, where each
is certified simple by J, the loops are pairwise disjoint, and each Pᵢ
(i ≥ 1) lies inside P₀: the material set defined by (a) nonzero winding, (b)
odd parity, and (c) "inside P₀ and outside every Pᵢ" coincide when the holes
are oriented opposite to P₀. Decide whether they coincide without the
orientation hypothesis.

7.3 Give the conditions under which J can be implemented as a call to Arr
plus a postcondition check, with identical accept/refuse behaviour.

*Payoff:* one exact planar arrangement for STEP and Booleans
(~−0.3k to −0.8k).

### TQ10 — Uniform-grid broadphase exactness

**Setting.** Two finite lists of axis-aligned boxes (closed, possibly
degenerate, possibly empty, coordinates in 𝔽̄). The predicate is
touches(a, b) ⇔ a, b nonempty and their closed intervals intersect on every
axis. The **flat procedure** returns {(i, j) : touches(aᵢ, bⱼ)} in
lexicographic order. The **grid procedure**:

- Let 𝓑 be the boxes with all-finite coordinates.
- Cell size c = max(median box extent over 𝓑, span(𝓑)/64), with all
  arithmetic in RN. Origin o is the per-axis minimum.
- A box registers in every cell index ⌊RN((x − o)/c)⌋ from its low to its
  high coordinate, per axis.
- Candidate pairs are those sharing a cell, deduplicated, filtered by
  touches, and sorted lexicographically.

**Claims.**

10.1 If c ∈ 𝔽 with c > 0 and all boxes are in 𝓑, the grid procedure returns
exactly the flat procedure's output. (Hint: monotonicity of
x ↦ ⌊RN((x − o)/c)⌋.)

10.2 Identify every input on which c = 0, c ∉ 𝔽, or a box is not in 𝓑, and
state what the grid procedure must do in each case to remain exact.

10.3 State whether (x − o)/c must be computed per coordinate exactly as
specified (RN subtraction, then RN division) for 10.1 to hold, and whether
any reassociation breaks it.

*Payoff:* pins a production invariant; enables one screening interface.

### TQ11 — Two evidence algebras

**Setting.** Two type constructors:

- **ClaimVerdict⟨T, E, R⟩** = Proven(T) | Disproven(E) | Inconclusive(R).
- **Evidence⟨T⟩** = Declared(T, source) | Analytic(T, derivation) |
  CertifiedNumerical(T, certificate) | Assumed(T, reason) |
  Unresolved(attempts). Here `attempts` is a nonempty list of
  (method, outcome), and an outcome is one of {EvidenceErasedBeforeThisStage,
  NoCertifyingRuleForRepresentation, NotImplementedAtThisStage}.
  The value is readable **only** via try_from_evidence(e, requirement,
  use_site), where a requirement names the set of variants it accepts.

Doctrine D6: provenance (an authored or declared claim) is never a
certificate, and the two never unify.

**Claims.**

11.1 Decide whether there is an injective, structure-preserving map from
Evidence⟨T⟩ into ClaimVerdict⟨T′, E′, R′⟩ for some T′, E′, R′ that respects
D6 (Declared/Assumed must not map to Proven) and lets the requirement check
be expressed as a predicate on the image.

11.2 If such a map exists only with T′ = T × Authority for an ordered
Authority lattice, give the lattice. Prove that the requirement check is
then monotone (an upward-closed set of authorities).

11.3 Note that Evidence has no refutation variant. Decide whether this is a
loss: can any Evidence state carry information that a Disproven verdict
would need?

*Payoff:* one evidence algebra fewer (~−0.5k to −1.0k), or a proof that the
provenance axis must stay separate.

### TQ14 — Exact analytic surface-pair classification

**Setting.** A plane is given by an origin o ∈ 𝔽³ and a normal n ∈ 𝔽³.
n is the float result of normalizing a cross product, so ‖n‖² = 1 + δ with
|δ| = O(u), not exactly 1. The **true plane** is
Π = {x : n·(x − o) = 0}. A sphere has centre c ∈ 𝔽³ and radius r ∈ 𝔽 with
r > 0. Three procedures:

- **P1** (interval): h = (c − o)·n in IA-D; compare h² with r² in IA-D.
  Output "circle" if h² − r² < 0 decidedly, "empty" if > 0 decidedly,
  "tangent" iff the enclosure of h² − r² is exactly [0, 0], and undecided
  otherwise. On "circle", emit centre c − RN(h)·n and radius
  RN(√(r² − h²)), computed in floats, labelled exact.
- **P2** (exact): decide sgn((n·(c − o))² − r²·(n·n)) with exact
  expansion arithmetic. On "circle", emit centre c − t·n with t computed in
  floats, and a radius **enclosure** √(interval of the exact value / (n·n)).
- **P3** (exact class only): the same sign as P2, computed in exact
  rationals; no construction.

**Claims.**

14.1 P2 and P3 decide every input and agree.

14.2 P1 compares against the wrong quantity when ‖n‖ ≠ 1: the true test is
h²/‖n‖² vs r². Decide whether P1 can return a **decided but wrong** class.
Give a counterexample (near-tangent spheres), or prove that the interval
width always covers the discrepancy.

14.3 Specify the certificate a constructor must emit for "circle" so that
the emitted (centre, radius, plane) lies within an explicitly bounded
Hausdorff distance of Π ∩ sphere. Prove the bound for P2's output.

14.4 Show that classification for each pair in {plane×plane, plane×sphere,
plane×cylinder, plane×cone, sphere×sphere, coaxial quadric pairs} reduces
to the signs of polynomials in the input floats, of stated degree, so a
single exact-predicate classifier covers the family.

*Payoff:* one analytic pair solver instead of three (~−1.5k to −2.0k).
Exact predicates decide strictly more cases, so outputs change.

### TQ16 — Inversion from the enclosure interface

**Setting.** A C² parametric surface S: D = [u₀, u₁] × [v₀, v₁] → ℝ³ exposes
only these operations:

- enclose(U, V) ⊇ S(U × V);
- enclose_der(i, j, U, V) ⊇ ∂ᵢ_u ∂ⱼ_v S(U × V) for i + j ≤ 2;
- normal_cone(U, V) ⊇ {N(u, v)/‖N‖ : (u, v) ∈ U × V} or "undefined", where
  N = S_u × S_v;
- immersion_lower_bound(U, V) ≤ inf over U × V of ‖S_u × S_v‖.

**Claims.**

16.1 Construct a certified **point inversion**. Input: p ∈ 𝔽³ and a
tolerance. Output: either (a) a box (U, V) and a proof that it contains
exactly one critical point of g(u, v) = ½‖S(u, v) − p‖², with that point
the global minimizer over D; or (b) a typed refusal. Use only the four
operations plus the Krawczyk operator of TQ1 on ∇g, with ∇²g enclosed via
enclose_der. Prove soundness, including global minimality (exclude every
other box by distance bounds from enclose).

16.2 Prove that membership classification, normal-cone transversality
tests and contact-curve tracing need no operation beyond the four
(plus Krawczyk); so a carrier "class" tag is a dispatch optimization, never
a soundness requirement. Or name the operation that is missing.

*Payoff:* the CSG pipeline reuses an existing production interface instead
of adding a second carrier vocabulary (~1.5k to 2.5k of new code avoided).

### TQ17 — Univariate root isolation

**Setting.** p has Bernstein coefficients b₀ … b_d on [α, β].

- **R1**: coefficients as IA-D intervals. Descartes sign-variation count V
  on the coefficient signs; V = 0 ⇒ prune; V = 1 ⇒ exactly one root, refined
  to width < τ; else bisect (de Casteljau in IA-D). A sign that cannot be
  decided, or depth exhaustion, ⇒ refuse ("unresolved").
- **R2**: coefficients exact rationals; the same Descartes recursion in exact
  arithmetic; an exact rational root is reported as a degenerate interval;
  a cluster whose multiplicity cannot be resolved is reported as
  "unresolved cluster"; p ≡ 0 is reported "coincident".

**Claims.**

17.1 (Soundness of R1 with interval coefficients.) Prove: if every
coefficient's sign is decided and V = 1, there is exactly one root in the
open interval. State precisely what V means when some coefficient enclosure
contains 0.

17.2 (Dominance.) For inputs with b_k ∈ 𝔽 (hence rational), every interval
R1 returns contains exactly one root that R2 also isolates, and R2 returns
no unresolved result where R1 returns a result. Prove, or give a
counterexample.

17.3 Give the complexity comparison (bit cost) that justifies when R1 is
preferred.

*Payoff:* one isolator per arithmetic class (~−0.2k to −0.3k).

---

## Part B — Soundness questions

### TQ8 — Arrangement of certified polylines treated as exact

**Setting.** True curves γ₁ … γ_k ⊂ ℝ² are C¹ arcs or loops. For each, a
polyline Pᵢ and a radius εᵢ are certified: γᵢ ⊂ Pᵢ ⊕ B(εᵢ) and
Pᵢ ⊂ γᵢ ⊕ B(εᵢ). A procedure computes the exact arrangement 𝒜(P) of the
polylines (crossings found by exact predicates) and uses it as the
arrangement of the curves.

**Claims.**

8.1 Give sufficient conditions, checkable by interval/exact predicates on
(Pᵢ, εᵢ) plus certified crossing boxes, under which 𝒜(P) and 𝒜(γ) are
isomorphic as embedded plane graphs (same vertices up to correspondence,
same edge/face incidences, same face containment). Candidate conditions:
(a) the tubes Pᵢ ⊕ B(εᵢ), Pⱼ ⊕ B(εⱼ) intersect only inside certified
crossing boxes; (b) each crossing box contains exactly one transversal
crossing of the γ's (Krawczyk-certified) and exactly one crossing of the
P's; (c) inside its tube, each γᵢ is a graph over Pᵢ (one normal sheet).
Prove sufficiency, and show each is necessary by counterexample.

8.2 Show that without (a), a spurious or missing crossing can occur, and
give an explicit example.

*Outcome:* if the procedure lacks these checks, adding them is a production
soundness fix (+0.2k to +0.5k).

### TQ9 — Float Bernstein hulls

**Setting.** p has exact Bernstein coefficients b_k on [0, 1]. Computed
coefficients b̂_k ∈ 𝔽 come from a procedure with |b̂_k − b_k| ≤ δ_k. The
hull is [min_k b̂_k, max_k b̂_k], with no padding.

**Claims.**

9.1 range(p) ⊆ [min b_k, max b_k] (the convex-hull property).

9.2 The unpadded float hull is an enclosure iff it is padded by max_k δ_k
in the worst case; give a counterexample with δ > 0.

9.3 For coefficients obtained by de Casteljau subdivision at s ∈ [0, 1] in
RN from exact float inputs, give a rigorous δ_k bound as a function of
degree d and max_k |b_k|.

### TQ12 — The compound-indicator volume identity (the oracle)

**Setting.** As in §1 (regularized Booleans). For p ∈ ∂Lᵢ off every ∂Lⱼ
(j ≠ i), define the sensitivity
sᵢ(p) = f(χ with bit i := 1) − f(χ with bit i := 0) ∈ {−1, 0, 1}.
nᵢ is the outward unit normal of Lᵢ.

**Claims.**

12.1 vol(⟦f⟧) = (1/3) Σᵢ ∫_{∂Lᵢ} sᵢ(p) (p · nᵢ(p)) dA(p), under the
hypothesis that ∂Lᵢ ∩ ∂Lⱼ has 2-dimensional measure zero for i ≠ j.
Prove it, and show the hypothesis is necessary.

12.2 Each ∂Lᵢ is a union of parametric patches Φ: [0, 1]² → ℝ³. Partition
the parameter square into cells. On a **clear** cell (one disjoint from
every Φ⁻¹(∂Lⱼ)), sᵢ is constant. On a **straddled** cell, a curve
C = Φ⁻¹(∂Lⱼ) crosses it. Derive the exact formula converting the
contribution ∫_{cell ∩ {sᵢ ≠ 0}} sᵢ (Φ · (Φ_u × Φ_v)) du dv into line
integrals via Green's theorem with a potential G satisfying
∂_u G_v − ∂_v G_u = Φ · (Φ_u × Φ_v). State **every** boundary term: along
C, and along each of the four cell edges (u = 0, u = 1, v = 0, v = 1) where
the region meets them. Give the hypotheses on C (transversal to cell edges,
oriented consistently).

12.3 Show that omitting the cell-edge terms on the edge where the chosen
potential does not vanish gives a wrong value with a plausible width.
Construct an example.

*Outcome:* determines whether the volume oracle that the CSG plan relies on
(as an independent cross-check) is correct as specified.

### TQ13 — Relative hull padding after knot insertion

**Setting.** A B-spline curve of degree p with knots t₀ ≤ … ≤ t_m ∈ 𝔽 and
control points Pᵢ ∈ 𝔽³. To enclose the curve over [a, b], knots a and b are
inserted (Boehm's algorithm) until each has multiplicity p, in RN
arithmetic. Each new point is Q = (1 − α) P_{i−1} + α Pᵢ with
α = RN(RN(t − tᵢ)/RN(t_{i+p} − tᵢ)). The extracted control points Q̂_k are
hulled per coordinate and each endpoint is padded by
π(M) = 64 ε (1 + M), with M = max(|lo|, |hi|) of the hull coordinate.

**Claims.**

13.1 Derive a rigorous bound |Q̂_k − Q_k| ≤ Δ(p, K, M, κ), where Q_k are the
exact sub-curve control points from the same float inputs, K is the number
of insertions, and κ is a **knot-conditioning** measure, for example
max |t|/min(t_{i+p} − tᵢ) over the spans used.

13.2 Decide whether π(M) ≥ Δ for all inputs. The expectation is **no**: a
relative pad in M cannot absorb error in α caused by large knot values
with small spans. Give an explicit counterexample with p ≤ 3 where the
padded hull fails to contain the curve.

13.3 State a padding rule, or a directed-rounding scheme, that is provably
sufficient, as a function of the quantities in 13.1. Do the same for
rational (NURBS) curves, including the homogeneous division, and for
tensor-product surfaces.

*Outcome:* if 13.2 holds, this is a production soundness gap in every
spline enclosure.

### TQ15 — Admissible algebraic forms of the Krawczyk operator

**Claims.**

15.1 Replacing the matrix product Y·𝐉 by the elementwise (Hadamard)
product in I − Y·𝐉 makes test (S) unsound: give F, X, Y where (S) holds but
F has no zero or two zeros in X.

15.2 Classify which of these forms preserve the conclusion "(S) ⇒ unique
zero": (a) m − Y F_m + (I − Y𝐉)(X − m); (b) m − Y F_m + (X − m) −
Y(𝐉(X − m)); (c) m − Y(F_m + 𝐉(X − m)) + (X − m); (d) any of these with
F_m replaced by an enclosure of F over X. For each, prove or refute.
Note: (d) is a known pitfall for the strength of the test, not its
soundness; say which.

15.3 Give a mechanical checklist (properties of the implemented formula)
that a code reviewer can apply to decide whether an implementation computes
an admissible form.

*Outcome:* a cheap audit of the 11 implementations (internal), and the
admissible-form statement the TQ1 core must satisfy.

### TQ18 — What a worklist Krawczyk certifies (new)

**Setting.** Procedure W(F, X₀):

```text
stack := [X₀]
while stack nonempty:
    X := pop(stack)                      # LIFO
    if X has a non-finite or empty axis: return REFUSE
    m := float midpoint of X; if m ∉ X: push both halves of X (widest axis); continue
    if preconditioner Y(m) unavailable: push both halves; continue
    K := K_Y(X)                          # TQ1 operator, IA-D
    if K ⊆ int(X) on every axis: return UNIQUE        # no box is returned
    if K ∩ X = ∅ on some axis: continue               # prune
    push both halves of X, split at the midpoint of the widest axis
        (ties to lowest index); if the widest axis has zero width or cannot be
        split in 𝔽: return REFUSE
return NO_ROOT
```

**Claims.**

18.1 W returns UNIQUE ⇒ F has at least one zero in X₀, and exactly one zero
in some sub-box X* ⊆ X₀ that W does not report. Prove.

18.2 W returning UNIQUE does **not** imply that F has exactly one zero in
X₀. Give a counterexample (n = 1 suffices: F(x) = x² − ¼ on X₀ = [−1, 1]).
Specify the push order you assume, and show the conclusion holds for either
order.

18.3 W returning NO_ROOT ⇒ F has no zero in X₀. Prove, including the
branches that bisect without evaluating K.

18.4 Specify an **exhaustive** variant W* returning the list of all
certified boxes {X*₁ … X*_r} with r = the number of zeros in X₀, or REFUSE.
Prove its postcondition (the boxes are pairwise disjoint, each contains
exactly one zero, and every zero in X₀ lies in some box), given that every
zero of F in X₀ is simple.

*Outcome:* determines whether callers that read UNIQUE as "exactly one zero
in the start box" are sound.
*Internal reference: `truck-evidence/src/num/krawczyk.rs`; consumer
`contact/gff.rs` reads UNIQUE as "exactly one crossing". This is a suspected
production soundness defect, to be confirmed internally with a two-root
fixture.*

---

## Part C — Doctrine question

### TQ4 — Subdivision as search

**Setting.** Doctrine D4: "Float proposes, intervals dispose." Interval
arithmetic appears only as an a-posteriori validator of a candidate, except
that interval subdivision is permitted as a **search** mechanism at exactly
three sites: Tier-2 start-set isolation (the zeros of a scalar function
Ψ_a on a compact lifted leaf-pair domain), fillet-branch isolation, and
self-intersection branch isolation. Procedure W (TQ18) bisects a box until
the Krawczyk test certifies or prunes.

**Claims.**

4.1 Decide whether W, applied to an arbitrary start box, is a validator of
a candidate or a search. Prove your classification against the doctrine's
definitions.

4.2 Give a precondition on the start box under which W is a validator
(e.g. a prior certificate that X₀ contains at most one zero, and a float
candidate inside it). Show that W then terminates without subdividing,
under a stated contraction hypothesis.

*Outcome:* either the doctrine gains a fourth carve-out or W's use is
restricted. No change in lines of code.

---

## Appendix — Impact index (for the commissioning team)

| TQ | Kind | Favourable answer | Unfavourable answer |
|---|---|---|---|
| 1 | simplification | −0.6k to −0.7k; 11 operators → 1 | −0.4k to −0.5k |
| 2 | simplification | −0.2k | −0.1k |
| 3 | simplification | −1.0k to −1.8k; 4 semantics → 1 | −0.3k to −0.5k |
| 4 | doctrine | 0 | 0 |
| 5 | simplification / bug | −30 | latent bug fix |
| 6 | simplification / bug | −1.1k | coincident-face work for CSG; possible bug in the 00 rule |
| 7 | simplification | −0.3k to −0.8k | 0 |
| 8 | soundness | 0 | +0.2k to +0.5k |
| 9 | soundness | 0 | +~10 |
| 10 | invariant | −0.1k to −0.2k | production fix |
| 11 | simplification | −0.5k to −1.0k | 0 |
| 12 | soundness (oracle) | 0 | oracle fix or downgrade |
| 13 | soundness | −40 | +0.1k to +0.3k (production) |
| 14 | simplification / bug | −1.5k to −2.0k | −0.5k; possible misclassification near tangency |
| 15 | soundness | 0 | per-site fix |
| 16 | avoided code | 1.5k to 2.5k not written | 0 |
| 17 | simplification | −0.2k to −0.3k | 0 |
| 18 | soundness | 0 | API change + consumer fixes |

Recommended commissioning order: **TQ18, TQ13, TQ15, TQ6.2, TQ14.2**
(cheap; each may expose a production defect), then **TQ16** (before CSG
Wave 4), then **TQ3, TQ1, TQ14** (largest reductions).
