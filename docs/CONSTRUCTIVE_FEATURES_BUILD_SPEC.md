# Constructive Geometry Features Build Specification

**Date:** 2026-11-30  
**Purpose:** Dual-audience specification for the four post-Step-3 constructive capabilities — **(A) Curved 2-D Offsets**, **(B) Guide-Rail & Centerline Lofts**, **(C) General Curved-on-Curved Tangencies**, and **(D) General Shelling & 3-D Offsetting** — plus **(0) General Curved Fillets** as reference baseline.

- **Part I (Generic Computational-Geometry Theory)** is written with **zero repository jargon** so an external computational-geometry specialist can audit every theorem, lemma, representation choice, degeneracy condition, and refusal boundary independently.
- **Part II (Codebase Implementation Blueprint)** gives an implementation agent exact crate paths, live vs. quarantined reuse tables, data-structure signatures, IR/Python bridge wiring, verification commands, and sequencing rules.

---

# PART I — Generic Computational-Geometry Theory & Algorithms

## I.1 Universal Correctness & Grade Model

Every geometric decision in the kernel carries an explicit **certainty grade**:
1. **Certified:** proved by exact arithmetic or outward-rounded interval enclosures with verified sign/separation margin.
2. **Snapped ($\eta \le \tau$):** decided within an explicit model-space tolerance $\tau$ with recorded residual $\eta$.
3. **Float-Decided:** computed by floating-point numerical solvers (Newton projection, adaptive marching, spline fitting) with recorded error bound or residual.

**Soundness invariant:** No operation may report a higher certainty grade than its weakest supporting step. Any degenerate, singular, or over-constrained input outside the admitted mathematical envelope must produce a **typed refusal** leaving the input B-rep untouched (atomic transaction).

---

## I.2 Reference Baseline: General Curved Rolling-Ball Fillets & High-Valence Corners

Analytic fillets and chamfers (planar–planar edges of arbitrary dihedral angle $\phi \in (0,\pi)$ with setback $s = r\cot(\phi/2)$; perpendicular plane–cylinder periodic rims yielding exact rational torus/cone bands; degree-1 terminal trims, degree-2 equal-radius miters, and degree-3 rolling-ball spherical corners) are assumed as the existing baseline.

Generalizing to curved supports and valence $n \ge 4$ vertices rests on three classical results:

