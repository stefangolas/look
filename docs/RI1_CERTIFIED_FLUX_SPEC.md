# RI1 — Certified Flux Integration over Rational Resolved Faces (Rev. 2)

> **Theory of record (2026-10-14 markdown audit).** Code comments cite this document for its definitions, theorems and proofs, and those stay authoritative where they are cited. Its program framing, packet plan and status lines are historical; the active program is `docs/CSG_REALIZATION_BUILD_SPEC.md`. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Sep 18, 2026 · @Stefan Golas
Status and scope
RI1 returns a certified interval enclosing the oriented volume flux ∬_R (1/3) P·(P_u × P_v) du dv over a resolved rational face, or a typed refusal carrying the best certified enclosure reached.

| Field | Value |
|---|---|
| Status | Theory specification, Rev. 2 (supersedes Rev. 1; errata in Appendix A) |
| Purpose | Certified evaluation of oriented volume flux over a resolved rational surface face |
| Primary construction | Positive-weight reciprocal polynomialization of W⁻³, Green reduction, certified one-dimensional boundary integration |
| Failure mode | `ResolvedFluxUncertified(best_enclosure, reason)` |
| Required substrate | Exact Bernstein arithmetic and subdivision; rational homogeneous-pair representation; certified weight hulls; directed-rounded arbitrary-precision interval arithmetic; certified univariate root isolation; resolved parameter-domain arrangements; trace-tube certificates |

Normative keywords SHALL, SHOULD and MAY follow RFC 2119. Formulas are written in plain notation: x⁻/x⁺ are interval endpoints, ↓/↑ denote rounding toward −∞/+∞, wid X is interval width, H_B(f) is the Bernstein coefficient hull of f on box B. Equation numbers are local to this revision.

## 0. Contract

### 0.1 Input

The surface is a tensor-product rational Bernstein patch of bidegree (d_u, d_v):

    P(u,v) = N(u,v) / W(u,v),   (u,v) ∈ [0,1]²,   N: [0,1]² → ℝ³,  W: [0,1]² → ℝ      (0.1)

Let R ⊆ [0,1]² be a resolved Boolean face. Its certified boundary consists of finitely many oriented arcs of these types:

1. polynomial trim or edge arcs;
2. projected contact arcs, each with nominal trace γ̂_i and certified trace-tube radius ρ_i ≥ 0;
3. axis-aligned segments;
4. optionally, rational trim arcs whose homogeneous denominator is certified positive.

Every nominal trace γ̂_i SHALL itself be a polynomial or rational arc of type 1 or 4. A trace available only as a sampled or numerically-tracked curve is not admissible.

RI1 is admitted only if the upstream machinery supplies the following certificates.

**A1 — coefficient-positive weight.** The minimum root Bernstein coefficient of W is positive:

    w_lo := ↓ min_{i,j} w_ij > 0,     w_hi := ↑ max_{i,j} w_ij.                            (0.2)

By the convex-hull property this implies W([0,1]²) ⊆ [w_lo, w_hi]. Because subdivided Bernstein coefficients are convex combinations of their parent's, every sub-box coefficient hull also lies in [w_lo, w_hi]. If upstream certifies W > 0 only by another method (for example deeper subdivision), RI1 SHALL first run a positivity pre-subdivision (§3.1) and define w_lo as the minimum leaf coefficient.

**A2 — resolved trace-tube certificate.** Let R̂ be the nominal face bounded by the nominal traces γ̂_i and the exact boundary arcs, and let U_ρ be the certified union of trace tubes. Then

    R △ R̂ ⊆ U_ρ,                                                                          (0.3)

where △ is symmetric difference. A positional enclosure of the true boundary alone does not establish A2; the certificate SHALL include the resolved topology showing that the face can differ from its nominal realization only inside the tubes. If A2 is unavailable, RI1 SHALL refuse with `BoundaryTubeTopologyMissing`.

**A3 — rational arc denominators.** Every admitted rational arc (U(t)/H(t), V(t)/H(t)) carries a certified bound H(t) ≥ h_γ > 0 on its parameter interval.

Triple-contact vertices, isolated topology-changing events and selector determination are upstream and outside RI1.

### 0.2 Integrand

Define

    A = N_u W − N W_u,    B = N_v W − N W_v,    m = A × B.                               (0.4)

Then P_u = A/W², P_v = B/W² and P_u × P_v = m / W⁴.

**Lemma 0.1 — triple-product reduction.** N · m = W² · det(N, N_u, N_v).

*Proof.* Expand N · ((N_u W − N W_u) × (N_v W − N W_v)). Every term except W² N·(N_u × N_v) is a triple product containing N twice and vanishes. ∎

Define the flux numerator

    n(u,v) = (1/3) det(N, N_u, N_v).                                                      (0.5)

Then the flux density is

    g(u,v) = (1/3) P · (P_u × P_v) = (N · m) / (3 W⁵) = n(u,v) / W(u,v)³.                  (0.6)

n SHALL be constructed directly from N, N_u, N_v by exact Bernstein differentiation and multiplication. It SHALL NOT be formed as N · m / W², which requires exact polynomial division and has larger intermediate degree. A valid degree bound is

    deg n ⪯ (3 d_u − 1, 3 d_v − 1),                                                        (0.7)

and the exact landed degree SHALL be retained when smaller.

The sign convention is that of the divergence theorem applied to x/3: with R positively oriented in (u,v) and P_u × P_v the outward normal, the flux contributions of the faces of a closed solid sum to its volume.

### 0.3 Output

For a requested width budget η > 0, RI1 SHALL return either `CertifiedFlux(Φ)` with Φ = [φ⁻, φ⁺] satisfying

    ∬_R g du dv ∈ Φ     and     wid Φ = φ⁺ − φ⁻ ≤ η,                                       (0.8)

or `ResolvedFluxUncertified(Φ_best, reason)`, where Φ_best is the narrowest complete certified enclosure reached by the deterministic refinement sequence before refusal. No uncertified scalar approximation may be returned as a flux result.

## 1. Mathematical primitives

**Definition 1.1 — Bernstein coefficient hull.** For a scalar Bernstein polynomial f and an axis-aligned box B with exact dyadic or rational corners, H_B(f) = [f⁻_B, f⁺_B] is the interval from the minimum and maximum Bernstein coefficients after exact de Casteljau restriction to B. By the convex-hull property,

    f(B) ⊆ H_B(f).                                                                          (1.1)

