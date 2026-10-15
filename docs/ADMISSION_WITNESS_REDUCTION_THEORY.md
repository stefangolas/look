# Admission Layer: Witness Reduction Theorems

> **Theory of record (2026-10-14 markdown audit).** Code comments cite this document for its definitions, theorems and proofs, and those stay authoritative where they are cited. Its program framing, packet plan and status lines are historical; the active program is `docs/CSG_REALIZATION_BUILD_SPEC.md`. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Author: Stefan Golas, 2026-09-25. Archived verbatim as the theory of record
for `docs/WITNESS_REDUCTION_BUILD_SPEC.md` (owner-authored; adopted after
orchestrator verification).

## 0. Scope and standing assumptions

Five results are proved here: shared derivation is output-identical, clear cells can be witnessed per component, certified transversal crossings flip membership in a known direction, all of these relations compose into one labeled union-find, and projected-hull ray exclusion is sound. Speed figures in §6 are arithmetic bounds or estimates, not theorems, and are labeled as such.

Notation. D = [0,1]² is the parameter domain of a patch p ∈ A. ∂B is the certified boundary of B, the union of the patches in keep-list B. m(x) = 1[x ∈ B] for x ∉ ∂B.

Standing assumptions.

• S1 (regular solid). B is a closed regular set with ∂B = the union of its keep-list images. ℝ³ \ ∂B is the disjoint union of the open sets int B and ext B. Hence m is locally constant on ℝ³ \ ∂B.

• S2 (consistent orientation). At every point y of ∂B lying in the relative interior of exactly one patch q, off every edge, with σ_q n_q(y) ≠ 0 for n_q = q_s × q_t: ∂B is locally a C¹ embedded surface, and σ_q n_q(y) points into ext B.

• S3 (closed cells). Cells are closed dyadic squares. "Clear" means p(K) ∩ ∂B = ∅ for the closed cell K. This holds whenever the Algorithm A exclusion is computed on outward-rounded enclosures of the closed box.

• S4 (continuity). Every admitted patch is continuous on its closed domain. P1 gives this directly. P2 gives it because the denominator is bounded below by the certified min w > 0.

S1 and S2 are properties the admission layer already assumes of a certified keep-list. They are stated here only so each proof can cite them.

## 1. Shared derivation

Theorem 1 (Extensionality of shared derivation). Let Φ map an admitted configuration C to its derived representation R = Φ(C), the parsed patch set and hierarchy. Let W(R, x) be the witness functional. Suppose (a) Φ is a pure function whose output is bitwise determined by C, and (b) W reads R without mutating it. Then for every sequence of queries x₁, …, x_k, the outputs of the per-call scheme W(Φ(C), x_i) equal those of the shared scheme W(R, x_i), with R computed once, bitwise and in the same order.

Proof. By (a), every per-call evaluation Φ(C) returns the same bit pattern R. P5 gives this, since Φ has no unordered reductions and no thread-dependent accumulation. By (b), R is unchanged after each W call, so the i-th shared call receives the same input bits as the i-th per-call evaluation. W is deterministic by P5, so equal inputs give equal outputs. Counters that are part of the output are covered by the same argument, except those that count Φ invocations, which by definition differ. ∎

Corollary 1.1 (saving). The time saved is exactly (k − 1)·t_Φ, where t_Φ is the cost of one derivation. It is realized, not merely bounded, when t_Φ does not depend on cache state.

Remark (enforcement). In Rust, (b) is a type-level fact if W takes &R and R contains no interior mutability, for example no Cell, RefCell, or atomics. Sharing across threads as Arc<R> then also needs R: Sync, which holds when every field of R is Sync (for example, no Rc or raw pointers).

Proposition 1.2 (funnel ceiling from caching alone). If re-derivation is a fraction f of funnel time, removing it speeds the funnel by exactly 1/(1 − f). For the measured f ∈ [0.49, 0.59], the speedup lies in [1.96, 2.44].