### Theorem 1.1 (Torsion-Free Canal-Surface Regularity)
Let $\mathbf{c}(s)$ be a $C^2$ unit-speed rolling-ball center curve ($\|\mathbf{c}'(s)\| = 1$) and $r(s) > 0$ a $C^2$ radius law with $p = r'(s)$, $q = r''(s)$, $|p(s)| < 1$, and $a(s) = \sqrt{1 - p(s)^2}$. The canal surface (envelope of spheres $S(\mathbf{c}(s), r(s))$) is parameterized by tilted characteristic circles:
$$\mathbf{X}(s, \theta) = \mathbf{c}(s) - r(s)p(s)\mathbf{T}(s) + r(s)a(s)\mathbf{e}_\theta(s), \qquad \mathbf{e}_\theta(s) \perp \mathbf{T}(s), \; \|\mathbf{e}_\theta\| = 1.$$
The normal magnitude is completely independent of spine torsion $\tau(s)$:
$$\|\mathbf{X}_s \times \mathbf{X}_\theta\| = r(s)\,\bigl|\,a(s)^2 - r(s)q(s) - r(s)a(s)\,(\mathbf{c}''(s)\cdot\mathbf{e}_\theta(s))\,\bigr|.$$
**Regularity criterion:** $\mathbf{X}$ is regular for all $\theta \in [0, 2\pi)$ at station $s$ iff
$$|a(s)^2 - r(s)q(s)| > r(s)a(s)\,\|\mathbf{c}''(s)\|.$$
For constant radius ($p = q = 0, a = 1$), this simplifies to $r\,\kappa(s) < 1$. When violated, the canal surface develops a cuspidal self-intersection and must refuse or clamp.

### Lemma 1.2 (Corner-Advance Bicubic Setback Fill for Valence $n \ge 4$)
At an $n$-valent vertex ($n \ge 4$), an equal-radius rolling-ball system is overdetermined. Stopping incoming fillets at setback curves produces a $2n$-sided boundary alternating $n$ fillet **profile arcs** $P_i$ and $n$ primary-face **spring arcs** $Q_i$, meeting at corners $V_0, \dots, V_{2n-1}$ with known boundary cross-tangent fields $\mathbf{c}_k(u) = \partial_v \mathbf{S}_k(u, 0)$ satisfying corner closure $\mathbf{c}_{k-1}(1) = \mathbf{c}_k(0)$. Define the inner hub polygon:
$$H_k = V_k + \mathbf{c}_{k-1}(1) = V_k + \mathbf{c}_k(0), \qquad k = 0, \dots, 2n-1.$$
Spanning each boundary arc $C_k(u)$ ($v=0$) to the straight hub rail $H_k H_{k+1}$ ($v=1$) with a degree-$(3,3)$ bicubic ribbon matching $\mathbf{c}_k(u)$, and capping the interior $2n$-gon with $n$ hub quads sharing the hub centroid, yields an exact $C^0$-watertight, $G^1$-rim fill without solving an $n$-way rolling-ball intersection.

### Lemma 1.3 (UV Trim-Arrangement Face Consumption)
Let a support face $F$ have UV parameter domain $D_F$ and incoming contact p-curves $\gamma_1, \dots, \gamma_m \subset D_F$ with signed blend-side normals. Forming the 2-D planar arrangement $\mathcal{A}(\partial D_F \cup \{\gamma_k\})$ and removing every cell on the blend side of any $\gamma_k$ computes the surviving trim $F_{\text{new}} = F \setminus R$ uniformly — including total face consumption ($F_{\text{new}} = \emptyset$) when adjacent fillets swallow an intermediate face.

---

## I.3 Track A: Curved 2-D Offsets

### Problem Statement
Given a closed oriented planar region $\Omega \subset \mathbb{R}^2$ bounded by piecewise-$C^2$ loops $\Gamma = \partial \Omega$ (CCW outer loops, CW holes) and signed offset distance $d \ne 0$ ($d > 0$ outward, $d < 0$ inward), compute the regularized offset region:
$$\Omega_d = \bigl\{ \mathbf{x} \in \mathbb{R}^2 : \operatorname{sd}_\Omega(\mathbf{x}) \le d \bigr\}$$
where $\operatorname{sd}_\Omega$ is the signed Euclidean distance ($\operatorname{sd}_\Omega < 0$ inside $\Omega$, $> 0$ outside).

### Representation Table

| Input Curve | Exact Raw Offset $C_d(t) = C(t) + d\hat{\mathbf{n}}(t)$ | Kernel Representation & Grade |
|---|---|---|
| Line | Line | Exact Line (Certified) |
| Circle / Circular arc (radius $R$) | Circle / Arc (radius $R + \sigma d$; vanishes if $\le 0$) | Exact Arc (Certified) |
| Ellipse | 8th-degree algebraic toroid (non-rational) | Bounded-error $G^1$ biarc / cubic spline (Float-Decided, error $\le \varepsilon_{\text{off}}$) |
| Polynomial / Rational B-spline | Generally non-rational | Bounded-error $G^1$ biarc / cubic spline (Float-Decided, error $\le \varepsilon_{\text{off}}$) |

### Theorem 2.1 (Non-Rationality of General Polynomial Offsets — Farouki & Neff)
The exact offset $C_d(t) = C(t) + d\,\hat{\mathbf{n}}(t)$ of a polynomial curve $C(t)$ admits a rational parameterization if and only if $C$ is a Pythagorean-hodograph (PH) curve ($\|C'(t)\|$ is polynomial in $t$). Generic cubic B-splines and ellipses are non-PH; hence exact analytic representation holds only for lines and circular arcs, while general curves require an explicit bounded-error rational approximation with recorded Hausdorff error $\varepsilon_{\text{off}}$.

### Theorem 2.2 (Curvature Cusp Splitting & Inverted-Branch Elimination)
For a regular $C^2$ segment $C(t)$ with signed curvature $\kappa(t) = (C'_x C''_y - C'_y C''_x)/\|C'(t)\|^3$:
$$C'_d(t) = \bigl(1 + d\,\kappa(t)\bigr)\,C'(t).$$
1. **Cusps** occur at roots of $1 + d\,\kappa(t) = 0$.
2. Every sub-interval where $1 + d\,\kappa(t) < 0$ reverses orientation and lies strictly inside the forbidden open disk union $\bigcup_\tau B(C(\tau), |d|)$; therefore it **cannot contribute to $\partial \Omega_d$** and is discarded immediately upon splitting at all cusp roots.
3. On surviving intervals ($1 + d\,\kappa(t) > 0$), $C_d$ is locally regular and locally embedded; all remaining self-intersections are non-local.

### Theorem 2.3 (Global Self-Intersection & Topology Resolution via 2-D Arrangement)
Let $\mathcal{U}$ be the set of all non-inverted raw offset segments plus corner-join curves at convex turns (circular arcs of radius $|d|$ for arc joins, or tangent line extensions for miter/bevel joins). Form the 2-D planar arrangement $\mathcal{A}(\mathcal{U})$ by splitting every curve at all pairwise intersections and tangencies.
1. Every arrangement edge $e \in \mathcal{A}(\mathcal{U})$ lies either wholly on $\partial \Omega_d$ or is disjoint from $\partial \Omega_d$ except at endpoints.
2. An edge $e$ with interior midpoint $\mathbf{m}_e$ belongs to $\partial \Omega_d$ iff:
   - $\inf_{\mathbf{q} \in \Gamma} \|\mathbf{m}_e - \mathbf{q}\| = |d|$ (no source primitive of $\Gamma$ enters the open disk $B(\mathbf{m}_e, |d| - \tau_{\text{trim}})$), AND
   - the left-hand side of $e$ lies inside $\Omega_d$ ($\operatorname{sd}_\Omega(\mathbf{m}_e + \delta \hat{\mathbf{n}}_{\text{left}}) < d < \operatorname{sd}_\Omega(\mathbf{m}_e - \delta \hat{\mathbf{n}}_{\text{left}})$).
3. Tracing surviving directed edges automatically resolves local and global self-intersections, loop splitting (pinched necks), loop merging (bridged gaps), disappearing segments, and vanishing holes/islands.

### 5-Stage Construction Algorithm
1. **Split & Offset:** Compute exact offsets for lines/arcs. For ellipses/splines, isolate roots of $1 + d\kappa(t) = 0$ by subdivision + Brent/Newton, discard $1 + d\kappa < 0$ spans, and fit $G^1$ biarcs (or cubics) to each surviving span until $\max \|B(u) - C_d(t)\| \le \varepsilon_{\text{off}}$.
2. **Corner Joins:** Insert exact circular arcs (radius $|d|$) or miter extensions at opening corners; leave closing corners unjoined so Stage 3 trims them at their true intersection.
3. **2-D Arrangement:** Compute all pairwise intersections (closed-form quadratic for `Line`/`Arc` biarc representation!), split at sorted parameters, snap/merge coincident vertices within $\tau_v$, and wire cyclic half-edge neighborhoods.
4. **Distance Pruning:** Using a 2-D BVH over $\Gamma$, discard every half-edge whose midpoint violates Theorem 2.3.
5. **Loop Extraction:** Trace surviving half-edges into simple cycles; classify outer vs. hole loops via signed area and point-in-polygon nesting.

---

## I.4 Track B: Guide-Rail & Centerline Lofts (Levels L1–L6)

### Capability Ladder
- **L1:** Explicit correspondence between station wires (caller anchor or margin-separated shift).
- **L2:** Centerline-controlled section placement along a 3-D spine curve.
- **L3:** Single longitudinal guide rail.
- **L4:** Multiple compatible longitudinal guide rails (transfinite curve-network surface).
- **L5:** Boundary $G^1$/$C^1$ tangency and curvature constraints at end stations/rails.
- **L6:** General non-four-sided ($N$-sided) curve networks (deferred; typed refusal).

### Lemma 3.1 (Deterministic Cyclic Station Correspondence — L1)
Given two closed station wires partitioned into $r$ arcs with vertices $\{\mathbf{a}_i\}_{i=0}^{r-1}$ and $\{\mathbf{b}_i\}_{i=0}^{r-1}$, correspondence $(s, \sigma) \in \mathbb{Z}_r \times \{\pm 1\}$ is resolved in strict priority order:
1. Caller-supplied explicit vertex/edge anchor (never overridden).
2. Combinatorial forcing ($r = 2$ or matching semantic labels).
3. Strict-margin argmin of $\Phi(s, \sigma) = \sum_i \|\mathbf{a}_i - \mathbf{b}_{(s+\sigma i)\bmod r}\|^2$; overlapping best/runner-up enclosures refuse typed (`AmbiguousCorrespondence`).

### Lemma 3.2 (Rotation-Minimizing / Bishop Frame along Centerline — L2)
To avoid discontinuous Frenet flips across inflection points ($\kappa = 0$) of a 3-D centerline $\boldsymbol{\gamma}(v)$, transport an initial orthonormal frame $(\mathbf{T}_0, \mathbf{U}_0, \mathbf{V}_0)$ by the parallel-transport ODE:
$$\mathbf{U}'(v) = -\bigl(\mathbf{U}(v)\cdot\mathbf{T}'(v)\bigr)\,\mathbf{T}(v), \qquad \mathbf{V}(v) = \mathbf{T}(v) \times \mathbf{U}(v).$$
Discretely between stations, apply the **Double-Reflection RMF** ($O(h^4)$ accurate, exact orthonormality, inflection-immune). If a single guide rail $\mathbf{G}(v)$ accompanies the centerline, twist each station around $\mathbf{T}(v)$ so $\mathbf{U}(v)$ aligns with the perpendicular projection of $\mathbf{G}(v) - \boldsymbol{\gamma}(v)$ onto $\mathbf{T}(v)^\perp$.

### Theorem 3.3 (Gordon Transfinite Boolean-Sum Interpolation — L3/L4)
Let $\{P_j(u)\}_{j=0}^{m-1}$ at longitudinal parameters $0 = v_0 < \dots < v_{m-1} = 1$ be $m$ compatible B-spline profiles (common degree $p$ and knot vector $\mathcal{U}$), and $\{G_i(v)\}_{i=0}^{n-1}$ at circumferential parameters $0 = u_0 < \dots < u_{n-1} = 1$ be $n$ compatible B-spline guide rails (common degree $q$ and knot vector $\mathcal{V}$) satisfying network compatibility:
$$\|P_j(u_i) - G_i(v_j)\| \le \tau_{\text{net}} \qquad \forall\, i, j.$$
Define:
- Profile loft $\mathbf{S}_u(u, v) = \sum_{j=0}^{m-1} \phi_j(v)\,P_j(u)$ with cardinal functions $\phi_j(v_k) = \delta_{jk}$,
- Guide loft $\mathbf{S}_v(u, v) = \sum_{i=0}^{n-1} \psi_i(u)\,G_i(v)$ with cardinal functions $\psi_i(u_\ell) = \delta_{i\ell}$,
- Tensor correction $\mathbf{S}_{uv}(u, v) = \sum_{i,j} \psi_i(u)\phi_j(v)\,\mathbf{Q}_{ij}$ where $\mathbf{Q}_{ij} = \frac{1}{2}(P_j(u_i) + G_i(v_j))$.

Then the **Gordon surface**
$$\mathbf{S}(u, v) = \mathbf{S}_u(u, v) + \mathbf{S}_v(u, v) - \mathbf{S}_{uv}(u, v)$$
satisfies:
1. $\mathbf{S}(u, v_k) = P_k(u)$ identically for all $u \in [0,1]$ and every profile $k$;
2. $\mathbf{S}(u_\ell, v) = G_\ell(v)$ identically for all $v \in [0,1]$ and every guide $\ell$;
3. After degree elevation and Boehm knot-vector union $(\mathcal{U}^*, \mathcal{V}^*)$, all three terms share the identical tensor-product B-spline basis, so $\mathbf{S}$ collapses into a **single standard tensor-product B-spline surface** (zero new surface representation).

*Proof:* At $v = v_k$, $\phi_j(v_k) = \delta_{jk} \implies \mathbf{S}_u(u,v_k) = P_k(u)$ and $\mathbf{S}_{uv}(u,v_k) = \sum_i \psi_i(u)\mathbf{Q}_{ik} = \sum_i \psi_i(u) G_i(v_k) = \mathbf{S}_v(u,v_k)$, so $\mathbf{S}_v - \mathbf{S}_{uv} \equiv 0$. Symmetric for $u = u_\ell$. $\square$

*Single-rail specialization (L3):* $\mathbf{S}(u,v) = \mathbf{S}_u(u,v) + \psi_0(u)\bigl(G_0(v) - \mathbf{S}_u(u_0, v)\bigr)$ with smooth blending function $\psi_0(u_0) = 1$.

### Theorem 3.4 (Boundary $G^1$/$C^1$ Cross-Derivative Ribbon Blending — L5)
Replacing Lagrange B-spline interpolation in $\mathbf{S}_u$ with clamped cubic Hermite B-spline interpolation adds boundary derivative rows $\partial_v \mathbf{S}(u, 0) = \mathbf{D}_0(u)$ and $\partial_v \mathbf{S}(u, 1) = \mathbf{D}_1(u)$ to the banded collocation system, delivering exact $C^1$ (and therefore $G^1$) tangency to adjacent support surfaces while remaining a single tensor-product B-spline patch.

---

## I.5 Track C: General Curved-on-Curved Tangencies

### Contact Classification
1. **C1 — Analytically constructed tangency:** fillet-to-support contact, tangent boss/revolve mate, offset contact. *(Very high frequency.)*
2. **C2 — Partial coincident curved regions:** overlapping coaxial cylinders, concentric spheres, shared surface patches. *(Very high frequency.)*
3. **C3 — Isolated point contact:** sphere tangent to plane/cylinder/sphere; torus grazing plane. *(High frequency.)*
4. **C4 — First-order curve tangency (simple fold):** surfaces tangent along a 1-D curve $\Gamma$ with strictly non-zero transverse normal curvature difference. *(Very high frequency.)*
5. **C5 — Tangent branch splitting / merging ($A_1$ saddle):** intersection self-touches at a critical point (e.g., two equal-radius intersecting cylinders). *(High frequency.)*
6. **C6 — Higher-order osculation ($A_{\ge 3}$):** matching curvatures / higher jets along a curve or point on arbitrary splines. *(Low frequency, extreme difficulty — explicit refusal boundary.)*

### Theorem 4.1 (Provenance-Inherited Constructed Tangency — Tier 1)
When a constructive feature (fillet, offset, $G^1$ loft) authors surface $F_B$ tangent to support surface $F_S$ along shared edge $E$, $\hat{\mathbf{n}}_{F_B} = \pm \hat{\mathbf{n}}_{F_S}$ along $E$ is an exact identity by construction.
- Recording an explicit **tangency provenance relation** $(F_B, F_S, E, \text{side\_kind})$ in the B-rep topology table and propagating it under rigid/affine transforms (note: invertible affine maps preserve tangency!) and face splitting allows downstream Boolean operations to **inherit** the contact directly as a non-crossing contact edge instead of rediscovering it numerically.
- Membership parity does **not** flip across a same-side tangent contact. When a third cutter face $F_C$ crosses $(F_B, F_S)$ near $E$, $E$'s tangent and shared normal provide the exact shared exit condition for both $F_B \cap F_C$ and $F_S \cap F_C$.

### Theorem 4.2 (Exact Analytic Quadric–Quadric Tangency & Co-Surface Overlay — Tier 2)
For canonical analytic surfaces `{Plane, Cylinder, Cone, Sphere, Torus}`:
1. **Co-surface coincidence (C2):** Identical canonical surface invariants route the pair directly to a **2-D UV overlay** in the shared natural chart $(\theta, h)$ or $(\theta, \phi)$, avoiding 3-D singular marching altogether.
2. **Closed-form quadric tangencies (C3–C5):**
   - Plane–quadric signed distance $= R$ (or $R \pm r$) $\implies$ exact contact ruling (cylinder/cone), point (sphere), or circle (torus).
   - Parallel cylinders with axis separation $d = |R_1 \pm R_2|$ $\implies$ exact contact ruling.
   - Equal-radius intersecting cylinders ($R_1 = R_2$) $\implies$ intersection decomposes exactly into **two planar ellipses** in the bisector planes of the axes, crossing transversely at the two $A_1$ saddle points (C5 resolved analytically).
   - Concentric/tangent spheres with $d = |R_1 \pm R_2|$ $\implies$ exact contact point or circle.

### Theorem 4.3 (Exact Boundary-Factor Deflation at Collapsed Poles)
For a rational surface $\mathbf{S}(u,v) = \mathbf{A}(u,v)/W(u,v)$ with a collapsed boundary side (e.g., sphere pole or cone apex on $v = 1$), the polynomial normal numerator $\mathbf{M} = W(\mathbf{A}_u \times \mathbf{A}_v) - W_v(\mathbf{A}_u \times \mathbf{A}) - W_u(\mathbf{A} \times \mathbf{A}_v)$ vanishes identically on $v = 1$. Exact Bernstein division extracts the linear boundary factor $\ell(u,v)^k$ with exact zero remainder:
$$\mathbf{M}(u,v) = \ell(u,v)^k\,\mathbf{M}^*(u,v),$$
yielding a non-vanishing deflated normal $\mathbf{M}^*$ up to and including the pole for contact typing and marching.

### Theorem 4.4 (First-Order Curve Tangency Augmented System & Fold Criterion — Tier 3)
On two general parametric surfaces $\mathbf{S}_1(u_1,v_1), \mathbf{S}_2(u_2,v_2)$, a 1-D tangency curve satisfies the 5-equation system in 4 unknowns:
$$\mathbf{F}(u_1,v_1,u_2,v_2) = \begin{pmatrix} \mathbf{S}_1(u_1,v_1) - \mathbf{S}_2(u_2,v_2) \\ (\mathbf{n}_1 \times \mathbf{n}_2)\cdot \mathbf{e}_1 \\ (\mathbf{n}_1 \times \mathbf{n}_2)\cdot \mathbf{e}_2 \end{pmatrix} = \mathbf{0}$$
where $\{\mathbf{e}_1, \mathbf{e}_2\}$ spans $\mathbf{n}_1^\perp$. The contact is a **simple non-osculating fold** iff the transverse normal-curvature jump across curve tangent $\mathbf{t}$ is nonzero:
$$\Delta\kappa_\perp = (\mathrm{II}_1 - \mathrm{II}_2)(\mathbf{w}, \mathbf{w}) \ne 0, \qquad \mathbf{w} = \hat{\mathbf{n}} \times \mathbf{t}.$$
When $|\Delta\kappa_\perp| > \tau_{\text{fold}}$, $D\mathbf{F}$ has rank 3 with a 1-D tangent kernel; Gauss–Newton predictor–corrector traces the curve cleanly and classifies it as non-crossing. When both $\sigma_3/\sigma_1(D\mathbf{F})$ and $|\Delta\kappa_\perp|$ collapse (C6 higher-order osculation), refuse typed (`SingularTangencyUnresolved`).

---

## I.6 Track D: General Shelling & 3-D Offsetting

### Problem Statement
Given a closed solid $M$, an optional subset of **open faces** $\mathcal{O} \subset \mathcal{F}(M)$, and signed wall thickness $t \ne 0$:
- **Closed offset** ($\mathcal{O} = \emptyset$): construct the offset solid $M_t$.
- **Hollow shell** ($\mathcal{O} \ne \emptyset$): construct the walled solid $M \setminus M_t$ (inward, $t < 0$) or $M_t \setminus M$ (outward, $t > 0$) pierced cleanly through $\mathcal{O}$.

### Theorem 5.1 (Weingarten Focal-Set Regularity & Closed-Form Interval Bound)
For a $C^2$ surface $\mathbf{S}(u,v)$ with unit normal $\hat{\mathbf{n}}$, shape operator $W = \mathrm{I}^{-1}\mathrm{II}$, mean curvature $H = \frac{1}{2}\operatorname{tr}(W)$, and Gaussian curvature $K = \det(W)$:
$$J_t(u,v) = \det(I - tW) = (1 - t\kappa_1)(1 - t\kappa_2) = 1 - 2Ht + Kt^2.$$
1. $\mathbf{S}_t = \mathbf{S} + t\hat{\mathbf{n}}$ is locally regular iff $J_t > 0$ everywhere (no focal point $1/\kappa_i$ reached).
2. Given interval enclosures $[H] = [H_{\text{lo}}, H_{\text{hi}}]$ and $[K] = [K_{\text{lo}}, K_{\text{hi}}]$ from derivative bounds (without computing principal curvatures), for $t \ge 0$ the affine-in-$(K,H)$ lower envelope is attained at the single corner $(K_{\text{lo}}, H_{\text{hi}})$:
   $$J_t \ge K_{\text{lo}}\,t^2 - 2 H_{\text{hi}}\,t + 1.$$
   The smallest positive root $t_{\text{focal}}$ of $K_{\text{lo}} t^2 - 2 H_{\text{hi}} t + 1 = \eta_J$ is a certified lower bound on focal-free offset thickness.

### Theorem 5.2 (Stratified Offset Contact Complex & Bottleneck Theorem)
The exact rounded offset boundary of $M$ at distance $|t|$ stratifies into:
- **$k = 1$ (Face strata):** $\mathbf{S}_t = \mathbf{S} + t\hat{\mathbf{n}}$, regular where $J_t > 0$, reach bound $\rho_F = |t|$.
- **$k = 2$ (Edge strata):** constant-radius canal surfaces (Theorem 1.1) for arc joins, or offset face–face intersection curves for sharp joins.
- **$k = 3$ (Corner strata):** spherical patches / triple-offset vertices.

Let $d_{\min}$ be the minimum Euclidean distance between all **non-adjacent** source strata of $M$.
1. **Local regime ($|t| < \min(t_{\text{focal}}, d_{\min}/2)$):** Global self-intersection is mathematically impossible; local star embedding + pairwise neighbor trimming produces a globally embedded manifold solid (Jordan–Brouwer corollary).
2. **Global regime ($|t| \ge d_{\min}/2$):** Non-adjacent offset strata may collide, causing topology changes (absorbed ribs, split cavities, pinched necks). Global surface–surface arrangement and signed-distance cell classification ($\operatorname{sd}_M(\mathbf{p}_{\text{cell}}) \lessgtr t$, the 3-D analogue of Theorem 2.3) are required.

### Theorem 5.3 (Exact Analytic Surface Offsets vs. Non-Rational Spline Offsets)
- **Exact closed-form offsets:** `Plane → Plane`, `Cylinder(R) → Cylinder(R ± t)` (vanishes if $\le 0$), `Sphere(R) → Sphere(R ± t)` (vanishes if $\le 0$), `Cone(apex, α) → Cone(apex ∓ (t/sin α)a, α)`, `Torus(R, r) → Torus(R, r ± t)` (vanishes if $\le 0$; spindle if $\ge R$).
- **General B-spline surfaces:** Non-rational in general; represent via adaptive Greville-interpolated bicubic B-spline fitting of $\mathbf{S} + t\hat{\mathbf{n}}$ within certified positional error $\varepsilon_{\text{off}}$ and normal error $\varepsilon_n$, guarded by $J_t > \eta_J$ (refusing or clamping at focal sets).

---

## I.7 External Computational-Geometry Audit Questions

1. **Track A (Biarc vs. Cubic Arrangement):** For 2-D non-PH spline offsets, is $G^1$ biarc approximation (keeping the arrangement purely `Line`/`Arc` with closed-form quadratic intersections) strictly preferable to arranging degree-3 Bezier curves directly, or do near-inflection flat spans create large-radius arc conditioning hazards where hybrid `Line`/`Arc`/`Cubic` arrangement is safer?
2. **Track B (Rational Profiles + Polynomial Guides in Gordon Surfaces):** When profiles have rational weights (exact circular arcs) and guides are polynomial ($w = 1$), what is the cleanest compatibility rule for constructing $\mathbf{S}_u + \mathbf{S}_v - \mathbf{S}_{uv}$ in homogeneous $\mathbb{R}^4$ vs. Cartesian $\mathbb{R}^3$ without introducing radial distortion on circular sections?
3. **Track C (Provenance Invalidation):** Under Theorem 4.1, what minimal geometric invariant should a constructed tangency record store so that partial trimming or non-uniform scaling preserves soundness without false-positive non-crossing verdicts?
4. **Track D (Critical-Width Channels at $|t| = d_{\min}/2$):** When resolving global self-intersections via 3-D surface arrangement + signed-distance classification, two opposing offset walls whose separation equals *exactly* $2t$ meet tangentially (C2/C4). Does Track D Phase B strictly depend on Track C Tier 2 (co-surface + quadric tangency) to close cleanly in that boundary case?
5. **Curved Fillet Migration (Setback Ribbons on Curved Faces):** Lemma 1.2's corner-advance bicubic setback fill assumes constant-normal (affine) support planes along the $2n$ rim arcs. What is the minimal cross-tangent degree/representation needed to preserve exact $G^1$ continuity along curved spring arcs without blowing up patch degree?

---

# PART II — Codebase-Specific Implementation Blueprint (For Developer Agents)

This part maps Part I's mathematics directly onto the `look` repository (`branch: session/cover-domain`, worktree `loop/slots/10/wt`).

## II.1 Codebase Architecture & Authoritative Hot Path

### Live Crates & Modules
- **Core Boolean & Topology Authority (`vendor/truck/truck-shapeops/src/boolean/`):**
  - `nary.rs`: `RationalNet` (`eval_uv`, `eval_jet_uv`, `from_parts`, `from_parts_with_pole`, `loop_uv`, `pole`), `LeafFaceInput`, `LeafBoundary::from_face_inputs`, `LeafSolid`, `Realized`.
  - `nassemble.rs`: R6 assembly, `homology_passes`, `triangulate_leaf_face`, `realized_to_leaf_solid`.
  - `result_table.rs` (~3.0k LOC): `ResultTable`, `FaceCarrier`, `EdgeCarrier`, `EdgeHandle`, `ResultFace`, `ResultEdge`, `merge_coplanar_planar_faces`, `exact_volume_and_area`, `bbox`, `replace_faces` (atomic revision publish), `to_leaf_solid` (splits holed planar faces into existing-vertex triangles for R3 re-entry).
  - `blend_rewrite.rs` (~2.1k LOC): Step 3 `rewrite_blend(table, handles, BlendKind)`.
  - `ruled_tangency.rs`, `float_trace.rs`, `float_march.rs`, `float_cover/`, `face_arrangement.rs`, `incidence.rs`, `nsplit.rs`, `membership.rs`: R3/R4 n-ary Boolean engine.
- **Bridge, CSG IR & Realize (`truck123d/src/`):**
  - `bd_bridge.rs`: `TreeNode` JSON schema (`Part`, `Boolean`, `Fillet`, `BlendRewrite`, `Group`, `SkipMarker`), `SolidSpec`, `ProfileEdge`, `LatheEdge`.
  - `csg/{ir.rs, normalize.rs, eval.rs}`: `Csg`, `Recipe::{Solid, Filleted, BlendRewrite}`, `BlendRewriteKind`.
  - `realize/{mod.rs, query.rs, materialize.rs, leaf/*.rs}`: `realize_tree`, `eval_blend_rewrite`, `solid_set_facts`, `solid_set_edges`, `solid_set_faces`, `write_solid_set_glb`, leaf builders (`loft.rs`, `prism.rs`, `lathe.rs`, `tube.rs`, `reconcile.rs`).
  - `python.rs` & `lib.rs`: pyo3 exports `bd_realize`, `bd_realize_facts`, `bd_realize_edges`, `bd_realize_faces`, `bd_realize_glb`.
- **Python Front-End (`corpus/ttc/door.py`):**
  - `_RealizedEdgeRef`, `_FaceRef`, `_EdgeSelection`, `_FaceSelection`, `_BlendRewriteResult`, `fillet()`, `chamfer()`. Under `door._REALIZE = True`, both primitives and realized solids use the unified `ResultTable` path.

### Repo Invariants (Hard Rules)
- Never edit `truck_base::evidence` (frozen).
- Never import `truck-topology` or `truck-certified::TensorBernsteinPatch` into the live `boolean/` or `realize/` hot path; port the math cleanly onto `RationalNet` + `ResultTable`.
- Always build in `target/session_fast` with `--profile quick --locked -j 1` (memory-constrained host); use `target/release` only for recorded performance benchmarks.
- Run `cargo fmt --all -- --check`, `cargo check --profile quick --locked -j 1 -p truck-shapeops -p truck123d`, `sweep_row` regression pins, and `step3_selection_and_rewrite` before committing.

---

## II.2 Quarantined Code Reuse Map (Exact Files & Porting Targets)

| Capability | Quarantined Source File(s) | Exact LOC | What to Port | Target Live Module |
|---|---|---:|---|---|
| **Curved Fillets (Migration)** | `vendor/truck/truck-shapeops/src/fillet/experiment.rs`<br>`vendor/truck/truck-certified/src/construct/canal.rs`<br>`vendor/truck/truck-certified/src/kernel/canal.rs`<br>`vendor/truck/truck-certified/src/construct/setback.rs`<br>`vendor/truck/truck-certified/src/construct/face_consumption.rs` | 1,600<br>608<br>1,683<br>1,666<br>567 | Rolling-ball predictor–corrector marching; torsion-free canal regularity gate; $n \ge 4$ corner-advance bicubic setback; UV trim-arrangement face consumption | `vendor/truck/truck-shapeops/src/boolean/blend_curved.rs` + `blend_rewrite.rs` |
| **Track A: Curved 2-D Offsets** | `vendor/truck/truck-geometry/src/arrange.rs` *(caveat: v1 refuses irrational intersections — adapt half-edge wiring & cycle trace onto graded float vertices, mirroring `face_arrangement.rs`)* | 3,116 | Half-edge cyclic sort, loop tracing, region nesting; pair with `VertexGrid2D` from `boolean/face_arrangement.rs` | `truck123d/src/realize/leaf/offset2d.rs` (new) + `door.py::offset` |
| **Track B: Guide-Rail Lofts** | `vendor/truck/truck-certified/src/construct/correspondence.rs`<br>`vendor/truck/truck-certified/src/construct/gordon.rs`<br>`vendor/truck/truck-certified/src/construct/banded.rs` | 230<br>280<br>275 | L1 cyclic shift resolver; L3/L4 Gordon Boolean-sum `S_u + S_v - S_uv`; L5 clamped Hermite banded solver | `truck123d/src/realize/leaf/reconcile.rs` + `loft.rs` + `bd_bridge.rs` (`SolidSpec::Loft` optional `guides`/`centerline`/`anchors`) |
| **Track C: Curved Tangencies** | `vendor/truck/truck-certified/src/construct/deflate.rs`<br>`vendor/truck/truck-certified/src/construct/normal_cone.rs`<br>`vendor/truck/truck-certified/src/construct/contact3.rs`<br>Live: `boolean/ruled_tangency.rs`, `boolean/incidence.rs` | 768<br>859<br>836 | Bernstein boundary-factor deflation; normal-cone separation; triple-contact solver; extend `ResultTable` with `tangencies: Vec<TangencyRecord>` | `vendor/truck/truck-shapeops/src/boolean/result_table.rs` + `ruled_tangency.rs` + `float_trace.rs` + `nclassify.rs` |
| **Track D: Shelling & 3-D Offsets** | `vendor/truck/truck-certified/src/construct/thickness.rs`<br>`vendor/truck/truck-certified/src/construct/offset_strata.rs`<br>`vendor/truck/truck-certified/src/construct/shell.rs`<br>`vendor/truck/truck-certified/src/construct/stars.rs`<br>`vendor/truck/truck-certified/src/construct/graphdisk.rs` | 743<br>656<br>620<br>783<br>483 | Closed-form focal bound $t_{\text{focal}}$; face/edge/corner strata + reach bounds; non-adjacent BVH $d_{\min}/2$ bottleneck bound; star embedding | `vendor/truck/truck-shapeops/src/boolean/shell_rewrite.rs` (new) + `TreeNode::ShellRewrite` / `Recipe::ShellRewrite` |

---

## II.3 Per-Track Developer Implementation Checklist

### Track A — Curved 2-D Offsets (`~1.2k–2.0k LOC`)
1. Create `truck123d/src/realize/leaf/offset2d.rs`:
   - Input: `outer: &[ProfileEdge]`, `holes: &[Vec<ProfileEdge>]`, `distance: f64`, `join: OffsetJoin::{Arc, Miter { limit }, Bevel}`, `tol: f64`.
   - Implement `split_cusps_and_fit_biarcs(spline_or_ellipse, d, tol) -> Vec<Seg2D>` (`Seg2D::{Line, Arc}`) using `CurveNet` evaluation/derivatives from `loft.rs`.
   - Implement `arrange_line_arc_2d(segs: &[Seg2D], tol: f64)` with exact quadratic line–line, line–arc, arc–arc solvers, `VertexGrid2D` snapping, and cyclic half-edge wiring.
   - Implement `prune_by_signed_distance` using a 2-D AABB/BVH over the original `ProfileEdge` segments.
   - Extract oriented outer + hole loops back into `Vec<(Vec<ProfileEdge>, Vec<Vec<ProfileEdge>>)>`.
2. Wire into `truck123d/src/python.rs` (`bd_offset_2d`) and `corpus/ttc/door.py` (`offset(face_or_wire, amount, kind=Kind.ARC)`), replacing the polygon-only 2-D offset when arcs/splines are present.
3. Add integration test `truck123d/tests/track_a_curved_offset2d.rs` covering exact analytic areas, neck pinch, gap merge, vanishing hole, and spline cusp clipping.

### Track B — Guide-Rail & Centerline Lofts (`~1.5k–2.0k LOC` for L1–L4)
1. Extend `SolidSpec::Loft` in `truck123d/src/bd_bridge.rs` with backward-compatible `#[serde(default)]` fields:
   - `anchors: Vec<usize>` (L1 explicit per-station start-vertex index),
   - `centerline: Option<Vec<ProfileEdge>>` (L2 spine),
   - `guides: Vec<Vec<ProfileEdge>>` (L3/L4 longitudinal rails, each tagged with optional station `u_param`).
2. Port `correspondence.rs` into `truck123d/src/realize/leaf/reconcile.rs` (L1).
3. Add Double-Reflection RMF (`compute_rmf_frames`) in `truck123d/src/realize/leaf/loft.rs` (L2).
4. Port `gordon.rs` (`gordon_surface_net`) into `truck123d/src/realize/leaf/loft_nets.rs`: unify profile and guide knot vectors via Boehm knot insertion, verify $\|P_j(u_i) - G_i(v_j)\| \le \tau_{\text{net}}$, form `S_u + S_v - S_uv` directly into `RationalNet`, and cap into `AuthoredK` → `LeafSolid` (L3/L4).
5. Wire `door.py` `loft(sections, guides=..., centerline=...)` and add `truck123d/tests/track_b_guided_loft.rs` (including a downstream Boolean cut through a 4-rail Gordon loft!).

### Track C — Provenance Tangency & Curved Fillets (`~2.5k–4.5k LOC` + `~2.5k–3.5k LOC`)
1. Extend `ResultTable` (`result_table.rs`) with:
   - `pub struct TangencyRecord { pub face_a: FaceId, pub face_b: FaceId, pub edge: EdgeId, pub same_side: bool, pub grade: ContactGrade }`
   - Emit `TangencyRecord` automatically from `blend_rewrite.rs` on every authored fillet-to-support contact edge (and preserve/remap across `replace_faces` and `to_leaf_solid`).
2. Feed `TangencyRecord`s into `LeafSolid` / R3 (`float_trace.rs` + `ruled_tangency.rs`) so provenanced tangent contacts become non-crossing contact edges directly (generalizing the existing plane-on-ruling rule).
3. Add analytic quadric–quadric tangency & co-surface 2-D UV overlay in `float_trace.rs` (equal-radius crossing cylinders → 2 exact ellipses; parallel tangent cylinders → contact ruling; coaxial equal-radius cylinders → 2-D $(\theta, h)$ overlay).
4. Migrate curved rolling-ball marching (`experiment.rs`), canal regularity (`canal.rs`), $n \ge 4$ setback (`setback.rs`), and UV face consumption (`face_consumption.rs`) into `boolean/blend_curved.rs`, invoked by `blend_rewrite.rs` when an edge has non-planar/non-perpendicular curved supports or vertex valence $\ge 4$.

### Track D — General Shelling & 3-D Offsetting (`~3.5k–5.5k LOC` Phases A–B; `+2.5k–4.0k LOC` Phase C)
1. Add `TreeNode::ShellRewrite { base, open_faces: Vec<u64>, thickness: f64, join_type, placement }` in `bd_bridge.rs`, `Recipe::ShellRewrite` in `csg/ir.rs`, and `eval_shell_rewrite` in `realize/mod.rs` (mirroring `BlendRewrite` exactly!).
2. Create `vendor/truck/truck-shapeops/src/boolean/shell_rewrite.rs`:
   - Port `t_focal` and `d_min_over_nonadjacent` from `construct/thickness.rs`.
   - **Phase A (local analytic, $|t| < \min(t_{\text{focal}}, d_{\min}/2)$):** exact analytic carrier offsets (Theorem 5.3), neighbor edge/vertex intersection, UV trim via `face_arrangement.rs`, open-face rim wall stitching, atomic `ResultTable` publish.
   - **Phase B (global, $|t| \ge d_{\min}/2$):** route self-intersecting offset sheets through the live R3 `float_trace` + `face_arrangement` + R4 signed-distance classification ($\operatorname{sd}_M \lessgtr t$) + R6 `nassemble` → `ResultTable`.
   - **Phase C (spline faces):** adaptive Greville-interpolated bicubic `RationalNet` fitting of $\mathbf{S} + t\hat{\mathbf{n}}$ guarded by $J_t > \eta_J$.
3. Expose `bd_shell` / `offset_3d` in `python.rs` and `door.py::offset(solid, amount, openings=...)`, and verify with closed-form box/cylinder/sphere/L-bracket/rib-absorption/lofted-dome tests.

---

## II.4 Build & Verification Commands (Reference for Implementing Agents)

```powershell
# Fast inner loop (from loop/slots/10/wt)
$env:CARGO_TARGET_DIR = 'C:/Users/stefa/look/target/session_fast'
cargo build --profile quick --locked -j 1 -p truck123d --lib
cargo test  --profile quick --locked -j 1 -p truck123d --test step3_selection_and_rewrite -- --nocapture

# Mandatory regression bar before committing
cargo fmt --all -- --check
cargo check --profile quick --locked -j 1 -p truck-shapeops -p truck123d
cargo test  --profile quick --locked -j 1 -p truck123d --test sweep_row -- `
  ruled_tangency_survives_a_second_boolean `
  grazing_cuts_trace_to_the_closed_form `
  loft_apex_cuts_match_the_closed_form `
  airbox_m000_surface_volume_matches_the_ruled_reference
```
