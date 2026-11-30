# Constructive Geometry Features Build Specification (Revision 2)

**Date:** 2026-11-30  
**Revision 2:** Incorporates the external computational-geometry audit (*Mathematical Foundations and Shared Implementation Contract, Rev 2*): corrects 11 mathematical/semantic defects in Rev 1 (miter vs. Euclidean semantics, cell-based arrangement selection, exact Gordon crossing reconciliation & rational weight cycles, tangency vs. crossing non-equivalence, cone/torus orientation-sensitive contacts, signed focal-homotopy regularity, non-adjacent separation soundness, and candidate-boundary regularization), adopts lazy source-domain evaluation & threshold-first distance queries, and reorganizes delivery into dependency-ordered milestones **M0–M8**.

- **Part I (Generic Computational-Geometry Theory)** contains **zero repository jargon** and states every theorem, counterexample, obligation, and non-claim cleanly.
- **Part II (Codebase Implementation Blueprint & LOC Plan)** maps Part I onto `loop/slots/10/wt` (`session/cover-domain`) with exact live/quarantined reuse tables, milestone M0–M8 checklists, realistic LOC budgets, and verification/runtime instrumentation.

---

# PART I — Generic Computational-Geometry Theory & Contracts

## I.1 Foundational Model, Evidence & Identity Law

Let a solid be a compact regular closed set $M = \overline{\operatorname{int} M} \subset \mathbb{R}^3$. Regular closedness and manifold representability are distinct properties (e.g., critical offset levels can produce regular closed sets with non-manifold pinch points). Distinguish an **intended** geometric map $S^*: D \to \mathbb{R}^3$ from its **realized** carrier $\widetilde{S}: D \to \mathbb{R}^3$, even when they agree analytically.

### Product Evidence Contract
Every construction retains **independent propositions** with separate grades (`Certified`, `Snapped { eta <= tau }`, `FloatDecided`, or explicitly `Unresolved`):
1. Identity and incidence (which entities are equal or attached).
2. Representation error ($e_0 = \sup_D \|S^* - \widetilde{S}\|$, $e_1 = \sup_D \|DS^* - D\widetilde{S}\|_2$, and normal error; explicitly tagged as certified upper bound, empirical estimate, or unknown).
3. Numerical solver residual (note: a residual alone never proves root completeness, global embedding, or exact incidence).
4. Local regularity and orientation.
5. Contact sidedness and restricted validity domain.
6. Global coverage, separation, and embedding.
7. Topological assembly and region membership.

### Proposition 1.1 (No Universal Proximity Identity)
*No positive universal distance threshold $\tau > 0$ can identify geometric vertices without potentially changing topology.*  
*Proof:* A rectangular strip of width $0 < w < \tau$ and positive length has distinct opposite-side vertices within $\tau$; identifying them collapses the strip and changes boundary incidence. $\square$  
**Policy:** Proximity may generate candidates but may **never** establish identity or incidence. Roots are named by canonical source restrictions and isolated root identity; multiway intersections require an established common-root equivalence. Maintain one UV placement per `(root_name, face)` (except authorized seam twins) and one ordered subdivision per shared edge.

### Proposition 1.2 (Regular Immersion $\ne$ Embedding)
*A regular immersion of a closed combinatorial 2-manifold need not be an embedded boundary.*  
*Proof:* On the closed torus domain, $S(u,v) = ((3+\sin u)\cos v, (3+\sin u)\sin v, \sin 2u)$ has orthogonal, everywhere-nonzero derivatives yet self-intersects along $S(0,v) = S(\pi,v)$. Combinatorial edge pairing and mod-2 homology do not inspect images of disjoint parameter neighborhoods. $\square$  
**Obligation:** Local immersion, oriented local stars, nonlocal embedding, and region membership must be audited independently.

### Theorem 1.3 (Approximation Stability — Separation & Immersion)
1. *(Separation)* If compact sets $A, B$ have distance $\delta > 0$ and realized sets have Hausdorff errors $\le \epsilon_A, \epsilon_B$, then $\operatorname{dist}(\widetilde{A}, \widetilde{B}) \ge \delta - \epsilon_A - \epsilon_B$.
2. *(Immersion)* If $\sigma_{\min}(DS^*) \ge m > 0$ and $e_1 < m$, then $\widetilde{S}$ is an immersion ($\|D\widetilde{S}v\| \ge m - e_1 > 0$).
3. *(Non-isotopy near tangency)* Neither bound implies global isotopy: $y = 0$ vs. $y = x^2 \pm \epsilon$ changes intersection count for arbitrarily small $\epsilon > 0$.

