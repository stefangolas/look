# A3 Deliverable — verbatim record (external agent, relayed 2026-10-23)

*The normative adjudication is §20 of docs/TRACE_TOPOLOGY_THEORY.md
(A3-1..A3-4 binding). This file preserves the delivered text verbatim
so the proofs and checker specifications are recoverable.*

---

## Preliminaries & Atlas Interface Refinements

Before stating Propositions A3.1–A3.3, we make explicit the exact data exposed by the 4D Graph(B) certificates from §2 and verify that any differential bounds needed by the projection certificates are directly computable from the same interval machinery.

### Arithmetic and Interval Conventions

Let F ⊂ Q denote the set of dyadic floating-point numbers (or exact rationals Q). Let IF^n denote the set of axis-aligned closed boxes in R^n with endpoints in F. For an arithmetic or algebraic operation ⋆, we write fl_∇(·) and fl_△(·) for directed rounding toward −∞ and +∞, respectively, and □_out(·) for outward-rounded interval evaluation: if g : R^n → R^m is a polynomial or rational map (evaluated via Bernstein expansion or Horner form) and X ∈ IF^n, then G = □_out(g(X)) ∈ IF^m satisfies g(x) ∈ G for all x ∈ X. Set containment X ⊆ Y and strict interior containment X ⊂ int(Y) reduce to exact comparisons on endpoint coordinates in F.

### Explicit Data of a 4D Graph(B) Certificate

For each Graph(B) cell in the 4D atlas, B = U_B × S_B ∈ IF² × IF² with U_B = π_A(B) ⊂ D_P and S_B = π_B(B) ⊂ D_Q. The certificate Graph(B) guarantees the existence of a smooth parametrization of Z ∩ B by selecting one coordinate x_τ ∈ {u,v,s,t} with domain interval I_B = [τ_min, τ_max] ∈ IF and remaining three coordinates x_⊥ ∈ B_⊥ ∈ IF³ such that:

For every τ ∈ I_B, there is a unique x_⊥(τ) ∈ B_⊥ with F(τ, x_⊥(τ)) = 0, verified by a uniform Krawczyk contraction K_F(τ, B_⊥) ⊂ int(B_⊥) across all τ ∈ I_B.

**Additional Computable Field (Tangent Enclosure):** Because P and Q are rational Bézier/B-spline patches, the Jacobian DF(x) ∈ R^{3×4} has closed-form rational entries. On a Graph(B) cell, the 3×3 submatrix DF_⊥(x) with respect to x_⊥ is certified nonsingular over all of B by the Krawczyk preconditioner M_B ∈ F^{3×3} (since ‖I_3 − M_B DF_⊥(B)‖_∞ < 1). By the Implicit Function Theorem, the tangent vector to Γ_B with respect to τ is

γ'_B(τ) = ( 1 ; −DF_⊥(γ_B(τ))^{-1} ∂F/∂τ (γ_B(τ)) ).

Using the interval Neumann series / Krawczyk linear solver on M_B and □_out(DF(B)), the atlas generator can compute—and the checker can verify by outward-rounded matrix-interval arithmetic—an interval vector T_B ∈ IF⁴ such that γ'_B(τ) ∈ T_B for all τ ∈ I_B. Similarly, differentiating once more yields a certified second-derivative enclosure T^(2)_B ∈ IF⁴ containing γ''_B(τ) whenever needed (specifically for fold certification in A3.2).

### Co-dimension 1 Geometries and Non-Graceful Failure Modes

Before certifying individual arcs and crossings, note that two surface patches P and Q can meet in degenerate loci of dimension 2 (coincident surface overlap on an open subset of D_P) or dimension 0 (isolated tangential contact points). In the 4D atlas of §2, a 2D coincident surface region violates the 1D implicit-function condition everywhere on an open set, so the 4D subdivision stops in Unresolved(B) cells covering that region; similarly, an isolated tangential point fails the Krawczyk nonsingularity check and stays in an Unresolved(B) cell. The projection machinery below requires no guesswork for these cases: all Unresolved(B) cells propagate directly to planar unresolved regions via π_A(B) (see A3.3). What can occur inside certified 1D Graph(B) cells are projection degeneracies (O1–O4), which Propositions A3.1 and A3.2 resolve completely.

## Proposition A3.1 — The Projection-Crossing Certificate

### 1. Precise Statement

Let B_1 = U_1 × S_1 and B_2 = U_2 × S_2 be two (not necessarily distinct) Graph cells of the 4D atlas whose projected planar boxes intersect: U_1 ∩ U_2 ≠ ∅. Let Γ_1 = Z ∩ B_1 and Γ_2 = Z ∩ B_2 be their certified 4D curve arcs, and let C_1 = π_A(Γ_1) and C_2 = π_A(Γ_2) be their planar projections in D_P.

