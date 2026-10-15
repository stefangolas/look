# TOPO-LOCAL Theory — Certified Contact Classification: Theorems T1–T4

> **Historical — program landed or suspended (2026-10-14 markdown audit).** Every packet this doc booked is now DONE or SUSPENDED in `loop/PACKETS.jsonl` (suspended rows are held behind `docs/CSG_REALIZATION_BUILD_SPEC.md`). It is kept because code, tests or scripts cite it. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Companion to `docs/TOPO_LOCAL_SPEC.md`. Proved 2026-09-22. All four
design-class theorems are proved below; T3 and T4 under hypotheses that differ
from the original problem statements. Each proof is paired with the cheapest
certified procedure that realises it; every procedure's cost per leaf is
constant in the number of control points outside the leaf.

| Theorem | Result | Change to the original statement |
|---|---|---|
| T1 Restriction soundness | Proved (Theorem 1.3) | None. Adds an explicit extraction-error bound and outward rounding of the local parameters. |
| T2 Root-certificate inheritance | Proved (Theorem 2.3) | Straddle case gets a positive answer: exactly one root in the union of meeting children, owned by the parent. Requires a derivative (not slope) enclosure. |
| T3 Tiered completeness | Proved (Theorem 3.2) | Holds only with separate budgets, tree-aligned retirement and an order-preserving scheduler (H1–H6). False otherwise (Remarks 3.4–3.6). |
| T4 Tangential-residue classification | Proved (Theorem 4.6) | Premises (i)–(iv) are insufficient; a certified sign of the minimum is added. Injectivity of σ is replaced by well-posedness (W). "rank DS = 3 on Z" is replaced: on every certified class the contact is transversal (Corollary 4.7). |

Section 5 gives the algorithms A1–A5 and LEDGER-2 with their complexity and
determinism guarantees.

## 0. Preliminaries

Surfaces and leaves. F₁: Ω₁ → ℝ³ and F₂: Ω₂ → ℝ³ are tensor-product splines
of bidegree (p, q) with clamped knot vectors. On each knot span F_i is a
polynomial, so F_i is C^∞ inside a span. A leaf L ⊂ Ω₁ × Ω₂ ⊂ ℝ⁴ is a closed
box with projections π_uv(L) and π_st(L). The contact set of L is

Z(L) = { (u,v,s,t) ∈ L : F₁(u,v) = F₂(s,t) }.

Floating point. Arithmetic is IEEE binary64 with round-to-nearest and unit
roundoff u = 2⁻⁵³. For a basic operation ∘ we use the standard model below,
and assume no underflow (otherwise add an absolute term η = 2⁻¹⁰⁷⁴ per
operation).

fl(a ∘ b) = (a ∘ b)(1+δ), |δ| ≤ u, γ_k = ku/(1 − ku).

Directed rounding. RD(x) and RU(x) denote a float below and above the exact
real x. When hardware rounding modes are unavailable, RD is realised by
computing to nearest and stepping one ulp down per operation in the expression
(dually for RU). "Outward-rounded" means every lower endpoint is computed with
RD and every upper endpoint with RU.

Intervals. A box is X = [x̲, x̄] ⊂ ℝⁿ. We write mid X, w(X) = x̄ − x̲, int X for
the interior, and hull S for the smallest box containing S. An interval
extension f of a function f satisfies f(X) ⊇ {f(x) : x ∈ X} for every box X
(the fundamental theorem of interval arithmetic under outward rounding). An
interval matrix A contains every real matrix whose entries lie in the
corresponding intervals.

Bernstein form. On a box R = [a,b] × [c,d] a polynomial of bidegree (p, q) has
a unique representation

F(x,y) = Σ_{k=0..p} Σ_{l=0..q} β_{kl} B^p_k((x−a)/(b−a)) B^q_l((y−c)/(d−c)),

and F(R) ⊆ conv{β_kl} because the basis functions are non-negative and sum to
one (the convex-hull property).

Landed results used. Lemma 7 (cover), the localized-function theorem of
TOPO-LOCAL (F_R equals F on R), and the Krawczyk-4 existence and uniqueness
certificate `certify_square4`.

**Codebase adaptation (normative, from the spec §1):** the landed
representation has no knot vectors — each surface is a set of knot-free
unit-square tensor-Bernstein patches (one per carrier face), so every patch is
already "single-span"; the extraction E below is a two-sided de Casteljau
re-parameterization from the patch's own coefficients onto the leaf sub-box,
and the extraction-error bound is stated kernel-parametrically as
ε = ((1+η)^d − 1)·M with η recorded from the actual restrict kernel
(`TensorNet3::restrict`), per the spec's Phase A audits.

## 1. T1 — Restriction soundness

The localized evaluation encloses the true range with an explicit,
depth-independent error radius ε = γ₆₍ₚ₊q₎ · M, so ULP drift between local and
global evaluation is harmless.

### 1.1 Setting

Fix one surface F and one knot span S = [t_i, t_{i+1}] × [s_j, s_{j+1}]. Let
β^S be float approximations of the Bernstein coefficients of F on S, with
|β^S − β^S_exact| ≤ ε₀ componentwise. (Computing β^S once per span in interval
arithmetic and taking ε₀ as the largest radius is sound and amortised over
every leaf in the span.) Let R = [a,b] × [c,d] ⊆ S be the leaf projection, and
M = max |β^S_exact| per coordinate, bounded above by max|β^S| + ε₀.

Definition 1.1 (outward local parameters). In the x-direction let
h = t_{i+1} − t_i and compute

τ₀ = max(0, RD((a − t_i)/h)), ρ = min(1, RU((RU((b−t_i)/h) − τ₀)/(1−τ₀))).

These are floats. The real interval they describe is [a', b'] with
a' = t_i + τ₀h and b' = a' + ρ(1 − τ₀)h. By the rounding directions a' ≤ a and
b' ≥ b. The y-direction is identical, giving R' = [a',b'] × [c',d'] with
R ⊆ R' ⊆ S.

Extraction E. In each direction: one de Casteljau pass at τ₀ keeping the right
part, then one pass at ρ keeping the left part. Each step computes
ω = fl(1 − τ) and fl(fl(ω·x) + fl(τ·y)). The x-direction is applied to each of
the q + 1 rows, then the y-direction to each of the p + 1 columns. Let b̃_kl be
the output and β_kl the exact Bernstein coefficients of F on R' (exact de
Casteljau with the same float parameters).