Proof. The new funnel time is (1 − f)·T. The ratio is T / ((1 − f)·T) = 1/(1 − f). The endpoints are 1/0.51 = 1.96 and 1/0.41 = 2.44. ∎

## 2. Component witnessing

Definition (clear-cell graph). G_adj has one vertex per clear cell, across all patches of A. Cells K (of p) and K′ (of p′) are joined when p(K) ∩ p′(K′) ≠ ∅ is certified. Two sufficient certificates cover the common cases:

• Same patch: K ∩ K′ contains a segment of positive length. This is decidable exactly on dyadic addresses (Samet 1982 neighbor-finding).

• Across a shared edge: p and p′ meet along a certified B-rep edge with parameter correspondence φ. K contains a boundary segment τ, K′ contains a boundary segment τ′, and φ(τ) ∩ τ′ ≠ ∅.

Theorem 2 (Component witnessing). Let U be a connected component of G_adj. Then m is constant on the union of the images p(K) over K ∈ U. Consequently, one certified witness verdict at any interior point of any cell of U equals m on every cell of U.

Proof. Each closed cell is connected, and each patch is continuous (S4), so each image p(K) is connected. Each image is disjoint from ∂B because the cell is clear (S3). Let K and K′ be joined by a path K = K₀, …, K_r = K′ in U. Consecutive images intersect by the definition of an edge. A union of connected sets, each meeting the next, is connected. So the union Y of images along the path is a connected subset of ℝ³ \ ∂B. m is locally constant there (S1), hence constant on Y. Any two cells of U are joined by such a path, so m is constant on the whole union. A certified witness verdict is correct at its point by the witness-validity contract, so it equals this constant. ∎

Corollary 2.1 (invariance and fallback). Every per-cell certified verdict in U equals the component verdict. Therefore the set of cells certified inside or outside cannot shrink under component witnessing. If the witness at one cell of U returns Indeterminate, a certified verdict at any other cell of U settles all of U. U is refused only if every cell's witness is refused, which is strictly weaker than the per-cell requirement.

Lemma 2.2 (determinism). The component partition depends only on G_adj, not on the order in which union-find merges are performed. Fix a canonical total order on cells, lexicographic in (patch index, dyadic address). Choose each component's representative as its minimum after all merges, witness at the representative's center, and retry cells in canonical order. Then the verdicts and counters are identical across runs and thread counts, so P5 holds.

Proof. Connected components of a graph are unique. Union-find computes them for any merge order, and a parallel union-find with nondeterministic merge order still returns the same partition. Representatives, witness points and retry order are then functions of the partition and the canonical order alone. ∎

## 3. Crossing propagation

Theorem 3 (Certified transversal crossing). Let K⁻ and K⁺ be clear cells of p, and let c: [0,1] → D be a continuous path with c(0) ∈ K⁻ and c(1) ∈ K⁺. Assume:

• H1 (single contact). There is exactly one t* ∈ (0,1) with p(c(t*)) ∈ ∂B.

• H2 (regular contact). y* = p(c(t*)) lies in the relative interior of exactly one patch q of B, at a parameter s* off every edge, with n_q(s*) ≠ 0.

• H3 (transversality). c is C¹ near t*, and δ = ⟨(p∘c)′(t*), σ_q n_q(s*)⟩ ≠ 0.

Then m(p(c(1))) = 1 − m(p(c(0))). Moreover, m(p(c(0))) = 1 if and only if δ > 0: the path exits B when it crosses along the outward normal.

Proof. p∘c is continuous (S4), and by H1 it maps [0, t*) and (t*, 1] into ℝ³ \ ∂B. Each interval is connected, so m is constant on each image (S1). Call the two values m⁻ and m⁺. It remains to find them near t*.