Suppose an apparent crossing region W_U ⊆ U_1 ∩ U_2 (W_U ∈ IF²) is identified together with sub-boxes W_1 = W_U × W_{S,1} ⊆ B_1 and W_2 = W_U × W_{S,2} ⊆ B_2. A Projection-Crossing Certificate for (B_1, B_2, W_U) resolves the interaction of C_1 and C_2 inside W_U into one of four mutually exclusive certified classes (refining the prompt's three cases by explicitly separating the trivial no-crossing filter from genuine crossings):

**Case (0) — Certified Empty Crossing (NoCross):** C_1 ∩ C_2 ∩ W_U = ∅. The planar enclosures overlapped only due to box bloat; the projected curves do not meet in W_U.

**Case (a) — Genuine 4D Meeting on Face P (GenuineMeet):** There exists a unique planar crossing point p* ∈ int(W_U) with p* ∈ C_1 ∩ C_2, and there exists a unique 4D preimage point x* = (p*, q*) ∈ Z ∩ (W_1 ∪ W_2) shared by both Γ_1 and Γ_2: Γ_1 ∩ Γ_2 ∩ π_A^{-1}(W_U) = {x*}. This occurs either because B_1 and B_2 are adjacent/overlapping Graph cells of the same 4D curve joined at x*, or because two distinct branches of Z intersect transversally in 4D at x* (Wait: if two branches of Z intersected in 4D at x*, x* could not lie in a single Graph cell by uniqueness of Z ∩ B; thus, in a valid atlas, Case (a) occurs if and only if x* lies in the certified overlap of two Graph cells representing the same 4D curve branch!).

**Case (b) — Projection Double Point (DoublePoint):** There exists a unique planar crossing point p* ∈ int(W_U) with p* ∈ C_1 ∩ C_2, lifted to two strictly distinct 4D points x_1* = (p*, q_1*) ∈ Γ_1 ∩ W_1 and x_2* = (p*, q_2*) ∈ Γ_2 ∩ W_2 with q_1* ≠ q_2*. At p*, C_1 and C_2 cross transversally in D_P, inducing a valence-4 planar arrangement vertex whose two pairs of opposite incident edges retain their disjoint 4D preimage closures W_1 and W_2.

**Case (c) — Unresolved Crossing (UnresolvedCross):** The box W_U ∈ IF² is declared an unresolved planar region enclosing any ambiguous crossing (such as a tangential planar touch where C_1 and C_2 have parallel projected tangents, a higher-order self-intersection, or a near-coincidence where q_1* and q_2* cannot be separated at working precision).

Furthermore:

**Mutual Exclusivity & Soundness:** When verified by the mechanical checker, Cases (0), (a), and (b) are pairwise mutually exclusive. Case (a) implies x_1* = x_2*, and Case (b) implies ‖q_1* − q_2*‖_∞ ≥ δ_S > 0.

**Conditional Termination Hypothesis:** If every point of C_1 ∩ C_2 is either part of a certified atlas join or a transverse planar crossing with det[π_A γ'_1(τ_1), π_A γ'_2(τ_2)] ≠ 0 and 4D separation ‖q_1* − q_2*‖_∞ ≥ δ_min > 0, then recursive dyadic subdivision of W_U with Krawczyk contraction terminates in finitely many steps inside Cases (0), (a), or (b).

### 2. Mathematical Formulation & Proof of Soundness

**Proof of Structural Dichotomy for Case (a) vs. Case (b)**

First, observe a fundamental consequence of the Graph(B) property from §2: inside any single Graph(B) cell, Z ∩ B = Γ_B is a single embedded smooth arc containing every solution of F(x)=0 in B. Therefore, two genuinely distinct 4D branches of Z can never intersect in 4D inside a Graph cell (a 4D bifurcation point violates the implicit function theorem and would force an Unresolved cell in 4D).

Consequently, suppose x_1* = (p*, q_1*) ∈ Γ_1 ∩ W_1 and x_2* = (p*, q_2*) ∈ Γ_2 ∩ W_2 project to the same planar point p* ∈ W_U:

In Case (a) (GenuineMeet): For x_1* = x_2* to hold, x* = (p*, q*) must lie in W_1 ∩ W_2 ⊆ B_1 ∩ B_2. By the Graph(B_1) and Graph(B_2) uniqueness guarantees, if there exists a common box W = W_U × W_S ⊆ B_1 ∩ B_2 such that both arcs enter and exit through the same boundary points or share a point in W, then because Z ∩ B_1 holds all zeros of F in B_1 and Z ∩ B_2 holds all zeros of F in B_2, we have

Z ∩ (B_1 ∩ B_2) = Γ_1 ∩ B_2 = Γ_2 ∩ B_1.

Thus, two projected segments C_1, C_2 can share a genuine 4D preimage point x* only at a transition (join) between two Graph cells covering the same curve component of Z (which is already certified by an atlas join certificate and introduces at most a valence-2 continuation vertex in 2D, not a 4-valent crossing!). What if the user treats a join transition vertex as a "meeting" of two segments? If B_1, B_2 carry a 4D join certificate on W ⊆ B_1 ∩ B_2 and p* ∈ π_A(W) is the boundary point dividing the chosen segment assignment of Γ_1 and Γ_2, then x_1* = x_2* by uniqueness of F=0 inside W ⊆ B_1.

(Remark on general 4D graphs: If the 4D atlas were extended to allow certified 4D branch points where two distinct 4D regular sheets meet at a known 4D vertex x*, then x_1* = x_2* = x* is certified directly by the 4D vertex enclosure. Under the strict Graph(B) definition of §2, any 4D point inside B_1 ∩ B_2 belongs to the unique zero locus Z ∩ (B_1 ∩ B_2), so W_1 = W_2 ⊆ B_1 ∩ B_2 immediately forces Γ_1 ∩ W_1 = Γ_2 ∩ W_2, certifying x_1* = x_2*!)

In Case (b) (DoublePoint): To certify that C_1 and C_2 cross transversally at a unique planar point p* ∈ int(W_U) with distinct 4D lifts x_1* ≠ x_2*, we formulate the 6D Paired-Preimage System. Define the map H : R⁶ → R⁶ on the variable y = (u, v, s_1, t_1, s_2, t_2) ∈ W_U × W_{S,1} × W_{S,2} ⊂ R⁶ by:

H(u, v, s_1, t_1, s_2, t_2) = ( P(u,v) − Q(s_1,t_1) ; P(u,v) − Q(s_2,t_2) ) ∈ R⁶.

Let Y = W_U × W_{S,1} × W_{S,2} ∈ IF⁶. Notice that a zero y* = (u*, v*, s_1*, t_1*, s_2*, t_2*) of H in Y satisfies:

- x_1* = (u*, v*, s_1*, t_1*) ∈ Z ∩ W_1 = Γ_1 ∩ W_1,
- x_2* = (u*, v*, s_2*, t_2*) ∈ Z ∩ W_2 = Γ_2 ∩ W_2, and
- π_A(x_1*) = (u*, v*) = π_A(x_2*).

**Lemma A3.1.1 (Jacobian of H and Transverse Planar Crossing)**

The 6×6 Jacobian of H at y = (u,v,s_1,t_1,s_2,t_2) is

DH(y) = [ DP(u,v)  −DQ(s_1,t_1)  0_{3×2} ; DP(u,v)  0_{3×2}  −DQ(s_2,t_2) ].

A zero y* ∈ Y of H has det DH(y*) ≠ 0 if and only if:

1. Both 4D points x_1*, x_2* are regular points of F where π_A|_{T_{x_i*}Z} has rank 1 (neither curve has a vertical tangent in (u,v)), and
2. The projected tangent lines π_A(T_{x_1*}Z) and π_A(T_{x_2*}Z) intersect transversally in R².

Proof of Lemma A3.1.1: Suppose v = (δu, δv, δs_1, δt_1, δs_2, δt_2)^T ∈ ker DH(y*) is a nonzero vector. Then:

DP(u*,v*) (δu, δv)^T − DQ(s_1*,t_1*) (δs_1, δt_1)^T = 0 and DP(u*,v*) (δu, δv)^T − DQ(s_2*,t_2*) (δs_2, δt_2)^T = 0.

Thus (δu, δv, δs_1, δt_1)^T ∈ ker DF(x_1*) = T_{x_1*}Z and (δu, δv, δs_2, δt_2)^T ∈ ker DF(x_2*) = T_{x_2*}Z. If (δu, δv) = (0,0), then at least one of (δs_i, δt_i) is nonzero, meaning π_A|_{T_{x_i*}Z} has a nontrivial kernel (a projection fold/vertical fiber). If (δu, δv) ≠ (0,0), then (δu, δv)^T ∈ π_A(T_{x_1*}Z) ∩ π_A(T_{x_2*}Z), so the two projected tangent lines in R² coincide (non-transverse planar intersection). Conversely, if either condition fails, we can construct a nonzero v ∈ ker DH(y*). ∎

**Proof of Existence, Uniqueness, and Separation in Case (b)**

Let y_0 = mid(Y) ∈ F⁶ and let M ∈ F^{6×6} be an approximate inverse of DH(y_0). Define the 6D Krawczyk operator on Y:

K_H(Y) := y_0 − M · □_out(H(y_0)) + (I_6 − M · □_out(DH(Y))) (Y − y_0).

By Brouwer's Fixed Point Theorem and the mean-value inclusion of interval arithmetic: If K_H(Y) ⊂ int(Y), then H has a unique zero y* = (p*, q_1*, q_2*) ∈ Y, and DH(y) is nonsingular for every y ∈ Y.

Because W_1 = W_U × W_{S,1} and W_2 = W_U × W_{S,2} also satisfy the **Exhaustion Condition**

Z ∩ (π_A^{-1}(W_U) ∩ B_1) ⊆ W_1 and Z ∩ (π_A^{-1}(W_U) ∩ B_2) ⊆ W_2

(certified via an Exclude certificate on (W_U × (S_1 \ W_{S,1})) and (W_U × (S_2 \ W_{S,2})), or simply by setting W_{S,1} = S_1 and W_{S,2} = S_2 if S_1 ∩ S_2 = ∅), every pair of points on Γ_1 ∩ π_A^{-1}(W_U) and Γ_2 ∩ π_A^{-1}(W_U) sharing a (u,v)-projection in W_U must correspond to a zero of H inside Y. Since y* is the unique zero of H in Y, p* = (u*, v*) is the unique crossing point of C_1 and C_2 in W_U.

**Rigorous Separation of Preimages:** If W_{S,1} ∩ W_{S,2} = ∅ (which the checker verifies via a positive ℓ_∞ gap dist_∞(W_{S,1}, W_{S,2}) ≥ δ_S > 0 on at least one of the s or t intervals), then since q_1* ∈ W_{S,1} and q_2* ∈ W_{S,2}, we immediately have q_1* ≠ q_2* and hence x_1* ≠ x_2*. Note that if B_1 = B_2 (a self-crossing of a single projected Graph cell), W_1 and W_2 are disjoint sub-boxes of B_1 with W_{S,1} ∩ W_{S,2} = ∅; in truth, a single Graph(B_1) cell with τ ∈ {u,v} can never self-cross in (u,v) because τ is already a coordinate of (u,v)! A single Graph(B_1) cell can only self-cross in (u,v) if τ ∈ {s,t}, in which case its two preimage segments have disjoint (s,t) enclosures W_{S,1} ∩ W_{S,2} = ∅.

**Correct Attribution of Incident Image Edges:** Because p* ∈ int(W_U) and C_1, C_2 have non-vanishing projected tangent vectors enclosed in disjoint angular cones K_1 = π_A(T_{W_1}) and K_2 = π_A(T_{W_2}) with 0 ∉ K_1, 0 ∉ K_2, each curve C_i enters ∂W_U at a unique certified entry segment E_i^− ⊂ ∂W_U and exits at a unique certified exit segment E_i^+ ⊂ ∂W_U, and these four boundary intervals E_1^−, E_2^−, E_1^+, E_2^+ alternate cyclically around ∂W_U. Thus the incident segments of C_1 connect across p* carrying preimage enclosure W_1, and the incident segments of C_2 connect across p* carrying preimage enclosure W_2. ∎

### 3. Certificate Data Fields for A3.1

Every A3.1 certificate Cert_A3_1 carries the following finite fields (all numbers in F, boxes in IF^k):

- cell_id_1, cell_id_2: Integer indices of the two 4D Graph cells B_1, B_2.
- W_U: Planar crossing box [u_min, u_max] × [v_min, v_max] ∈ IF².
- tag: Enum in {NoCross, GenuineMeet, DoublePoint, UnresolvedCross}.
- Conditional payload depending on tag:
  - If tag == NoCross: Either empty_intersection_axis ∈ {u,v} witnessing W_U ∩ π_A(Γ_i) = ∅ via an Exclude certificate on W_U × S_i, OR a separating linear functional (a,b,c) ∈ F³ isolating tight Bernstein hull enclosures of C_1 ∩ W_U and C_2 ∩ W_U.
  - If tag == GenuineMeet: W_S: Common Q-domain box [s_min, s_max] × [t_min, t_max] ∈ IF² such that W_U × W_S ⊆ B_1 ∩ B_2. join_cert_id: Reference to the 4D atlas join certificate covering W_U × W_S, plus the shared parameter transition value τ* ∈ I_{B_1} enclosed in W_U × W_S. complement_excludes: Finite list of 4D Exclude certificates covering (W_U × S_1) \ (W_U × W_S) and (W_U × S_2) \ (W_U × W_S), guaranteeing no secondary preimage exists above W_U in B_1 or B_2.
  - If tag == DoublePoint: W_S1, W_S2: Two boxes in IF² with W_U × W_{S,1} ⊆ B_1 and W_U × W_{S,2} ⊆ B_2. sep_coord: Coordinate index ∈ {s,t} on which W_{S,1} and W_{S,2} are strictly disjoint. y0: Midpoint vector in F⁶ of Y = W_U × W_{S,1} × W_{S,2}. M: Preconditioner matrix in F^{6×6}. entry_exit_boxes: Four pairwise disjoint boundary boxes E_1^−, E_1^+, E_2^−, E_2^+ ⊂ ∂W_U enclosing the entry and exit points of C_1 and C_2 on ∂W_U, together with 4D Krawczyk certificates on the corresponding 3D faces of W_1 and W_2. complement_excludes: Finite list of 4D Exclude certificates covering (W_U × (S_1 \ W_{S,1})) and (W_U × (S_2 \ W_{S,2})).
  - If tag == UnresolvedCross: No additional algebraic payload required; W_U itself is registered as an unresolved planar box.

### 4. Mechanical Checker Specification for A3.1

Given Cert_A3_1, the mechanical checker executes the following search-free routine:

1. Verify W_U ⊆ π_A(B_1) ∩ π_A(B_2) by exact endpoint comparison in F.
2. Branch on tag:
   - **NoCross:** Verify the attached Exclude certificate on W_U × S_1 or W_U × S_2 (evaluating the outward-rounded Bernstein range of F and confirming 0 ∉ □_out(F(W_U × S_i))).
   - **GenuineMeet:** Verify W_U × W_S ⊆ B_1 ∩ B_2; verify that join_cert_id is a valid 4D join certificate on B_1 ∩ B_2 containing W_U × W_S; and verify each box in complement_excludes is a valid Exclude certificate and that their union with W_U × W_S covers W_U × S_1 and W_U × S_2.
   - **DoublePoint:**
     a. Preimage Disjointness: Check that on sep_coord, either max(W_{S,1}) < min(W_{S,2}) or max(W_{S,2}) < min(W_{S,1}) in exact F-comparison. (If this fails, reject certificate.)
     b. Exhaustion: Verify that W_{S,1} and the S_1-projections of complement_excludes cover S_1 (and similarly for S_2), and verify 0 ∉ □_out(F(E)) for every box E in complement_excludes.
     c. 6D Krawczyk Contraction: Form Y = W_U × W_{S,1} × W_{S,2}. Using outward-rounded interval arithmetic □_out, compute H(y_0), DH(Y), and the interval vector K_H(Y). Verify componentwise that for all j ∈ {1,…,6}: max(K_H(Y)_j) < max(Y_j) and min(K_H(Y)_j) > min(Y_j).
     d. Cyclic Boundary Attribution: Verify that E_1^−, E_2^−, E_1^+, E_2^+ ⊂ ∂W_U are pairwise disjoint and ordered alternatingly (E_1^−, E_2^−, E_1^+, E_2^+) around the perimeter of ∂W_U, and verify the 3D Krawczyk inclusion on E_i^± × W_{S,i}.
   - **UnresolvedCross:** Accept W_U and add it to the arrangement's unresolved planar list U_2D.

## Proposition A3.2 — Embeddedness of Image Arcs, Folds, and Overlaps

### 1. Precise Statement

Let B = U_B × S_B be a Graph(B) cell of the 4D atlas with parameter interval I_B = [τ_min, τ_max] and 4D curve segment Γ_B = γ_B(I_B). Subdivide B along I_B if necessary into sub-cells (still denoted B) so that each sub-cell carries an Arc-Projection Certificate classifying π_A|_{Γ_B} into one of three single-arc classes, supplemented by a Pairwise Overlap Certificate for any pair of Graph cells (B_1, B_2) whose projected enclosures intersect along a 1D locus:

**Single-Arc Class (i) — Certified Injective Immersion (EmbeddedArc):** The projection π_A|_{Γ_B} : I_B → D_P is a smooth immersion (π_A(γ'_B(τ)) ≠ (0,0) for all τ ∈ I_B) and globally injective on I_B. Thus C_B = π_A(Γ_B) is a simple (non-self-intersecting) smooth planar arc and is strictly a single-valued graph v = g(u) or u = h(v) over its principal planar coordinate.

**Single-Arc Class (ii) — Certified Ordinary Fold / Cusp (FoldArc):** The interval I_B contains a unique fold point τ_f ∈ int(I_B) at which the rank of dπ_A|_{TΓ_B} drops, certified into one of two sub-types:

- **Sub-type (ii-a) — Non-Retracing Ordinary Cusp (CuspFold):** At τ_f, dπ_A(γ'_B(τ_f)) = (0,0), while the second derivative π_A(γ''_B(τ_f)) ≠ (0,0) and third derivative π_A(γ'''_B(τ_f)) are non-collinear (an ordinary A_2 semi-cubical cusp (t², t³) in D_P). The two half-arcs Γ_B^− = γ_B([τ_min, τ_f]) and Γ_B^+ = γ_B([τ_f, τ_max]) project to two simple smooth arcs C_B^−, C_B^+ meeting only at the cusp vertex p_f = π_A(γ_B(τ_f)) (C_B^− ∩ C_B^+ = {p_f}).
- **Sub-type (ii-b) — Retracing Fold (RetraceFold):** The 4D curve Γ_B projects onto a smooth 1D curve in D_P via a simple fold map τ ↦ (τ − τ_f)² along a regular planar base curve (this occurs when P(u,v) = Q(s,t) has a Q-sheet tangential fold over a smooth curve in D_P). Here C_B^− = C_B^+: the two half-arcs Γ_B^− and Γ_B^+ retrace the exact same planar curve starting from the fold endpoint p_f = π_A(γ_B(τ_f)), creating a valence-1 fold vertex p_f incident to a double-covered planar edge.

**Single-Arc Class (iii) — Unresolved Arc (UnresolvedArc):** The planar box U_B = π_A(B) is placed in the unresolved class U_2D.

**Pairwise Overlap Interaction (Mode O2: CoincidentOverlap vs. SeparatedArcs vs. UnresolvedOverlap):** Given two EmbeddedArc segments Γ_1 ⊂ B_1 and Γ_2 ⊂ B_2 parameterized over the same monotone planar coordinate u ∈ I_u (or v ∈ I_v) with disjoint Q-enclosures S_1 ∩ S_2 = ∅:

**Why Coincident Overlaps Cannot Be Certified by Approximate Interval Arithmetic Alone:** Two distinct 4D branches Γ_1, Γ_2 mapping to the exact same planar curve C_1 = C_2 over an interval u ∈ I_u represent a codimension-∞ identity c_1(u) − c_2(u) ≡ 0 on I_u. No purely numerical interval bound with positive width can distinguish c_1(u) − c_2(u) ≡ 0 from 0 < |c_1(u) − c_2(u)| < 10^{-100}.

**Rigorous Resolution:** Therefore, the certificate distinguishes:

- **SeparatedArcs:** Certified either by NoCross (C_1 ∩ C_2 = ∅) or by finitely many isolated transverse DoublePoint certificates from A3.1 (|C_1 ∩ C_2| < ∞).
- **CoincidentOverlap:** Certified algebraically in exact rational arithmetic by providing an explicit rational algebraic curve g(u,v) = 0 (g ∈ Q[u,v]) and exact rational polynomial/Lift identities proving that both Γ_1 and Γ_2 lie over g(u,v) = 0 (for example, when Q has a rational symmetry or two distinct patches Q_1, Q_2 share a boundary curve that lies on P, so P(u,v) = Q(s_1(u), t_1(u)) = Q(s_2(u), t_2(u)) reduces to zero in Q[u]). When certified, the planar arrangement records a single geometric edge e carrying an ordered list of distinct 4D preimage branches [(Γ_1, B_1), (Γ_2, B_2)].
- **UnresolvedOverlap:** Any near-coincident pair where neither SeparatedArcs nor an exact rational CoincidentOverlap certificate is available is enclosed in an unresolved planar region W_U ∈ U_2D.

### 2. Mathematical Formulation & Proof of Soundness

**Proof of Global Injectivity for EmbeddedArc (Class i)**

Let γ_B : I_B → B ⊂ R⁴ be the certified 4D curve with tangent enclosure γ'_B(τ) ∈ T_B = T_{B,u} × T_{B,v} × T_{B,s} × T_{B,t} ∈ IF⁴.

Suppose that either 0 ∉ T_{B,u} or 0 ∉ T_{B,v}. Without loss of generality, assume 0 ∉ T_{B,u} (so either min(T_{B,u}) > 0 or max(T_{B,u}) < 0).

*Immersion:* For every τ ∈ I_B, (dπ_A(γ'_B(τ)))_u = u'(τ) ∈ T_{B,u} ∌ 0, so dπ_A(γ'_B(τ)) ≠ (0,0). Hence π_A ∘ γ_B is a smooth immersion.

*Global Injectivity on I_B:* For any two distinct parameters τ_1 < τ_2 in I_B, by the Mean Value Theorem applied to the scalar coordinate function u(τ) = (π_A(γ_B(τ)))_1, there exists ξ ∈ (τ_1, τ_2) such that

u(τ_2) − u(τ_1) = u'(ξ)(τ_2 − τ_1).

Since u'(ξ) ∈ T_{B,u} and 0 ∉ T_{B,u}, we have u(τ_2) − u(τ_1) ≠ 0, which implies π_A(γ_B(τ_1)) ≠ π_A(γ_B(τ_2)).

*Graph Structure and No Self-Intersection:* Because u(τ) is strictly monotone on I_B, it has a smooth inverse τ(u) on u(I_B) = [u_min, u_max], and C_B = π_A(Γ_B) is the graph of the smooth scalar function v(u) = v(τ(u)) over [u_min, u_max]. A graph over an interval is homeomorphic to a closed interval and cannot self-intersect. ∎

(Note: Why is strict monotonicity in u or v completely general away from folds? Because any smooth planar curve with non-vanishing tangent (u'(τ), v'(τ)) ≠ (0,0) has at every point either u'(τ) ≠ 0 or v'(τ) ≠ 0. Thus, finitely many subdivisions of I_B always partition any fold-free arc into sub-arcs on which either 0 ∉ T_{B,u} or 0 ∉ T_{B,v}!)

**Characterization and Certification of Folds (FoldArc, Class ii)**

When does π_A|_{Γ_B} fail to be an immersion at τ_f ∈ I_B?

Along Γ_B, differentiating P(u(τ), v(τ)) − Q(s(τ), t(τ)) = 0 with respect to τ yields:

DP(u(τ), v(τ)) (u'(τ), v'(τ))^T = DQ(s(τ), t(τ)) (s'(τ), t'(τ))^T.

A projection fold occurs at τ_f if and only if (u'(τ_f), v'(τ_f)) = (0,0). Since γ'_B(τ_f) = (u'(τ_f), v'(τ_f), s'(τ_f), t'(τ_f)) ≠ 0 (the 4D curve Γ_B is smooth and regular with continuation coordinate τ ∈ {s,t} near a projection fold!), we have (s'(τ_f), t'(τ_f)) ≠ (0,0) and therefore:

DQ(s(τ_f), t(τ_f)) (s'(τ_f), t'(τ_f))^T = 0.

**Wait—Look at that equation!** If Q is a regular surface patch (DQ(s,t) has rank 2 everywhere on D_Q), then DQ(s,t)(δs, δt)^T = 0 has no nonzero solution (δs, δt)!

Let us state this crucial geometric theorem explicitly:

**Lemma A3.2.1 (Geometric Criterion for Projection Folds)**

Let x_f = (u_f, v_f, s_f, t_f) ∈ Z ∩ B be a regular point of the 4D curve Z (rank DF(x_f) = 3). Then π_A|_{T_{x_f}Z} : T_{x_f}Z → R² drops rank (ker dπ_A|_{T_{x_f}Z} ≠ {0}) if and only if rank DQ(s_f, t_f) < 2 (i.e., Q has a surface singularity, such as a collapsed Bézier pole/apex, at (s_f, t_f)).

*Wait: what about apparent "turning points" where u'(τ_f) = 0 while v'(τ_f) ≠ 0?* If u'(τ_f) = 0 and v'(τ_f) ≠ 0, then dπ_A(γ'_B(τ_f)) = (0, v'(τ_f)) ≠ (0,0)! That is not a drop of rank of dπ_A|_{TΓ_B}—it is simply a vertical tangent of the planar curve in the u-coordinate, where the curve remains a smooth immersion parameterized by v (0 ∉ T_{B,v})!

*What if P and Q become tangent at x_f?* If P and Q have the same tangent plane at x_f, then Im DP(u_f, v_f) = Im DQ(s_f, t_f) has dimension 2, so rank DF(x_f) = 2 < 3: that is a 4D singularity of F=0 (violating Graph(B) unless the locus is resolved or desingularized).

*And what if DQ(s_f, t_f) drops rank (or if the continuation coordinate τ simply switches between u and v at a coordinate turning point, or if a blown-up Graph cell has u'(τ_f) = v'(τ_f) = 0)?* Let us handle both phenomena so the specification is rock-solid under every possible interpretation of "fold":

- **Coordinate Turning Point (u'(τ_f) = 0, v'(τ_f) ≠ 0):** This is completely handled by Class (i) (EmbeddedArc) simply by switching the monotonicity coordinate from u to v (0 ∉ T_{B,v}) on a box enclosing τ_f! No fold vertex is even needed if 0 ∉ T_{B,v} holds across I_B.
- **Genuine Rank-0 Projection Point (u'(τ_f) = 0 and v'(τ_f) = 0 with τ ∈ {s,t}):** Here γ_B(τ) = (u(τ), v(τ), τ, t(τ)) (say τ = s). A genuine fold of π_A|_{Γ_B} occurs at s_f ∈ int(I_B) when (u'(s_f), v'(s_f)) = (0,0).

To certify Sub-type (ii-a) (CuspFold): We certify a unique zero s_f ∈ int(I_B) of u'(s) = 0 (or a blow-up direction θ(s)) with u''(s) ∈ T^(2)_{B,u} ∌ 0 on I_B, and certify via the determinant Δ(s) = u''(s)v'''(s) − u'''(s)v''(s) ∈ □_out(Δ(I_B)) ∌ 0 that the Taylor expansion of (u(s), v(s)) around s_f is a regular semi-cubical cusp. Because u''(s) has strict constant sign on I_B, u(s) is strictly monotone on [s_min, s_f] and strictly monotone in the reverse direction on [s_f, s_max]. And because Δ(s) ≠ 0 on I_B, the two branches C_B^− and C_B^+ lie on strictly opposite sides of the cusp tangent line directed by (u''(s_f), v''(s_f)), proving C_B^− ∩ C_B^+ = {p_f}!

To certify Sub-type (ii-b) (RetraceFold): When Q(s,t) factors through an involution σ(s,t) across the fold line (e.g. a symmetric patch or double cover) so that (u(s), v(s)) retraces the exact same planar trajectory on [s_min, s_f] and [s_f, s_max], an exact rational involution certificate σ with Q(σ(s,t)) ≡ Q(s,t) and u''(s) ∈ T^(2)_{B,u} ∌ 0 certifies that C_B^− and C_B^+ coincide as a double-covered smooth arc terminating at p_f.

**Proof of Soundness and Consumption of Mode O2 (CoincidentOverlap)**

Suppose two EmbeddedArc segments Γ_1 ⊂ B_1 and Γ_2 ⊂ B_2 carry a CoincidentOverlap certificate over u ∈ I_u = [u_min, u_max]. The certificate provides an exact rational polynomial g(u,v) ∈ Q[u,v] such that:

1. On U_1 = U_2 = I_u × I_v, ∂g/∂v ≠ 0 (certified by 0 ∉ □_out(∂_v g(U_1))) and g(u, v_min)·g(u, v_max) < 0 across I_u, so g(u,v) = 0 defines a unique smooth simple curve C_g ⊂ U_1.
2. For each i ∈ {1,2}, an exact algebraic reduction (e.g., resultant or Gröbner cofactor identity g(u,v) = Σ_{k=1}^3 a_{i,k}(u,v,s,t) F_k(u,v,s,t) with a_{i,k} ∈ Q[u,v,s,t]) proves that for every (u,v,s,t) ∈ Z ∩ B_i, g(u,v) = 0.

Therefore, C_1 = π_A(Γ_1) ⊆ C_g and C_2 = π_A(Γ_2) ⊆ C_g. Since both Γ_1 and Γ_2 span the full interval I_u, we have C_1 = C_2 = C_g.

**What the Planar Arrangement Records and Consumes for Adjacent 2D Cell Classification:**

In the planar arrangement on D_P, the coincident curve C_1 = C_2 is represented as a single planar edge e endowed with a multiplicity-2 preimage list [(Γ_1, B_1, ε_1), (Γ_2, B_2, ε_2)], where ε_i ∈ {−1, 0, +1} is the transversality parity of branch i:

*Why does multiplicity matter for Boolean classification?* Because face P is being classified against the solid bounded by surface Q. A point (u,v) ∈ D_P crosses the boundary of solid Q whenever P(u,v) passes from the interior of solid Q to the exterior of solid Q. If two distinct patches (or two sheets of Q) Q(s_1,t_1) and Q(s_2,t_2) both intersect P(u,v) along the same curve e ⊂ D_P (for instance, an edge of solid Q where two faces of Q meet and slice through P, or a self-intersection of ∂Q slicing P), then crossing e in D_P simultaneously crosses both sheets Γ_1 and Γ_2! Specifically, each preimage branch (Γ_i, B_i) carries the normal orientation sign σ_i = sign det[DP(u,v) n_e, N_Q(s_i, t_i)] ∈ {−1, +1} (where n_e is the planar normal to e in D_P and N_Q is the outward normal of solid Q at (s_i, t_i)). When moving across e from an adjacent 2D cell f_− to f_+, the local winding/inclusion number with respect to solid Q changes by the sum of the local intersection indices across all preimage branches on e (or, for stitched B-rep faces of Q, transitions across the shared edge of Q). Recording the full preimage list [(Γ_1, B_1), (Γ_2, B_2)] on e ensures that no sheet crossing is dropped or miscounted.

### 3. Certificate Data Fields for A3.2

Every 4D Graph(B) cell (or sub-cell after parameter splitting) carries a single-arc certificate Cert_A3_2_Arc:

- cell_id: Integer index of B = U_B × S_B, with parameter coordinate τ and interval I_B.
- arc_tag: Enum in {EmbeddedArc, CuspFold, RetraceFold, UnresolvedArc}.
- Payload by arc_tag:
  - If arc_tag == EmbeddedArc: mono_coord ∈ {u,v} (the planar coordinate along which π_A(Γ_B) is strictly monotone). M_B: 3×3 Krawczyk preconditioner matrix in F^{3×3} for DF_⊥(B). T_B: Certified tangent interval vector in IF⁴. end_boxes_2D: Pair of planar endpoint boxes V_min, V_max ∈ IF² enclosing π_A(γ_B(τ_min)) and π_A(γ_B(τ_max)).
  - If arc_tag == CuspFold: tau_coord: Must be in {s,t}. I_fold: Sub-interval [τ_f^−, τ_f^+] ⊂ int(I_B) enclosing the fold parameter τ_f. V_fold: Planar vertex box in IF² enclosing p_f = π_A(γ_B(τ_f)). Krawczyk_fold: 4D Krawczyk certificate for the augmented system (F(x)=0, u'(τ)=0, v'(τ)=0) (where applicable via blow-up parameter) on B, plus interval enclosures T^(2)_B, T^(3)_B ∈ IF⁴ of γ''_B(I_B) and γ'''_B(I_B).
  - If arc_tag == RetraceFold: I_fold, V_fold, T2_B as above, plus involution_poly specifying the exact rational involution σ(s,t) with Q(σ(s,t)) ≡ Q(s,t).
  - If arc_tag == UnresolvedArc: Encloses U_B = π_A(B) in U_2D.

Additionally, for any pair of EmbeddedArc cells (B_1, B_2) with overlapping planar enclosures not already resolved by A3.1 NoCross or DoublePoint, a pairwise certificate Cert_A3_2_Overlap:

- tag: Enum in {CoincidentOverlap, UnresolvedOverlap}.
- If tag == CoincidentOverlap: g_poly: Exact rational polynomial g(u,v) ∈ Q[u,v] (given by exact rational coefficient array). cofactors_1, cofactors_2: Exact rational polynomial arrays a_{i,1}, a_{i,2}, a_{i,3} ∈ Q[u,v,s,t] for i ∈ {1,2} witnessing g(u,v) ≡ Σ_{k=1}^3 a_{i,k} F_k in Q[u,v,s,t] (after clearing rational Bézier denominators). W_S1, W_S2: Disjoint Q-domain boxes in IF² with sep_coord ∈ {s,t}.

### 4. Mechanical Checker Specification for A3.2

- **For EmbeddedArc:** Using M_B and outward-rounded interval evaluation □_out(DF(B)), compute the implied tangent enclosure T̂_B = □_out(−M_B ∂F/∂τ(B) + …) and verify T̂_B ⊆ T_B. Check that the component of T_B corresponding to mono_coord ∈ {u,v} strictly excludes 0: either min(T_{B,mono}) > 0 or max(T_{B,mono}) < 0. Verify that the planar endpoint enclosures V_min, V_max contain π_A(B|_{τ=τ_min}) and π_A(B|_{τ=τ_max}) and are disjoint on mono_coord.
- **For CuspFold:** Verify the 1D Krawczyk contraction on I_fold for the zero of the tangent component, confirming τ_f ∈ int(I_B) is unique. Verify from T^(2)_B and T^(3)_B using outward-rounded arithmetic that 0 ∉ □_out(‖(u'',v'')‖_∞) and 0 ∉ □_out(u''v''' − u'''v'') on I_B. Split the arc logically at V_fold into two half-edges e^−, e^+ joining V_min to V_fold and V_fold to V_max.
- **For RetraceFold:** Verify the exact polynomial identity Q(σ(s,t)) − Q(s,t) ≡ 0 by comparing rational polynomial coefficients, and verify 0 ∉ T^(2)_{B,mono}. Record a single double-covered edge between V_min = V_max and V_fold.
- **For CoincidentOverlap:** Verify disjointness of W_{S,1} and W_{S,2} on sep_coord. Verify 0 ∉ □_out(∂_v g(U_1)) (or ∂_u g(U_1)). In exact rational polynomial arithmetic over Q[u,v,s,t], expand g(u,v) − Σ_{k=1}^3 a_{i,k}(u,v,s,t) F̃_k(u,v,s,t) (where F̃_k is the numerator of F_k) and verify that every coefficient is identically 0. Merge the two image edges into a single geometric edge carrying preimage list [(B_1), (B_2)].
- **For UnresolvedArc or UnresolvedOverlap:** Append U_B (or W_U) to U_2D.

### 5. Supplement to A3.1 & A3.2 — Handling Failure Mode (O4): Boundary Tangency on ∂D_P

To ensure the completeness transfer theorem (A3.3) covers failure mode (O4) (where a projected arc π_A(Γ_B) touches the rectangular boundary ∂D_P tangentially, or enters/exits ∂D_P), we require a Boundary-Incidence Certificate (Cert_Boundary_2D) for every Graph(B) cell whose planar box U_B intersects ∂D_P:

Remember that ∂D = (∂D_P × D_Q) ∪ (D_P × ∂D_Q).

- If Γ_B reaches ∂D_P × int(D_Q), that is already a boundary point of ∂D, where §2 guarantees Γ_B terminates transversally! Transverse termination on ∂D_P × int(D_Q) means that if u = u_min (or u_max, v_min, v_max) is the active wall of ∂D_P, then u'(τ) ≠ 0 at the endpoint, so the projected curve C_B also terminates transversally on ∂D_P.
- How, then, can failure mode (O4) (tangential touch of C_B with ∂D_P) happen if Γ_B is transversal to ∂D? It could only happen if an interior point of Γ_B (or an endpoint on ∂D_P × ∂D_Q) touches ∂D_P, which is impossible for an interior point of D because ∂D_P × D_Q ⊂ ∂D!
- What if Γ_B terminates on D_P × ∂D_Q (the boundary of face Q's domain) at a point (u*, v*, s*, t*) where (u*, v*) ∈ int(D_P), or where (u*, v*) ∈ ∂D_P (a corner of D), or what if C_B runs nearly parallel to ∂D_P before exiting on D_P × ∂D_Q?

Let us classify every interaction of C_B with ∂D_P:

- **InteriorOfDP:** U_B ∩ ∂D_P = ∅. The arc stays strictly inside int(D_P). (Note: if Γ_B terminates on int(D_P) × ∂D_Q, its projection C_B has an endpoint inside int(D_P)! Wait: in a closed solid B-rep, an intersection curve only ends on ∂D_Q where it transitions to the adjacent face Q' of solid B; for a single surface pair (P,Q), an endpoint of Z on int(D_P) × ∂D_Q projects to a valence-1 endpoint in int(D_P), whereas an endpoint on ∂D_P × D_Q lies on ∂D_P.)
- **TransverseBoundaryEnd:** C_B meets ∂D_P at a single endpoint p* ∈ ∂D_P \ Corners(D_P) where the normal component of π_A(γ'_B(τ)) with respect to the wall of ∂D_P is certified non-zero (0 ∉ T_{B,wall_normal}), and C_B \ {p*} ⊂ int(D_P).
- **UnresolvedBoundary:** Any box U_B intersecting ∂D_P where C_B touches ∂D_P tangentially (0 ∈ T_{B,wall_normal} at ∂D_P), hits a corner of D_P, or fails TransverseBoundaryEnd is placed in U_2D.

## Proposition A3.3 — The Completeness Transfer Theorem

### 1. Precise Statement

Let A_4D be a certified 4D atlas on D = D_P × D_Q consisting of Exclude(B) cells, Graph(B) cells, and Unresolved(B) cells, together with 4D join and boundary certificates.

Define the **Unresolved Planar Region** U_2D ⊂ D_P as the union of all planar boxes coming from: Projections π_A(B) of all 4D Unresolved(B) cells; All UnresolvedCross boxes W_U from A3.1; All UnresolvedArc and UnresolvedOverlap boxes from A3.2; and All UnresolvedBoundary boxes on ∂D_P.

First, assume the **Complete Certified Regime** (U_2D = ∅). Define the **Projected Planar Arrangement** G_2D = (V, E, F) on D_P as follows:

**Vertices V = V_corner ⊔ V_bdry ⊔ V_join ⊔ V_cross ⊔ V_fold ⊔ V_end,Q:**

- V_corner: the 4 corner vertices of the rectangle D_P.
- V_bdry: the certified transverse endpoints of π_A(Z) on ∂D_P (TransverseBoundaryEnd).
- V_join: the certified 2-valent join vertices between consecutive EmbeddedArc sub-cells (including Case (a) GenuineMeet transition points and overlap split points).
- V_cross: the certified 4-valent projection double points from A3.1 Case (b) (DoublePoint).
- V_fold: the certified fold vertices from A3.2 (CuspFold of valence 2, or RetraceFold of valence 1).
- V_end,Q: the projections into int(D_P) of any 4D endpoints of Z lying on int(D_P) × ∂D_Q (note: if Q is closed or Z only exits through ∂D_P, V_end,Q = ∅).

**Edges E = E_{∂D_P} ⊔ E_Z:**

- E_{∂D_P}: the boundary segments of ∂D_P subdivided by V_corner ∪ V_bdry.
- E_Z: the certified EmbeddedArc segments between vertices of V (where each e ∈ E_Z is either a simple single-preimage arc with multiplicity μ(e) = 1, or a certified CoincidentOverlap / RetraceFold arc with multiplicity μ(e) = m_e ≥ 2 and an explicit list of m_e disjoint 4D preimage branches), plus any isolated smooth closed loops L_Z (represented by cyclic chains of V_join vertices, so every curve component of π_A(Z) contains at least two vertices in V and has no vertex-free loop edges).

**Faces F:** the connected components of D_P \ ⋃_{e ∈ E} e.

Then G_2D is complete and correct:

**(i) Exhaustive & Mutually Exclusive Point Classification:** Every point p ∈ D_P lies in exactly one of:

- a face f ∈ F, in which case π_A^{-1}(p) ∩ Z = ∅ (off the cut);
- the relative interior of a unique edge e ∈ E_{∂D_P} (or corner V_corner), with π_A^{-1}(p) ∩ Z = ∅;
- the relative interior of a unique cut edge e ∈ E_Z of certified multiplicity μ(e) = m_e ≥ 1, in which case |π_A^{-1}(p) ∩ Z| = m_e and the m_e preimages lie in the m_e distinct certified 4D branch enclosures attached to e; or
- a unique cut vertex v ∈ V \ V_corner, with its exact 4D preimage set certified by v's vertex certificate.

**(ii) Sign-Consistency / Parity Flip Across Cut Edges:** Suppose Q is an oriented surface patch with smooth unit normal N_Q(s,t) (locally defining a signed distance function d_Q : N(Q) → R in a tubular neighborhood of Q in R³, where d_Q(x) = 0 ⟺ x ∈ Q). Let e ∈ E_Z be a simple cut edge (μ(e) = 1) with 4D preimage branch Γ_e ⊂ B_e along which P intersects Q transversally (det[DP(u,v), N_Q(s,t)] is non-vanishing on B_e, i.e. the surface normal N_P(u,v) and N_Q(s,t) are not parallel: N_P × N_Q ≠ 0). Then:

- On every connected component (face) f ∈ F, the sign sign(d_Q(P(u,v))) ∈ {−1, +1} is strictly constant inside any tubular neighborhood of π_A(Z); no sign change of d_Q ∘ P can occur inside any face f ∈ F.
- For any two nearby points p_− ∈ f_− and p_+ ∈ f_+ in the faces on opposite sides of e, their lifts near Γ_e satisfy sign(d_Q(P(p_+))) = −sign(d_Q(P(p_−))).
- More generally, if e is a multiple edge (μ(e) = m_e ≥ 2) whose m_e preimage branches carry transversal intersection signs ε_1, …, ε_{m_e} ∈ {−1, +1}, each individual sheet sign d_{Q,k}(P(p)) flips across e, so the total local intersection index jumps by Σ_{k=1}^{m_e} ε_k (and the mod-2 inside/outside parity flips if and only if Σ_{k=1}^{m_e} |ε_k| = m_e is odd, assuming all ε_k ≠ 0).

**(iii) Mechanically Checkable Combinatorial Accounting Identities:** The finite certificate data satisfies two exact combinatorial conservation laws—the Lifted Arc-Multiplicity Conservation Law and the Planar Arrangement Euler–Poincaré Identity—which together hold if and only if every 4D sub-arc of the atlas is accounted for with its exact multiplicity and the planar graph (V, E, F) forms a valid topologically embedded cellular decomposition of the disk D_P.

Finally, in the **Partial Regime** where U_2D ≠ ∅, we state precisely which parts of (i)–(iii) survive and how the honest refusal propagates.

### 2. Proof of Theorem A3.3

**Proof of (i): Exhaustive Point Classification**

Let p ∈ D_P be an arbitrary point in the rectangular parameter domain of P. Consider its vertical 2D fiber in D = D_P × D_Q: π_A^{-1}(p) = {p} × D_Q ⊂ D.

Because the 4D atlas A_4D covers all of D and U_2D = ∅ implies there are no Unresolved(B) cells in A_4D, every point x = (p, q) ∈ {p} × D_Q ∩ Z lies in some Graph(B) cell of A_4D.

Suppose p ∉ ⋃_{e ∈ E_Z} e ∪ (V \ V_corner). Since every Graph(B) cell of A_4D has its curve Γ_B = Z ∩ B decomposed into finitely many certified sub-arcs whose projections are the edges E_Z and vertices V \ V_corner, we have

π_A(Z) = π_A(⋃_{B ∈ Graph(A_4D)} Γ_B) = ⋃_{e ∈ E_Z} e ∪ (V \ V_corner).

Therefore, p ∉ π_A(Z), which is equivalent to π_A^{-1}(p) ∩ Z = ∅. By definition of F = Components(D_P \ ⋃_{e ∈ E} e), p lies either in a unique open face f ∈ F or on ∂D_P \ V_bdry.

Suppose p ∈ π_A(Z). Because every pair of EmbeddedArc sub-cells (B_1, B_2) with π_A(B_1) ∩ π_A(B_2) ≠ ∅ has been certified by A3.1 and A3.2 as either disjoint (NoCross), intersecting only at certified vertices in V_join ∪ V_cross ∪ V_fold, or identically coinciding along a certified CoincidentOverlap / RetraceFold edge e ∈ E_Z, two distinct open edges e_1° ≠ e_2° in E_Z are strictly disjoint in D_P, and no open edge e° contains a vertex of V.

Thus, p lies either at a unique vertex v ∈ V \ V_corner or in the relative interior e° of a unique edge e ∈ E_Z.

If p ∈ e° where e has certified preimage branch list [(Γ_1, B_1), …, (Γ_{m_e}, B_{m_e})], then by A3.2 each π_A|_{Γ_k} is a bijection onto e, so each branch B_k contributes exactly one preimage x_k = (p, q_k) ∈ Γ_k ∩ π_A^{-1}(p). Since the Q-enclosures W_{S,1}, …, W_{S,m_e} are pairwise disjoint (sep_coord checks in A3.1/A3.2) and all other 4D cells covering {p} × D_Q are Exclude cells, x_1, …, x_{m_e} are pairwise distinct and exhaust π_A^{-1}(p) ∩ Z. Hence |π_A^{-1}(p) ∩ Z| = m_e = μ(e). ∎

**Proof of (ii): Sign-Consistency and Parity Flip Across Cut Edges**

Let e ∈ E_Z be an EmbeddedArc edge with μ(e) = 1, lifted to Γ_e ⊂ B_e = U_e × S_e. Without loss of generality, assume mono_coord is u, so inside the strip U_e = [u_min, u_max] × [v_min, v_max], the projected arc C_e = π_A(Γ_e) is the smooth graph v = c_e(u) for u ∈ [u_min, u_max], dividing U_e \ C_e into the lower region U_e^− = {(u,v) ∈ U_e : v < c_e(u)} ⊂ f_− and the upper region U_e^+ = {(u,v) ∈ U_e : v > c_e(u)} ⊂ f_+.

Let x_0 = (u_0, v_0, s_0, t_0) ∈ Γ_e with v_0 = c_e(u_0). Near (s_0, t_0) ∈ S_e, the regular surface patch Q : S_e → R³ has unit normal

N_Q(s,t) = (Q_s(s,t) × Q_t(s,t)) / ‖Q_s(s,t) × Q_t(s,t)‖.

By the Tubular Neighborhood Theorem, the map Ψ(s,t,w) = Q(s,t) + w N_Q(s,t) is a smooth diffeomorphism from S_e × (−ε, ε) onto a neighborhood N_e ⊂ R³ of Q(S_e), and the third coordinate w = d_Q(X) is the smooth signed distance to Q(S_e), satisfying d_Q(X) = 0 ⟺ X ∈ Q(S_e) and ∇d_Q(Q(s,t)) = N_Q(s,t)^T.

Now compose d_Q with P(u,v) for (u,v) near (u_0, v_0): define φ(u,v) := d_Q(P(u,v)).

*Zero Locus of φ:* We have φ(u,v) = 0 ⟺ P(u,v) = Q(s,t) for some (s,t) ∈ S_e ⟺ (u,v,s,t) ∈ Z ∩ B_e = Γ_e ⟺ v = c_e(u). Thus φ(u,v) vanishes in U_e if and only if (u,v) ∈ C_e. In particular, φ(u,v) ≠ 0 throughout U_e^− and throughout U_e^+.

*Transverse Sign Flip Across C_e:* Differentiating φ(u,v) = d_Q(P(u,v)) with respect to v at (u_0, v_0 = c_e(u_0)) by the chain rule gives:

∂φ/∂v (u_0, v_0) = ∇d_Q(P(u_0, v_0)) · ∂P/∂v (u_0, v_0) = N_Q(s_0, t_0) · P_v(u_0, v_0).

Meanwhile, along Γ_e, differentiating P(u, c_e(u)) = Q(s(u), t(u)) with respect to u and taking the inner product with N_Q(s_0, t_0) (using N_Q · Q_s = N_Q · Q_t = 0) gives:

N_Q(s_0, t_0) · (P_u(u_0, v_0) + c'_e(u_0) P_v(u_0, v_0)) = 0.

Therefore, the normal directional derivative of φ across C_e in the direction n_e = (−c'_e(u_0), 1)^T is

D_{n_e} φ(u_0, v_0) = (1 + c'_e(u_0)²) (N_Q(s_0, t_0) · P_v(u_0, v_0)).

Notice that N_Q(s_0, t_0) · P_v(u_0, v_0) = 0 would imply both N_Q · P_v = 0 and N_Q · P_u = −c'_e(u_0)(N_Q · P_v) = 0, which means N_Q(s_0, t_0) is orthogonal to both P_u and P_v, i.e., N_P(u_0, v_0) ∥ N_Q(s_0, t_0) (tangential surface contact!).

By the transversal intersection hypothesis (0 ∉ □_out(N_Q(S_e) · P_v(U_e)) when u is mono_coord), ∂φ/∂v (u, c_e(u)) has strict constant sign ε_e ∈ {−1, +1} for all u ∈ [u_min, u_max].

By the Mean Value Theorem, for any p_− = (u_0, v_−) with v_− < c_e(u_0) and p_+ = (u_0, v_+) with v_+ > c_e(u_0) near C_e:

sign(φ(p_+)) = ε_e = −sign(φ(p_−)).

*Constancy on Each Face f ∈ F:* Because every face f ∈ F is path-connected and disjoint from π_A(Z), any continuous path α : [0,1] → f has P(α(t)) ∉ Q(D_Q) for all t ∈ [0,1]. By the Intermediate Value Theorem, P(α(t)) can never cross Q(D_Q), so the inside/outside classification of P(f) with respect to solid Q is constant across all of f. ∎

**Proof of (iii): Combinatorial Accounting Identities**

Let us derive the two exact combinatorial identities that a mechanical checker verifies on the finite data of A_4D and G_2D:

**Identity 1 — Lifted Arc-Multiplicity Conservation Law (4D-to-2D Bijection Accounting):**

In the 4D atlas A_4D, let S_4D be the set of atomic 4D EmbeddedArc sub-segments produced by subdividing the Graph(B) cells at all certified vertices (joins, crossings, folds, overlap transitions, and boundary endpoints). Let N_4D = |S_4D| be the total number of atomic 4D curve segments in the atlas.

In the 2D arrangement G_2D, each interior cut edge e ∈ E_Z carries a positive integer multiplicity μ(e) ≥ 1 (where μ(e) = 1 for simple EmbeddedArc edges, μ(e) = 2 for RetraceFold edges, and μ(e) = m_e ≥ 2 for CoincidentOverlap edges).

Then every atomic 4D segment s ∈ S_4D projects onto a unique edge e = π_A(s) ∈ E_Z, and the sum of edge multiplicities in E_Z equals N_4D:

Σ_{e ∈ E_Z} μ(e) = N_4D.  (C1)

Furthermore, at every vertex v ∈ V \ V_corner, define the lifted vertex degree deg_4D(v) := Σ_{e ∈ E_Z incident to v} μ(e) (counting an edge twice if both of its endpoints are v). Then for every vertex v, deg_4D(v) satisfies the exact local conservation law:

deg_4D(v) = 2 k_int(v) + k_∂(v),  (C2)

where k_int(v) is the number of 4D preimage points x ∈ π_A^{-1}(v) ∩ Z lying in int(D) (so k_int(v) = 1 for a simple GenuineMeet join or a CuspFold/RetraceFold vertex, and k_int(v) = 2 for a DoublePoint crossing where deg_2D(v) = 4 = 2·2), and k_∂(v) is the number of 4D preimage points x ∈ π_A^{-1}(v) ∩ Z ∩ ∂D (so k_∂(v) = 1 for a TransverseBoundaryEnd on ∂D_P or an endpoint in V_end,Q). Summing (C2) over all v ∈ V \ V_corner yields the global handshaking identity:

2 Σ_{e ∈ E_Z} μ(e) = Σ_{v ∈ V \ V_corner} (2 k_int(v) + k_∂(v)) = 2 N_4D.  (C3)

*Why (C1)–(C3) close if and only if no 4D arc is missed or duplicated:* Because every 4D Graph(B) cell in A_4D is partitioned by a checked sequence of parameter intervals [τ_0, τ_1], [τ_1, τ_2], …, [τ_{r−1}, τ_r] = I_B into atomic segments in S_4D, and each atomic segment s ∈ S_4D is assigned a unique reference (e, j) with e ∈ E_Z and slot j ∈ {1, …, μ(e)}. A bijection check between S_4D and {(e, j) : e ∈ E_Z, 1 ≤ j ≤ μ(e)} together with (C1)–(C3) proves that every 4D arc of A_4D is represented in E_Z exactly once.

**Identity 2 — Planar Arrangement Euler–Poincaré Formula (Topological Completeness in D_P):**

Consider the planar graph G_2D = (V, E) embedded in the compact topological disk D_P ≅ D², where E = E_{∂D_P} ⊔ E_Z. Let:

- V = |V| be the total number of 2D vertices,
- E = |E| = |E_{∂D_P}| + |E_Z| be the total number of 2D geometric edges (counting each multiple edge e ∈ E_Z once geometrically, regardless of μ(e)),
- C = |Components(V, E)| be the number of connected components of the 1-skeleton ⋃_{e ∈ E} e (note: ∂D_P forms 1 component together with all cut arcs reaching ∂D_P, while each floating component of π_A(Z) strictly inside int(D_P) adds 1 to C),
- F = |F| be the number of connected face components of D_P \ ⋃_{e ∈ E} e, and for each face f ∈ F, let h(f) ≥ 0 be the number of interior holes (inner boundary cycles) of f, so that Σ_{f ∈ F} h(f) = C − 1.

Then by Euler's formula for a planar graph embedded in a closed disk with C connected 1-skeleton components:

V − E + F = C, or equivalently V − E + Σ_{f ∈ F} (1 − h(f)) = 1.  (C4)

Moreover, in the planar half-edge structure (Doubly Connected Edge List / DCEL) where each edge e ∈ E_Z has 2 oppositely oriented half-edges and each boundary edge e ∈ E_{∂D_P} has 1 interior-facing half-edge, the total number of interior boundary cycles B_cycles traced by the next permutation σ_next and vertex-rotation permutation σ_vert satisfies:

B_cycles = F + C − 1 = E − V + 2C − 1,  (C5)

and every half-edge belongs to a unique closed cycle whose signed turning angle (or shoelace polygon orientation on certified polyline enclosures) is +2π for the F outer face boundaries and −2π for the C−1 inner hole boundaries.

### 3. What Breaks and What Survives When U_2D ≠ ∅ (Honest Accounting of Unresolved Regions)

When one or more unresolved cells exist (U_2D ≠ ∅), the naïve global arrangement breaks in three concrete ways, and the honest certified arrangement repairs them by treating the union of boxes in U_2D as excised unresolved zones:

**What Breaks vs. Survives in (i) (Point Classification):**

- *What breaks:* Inside U_2D, the arrangement refuses to classify whether a point p ∈ U_2D lies on π_A(Z) or off π_A(Z), or how many 4D preimages it has.
- *What survives (Sound Trichotomy):* On the complement D_P \ U_2D, every 4D cell above p ∈ D_P \ U_2D is certified (Exclude or Graph), and every planar crossing and arc segment outside U_2D carries a valid A3.1 and A3.2 certificate! Therefore, every point p ∈ D_P is soundly classified into at least one (and on D_P \ U_2D, a unique) category: **Off the cut** (p ∈ f \ U_2D, certified to have π_A^{-1}(p) ∩ Z = ∅); **On the cut** (p ∈ (e ∪ V) \ U_2D, with exact certified preimage multiplicity μ(e)); or **Explicitly Unresolved** (p ∈ U_2D). Nothing is guessed.

**What Breaks vs. Survives in (ii) (Sign-Consistency Across Faces):**

- *What breaks:* Two points p_1, p_2 ∈ D_P \ (π_A(Z_cert) ∪ U_2D) that can only be connected by a path passing through an unresolved box U ∈ U_2D are no longer guaranteed to have the same inside/outside sign, because an uncertified curve segment inside U could separate them. Furthermore, if an unresolved box U ∈ U_2D sits in the middle of a face, an uncertified closed loop could in principle lie entirely inside U (though that loop cannot exit U!).
- *What survives:* If we adjoin the boundary of U_2D (subdivided into rectangular box edges E_U) to the planar arrangement so that faces F_safe are the connected components of D_P \ (⋃_{e ∈ E} e ∪ U_2D), then: Every safe face f ∈ F_safe is path-connected inside D_P \ (π_A(Z) ∪ U_2D), so the inside/outside sign sign(d_Q(P(p))) remains strictly constant on all of f! Every certified cut edge e ∈ E_Z outside U_2D still flips the sign between the two safe faces immediately adjacent to e. Only crossing the boundary ∂U_2D of an unresolved region loses sign transfer (one must evaluate an independent point-classification sample in any safe face not connected to a classified face across a certified cut edge).

**What Breaks vs. Survives in (iii) (Combinatorial Identities):**

- *What breaks:* Inside U_2D, 4D arcs may enter ∂U_2D and their internal topology is unknown, so the un-clipped Euler formula on E_Z alone no longer holds.
- *What survives (Relative / Excised Combinatorial Identities):* Terminate every certified arc e ∈ E_Z reaching ∂U_2D at a certified unresolved-interface vertex v ∈ V_{∂U} ⊂ ∂U_2D (where e crosses ∂U_2D transversally, or absorb the adjacent sub-box into U_2D until entry is transversal). Then: The Relative Lifted Arc Conservation Law holds on all certified cells outside U_2D, with V_{∂U} contributing +1 per entering 4D branch to k_∂(v) in (C2)–(C3). Replacing U_2D by a union of planar polygonal holes/faces F_U bounded by E_U, the Full Excised Planar Graph (V ∪ V_U, E ∪ E_U, F_safe ∪ F_U) on D_P still satisfies the exact Euler–Poincaré identity (C4)–(C5)!

### 4. Certificate Data Fields for A3.3

The global arrangement certificate Cert_A3_3 carries:

- **atlas_partition_table:** For every 4D Graph(B) cell in A_4D, an ordered list of parameter split intervals [τ_{B,0}, τ_{B,1}], …, [τ_{B,r_B−1}, τ_{B,r_B}] with τ_{B,0} = min(I_B) and τ_{B,r_B} = max(I_B), mapping each sub-interval bijectively to either a pair (edge_id, branch_slot) in E_Z or an unresolved_box_id in U_2D.
- **grid_cover_certificate:** A finite rectangular quadtree/grid partition of D_P \ U_2D where every 2D cell R carries pointers to the 4D Exclude and Graph cells covering R × D_Q.
- **vertices:** Array of vertex records v ∈ V, each with: v_id, v_type ∈ {Corner, Bdry, Join, Cross, CuspFold, RetraceFold, EndQ, UnresolvedBdry}; box_2D: Disjoint vertex enclosure V_v ∈ IF²; cert_ref: Pointer to the certifying A3.1, A3.2, or boundary certificate; incident_half_edges: Cyclically ordered list of outgoing half-edge IDs around ∂V_v.
- **edges:** Array of edge records e ∈ E = E_{∂D_P} ⊔ E_Z ⊔ E_U, each with: e_id, u_start, v_end, multiplicity μ(e) ≥ 1; branch_list: Array of μ(e) tuples (cell_id, sub_interval_idx, cert_A3_2_ref, orientation_sign); corridor_poly: Certified piecewise-linear interval tube / Bernstein hull T_e ⊂ D_P enclosing e \ (V_{u_start} ∪ V_{v_end}).
- **dcel_cycles and faces:** Array of face records f ∈ F_safe, each with: outer_cycle_id: ID of the positively oriented boundary half-edge cycle; hole_cycle_ids: List of negatively oriented inner boundary half-edge cycles; nesting_witness_point: A point p_f ∈ F² ∩ f for each hole cycle, with a certified horizontal ray-cast count confirming the hole lies inside outer_cycle_id and outside all other faces; solid_sign: Certified Boolean sign ∈ {−1, +1} of d_Q(P(p_f)) (or winding number with respect to solid Q).
- **unresolved_regions:** Array of boxes U ∈ U_2D and their union boundary decomposition (V_U, E_U, F_U).

### 5. Mechanical Checker Specification for A3.3

A mechanical checker verifies Cert_A3_3 in five deterministic, search-free stages:

- **Stage 1 — 4D Atlas Coverage & Partition Verification:** Verify that for every Graph(B) cell in A_4D, the intervals in atlas_partition_table start at min(I_B), end at max(I_B), and share exact endpoints τ_{B,k} in F. Verify that the map from atomic 4D segments s ∈ S_4D (outside U_2D) to pairs (e_id, branch_slot) (1 ≤ branch_slot ≤ μ(e)) is a bijection, and verify Equations (C1), (C2), and (C3) by integer arithmetic. For every 2D cell R in grid_cover_certificate, verify that R × D_Q is covered by the attached 4D Exclude and Graph cells, and that every Graph cell in that cover appears in the edges/vertices intersecting R.
- **Stage 2 — Geometric Disjointness & Cyclic Vertex Ordering:** Verify that all vertex boxes V_v (v ∈ V) are pairwise disjoint in IF². Verify that for every edge e = (u,v) ∈ E, its corridor T_e connects ∂V_u to ∂V_v and is strictly disjoint from all non-incident vertex boxes V_w (w ≠ u,v) and from all other edge corridors T_{e'} (e' ≠ e) outside V_u ∪ V_v (using outward-rounded polygon/box separation checks or A3.1 NoCross certificates on overlapping bounding boxes). At each vertex v ∈ V, verify that the entry/exit boxes of its incident_half_edges on ∂V_v are pairwise disjoint and appear in strict counterclockwise perimeter order around ∂V_v.
- **Stage 3 — DCEL Permutation & Euler–Poincaré Verification:** From the vertex cyclic orders σ_vert and twin half-edge pairing σ_twin, form σ_next = σ_vert^{-1} ∘ σ_twin and verify that partitioning the half-edges into orbits of σ_next yields the exact set of cycles in dcel_cycles. Compute the connected components C of (V, E) (via a read-only union-find pass or checking component labels on V), verify nesting_witness_point ray-crossings for the C−1 hole cycles, and verify the exact integer identities (C4) and (C5): V − E + F = C and B_cycles = F + C − 1.
- **Stage 4 — Sign-Flip & Face Classification Consistency:** For every simple transversal cut edge e ∈ E_Z, verify from its attached Graph(B) and surface normal enclosures that 0 ∉ □_out(N_Q(S_e) · P_⊥(U_e)) (confirming transversal surface intersection) and check that the two incident faces f_−, f_+ on opposite sides of e have solid_sign(f_+) = −solid_sign(f_−).
- **Stage 5 — Unresolved Propagation Check (when U_2D ≠ ∅):** Verify that every 4D Unresolved(B) cell has π_A(B) ⊆ ⋃_{U ∈ U_2D} U, and that every A3.1/A3.2 unresolved certificate box is contained in U_2D.

### Summary Reference Table of Certificates and Failure Escalations

| Proposition & Certificate | Certified Outcome Classes | Core Algebraic Verification (Arithmetic & Comparisons Only) | Escalation to Unresolved (U_2D) |
|---|---|---|---|
| A3.1: Projection Crossing (Cert_A3_1) | NoCross, GenuineMeet (case a), DoublePoint (case b), UnresolvedCross (case c) | Case (a): W_U × W_S ⊆ B_1 ∩ B_2 + 4D join cert + complement Excludes. Case (b): Disjoint W_{S,1} ∩ W_{S,2} = ∅ + 6D Krawczyk contraction K_H(Y) ⊂ int(Y) + cyclic order of 4 entry/exit boxes on ∂W_U. | Tangential planar touch (det DH ∋ 0), multi-branch crossing, or unseparated Q-preimages (W_{S,1} ∩ W_{S,2} ≠ ∅ outside a join) → W_U ∈ U_2D. |
| A3.2: Arc Embeddedness, Folds & Overlaps (Cert_A3_2) | EmbeddedArc, CuspFold, RetraceFold, CoincidentOverlap, UnresolvedArc | EmbeddedArc: 0 ∉ T_{B,u} or 0 ∉ T_{B,v} via Krawczyk tangent enclosure. CuspFold: Unique zero of (u',v') + 0 ∉ u''v''' − u'''v''. CoincidentOverlap: Exact rational polynomial cofactor identity g(u,v) = Σ a_{i,k} F_k in Q[u,v,s,t]. | Higher-order degenerate fold (A_≥3), non-algebraic or near-coincident overlap within working precision, or tangential touch with ∂D_P → U_B ∈ U_2D. |
| A3.3: Completeness Transfer (Cert_A3_3) | Complete Arrangement (U_2D = ∅) or Excised Arrangement (U_2D ≠ ∅) | Bijection S_4D ↔ {(e,j)} + Lifted Degree Conservation Σ μ(e) = N_4D. Corridor disjointness + cyclic ∂V_v order. Planar Euler identity V − E + F = C + transversal sign-flip across E_Z. | Any 4D Unresolved(B) cell or 2D unresolved certificate propagates its planar box into U_2D; safe faces F_safe on D_P \ U_2D retain full certification. |