### Lazy Source-Domain Evaluation & Separable Bézier Extraction
- **Execution order (default):** *describe intended geometry → bound and reduce → solve necessary relationships → select surviving domains → realize and assemble.* Exact analytic and inexpensive eager paths remain direct fast paths.
- **Conditional equivalence:** For exact maps, restricting $S^*$ to $D'$ before realization equals realizing before restricting. For approximate realization, intended trim roots are **not** automatically roots of $\widetilde{S}$; realized attachment and topology correspondence must be re-verified after fitting.
- **Proposition 1.4 (Separable Bézier Extraction):** On a tensor-product spline span, univariate B-spline-to-Bernstein operators $E_u, E_v$ depend only on degree, knot vector, and span index, giving local homogeneous Bézier coefficients $B = E_u P E_v^T$. Cache $E_u, E_v$ separately from materialized patches; check positive denominator before Cartesian enclosure.
- **Filtered indirect predicates:** For constructed line intersections $p = a + u N / D$ ($D \ne 0$), compute orientation signs directly via $D\det(v, a-b) + N\det(v, u)$ (times $\operatorname{sgn}(D)$) before rounding $p$, using floating filters first and exact/interval fallback only on ambiguous signs.

---

## I.2 Track A — Planar Offsets

### Semantics (Euclidean Round vs. Miter/Bevel)
For a regular closed planar region $\Omega \subset \mathbb{R}^2$ (outer CCW, holes CW, signed distance $\operatorname{sd}_\Omega < 0$ inside), the **Euclidean offset** is:
$$\Omega_d = \operatorname{reg}\{ x \in \mathbb{R}^2 : \operatorname{sd}_\Omega(x) \le d \}, \qquad \operatorname{reg} X = \overline{\operatorname{int} X}.$$
- **Round joins** are the exact Euclidean offset.
- **Miter and bevel joins** define a **different operation** (an outward 90° miter tip lies at distance $\sqrt{2}\,d$, not $d$). They share the 2-D arrangement machinery but must use their own declared winding/contour selector — **never** the Euclidean distance oracle.

### Raw Offset, Curvature Singularities & Pruning
For a regular $C^2$ segment $C$ with unit tangent $T$, right normal $n$, and signed curvature $\kappa$ ($dT/ds = -\kappa n$):
$$C_d = C + d n, \qquad C'_d = (1 + d\kappa) C'.$$
- A zero of $1 + d\kappa$ is a **singular parameter** (not necessarily an ordinary cusp); root isolation must handle even-multiplicity roots and identically zero intervals.

**Theorem 2.1 (Local Rejection of Inverted Branches):** At an interior regular source point where $1 + d\kappa(s_0) < 0$, $x = C(s_0) + d n(s_0)$ is **not** a nearest-boundary point at distance $|d|$.  
*Proof:* $f(s) = \frac{1}{2}\|C(s) - x\|^2$ satisfies $f'(s_0) = 0$ and $f''(s_0) = 1 + d\kappa(s_0) < 0$, so nearby source points are strictly closer. $\square$  
*(Note: Applies to Euclidean level-set offsets only; does not authorize pruning arbitrary miter/bevel extensions.)*

**Theorem 2.2 (Necessary Euclidean Candidates):** Every point on a nonzero Euclidean level set has a nearest source point; if interior to a smooth segment, displacement is normal to the tangent; if at a corner, displacement lies on the radius-$|d|$ corner circle.

**Theorem 2.3 (Conditional Arrangement Extraction):** Let a finite complete arrangement of candidate curves partition $\mathbb{R}^2$ into connected open cells (with all intersections, overlaps, and singular events represented). If $\partial \Omega_d$ is contained in the candidate union, membership is constant in every open cell, and $\partial \Omega_d$ is the closure of edges separating selected and unselected 2-D cells (removing 0-D/1-D remnants).  
*Important:* For **approximated** candidates (e.g., $G^1$ biarcs for non-PH spline/ellipse offsets), $\partial \Omega_d$ need not lie in the arrangement; Theorem 2.3 applies either to declared realized-region semantics or after a topology correspondence is established.

### Source-Domain Trimming & Conditional Winding Propagation
For candidate $x = C(s) + d n(s)$ and competing source point $Q(q)$, define:
$$D(s, q) = \|C(s) - Q(q)\|^2 + 2d\,n(s)\cdot(C(s) - Q(q)) = \|x - Q(q)\|^2 - d^2.$$
**Proposition 2.4:** $D(s, q) < 0$ proves $x$ is strictly closer than $|d|$ to $Q(q)$ and cannot lie on the Euclidean level set. *(Use source-domain rejection before fitting expensive spline spans; exact analytic line/arc profiles stay on the fast path.)*

**Theorem 2.5 (Conditional Winding Propagation):** In a complete arrangement of closed oriented cycles with integer edge multiplicities, winding number is constant per cell and changes by the signed edge multiplicity across each edge; starting from $0$ on the unbounded cell, graph traversal labels all cells in linear time in incidences.  
*Obligation:* Winding equals Euclidean offset membership only under a proved construction rule (e.g., full polygonal outward disk Minkowski convolution); do not discard portions of a convolution cycle and assume its winding theorem still holds.