By H2 and S2, ∂B is a C¹ embedded surface near y*. So there is a neighborhood N of y* and a C¹ function h on N with ∂B ∩ N = {h = 0} and ∇h(y*) a positive multiple of ν = σ_q n_q(s*). Shrinking N, both {h > 0} and {h < 0} are connected. By S2, ν points into ext B, so {h > 0} ⊂ ext B and {h < 0} ⊂ int B.

Let φ(t) = h(p(c(t))) for t near t*. Then φ(t*) = 0, and φ′(t*) = ⟨∇h(y*), (p∘c)′(t*)⟩ is a positive multiple of δ, so it is nonzero by H3. Hence φ changes sign at t*, from −sign δ to +sign δ. If δ > 0, points just before t* are in int B and points just after are in ext B, so m⁻ = 1 and m⁺ = 0. The case δ < 0 is symmetric. ∎

Corollary 3.1 (certification from a 3×3 Krawczyk system). Let the path be a segment of the Traced leaf L, and define F(t, s) = p(c(t)) − q(s), a map from ℝ³ to ℝ³. Suppose:

1. Krawczyk strict inclusion holds on a box T × S, with S strictly inside the relative interior of q's domain.

2. Every other patch of B, and the rest of q's domain, is excluded on p(c(T)) by the existing hierarchy or Algorithm A.

3. The parts of the segment outside T are certified disjoint from ∂B by Algorithm A applied along the path (the corridor instrument).

Then H1–H3 hold, and sign δ = σ_q · sign det J_F over the box.

Proof. Strict inclusion certifies exactly one zero in T × S. Exclusion of every other patch and of the rest of q's domain rules out any other contact, which with (3) gives H1. S being strictly interior, together with those exclusions, gives H2. Strict inclusion also implies that every matrix in the interval Jacobian is nonsingular (Neumaier 1990; Rump 1983), so det J_F has constant, nonzero sign on the box. Compute J_F = [(p∘c)′ | −q_s | −q_t]. Then det J_F = det[(p∘c)′, q_s, q_t] = ⟨(p∘c)′, q_s × q_t⟩ = ⟨(p∘c)′, n_q⟩, which is δ/σ_q. Nonzero gives H3, and its sign gives the direction. ∎

Corollary 3.2 (orientation consistency). Along any path whose contacts all satisfy H1–H3 separately, the signs of δ₁, …, δ_k must alternate. A non-alternating sequence is a certified contradiction of S1 or S2 for this configuration. It returns a new typed refusal, orientation inconsistency, carrying the two crossings as its witness.

Proof. By Theorem 3, after crossing j the path is outside if δ_j > 0 and inside if δ_j < 0. Crossing j + 1 starts from that state, so it requires the opposite sign. ∎

Remark (monotonicity). If any hypothesis fails to certify, no crossing edge is added and the cells keep their existing verdict route. Crossing propagation therefore only adds certified relations, in the same way the ladder D only adds attempts.

## 4. Labeled union-find

Definition (augmented graph). G_aug has the vertices of G_adj. Each edge carries a label ℓ ∈ {0, 1} asserting m(K) ⊕ m(K′) = ℓ:

• every G_adj edge, with ℓ = 0;

• every pair (K⁻, K⁺) certified by Corollary 3.1, with ℓ = 1, and additionally carrying the absolute fact m(K⁻) = 1[δ > 0].

Theorem 4 (One verdict per component). Let U be a connected component of G_aug.

1. Every cycle in U has even label sum.

2. Fix a cell K₀ ∈ U. For each K ∈ U, let π(K) be the label sum mod 2 along any path from K₀ to K. Then m(K) = m(K₀) ⊕ π(K), and π(K) does not depend on the path.

3. If U contains a crossing edge, m is determined on all of U with zero witness calls. Otherwise one certified witness at any cell of U determines it.

