# Certified Topology of Patch–Patch Intersection Curves

> **Historical — program landed or suspended (2026-10-14 markdown audit).** Every packet this doc booked is now DONE or SUSPENDED in `loop/PACKETS.jsonl` (suspended rows are held behind `docs/CSG_REALIZATION_BUILD_SPEC.md`). It is kept because code, tests or scripts cite it. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Theory packet: claims, proofs of correctness, and complexity.

Status: **draft for owner review** (owner-authored 2026-09-23; committed by the
orchestrator at owner direction). Classical results (Krawczyk, implicit function
theorem, classification of 1-manifolds, Sard/semialgebraic finiteness) are cited,
not re-proved. Everything else is proved here.

Extends and partially supersedes `docs/RECURSIVE_CERTIFIED_GATE_SPEC.md`: the
landed gate's E/T/R structure is retained; this packet adds the exact cleared
control net (E2), the explicit certificate radius (S3), the fold leaf (T3),
multi-crossing pairing (P2), the canonical face store and gluing theorem (G1/G2),
totality (G3), and the dense dovetailed dodge (S1). It also DEPRIORITIZES
directional d (S2: at most a constant factor over the best coordinate — the
landed coordinate-minor T1 is already the best-coordinate version).

## 0. Setting, notation, conventions

Patches. $S_1(u,v) = N_1/W_1$ and $S_2(s,t) = N_2/W_2$ are rational tensor Bernstein patches of bidegree $(n,n)$ (bicubic: $n=3$), with control points $P_{ij}, Q_{kl}\in\mathbb R^3$ and weights $w_{ij}, w'_{kl}$:

$$N_1=\sum w_{ij}P_{ij}B_i(u)B_j(v),\quad W_1=\sum w_{ij}B_i(u)B_j(v),$$

and likewise $N_2, W_2$ for $S_2$.

Parameter box. $x=(u,v,s,t)\in B_0=\prod_{i=1}^4[a_i,b_i]\subseteq[0,1]^4$. A box $X\subseteq B_0$ is a product of closed intervals. It has side widths $w_i(X)$, width $w(X)=\max_i w_i(X)$, and center $c(X)$.

The map. The theory works with the cleared-denominator polynomial map (§1.2 shows it is equivalent)

$$G(x) = N_1(u,v)\,W_2(s,t) - N_2(s,t)\,W_1(u,v)\ :\ \mathbb R^4\to\mathbb R^3,\qquad Z = G^{-1}(0)\cap B_0 .$$

$J(x)=DG(x)\in\mathbb R^{3\times4}$. $J_{\hat k}$ denotes $J$ with column $k$ deleted.

Tangent vector. $\tau(x)\in\mathbb R^4$ is defined by $\tau_k = (-1)^k\det J_{\hat k}(x)$. Its components are the signed minors $M_k$ of the existing kernel.

Linear functional. For $d\in\mathbb R^4$, $\ell_d(x)=d\cdot x$.

Enclosures. $[\![f]\!]$ is any interval (vector or matrix) with $f(X)\subseteq[\![f]\!]$, computed with outward rounding. $|A|=\max_{a\in A}|a|$ is the magnitude of an interval, and $\mathrm w(A)$ its width.

### 0.1 Cofactor identity

Lemma 0.1. Let $M\in\mathbb R^{3\times 4}$, $\tau=\tau(M)$ as above, and $\sigma_1\ge\sigma_2\ge\sigma_3$ the singular values of $M$.

1. $\det\begin{bmatrix}M\\ d^{\mathsf T}\end{bmatrix} = d\cdot\tau$ for every $d\in\mathbb R^4$.
2. $M\tau=0$.
3. $\tau=0 \iff \operatorname{rank}M<3$. If $\operatorname{rank}M=3$, then $\tau$ spans $\ker M$.
4. $|\tau|_2=\sigma_1\sigma_2\sigma_3$.
5. If $\tau\neq0$ and $\hat\tau=\tau/|\tau|_2$, then $\sigma_{\min}\begin{bmatrix}M\\ \hat\tau^{\mathsf T}\end{bmatrix}=\min(\sigma_3,1)$.
6. For unit $d$: $\sigma_{\min}\begin{bmatrix}M\\ d^{\mathsf T}\end{bmatrix}\ \ge\ \tfrac13\,|d\cdot\hat\tau|\,\min(\sigma_3,1)$.

Proof.

1. Laplace expansion along the last row gives $\sum_k d_k(-1)^{4+k}\det M_{\hat k}=d\cdot\tau$.
2. Apply (1) with $d$ = row $i$ of $M$. The matrix then has a repeated row, so its determinant is $0$.
3. $\tau$ collects all $3\times3$ minors, so $\tau=0$ iff all of them vanish, i.e. iff $\operatorname{rank}<3$. If $\operatorname{rank}M=3$, $\ker M$ is 1-dimensional and contains $\tau\ne0$ by (2).
4. Cauchy–Binet gives $|\tau|^2=\sum_k\det(M_{\hat k})^2=\det(MM^{\mathsf T})=\prod\sigma_i^2$.
5. The rows of $M$ are orthogonal to $\hat\tau$ by (2). So $\begin{bmatrix}M\\ \hat\tau^{\mathsf T}\end{bmatrix}\begin{bmatrix}M\\ \hat\tau^{\mathsf T}\end{bmatrix}^{\mathsf T}=\mathrm{diag}(MM^{\mathsf T},1)$.
6. Write $\alpha=d\cdot\hat\tau$. Take a unit vector $v=a\hat\tau+y$ with $y\perp\hat\tau$. Then $Mv=My$ and $|My|\ge\sigma_3|y|$. Also $|d\cdot v|\ge|\alpha||a|-|y|$.
   If $|y|\ge|\alpha|/3$: $|Mv|\ge\sigma_3|\alpha|/3$.
   Otherwise $|y|<|\alpha|\le1$ gives $|y|<1/3$, so $|a|>0.94$ and $|d\cdot v|>0.94|\alpha|-|\alpha|/3>0.6|\alpha|$.
   In both cases the norm of the stacked product is at least $|\alpha|\min(\sigma_3,1)/3$. ∎

### 0.2 Choose-then-verify principle

Every floating-point quantity is a parameter, never a premise. This includes the direction $d$, a preconditioner $C$, a Krawczyk center $\tilde x$, and a split value $c$. Each theorem below holds for every value of its parameters. Soundness depends only on the enclosures being valid. Float accuracy affects only whether a certificate succeeds.

### 0.3 Cited classical results

[K] Krawczyk / Rump. Let $F:\mathbb R^n\to\mathbb R^n$ be $C^1$, $X$ a box, $\tilde x\in X$, $C\in\mathbb R^{n\times n}$. Define $$K(X)=\tilde x - CF(\tilde x)+(I-C[\![DF]\!])(X-\tilde x).$$ If $K(X)\subseteq\operatorname{int}X$, then $X$ contains exactly one zero of $F$, it lies in $\operatorname{int}X$, and $C$ and every matrix in $[\![DF]\!]$ are nonsingular. Near a nonsingular zero, iterating $X\leftarrow K(X)\cap X$ converges quadratically. (Krawczyk 1969; Rump 1983; Neumaier 1990, Ch. 5.)

[MV] Mean value, integral form. For $C^1$ $F$ and a segment $[q,p]\subseteq X$: $F(p)-F(q)=\bar J(p-q)$ with $\bar J=\int_0^1 DF(q+t(p-q))\,dt$. Every entry of $\bar J$ lies in the corresponding entry of $[\![DF]\!]$.

[IFT] Implicit function theorem / regular value theorem.

[C1] A compact 1-manifold with boundary is a finite disjoint union of closed arcs and circles, and its boundary is exactly the set of arc endpoints (Milnor, Topology from the Differentiable Viewpoint, Appendix).

[SA] Critical values of a smooth function have measure zero (Sard). A semialgebraic subset of $\mathbb R$ with empty interior is finite (Bochnak–Coste–Roy).

### 0.4 Standing assumptions

Soundness theorems use none of these; the certificates check what they need locally. Termination and complexity use:

A1 (weights): all $w_{ij},w'_{kl}>0$ (certified by E2).
A2 (regularity): $\tau\neq0$ on $Z$ ($Z$ is a regular curve; no tangential surface contact).
A3 (outer boundary): $Z$ meets $\partial B_0$ only in relative interiors of 3-faces, and transversally there.

The probe measured A2 on all 18 hard pairs: minSV ≈ 56, crossing angles 77–87°.