---

## I.3 Track B — Guide-Rail & Centerline Lofts (L1–L6)

### L1 — Correspondence & Exact Crossing Reparameterization
1. Resolve caller-supplied explicit anchors first (validate order and orientation), then combinatorially unique matchings, then declared geometric argmin with strict separation margin (refuse `AmbiguousCorrespondence` on ties). Two arcs do **not** imply a unique correspondence.
2. **Theorem 3.1 (Exact Piecewise-Affine Reparameterization):** Given ordered source crossing parameters $a_i$ and target parameters $b_i$, the increasing piecewise-affine map $\phi(b_i) = a_i$ preserves exact curve image and degree bound on every affine interval ($C \circ \phi$ has exact degree $\le p$ and exact crossings $C(a_i)$). Split at the union of $\phi$-breaks and preimages of source knots. *(Note: derivative magnitude jumps by $\phi'$; geometric $G^1$ may survive, but parametric $C^1$ and surface $G^1$ are not automatic.)*

### L2 — Rotation-Minimizing Frames (RMF)
**Theorem 3.2 (Bishop Parallel Transport):** For a regular centerline with unit tangent $T$, the ODE $U' = -(U\cdot T')T$, $V = T \times U$ preserves $U\cdot T = 0$, $\|U\| = 1$, and zero instantaneous twist ($U'\cdot V = 0$).  
Implement discretely via Double-Reflection RMF with guards for zero steps, degenerate reflection vectors, and closed-spine holonomy (explicit closure/twist law). Record station-interpolation error separately from exact continuous sweep semantics.

### L3/L4 — Gordon Transfinite Interpolation & Rational Compatibility
Let $P_j(u)$ ($v = v_j$) and $G_i(v)$ ($u = u_i$) be profile and guide families with cardinal functions $\phi_j(v_k) = \delta_{jk}$, $\psi_i(u_\ell) = \delta_{i\ell}$, and
$$S_u = \sum_j \phi_j P_j, \quad S_v = \sum_i \psi_i G_i, \quad S_{uv} = \sum_{i,j} \psi_i \phi_j Q_{ij}, \quad S = S_u + S_v - S_{uv}.$$
- **Theorem 3.3 (Exact Compatible Network):** If $P_j(u_i) = G_i(v_j) = Q_{ij}$ at every crossing, $S$ interpolates every profile and guide identically.
- **Proposition 3.4 (No Silent Averaging):** If $P_j(u_i) \ne G_i(v_j)$, no single-valued surface interpolates both; averaging $Q_{ij} = \frac{1}{2}(P_j + G_i)$ introduces profile discrepancy $\frac{1}{2}\sum_i \psi_i(u)[G_i(v_j) - P_j(u_i)]$. **Policy:** Reconcile explicitly (preserve an authoritative family) or refuse above $\tau_{\text{net}}$ — never silently average.
- **Rational Networks:** For homogeneous curves $\widehat{P}_j = (w_j P_j, w_j)$ and $\widehat{G}_i = (z_i G_i, z_i)$, positive per-curve rescaling $a_j w_j(u_i) = b_i z_i(v_j)$ is consistent iff the signed log-weight sum vanishes around every cycle in the crossing bipartite graph. Even when consistent and all input weights are positive, **the denominator of $S_u + S_v - S_{uv}$ is NOT guaranteed positive** — verify strict denominator positivity over the domain (or use Cartesian common-denominator $(bcA + acB - abC)/(abc)$ with degree/positivity audit).
- **Proposition 3.5 (Factorized Collocation):** With nonsingular collocation matrices $B$ (circumferential) and $A$ (longitudinal), $B C A^T = Q$ is solved by successive univariate factorizations (never forming explicit inverses); check conditioning and cache factorizations across coordinates.

### L5 — Boundary Derivatives & Closure
Cubic Hermite blending $S = h_{00} C_0 + h_{10} D_0 + h_{01} C_1 + h_{11} D_1$ establishes exact position and first cross-derivatives; $G^1$ requires $D_k$ in the prescribed tangent plane, independent of boundary tangent, with compatible oriented side. Curvature ($G^2$) requires second-derivative rows. Combined guide + derivative constraints require jet compatibility at crossings. Periodic seams need matching tangent planes and compatible orientation for $G^1$ (not position alone).

---

## I.4 Track C — Contact, Tangency & Singular Intersections

### Local Contact Witnesses & Transport
A **contact witness** is a proposition on **restricted carrier revisions**: `(curve/point identity, param_restrictions_a/b, tangent_plane_relation, relative_sidedness_if_known, local_validity_domain, provenance, per-proposition grades)`.

- **Theorem 4.1 (Tangency $\not\Rightarrow$ Non-Crossing):** Tangent-plane equality along a curve does **not** determine membership parity: $z = 0$ vs. $z = x^2$ (touch), $z = x^3$ (crossing), and $z = 0$ (coincidence) all share identical first-order tangent planes along $x = 0$.
- **Restriction law:** A witness may bypass numerical rediscovery **only** for the specific proposition and restricted neighborhood it proves — never discard an entire carrier pair's SSI search because one seam witness exists.
- **Theorem 4.2 (Affine Transport):** An invertible affine map $x \mapsto Ax + b$ preserves incidence, local contact topology, tangent-plane equality, and oriented relative side relations (normals transform via normalized $A^{-T}n$; positional error scales by at most $\|A\|_2$). Splits restrict witness domains; replacements/refits invalidate witnesses unless re-derived.

### Exact Analytic Contact Catalogue & Parametric–Implicit Reduction
Implement explicit per-pair solvers (not a generic radius-only formula; torus is quartic and cone/torus require orientation-sensitive derivations; a torus Villarceau circle is a transverse bitangent section, not a tangent contact):
- Plane $n\cdot x = h$ & Cylinder $(o, a, R)$: tangent ruling iff $n\cdot a = 0$ and $|h - n\cdot o| = R$.
- Plane & Sphere: point contact iff $|h - n\cdot c| = R$.
- Parallel Cylinders: non-coincident tangent ruling at separation $R_1 + R_2$ or $|R_1 - R_2|$; zero separation + equal $R$ is coincidence.
- Spheres: external/internal point contact at $R_1 + R_2$ or $|R_1 - R_2|$; concentric equal $R$ is coincidence.
- Equal-radius intersecting cylinders ($R_1 = R_2$, distinct axes $a, b$ through common origin): subtracting $\|x\|^2 - (a\cdot x)^2 = R^2$ and $\|x\|^2 - (b\cdot x)^2 = R^2$ factors into $((a-b)\cdot x)((a+b)\cdot x) = 0$ — two exact planar ellipses in the bisector planes crossing along the common perpendicular.

**Theorem 4.3 (Parametric–Implicit Reduction):** If $S = A/W$ is rational ($W \ne 0$) and an analytic carrier lies on polynomial $F(x) = 0$ of degree $m \in \{1, 2, 2, 2, 4\}$ (plane, sphere, cylinder, cone, torus), then $G(u,v) = W^m F(A/W)$ is polynomial with identical zero set on the restriction, reducing 4-D SSI to a 2-D scalar Bernstein zero-set problem (must still exclude extraneous sheets/cone nappes, cover interior closed loops & critical zeros, and benchmark locally against direct marching).

### Relative-Height Typing, Tracing vs. Discovery & Collapsed Poles
Over a common tangent plane, write $g(x,y) = h_1(x,y) - h_2(x,y)$ ($g = 0$ intersection, $\nabla g = 0$ tangency):
- **Theorem 4.4 (Morse Critical Zero):** At a critical zero with nonsingular Hessian, a definite Hessian gives an isolated touch with constant sign off the point; an indefinite Hessian gives two locally crossing branches.
- **Theorem 4.5 (Conditional Fold along Known Curve):** Along a smooth embedded curve of critical zeros ($w = 0$, $g(s,0) = g_w(s,0) = 0$), if $g_{ww}$ is strictly positive (or strictly negative) on a neighborhood, then $g(s,w) = w^2 \int_0^1 (1-r) g_{ww}(s, rw)\,dr$ preserves that strict sign on both sides ($w \ne 0$). *(Note: rank-1 Hessian at a point alone does NOT prove a curve exists — counterexample $g = x^2 + y^4$; rank-3 derivative of an overdetermined 5×4 system at a point alone does NOT prove a 1-D branch — counterexample $(x,y,z,w^2,0)$.)*
- **Four separate obligations:** (1) discovery/box coverage, (2) graded branch continuation (rank-aware pseudo-arclength or conditioned monotone coordinate continuation $T_i = (-1)^{i+1}\det J_{\hat{\imath}}$, Theorem 4.6), (3) local sidedness/branch typing, (4) authoritative root assembly. Higher-order osculation ($A_{\ge 3}$) refuses typed.
- **Collapsed boundaries:** Exact Bernstein boundary-factor division $M = (1-v)^k M^*$ removes identically zero pole slices; still verify $M^* \ne 0$ and directional consistency across the pole.

---

## I.5 Reference Migration — Curved Rolling-Ball Fillets & Setback Corners

1. **Joint Spine & Spring Continuation:** Solve $S_1(u_1,v_1) + \sigma_1 r n_1 = S_2(u_2,v_2) + \sigma_2 r n_2$ via the shared SSI continuation engine. Following Farouki–Sverrisson, **one continuation state authors spine center, both spring points, both UV restrictions, and branch identity** — never retrace spring curves independently after canal fitting.
2. **Theorem 5.1 (Torsion-Free Canal Regularity):** For unit-speed $c(s)$, $r(s) > 0$, $p = r'$, $q = r''$, $a = \sqrt{1-p^2} > 0$, and RMF radial $e(\theta)$ ($b = c''\cdot e$), $X = c - rpT + rae$ satisfies:
   $$\|X_s \times X_\theta\| = r\,|a^2 - rq - rab|.$$
   Full-circle regularity holds iff $|a^2 - rq| > ra\|c''\|$ (for constant $r$: $r\kappa < 1$). A restricted fillet sector may remain regular even when the full circle is not.
3. **Setback Ribbons ($n \ge 4$):** Use Hermite ribbons over the corner-advance hub polygon $H_k = V_k + c_k(0)$, noting that polynomial patches cannot parameterize circular arcs exactly and corner closure alone does **not** prove internal $G^1$ seams, hub embedding, or positive Jacobians — audit those independently. Do not apply affine-support certificates from constant-normal `setback.rs` directly to curved supports without deriving curved cross-derivative conditions.
4. **Face Consumption:** On multiply-connected or periodic UV domains, use cell labels / locally propagated sector membership in the complete UV arrangement (not naive "delete one side of every curve"), and publish only when all incident stars and attachments are coherent.

---

## I.6 Track D — Spatial Offsets & Shells

### Semantics & Opening Rim Policy
For closed solid $M$: Euclidean offset $M_t = \operatorname{reg}\{x : \operatorname{sd}_M(x) \le t\}$, closed inward hollowing $\operatorname{reg}(M \setminus M_t)$ ($t < 0$), closed outward wall $\operatorname{reg}(M_t \setminus M)$ ($t > 0$).
- **Openings (v1 contract):** Declared local face-offset operation with selected **planar** opening faces left at zero offset and rims reconstructed by intersection. Curved openings and multiple adjacent openings require explicit surviving-rim semantics (never silently substitute ruled walls). Sharp intersection joins and rounded Euclidean offsets require separate region selectors.

### Focal Homotopy, Exact Offsets & Stratified Candidates
**Theorem 6.1 (Signed Focal Homotopy Regularity):** For $S_t = S + tn$ with shape operator $W$ ($Dn = -DS\,W$), $J_t = \det(I - tW) = (1 - t\kappa_1)(1 - t\kappa_2) = 1 - 2Ht + Kt^2$.
- $S_t$ is focal-free along the **entire homotopy** from $0$ to $t$ iff **both** principal factors $(1 - t\kappa_1) > 0$ and $(1 - t\kappa_2) > 0$ (checking $J_t > 0$ only at final $t$ misses double-inverted post-focal regions where both factors are negative!).
- Over interval bounds $[H], [K]$, the conservative lower bound is:
  $$J_t \ge 1 + K_{\text{lo}} t^2 - 2 t H_*, \qquad H_* = \begin{cases} H_{\text{hi}} & t \ge 0 \\ H_{\text{lo}} & t < 0 \end{cases}$$
  which must remain strictly positive across the entire interval between $0$ and $t$.

**Exact analytic carrier offsets** (outward radial sign $s = \pm 1$): Plane shifts by $tn$; Cylinder/Sphere radii become $R + st$; Ring Torus minor radius becomes $r + st$; Cone (axis $a$, semi-angle $\alpha$) shifts apex by $-st\,a/\sin\alpha$ on the regular nappe. Radius collapse is a focal/topology event, not automatic permission to bridge neighbors.

**Theorem 6.2 (Necessary Rounded-Offset Candidates):** Every point on a nonzero Euclidean level set has a nearest point on a face interior (normal displacement), edge interior (orthogonal canal/tube), or vertex (radius-$|t|$ sphere). All three produce 2-D candidate surface strata.

**Theorem 6.3 (Sufficient Separation — Not Adjacent-Exclusion):** If candidate restrictions $B_i$ satisfy $\sup_{b\in B_i}\operatorname{dist}(b, A_i) \le r_i$, then $\operatorname{dist}(A_i, A_j) > r_i + r_j \implies B_i \cap B_j = \emptyset$.  
*Critical correction:* Excluding all same-face or adjacent-face pairs is **unsound** (a single folded face or distant parts of adjacent faces can self-collide). Use hierarchical parameter restrictions excluding only neighborhoods with established local embedding.

### Threshold-First 1-Lipschitz Distance Oracle & Source-Domain Trimming
**Theorem 6.4 (1-Lipschitz Cell Exclusion):** Because $x \mapsto d(x, A)$ is 1-Lipschitz, for any ball $B(x_0, \rho)$ where $L \le d(x_0, A) \le U$:
$$L - \rho \le d(x, A) \le U + \rho.$$
- $U + \rho < r$ **rejects an entire candidate cell** of a radius-$r$ level set immediately.
- $L - \rho > r$ **excludes an entire competing source BVH node** immediately.
- Solve only the threshold decision, never unnecessary exact nearest-point precision. Combine with source-domain trimming $\|S + tn - Q\|^2 - t^2 = \|S - Q\|^2 + 2tn\cdot(S - Q)$ before fitting expensive spline offsets; focal regions are only discarded when justified by region selection (never by arbitrary clamping).

### Theorem 6.5 (Conditional 3-D Candidate Boundary Extraction)
Let a finite stratified arrangement of candidate sheets contain $\partial M_{\text{target}}$ with all intersections, overlaps, singular restrictions, and incident sectors represented, partitioning the complement into connected open 3-D cells. Then membership is constant per cell, and $\partial M_{\text{target}}$ is the closure of 2-D interface strata separating selected and unselected cells.  
- **Architecture:** Factor the reusable core of the 3-D Boolean engine into an internal **candidate-boundary arrangement + pluggable region selector** (`BoolFn` for Booleans, signed-distance threshold for Euclidean offsets, declared semantics for joined offsets). **Never** feed raw self-intersecting or open sheets as `LeafSolid`s; never assume a union of offset halfspaces erodes a non-convex solid. At exact critical thickness where $\partial M_t$ becomes non-manifold, refuse typed (or apply an explicit declared resolution policy).

## I.7 Open Non-Claims (Honest Boundaries)
This contract deliberately does **not** claim: (1) universal topology-preserving approximation of arbitrary non-rational offsets/canals near singularities; (2) complete blind singular SSI discovery on arbitrary trimmed splines; (3) automatic global embedding of arbitrary Gordon/RMF/setback surfaces; (4) finite-degree exact rational representation of arbitrary normal offsets or canals; (5) safe thickness from adjacent-face-excluding BVH heuristics; (6) manifoldness at exact critical distances; or (7) blanket runtime superiority of lazy/scalar/procedural schedules without benchmarking.

---

# PART II — Codebase Implementation Blueprint & Milestone LOC Plan

## II.1 Shared Parsimonious Architecture (5 Responsibilities, Zero Crate Bloat)

Do **not** create five new crates or a parallel topology authority. Extend the narrowest live modules in `vendor/truck/truck-shapeops/src/boolean/` and `truck123d/src/realize/`:

| Shared Responsibility | Live Anchor(s) | Quarantined Reuse Candidates | What Features Do **Not** Re-Implement |
|---|---|---|---|
| **1. Lazy Evaluation & Jets** | `boolean/nary.rs` (`RationalNet::eval_uv`, `eval_jet_uv`), `realize/leaf/*.rs` | `construct/canal.rs` (608), `kernel/canal.rs` (1,683), `fillet/experiment.rs` (1,600) | Borrowed evaluator enum (source/offset/canal/transported section) with fused 0/1/2-jet evaluation; analytic fast paths bypass fitting |
| **2. Spatial & Differential Bounds** | Live BVH / Bernstein hulls (`boolean/carrier_spline.rs`, `nary.rs`) | `construct/thickness.rs` (743), `normal_cone.rs` (859), `offset_strata.rs` (656) | One shared BVH + lazy separable Bézier extraction ($B = E_u P E_v^T$) + Theorem 6.4 threshold-first distance oracle |
| **3. Root & Continuation** | `boolean/float_trace.rs`, `float_march.rs`, `ruled_tangency.rs` | `construct/deflate.rs` (768), `contact3.rs` (836) | Analytic carrier-pair contact solvers, Theorem 4.3 parametric–implicit scalar SSI (benchmarked locally), joint spine+spring continuation |
| **4. Arrangement & Selection** | `boolean/face_arrangement.rs`, `incidence.rs`, `nsplit.rs`, `membership.rs` | `truck-geometry/src/arrange.rs` (3,116 — cycle/wiring pattern only, NOT dyadic-only restriction), `construct/face_consumption.rs` (567) | Shared candidate-boundary arrangement with pluggable region selector (`BoolFn`, Euclidean distance threshold, joined winding) |
| **5. Realization & Assembly** | `boolean/result_table.rs` (3,096), `blend_rewrite.rs` (2,135), `nassemble.rs`, `realize/leaf/loft.rs` (4,636) | `construct/correspondence.rs` (230), `gordon.rs` (280), `banded.rs` (275), `setback.rs` (1,666), `shell.rs` (620), `stars.rs` (783), `graphdisk.rs` (483) | Shared adaptive curve/surface fitter (`Line`/`Arc` exact, $G^1$ biarcs, constrained `RationalNet`), Gordon collocation, atomic `ResultTable` publication |

**Hard codebase invariants:**
- Keep `truck_base::evidence` frozen; store product evidence/contact witnesses in `truck-shapeops/src/boolean/` or `truck-epistemics`.
- Never import `truck-topology` or `TensorBernsteinPatch` into the live `boolean/` or `realize/` hot path.
- Introduce an abstraction only when it has a concrete current consumer; demonstrate reuse by a second consumer before generalizing further.
- **Normative now vs. research options:** Adopt common identity/evidence, analytic fast paths, intended/realized split, joint center/spring trace, threshold-first distance, exact affine Gordon reparameterization, and shared candidate arrangement **now**. Prototype quadratic $D^3 g$ relative-height filters, circular-arc/toroidal BVHs, approximate implicitization, PH conversion, and monotone coordinate switches **only after profiling measured hotspots**.

---

## II.2 Milestones M0–M8: Scope, Reuse, Exit Gates & Estimated LOC

Every estimate below counts **new/adapted live production Rust + Python bridge LOC** (excluding unit/acceptance tests, which add ~35–45% on top).

| Gate | Deliverable | Key Files (New / Edited) | Reuse Ported | Est. Production LOC | Complexity | Exit Evidence |
|---|---|---|---|---:|---|---|
| **M0** | **Reuse Audit & Baseline Instrumentation** | `boolean/witness.rs`, audit notes in `STATE.md` | Inventory live `float_trace`, `SquareSystem3`, `carrier_spline`, `face_arrangement`, `ResultTable`, `loft.rs` | **~200–400** | Low | Exact signature/reuse table + baseline counters (`spans_visited`, `patches_materialized`, `scalar_ssi_calls`, `distance_nodes_visited`) with zero behavioral drift |
| **M1** | **Track A (Phase 1): Analytic Curved 2-D Offsets (`Line` + `Arc`)** | `truck123d/src/realize/leaf/offset2d.rs`, `python.rs`, `door.py` | Cycle/half-edge topology from `arrange.rs` + `VertexGrid2D` from `face_arrangement.rs` + filtered indirect predicates | **~1,100–1,600** | Low–Medium | Exact `Line`/`Arc` offsets, graded quadratic irrational roots, overlap/tangency, round vs. miter/bevel separate selectors, neck split, hole disappearance, empty output |
| **M2** | **Track C (Tier 1–2) + Curved Fillet Migration (Joint Spine/Spring + Setback)** | `boolean/result_table.rs` (`ContactWitness`), `ruled_tangency.rs`, `boolean/blend_curved.rs`, `blend_rewrite.rs` | `experiment.rs`, `construct/canal.rs`, `setback.rs`, `face_consumption.rs`, `deflate.rs` | **~2,800–4,200** | High | Restricted `ContactWitness` with sidedness & affine/split lifecycle; exact analytic quadric contacts (incl. equal-$R$ crossing cylinders); joint center+spring rolling-ball fillet + $n \ge 4$ setback; downstream Boolean re-entry |
| **M3** | **Shared Lazy Extraction + Analytic Parametric–Implicit Scalar SSI** | `boolean/nary.rs` (2nd-jet + separable $E_u P E_v^T$ cache), `boolean/scalar_ssi.rs`, `float_trace.rs` | Live `carrier_spline.rs` Bernstein roots + `nary.rs` `RationalNet` | **~1,200–1,800** | Medium | Equivalent geometry/grades vs. baseline on `sweep_row` + monocoque fixtures; measured reduction in materialized patches / solver work; fallback preserved |
| **M4** | **Track B: Guide-Rail & Centerline Lofts (L1–L4)** | `realize/leaf/reconcile.rs`, `loft.rs`, `loft_nets.rs`, `bd_bridge.rs`, `door.py` | `correspondence.rs` (230), `gordon.rs` (280), `banded.rs` (275) | **~1,600–2,300** | Medium | L1 explicit/margin correspondence, L2 Double-Reflection RMF + holonomy policy, exact piecewise-affine crossing sync (Theorem 3.1), factorized Gordon solve, rational log-cycle & denominator positivity checks, downstream Boolean cuts *(+~900–1,300 LOC for optional L5 boundary $G^1$/Hermite)* |
| **M5** | **Shared Threshold Distance Oracle + Track D-A (Local Analytic Shelling)** | `boolean/distance_oracle.rs`, `boolean/shell_rewrite.rs`, `bd_bridge.rs`, `csg/*`, `realize/mod.rs`, `door.py` | `thickness.rs` (743 — signed focal homotopy), `offset_strata.rs` (656), `shell.rs` (620), `stars.rs` (783), `graphdisk.rs` (483) | **~2,400–3,400** | Medium–High | Theorem 6.4 threshold-first early exits; signed focal-homotopy check (both $t>0$ and $t<0$); exact analytic offsets (`Plane`/`Cyl`/`Sphere`/`Cone`/`Torus`); planar zero-offset openings; hierarchical nonlocal collision screening; typed refusal on topology change |
| **M6** | **Source-Domain Trimming for Curved 2-D Spline Offsets & 3-D Spline Offsets (Track A Phase 2 + Track D-C)** | `offset2d.rs` (curvature roots + $G^1$ biarcs + Prop 2.4 trimming), `shell_rewrite.rs` (spline offset evaluator + deferred constrained fitting) | Live Bernstein root isolation + `distance_oracle.rs` + `thickness.rs` | **~2,200–3,200** | High | Even-multiplicity curvature roots; source-domain rejection before fitting; bounded-error biarc / `RationalNet` realization with recorded $(e_0, e_1)$ and realized-attachment re-verification; lazy vs. eager benchmarked |
| **M7** | **General Candidate-Boundary Arrangement + Global Shelling (Track D-B)** | `boolean/candidate_arrange.rs` (factored from `nsplit.rs`/`nclassify.rs`), `shell_rewrite.rs` | Live R2–R6 `float_trace` + `face_arrangement.rs` + `incidence.rs` + `distance_oracle.rs` | **~1,800–2,800** | High | Internal open/self-intersecting candidate arrangement (no invalid `LeafSolid`s!); pluggable region selector (`BoolFn` / signed-distance threshold); handles narrow gaps $2|t|\pm\epsilon$, exact critical $2|t|$ refusal, disappearing ribs, split cavities |
| **M8** | **Targeted Difficult-SSI Optimization (Hotspot-Driven)** | `float_march.rs`, `float_trace.rs` | Conditioned monotone coordinate continuation (Theorem 4.6), optional relative-height filter only if profiled | **~800–1,400** | Medium–High | Measured end-to-end speedup on near-tangent loft pairs (monocoque-class) with zero regression in coverage or accuracy |

### Total Estimated New Production LOC Across the Full Roadmap

| Scope | Production LOC | + Acceptance/Metamorphic Tests (~40%) |
|---|---:|---:|
| **Core near-term unlock (M0 + M1 + M2 + M4):** Analytic 2-D offsets, provenance tangencies + curved fillets, guided lofts L1–L4 | **~5,700–8,500** | +~2,300–3,400 |
| **Add local analytic shelling & lazy scalar SSI (M3 + M5):** | **+~3,600–5,200** | +~1,400–2,100 |
| **Add spline offsets & global self-intersecting shelling (M6 + M7):** | **+~4,000–6,000** | +~1,600–2,400 |
| **Optional L5 boundary derivatives + M8 SSI optimization:** | **+~1,700–2,700** | +~700–1,100 |
| **Grand Total (Full M0–M8):** | **~15,000–22,400** | **+~6,000–9,000** |

*(For perspective: landing all four major capabilities plus curved fillets brings the entire live constructive kernel from ~105k LOC to ~120–127k LOC while letting ~250–350k LOC of quarantined/legacy crates be retired cleanly once migration is verified.)*

---

## II.3 Verification, Metamorphic & Runtime Bar

Every milestone must ship with:
1. **Six independent acceptance dimensions** (§10.1): construction fidelity, realization error bounds, identity/topology (named roots, incidence, orientation, manifold stars), geometric validity (local regularity, nonlocal embedding, coverage ledger), Boolean/feature re-entry, and atomic refusal. *(Closed-form volume at $10^{-4}$ is a regression oracle, never a modeling tolerance.)*
2. **Metamorphic tests:** rigid transforms, dimensional scaling (with tolerances scaled properly), orientation-preserving/reversing reparameterizations, redundant knot insertion, cyclic station shifts with transported anchors, contact split/merge propagation, and critical-thickness approach $2|t|\pm\epsilon$ & exact $2|t|$.
3. **Runtime counters (via existing `boolean/witness.rs`):** `patches_materialized`, `extraction_cache_hits`, `spans_visited`, `scalar_ssi_calls`, `general_ssi_calls`, `distance_nodes_visited`, `distance_threshold_early_exits`, `fit_spans_attempted/discarded/surviving`, `contact_witness_reused`, `unresolved_cover_cells`.
4. **Build & regression bar:**
```powershell
$env:CARGO_TARGET_DIR = 'C:/Users/stefa/look/target/session_fast'
cargo fmt --all -- --check
cargo check --profile quick --locked -j 1 -p truck-shapeops -p truck123d
cargo test  --profile quick --locked -j 1 -p truck123d --test step3_selection_and_rewrite
cargo test  --profile quick --locked -j 1 -p truck123d --test sweep_row -- `
  ruled_tangency_survives_a_second_boolean `
  grazing_cuts_trace_to_the_closed_form `
  loft_apex_cuts_match_the_closed_form `
  airbox_m000_surface_volume_matches_the_ruled_reference
```