Proof. Every edge's relation is true of m itself: label-0 edges by Theorem 2, label-1 edges by Theorem 3. Along a cycle K₀, …, K_r = K₀, XOR-ing the relations gives the label sum equal to m(K₀) ⊕ m(K₀) = 0, which proves (1). Along any path, the relations compose to m(K) = m(K₀) ⊕ (label sum). Two paths differ by a cycle of even sum, which proves (2). For (3), a crossing edge (K⁻, K⁺) fixes m(K⁻) absolutely by Theorem 3, and (2) propagates it to every cell of U. Without a crossing edge, a certified witness at any K fixes m(K), and (2) propagates it. ∎

Corollary 4.1 (refusal on contradiction). Union-find with parity (Tarjan 1975, adapted with an XOR offset per node) detects any odd cycle, or any disagreement between two absolute facts in one component, at merge time. By (1) this cannot occur when S1 and S2 hold. Such a detection is therefore a certified hypothesis failure, and it returns the typed refusal orientation inconsistency with the cycle as its witness. It is never reported as a geometric claim about the configuration.

Corollary 4.2 (exact witness count). The number of ray witnesses the layer requires is W = the number of components of G_aug that contain no crossing edge. W is at most the number of components of G_adj, which is at most the number of clear cells.

Proof. This is immediate from Theorem 4(3). ∎

Remark (what W is in practice). Components without a crossing edge are the pieces of A's boundary that touch B nowhere in a certified-transversal way. Examples are a shell entirely inside or outside B, or regions separated from every crossing only by tangential or uncertified contact. For a typical transversal Boolean, this makes W a small constant per shell. That is a structural claim about typical inputs, not a theorem.

Lemma 4.3 (determinism). Merge edges sequentially in canonical order, rank cells in the canonical order of Lemma 2.2, and take each component's representative as its minimum. Then the partition, the labels π, and the refusal witnesses are identical across runs and thread counts.

Proof. The partition is unique (Lemma 2.2), and π is path-independent by Theorem 4(2). A detected contradiction is reported as the first failing edge in canonical order, which is fixed because merges happen sequentially in that order. Sequential merging costs O(n α(n)) and is not a bottleneck. ∎

## 5. Projected-hull ray exclusion

Theorem 5 (Projected-hull exclusion). Take the ray r(λ) = x₀ + λd, λ ≥ 0, along a coordinate axis d, and let π: ℝ³ → ℝ² drop that coordinate. Let q be an admissible patch with control points Q_ij, and let Ĥ ⊂ ℝ² be any set containing conv{π(Q_ij)}, such as an outward-rounded 2D box or polygon. If π(x₀) ∉ Ĥ, the ray, and in fact the whole line x₀ + ℝd, does not meet q(D).

Proof. Write q(u) = Σ λ_ij(u) Q_ij with λ_ij = w_ij B_ij(u) / Σ_kl w_kl B_kl(u). Bernstein basis values are nonnegative and sum to 1, and weights are positive (P1 or P2). So the λ_ij are nonnegative, sum to 1, and q(D) ⊂ conv{Q_ij}. π is linear, so it maps convex combinations to convex combinations, giving π(q(D)) ⊂ conv{π(Q_ij)} ⊂ Ĥ. Every point y on the line satisfies π(y) = π(x₀) ∉ Ĥ, so no such point lies in q(D). ∎

Corollary 5.1 (hierarchy). Build a 2D hierarchy whose node sets are outward-rounded supersets of the union of their children's sets, with leaves satisfying Theorem 5. If π(x₀) lies outside a node's set, every patch below that node is excluded. The test is one-sided: containment in a node's set is "may hit," never "does hit," matching P3.

Proof. This follows by induction on depth from Theorem 5 and set inclusion. ∎

Corollary 5.2 (build once per direction). For each canonical direction d, the projected hierarchy is a pure function of (C, d). By Theorem 1, building it once per configuration and direction and sharing it immutably is output-identical to rebuilding it per query. With a fixed canonical direction set, the ray-retry contract's attempt order is unchanged, so P5 is preserved.

