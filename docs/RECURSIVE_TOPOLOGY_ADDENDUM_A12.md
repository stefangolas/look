# Recursive Certified Topology — Addendum A12: the Rolle certificate for fold leaves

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
minors of J, so L_τ g stays polynomial; g_m = L_τ^m g has degree
deg g + m·(deg τ − 1), total-degree ≤ 12 + m·32 with bidegree growth per
variable — cap m in practice). Suppose:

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

## A12.3 — Resolution of the cases

- **m = 1** subsumes T3's nondegenerate fold: the hypothesis ⟦L_τ g⟧ ∌ 0 on
  the box implies T3's local ∇g·τ* ≠ 0 at p*, and A12.1 certifies the arc
  count without Krawczyk. T3 remains the *locating* instrument (optional,
  reporting only: (G, g_{m−1}) has a regular root that ordinary Krawczyk
  certifies — that root is not p* itself for m ≥ 2, so report the fold only
  as "within X").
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