For B' ⊆ B, the coefficients on B' are convex combinations of those on B, so H_{B'}(f) ⊆ H_B(f) (hull nesting). Floating representations of hull endpoints SHALL be rounded outward. |H| denotes max(|f⁻|, |f⁺|).

**Definition 1.2 — local weight conditioning.** For a box B, let [a_B, b_B] = H_B(W) with a_B > 0. Choose a centre c_B that is an exact dyadic number with a_B ≤ c_B ≤ b_B; the canonical choice is the midpoint (a_B + b_B)/2 when exactly representable, else that midpoint rounded to the working precision. Define

    r_B = ↑( max(b_B − c_B, c_B − a_B) / c_B ),                                            (1.2)
    z_B(u,v) = (W(u,v) − c_B) / c_B.                                                        (1.3)

Then for every (u,v) ∈ B,

    |z_B(u,v)| ≤ r_B.                                                                       (1.4)

*Proof.* W(u,v) ∈ [a_B, b_B] by (1.1), so |W − c_B| ≤ max(b_B − c_B, c_B − a_B). Divide by c_B > 0. ∎

When c_B is the exact midpoint, r_B = (b_B − a_B)/(b_B + a_B). Since c_B is exact, z_B has exact rational Bernstein coefficients and all polynomial arithmetic on it in §2 stays exact.

## 2. Certified reciprocal reduction

**Lemma 2.1 — reciprocal series.** For |z| < 1,

    (1 + z)⁻³ = Σ_{k≥0} (−1)^k C(k+2, 2) z^k,      C(k+2,2) = (k+1)(k+2)/2.                (2.1)

Hence on B, since W = c_B (1 + z_B),

    W⁻³ = c_B⁻³ Σ_{k≥0} (−1)^k C(k+2, 2) z_B^k.                                            (2.2)

*Proof.* Negative-binomial expansion (1+z)^{−α} = Σ_k (−1)^k C(α+k−1, k) z^k with α = 3. Absolute convergence follows from |z| < 1; by (1.4) with r_B < 1 convergence is uniform on B. ∎

**Definition 2.2 — truncated reciprocal.** For order K ≥ 0, define the exact polynomials

    S_{B,K} = Σ_{k=0}^{K} (−1)^k C(k+2, 2) z_B^k,        f_{B,K} = n · S_{B,K}.              (2.3)

S_{B,K} SHOULD be formed by exact Horner evaluation in z_B. The scalar c_B⁻³ is kept outside the polynomial and applied as an outward-rounded interval factor to the box's contour result (§7); this keeps every polynomial coefficient exact. If deg n = (e_u, e_v),

    deg f_{B,K} ⪯ (e_u + K d_u,  e_v + K d_v).                                             (2.4)

**Definition 2.3 — reciprocal tail.**

    T_K(r) = Σ_{j=K+1}^{∞} C(j+2, 2) r^j,     0 ≤ r < 1.                                   (2.5)

T_K is nondecreasing in r.

**Lemma 2.4 — explicit tail bounds.** On B,

    | W⁻³ − c_B⁻³ S_{B,K} | ≤ c_B⁻³ T_K(r_B).                                               (2.6)

Each of the following is a valid upper bound for T_K(r); an implementation MAY use the minimum of those it evaluates.

1. **Ratio bound.** If θ_K(r) = r (K+4)/(K+2) < 1, then
   T_K(r) ≤ C(K+3, 2) r^{K+1} / (1 − θ_K(r)).                                           (2.7)
2. **Exact closed form, evaluated in outward-rounded intervals:**
   T_K(r) = (1 − r)⁻³ − Σ_{j=0}^{K} C(j+2, 2) r^j.                                      (2.8)
3. **Half-radius form.** If r ≤ 1/2, then T_K(r) ≤ T_K(1/2) and
   T_K(1/2) = (K² + 7K + 14) / 2^{K+1}.                                                 (2.9)

*Proof.* (2.6) follows from (2.2), absolute convergence and (1.4). For (2.7), let a_j = C(j+2,2) r^j; then a_{j+1}/a_j = r (j+3)/(j+1), which decreases in j, so for j ≥ K+1 the ratio is at most θ_K(r); sum the geometric majorant from a_{K+1} = C(K+3,2) r^{K+1}. (2.8) is the definition with Σ_{j≥0} C(j+2,2) r^j = (1−r)⁻³. For (2.9), the values T_0 = 7, T_1 = 11/2, T_2 = 4 match, and both sides satisfy T_K − T_{K+1} = C(K+3,2) 2^{−(K+1)}. ∎

At r = 1/2 the ratio bound (2.7) requires K ≥ 1 (θ_0(1/2) = 1). The closed form (2.9) has no such restriction.

**Corollary 2.5 — integrand error.** Let M_B = |H_B(n)|. Then on B

    | g − c_B⁻³ f_{B,K} | ≤ δ_{B,K} := M_B c_B⁻³ T_K(r_B),                                 (2.10)

and for every measurable C ⊆ B

    | ∬_C g − c_B⁻³ ∬_C f_{B,K} | ≤ area(C) · δ_{B,K}.                                      (2.11)

Any certified upper bound on area(C) may replace the exact area. All factors in δ_{B,K} SHALL be rounded upward.

## 3. Canonical weight subdivision

All subdivision is dyadic on square boxes. Children are ordered (u⁻,v⁻), (u⁺,v⁻), (u⁻,v⁺), (u⁺,v⁺); leaves are globally ordered by Morton order with lexicographic tie-breaking. No sampled value may influence subdivision.

If the Bernstein coefficients of W are exact dyadic or rational numbers, every subdivided coefficient and every midpoint c_B is exact. The canonical implementation SHALL use exact midpoints, so that r_B = (b_B − a_B)/(b_B + a_B) exactly.

### 3.1 Positivity pre-subdivision

If the root coefficient minimum is non-positive but upstream certifies W > 0 on [0,1]² by another method, RI1 SHALL subdivide until every leaf has a_B > 0, and set w_lo to the minimum leaf coefficient. Because the Bernstein control net converges to W quadratically in h under subdivision, this terminates at finite depth whenever min W > 0. If a caller depth ceiling is reached first, RI1 returns `SubdivisionDepthExceeded`. If upstream does not certify positivity, RI1 returns `WeightNotPositive` immediately.

### 3.2 Reciprocal readiness

RI1 uses the fixed conditioning threshold r_\* = 1/2. This is a design constant, not a derived optimum: any fixed r_\* < 1 yields the same asymptotics with different constants. A box is reciprocal-ready iff

    r_B ≤ 1/2.                                                                              (3.1)

Boxes violating (3.1) SHALL be split dyadically in canonical child order.

### 3.3 Finite depth

**Definition 3.1.** Let Λ_u = |H_{[0,1]²}(W_u)|, Λ_v = |H_{[0,1]²}(W_v)|, Λ_W = Λ_u + Λ_v, and κ_W = Λ_W / w_lo. These are coefficient-hull maxima, not true suprema.

**Lemma 3.2 — coefficient spread.** For a square box B of side h,

    b_B − a_B ≤ Λ_W h.                                                                      (3.2)

*Proof.* Let w_ij be the degree-(d_u,d_v) Bernstein coefficients of W restricted to B in local coordinates. Then w_{i+1,j} − w_ij = (h/d_u) ω^{(u)}_ij, where ω^{(u)}_ij are the degree-(d_u−1, d_v) Bernstein coefficients of W_u restricted to B. By hull nesting |ω^{(u)}_ij| ≤ Λ_u. Any two coefficients are joined by at most d_u steps in i and d_v steps in j, so they differ by at most h Λ_u + h Λ_v. ∎

A mean-value argument does not suffice here, because [a_B, b_B] is the coefficient hull rather than the range of W.

**Lemma 3.3 — finite reciprocal-ready depth.** With exact midpoints, a_B ≥ w_lo and (3.2) give

    r_B = (b_B − a_B)/(b_B + a_B) ≤ Λ_W h / (2 w_lo),                                       (3.3)

so r_B ≤ 1/2 whenever h ≤ w_lo / Λ_W. A sufficient uniform depth is

    J_W = ⌈ log₂⁺ κ_W ⌉,        N_B ≤ 4^{J_W} ≤ 4 · max(1, κ_W²),                           (3.4)

where N_B is the number of reciprocal-ready leaves. If an implementation rounds c_B with absolute error at most w_lo/4, depth J_W + 1 suffices, since then max(b_B − c_B, c_B − a_B) ≤ w_lo/4 + w_lo/4 and c_B ≥ w_lo. ∎

Positive weight and finite derivative hulls therefore imply finite completion of the conditioning stage.

## 4. Green reduction and certified box clipping

### 4.1 Antiderivative and Green identity

For each reciprocal-ready leaf B = [u_B⁻, u_B⁺] × [v_B⁻, v_B⁺] of side h, let C_B = R̂ ∩ B, and let f_{B,K} have local Bernstein coefficients a_ij of degree (D_u, D_v). Define

    Q_{B,K}(u,v) = ∫_{u_B⁻}^{u} f_{B,K}(s, v) ds,          ∂_u Q_{B,K} = f_{B,K}.              (4.1)

In local coordinates, Q_{B,K} has degree (D_u + 1, D_v) and exact coefficients

    q_{0,j} = 0,      q_{i,j} = (h / (D_u + 1)) Σ_{l=0}^{i−1} a_{l,j},   i = 1, …, D_u + 1.     (4.2)

The factor h converts the local antiderivative to the global variable u.

**Lemma 4.1 — Green reduction.** For every piecewise-C¹ region C whose boundary ∂C is positively (counter-clockwise) oriented in (u,v),

    ∬_C f_{B,K} du dv = ∮_{∂C} Q_{B,K} dv.                                                  (4.3)

*Proof.* Apply Green's theorem ∮ (L du + M dv) = ∬ (∂_u M − ∂_v L) with L = 0, M = Q_{B,K}. ∎

Q_{B,K} is a polynomial defined on all of ℝ², so (4.3) holds for any closed piecewise-C¹ loop, including loops that extend outside B. RI1 performs no two-dimensional numerical quadrature.

### 4.2 Crossing points are not exact

∂C_B consists of pieces of boundary arcs of R̂ inside B and pieces of ∂B inside R̂. A crossing parameter t\* where an arc meets a grid line u = u₀ or v = v₀ is a root of a univariate polynomial (u(t) − u₀, or U(t) − u₀ H(t) for a rational arc). Such roots are in general irrational, so C_B cannot be computed exactly.

RI1 SHALL obtain every crossing by certified root isolation. For each arc and each grid line of the leaf arrangement, isolation returns disjoint parameter intervals I = [t⁻, t⁺], each either

- **simple:** certified to contain exactly one simple root, or
- **unresolved cluster:** certified to contain every root in I, with multiplicity or count not resolved at the current precision.

Arcs coincident with a grid line are detected exactly (the defining polynomial is identically zero) and handled canonically. A vertical coincident arc contributes to the single adjacent box on the side where R̂ lies, as determined by the arc's orientation. A horizontal coincident arc contributes zero because dv = 0.

### 4.3 Endpoint enclosure for simple crossings

For a simple crossing, choose an exact dyadic representative t̃ ∈ I. With F(t) = Q(γ(t)) v'(t) and F_I ⊇ F(I) a certified enclosure,

    ∫_{t\*}^{β} F dt ∈ ∫_{t̃}^{β} F dt + [t̃ − t⁺, t̃ − t⁻] · F_I.                             (4.4)

The endpoint of the adjacent box-edge segment is v\* = v(t\*) ∈ V_I ⊇ v(I). With ṽ = v(t̃) rounded to an exact value and G(v) = ∫ Q(u₀, v) dv the exact univariate antiderivative,

    ∫_{v\*}^{v_b} Q(u₀, v) dv ∈ G(v_b) − G(ṽ) + [ṽ − V_I⁺, ṽ − V_I⁻] · Q(u₀, V_I).           (4.5)

The symmetric formulas apply at the other end of each piece and on horizontal grid lines. These enclosures are intervals inside J_contour; their width shrinks to zero as isolation intervals shrink.

### 4.4 Unresolved clusters

An unresolved cluster I on grid line ℓ defines an ambiguity cell

    Z = axis-aligned box enclosing γ(I),                                                     (4.6)

and RI1 SHALL make a fixed canonical decision for it: treat the arc as not crossing ℓ within I, assigning the whole piece to the box on the side of ℓ that contains γ(t̃) for the canonical representative t̃ = midpoint(I). Every box loop is still closed, so Lemma 4.1 applies to each computed region C̃_B.

**Lemma 4.2 — ambiguity confinement.** The computed regions satisfy Σ_B 1_{C̃_B} = 1_{R̂} outside ∪ Z, and the pointwise coverage error inside each Z is at most one extra or one missing box. Define

    G_Z = |H_Z(n)| / (↓ min H_Z(W))³,      F_{B,Z} = c_B⁻³ |H_Z(f_{B,K_B})|,
    E_tan = Σ_Z area(Z) · ( G_Z + Σ_{B adjacent to Z} F_{B,Z} ).                             (4.7)

Then the discrepancy between Σ_B c_B⁻³ ∬_{C̃_B} f_{B,K_B} and Σ_B c_B⁻³ ∬_{C_B} f_{B,K_B} is at most E_tan.

*Proof.* The lens between the arc and ℓ within I lies in Z, since both the arc piece and the corresponding segment of ℓ lie in Z. The canonical decision either assigns the lens to the wrong adjacent box, counts it twice, or omits it. Each case changes the integrand on a subset of Z by at most G_Z + Σ F_{B,Z}. ∎

Z may extend beyond [0,1]²; hulls on Z are taken on Z ∩ [0,1]², which suffices because R̂ ⊆ [0,1]². As precision increases, cluster intervals contract to the underlying tangency or multiple root, so area(Z) → 0 and E_tan → 0.

## 5. Boundary operators

### 5.1 Axis-aligned segments

A horizontal segment has dv = 0 and contributes exactly zero. A vertical segment on u = u₀ contributes ∫ Q(u₀, v) dv, a univariate polynomial integral evaluated by exact Bernstein antiderivative, with endpoint enclosures (4.5) where an endpoint is a crossing.

### 5.2 Polynomial arcs

Let γ(t) = (u(t), v(t)), t ∈ [α, β], be a polynomial arc of degree s. Then F(t) = Q_{B,K}(u(t), v(t)) v'(t) is a polynomial with

    deg F ≤ L_F := s (D_u + D_v + 2) − 1.                                                   (5.1)

(Each tensor monomial of Q has total degree at most D_u + 1 + D_v; composition multiplies by s; v' adds s − 1.)

The implementation SHALL fix one of the following exact methods.

1. **Gauss–Legendre** with q = ⌈(L_F + 1)/2⌉ nodes, which integrates every polynomial of degree ≤ 2q − 1 exactly. Nodes and weights SHALL be validated interval enclosures; their width is charged to W_contour (§9).
2. **Exact Bernstein composition.** Compose F exactly into degree-L_F Bernstein form on [α, β] and use
   ∫_α^β Σ_{j=0}^{L_F} c_j B_j^{L_F}((t−α)/(β−α)) dt = ((β − α)/(L_F + 1)) Σ_j c_j.          (5.2)

Polynomial arcs incur zero analytic quadrature remainder. With method 2 and exact crossing representatives, the only non-exact contributions are the endpoint enclosures (4.4) and the final multiplication by c_B⁻³.

### 5.3 Rational arcs

Let γ(t) = (U(t)/H(t), V(t)/H(t)) with H ≥ h_γ > 0 certified (A3), and F(t) = Q_{B,K}(γ(t)) v'(t), where v' = (V'H − VH')/H². RI1 SHALL use composite Gauss–Legendre quadrature of fixed packet order q_r ≥ 2. On a span I of width h,

    | ∫_I F dt − G_{q_r}(F; I) | ≤ C_{q_r} h^{2q_r+1} M_{2q_r, I},                            (5.3)
    C_q = (q!)⁴ / ( (2q+1) [(2q)!]³ ),          M_{2q,I} ≥ sup_{t∈I} |F^{(2q)}(t)|,          (5.4)

where M_{2q,I} is obtained by directed-rounded interval Taylor-jet composition over I. For the recommended q_r = 2, C_2 = 1/4320 and |E_I| ≤ h⁵ M_{4,I} / 4320.

If an arc of parameter length ℓ is split uniformly into J spans and M_{2q} ≥ sup |F^{(2q)}| on the arc, the total remainder is at most C_q M_{2q} ℓ^{2q+1} / J^{2q}. A sufficient span count for budget ε_γ is

    J_γ = ⌈ ( C_q M_{2q} ℓ^{2q+1} / ε_γ )^{1/(2q)} ⌉.                                         (5.5)

Implementations SHOULD use per-span bounds M_{2q,I}, which are tighter; interval jets over the whole arc may overestimate heavily or diverge where the interval enclosure of H reaches zero, in which case the arc SHALL be subdivided before (5.5) is applied. Clipped rational pieces use the endpoint enclosure (4.4) at crossing ends.

No sample-based Gauss–Kronrod or Richardson error estimate is admissible as a certificate.

## 6. Contact-tube error

Each nominal contact trace γ̂_i is covered by fragments j, each with a certified parameter-image box E_ij = U_ij × V_ij ⊇ γ̂_i(fragment j). With Euclidean trace radius ρ_i (in parameter units), define

    Ê_ij = ( E_ij ⊕ [−ρ_i, ρ_i]² ) ∩ [0,1]²,          A_ij = ↑ area(Ê_ij).                     (6.1)

Every point within Euclidean distance ρ_i of the fragment lies within L∞ distance ρ_i of E_ij, so Ê_ij contains the fragment's certified tube. On each Ê_ij,

    |g| ≤ G_ij := |H_{Ê_ij}(n)| / (↓ min H_{Ê_ij}(W))³,                                      (6.2)

where the denominator is positive by A1 and hull nesting. Define

    E_∂ = ↑ Σ_{i,j} A_ij G_ij.                                                               (6.3)

Overlaps between rectangles need not be removed; double counting preserves soundness. Rectangles with rational (non-dyadic) corners require exact de Casteljau restriction at rational parameters, which the substrate provides.

**Lemma 6.1 — trace-tube error.** Under A2,

    | ∬_R g − ∬_{R̂} g | ≤ E_∂.                                                               (6.4)

*Proof.* By A2, R △ R̂ ⊆ U_ρ ⊆ ∪_{i,j} Ê_ij. Hence |∬_R g − ∬_{R̂} g| ≤ ∬_{R △ R̂} |g| ≤ Σ_{i,j} ∬_{Ê_ij} |g| ≤ Σ_{i,j} A_ij G_ij. ∎

A fixed nonzero tube radius therefore induces a genuine certification floor 2 E_∂ on achievable width. RI1 SHALL NOT attempt to hide that floor by numerical refinement. Refining the fragment boxes E_ij MAY lower E_∂, but it cannot drive it below the tube-area contribution fixed by the radii ρ_i; only a tighter upstream certificate can.

## 7. Complete enclosure

For each reciprocal-ready leaf B with order K_B:

- Ā_B ≥ area(C_B) is a certified area bound; Ā_B = area(B) is always admissible.
- E_B = ↑( Ā_B · M_B · c_B⁻³ · T_{K_B}(r_B) ), using any bound from Lemma 2.4.
- J_B is the outward-rounded interval sum of all contour contributions of ∂C̃_B (§5), including the endpoint enclosures (4.4)–(4.5) and, for rational pieces, the Gauss–Legendre values only.
- E_quad,B = ↑( c_B⁻³ · Σ_{rational spans of ∂C̃_B} C_{q_r} h^{2q_r+1} M_{2q_r,I} ).

Define the global quantities

    J_contour = outsum_B ( [c_B⁻³] ⊗ J_B ),                                                    (7.1)
    E_recip = ↑ Σ_B E_B,        E_quad = ↑ Σ_B E_quad,B,                                       (7.2)
    E_tot = ↑( E_recip + E_quad + E_tan + E_∂ ),                                              (7.3)
    Φ_cand = J_contour ⊕ [−E_tot, E_tot],                                                      (7.4)

where [c_B⁻³] is an outward-rounded enclosure of the exact rational c_B⁻³, ⊗ is interval multiplication, and ⊕ and outsum are outward-rounded Minkowski sums in canonical order (§14).

## 8. Soundness

**Theorem RI1-SOUND.** Assume A1–A3, that all contour fragments carry the orientation supplied by the resolved arrangement, and that root isolation, hulls, jets and interval operations are certified as specified. Then

    ∬_R g du dv ∈ Φ_cand.                                                                    (8.1)

*Proof.* The chain has four links.

1. **Tube.** By Lemma 6.1, ∬_R g ∈ ∬_{R̂} g + [−E_∂, E_∂].
2. **Reciprocal.** R̂ = ⊔_B C_B up to measure-zero interfaces, so ∬_{R̂} g = Σ_B ∬_{C_B} g. By Corollary 2.5, ∬_{C_B} g ∈ c_B⁻³ ∬_{C_B} f_{B,K_B} + [−E_B, E_B].
3. **Clipping.** By Lemma 4.2, Σ_B c_B⁻³ ∬_{C_B} f_{B,K_B} ∈ Σ_B c_B⁻³ ∬_{C̃_B} f_{B,K_B} + [−E_tan, E_tan].
4. **Contour.** Each ∂C̃_B is a closed loop, so by Lemma 4.1 ∬_{C̃_B} f_{B,K_B} = ∮_{∂C̃_B} Q_{B,K_B} dv. Polynomial pieces are integrated exactly over the reals (§5.2); crossing endpoints are enclosed by (4.4)–(4.5); rational pieces lie within their Gauss–Legendre value plus the remainder (5.3). Hence c_B⁻³ ∮_{∂C̃_B} Q dv ∈ [c_B⁻³] ⊗ J_B + [−E_quad,B, E_quad,B].

Summing over B and composing the four links gives ∬_R g ∈ J_contour + [−E_tot, E_tot].

Every finite-precision operation is an inclusion-preserving directed-rounded interval extension (§13). Replacing each exact intermediate value by its outward enclosure therefore preserves every inclusion above, which proves (8.1). ∎

## 9. Width certification and budget allocation

**Certification test.** RI1 SHALL certify by testing the computed width of the final interval:

    ↑( φ⁺_cand − φ⁻_cand ) ≤ η.                                                               (9.1)

The decomposition

    wid Φ_cand ≈ W_contour + 2 (E_recip + E_quad + E_tan + E_∂),     W_contour := wid J_contour,   (9.2)

is used only to steer refinement. It is not itself the certificate, because the outward rounding in (7.3)–(7.4) adds width not accounted for in its terms. W_contour includes arithmetic width, validated node and weight width, and the crossing-endpoint enclosures of §4.3.

**Residual budget.**

    β = ↓( η − 2 E_∂ ).                                                                       (9.3)

If β ≤ 0, the requested width is impossible under the currently certified tubes, and RI1 SHALL return `ResolvedFluxUncertified(Φ_best, BoundaryTubeFloorExceedsBudget)` without reciprocal, quadrature or precision refinement.

**Canonical allocation.** Refinement drives each term to its target:

| Term | Target | Refined by |
|---|---|---|
| E_recip | ≤ β/8 | raising K_B; tighter Ā_B |
| E_quad | ≤ β/8 | more rational spans (5.5) |
| E_tan | ≤ β/8 | higher root-isolation precision |
| W_contour | ≤ β/4 | higher working precision; tighter crossing isolation |

Then 2(β/8 + β/8 + β/8) + β/4 = β, so wid Φ_cand ≤ 2E_∂ + β ≤ η up to final-rounding slack. If (9.1) still fails only because of that slack, the next precision step resolves it.

Local reciprocal budgets MAY be distributed proportionally to Ā_B, and rational-arc budgets proportionally to parameter length, provided the totals meet the table. The allocation rule SHALL be deterministic.

## 10. Reciprocal order bound

After reciprocal-ready subdivision r_B ≤ 1/2 for every leaf. Let M_n = |H_{[0,1]²}(n)|. By hull nesting M_B ≤ M_n; by A1 c_B ≥ a_B ≥ w_lo; with Ā_B = area(B) the areas sum to 1. Hence, for a common order K,

    E_recip ≤ (M_n / w_lo³) · T_K(1/2) = (M_n / w_lo³) · (K² + 7K + 14) / 2^{K+1}.            (10.1)

It suffices to take

    K_η = min { K ≥ 0 : (M_n / w_lo³) (K² + 7K + 14) / 2^{K+1} ≤ β/8 },                       (10.2)
    K_η = O( log X + log log X ),     X = M_n / (β w_lo³).                                     (10.3)

The implementation SHOULD choose smaller local orders K_B from the per-box bound E_B; (10.2) is the global termination bound.

## 11. Termination

**Definition 11.1 — RI1 nondegeneracy.** A resolved face is RI1-nondegenerate at budget η if:

1. w_lo > 0 (A1, possibly after the pre-subdivision of §3.1);
2. every rational boundary denominator has a certified positive lower bound (A3);
3. the resolved trace-tube certificate A2 holds;
4. 2 E_∂ < η.

Λ_W is finite automatically for polynomial W. Interval jets of rational arcs become finite after finitely many span subdivisions, because H ≥ h_γ > 0 and interval enclosures of polynomials converge under subdivision.

**Canonical staged refinement.** RI1 refines in four stages, each of which fixes the quantities later stages depend on.

1. **Conditioning.** Subdivide to reciprocal readiness (§3). Fixes leaves, c_B, r_B, M_B.
2. **Order.** Raise each K_B until E_recip ≤ β/8. E_B depends only on stage-1 data and K_B.
3. **Spans.** With Q_{B,K_B} fixed, subdivide rational arcs until E_quad ≤ β/8.
4. **Precision.** Raise working precision and root-isolation precision along the fixed sequence p₀, 2p₀, 4p₀, … until E_tan ≤ β/8 and W_contour ≤ β/4, then test (9.1).

Arbitrary-precision directed rounding is required for termination at arbitrary η. A fixed-binary64 implementation cannot be proved to terminate for arbitrarily small η; below its rounding floor it SHALL refuse with `PrecisionLimitExceeded`.

**Theorem RI1-TERM.** On every RI1-nondegenerate face, with unbounded deterministic work and arbitrary precision, the staged refinement terminates with wid Φ ≤ η.

*Proof.*

1. Stage 1 terminates at finite depth by Lemma 3.3 (and §3.1 if used).
2. Stage 2 terminates because T_K(1/2) → 0 geometrically by (2.9), so (10.2) has a finite solution.
3. Stage 3 terminates because each rational piece has a compact parameter interval and positive denominator, so after finitely many subdivisions the jets are finite, and by (5.5) the remainder decays as J^{−2q_r}.
4. Stage 4 terminates because, with leaves, orders and spans fixed, the arithmetic expression graph is finite. Its outward enclosure width tends to zero with precision. Simple-root isolation intervals shrink to points, so the endpoint enclosures (4.4)–(4.5) vanish. Unresolved clusters contract to their multiple roots, so area(Z) → 0 and E_tan → 0.

Condition 4 of Definition 11.1 gives β > 0, so all targets are positive and are met after finitely many steps. The final rounding slack also tends to zero with precision, so (9.1) eventually holds. ∎

## 12. Runtime bound

With κ_W = Λ_W / w_lo, Lemma 3.3 gives J_W = O(log⁺ κ_W) and N_B = O(1 + κ_W²). Accuracy enters the rational-surface work only through K_η = O(log(1/β)); algebraic dependence on η arises only from genuinely rational boundary arcs.

**Degrees.** With (e_u, e_v) = deg n ⪯ (3d_u − 1, 3d_v − 1),

    D_u = e_u + K_η d_u,        D_v = e_v + K_η d_v.                                          (12.1)

**Boundary fragments.** A degree-s polynomial or rational arc not coincident with a grid line meets each grid line in at most s points. At uniform depth J_W there are 2(2^{J_W} − 1) interior grid lines, so the number of arc fragments satisfies

    L_arc ≤ L₀ + 2 L₀ s_max (2^{J_W} − 1),                                                    (12.2)

where L₀ is the number of input arcs. Box-edge segments add at most 4 N_B further fragments.

**Cost table.** Costs are for dense direct tensor-product arithmetic, per unit stated.

| Step | Cost | Unit |
|---|---|---|
| Build S_{B,K} by repeated multiplication by z_B | O(d_u² d_v² K³) | per leaf |
| Form f_{B,K} = n · S_{B,K} | O(e_u e_v d_u d_v K²) | per leaf |
| Antiderivative (4.2) | O(D_u D_v) | per leaf |
| Polynomial fragment, Gauss–Legendre | O(s (D_u + D_v) · D_u D_v) | per fragment |
| Rational fragment, fixed q_r | O(J_γ · q_r · D_u D_v) plus jet cost | per fragment |

For fixed CAD degree the reciprocal stage is T_recip = O(N_B K_η³). For a rational fragment of parameter length ℓ_γ and budget ε_γ,

    J_γ = O( ( M_{2q_r} ℓ_γ^{2q_r+1} / ε_γ )^{1/(2q_r)} ),    for q_r = 2:  O( (M₄ ℓ_γ⁵ / ε_γ)^{1/4} ).   (12.3)

RI1 introduces no two-dimensional accuracy-driven quadrature factor. Arbitrary-precision arithmetic multiplies all costs by the bit-complexity of the final precision step, which is logarithmic in 1/η for well-conditioned inputs.

## 13. Directed-rounding semantics

If an exact real operation F acts on values known to lie in intervals X₁, …, X_n, the implementation SHALL compute an interval extension 𝐅(X₁, …, X_n) with F(x₁, …, x_n) ∈ 𝐅(X₁, …, X_n) for all x_i ∈ X_i. Lower endpoints round toward −∞; upper endpoints round toward +∞. No nearest-rounded scalar may enter a proof-critical bound.

This applies to: Bernstein hull endpoints when stored in floating form; the enclosure of c_B⁻³; reciprocal-tail evaluation; interval powers and quotients; derivative jets; root-isolation intervals and their images F_I, V_I; Gaussian nodes and weights; contour accumulation; tube and ambiguity-cell areas; and the final Minkowski sums.

Operations the spec designates as exact (Bernstein differentiation, multiplication, subdivision at dyadic or rational parameters, antiderivatives, Horner construction of S_{B,K}) SHALL be performed in exact rational or dyadic arithmetic and never rounded.

## 14. Determinism

The implementation SHALL fix:

1. dyadic subdivision only, including §3.1 pre-subdivision;
2. Morton leaf order, lexicographic tie-breaking, and child order (u⁻,v⁻), (u⁺,v⁻), (u⁻,v⁺), (u⁺,v⁺);
3. ascending canonical boundary-arc ID, then ascending parameter-span order;
4. the threshold r_\* = 1/2 and the rational Gauss order q_r;
5. the root-isolation algorithm, its representative choice t̃, and the canonical decision rule for unresolved clusters (§4.4);
6. the polynomial-arc integration method of §5.2;
7. the budget allocation rule (§9) and the staged refinement order (§11);
8. the precision sequence p₀, 2p₀, 4p₀, …;
9. the interval library and rounding mode.

No randomization or value-dependent parallel reduction order is permitted. Parallel evaluation MAY be used if results are accumulated afterwards in canonical order. For a fixed platform, arithmetic library and build configuration, returned endpoints and refusal metadata SHALL be bit-reproducible.

## 15. Dispatch paths

**Requirement RI1-POLY (normative).** If every Bernstein coefficient of W is exactly 1, RI1 SHALL dispatch directly to the landed polynomial Green operator. Then W ≡ 1, P = N, and

    g = n = (1/3) det(N, N_u, N_v) = (1/3) N · (N_u × N_v),     ∬_R g = ∮_{∂R} Q dv,  ∂_u Q = n.   (15.1)

No reciprocal approximation, weight subdivision, reciprocal remainder, grid clipping or ambiguity cell is introduced. The result SHALL equal the existing polynomial contour semantics, and SHALL be bit-identical when invoked through the same arithmetic path.

**Option RI1-CONST.** If every coefficient of W equals the same exact value c > 0, RI1 MAY dispatch to the polynomial operator on n and multiply the result by the outward enclosure of c⁻³. This is exact apart from that single rounding.

## 16. Partition composition

**Theorem RI1-ADD.** Let R = ⊔_{i=1}^{m} R_i up to measure-zero boundaries, with ∬_{R_i} g ∈ Φ_i for each i. Then

    ∬_R g ∈ outsum_{i=1}^{m} Φ_i.                                                              (16.1)

*Proof.* Additivity of the integral over a finite partition gives ∬_R g = Σ_i ∬_{R_i} g, which lies in the Minkowski sum Σ_i Φ_i. Rounding the lower endpoint down and the upper endpoint up yields a superset. ∎

## 17. Refinement and refusal

**Coarse enclosure.** Before expensive work, RI1 SHALL form

    G₀ = ↑( |H_{[0,1]²}(n)| / w_lo³ ),        ∬_R g ∈ Φ₀ = [−G₀, G₀],                          (17.1)

which is valid because |g| ≤ G₀ on [0,1]² and area(R) ≤ 1. A complete certified enclosure therefore exists from the start.

**Monotone retention.** Each completed refinement stage j produces a complete certified enclosure Φ_j. RI1 SHALL retain

    Φ_best,j = Φ_best,j−1 ∩ Φ_j,                                                                (17.2)

which contains the exact flux because both operands do, and is non-expanding as work proceeds. `CertifiedFlux` returns Φ_best as soon as its computed width satisfies (9.1).

**Refusal.** If a caller-defined ceiling is reached (work count, series order, subdivision depth, precision, memory), or an admission certificate is missing, RI1 SHALL return `ResolvedFluxUncertified(Φ_best, reason)`.

| Reason | Trigger |
|---|---|
| `WeightNotPositive` | upstream does not certify W > 0 |
| `BoundaryTubeTopologyMissing` | A2 unavailable |
| `BoundaryTubeFloorExceedsBudget` | β ≤ 0 in (9.3) |
| `TraceNotAlgebraic` | a nominal trace is not a polynomial or rational arc |
| `RationalArcDenominatorUncertified` | A3 unavailable for some arc |
| `DerivativeJetUncertified` | a rational-arc jet stays unbounded at the span ceiling |
| `SeriesOrderExceeded` | K_B ceiling reached |
| `SubdivisionDepthExceeded` | conditioning, positivity or span depth ceiling reached |
| `PrecisionLimitExceeded` | precision ceiling reached, including a fixed-binary64 floor |
| `WorkBudgetExceeded` | total work or memory ceiling reached |

When refusal happens before any stage completes, Φ_best = Φ₀ (or the empty-information interval (−∞, +∞) if even Φ₀ cannot be formed, as for `WeightNotPositive`). Refusal is not geometric failure and SHALL NOT be reclassified as an empty or invalid face.

## 18. Reference rational fixtures

For a parameter a > 0, use

    P_a(u,v) = ( u, v, 1/(1 + a u) ),     W = 1 + a u,     N = ( u(1 + a u), v(1 + a u), 1 ).    (18.1)

The homogeneous pair has bidegree (2, 1); W is degree-elevated accordingly. Then N_u = (1 + 2au, a v, 0), N_v = (0, 1 + a u, 0), and

    det(N, N_u, N_v) = (1 + a u)(1 + 2 a u),        g = (1 + 2 a u) / ( 3 (1 + a u)² ).        (18.2)

Using 1 + 2au = 2(1 + au) − 1,

    ∬_{[0,1]²} g = (1/3) [ (2/a) ln(1 + a) − 1/(1 + a) ].                                      (18.3)

Because g is independent of v, any face R = { (u,v) : φ₁(u) ≤ v ≤ φ₂(u) } has the one-dimensional reference value ∫₀¹ (φ₂ − φ₁)(u) g(u) du, which can be computed independently to arbitrary validated precision.

| Fixture | a | Weight hull | Root r | Conditioning | Reference ∬_{[0,1]²} g |
|---|---|---|---|---|---|
| F1 | 1 | [1, 2] | 1/3 | none required | (2 ln 2 − 1/2)/3 ≈ 0.29543145 |
| F9 | 9 | [1, 10] | 9/11 | required; Lemma 3.3 gives J_W = 4 | ((2/9) ln 10 − 1/10)/3 ≈ 0.13722853 |

## 19. Acceptance obligations

The implementation packet SHALL include at least the following tests.

1. **AT-1 Polynomial regression.** One or more W ≡ 1 faces dispatch through RI1-POLY and equal the existing polynomial contour result, bit-identically where the arithmetic path is shared.
2. **AT-2 Integrand exponent.** For F1, evaluate the constructed n and g = n/W³ at several exact rational points and assert exact equality with (18.2). This guards against the Rev. 1 exponent error.
3. **AT-3 Analytic fixture, no conditioning.** For F1 on [0,1]² and several decreasing η, assert that (18.3) lies in Φ and wid Φ ≤ η. Assert zero weight subdivisions.
4. **AT-4 Analytic fixture, with conditioning.** As AT-3 for F9. Assert that at least one split occurs and that every leaf has r_B ≤ 1/2.
5. **AT-5 Irrational crossings.** F9 on R = { 0 ≤ v ≤ u² }. Crossings with horizontal grid lines occur at u = √v₀, which is irrational. Assert containment of the 1-D reference value and wid Φ ≤ η.
6. **AT-6 Tangency.** F9 on R = { 1/2 + (u − 1/3)² ≤ v ≤ 1 }, whose lower boundary is tangent to the grid line v = 1/2 at the non-dyadic point u = 1/3. Assert that an unresolved cluster is produced, that E_tan decreases across precision steps, and that the reference value is contained.
7. **AT-7 Width monotonicity.** For η₁ > η₂ > η₃, assert that retained enclosures under (17.2) are non-expanding.
8. **AT-8 Determinism.** Repeat identical input on the same platform and build; require bit-identical endpoints and identical refinement and refusal metadata.
9. **AT-9 Partition composition.** Partition a known face into zero-overlap subfaces; assert that outsum_i Φ(R_i) contains the analytic whole-face value.
10. **AT-10 Contact-tube floor.** Supply a positive trace radius with certified A2 and choose η ≤ 2E_∂. Require `ResolvedFluxUncertified(BoundaryTubeFloorExceedsBudget)` with no reciprocal, quadrature or precision refinement performed.
11. **AT-11 Degenerate weight.** A fixture whose weight is not certified positive returns `WeightNotPositive` immediately. A second fixture with tiny positive w_lo and a finite work ceiling returns `WorkBudgetExceeded` or `SubdivisionDepthExceeded` together with the last complete certified enclosure, never an uncertified scalar.
12. **AT-12 Pre-subdivision.** A weight that is positive but has a non-positive root Bernstein coefficient, with upstream positivity certified, completes §3.1 and then certifies normally.

## 20. Architectural conclusion

RI1 SHALL NOT introduce a general two-dimensional validated rational quadrature engine. Its certified rational-face operator consists of exactly four pieces:

1. Bernstein positive-weight conditioning;
2. negative-binomial polynomialization of W⁻³ with explicit tail, applied to the reduced numerator n = (1/3) det(N, N_u, N_v);
3. Green reduction to the resolved parameter boundary, with certified clipping against the conditioning grid;
4. one-dimensional certified handling of rational arcs and contact-tube uncertainty.

For polynomial boundaries, the analytic approximation error is confined to the reciprocal tail, plus crossing-endpoint and tangency terms that vanish with precision. For W ≡ 1 there is no grid, and the operator reduces exactly to the existing polynomial contour semantics. Accuracy dependence for the rational surface itself is logarithmic in 1/η after finite conditioning subdivision. The operator preserves typed refusal, deterministic execution, partition additivity and a complete certified enclosure at every committed refinement stage.

## Appendix A. Errata relative to Rev. 1

| Rev. 1 location | Defect | Rev. 2 resolution |
|---|---|---|
| §0.2 eq. (1), (2) | g = n/W⁴ with n = (1/3) N·m is wrong; since N·m = W² det(N,N_u,N_v), the correct form is n/W⁵, equivalently det/(3W³). Rev. 1's own fixture (89) only holds for the corrected form. | Reduced numerator n = (1/3) det(N, N_u, N_v), g = n/W³, deg n ⪯ (3d_u−1, 3d_v−1) (§0.2, Lemma 0.1). |
| §2, §3.2, §6, §10, §17 | Series, tail, tail bounds, G_ij, E_recip and G₀ all used exponent 4. | Exponent 3 throughout; T_K(1/2) = (K²+7K+14)/2^{K+1} (§2, §6, §10, §17). |
| Lemma 2.3 (18) | Ratio bound needs θ < 1, which fails at r = 1/2 for small K (K ≤ 1 with exponent 4). | Ratio bound stated with its condition; closed forms (2.8)–(2.9) and monotonicity in r offered as always-valid alternatives (§2). |
| §1.2 (9) | z_B definition lost its centre on an editing splice. | z_B(u,v) = (W(u,v) − c_B)/c_B with the canonical exact-midpoint choice (§1.2). |
| Lemma 3.1 (27) | Bound on coefficient-hull spread justified as if the hull were the range of W. | Proof via Bernstein coefficient differences and derivative coefficient hulls (Lemma 3.2). |
| Lemma 3.1 (28) | a_B ≥ w_lo holds only if w_lo is the root coefficient minimum. | A1 restated in coefficient form; positivity pre-subdivision added (§0.1, §3.1). |
| §4–§8 | Clipping of arcs to boxes treated as exact, although crossing points are irrational; tangential crossings not addressed. Theorem RI1-SOUND had an uncharged error. | Certified root isolation, endpoint enclosures (4.4)–(4.5), ambiguity cells and E_tan (§4.2–4.4); E_tan added to the enclosure and the soundness chain (§7–8). |
| §9 (63) | Width test on an additive estimate that ignores final outward rounding. | Certify on the computed width (9.1); decomposition used only for steering (§9). |
| §9 allocation | No budget for clipping terms. | Allocation β/8, β/8, β/8, β/4 over E_recip, E_quad, E_tan, W_contour (§9). |
| RI1-TERM proof | Cited "(6)" (the definition of c_B) for β > 0; refinement order unspecified. | Cites Definition 11.1 condition 4; canonical staged refinement added (§11). |
| Lemma 4.1, (36), (42) | Symbol A reused; orientation unstated; local-coordinate scale factors omitted. | Green proof uses L, M; positive orientation stated; factors h/(D_u+1) and (β−α)/(L_F+1) explicit (§4.1, §5.2). |
| §12 | Omitted n·S product cost and box-edge fragments. | Added to the cost table and fragment count (§12). |
| §3 (23) | r_\* = 1/2 called theorem-derived. | Stated as a design constant (§3.2). |
| — | — | New: c_B⁻³ kept as an exterior scalar so polynomial work stays exact (§2); optional RI1-CONST dispatch (§15); TraceNotAlgebraic refusal (§17); fixtures with a = 9 and curved or tangent boundaries; tests AT-2, AT-4, AT-5, AT-6, AT-12 (§18–19). |