Remark (what remains per ray). After exclusion, each surviving patch requires solving π(q(s)) = π(x₀), which is two equations in two unknowns, plus certifying the sign of λ at each root. This is the existing witness contract restricted to 2D, where Bézier clipping applies (§6).


---

# Addendum: orchestrator/owner verification pass (2026-09-26)

The open-problem statements (O1-O5) were reviewed and settled as follows.
This addendum is normative where it amends a criterion.

## A.1 O1 refuted as a relative criterion; the absolute budget replaces it

The per-cell relative-width criterion (w/|mid| <= eps) is ill-posed for any
contact cell whose flux can vanish: rho changes sign in the cell, I -> 0, and
no sound enclosure can hold a relative bound on a quantity that can be zero.
The measured general-stage relative width 2.0 is the diagnostic: the enclosure
[~0, sup] has width sup and midpoint sup/2, giving exactly 2.0 - the general
stage is sound and correctly reporting the criterion's failure, not looseness.

**Criterion (replaces the per-cell relative width):** the admission flux
budget is the ABSOLUTE sum sum_i w_i <= eps * |V|, checked against the running
volume enclosure's magnitude (or an a priori bounding-box bound). Contact
cells close through subdivision because their covered area shrinks. The
census implements this budget; the per-cell relative width is retired.

## A.2 O1' proved for the P1 class