### 1.2 Error of extraction

Lemma 1.2. Let one de Casteljau pass of degree n run on inputs whose exact
values are bounded by M and whose float values carry error at most e_in. Every
output coefficient satisfies

|ĉ − c| ≤ (1+γ_{3n}) e_in + γ_{3n} M.

Proof. Let e^{(r)} be the maximal error after level r, and let x, y be exact
level-(r−1) values with computed x̂, ŷ. Exact values are convex combinations of
the inputs, so |x|, |y| ≤ M. With |δ_i| ≤ u, the computed value is

ĉ = (1−τ)x̂(1+δ₀)(1+δ₁)(1+δ₃) + τŷ(1+δ₂)(1+δ₃) = (1−τ)x̂(1+θ₃) + τŷ(1+θ₂),

with |θ₃| ≤ γ₃ and |θ₂| ≤ γ₂ (Higham, Lemma 3.1). Subtracting
c = (1−τ)x + τy and using |x̂| ≤ M + e^{(r−1)}:

e^{(r)} ≤ e^{(r−1)} + γ₃(M + e^{(r−1)}) = (1+γ₃) e^{(r−1)} + γ₃ M.

Unrolling n levels gives e^{(n)} ≤ (1+γ₃)ⁿ e_in + ((1+γ₃)ⁿ − 1)M. Since
(1+γ_j)(1+γ_k) ≤ 1 + γ_{j+k} (Higham, Lemma 3.3), (1+γ₃)ⁿ ≤ 1 + γ₃ₙ. Outputs
taken at an earlier level r ≤ n satisfy the same bound. ∎

Corollary. Two passes in x (degree p) and two in y (degree q), each with exact
values bounded by M, give

|b̃_kl − β_kl| ≤ ε := (1+γ_{6(p+q)}) ε₀ + γ_{6(p+q)} M.

The bound does not depend on the size or depth of R.

### 1.3 Theorem

Theorem 1.3 (T1). For each coordinate of F,

range(F;R) = range(F_R;R) ⊆ [ RD(min_kl b̃_kl − ε), RU(max_kl b̃_kl + ε) ].