## 1. E — Enclosure foundations

### E1. Bernstein range enclosure and exact subdivision

Lemma E1. Let $p$ have tensor Bernstein coefficients $\{b_I\}$ over a box $X$. Then $p(X)\subseteq[\min_I b_I,\max_I b_I]$. Subdividing $X$ at any value of one coordinate (de Casteljau) yields coefficients on each child that are convex combinations of $\{b_I\}$.

Proof. On $X$ the basis functions satisfy $B_I\ge0$ and $\sum_I B_I=1$, so $p(x)$ is a convex combination of the $b_I$. The de Casteljau recurrence $b^{(r)}_i=(1-\lambda)b^{(r-1)}_i+\lambda b^{(r-1)}_{i+1}$ forms convex combinations at every step. ∎

Runtime. One univariate split costs $n(n+1)/2$ multiply-adds. A tensor split in one variable costs $\tfrac{n(n+1)}2(n+1)^{3}$. For bicubic-in-each-variable $G$ that is 384 operations per component, so $O(1)$.

### E2. Cleared denominators

Proposition E2. Assume A1.

1. $W_1\ge\min w_{ij}>0$ and $W_2\ge\min w'_{kl}>0$ on the whole domain.
2. $G=W_1W_2(S_1-S_2)$. Hence $G(x)=0\iff S_1(u,v)=S_2(s,t)$, and $\operatorname{sign}G_r=\operatorname{sign}(S_1-S_2)_r$ everywhere.
3. On $Z$: $DG=W_1W_2\,D(S_1-S_2)$. So $\tau_G=(W_1W_2)^3\tau_{S_1-S_2}$: same direction and orientation, positive scale.
4. $G$ has degree $n$ in each of the four variables. Its Bernstein coefficients on $[0,1]^4$ are, exactly,
$$g_{ijkl}=w_{ij}\,w'_{kl}\,(P_{ij}-Q_{kl}).$$

Proof.

1. $W$'s Bernstein coefficients are the weights; apply E1.
2. Direct substitution.
3. Product rule. The term $(S_1-S_2)\,D(W_1W_2)$ vanishes on $Z$, and $\tau$ is homogeneous of degree 3 in $J$.
4. $N_1W_2$ is a product of a polynomial in $(u,v)$ and one in $(s,t)$. Its tensor Bernstein coefficients are therefore the products $w_{ij}P_{ij}\cdot w'_{kl}$, with no degree elevation. The same holds for $N_2W_1$. ∎

Consequence. Every certificate in this packet can run on $G$. $G$'s control net is weighted pairwise differences of control points, so there is no evaluator and no division in the certified path. If some $w\le0$, certify $W>0$ on subboxes via positive subdivided coefficients. If $W$ changes sign, the patch has a pole: case X2.

Remark (diagnostic). For $f=N/W$, first derivatives scale like $W^{-2}$ and second derivatives like $W^{-3}$. A small-$W$ blowup would therefore also inflate $\nabla q$. The probe's $\nabla q=O(10^2)$ together with $\lambda\sim10^{21}$ and NaNs argues against small weights and toward a second-derivative evaluator defect (see E4). This is suggestive, not decisive.

### E3. Linear convergence with an explicit constant

For a polynomial $p$ in Bernstein form over $B_0$, define

$$D_i(p)=\max_I\ \frac{n_i\,|b_{I+e_i}-b_I|}{b_i-a_i}$$

This is the largest Bernstein coefficient of $\partial_ip$ on $B_0$ (by E4).

Lemma E3. For every box $X\subseteq B_0$, the Bernstein coefficients of $p$ on $X$ satisfy $\max_I b^X_I-\min_I b^X_I\le\sum_i D_i(p)\,w_i(X)$. So the E1 enclosure has width $\le L(p)\,w(X)$ with $L(p)=\sum_iD_i(p)$.

Proof. By E4, the coefficients of $\partial_ip$ on $X$ are $n_i(b^X_{I+e_i}-b^X_I)/w_i(X)$. By uniqueness of the Bernstein representation they are also the subdivided coefficients of $\partial_ip$ from $B_0$. By E1 these are convex combinations of the $B_0$ coefficients, so they are bounded by $D_i(p)$. Hence $|b^X_{I+e_i}-b^X_I|\le D_i(p)w_i(X)/n_i$. Any two multi-indices are joined by a lattice path with at most $n_i$ steps in direction $i$. Sum along the path. ∎

(The excess width over the true range is in fact $O(w^2)$ (Garloff 1986); only the linear bound is used here.)

Constants used throughout. All are read off $G$'s control net on $B_0$:

$$L_0=\max_r\sum_iD_i(G_r),\qquad L_1=\max_{r,i}\sum_jD_j(\partial_iG_r),\qquad \hat J=\max_{r,i}\max|\text{coef of }\partial_iG_r|,\qquad L_\tau=36\,\hat J^2L_1.$$

**Lemma E3′ (enclosure of $\tau$).** Compute $[\![\tau_k]\!](X)$ by interval evaluation of the $3\times3$ determinant from the E1 enclosures of $J$'s entries. Then $\mathrm w([\![\tau_k]\!](X))\le\tfrac12L_\tau\,w(X)$. For unit $d$, $\mathrm w([\![d\cdot\tau]\!](X))\le L_\tau\,w(X)$, and $|\tau(x)-\tau(y)|_2\le L_\tau w(X)$ for all $x,y\in X$.

Proof. By E1 and E3, each entry of $[\![J]\!](X)$ has magnitude $\le\hat J$ and width $\le L_1w$. For intervals, $\mathrm w(AB)\le|A|\mathrm w(B)+|B|\mathrm w(A)$. Hence a triple product has width $\le3\hat J^2L_1w$, and the 6-term determinant has width $\le18\hat J^2L_1w$. For $|d|_2=1$ we have $|d|_1\le2$. The 2-norm of a 4-vector is at most twice its ∞-norm. ∎

### E4. Derivative correctness

Lemma E4. $\frac{d}{dt}B^n_j(t)=n\big(B^{n-1}_{j-1}(t)-B^{n-1}_j(t)\big)$ on $[0,1]$. So $\partial_ip$ over $X$ has Bernstein coefficients $n_i(b_{I+e_i}-b_I)/w_i(X)$ of degree $n_i-1$ in $x_i$. Second derivatives follow by applying this twice.

Proof. Differentiate $\binom nj t^j(1-t)^{n-j}$, reindex, and use the chain rule for the affine map $[a,b]\to[0,1]$. ∎

Consequence. $J$, $\tau$ and $D^2G$ come from exact finite differences of $g_{ijkl}$. The certified path needs no separate derivative evaluator.

Test oracle. A reference Hessian of the rational patch can be computed from these via the quotient rule in interval arithmetic. Disagreement with `patch_hessian` beyond the enclosure width is an evaluator defect.

Implementation note (TOPO-E4-FLOATARM). Under §8 item 7 the float arm now consumes E4 derivatives of `G`, never `patch_hessian`:

- `bd_bridge::membership::PairNet` builds the E2(4) net `g_ijkl = w_ij w'_kl (P_ij - Q_kl)` once per candidate pair inside the seed stage and drops it when the pair resolves. `eval_deriv` and `eval_second` are the Lemma E4 first and twice-applied differences; `gradient` and `cofactor tau` read `J` and `tau_G` off it. Because `tau_G = (W1 W2)^3 tau_{S1-S2}` (E2(3)) shares direction and orientation with the rational cofactor tangent, the float search — which only needs directions and zeros — is unaffected by the positive scale.
- The pair adapter answers `e4_residual`/`e4_gradient` only when both patches are degree `(3, 3)` with strictly positive weights; otherwise the float arm stays on the landed evaluator route unchanged. The typed refusals are `non_bicubic_pair` (out of scope) and `pole_in_domain` (case X2, a non-positive weight whose subdivided coefficients are not strictly positive on the pair box).
- `characteristic::e4_propose` solves `[G(x); d.(x - x_0)]` by float Newton and PROPOSES; the landed Krawczyk containment still CERTIFIES (§0.2, choose-then-verify). The seed census gains `e4_newton_proposals`, `e4_newton_converged`, and `e4_proposal_basin` (the largest converging start radius, PROBE-2 D5's method).

Implementation note (TOPO-E4-ENTRY). The float proposal lives at one shared per-direction site, `characteristic::solve_direction_inner`, reached by BOTH dovetail entries: the whole-cell `interior_critical_seeds` (the SCT gate-bypass class, 89/119) and `interior_critical_seeds_over_domain` (the recursive gate's Residual leaves, 105/147/108/144), in the canonical C1 direction order and with identical iteration constants and Krawczyk acceptance. The census attributes the proposal by entry: `e4_newton_proposals_bypass` (whole-cell) and `e4_newton_proposals_rleaf` (Residual leaves), appended after the landed keys. On the f1/monocoque door census (2 runs, counters bit-identical excluding wall-clock) the split is 9720 bypass / 29160 R-leaf, so the R-leaf entry DOES reach the E4 arm; the earlier FLOATARM reading that it does not came from conflating the per-pair `seed_diag` route-box counter (which requires a closing certificate) with the E4 float proposal counter. The per-pair route-box proposals on 105/147/108/144 remain zero — the certified Krawczyk acceptance does not close at the gate depth (the certificate-radius/budget question, §7.4, §8 item 3), not a wiring gap.

## 2. T — Leaf certificates

### T0. Exclusion

Lemma T0. If $0\notin[\![G_r]\!](X)$ for some $r$, then $Z\cap X=\emptyset$. Immediate.

### T1. Regularity

Lemma T1. If $0\notin[\![d\cdot\tau]\!](X)$ for some $d$, then $\operatorname{rank}J=3$ on $X$. Proof. $d\cdot\tau(x)\ne0$ forces $\tau(x)\ne0$; apply Lemma 0.1(3). ∎

T1 is subsumed by T2 and is kept only as a name.

Boundary condition (H)

A box $X$ satisfies (H) when:

- $Z\cap\partial X$ is finite;
- every point of it lies in the relative interior of a 3-face $\{x_k=\beta\}\cap X$; and
- $\tau_k\neq0$ there.

F1 and F2 certify (H).

### T2. Directional monotonicity

Theorem T2. Let $d\ne0$ with $0\notin[\![d\cdot\tau]\!]$, and let $X$ satisfy (H). Then $Z\cap X$ is a disjoint union of exactly $m=|Z\cap\partial X|/2$ arcs. Each arc has both endpoints on $\partial X$ and its interior in $\operatorname{int}X$, and $\ell_d$ is strictly monotone along it. There are no closed components. In particular, $Z\cap\partial X=\emptyset\Rightarrow Z\cap X=\emptyset$.

Proof.

1. Local structure in the interior. By Lemma 0.1(1), $d\cdot\tau(x)=\det[J(x);d^{\mathsf T}]\ne0$ on $X$. By continuity this holds on an open $U\supset X$. There $\operatorname{rank}J=3$, so by [IFT] $Z\cap U$ is an embedded smooth 1-manifold with tangent line $\mathbb R\tau$ (Lemma 0.1(2,3)).
2. Local structure at the boundary. At $p\in Z\cap\partial X$ on face $\{x_k=\beta\}$ we have $\tau_k(p)\ne0$, i.e. $\det J_{\hat k}(p)\ne0$. By [IFT], $Z$ is locally a graph over $x_k$ near $p$. Since $p$ is in the relative interior of the face, the other constraints of $X$ are inactive near $p$. So $Z\cap X$ is locally a half-open arc ending at $p$. Hence $Z\cap X$ is a compact 1-manifold with boundary $Z\cap\partial X$. It is compact as a closed subset of $X$.
3. No circles. By [C1], $Z\cap X$ is finitely many arcs and circles. On a circle $C$, $\ell_d$ attains a maximum at an interior point $q$. With $\gamma$ a local parametrization, $\gamma'(0)=\tau(q)$, we get $(\ell_d\circ\gamma)'(0)=d\cdot\tau(q)\ne0$, a contradiction.
4. Monotonicity and count. Parametrize an arc with $\gamma'=\lambda\tau(\gamma)$, where $\lambda$ is continuous and nonzero. Then $(\ell_d\circ\gamma)'=\lambda\,d\cdot\tau$. Both factors have constant sign, the second because $X$ is connected. So $\ell_d$ is strictly monotone. Every point of $Z\cap\partial X$ is a manifold-boundary point, hence an arc endpoint. So $m=|Z\cap\partial X|/2$. ∎

Lemma T2-O (orientation). Under T2, orient $Z\cap X$ by $\varsigma\tau$ with $\varsigma=\operatorname{sign}(d\cdot\tau)$ (constant on $X$), so that $\ell_d$ increases. At a crossing $p$ on a face with outward normal $\nu=\pm e_k$, the arc exits iff $\varsigma\tau_k(p)\nu_k>0$ and enters otherwise. Each arc has exactly one entry (its $\ell_d$-minimum) and one exit (its maximum). Hence #entries = #exits = $m$.

Proof. The orientation vector points out of $X$ iff it has positive outward-normal component. Monotonicity puts the minimum and maximum at the endpoints. ∎

This gives a free, certified consistency check: $\operatorname{sign}\tau_k$ on each crossing box is certified by F1.

### T3. Fold leaf

Let $g=d\cdot\tau$ (a polynomial) and $H=(G,g):\mathbb R^4\to\mathbb R^4$.

Theorem T3. Suppose Krawczyk for $H$ succeeds on $X$ ($K_H(X)\subseteq\operatorname{int}X$), and $X$ satisfies (H) with $|Z\cap\partial X|=2$. Then:

1. $Z\cap X$ is regular (no separate T1 check is needed);
2. $Z\cap X$ is a single arc $A$ joining the two crossings;
3. $A$ contains the unique zero $p^*$ of $H$, with $p^*\in\operatorname{int}X$;
4. $\ell_d|_A$ has exactly one critical point, $p^*$. It is a strict extremum, so $\ell_d$ is strictly unimodal on $A$.

Proof. By [K], $H$ has exactly one zero $p^*$ in $X$ and $DH(p^*)$ is nonsingular.

1. Regularity. A singular point $x\in Z\cap X$ has $\tau(x)=0$, so $g(x)=0$ and $H(x)=0$, hence $x=p^*$. But $DH(p^*)=[J(p^*);\nabla g(p^*)^{\mathsf T}]$ nonsingular forces $\operatorname{rank}J(p^*)=3$. So there are no singular points. With (H), T2 steps 1–2 apply verbatim: $Z\cap X$ is a compact 1-manifold with boundary equal to the two crossings.
2. Critical points. At a regular point the derivative of $\ell_d$ along $Z$ is $d\cdot\hat\tau=g/|\tau|$. So the critical points of $\ell_d|_{Z\cap X}$ are exactly the zeros of $g$ on $Z$, i.e. $\{p^*\}$.
3. No circles. A circle carries at least 2 critical points of $\ell_d$ (a maximum and a minimum, or infinitely many if $\ell_d$ is constant). So there are none. By [C1], two boundary points give exactly one arc $A$, and $p^*\in Z\cap X=A$.
4. Nondegeneracy. Along $\gamma'=\tau(\gamma)$ we have $(\ell_d\circ\gamma)'=g(\gamma)$ and $(\ell_d\circ\gamma)''=\nabla g\cdot\tau$. At $p^*$, by Lemma 0.1(1), $\nabla g\cdot\tau=\det[J;\nabla g^{\mathsf T}]=\det DH(p^*)\ne0$. So $p^*$ is a strict extremum, and it is the only critical point. ∎

Corollary T3-A (assertion). Krawczyk success for $H$ together with $|Z\cap\partial X|=0$ is impossible: $p^*\in Z$ would need an arc, arcs need endpoints, and circles are excluded. Treat this outcome as a defect assertion.

Remark. T3 is an accelerator (larger leaves near folds). It is not needed for completeness (S3). A fold that is degenerate in direction $d$ is avoided by changing $d$ (S2).

Implementation note (TOPO-T3-P2-G1, landed). The kernel function
`t3_fold_leaf` (characteristic.rs) evaluates $H=(G, d\cdot\tau)$ with the
landed interval AD ($[\nabla g]$ from `dtau_star_interval` / the E4
differences), runs the landed `krawczyk4`, and certifies FOLD on success. It
tries the S2(2) best coordinate $d=e_{k^*}$ FIRST (pre-made judgement 1); when
the fold is degenerate in $e_{k^*}$ the remaining coordinate directions are
tried in canonical order, since every $d$ is a valid parameter (§0.2,
choose-then-verify). The extremum's certificate box is
`residual_box_around` (O8 semantics unchanged). A success with
$|Z\cap\partial X|=0$ is the T3-A assertion (`t3a_assertions`), never a
verdict. A FOLD leaf carries the landed `Trace` verdict plus the new named
`GateLeaf::fold` field, so the E/T/R vocabulary is extended, not replaced.

Implementation note (TOPO-T3-D, landed). The fold leaf's H-system is
generalized to an arbitrary direction $d$: `t3_fold_leaf_over` runs the ladder
over an explicit rung list, and `tangent_turning_direction` supplies the
general rung. The direction $d=\mathrm{float}(D\tau\cdot\tau^*)(c)$ normalized
is the tangent-turning direction; its float estimate composes from the landed
interval cofactor-tangent gradient (`dtau_star_interval`, the E4 differences)
at the leaf centre. Direction choice is a float parameter (§0.2): it affects
only whether the certificate succeeds, never soundness. A direction is
degenerate for the fold exactly when $d\cdot(D\tau\cdot\tau^*)=0$; the
tangent-turning choice makes this $|D\tau\cdot\tau^*|^2>0$. The ladder is the
landed $e_{k^*}$ first, then the remaining coordinate directions in canonical
order (retained so the landed fixture's certified direction is unchanged), then
the tangent-turning rung; `FOLD_DIRECTION_LADDER_CAP` bounds the Krawczyk steps.
This is a deliberate deviation from the packet's two-rung order: the landed
`lp_topo_t3_p2_g1` fixture's best coordinate $e_1$ is degenerate ($\tau_1$ is
constant), so its certificate lands on the coordinate fallback $e_0$; trying
the tangent rung before the coordinate fallback would change that certified
direction and fail the (write-disallowed) landed suite. An exhausted
two-crossing ladder is the typed `FoldOutcome::Exhausted` carrying the
`FoldDirectionRecord` (the direction list and rungs); the gate records it in
`fold_direction_records` and the `fold_direction_*` counters — the B2 detector.
The leaf routes to R exactly as the landed `NotApplicable` did.

### T3-R. The Rolle ladder and the leaf certificate order (TOPO-A12-ROLLE)

The leaf's arc-count certificate is the Rolle ladder of addendum A12
(`docs/RECURSIVE_TOPOLOGY_ADDENDUM_A12.md`), not Krawczyk on a deflated
system. With $g=d\cdot\tau$ and $g_m=L_\tau^m g$ (the polynomial Lie
operator $L_\tau=\tau\cdot\nabla$, so $L_\tau g$ stays polynomial — A12.1),
a leaf with $2k$ certified transversal boundary crossings and an interval
enclosure $\llbracket g_m\rrbracket(X)\not\ni0$ certifies exactly $k$ arcs
and no closed components; $k=0$ is a certified-empty record. The composition
is symbolic from the pair's coefficient polynomials (the `Poly4` grid and
`a12_g_m`, sized by A12.3's $N_m$); the whole certificate is one interval
enclosure (`a12_rolle_ladder`). Exhausting the operational cost cap
`A12_M_MAX = 4` is a typed ROUTING fall-through (`RolleOutcome::Exhausted`),
never a degeneracy certificate: the exact multiplicity cap $M$ of A12.4 is
the soundness dichotomy and is not operationally reachable. The A12.6
depth prediction (`a12_predicted_depth_at`, with `a12_certification_depth`
the actual dyadic depth) uses the regular root $q$ of $(G,g_{m-1})$ for
scale calibration only; it never certifies that $q$ is a fold.

**Composition order (the leaf certificate order).** A leaf with certified
crossings certifies by, in order: (1) the shared E4 float proposal at the
per-direction dovetail site `solve_direction_inner` (TOPO-E4-ENTRY; the
landed certified Krawczyk acceptance is unchanged); (2) the Rolle ladder
$m=1,\dots,\texttt{A12\_M\_MAX}$, the first certifying rung winning and the
$m$ recorded; (3) the T3-D direction change (the tangent-turning rung);
(4) subdivide per the TOPO-GATE-BUDGETS routing rule. The ladder is
soundness-neutral and additive: the landed T3/T3-D H-Krawczyk path remains
the locating instrument, and the ladder counters (`RolleLadderCensus`,
`rolle_ladder` keys) are appended observability in append-only key order.

## 3. F — Faces

### F1. Transversality equals face nonsingularity

Lemma F1. On a face $\Phi=X\cap\{x_k=\beta\}$, the restriction $G|_\Phi$ is a $3\times3$ system with Jacobian $J_{\hat k}$, and $\det J_{\hat k}=(-1)^k\tau_k$. Hence, for $p\in Z\cap\Phi$: $p$ is a nonsingular root of $G|_\Phi$ $\iff\tau_k(p)\ne0\iff Z$ crosses $\{x_k=\beta\}$ transversally at $p$.

Proof. The first two statements follow from the definitions. For the third: transversality means the tangent $\tau(p)$ is not contained in $\{x_k=0\}$, i.e. $\tau_k(p)\neq0$. ∎

This is what the kernel's "Tangential" verdict means: F1 could not certify $\tau_k\ne0$ at a candidate crossing.

Procedure FaceSolve($\Phi$). Subdivide $\Phi$ into 3-boxes $R$. Stop on $R$ when either:

- (i) $0\notin[\![G]\!]$; or
- (ii) Krawczyk for $G|_\Phi$ gives $K(R)\subseteq\operatorname{int}R$, and $0\notin[\![\tau_k]\!](R)$ (refine $R$ by Krawczyk iteration until this holds), and $R$ is disjoint from the relative boundary of $\Phi$.

Lemma F1-C (correctness). The boxes of type (ii) are in bijection with $Z\cap\Phi$. Each contains exactly one crossing, in its interior, with certified sign of $\tau_k$.

Proof. Type (i) boxes contain no root. Each type (ii) box contains exactly one root, in its interior [K]. A root in $\operatorname{int}R$ cannot lie in another leaf box $R'$: otherwise $\operatorname{int}R\cap\operatorname{int}R'\ne\emptyset$, because $R'$ is the closure of its interior. Every root lies in some leaf box, which cannot be type (i). ∎

Runtime. This is continuous amortization in dimension 3 (§7). The number of face sub-boxes is $O(1+\sum_{\text{roots}}\log(w(\Phi)/\rho_{\text{root}}))$ plus a far-field term. Krawczyk refinement per root costs $O(\log\log(1/\varepsilon))$.

### F2. Lower-dimensional faces

(H) requires $Z$ to avoid every 2-face (and every lower-dimensional face) of $X$. Certify this by $0\notin[\![G]\!]$ on each 2-face, subdividing it if needed.

If $Z$ truly misses a compact 2-face $E$, then $\min_E|G|_\infty>0$ and E3 guarantees exclusion succeeds after finitely many subdivisions.

Implementation note (TOPO-T3-P2-G1, landed). `exclude_two_faces` subdivides
each 2-face under the shared face budget and certifies `0 not-in [G]` through
the landed `gate_empty`; a 2-face carrying a certified crossing is accounted for
by the landed 3-face solve chain and is not re-certified. On the outer boundary
$\partial B_0$ the check is skipped (A3's responsibility); the gate checks the
internal 2-faces. An exhausted budget is the typed `edge_meets_z` outcome,
routed to R exactly as a Tangential face (`gate_residual_edge_meets_z`,
`edge_exclusions`), never a loop abort.

If $Z$ does meet a 2-face, exclusion cannot succeed. For internal split planes this is prevented by the dodge (S1). On $\partial B_0$ it is excluded by A3; otherwise it is case X3.

## 4. P — Pairing crossings into arcs

### P1. Two-crossing lemma

Lemma P1. Under T2 (or T3), if $|Z\cap\partial X|=2$, then $Z\cap X$ is one arc joining the two crossings. If $|Z\cap\partial X|=0$, then $Z\cap X=\emptyset$ under T2. Immediate from T2/T3.

Why "sort by ℓ" alone is unsound

T2 permits two monotone arcs with $\ell$-ranges $[0,3]$ and $[1,2]$. The sorted crossings are $0,1,2,3$, and consecutive pairing yields $(0,1),(2,3)$, which is wrong. Pairing more than two crossings needs a further claim.

### P2. Slice uniqueness

Let $\mathbf M=\begin{bmatrix}[\![J]\!](X)\\ d^{\mathsf T}\end{bmatrix}$, a $4\times4$ interval matrix. It is regular if every real matrix in it is nonsingular.

Theorem P2. If $\mathbf M$ is regular, then:

1. $0\notin\{d\cdot\tau(x):x\in X\}$, so the hypothesis of T2 holds pointwise;
2. every hyperplane $\{\ell_d=c\}$ meets $Z\cap X$ in at most one point.

Proof.

1. For $x\in X$, $[J(x);d^{\mathsf T}]\in\mathbf M$ is nonsingular, and its determinant is $d\cdot\tau(x)$ by Lemma 0.1(1).
2. Let $p,q\in Z\cap X$ with $\ell_d(p)=\ell_d(q)$. By [MV] (a box is convex), $0=G(p)-G(q)=\bar J(p-q)$ with $\bar J\in[\![J]\!]$ entrywise. Also $d^{\mathsf T}(p-q)=0$. So $[\bar J;d^{\mathsf T}](p-q)=0$, and since $[\bar J;d^{\mathsf T}]\in\mathbf M$ is nonsingular, $p=q$. ∎

(Part 1 gives only the pointwise statement. For the T2 certificate, compute $[\![d\cdot\tau]\!]$ as usual; in practice P2 implies it at the same scale.)

Corollary P2-C (consecutive pairing). Assume P2 and (H), and suppose the crossing boxes have pairwise disjoint $\ell_d$-enclosures. Refine by Krawczyk until they do; this terminates because true values are distinct by P2(2). Sort the crossings by $\ell_d$. Then the arcs are exactly the consecutive pairs $(1,2),(3,4),\dots$, and the entry/exit labels of T2-O alternate entry, exit, entry, exit, ….

Proof. The arcs are $\ell_d$-monotone (T2), so each arc's $\ell_d$-range $[\alpha_j,\beta_j]$ has its endpoints at the arc's two crossings. If two ranges shared a value $c$, the slice $\{\ell_d=c\}$ would meet two points, contradicting P2. So the ranges are disjoint closed intervals, ordered $\alpha_1<\beta_1<\alpha_2<\beta_2<\cdots$. ∎

Certifying $\mathbf M$ regular. Take $C\approx[J(c);d^{\mathsf T}]^{-1}$ in floats and check $\|I-C\mathbf M\|_\infty<1$ in interval arithmetic. This is sufficient: for every $M\in\mathbf M$, $\|I-CM\|<1$ implies $CM$, and hence $M$, is nonsingular.

Implementation note (TOPO-T3-P2-G1, landed). `p2_slice_unique` builds
$\mathbf M=[J(X);d^{\mathsf T}]$ with $d=e_{k^*}$ (S2(2)), takes the float
inverse of the midpoint and performs the interval norm test; a failure falls
back to the landed T2 path (never a naked float decision). `p2_pair_crossings`
sorts the stored crossings by their $l_d$ enclosures, requires the consecutive
enclosures to be pairwise disjoint, checks the T2-O entry/exit alternation, and
pairs consecutively. Overlapping ranges or a non-alternating sequence is the
typed defect record. A certified pairing sets `p2_pairings`; the [0,3]x[1,2]
counterexample stays R without P2.

Coordinate special case. With $d=e_k$, $\mathbf M$ is regular iff $[\![J_{\hat k}]\!]$ is regular. This is the classical interval implicit-function uniqueness test, and probably the kernel's T2′ in some form.

## 5. S — Subdivision and completeness

### 5.1 The algorithm

```
GATE(B0):
  assert all weights > 0                                # E2
  G ← control net g_ijkl = w_ij w'_kl (P_ij − Q_kl)     # E2(4), exact
  FaceStore.solve(outer 3-faces of B0)                  # F1, F2 (A3)
  queue ← {B0}
  while queue ≠ ∅:
    X ← pop(queue)
    if T0(X):                              verdict EXCLUDED; continue
    Xs ← FaceStore.crossings(X)            # stored roots on X's faces (G1)
    d  ← float τ(c(X)) / |τ(c(X))|          # any d is sound (§0.2)
    if P2(X,d):                            verdict CERTIFIED, pair by P2-C; continue
    if T2(X,d) and |Xs| ≤ 2:               verdict CERTIFIED, pair by P1;   continue
    if |Xs| = 2 and T3(X,d):               verdict FOLD;                    continue
    if budget(X) exhausted:                verdict REFUSED(provenance);     continue
    k ← longest side of X
    c ← DODGE(X,k)                         # S1; REFUSED on budget
    FaceStore.solve({x_k = c} ∩ X)         # done inside DODGE
    push both children
  assert TOTALITY                          # G3
```

DODGE(X, k). Run FaceSolve on candidate planes $\{x_k=c_j\}\cap X$ dovetailed, i.e. round-robin with geometrically growing budgets. The candidates $c_1,c_2,\dots$ form a sequence dense in the middle half of $[a_k,b_k]$, for example

$$m,\ m\pm\tfrac w8,\ m\pm\tfrac w{16},\ m\pm\tfrac{3w}{16},\ \dots$$

Accept the first plane for which FaceSolve succeeds and the new 2-faces pass F2.

### S1. Dodge lemma

Lemma S1. Assume $Z$ is regular on $X$ and (H) holds. For each $k$, the set $\mathrm{Bad}_k(X)$ of values $c$ such that

- (a) $Z$ meets $\{x_k=c\}\cap X$ non-transversally, or
- (b) $Z$ meets $\{x_k=c\}\cap\partial X$

is finite.

Proof.

(a) Such a $c$ is a critical value of $x_k|_Z$. The critical set $\{G=0,\tau_k=0\}$ is semialgebraic, so its image under $x_k$ is semialgebraic. By Sard it has measure zero, hence it is finite by [SA].
(b) $Z\cap\partial X$ is finite by (H), so it has finitely many $x_k$-coordinates. ∎

Corollary S1-C. DODGE terminates. The candidate sequence is dense and $\mathrm{Bad}_k$ is finite, so some candidate $c$ is good. On a good plane every root is nonsingular (F1), so FaceSolve terminates by E3 and [K]. Dovetailing prevents a bad candidate, on which FaceSolve may never finish, from blocking the good one.

A fixed finite candidate list, such as $\{m,m\pm w/8\}$, can fail whenever $|\mathrm{Bad}_k(X)|\ge3$. That is typical at shallow depth, where a box contains several folds. So refusal at depth ≤ 3 after three Tangential candidates is expected behaviour of an incomplete dodge. It is not evidence about the geometry.

A Milnor–Thom/Bézout bound on $|\mathrm{Bad}_k|$ exists: $G$ has total degree 12 and $\tau_k$ total degree ≤ 33. It is finite but not practically useful.

Implementation note (TOPO-S1-DODGE, landed). The kernel dodge
(`gate_validated_split` in `truck123d/src/atlas/characteristic.rs`) now uses the
dense middle-half sequence $m, m\pm w/8, m\pm w/16, m\pm 3w/16, \dots$ capped at
16 candidates, evaluated dovetailed with per-candidate node budgets growing by
$4\times$ from the landed face budget and a total dodge cap of $8\times$ that
budget; exceeding the cap is the typed `dodge_budget` refusal, never a hang. A
candidate is accepted only when its `FaceSolve` certifies (Empty or Complete)
and, per the G1 compose-order note (pre-made judgement 2), even when it cuts a
certified root box — the landed `shifted_split` root-dodging applies only when
no candidate certifies, not to rejecting candidates. Every gate leaf emits
exactly one G3 verdict record at the single `gate_push_leaf` site; a candidate
with a broad-phase contact leaf but `nodes = 0` is a typed `totality_violation`.
The 89/119 wiring gap is named, not repaired, by this packet.

### S1-budgets. Computed certificate radius and adaptive budgets

Implementation note (TOPO-GATE-BUDGETS, landed). The fixed empirical $h_T$ is
replaced by a per-pair computed certificate scale. From the landed cleared
control net $g_{ijkl}=w_{ij}w'_{kl}(P_{ij}-Q_{kl})$ (E2(4)) the kernel reads the
E3/E3' constants off the exact E4 derivative nets,

$$L_0=\max_r\sum_i D_i(G_r),\quad L_1=\max_{r,i}\sum_j D_j(\partial_iG_r),\quad
\hat J=\max_{r,i}\max|\text{coef of }\partial_iG_r|,\quad L_\tau=36\hat J^2L_1,$$

samples $\tau_{\min}=\min|\tau|_2$ and $\sigma_3=\min$ smallest singular value at
the pair's gate-visited centres (the deterministic leaf centre plus its 16
one-level child centres), and computes

$$r^*=\min\!\Big(\frac{\tau_{\min}}{3L_\tau},\ \frac{\min(\sigma_3,1)}{20L_1}\Big).$$

The adaptive budget is $h_T=r^*$ clamped to the box width and the precision
floor, a depth ceiling $D=4\lceil\log_{4/3}(w(B_0)/h_T)\rceil$ capped at the hard
absolute $60$, and a node ceiling $N=2^{D}$ capped at the hard absolute
$2^{18}$. The enclosing recursion's ceilings are raised to match:
`SCT_SEED_SUBDIV_MAX_DEPTH` becomes the hard absolute and
`SCT_SEED_SUBDIV_MAX_CHILDREN` is rescaled to the node hard absolute. The gate
still refuses typed (`budget_exhausted` / an R leaf) when a cap fires; a spent
cap is never a hang. Because every certificate is self-validating at use time,
a sampled $r^*$ governs termination and routing only, never soundness (P2).

**The R-routing amendment (the Outcome C decision).** The landed gate routed
every leaf with a Tangential face directly to R. The spec's GATE pseudocode has
no such rule, so with the computed adaptive budget a Tangential leaf whose width
is still above $h_T$ is now SUBDIVIDED; Tangential->R remains only for
$width\le h_T$, the genuine fold/residual territory. Capped faces and the
width/node hard caps still route to R exactly as before. With the landed fixed
budget (no computed net) the routing is byte-identical to the pre-packet gate,
so the landed suites are unchanged.

The acceptance census records the per-pair `budgets` record -- the computed
$r^*$ bit pattern, the depth and node ceilings, and the widths at every refusal
-- as the append-only `gate_budget_diag` trace keys after the landed counters.

### S2. Direction lemma: what the choice of $d$ buys

Lemma S2. Let $X$ have center $c$ and width $w$.

1. With $d=\hat\tau(c)$: T2 succeeds if $L_\tau w<|\tau(c)|_2$, and P2 succeeds if $16L_1w<\min(\sigma_3(J(c)),1)$.
2. With the best coordinate $d=e_{k^*}$, $k^*=\arg\max_k|\tau_k(c)|$: T2 succeeds under the same condition $L_\tau w<|\tau(c)|_2$. P2 succeeds if $96L_1w<\min(\sigma_3(J(c)),1)$.

Proof.

1. By E3′, $[\![d\cdot\tau]\!](X)$ contains $d\cdot\tau(c)=|\tau(c)|_2$ and has width $\le L_\tau w$. For P2, every $M\in\mathbf M$ differs from $M_c=[J(c);d^{\mathsf T}]$ entrywise by at most $L_1w$. So $\|C(M-M_c)\|_\infty\le\|C\|_\infty\cdot4L_1w\le2\|C\|_2\cdot4L_1w=8L_1w/\sigma_{\min}(M_c)$. Here $\sigma_{\min}(M_c)=\min(\sigma_3,1)$ by Lemma 0.1(5). A factor of 2 of slack for rounding gives 16.
2. Since $|\tau_{k^*}(c)|\ge|\tau(c)|_\infty\ge|\tau(c)|_2/2$ and $\mathrm w([\![\tau_{k^*}]\!])\le\tfrac12L_\tau w$ (E3′), T2 succeeds when $\tfrac12L_\tau w<\tfrac12|\tau(c)|_2$, the same condition. For P2, Lemma 0.1(6) with $|e_{k^*}\cdot\hat\tau|\ge\tfrac12$ gives $\sigma_{\min}(M_c)\ge\min(\sigma_3,1)/6$. Repeat the argument from (1). ∎

Consequence. Choosing a per-box direction $d$ ("Layer B") improves the certification radius by at most a constant factor over the best coordinate: 1× for T2, ≤ 6× for P2.

So coordinate folds cannot by themselves explain a failure to certify at depth ≤ 3. Near any regular point, some coordinate minor is bounded away from zero at scale $|\tau|_2/2$. Directional $d$ is an optimization, not a fix.

### S3. Termination / completeness

Theorem S3. Assume A1–A3. Run GATE with unbounded budget. It terminates, and every leaf is EXCLUDED or CERTIFIED: no FOLD or REFUSED is needed, and neither is directional $d$ (best coordinate suffices).

Proof. Define, for $x\in B_0$,

$$\rho(x)=\max\Big(\frac{|G(x)|_\infty}{L_0},\ \rho_{\text{near}}(x)\Big),\qquad \rho_{\text{near}}(x)=\min\Big(\frac{|\tau(x)|_2}{3L_\tau},\ \frac{\min(\sigma_3(J(x)),1)}{20\,L_1}\Big),$$

with $\rho_{\text{near}}=0$ where $\operatorname{rank}J<3$.

Claim: if a box $X$ contains some $x$ with $w(X)<\rho(x)$, then $X$ is a leaf.

T0 branch. $[\![G_r]\!]$ contains $G_r(x)$ and has width $\le L_0w<|G(x)|_\infty$ for the maximizing $r$. So it excludes 0.

Near branch. By E3′, $|\tau(c)|_2\ge|\tau(x)|_2-L_\tau w>2L_\tau w$. By Weyl, $\sigma_3(J(c))\ge\sigma_3(J(x))-\sqrt{12}L_1w>16L_1w$ when $w<\sigma_3/(20L_1)$ (similarly for the min with 1). S2(1) then gives P2. The faces of $X$ satisfy (H) because they came from DODGE-accepted planes or from $\partial B_0$ (A3).

*$\rho$ is bounded below on $B_0$.* On $Z$, $\rho_{\text{near}}>0$ by A2. By continuity it stays positive on a neighborhood $N$ of $Z$. On the compact set $B_0\setminus N$, $|G|>0$. So $\rho\ge\rho_{\min}>0$ on the compact $B_0$.

Widths shrink. Splits are along the longest side, in its middle half. Each split reduces the longest side to $\le\tfrac34$ of itself, and no side grows. So every 4 consecutive levels shrink $w$ by $\tfrac34$. Every box at depth $>4\lceil\log_{4/3}(w(B_0)/\rho_{\min})\rceil$ is a leaf.

The tree is binary with bounded depth, hence finite. Each DODGE terminates (S1-C). ∎

## 6. G — Global assembly

### G1. Canonical face store

When $X$ is split at $\{x_k=c\}$, the plane piece $P=\{x_k=c\}\cap X$ is solved once. Its roots are stored with global IDs.

Invariant I1. Every point of $Z$ on any leaf face lies in exactly one stored root box. That box lies in the relative interior of exactly one leaf face-piece on each side.

Proof (induction on splits). A later split of a child cuts $P$ along a 2-plane that F2 has certified $Z$-free. So every root lies strictly on one side of the cut. Krawczyk iteration shrinks any straddling root box onto its root until it lies on one side ([K], quadratic convergence). ∎

This removes all cross-leaf matching: neighbours reference identical root IDs.

### G2. Gluing theorem

Theorem G2. Suppose GATE terminates with no REFUSED leaves. Let $\Gamma=(V,E)$ be the graph with:

- $V$ = stored crossings (on internal split faces and on $\partial B_0$);
- $E$ = certified arcs, with each leaf contributing the perfect matching given by P1, P2-C or T3.

Then every internal vertex has degree 2 and every $\partial B_0$ vertex has degree 1. There is a homeomorphism $Z\to|\Gamma|$ that sends each leaf's arc to its edge. Each edge's true arc lies inside its leaf box, so the Hausdorff error of a straight-line realization is at most the maximum leaf diameter.

Proof.

1. Covering. Leaves cover $B_0$ and overlap only on boundaries. So $Z=\bigcup_{\text{leaves}}(Z\cap X)$. EXCLUDED leaves contribute nothing, and certified leaves contribute arcs meeting $\partial X$ only at their endpoints (T2, T3).
2. Shared points. Two leaves' pieces intersect only in $Z\cap(\text{common face})$, i.e. in shared crossings. By I1 each is one vertex.
3. Degree. An internal crossing lies in the relative interior of a 3-face and on no 2-face (F2). So exactly two leaves contain it, one on each side of the hyperplane, and it is the endpoint of exactly one arc in each. A crossing on $\partial B_0$ lies in one leaf.
4. Homeomorphism. Glue the arc parametrizations at their endpoints. This gives a continuous bijection $|\Gamma|\to Z$ from a compact space to a Hausdorff space, which is therefore a homeomorphism. ∎

Corollary G2-C. Components of $Z$ correspond one-to-one with components of $\Gamma$. Paths are trim curves ending on patch boundaries; cycles are closed intersection loops. This is the certified topology. It does not by itself certify the embedding of trim curves in each patch domain (X4).

### G3. Totality

Invariant. Every node gets exactly one verdict from {SPLIT, EXCLUDED, CERTIFIED, FOLD, REFUSED}, and the leaves partition $B_0$.

Check.

1. $\sum_{\text{leaves}}\mathrm{vol}=\mathrm{vol}(B_0)$;
2. every leaf that reaches a downstream stage carries a GATE census record; and
3. nodes = 0 for a candidate with $Z\cap B_0\neq\emptyset$ is an assertion failure.

Pairs 89/119 violate this invariant today.

### G4. Partial soundness under refusal

Proposition G4. If some leaves are REFUSED, the subgraph built from the other leaves is correct: every edge is a true arc of $Z$ with the stated endpoints. Vertices on faces of refused leaves have degree < 2 and are reported as dangling.

Proof. Each certificate is a local theorem about its own box. A REFUSED leaf asserts nothing. ∎

Implementation note (TOPO-T3-P2-G1, landed). `assemble_gluing_graph` interns the
certified crossings by enclosure intersection, so two leaves sharing a face
reference the SAME global root ID (invariant I1); internal vertices with the
gluing degree (2) and boundary vertices with degree 1 are the G2 expectation.
With any REFUSED leaf present the below-degree vertices are reported as dangling
with their root IDs (`graph_vertices`, `graph_dangling`); G2 is asserted only
when no REFUSED leaf exists. Root IDs are u64 sequence numbers assigned at
first solve, canonical by first observation order, hence deterministic across
runs.

## 7. Complexity

### 7.1 Continuous amortization for bounded-ratio splits

Lemma CA. Suppose any box $X$ that contains some $x$ with $w(X)<\rho(x)$ is a leaf. Suppose splits are along the longest side, in its middle half. Then boxes have aspect ratio $\le K:=\max(K_0,4)$, where $K_0$ is the aspect ratio of $B_0$, and

$$\#\text{leaves}\ \le\ 1+4K^3\int_{B_0}\rho(x)^{-4}\,dx .$$

Proof.

1. Aspect ratio. Splitting the longest side $s$ creates a side $\ge s/4$ and never lengthens any side. So the ratio of longest to shortest side is at most $\max(\text{previous ratio},4)$.
2. Counting. Let $X$ be a non-root leaf with parent $P$. $P$ was split, so $w(P)\ge\rho(x)$ for all $x\in P\supseteq X$. $X$ keeps $P$'s other sides (each $\ge w(P)/K$) and gets a split side $\ge w(P)/4$. So $\mathrm{vol}(X)\ge w(P)^4/(4K^3)$, and
$$\int_X\rho^{-4}\ \ge\ \frac{\mathrm{vol}(X)}{w(P)^4}\ \ge\ \frac1{4K^3}.$$
Leaves are interior-disjoint; sum over them. ∎

(This follows Burr–Krahmer–Yap, adapted to non-bisection splits.)

### 7.2 Leaf count

Let $\Lambda$ be the length of $Z$ in parameter space, $\tau_{\min}=\min_Z|\tau|_2$, $\sigma_{\min}=\min_Z\sigma_3(J)$, and

$$r^*=\min_{x\in N_\eta}\rho_{\text{near}}(x)\ \approx\ \min\Big(\frac{\tau_{\min}}{3L_\tau},\frac{\min(\sigma_{\min},1)}{20L_1}\Big),$$

where $N_\eta$ is the tube of radius $\eta$ around $Z$ and $\eta=\min(\mathrm{reach}(Z),\sigma_{\min}/(2L_1))$. Let $g_\eta=\min\{|G(x)|_\infty:\mathrm{dist}(x,Z)\ge\eta\}$.

Theorem C. Under A1–A3,

$$\#\text{leaves}\ \le\ 1+4K^3\Big[\ \mathrm{vol}(B_0)\Big(\frac{L_0}{g_\eta}\Big)^4\ +\ c_0\,\Lambda\,\Big(\frac{L_0}{\sigma_{\min}}\Big)^3\frac1{r^*}\Big],\qquad c_0=\tfrac{16\pi}{3}(2\sqrt3)^3\approx 700 .$$

Proof. Apply Lemma CA with $\rho$ from S3.

Far region ($\mathrm{dist}\ge\eta$): $\rho\ge g_\eta/L_0$.

Tube region. At distance $\delta<\eta$ from $Z$ along the normal, Taylor expansion gives $|G|_2\ge\sigma_{\min}\delta-L_1\delta^2\ge\sigma_{\min}\delta/2$. So $\rho\ge\max(a\delta,r^*)$ with $a=\sigma_{\min}/(2\sqrt3L_0)$.

Tube integral. For $\delta<\mathrm{reach}$ the tube volume element is $4\pi\Lambda\delta^2d\delta$ (Weyl's tube formula for curves). Split at $\delta_c=r^*/a$:
$$4\pi\Lambda\Big[\int_0^{\delta_c}\frac{\delta^2}{r^{*4}}d\delta+\int_{\delta_c}^{\eta}\frac{\delta^2}{a^4\delta^4}d\delta\Big]\le 4\pi\Lambda\Big[\frac{1}{3a^3r^*}+\frac{1}{a^3r^*}\Big]=\frac{16\pi}{3}\frac{\Lambda}{a^3r^*}.\ \square$$

Reading. The leaf count is linear in $\Lambda/r^*$, and $r^*\propto\tau_{\min}/L_\tau$ with $L_\tau\propto\hat J^2L_1$, i.e. proportional to the second-derivative scale of $G$.

1. A second-derivative scale of $10^{21}$ means $r^*\sim10^{-20}$ and about $10^{20}$ leaves. Nothing certifies, at any budget.
2. A scale of $O(10^2)$ means $r^*\sim10^{-2}$–$10^{-3}$ and about $10^2$–$10^4$ leaves.

This is the formal version of "fix the numbers first."

### 7.3 Per-leaf and face costs; total

Per leaf, $O(1)$ for fixed degree. One tensor split (≤ 384 operations per component); $[\![J]\!]$ from derivative coefficients; $[\![\tau]\!]$ by interval determinant (E3′); a $4\times4$ interval regularity test for P2. T3 adds one Krawczyk step on $H$, which needs $[\![\nabla g]\!]$ via interval automatic differentiation.

Faces. One FaceSolve per split, so at most #leaves of them. Each costs $O(1+m_\Phi\log(w/\rho_{\text{root}}))$ plus a far term (Lemma CA in dimension 3; the integrand $\sim\delta^{-3}\cdot\delta^2$ gives a logarithm per root). Near a fold, the root margin at a dodged plane scales like $\sqrt{\text{distance to the critical value}}$ (Morse normal form). So the cost is logarithmic in the dodge distance.

DODGE. At most $|\mathrm{Bad}_k(X)|+1$ candidates before success (dovetailing adds a constant factor).

$$T_{\text{GATE}}=O\big(\#\text{leaves}\cdot(1+\log(w(B_0)/r^*))\big)\ \text{arithmetic operations, for fixed degree}.$$

### 7.4 Depth and precision floors

Depth. Midpoint splits along the longest side halve $w$ every 4 levels. Certifying near $Z$ needs depth $\gtrsim4\log_2(w(B_0)/r^*)$. At depth ≤ 3 no box has had all four sides halved. For $r^*=10^{-2}w(B_0)$ the required depth is about 27.

So the hard pairs' R-leaves at depth ≤ 3 came from DODGE failing, not from a depth cap. See S1-C.

Precision floor. Outward rounding adds about $\varepsilon_{\text{mach}}\cdot\text{(magnitude)}$ to every enclosure width. Certification is impossible below $r_\varepsilon\approx\varepsilon_{\text{mach}}\max(|g_{ijkl}|)\,/\,\tau_{\min}$ (up to degree constants). If $r^*<r_\varepsilon$, a higher-precision tier is required. At $L\sim10^{21}$ this floor is hit immediately.

## 8. What the theory predicts for the hard pairs

Compute $r^*$ from control nets, with no evaluator. Read $L_0,L_1,\hat J,L_\tau$ off $g_{ijkl}$ for the three distinct classes (105, 108, 89). Take $\tau_{\min}$ and $\sigma_3$ at the probe's sign-change points (minSV ≈ 56 is already measured).

1. If $L_1$ is modest, `patch_hessian` is defective (E4).
2. If $L_1$ itself is huge, the control data are degenerate (X2).
3. If $r^*$ is sane, the depth-≤3 refusals are dodge failures (S1-C). Replace the fixed $\{m,m\pm w/8\}$ candidates with the dovetailed dense sequence. That is the minimal completeness fix.
4. Directional $d$ is worth at most a constant (S2). Deprioritize it relative to items 2 and 5. Its only non-trivial gain is in P2, at most 6×.
5. Pairing. Use P1 when there are ≤ 2 crossings. Use P2 with P2-C for more. Never sort without P2.
6. 89/119. Enforce G3 as an assertion. It will name the legacy path that bypasses the gate.
7. Float Newton and the partner solve should consume E4 derivatives of $G$ rather than `patch_hessian`. If the evaluator is the defect, this revives the proposal arm independently of the gate.

## 9. Out of scope (named, not solved)

X1. Singular $Z$ (tangential surface contact, $\operatorname{rank}J<3$ on $Z$). T2, T3 and P2 all fail near singular points and S3 does not apply. What's needed: a certificate that detects the singularity (e.g. Krawczyk on a deflated/rank-deficiency system) and reports it instead of subdividing forever.

X2. Degenerate patches. Non-positive weights, poles, collapsed edges, non-injective patches. Möbius reparametrization is exact and normalizes end weights, but it does not fix small interior weights.

X3. Seams / patch-boundary 2-faces. $Z$ passing through $\partial B_0$ at a 2-face violates A3. It occurs where the curve crosses both patches' boundaries at once, which requires cross-pair continuity theory.

X4. Domain embedding. G2 certifies the graph and a homeomorphism in $\mathbb R^4$. A straight-line realization in $\mathbb R^4$ is isotopic to $Z$ (codimension 3). That the projected trim polylines do not cross in each patch's $(u,v)$ domain needs an additional separation certificate. Injective patches make the projections of $Z$ injective, but not those of its PL approximation.

X5. Rounding model. This packet assumes a correct outward-rounded interval library. Its correctness is an external obligation.

## 10. Wiring map (verify against the kernel)

| Claim | Probably exists as | Action |
|---|---|---|
| E1, E3, E4 | Bernstein hull code | Confirm the certified path uses E4 differences, never `patch_hessian` |
| E2 | — | Build $g_{ijkl}=w\,w'(P-Q)$; assert positive weights |
| T0, T1 | existing gate | — |
| T2 | T1 with fixed coordinate | Accept any $d$ (cofactor combination of existing $M_k$); best coordinate is enough (S2) |
| T3 | Theorem 6 | Wire as the FOLD leaf; add T3-A assertion |
| F1, F2 | face solver | Add the 2-face exclusion step; certify $\operatorname{sign}\tau_k$ per root |
| P1 | T2′ (?) | — |
| P2 / P2-C | T2′ with $d=e_k$ (?) | Add the multi-crossing path with consecutive pairing and alternation check |
| S1 | Lemma 3a | Change: dovetailed dense candidate sequence |
| S3, C | — | Report $r^*$ and predicted depth in the census |
| G1 | — | Canonical face store with root IDs |
| G2, G4 | assembly | Dangling-vertex report for refusals |
| G3 | — | Assertion (89/119) |

### 10.1 Admission wiring: the certified membership escalation (TOPO-ADM-WIRE-1)

The admission path `clear_flux` (`truck123d/src/bd_bridge.rs`) fixes the
membership of a certified clear cell with a single witness. Previously a
`MembershipVerdict::Indeterminate` from that one witness refused immediately
with the typed `MembershipIndeterminate` (`uncertified_containment`). The probe
`probe_out/2026-09-25/REPORT.md` measured a **wiring gap**, not a
representation or tolerance gap: the landed alternate route and the landed
cell-refinement machinery certify the sampled contact cells but were never
consulted. TOPO-ADM-WIRE-1 replaces the immediate refusal with a bounded,
deterministic escalation ladder. No tolerance, predicate or classification is
changed; every admit still carries a verdict from the landed
`classify_point` / `classify_point_rational` machinery.

The ladder (`escalate_clear_flux`, `MEMBERSHIP_ESCALATION_DEPTH = 1`):

1. **Rung 1 — alternate route.** If the caller's admitted route (unit
   `classify_point` or rational `classify_point_rational`) is `Indeterminate`
   at the cell centre, consult the other landed route at the same point. A
   certified `Inside`/`Outside` wins.
2. **Rung 2 — quarter-point sweep.** Query the fixed deterministic
   quarter-points `(1/4,1/4)`, `(1/4,3/4)`, `(3/4,1/4)`, `(3/4,3/4)` of the
   cell square in canonical order on the caller's route; the first certified
   verdict wins. The clear-cell lemma carries that one point's verdict to the
   whole cell.
3. **Rung 3 — certified bisection.** Bisect the cell once into its four
   quadrants. Each child inherits clearness by the **subset argument**: a
   child's parameter domain is a subset of the parent's, so its image is a
   subset of the parent's image (the de Casteljau child control hull is
   contained in the parent hull, so `is_clear` is monotone under domain
   inclusion); the child domain is connected and the patch map continuous, so
   the child image is connected; a connected set disjoint from `B`'s boundary
   has constant membership. Re-witness each child's centre with the rung-1
   logic (its own quarter sweep elided). A certified child contributes its
   landed clear-witness flux bracket; the parent bracket is the union of the
   children's, sourced from the landed `cell_flux_certified` and thus sound
   without any new mathematics.

**Exhaustion is typed and recorded, never guessed.** If every rung is
indeterminate (any child still `Indeterminate` exhausts), `clear_flux` returns
the unchanged `BooleanVolumeRefusal::MembershipIndeterminate`, fires the
landed `topo_probe_record_site` (`TOPO_PROBE` semantics unchanged) and records
a `MembershipEscalationRecord` (typed struct mirroring `FoldDirectionRecord`:
the attempted points, the rung of each attempt, the certified rung/index, and
the exhaustion flag). The run-level census exposes the four counters
`membership_escalation_rung1_used`, `_rung2_used`, `_rung3_used`,
`_exhausted` and the bounded record list; the content is deterministic
(canonical point order, no wall clock, no map iteration).

### 10.2 The computed cover-work budget (TOPO-ADM-WIRE-1 Phase 2)

The admission refusal measured in Phase 1 was not at `clear_flux` at all: the
row refused while building the contact cover (`cover_boxes` -> `is_clear` ->
`q_has_contact`), where every explored box is charged against the single fixed
`MAX_WORK = 1 << 22` box-evaluation budget. Phase 2 replaces that fixed
refusal with a **computed** per-call budget. Soundness is untouched: a work
budget is a compute allowance, never a certificate predicate; exhaustion is
"not enough compute", and the typed refusal kind is unchanged.

The cost model. The cover charges one `charge_work` unit per box explored by
`q_has_contact`. Let `P = |a_kept| * |b| + |b_kept| * |a|` be the number of
cover consultations (the `(patch, other)` pairs the cover must consider). The
computed grant is

`granted = clamp(COVER_WORK_PER_PAIR * P, MAX_WORK, COVER_WORK_MAX)`,

where `MAX_WORK` is the landed floor, `COVER_WORK_PER_PAIR` is the measured
per-consultation allowance, and `COVER_WORK_MAX` is the hard wall ceiling at
the measured per-unit cost. The falsifying counter is `cover_work_spent` (the
cover phase's actual charge) against the measured cover wall time; a
per-consultation spend above `COVER_WORK_PER_PAIR` falsifies the model.

The run-level census records `cover_work_requested`, `cover_work_granted`,
`cover_work_spent` and `cover_work_budget_exhausted`. A computed budget that
cannot complete the cover within the census ceiling is never silently enlarged;
the arithmetic is escalated instead (packet Phase 2 stop condition).

## References

Krawczyk (1969) Computing 4; Rump (1983) Computing 30; Neumaier (1990) Interval Methods for Systems of Equations; Garloff (1986) Freiburger Intervall-Berichte 86/2 (convergent Bernstein bounds); Farouki (2012) CAGD 29 (Bernstein basis survey); Burr, Krahmer & Yap (2009) Continuous amortization; Plantinga & Vegter (2004) SGP (isotopic approximation of implicit curves); Milnor (1965) Topology from the Differentiable Viewpoint; Bochnak, Coste & Roy (1998) Real Algebraic Geometry.
