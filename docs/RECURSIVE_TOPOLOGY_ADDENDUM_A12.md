# Recursive Certified Topology — Addendum A12: the Rolle certificate for fold leaves

> **Historical — program landed or suspended (2026-10-14 markdown audit).** Every packet this doc booked is now DONE or SUSPENDED in `loop/PACKETS.jsonl` (suspended rows are held behind `docs/CSG_REALIZATION_BUILD_SPEC.md`). It is kept because code, tests or scripts cite it. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Status: owner-authored 2026-09-24 (adopted by the orchestrator after verification;
supersedes the deflation sketch previously discussed for degenerate folds — that
sketch is retired, with `selfint.rs`'s deflation remaining precedent only for R6).
Amends `docs/RECURSIVE_TOPOLOGY_SPEC.md` (T3's role narrows to locating p*;
the leaf's arc-count certificate is A12.1). Fixes two errors in the
orchestrator's interim analysis: the normalization ∇g(p*)·τ(p*) = |τ(p*)|²·d·κ(p*)
(not |τ|·d·κ), and the parity law (odd m = extremum, even m = pass-through —
"fold" is the wrong word for even m).

## A12.0 — Setup and the corrected degeneracy analysis

Z is a regular curve (A2: rank J = 3, τ ≠ 0 on Z). Parametrize an arc by arc
length, γ(0) = p*, γ̇ = τ̂. For a direction d and g = d·τ:

- g(γ(s)) = d·τ̂(γ(s))·|τ(γ(s))|.
- ∇g(p*)·τ(p*) = d·(Dτ·τ)(p*) = |τ|²·d·κ(p*) at any fold point (the
  ρ(τ̂·∇ρ)(d·τ̂) term vanishes there because d·τ̂(p*) = 0), where
  κ = dτ̂/ds is the curvature vector of Z in ℝ⁴.
- (ℓ_d∘γ) ~ ℓ_d(p*) + λ(0)·c·s^(m+1)/(m+1) where m is the order of the zero
  of g∘γ at p*. **Parity law**: odd m is a strict extremum of ℓ_d; even m is a
  pass-through (ℓ_d stays monotone) — a stationary point, not a fold.
- **Case map**: d·κ(p*) ≠ 0 ⇒ m = 1 (T3's nondegenerate fold). κ(p*) ≠ 0 with
  d ⊥ κ(p*) ⇒ m ≥ 2 in that d (B1), and other directions have m = 1.
  κ(p*) = 0 ⇒ every direction has m ≥ 2 (B2 — the space-curve inflection).

## A12.1 — Proposition (Rolle certificate)

Let L_τ = τ·∇ be the derivative along the cofactor field (τ is made of the 3×3
minors of J, so L_τ g stays polynomial). The degree bookkeeping is Proposition
A12.3 below; in total degree, deg g_m ≤ (D − 3) + m(D − 4) where D = Σ Dᵢ. Suppose:

1. Z∩∂X consists of 2k certified transversal crossings (G1-stored roots, the
   (H) boundary conditions); and
2. g_m(X) ∌ 0 for some m ≥ 1 (interval enclosure over the box).

Then:

1. Z∩X is exactly k arcs (k = 0 certifies Z∩X = ∅ — a certified-empty route
   independent of E);
2. there are no closed components;
3. ℓ_d has at most m critical points per arc, counted with multiplicity
   (stationary points — parity-agnostic).

**Proof.** By A2 the flow φ_t of τ preserves Z; parametrize each component by
φ_t and set f(t) = g(φ_t(p)); then f^{(j)} = g_j∘φ_t. *No closed components*:
a closed component has period T, so ∫₀ᵀ f^{(m)} = f^{(m−1)}(T) − f^{(m−1)}(0)
= 0 — but f^{(m)} is continuous, never zero on X, so the integral has constant
sign. *Arc count*: Z∩X is a compact 1-manifold with boundary Z∩∂X (transversal
crossings + IFT; A2 excludes interior singularities); no circles; k arcs by the
boundary pairing. *Rolle count*: on each arc f^{(m)} ≠ 0; a function whose m-th
derivative never vanishes has at most m zeros counted with multiplicity
(iterated Rolle). ∎

The certificate is per-box and compositional: it never locates p*, never
certifies a singular root, and needs no contraction analysis — the entire
instrument is the polynomial g_m and one interval enclosure.

## A12.2 — Proposition (termination; the Lemma 9 analogue)

Let p* be a critical point of ℓ_d on Z of finite order m (so g_m(p*) ≠ 0; the
order is finite because g∘γ is real-analytic on a smooth real-algebraic curve,
and g∘γ ≡ 0 is the non-isolated case below). Then every box X ∋ p* with
rad X < r_m passes the A12.1 test, where

r_m = |g_m(p*)| / (2·sup_N ‖∇g_m‖₁)

over a neighborhood N of p*. Mean-value form: g_m(X) ⊆ g_m(c) +
∇g_m(X)·[−r, r], and |g_m(c)| ≥ |g_m(p*)| − r·sup‖∇g_m‖₁, so the enclosure
excludes 0 once r < r_m. The radius is geometry-dependent (an existence
statement, like Lemma 9's ρ_near) — its per-pair computed scale is the
TOPO-GATE-BUDGETS instrument.

## A12.3 — Proposition (degree bookkeeping; owner 2026-09-24, verified)

Notation: G = (G₁, G₂, G₃) on ℝ⁴, per-variable degree vectors aᵢ ∈ ℕ⁴,
A = a₁ + a₂ + a₃, 𝟏 = (1,1,1,1), Dᵢ total degrees, D = ΣDᵢ. Conventions:
deg(uv) ≤ deg u + deg v; deg ∂_j u ≤ deg u − e_j; a bound with a negative
entry is the zero polynomial. τ_k = (−1)^k det J_{k̂}; g = d·τ; g_m = L_τ^m g.

(a) deg τ_k ≤ A − 𝟏 + e_k (componentwise). Each Leibniz term is
    ±∏ᵢ ∂_{σ(i)}Gᵢ with σ a bijection {1,2,3} → {1..4}∖{k}; its degree is
    Σᵢ(aᵢ − e_{σ(i)}) = A − (𝟏 − e_k).
(b) deg L_τ h ≤ deg h + (A − 𝟏): the term τ_k ∂_k h has degree
    (A − 𝟏 + e_k) + (deg h − e_k) = deg h + A − 𝟏. **The e_k cancels — the
    per-variable increment A_j − 1 is independent of the contributing minor.**
(c) deg g_m ≤ deg g + m(A − 𝟏); for coordinate d = e_k,
    deg g_m ≤ (m+1)(A − 𝟏) + e_k.
(d) Total degree: deg τ ≤ D − 3 and deg g_m ≤ (D − 3) + m(D − 4). For the
    bicubic corpus (aᵢ = (3,3,3,3), D = 36): deg τ ≤ 33, deg g_m ≤ 33 + 32m.
    (Corrects the first draft's "12 + m·32".)

Grid sizing: N_m = ∏_j(deg_j g_m + 1) coefficients. For d = e_k:
bidegree ≤ (9+8m, 8+8m, 8+8m, 8+8m), N_m = (10+8m)(9+8m)³ (m=3: ≈ 1.22M).
Sharpness (equality for generic coefficients) is plausible but unproven; only
the upper bound is needed for sizing — a one-off corner-coefficient check on
the real system settles it.

## A12.4 — Theorem (multiplicity cap; owner 2026-09-24, verified)

Let p* ∈ Z with rank J(p*) = 3 and g(p*) = 0, and suppose ℓ_d is not constant
on the germ of Z at p*. Then the order m of g∘γ at p* satisfies
m ≤ M := per[a₁; a₂; a₃; b], b = deg g — the permanent of the 4×4 matrix of
degree vectors (multihomogeneous Bézout on (ℙ¹)⁴). Total-degree version:
m ≤ D₁D₂D₃·deg g. Both bounds cap Σm(p) over all isolated points of
V_ℂ(G, g).

*Proof.* Rank 3 makes G a regular system of parameters of O = ℂ{x}_{p*}, so
O/(G) ≅ ℂ{t} via the complexified analytic parametrization, and g maps to
(unit)·t^m; hence dim_ℂ O/(G, g) = m. g∘γ ≢ 0 by hypothesis and the identity
theorem, so p* is isolated in V(G, g); O regular is Cohen–Macaulay, so the
proper-intersection multiplicity equals this length (Fulton, Intersection
Theory, Ch. 7 — exact theorem numbers to be verified before citation). In
(ℙ¹)⁴ the Gᵢ and g are sections of the globally generated O(aᵢ), O(b); the
refined Bézout inequality (Fulton Ch. 12) bounds the sum of distinguished
contributions by ∫∏c₁ = per[a₁; a₂; a₃; b]. ∎

For the bicubic corpus: **M = 5346** (coordinate d, b = A − 𝟏 + e_k,
Σb = 33), **M = 5832** (general d, b = A). The cap buys the exact dichotomy:
at any critical point, either some g_m(p*) ≠ 0 with m ≤ M, or g∘γ ≡ 0 and
ℓ_d is constant on the germ (the T3-D case) — so "g₀, …, g_M all vanish"
*proves* non-isolation. It does NOT make rungs above the operational cap
unnecessary-as-certificate: a box failing every rung m ≤ cap is not yet a
proof of degeneracy (the certifying depth w*_m is unknown in general), so the
ladder→T3-D fall-through is sound as routing, not as a certificate. The
operational cap (3–4) remains a cost cap, justified by item 5's overestimation
crossover.

## A12.5 — Lemma (the ladder's certification scale; owner 2026-09-24)

If p ∈ X and L(g_m; X)·w(X) < |g_m(p)|, then 0 ∉ ⟦g_m⟧(X).

*Proof.* The hull contains g_m(p) and has width less than |g_m(p)|, so it
cannot reach 0. ∎ (Drops the factor 2 from A12.2: with p ∈ X known, the direct
|g_m(p)|-vs-width form is tight.) Hypothesis (H): L(q; X′) ≤ L(q; X) for a
subdivision child X′ ⊂ X — the child's difference coefficients are convex
combinations of the parent's (de Casteljau commutes with differentiation —
item 4's lemma, stated first). So the scale holds uniformly at every depth.

## A12.6 — Corollary (depth prediction; owner 2026-09-24)

Under dyadic subdivision of a root box of width w₀, the depth-k box containing
p* certifies on rung m once k > k_m := log₂(w₀·L_m/|g_m(p*)|), L_m =
L(g_m; X₀). Only rungs with m ≥ ord(p*) have finite k_m. The predicted winner
m̂ = argmin k_m need not be ord(p*) — a higher rung with a larger
|g_m(p*)|/L_m can win; ⌈k_m̂⌉ is an upper bound since L shrinks under (H).

**The computability fix.** |g_m(p*)| is not known before running — but for
order exactly m, g_{m−1}(p*) = 0 and p* is a REGULAR root of (G, g_{m−1})
(∇g_{m−1}·τ* = g_m(p*) ≠ 0). Krawczyk-certify the unique root q of (G, g_{m−1})
in a box B ⊂ X₀; any order-m critical point in B equals q; set
|g_m(p*)| ≥ min|⟦g_m⟧(B)|. The prediction is then a rigorous conditional —
*if* X₀ contains an order-m fold, it is q, and the ladder certifies it by
depth ⌈k_m⌉. That is a falsifying counter the packet's done-when can name.
The one thing never certified is that q is exactly a fold — the arc count
never needs it (the singular-root problem is avoided, not solved).

## A12.7 — Resolution of the cases

- **m = 1** subsumes T3's nondegenerate fold: the hypothesis ⟦L_τ g⟧ ∌ 0 on
  the box implies T3's local ∇g·τ* ≠ 0 at p*, and A12.1 certifies the arc
  count without Krawczyk. T3 remains the *locating* instrument (optional,
  reporting only). **Correction (2026-09-24, second pass):** for a critical
  point of order exactly m, the regular root q of (G, g_{m−1}) IS p* itself —
  g_j(p*) = 0 for j < m, and ∇g_{m−1}·τ* = g_m(p*) ≠ 0 makes the root regular.
  What the (G, g_{m−1}) certificate never establishes is that q is a *fold*
  (g(q) = 0); it is used for scale calibration only (A12.6), and the fold is
  reported only as "within X". (The first draft's "that root is not p* itself"
  was wrong — the orchestrator's and the owner's drafts shared the error.)
- **B1** (κ ≠ 0, d ⊥ κ): generically m = 2 in the coordinate direction, and
  A12.1 certifies in the SAME direction d — no direction change needed.
- **B2** (κ = 0): certifies at some m ≥ 2 in any d — the analyticity/finite-
  order argument. The m-ladder detects the class (all m up to the cap failing
  is the record).
- **Non-isolated case** (ℓ_d constant on a component, g ≡ 0 there): every g_m
  vanishes on that component, so the test fails for all m — the correct
  failure. Composition order: **A12.1 with m up to the cap (3 or 4), then the
  direction change (T3-D), then subdivide.** Beyond the cap, bidegree
  growth (≈ (21, 33, 33, 33) tensor grids at m = 3) makes subdividing cheaper
  than composing.

## A12.4 — Implementation notes

- g_m is computed symbolically from coefficients (Bernstein grid composition);
  no third-derivative-of-minors machinery is needed — everything is inside g_m.
- The test needs g_m ≠ 0 on Z∩X but enclosing over all of X is sufficient; if
  the zero set of g_m passes near Z without meeting it, subdivision resolves it.
- Locating p* is optional and not needed for the arc count (see A12.3).
- The landed-vocabulary mapping: the m-ladder is a new leaf verdict path
  (FOLD-ROLLE) in the gate census; T3's H-Krawczyk path remains as the locating
  fallback; the R-routing amendment of TOPO-GATE-BUDGETS governs when a leaf
  subdivides instead.