Proof. The equality is the localized-function theorem (TOPO-LOCAL). Then
range(F_R; R) ⊆ range(F; R') because R ⊆ R' ⊆ S and F_R = F on S. The
convex-hull property gives range(F; R') ⊆ [min β, max β]. Finally
min β ≥ min b̃ − ε and max β ≤ max b̃ + ε by the Corollary, and outward
rounding preserves the inclusion. ∎

Corollary 1.4 (derivative hulls). Treat each coefficient as the interval
[b̃_kl − ε, b̃_kl + ε] (outward). The interval evaluations below, with outward
rounding and a lower bound RD(b' − a') for the denominator, enclose the ranges
over R of ∂ₓF, ∂²ₓF and ∂ₓ∂ᵧF respectively (hull over k, l):

p(β_{k+1,l} − β_{kl})/(b'−a'),
p(p−1)(β_{k+2,l} − 2β_{k+1,l} + β_{kl})/(b'−a')²,
pq ΔₓΔᵧβ_{kl}/((b'−a')(d'−c')).

Proof. These are the exact Bernstein coefficients of the derivatives of F on
R' (differentiation of the Bernstein form and the chain rule for the affine
reparametrisation). Each β lies in its interval, so by inclusion isotonicity
each exact derivative coefficient lies in its computed interval. The
convex-hull property and R ⊆ R' finish the proof. ∎

The added radii are 2pε/(b'−a'), 4p(p−1)ε/(b'−a')² and
4pqε/((b'−a')(d'−c')). The 1/h² growth is why extraction must be direct
(Remark 1.5, second bullet): the Hessian certificate in T4 needs this radius
small.

### 1.4 Remarks for implementation

Remark 1.5.
- Midpoint-radius storage. Store float coefficients plus one scalar ε per
  patch coordinate. Loops stay plain float and vectorise; memory halves
  relative to interval coefficients.
- Direct extraction. Extract every leaf from the span coefficients, never by
  repeated halving of the parent. The cost is the same
  O((p+1)(q+1)(p+q)) flops, but halving accumulates error linearly in depth
  while ε above is depth-independent.
- Common anchor. Translate both surfaces by one float point c (fold the
  translation error into ε₀). M then measures span size rather than
  coordinate magnitude, typically tightening ε by several orders of
  magnitude.
- ULP drift. Global and localized evaluations may differ in the last bits;
  Theorem 1.3 shows both enclose the same exact range, so certificates built
  on either are sound.

## 2. T2 — Root-certificate inheritance

A Krawczyk certificate on a parent box decides every child box with at most 8
float comparisons and no further Krawczyk calls, and the undecided (straddle)
case still certifies exactly one root in the union of the children it meets.

### 2.1 The Krawczyk facts used

Let S: D ⊆ ℝⁿ → ℝⁿ be C¹ and X ⊆ D a non-degenerate box. Let m ∈ X be a float
point, Y a real n×n matrix, and D an interval matrix with DS(x) ∈ D for every
x ∈ X. The Krawczyk operator, evaluated with outward rounding and S(m)
replaced by an interval enclosure, is

K(X) = m − Y S(m) + (I − YD)(X − m).

Lemma 2.1. (a) Every zero of S in X lies in K(X). (b) If K(X) ⊆ int X, then Y
and every J ∈ D are non-singular, and S has exactly one zero in X.

Proof. (a) Let S(x) = 0 with x ∈ X. For each row i the mean value theorem
gives ξ_i on the segment [m, x] ⊆ X with
S_i(x) − S_i(m) = ∇S_i(ξ_i)(x − m), because X is convex. The matrix J with
rows ∇S_i(ξ_i) lies in D. From S(x) = 0 we get −Y S(m) = YJ(x − m), hence

x = m − Y S(m) + (I − YJ)(x − m) ∈ K(X)

by inclusion isotonicity.

(b) Put Z = I − YD and r = rad X > 0. For an interval a and interval b,
rad(ab) ≥ mag(a)·rad(b), so rad K(X) ≥ |Z| r componentwise, where |Z| is the
entrywise magnitude. Containment in the interior gives rad K(X) < r
componentwise. Hence |Z| r < r with r > 0, and the Perron–Frobenius theorem
gives ρ(|Z|) < 1. For every J ∈ D, ρ(I − YJ) ≤ ρ(|I − YJ|) ≤ ρ(|Z|) < 1, so
YJ is non-singular, and so are Y and J.

Existence: g(x) = x − Y S(x) maps X into K(X) ⊆ X by the same row-wise
mean-value argument as in (a) (with J depending on x). Brouwer's theorem gives
a fixed point, which is a zero of S since Y is non-singular.

Uniqueness: if x, y ∈ X are zeros, the row-wise mean value theorem on
[x, y] ⊆ X gives J ∈ D with 0 = S(x) − S(y) = J(x − y). J is non-singular, so
x = y. ∎

Remark 2.2 (slopes). If D is a slope enclosure at m (S(x) − S(m) = A(x − m)
with A ∈ D) rather than a derivative enclosure over X, part (a) and existence
still hold, but the uniqueness argument fails because it needs a matrix for
pairs not involving m. Uniqueness inheritance below therefore requires a
derivative enclosure.

### 2.2 Theorem

Theorem 2.3 (T2). Suppose K(X) ⊆ int X, let r be the unique zero of S in X,
and let R = K(X) ∩ X (outward). Let Y ⊆ X be a closed box.

1. If R ⊆ Y, S has exactly one zero in Y.
2. If R ∩ Y = ∅, S has no zero in Y.
3. Otherwise S has at most one zero in Y, and it is r.
4. Let Y₁, …, Y_N ⊆ X be closed boxes covering X. Then S has exactly one zero
   in the union of the Y_j that meet R, and none in any Y_j disjoint from R.

Proof. Zeros in Y are zeros in X, so they form a subset of {r}. By
Lemma 2.1(a), r ∈ R. Case 1: r ∈ R ⊆ Y. Case 2: r ∈ R and R ∩ Y = ∅, so
r ∉ Y. Case 3 is the subset statement. Case 4: r ∈ X is in some Y_j, which
meets R because r ∈ R; any Y_j containing r therefore meets R, and the union
contains r and no other zero. ∎

No Krawczyk evaluation on Y and no derivative enclosure over Y is needed.

### 2.3 Resolving straddles

Lemma 2.4. Under the hypotheses of Theorem 2.3 define X₀ = X and
X_{k+1} = K(X_k) ∩ X_k, where each step may reuse D (valid because
X_k ⊆ X) or recompute it over X_k. Then r ∈ X_k for every k.

Proof. Induction with Lemma 2.1(a) on X_k. ∎

With D recomputed and Y_k = (mid D_k)⁻¹, widths contract quadratically (Moore
1977; Neumaier 1990, §5.2). In practice one or two steps decide a straddle. If
r lies exactly on a shared face (common in symmetric models), no number of
steps decides it, which is why the ownership rule falls back to
Theorem 2.3(4).

Definition 2.5 (ownership rule). After at most k_max = 2 refinement steps (a
structural, deterministic bound):

- If case 1 holds for exactly one child, that child owns the root.
- If case 2 holds for a child, that child receives a certified absence.
- Otherwise the root is parent-owned, attached to the set of children meeting
  R.

Proposition 2.6. Under Definition 2.5 the ledger records each zero of S in X
exactly once.

Proof. Case 1 cannot hold for two children unless R lies in their shared face;
the rule then parent-owns it. Parent ownership is exact by Theorem 2.3(4), and
children in case 2 contain no zero. ∎

### 2.4 Conditions on certify_square4

The proofs above hold for the landed certificate only if the code satisfies
all of the following. Each is a line-level check.

- C1. D encloses DS over all of X (Remark 2.2).
- C2. Containment is tested against int X (strict on both endpoints of every
  coordinate).
- C3. S(m) is evaluated as an outward-rounded interval; m is a float point
  inside X.
- C4. The certificate stores R = K(X) ∩ X, not only X. Storing X is sound but
  makes case 3 far more frequent.
- C5. X is non-degenerate (rad X > 0 in every coordinate), as used in
  Lemma 2.1(b).

Cost. Cases 1 and 2 cost 2n = 8 float comparisons per child. Straddles cost at
most k_max Krawczyk evaluations.

## 3. T3 — Tiered completeness

The tiered solver certifies everything the old solver certifies, provided the
new tiers have their own budgets, retire only whole tree nodes, and the
dovetail processes nodes in a fixed depth-major order. Each of these
conditions is necessary (Remarks 3.4–3.6).

### 3.1 Model

Definition 3.1.

- Tree. 𝒯 is the canonical subdivision tree of the domain. Each node N is a
  closed box and its children cover it. ≺ is a strict total order on 𝒯 that
  is depth-major: depth(M) < depth(N) implies M ≺ N (for example (depth,
  Morton index)).
- Node processing. Φ(N) returns one of Empty (certified Z ∩ N = ∅), Topo(τ)
  (a certified description τ of Z ∩ N) or Split (children become live), at a
  cost c(N) > 0.
- Reachable set. 𝒜 is the set of nodes all of whose proper ancestors returned
  Split.
- Dovetail(B). Process the nodes of 𝒜 in ≺ order and stop before the first
  node whose cumulative cost would exceed B. Because ≺ is depth-major, every
  node of depth d + 1 becomes live while depth d is processed, so this is
  well defined. The processed set is the longest ≺-initial segment I of 𝒜
  with total cost at most B. Nodes left live are DNF.
- Certified region. Γ is the union of processed nodes with verdict Empty or
  Topo, together with their descriptions.
- Old solver. O = Dovetail(B) on 𝒯, giving 𝒜_old, I_old and Γ_old.
- New solver. Tier 1 runs FIRST-1 on each leaf of the leaf cover with its own
  budget β. Tier 2 retires nodes per LEDGER-2 (E for NoCurve, T for
  TraceReady with a Complete ledger). Tier 3 is Dovetail(B) in which a node
  contained in a retired node is never processed. Tier 4 runs TOPO-6 on
  nodes: a success certificate retires the node, a refusal only labels it.
  The final verdict at a point takes precedence certified > refused > DNF.

### 3.2 Hypotheses

- H1 (locality). Φ(N) and c(N) depend only on N, the input surfaces and the
  Φ-certificates of N's ancestors. Tier 1 and tier 4 outputs are used only
  for retirement, never as inputs to Φ.
- H2 (alignment). Every retired set is a node of 𝒯.
- H3 (order). The dovetail is Dovetail(B) of Definition 3.1: ≺-ordered and
  depth-major.
- H4 (separate budgets). Tier 1 and tier 4 costs are not charged to B.
- H5 (soundness). Every certificate from Φ, FIRST-1 and TOPO-6 is a correct
  description of Z within its box.
- H6 (retirement discipline). A node is retired only when its certificate is
  complete for Z ∩ N including boundary incidences (LEDGER-2:
  ParityComplete ∧ CoverageComplete). A refusal never retires.

### 3.3 Theorem

Theorem 3.2 (T3). Under H1–H6:

1. Γ_new ⊇ Γ_old.
2. On Γ_old ∩ Γ_new both solvers describe the same set Z ∩ Γ_old.
3. Every point whose final verdict is a typed refusal lies outside Γ_old.
4. If Φ, FIRST-1 and TOPO-6 are pure functions and results are merged in ≺
   order, the output is independent of thread scheduling.

Proof. Call a node covered if it is contained in some retired node.

Step 1: verdicts agree off covered nodes. By induction on depth, every
uncovered node N ∈ 𝒜_old lies in 𝒜_new and receives the same verdict and cost.
For the root this is H1. For N of depth d + 1, its proper ancestors contain N
and are therefore uncovered. By induction they lie in 𝒜_new with the same
verdicts, all Split, so N ∈ 𝒜_new, and H1 gives the same verdict and cost.
Conversely every node of 𝒜_new is an uncovered node of 𝒜_old.

Step 2: the new dovetail reaches every uncovered node of I_old. Let N ∈ I_old
be uncovered. The nodes the new dovetail processes before N are the nodes of
𝒜_new that precede N in ≺. By Step 1 they are a subset of the nodes of 𝒜_old
preceding N, with identical costs. Hence N's cumulative cost in the new run is
at most its cumulative cost in the old run, which is at most B. By H4 the
whole of B is available, so N is processed, with the same verdict by Step 1.

Step 3: part 1. Let x ∈ Γ_old, certified at N ∈ I_old. If N is covered by a
retired node P, then x ∈ P ⊆ Γ_new. Otherwise Step 2 gives the same
certificate at N in the new run.

Part 2 follows from H5: two correct descriptions of the same set describe the
same set.

Part 3. By H6 a refused node is not retired, so the dovetail still runs on it.
A point of Γ_old is certified in the new run by part 1, and certified takes
precedence over refused.

Part 4. Under the stated conditions every verdict, every cost and the order of
every budget check are functions of the input alone. ∎

Corollary 3.3 (cost). The dovetail work of the new solver is the cost of the
uncovered nodes of I_old plus any uncovered nodes of 𝒜_new that fit in the
budget freed by retirement. The total cost is at most that plus the tier
budgets Σ β(L) and the TOPO-6 costs.

### 3.4 Necessity of the hypotheses

Remark 3.4 (H4). Suppose tier 1 is charged to B. Take an input on which every
leaf ends FirstOrderUnresolved, so nothing retires and 𝒜_new = 𝒜_old. The
dovetail then has budget B − Σβ(L) < B and processes a strictly shorter
initial segment. If the last node of I_old is certified, its points are lost,
so Γ_new ⊉ Γ_old.

Remark 3.5 (H2). Suppose a retired region P is not a node of 𝒯. Some old node
N meets P without being contained in it. The new solver must cover N ∖ P by
boxes outside 𝒯, whose Φ-verdicts are unrelated to Φ(N). For example, N may be
certified Empty at cost c(N) while a remainder box touches a tangency on its
boundary and never certifies. Monotonicity then fails.

Remark 3.6 (H1). Feeding tier-1 certificates (for example inherited root
enclosures) into Φ is safe if Φ is monotone: with a superset of sound ancestor
certificates it returns a verdict at least as strong at no greater cost. The
proof then goes through with "same verdict" replaced by "at least as strong"
and "same cost" by "no greater cost". This must be checked for Φ; it is not
automatic.

Remark 3.7 (H3 under parallelism). A work-stealing dovetail violates H3. The
deterministic form processes each ≺-chunk (for example one depth level, or a
fixed-size run of it) in parallel, since Φ is pure, then commits results and
budget checks in ≺ order. The price is one barrier per chunk.

## 4. T4 — Tangential-residue classification

On a leaf where the frame problem is well posed and the height function q is
strongly convex, the contact set is Absent, one CertifiedOval, or k ≤ 4
CertifiedBranches whose endpoint pairing is read off the boundary sign
pattern. The decision needs a constant number of point evaluations of q and
one Hessian hull. On every certified class the contact is transversal; exact
tangency is the one case refused.

### 4.1 Frame and well-posedness

Assume the leaf L is single-span for both surfaces (A1), so F₁ is smooth on
B = π_uv(L) and F₂ on Q = π_st(L). Both surfaces are regular (rank DF_i = 2).
Fix a unit vector n̄, complete it to an orthonormal frame (e₁, e₂, n̄), and let
P be the 2 × 3 matrix with rows e₁ᵀ, e₂ᵀ. Define

Φ(z,w) = P(F₂(z) − F₁(w)), z ∈ Q, w ∈ B.

Definition 4.1 (condition W). Let ẑ ∈ Q be a float point, Y a real 2 × 2
matrix and A ⊇ {P DF₂(z) : z ∈ Q}. Condition W holds if

K_par(Q) = ẑ − Y Φ(ẑ, B) + (I − YA)(Q − ẑ) ⊆ int Q,

where Φ(ẑ, B) is an outward enclosure over all w ∈ B. Put Σ = K_par(Q) ∩ Q.

Lemma 4.2. Under W: for each w ∈ B there is exactly one σ(w) ∈ Q with
Φ(σ(w), w) = 0; σ(w) ∈ Σ ⊆ int Q; A(z) = P DF₂(z) is non-singular for every
z ∈ Q; and σ is smooth on B.

Proof. Fix w. The Krawczyk operator of z ↦ Φ(z, w) on Q uses the same A and
satisfies K_w(Q) ⊆ K_par(Q) ⊆ int Q. Lemma 2.1 gives a unique zero in Q,
non-singularity of every matrix in A, and membership of the zero in
K_w(Q) ⊆ Σ. Since ∂_zΦ = A(z) is non-singular, the implicit function theorem
gives a smooth local solution near each (σ(w₀), w₀). That solution stays in
int Q near w₀ and coincides with σ by uniqueness, so σ is smooth. ∎

Lemma 4.3 (reduction). Under W, with q(w) = n̄ · (F₁(w) − F₂(σ(w))),

Z(L) = { (w, σ(w)) : w ∈ B, q(w) = 0 },

the map w ↦ (w, σ(w)) is a homeomorphism from q⁻¹(0) ∩ B onto Z(L), and Z(L)
has no point on the st-faces of L.

Proof. If q(w) = 0 then F₁(w) − F₂(σ(w)) has zero components along e₁, e₂ and
n̄, so it vanishes, and (w, σ(w)) ∈ B × Q = L. Conversely, if (w, z) ∈ Z(L)
then Φ(z, w) = 0 with z ∈ Q, so z = σ(w) by uniqueness and q(w) = 0. The graph
map is continuous with continuous inverse (projection). Finally
σ(w) ∈ int Q. ∎

Remark. W replaces premise (ii). Injectivity of σ is never used; what is
needed is uniqueness of σ(w) for each w and Σ ⊆ int Q, which W supplies in one
parametric Krawczyk evaluation. If W fails, swap the roles of the surfaces
once; if it fails again, refuse with FrameDegenerate.

### 4.2 Derivative identities

Lemma 4.4. Under W, fix w ∈ B, let z = σ(w) and A = P DF₂(z), and define

νᵀ = n̄ᵀ − n̄ᵀ DF₂(z) A⁻¹ P.

Then:

1. νᵀ DF₂(z) = 0 and ν · n̄ = 1.
2. F₁(w) − F₂(σ(w)) = q(w) n̄.
3. Dσ(w) = A⁻¹ P DF₁(w).
4. ∇q(w) = DF₁(w)ᵀ ν.
5. For i, j ∈ {1, 2}, with no D²σ term:

∂ᵢ∂ⱼq(w) = ν·∂ᵢ∂ⱼF₁(w) − Σ_{k,l=1..2} (ν·∂ₖ∂ₗF₂(z)) (Dσ)_{ki} (Dσ)_{lj}.

Proof. (1) νᵀDF₂ = n̄ᵀDF₂ − n̄ᵀDF₂A⁻¹A = 0, and ν · n̄ = 1 because P n̄ = 0.
(2) The e₁ and e₂ components vanish since Φ = 0, and the n̄ component is q.
(3) Differentiate Φ(σ(w), w) = 0: A Dσ − P DF₁ = 0. (4) Differentiate (2):
DF₁ − DF₂ Dσ = n̄ ∇qᵀ. Multiply on the left by νᵀ and use (1). (5) Differentiate
(2) twice:

∂ᵢ∂ⱼF₁ − Σ_{k,l} ∂ₖ∂ₗF₂ (Dσ)_{ki}(Dσ)_{lj} − Σ_k ∂ₖF₂ ∂ᵢ∂ⱼσ_k = n̄ ∂ᵢ∂ⱼq.

Take the dot product with ν. The last term on the left vanishes by (1), and
ν · n̄ = 1. ∎

Geometrically ν is the normal of surface 2 scaled so that ν · n̄ = 1, and D²q
is the difference of the two second fundamental forms pulled back to the
chart.

Enclosures. Take J₁ ⊇ DF₁(B), H₁ ⊇ D²F₁(B), J₂ ⊇ DF₂(Σ) and H₂ ⊇ D²F₂(Σ)
from Corollary 1.4. Evaluating (3)–(5) in interval arithmetic, with an outward
enclosure of A⁻¹ over A = PJ₂, encloses Dσ, ∇q and D²q over B by inclusion
isotonicity. The (1,2) entry is computed once from the symmetric formula (5),
so the Hessian enclosure is a symmetric interval matrix.

Lemma 4.5 (eigenvalue bound). Let H = [a b; b c] be a symmetric 2 × 2 interval
matrix and

m = RD(½(a̲ + c̲ − √((a̲ − c̲)² + 4 mag(b)²))).

Every symmetric H ∈ H has λ_min(H) ≥ m.

Proof. λ_min = (a + c)/2 − √(((a − c)/2)² + b²). Its partial derivative in a
is ½ − (a − c)/(4√(…)) ≥ 0 because |a − c|/2 ≤ √(…), and likewise in c; it
decreases in |b|. The minimum over the box is therefore at a = a̲, c = c̲,
|b| = mag b. ∎

If instead the enclosure certifies D²q ⪯ −mI, apply everything below to −q,
whose zero set is the same. This covers both orientations of n̄ at no cost.

### 4.3 The classification theorem

Theorem 4.6 (T4). Let B ⊂ ℝ² be a compact box with non-empty interior,
q ∈ C²(B), and D²q(w) ⪰ mI on B with m > 0. Let 𝒵 = q⁻¹(0) ∩ B. Exactly one
of the following holds.

- (A) q < 0 at the four vertices. Then q < 0 on B and 𝒵 = ∅.
- (B) q > 0 on ∂B. Let w* be the unique minimiser of q on B.
  - (B1) If q(w*) > 0, then 𝒵 = ∅.
  - (B2) If q(w*) < 0, then 𝒵 ⊂ int B is a C² simple closed curve bounding the
    open convex set {q < 0}, and ∇q ≠ 0 on 𝒵.
  - (B3) If q(w*) = 0, then 𝒵 = {w*} and ∇q(w*) = 0.
- (C) q has 2k ≥ 2 zeros on ∂B, none at a vertex, and changes sign along ∂B at
  each. Then:
  - (C1) k ≤ 4 and ∇q ≠ 0 on 𝒵.
  - (C2) 𝒵 is a disjoint union of k embedded C² arcs, each meeting ∂B exactly
    at its two endpoints, transversally.
  - (C3) Let P₁, …, P_k be the maximal open arcs of ∂B on which q > 0. Each
    arc of 𝒵 has as endpoints the two endpoints of exactly one P_j, and this
    is a bijection.
  - (C4) B ∖ 𝒵 has k + 1 components: the convex set {q < 0} and, for each arc
    γ_i, the region between γ_i and its P_i, on which q > 0.
- (D) Otherwise: q has a zero at a vertex, or a zero on ∂B without a sign
  change.

Convexity facts. For w, w′ ∈ B:

- (F1) t ↦ q(w + t(w′ − w)) has second derivative at least m|w′ − w|², so q is
  strictly convex along segments.
- (F2) q(x) ≥ q(w) + ∇q(w) · (x − w) + (m/2)|x − w|² for all x ∈ B (Taylor
  with integral remainder along [w, x] ⊆ B).
- (F3) If ∇q(w) = 0 then w is the unique minimiser of q on B (from F2).
- (F4) max_B q is attained at a vertex (Jensen, since B is the convex hull of
  its vertices).
- (F5) {q < 0} is convex.
- (F6) q has at most two zeros on each edge, and at a zero where it changes
  sign along the edge its edge-directional derivative is non-zero. (If the
  derivative were zero, that point would minimise q on the edge with value 0,
  so q ≥ 0 there and no sign change occurs.)

Exhaustiveness. If q has no zero on ∂B, it has constant sign on the connected
set ∂B, giving (A) or (B); by F4 a negative boundary is the same as negative
vertices. If it has zeros, they are finitely many by F6, and the sign-change
condition separates (C) from (D).

Proof of (A). F4.

Proof of (B). The minimiser exists by compactness and is unique by F1. (B1) is
immediate. (B3): q ≥ 0 with equality only at w*; w* ∈ int B because q > 0 on
∂B, so ∇q(w*) = 0.

(B2): Let K = {w ∈ B : q(w) < 0}. Its closure lies in {q ≤ 0}, which misses
∂B, so K ⊂ int B is a bounded, open, convex (F5) set containing w*. If w ∈ 𝒵
then ∇q(w) ≠ 0 (otherwise w is the minimiser by F3 and q(w) = q(w*) < 0), so
points w − t∇q(w) with small t > 0 lie in K, and w ∈ ∂K. Conversely every
point of ∂K has q = 0 by continuity. Hence 𝒵 = ∂K. For each unit vector θ,
φ(t) = q(w* + tθ) is strictly convex with φ(0) < 0 and φ > 0 where the ray
leaves B, so it has exactly one zero r(θ) > 0 (a second zero t₂ > t₁ would
force φ(t₁) < 0 by convexity between 0 and t₂). At that zero
φ′(r) ≥ (φ(r) − φ(0))/r > 0, so r(θ) is continuous by the implicit function
theorem. The map θ ↦ w* + r(θ)θ is a continuous bijection from S¹ onto 𝒵,
hence a homeomorphism. 𝒵 is C² by the implicit function theorem since
∇q ≠ 0 on it. ∎(B)

Proof of (C). Negative boundary values exist, so min_B q < 0.

(C1): F6 gives at most 8 boundary zeros. If ∇q(w) = 0 then w is the minimiser
(F3) with q(w) < 0, so w ∉ 𝒵.

(C2): At w ∈ 𝒵 ∩ int B, ∇q(w) ≠ 0 and the implicit function theorem makes 𝒵
an embedded C² curve near w. At a boundary zero x in the relative interior of
an edge with direction e, ∂_e q(x) ≠ 0 by F6, so near x the set 𝒵 is a C²
graph over the inward normal coordinate, meeting the edge transversally at x
only. Hence 𝒵 is a compact C² 1-manifold with boundary 𝒵 ∩ ∂B. By the
classification of compact 1-manifolds (Milnor 1965, Appendix) it is a finite
disjoint union of circles and arcs, and the arc endpoints are exactly the 2k
boundary zeros. So there are k arcs.

No circles: suppose a circle γ ⊂ 𝒵. It lies in int B and bounds an open disc
D ⊂ int B (Jordan curve theorem). For x ∈ D, a line through x meets γ at
points y₁, y₂ on opposite sides of x, and [y₁, y₂] ⊆ B. Strict convexity with
q(y₁) = q(y₂) = 0 gives q(x) < 0, so q < 0 on D. Take b ∈ ∂B with q(b) < 0 and
x ∈ D. By F5 the segment [x, b] lies in {q < 0}. But b ∉ D̄, so the segment
meets γ, where q = 0. Contradiction.

(C3) and (C4): Let γ be an arc of 𝒵. Its endpoints split ∂B into open arcs α
and α′, and B ∖ γ has exactly two components W and W′ whose closures meet ∂B
in ᾱ and ᾱ′ respectively (Jordan curve theorem applied to γ ∪ α and γ ∪ α′).
The set N = {q < 0} is connected (F5) and disjoint from γ, so it lies in one
component, say W′.

Then q > 0 on W. A point of W with q < 0 would lie in N ⊂ W′. A point w of W
with q(w) = 0 would lie on another arc or be a boundary sign change; either
way points with q < 0 lie arbitrarily close to w inside W, which is again
impossible. Hence W contains no other arc, q > 0 on α, and α is a maximal
positive arc whose endpoints are those of γ.

The assignment γ ↦ α is injective because distinct arcs are disjoint and so
have distinct endpoints. With 2k sign changes alternating around the circle
∂B there are exactly k maximal positive arcs, so the assignment is a
bijection. This is (C3).

For (C4), take w with q(w) > 0 and n₀ ∈ N. Along [w, n₀] q is strictly convex,
positive at w and negative at n₀, so it has exactly one zero y, lying on some
arc γ_i, and it is decreasing there. The segment therefore crosses γ_i
transversally at y, from the side not containing N to the side containing N.
So w lies in W_i, the region cut off by γ_i. Hence {q > 0} is the union of the
W_i. Two regions W_i and W_j with i ≠ j cannot meet: W_i is connected and
misses 𝒵, so it lies in one component of B ∖ γ_j; meeting W_j would give
W_i ⊆ W_j and, symmetrically, W_j ⊆ W_i, forcing α_i = α_j. Together with the
connected set N this gives k + 1 components. ∎(C)

Corollary 4.7 (transversality). Assume W, regular surfaces and D²q ⪰ mI on B.
At a contact point (w, σ(w)) the two surfaces are tangent if and only if
∇q(w) = 0. Consequently the contact is transversal at every point of Z(L) in
cases (B2) and (C), and tangency occurs only in case (B3), at a single point.

Proof. By Lemma 4.4, DF₁ − DF₂Dσ = n̄∇qᵀ. Since A = P DF₂ is non-singular, P
is injective on the tangent plane T₂ of surface 2, so n̄ ∉ T₂. If the tangent
planes coincide, the left-hand side has columns in T₂ and the right-hand side
columns parallel to n̄, so both vanish and ∇q = 0. Conversely, if ∇q = 0 then
DF₁ = DF₂Dσ, so the image of DF₁ (a plane, by regularity) lies in T₂, and the
planes coincide. The rest is Theorem 4.6 (C1), (B2) and (B3). ∎

Consequence for P5. The premise "rank DS = 3 on Z" (the surfaces share a
tangent plane along Z) cannot hold on any certified class. The class decided
by T4 is near-tangential contact: transversal, but at angles small enough that
the first-order device fails. Exact tangency is case (B3), where q(w*) = 0
cannot be certified by enclosures, so it becomes the typed refusal
DegenerateMinimum. Indefinite Hessians (hyperbolic tangency) lie outside the
class and are refused as IndefiniteHessian.

### 4.4 Deciding the cases with certified arithmetic

Theorem 4.6 needs the sign of q at vertices, the sign pattern on each edge,
and in case (B) the sign of min q. The following lemmas decide these from
point evaluations.

Lemma 4.8 (strong-convexity lower bound). For any w₀ ∈ B with g = ∇q(w₀), and
c = w₀ − g/m,

min_B q ≥ q(w₀) + (m/2) dist(c, B)² − |g|²/(2m),
dist(c,B)² = Σ_{i=1..2} max(0, B̲_i − c_i, c_i − B̄_i)².

Also min_B q ≤ q(w₀).

Proof. By F2, q(x) ≥ q(w₀) + g · (x − w₀) + (m/2)|x − w₀|² =
q(w₀) + (m/2)|x − c|² − |g|²/(2m). Minimise over x ∈ B. The bound holds for
any m not exceeding the true smallest eigenvalue, so the certified m of
Lemma 4.5 may be used. With interval enclosures of q(w₀) and g, take the lower
end of q(w₀), the lower bound of each distance term (using the upper end of
c_i against the lower box edge and vice versa) and the upper end of
|g|². ∎

Lemma 4.9 (edges). On an edge from vertex v in unit direction e with length
ℓ, let h(t) = q(v + te), so h″ ≥ m.

- If h(0) < 0 and h(ℓ) < 0, then h < 0 on the edge.
- If h(0) and h(ℓ) have opposite signs, h has exactly one zero, and it is a
  sign change.
- If h(0) > 0 and h(ℓ) > 0, h has zero or two zeros, both sign changes when
  two. Lemma 4.8 in one dimension, from t₀ = 0 or t₀ = ℓ with
  h′(t₀) = ∇q · e taken from the vertex gradients, certifies zero zeros if its
  bound is positive. A point with h < 0 certifies two.

Proof. Convexity of h and F6. ∎

Lemma 4.10 (interior minimum, case B). Let w₀, w₁, … ∈ B be any iterates, for
example projected Newton steps. If some bound of Lemma 4.8 is positive, (B1)
holds. If some q(w_j) < 0, (B2) holds. The gap between the two bounds at w_j is
at most |∇q(w_j)|²/(2m), which Newton's method squares at every step near w*,
so the decision takes one or two steps unless q(w*) is within rounding of
zero.

Proof. Lemma 4.8 and Theorem 4.6 (B). ∎

Point evaluation. To enclose q(w) and ∇q(w) at a float w: run Newton on
z ↦ Φ(z, w) from mid Σ (two or three steps), certify a small box Z_w by the
point Krawczyk test with ε-inflation, and evaluate n̄ · (F₁(w) − F₂(Z_w)) in
mean-value form and DF₁(w)ᵀν(Z_w). The zero in Z_w is σ(w) because Z_w ⊆ Q and
the zero in Q is unique (Lemma 4.2).

Theorem 4.11 (correctness of TOPO-6). The procedure A5 of Section 5 returns
Absent, CertifiedOval or CertifiedBranch(k, pairing) only when Z(L) is,
respectively, empty, a C² simple closed curve in the interior of L, or k
disjoint C² arcs with the stated endpoints; in every other case it returns a
typed refusal. It uses at most 24 point evaluations of q.

Proof. Each positive verdict is issued only after the hypotheses of the
corresponding case of Theorem 4.6 are certified by Lemmas 4.5 and 4.8–4.10,
and Lemma 4.3 transfers the conclusion from q⁻¹(0) ∩ B to Z(L). The evaluation
count is 4 vertices, at most 4 per edge over 4 edges, and at most 4 interior
iterates. ∎

## 5. Algorithms A1–A5 and LEDGER-2

Every algorithm below costs O(1) point evaluations plus O(|P_L|) hull work per
leaf, and every verdict is a pure function of the leaf, which is what makes
the solver deterministic under any thread count.

| Step | Work per leaf | Cost |
|---|---|---|
| A1 span lookup | Two binary searches per direction, once per leaf | O(log n) |
| T1 extraction | Two-sided de Casteljau from span coefficients | O((p+1)(q+1)(p+q)) flops |
| T2 inheritance | Box comparisons per child | 8 comparisons; ≤ 2 Krawczyk steps on straddle |
| A2 FIRST-1 | Bounded refinement tree | ≤ N_max node evaluations |
| A3 seeding | ε-inflation and Krawczyk | 1–2 Krawczyk evaluations |
| A5 TOPO-6 | Hull pass plus point evaluations | O(1) evaluations |
| A4 ledger | Counter updates and union-find | O(α(n)) amortised per event |

A1 — Canonical active sets

1. The first subdivision levels split along knot lines until every leaf lies
   in one knot span of each surface in each direction. Then the active set is
   one Bézier element and |P_L| = (p+1)(q+1), so the Θ(|P_L|) cost of the
   locality theorem holds by construction.
2. The span of a leaf in direction x is the unique i with t_i ≤ a and
   b ≤ t_{i+1}, found by one binary search. Because leaves are snapped, there
   are no ties.
3. Without snapping, the active index range is [span(a) − p, span⁻(b)], where
   span⁻(b) is the largest i with t_i < b. Including a tied basis function is
   sound, because it vanishes on R.
4. Span coefficients β^S are computed lazily into a write-once array indexed
   by span. The computation is a pure function, so concurrent first touches
   write identical values.

(Codebase adaptation: patches are already single-span unit-square Bézier
elements — no knot-line splitting is needed; A1 reduces to the direct
two-sided extraction of §1 with the spec's Phase A audits.)

A2 — Deterministic FIRST-1 budget

The budget is the tuple β = (D_max, N_max, h_min, θ, k_stall), applied to each
leaf independently.

1. Refine the leaf's own subtree in (depth, Morton index) order.
2. At each node compute the certification margin μ: the Krawczyk contraction
   ratio max_i rad K(X)_i / rad X_i for root boxes, or the exclusion gap
   (distance of 0 from the enclosure divided by its width) for exclusion.
3. Exit FirstOrderUnresolved at the first of: N_max nodes processed; a box
   narrower than h_min; depth D_max; or μ failing to improve by the factor θ
   over k_stall consecutive levels.

Proposition 5.1. The verdict of A2 is a function of the leaf and the input
alone, and its cost is at most N_max node evaluations.

Proof. Every quantity tested is computed from the leaf's own nodes in a fixed
order, with no shared state. ∎

Implementation rules that the proposition relies on: parallelism across leaves
only; no atomics, shared counters or wall-clock time in any verdict path; no
floating-point reduction whose order depends on thread count; one fixed
fused multiply-add policy for the whole build.

A3 — Seeded contraction

1. Given a certified root enclosure R, set X₀ = R + [−δ, δ] · w(R), widened by
   one ulp, with δ = 0.1 (Rump's ε-inflation).
2. Evaluate K(X₀). If K(X₀) ⊆ int X₀, the root is certified in X₀ (Lemma 2.1).
3. Otherwise retry once with δ = 1, then fall back to enumeration.

A4 and LEDGER-2 — Coverage-aware parity

For each component c keep the quota Q(c) of boundary incidences, the
incidences I(c) certified so far, and the number U(c) of incident regions not
yet terminal. Components are merged across interfaces with union-find. Events
are applied in ≺ order at the end of each batch.

- Violation if I(c) > Q(c), or if U(c) = 0 and the parity condition fails.
- Complete if I(c) = Q(c), the parity condition holds, and U(c) = 0.
- Tentative otherwise.

Only Complete retires regions. A parent-owned root (Definition 2.5) counts as
one incidence.

Proposition 5.2. ParityComplete alone does not justify retirement;
ParityComplete ∧ CoverageComplete does.

Proof. A non-terminal region may contain an undiscovered arc that enters and
leaves it, adding two incidences to the same component. Parity is unchanged by
the addition of a pair, so parity cannot certify that no such arc exists. When
every incident region is terminal, each has a certified description of Z
inside it, so no incidence remains undiscovered, and by Lemma 7 (cover) these
regions cover the component's neighbourhood. The landed parity invariant then
applies to a complete incidence set. ∎

This is the test to apply to candidate 0: if it was ParityComplete while an
incident region was still non-terminal, LEDGER-2 keeps it Tentative and no
violation is raised.

A5 — TOPO-6 device

1. Frame. n̄ is the normalised mean of the two unit normals at the leaf
   centre; e₁ and e₂ complete an orthonormal frame. Test W (Definition 4.1).
   If it fails, swap surfaces and test once more; then refuse
   FrameDegenerate.
2. Hessian. Enclose D²q over B by Lemma 4.4(5) from the T1 hulls, and compute
   m by Lemma 4.5. If m ≤ 0, try −q. If the enclosure certifies det < 0,
   refuse IndefiniteHessian; otherwise refuse NotConvex.
3. Vertices. Evaluate q and ∇q at the four vertices (point evaluation,
   Section 4.4). Cache by exact coordinates; each vertex is shared by up to
   four leaves. If a vertex enclosure contains 0, refuse VertexZero.
4. Case A. All four vertices negative: return Absent.
5. Edges. Classify each edge by Lemma 4.9, trying the vertex-gradient bounds
   before any iteration. An undecided positive edge after 4 Newton steps is
   refused as BoundaryTangency. Zero locations are certified lazily, only
   when the ledger asks for coordinates.
6. Case C. With 2k > 0 sign changes, return CertifiedBranch(k) with the
   pairing of Theorem 4.6 (C3).
7. Case B. Apply Lemma 4.10 from the vertex with the smallest q, then from
   projected Newton iterates, at most 4. Return Absent or CertifiedOval, or
   refuse DegenerateMinimum.
8. Provenance. Store n̄, m, Σ, the vertex and edge enclosures and the final
   bounds. Any verdict can be re-verified with O(1) evaluations.

## References

- N. J. Higham, Accuracy and Stability of Numerical Algorithms, 2nd ed., SIAM,
  2002. Lemmas 3.1 and 3.3 (the γ_k calculus).
- R. Krawczyk, "Newton-Algorithmen zur Bestimmung von Nullstellen mit
  Fehlerschranken", Computing 4 (1969), 187–201.
- R. E. Moore, "A test for existence of solutions to nonlinear systems", SIAM
  J. Numer. Anal. 14 (1977), 611–615.
- A. Neumaier, Interval Methods for Systems of Equations, Cambridge
  University Press, 1990. Chapter 5 (Krawczyk operator, uniqueness,
  contraction).
- S. M. Rump, "Solving algebraic problems with high accuracy", in A New
  Approach to Scientific Computation, Academic Press, 1983 (ε-inflation;
  strict inclusion implies ρ(|I − YD|) < 1).
- J. W. Milnor, Topology from the Differentiable Viewpoint, University Press
  of Virginia, 1965. Appendix (classification of compact 1-manifolds).
- G. Farin, Curves and Surfaces for CAGD, 5th ed., Morgan Kaufmann, 2002
  (Bernstein form, de Casteljau subdivision, convex-hull property).

The bibliographic details above are from memory and should be checked before
citation.