For unit-weight patches the volume pulls back per patch as
V = sum_p integral_{R_p} omega_p, omega_p = (1/3) S . (S_u x S_v) du dv,
polynomial. The primitive alpha_p = A(u,v) dv with
A(u,v) = integral_{u0}^{u} omega(s,v) ds is polynomial and exact; by Green's
theorem the region integral is the boundary integral over domain edges
(exact) plus certified arcs. On an arc v = phi(u) the contribution is
integral A(u, phi(u)) phi'(u) du, with phi and phi' enclosed by the Krawczyk
arc certificate (phi' in -(D_xF)^{-1} F_tau). The enclosure width is
approximately (arc length) x sup|omega| x rad(phi) - the boundary-uncertainty
strip, an intrinsic floor at the certificate's granularity. The sign of rho
never enters; no per-cell flux certificate is consumed. Caveat: exactness is
P1-only; non-unit weights make A a rational 1D integral, still enclosable by
nested validated quadrature but not exact.

Consequence: the per-cell flux question is BYPASSED for the volume
functional once A4 stage 2 lands. The P6 tolerance-policy decision is moot
for the volume; it survives only for consumers that need per-cell flux
values.

## A.3 O2 settled: explicit uniform-preconditioner bound, and a counterexample

Sufficient condition, with y = mid Y, r = rad Y, A = D_xF(Y x T),
C = (mid A)^{-1}, Delta = rad A, kappa = ||C||_inf, delta = ||Delta||_inf,
phi = ||mag F(y,T)||_inf, rho = ||r||_inf:

K(Y,T) subset int Y holds if kappa*delta < 1 AND kappa*phi/(1 - kappa*delta) < rho.

Correction to the earlier statement: the contraction condition is
kappa*delta < 1 - the Jacobian variation measured against the inverse
Jacobian, NOT multiplied by diam(Y); diam(Y) enters only through the
residual. Explicit segment bound, with g = ||F_tau||, L_xx = sup||D^2_xF||,
L_xtau = sup||D_xtauF||, w = rad T:

delta <= L_xx*rho + L_xtau*w,  phi <= g*w,  and rho = 2*kappa*g*w satisfies
the residual condition when kappa*delta <= 1/2, giving

w <= 1 / (2*kappa*(2*kappa*g*L_xx + L_xtau)),

checkable before continuation from the landed interval evaluators. Wider
segments split; T17's continuation stitches.

Counterexample (narrowing is necessary in general): F(x,tau) = R_z(tau)x - c
is regular everywhere (det = 1), but over T covering [0, pi] a single C would
need both ||I - C|| < 1 (tau = 0 block) and ||I + C|| < 1 (tau = pi block),
while ||I - C|| + ||I + C|| >= ||2I|| = 2. Impossible. This is the case the
counter `arc_continuation_steps` detects.

## A.4 O3 proved: certified transversality with a quantitative margin

Theorem. If det(d, n_p, n_q) has strict sign over the joint cell, with
n_p = S_u x S_v and n_q = q_s x q_t unnormalized, then p and q are
transversal at every intersection in the cell and both patches are regular
there. Proof: n_p parallel to n_q, or either normal zero, forces
n_p x n_q = 0, hence det = 0 - contradicting strict sign. []

Quantitative margin: sin theta >= min|det| / (||d|| max||n_p|| max||n_q||).
Polynomiality: det(d, n_p, n_q) is polynomial in (u,v,s,t); strict
coefficient-sign in the Bernstein basis certifies the cell; positive
denominators preserve the sign for P2. Completeness under subdivision: on a
transversal pair n_p x n_q is continuous and nonzero, so d = (n_p x n_q)
(cell center) certifies every sufficiently small cell. The converse fails (a
failed test is not tangency) - the sampled margin stays as fallback.

Fixture (between-samples tangency, mandated): p: z = 0; q: z =
(x-1/4)^2 + (y-1/4)^2 on [0,1]^2, sampled on {0, 1/2, 1}^2. The sampler
reports min sin theta = sqrt(1/2)/sqrt(3/2) ~= 0.577 and admits; the
certified test computes e_z x n_q = (2(y-1/4), -2(x-1/4), 0), which vanishes
at (1/4,1/4) inside the cell, so no d certifies - the test correctly refuses,
and after subdivision only the child containing (1/4,1/4) keeps refusing.
Wiring replaces the sampled admission margin as primary; sampler demoted to
fallback.

## A.5 O4 corrected: container order is necessary, not sufficient

Rust HashMap RandomState is per-process seeded (explains cross-process spread
at fixed thread count), but a canonically ordered container is NOT
sufficient: a parallel reduction (rayon par_iter().sum()) has a
thread-count-dependent reduction tree, so bitwise identity across thread
counts fails even with ordered inputs. Fix: exactly-rounded summation
(Shewchuk expansion or superaccumulator) for the volume aggregation -
order-independent by construction, more accurate; or a fixed pairwise tree
with thread-independent shape. TOPO-PAR-1 adopts exactly-rounded summation.
Diagnostic (attribution): across N processes and thread counts {1,2,4,8,16},
record the multiset of (cell_id, contribution.to_bits()); identical multisets
confine the nondeterminism to the sum; differing multisets indicate upstream
nondeterminism (cache/memo order affecting subdivision), which no container
fixes.

## A.6 O5 corrected: sandwich-mesh contract

The original contract (ii)+(i) were inconsistent: an outward enclosure along
Gamma_p necessarily covers neighboring-region points. Consistent contract:
INNER mesh triangulates the region shrunk inward by the arc enclosure
(certifiably inside R); STRIP mesh covers the band between inner and outer
chains (tagged uncertain); guarantee inner subset R subset inner u strip.
Direct generation without refitting: chord deviation <= h(b-a)/4 for
phi' in [a,b] on a chord of length h, so node offset
e_i = rad(phi) + h(b-a)/4 inward (inner) / outward (outer). Arc nodes sampled
in 3D and mapped into both parameter domains (shared seam nodes);
constrained Delaunay with chains as constraints gives no triangle crossing a
chain. Volume: V in integral_inner omega + [-integral_strip |omega|,
+integral_strip |omega|], the inner integral exact by T14; refine arc nodes
until the strip term fits the tolerance share (floor: rad(phi) x arc length,
matching A.2's intrinsic limit). If (iii) means the 3D polyhedral mesh
volume, each triangle adds the chordal term h^2/8 sup||S''|| x area.
