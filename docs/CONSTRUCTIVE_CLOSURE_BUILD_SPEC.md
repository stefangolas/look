# Constructive Geometric Closure Specification (Revision 1 — Audit Draft)

**Date:** 2026-12-01  
**Status:** Audit-ready specification for the post-M8 constructive closure program (**C0–C5**), consolidating the remaining constructive-geometry gaps into **four reusable mathematical primitives** instead of feature-specific subsystems.

- **Part I (Generic Computational-Geometry Theory & Contracts)** contains **zero repository jargon** and states every closure qualification, theorem, primitive contract, runtime invariant, and non-claim cleanly for external mathematical audit.
- **Part II (Codebase Implementation Blueprint & Milestone Plan)** maps Part I onto `loop/slots/10/wt` (`session/cover-domain`) with exact live anchors, module ownership, dependency-ordered milestones **C0–C5**, LOC budgets (~7,000–11,200 production LOC), and verification/metamorphic bars.

---

# PART I — Generic Computational-Geometry Theory & Contracts

## I.1 Qualified Closure Statement & Admissible Geometry Contract

Let $\mathcal{R}$ denote finite-degree piecewise-rational parametric curves and surfaces. Standard solid-modeling operators are **not** closed in $\mathcal{R}$, and precise qualifications are required before designing any kernel representation:

| Informal Claim | Rigorous Mathematical Qualification |
|---|---|
| *SSI produces nonrational curves* | Generically true; two general quadrics already intersect in a genus-1 elliptic quartic that admits no finite-degree rational parameterization. |
| *Offsets leave rational form except for PN surfaces* | True for the **inherited** parameterization in general; alternative rational parameterizations can exist in special cases, and even quadrics require care in distinguishing inherited vs. reparameterized rationality. |
| *Algebraic degree compounds multiplicatively* | Worst-case implicit/parametric degree growth is multiplicative; keeping an authoritative **procedural** representation avoids expanding algebraic degree explicitly. |
| *Tarski–Seidenberg makes compact regular semialgebraic sets the exact closure* | Tarski–Seidenberg establishes **preservation** of semialgebraicity under suitably defined semialgebraic operations — **not** that every compact regular semialgebraic set is constructible by a fixed list of CAD features. |
| *Sweeps and lofts preserve semialgebraicity* | Conditional on motion, interpolation, and frame laws being semialgebraic; arc-length parameterization, ODE-integrated rotation-minimizing frames (RMF), and transcendental twist laws are generally **not** semialgebraic. |
| *Remaining singularities form a finite classification* | Only the **supported constructive** singularity classes form a finite classification; general real-algebraic/analytic singularities do not. |

### Definition 1.1 (Certifiably Evaluable Procedural Geometry)
Rather than requiring universal semialgebraicity (or polynomial implicitization, cylindrical algebraic decomposition, or general quantifier elimination), the kernel adopts **certifiably evaluable procedural geometry** (with exact analytic and semialgebraic geometry as fast-path subclasses). Every admissible geometric construction must supply:
1. A **finite procedural description** stored in an interned dependency DAG (no recursive deep copying).
2. **Certified value and demand-driven derivative enclosures** on bounded parameter domains (retaining fast 0/1/2-jet paths without making order 2 a structural ceiling).
3. **Explicit chart regularity conditions** (`Regular`, `CollapsedBoundary`, `Singular`, `Unresolved`).
4. A **finite constructive certificate** (or graded product evidence with explicit `Certified` / `Snapped` / `FloatDecided` / `Unresolved` tags) for the resulting boundary topology.
5. A **typed atomic refusal** whenever a necessary certificate or topological invariant cannot be established.

### Architectural Singularity Law
There shall be **exactly one** authority for each of:
1. Intersection & root identity,
2. Topological incidence,
3. Domain subdivision & chart caching,
4. Material-boundary selection.

Feature operations (Booleans, fillets, variable-radius blends, shells, offsets, drafts, lofts) must be **thin declarations** of procedural geometry, constraint systems, and membership semantics consuming those four authorities.

---

## I.2 Primitive 1 — Interned Procedural Geometry DAG, `ImplicitArc`, & Chart Regularization

### 1.2.1 Interned Surface DAG & Local Exact Simplifications
Procedural surfaces are represented as immutable DAG nodes referencing dependencies by handle (`Analytic`, `Rational`, `Offset { base, distance }`, `Canal { spine, radius, sector }`, `Draft { base, law }`).

**Exact local DAG rewrites** (applied only where chart regularity and orientation hypotheses hold — never unconditionally for regularized solid offsets):
- Regular parallel-chart composition: $O_b(O_a(S)) = O_{a+b}(S)$ on regular focal-free sub-charts.
- Zero-distance collapse: $O_0(S) = S$.
- Analytic specialization: exact closed-form offsets of planes, spheres, cylinders, cones, and ring tori replace procedural `Offset` nodes immediately.
- Rigid-transform folding and equivalent parameter-domain restriction collapse.

### 1.2.2 Higher-Order Derivative Management
Because $O = S + t n$ depends on first derivatives of $S$ through $n = (S_u \times S_v)/\|S_u \times S_v\|$, computing $D^2 O$ requires $D^3 S$, and nested offsets/canals require progressively higher source derivatives. Therefore:
- Order 2 must **not** be a hard ceiling of the procedural evaluator: expose demand-driven derivative evaluation internally while keeping fast 0/1/2-jet entry points.
- Where nested constraints would cascade derivatives, introduce **auxiliary unit-normal variables** $(u, v, n)$ satisfying $n \cdot S_u = 0, n \cdot S_v = 0, \|n\|^2 = 1$ (converting $D^k$ cascades into low-order algebraic constraints).

### 1.2.3 First-Class Procedural Intersection Curves (`ImplicitArc` / `ArcChart`)
For two surfaces $S_1(u, v), S_2(p, q)$, define $F(x) = S_1(u, v) - S_2(p, q) = 0$ on $x = (u, v, p, q) \in \mathbb{R}^4$. At a regular point ($\operatorname{rank} DF = 3$), choose a monotone free axis $x_k$ whose complementary $3 \times 3$ Jacobian minor $F_y$ ($y = x_{\hat{k}}$) is maximally well-conditioned:
$$T_i = (-1)^{i+1} \det(DF_{\hat{\imath}}), \qquad k = \arg\max_i |T_i|.$$
Represent the intersection branch as a finite chain of implicit-function charts $x_k = t$, $F(t, y(t)) = 0$, each storing `(free_axis, domain_interval, root_box, certificate)`.

- **Structural pcurve/3-D agreement:** Both face pcurves $\gamma_1(t) = (u(t), v(t))$, $\gamma_2(t) = (p(t), q(t))$ and the spatial edge $C(t) = S_1(\gamma_1(t))$ are **projections of the same root** $x(t)$. Agreement between left pcurve, right pcurve, and 3-D edge is structural by construction rather than reconciled post-hoc.
- **Free implicit derivatives:** From $F(t, y(t)) = 0$, the **same** $3 \times 3$ factorization of $F_y$ yields:
  $$y' = -F_y^{-1} F_t, \qquad y'' = -F_y^{-1}\!\left(F_{tt} + 2 F_{ty} y' + F_{yy}[y', y']\right).$$
- **Three-tier edge representation:**
  1. *Procedural chart chain* — **authoritative** for topology, incidence, and geometric predicates.
  2. *Cached numerical samples / predictors* — **derived** accelerator for fast evaluation and continuation.
  3. *Polyline or fitted spline* — **derived** for display, tessellation, and export (display density never governs topological resolution).

### 1.2.4 Chart-Level Caching & Approximation as Accelerator
Cache key: `(geometry_id, parameter_domain, jet_order, evidence_requirement)` storing enclosures, local Taylor/polynomial approximants, implicit-root predictors, matrix factorizations, regularity certificates, and exclusion evidence.

A local polynomial approximant $\widetilde{S}$ with certified remainder $\|S - \widetilde{S}\| \le e_0$, $\|DS - D\widetilde{S}\| \le e_1$ accelerates broad-phase pruning, bounding boxes, Newton predictors, and step estimation, while final geometric predicates account for $(e_0, e_1)$ and the procedural node remains authoritative.

### 1.2.5 Chart Regularization for Collapsed Parameter Boundaries (Pole Deflation)
For $S(u, v) = P(u, v) / W(u, v)$, the unnormalized normal numerator is $N = A \times B$ with $A = P_u W - P W_u$, $B = P_v W - P W_v$. If boundary $v = 1$ collapses, write each univariate Bernstein slice $p(v) = \sum_{i=0}^n b_i B_i^n(v)$; whenever $b_n = 0$, exact boundary-factor division gives $p(v) = (1 - v) q(v)$ with:
$$q_i = \frac{n}{n - i} b_i, \qquad i = 0, \ldots, n - 1,$$
iterated to maximal certified multiplicity $k$ ($N = (1 - v)^k N^*$) directly on Bernstein coefficients without symbolic polynomial factorization (symmetric formula $q_{i-1} = \frac{n}{i} b_i$ for $v = 0$, and independently along $u$).

**Crucial distinction:** A nonvanishing deflated limit normal $N^* \ne 0$ does **not** by itself prove the surface is an embedded disk at the pole (a collapsed boundary may still form a cusp or self-overlap). Local image topology, non-overlap, incidence, and orientation must be audited independently. Expose one uniform classification:
`ChartRegularity ∈ { Regular, CollapsedBoundary { factor_order, certificate }, Singular, Unresolved }`
consumed uniformly by normal, offset, and SSI evaluators — eliminating feature-specific apex code.

---

## I.3 Primitive 2 — Unified Constrained-System Solver & Relative-Contact Subsystem

Nearly all geometric intersection, tangency, and blend-spine constructions reduce to small statically specialized systems $F: \mathbb{R}^n \to \mathbb{R}^m$ on a bounded domain with expected solution dimension $0$ or $1$:

| Operation | System $F(x) = 0$ | Unknowns $n$ | Equations $m$ | Expected Dim |
|---|---|---:|---:|---:|
| Curve–surface intersection (CSI) | $C(t) - S(u, v) = 0$ | 3 | 3 | 0 |
| Regular surface–surface intersection (SSI) | $S_1(u, v) - S_2(p, q) = 0$ | 4 | 3 | 1 |
| SSI characteristic / boundary-critical point | $S_1 - S_2 = 0,\; \phi(x) = 0$ | 4 | 4 | 0 |
| Isolated two-surface Morse tangency ($A_1$) | $\nabla g(x, y) = 0$ (common graph chart) | 2 | 2 | 0 |
| Freeform rolling-tangency ridge | $g_w(s, w) = 0$ (common graph chart) | 2 | 1 | 1 |
| Constant-radius two-support blend spine | $O_1(u,v;r) - O_2(p,q;r) = 0$ | 4 | 3 | 1 |
| Three-support constant-radius corner | $O_1 - O_2 = 0,\; O_1 - O_3 = 0$ | 6 | 6 | 0 |
| Variable-radius blend with station constraint | $O_1(u,v;r) - O_2(p,q;r) = 0,\; L(x) = 0$ | 5 | 4 | 1 |

The shared numerical backend provides five reusable operations (with statically specialized Rust evaluators — no dynamic dispatch or AD heap overhead in hot loops):
1. **Certified box exclusion** (interval / Bernstein hull).
2. **Isolated root certification** (interval Newton / Krawczyk).
3. **Regular 1-D continuation** (conditioned monotone coordinate continuation + parametric Krawczyk tube certification where evidence is requested, per Duff–Lee 2024).
4. **Local rank and singularity certification** (Hessian signature / $g_{ww}$ sign).
5. **Residual-domain coverage accounting**.

### 1.3.1 Unified `relative_contact` (Morse $A_1$ & Rolling Tangency — No Dedicated 5×4 Tracer)
Near a common tangent plane, certify a shared graph chart $S_1: z = h_1(x, y)$, $S_2: z = h_2(x, y)$ and set $g = h_1 - h_2$:
- **Isolated Morse contact ($A_1$):** Isolate $\nabla g = 0$ with $\det H_g \ne 0$.
  - **Essential Step (Exact Zero Relation):** Small $|g(x^*, y^*)|$ never proves exact contact (generic tangency of independent surfaces is structurally unstable). Unless exact zero contact is established by provenance, algebraic evidence, or certified equality, return `UnresolvedContact` rather than silently promoting proximity to incidence.
  - Definite $H_g \implies$ isolated touch (0 outgoing branches); indefinite $H_g \implies$ 4 outgoing half-branches handed off to regular 1-D continuation after certified local exit construction.
- **Rolling tangency (positive-dimensional fold):** Local normal form $g(s, w) = a(s, w)(w - \phi(s))^2$ ($a \ne 0$). Instead of building an overdetermined 5×4 tangency tracer:
  1. Localize suspect region via existing SSI / contact broadphase and certify a common graph chart.
  2. Trace the **regular** 1-D stationary ridge $g_w(s, w) = 0$ (guaranteed smooth by IFT whenever $g_{ww} \ne 0$).
  3. Independently verify whether $g(s, \phi(s)) \equiv 0$ along the interval using structural or exact evidence (refuse `UnresolvedContact` when unprovable — honest limitation for blind NURBS-on-NURBS rolling tangency).
  4. Read sidedness directly from $\operatorname{sgn}(g_{ww})$.

### 1.3.2 Fillets & Variable-Radius Canals as Offset-Carrier Intersections
Define the signed offset carrier $O_i(u_i, v_i; r) = S_i(u_i, v_i) + \sigma_i r\,n_i(u_i, v_i)$.
- **Constant-radius blend:** $O_1(u_1,v_1;r) - O_2(u_2,v_2;r) = 0$ is **ordinary SSI** between two procedural `Offset` nodes. Spine = procedural `ImplicitArc`; both spring rails = its coordinate projections onto $S_1, S_2$; canal = procedural `Canal` node; trimming = Primitive 3 arrangement.
- **Three-support curved corner (`contact3`):** Solve the 6×6 isolated system $O_1 - O_2 = 0$, $O_1 - O_3 = 0$ to certify corner center $c$ and all three contact parameter pairs. Introduce the corner as a **shared three-support event** whose incidence is inherited by the three pairwise spines (never independently intersect three canals against a sphere and attempt post-hoc vertex reconciliation); construct each canal's exact characteristic circle at $c$.
- **Variable-radius blend (no arc-length or RMF required):** For any regular spine parameterization $c(t)$ with $v = c'(t)$, $T = v / \|v\|$, and $\lambda = r'(t) / \|v\|$ ($|\lambda| < 1$):
  $$X(t, \theta) = c(t) - r(t)\lambda T + r(t)\sqrt{1 - \lambda^2}\,e(t, \theta).$$
  Use a station/parameter radius law $L(u,v,p,q,r) = 0$ (avoiding arc-length quadrature unless explicitly requested) and build the characteristic circle directly from the two support contact vectors (no globally transported RMF needed for a two-support canal).

---

## I.4 Primitive 3 — Boundary-First Stratified Arrangement & Locality Frontier

### Theorem 1.2 (Boundary-First Extraction Without Explicit 3-D Cells)
Let $M$ be a compact regular closed solid and $\Gamma$ a finite union of candidate surface strata with $\partial M \subseteq \Gamma$. Suppose $\Gamma$ is subdivided into connected regular 2-D open cells with all relevant intersections, singularities, and coincidence boundaries represented in its lower-dimensional strata. Let $b^+(f), b^-(f) \in \{0, 1\}$ be the two local material-side labels of open 2-D cell $f$. Then:
$$\partial M = \overline{\bigcup_{f:\, b^+(f) \ne b^-(f)} f}.$$
*Consequence:* Explicit volumetric 3-D cell enumeration is **unnecessary** for boundary extraction. Only (1) candidate completeness, (2) relevant UV intersection subdivision, (3) two-sided cell classification, and (4) authoritative incidence assembly & manifoldness audit are required.

### Theorem 1.3 (Locality Frontier Invariance)
Let $A \subset \mathbb{R}^3$ be a conservative affected region satisfying $M_{\text{new}} \triangle M_{\text{old}} \subseteq A$. Every original face whose certified enclosure is disjoint from $A$ retains unchanged material membership and boundary geometry and never enters the arrangement. When a feature overflows an adjacent face, expand $A$ adaptively through the incidence graph and spatial index until a certified unaffected frontier is reached.

### Eliminated Special-Case Subsystems
Under Primitive 3 + Primitive 1 (`ImplicitArc`), the following cease to be separate geometric algorithms:
- **Partial / mid-edge seam consumption:** UV arrangement on the support face contains original trim boundaries, contact rails, canal–support intersections, and seam identifications; a partially consumed seam is simply a seam with subintervals of differing adjacent cell labels. Whole-strip consumption remains a fast path.
- **Oblique and curved end-trims:** Simply $\operatorname{SSI}(\text{canal}, \text{end support})$ inserted as a procedural `ImplicitArc` into the UV arrangement.
- **Disappearing / overflowed faces, vanished edges, colliding shells/blends:** A face disappears when none of its open 2-D cells satisfy $b^+ \ne b^-$; an edge disappears when it bounds no surviving cell; overflow is adaptive expansion of locality frontier $A$.
- **Draft faces:** Ruled `Draft` procedural carrier fed into the exact same boundary-first arrangement.

---

## I.5 Primitive 4 — Witness-First & Normal-Cone Distance Classification

For Euclidean dilation $M_t = \{x : d(x, M) \le t\}$ and erosion $M_{-t} = \operatorname{reg}\{x \in M : d(x, \partial M) \ge t\}$:
1. **Generating-support witness:** A candidate point $x = S(u, v) + t n(u, v)$ already carries a source witness $y = S(u, v)$ with $\|x - y\| = |t|$. Classification reduces to the **bounded existence/exclusion query** $\exists z \in M : \|x - z\| < |t|$ rather than full closest-point minimization.
2. **Normal-cone candidate pruning:** Smooth faces generate one normal-direction offset; sharp edges generate only the compatible normal-cone sector; vertices generate only the compatible spherical normal-cone patch; **smooth internal seams and artificial Bézier/loft patch boundaries generate zero independent edge canals**.
3. **Six-stage threshold escalation (terminate on first proof):**
   1. AABB distance lower bound,
   2. Existing sampled witness point,
   3. Oriented enclosure / normal-cone exclusion,
   4. Bernstein distance bounds,
   5. Certified local stationary-point solve,
   6. Residual global subdivision.
   Cache competing-support lists and exclusion certificates across adjacent face cells.
4. **Morphological global rounding:** $\operatorname{Open}_r(M) = (M \ominus B_r) \oplus B_r$ and $\operatorname{Close}_r(M) = (M \oplus B_r) \ominus B_r$ are supported declaratively over Primitive 3 + 4 without forcing selected-edge fillets into unrestricted global morphology.

---

## I.6 Scope Boundaries & Honest Non-Claims

This specification deliberately does **not** claim:
1. Simultaneous order-independent mixed convex/concave blend junctions before transition semantics are specified (v1 supports mixed junctions via **explicitly ordered procedural-canal composition**).
2. Curved $n \ge 4$ setback corner patches in this program (requires a distinct multisided $G^1$ transfinite/Gregory patch-construction law; explicitly deferred as lowest ROI).
3. Automatic invention of curved opening rims without a caller-declared rim-surface law.
4. Universal blind certification of $g(s, \phi(s)) \equiv 0$ on independent freeform NURBS-on-NURBS rolling tangencies (honest `UnresolvedContact` when exact equality lacks structural/algebraic evidence).
5. Higher-order osculations ($A_{\ge 2}$ cusps / $A_{\ge 3}$ swallowtails) or manifoldness at exact critical offset thicknesses $2|t| = g$ (refuse typed `CriticalNonManifold`).

---

# PART II — Codebase Implementation Blueprint & Milestone Plan (C0–C5)

## II.1 Mapping the Four Primitives onto Live `loop/slots/10/wt` Anchors

Do **not** create new crates or parallel topology authorities. Every primitive extends the narrowest live anchor in `vendor/truck/truck-shapeops/src/boolean/` while retiring the remaining quarantined `truck-certified` code as each gate lands:

| Primitive | Live Anchor(s) | New / Extended Module(s) | Quarantined Code Consumed / Retired |
|---|---|---|---|
| **1. Procedural DAG + `ImplicitArc` + `ChartRegularity`** | `nary.rs` (`RationalNet::eval_jet2_uv`), `carrier_spline.rs` (`SeparableExtractor`, `SpanIndex`), `float_march.rs` (M8 `MonotoneAxis` + 3×3 $F_y$) | `boolean/proc_geom.rs` (`SurfaceDef` DAG, local exact rewrites, chart cache, `ChartRegularity` Bernstein deflation), `boolean/implicit_arc.rs` (`ImplicitArc`, `ArcChart`, 3-tier edge repr) | `construct/deflate.rs` (768 LOC) → retired after C1 |
| **2. Unified Constrained Solver + `relative_contact`** | `float_march.rs` (M8 monotone continuation), `scalar_ssi.rs`, `contact_witness.rs`, `blend_curved.rs` (Krawczyk interval helper) | `boolean/constrained_solve.rs` (specialized 3×3, 4×3, 4×4, 5×4, 6×6 systems + Krawczyk), `boolean/relative_contact.rs` (Morse $A_1$ + stationary ridge $g_w = 0$) | `construct/contact3.rs` (836 LOC), `construct/normal_cone.rs` (859 LOC) → retired after C2–C3 |
| **3. Boundary-First Stratified Arrangement + Locality Frontier** | `candidate_arrange.rs` (M7 boundary-first $b^+ \ne b^-$), `face_arrangement.rs`, `incidence.rs`, `result_table.rs` | Extend `boolean/candidate_arrange.rs` to curved `SurfaceDef` + `ImplicitArc` UV cells + affected-region locality frontier $A$ | `construct/face_consumption.rs` (567 LOC), `fillet/` (3,154 LOC) → retired after C4 |
| **4. Witness-First / Normal-Cone Selectors** | `distance_oracle.rs` (M5 BVH + Thm 6.4), `shell_rewrite.rs` (M5/M6 focal homotopy + spline offset), `carrier_spline.rs` (normal cones) | Extend `boolean/distance_oracle.rs` (generating-support witness query, normal-cone pruning, 6-stage escalation, cell cache) + declarative `morph_open` / `morph_close` | Remaining `truck-certified` (122k LOC) + `truck-evidence` (40k LOC) eligible for full retirement after C5 |

**Hard codebase invariants preserved:**
- `truck_base::evidence` stays frozen; `#![deny(clippy::unwrap_used)]` and `#![deny(clippy::wildcard_enum_match_arm)]` enforced on every new/touched module.
- Zero `truck-topology` imports in live `boolean/` or `realize/` hot paths.
- Single identity authority (`ResultTable` + `incidence.rs`); `ImplicitArc` projects both pcurves and 3-D edge from one root so E1 edge-agreement violations are structurally prevented.
- Every optimization preserves an opt-out diagnostic env switch (`LOOK_NO_*`) and is verified against the 55-row release guard and 208-case known-answer set.

---

## II.2 Dependency-Ordered Milestones C0–C5 & Realistic LOC Plan

*(Builds directly on M0–M8, where M8 lands Theorem 4.6 `MonotoneAxis` + 3×3 $F_y$ continuation in `float_march.rs` as the immediate stepping stone for C1.)*

| Gate | Deliverable | Key Files (New / Edited) | Est. Production LOC | Complexity | Exit Evidence |
|---|---|---|---:|---|---|
| **C0** | **Interned `SurfaceDef` DAG + Demand-Driven Derivatives + `ChartRegularity` (Pole Deflation)** | `boolean/proc_geom.rs`, `carrier_spline.rs`, `nary.rs` | **~1,100–1,600** | Medium | Interned DAG (`Analytic`, `Rational`, `Offset`, `Canal`, `Draft`); exact local rewrites ($O_b(O_a(S))=O_{a+b}(S)$ on regular charts, analytic specialization); auxiliary-normal option preventing $D^3/D^4$ cascades; Bernstein boundary-factor division $q_i = \frac{n}{n-i} b_i$ (`ChartRegularity::CollapsedBoundary`) matching `deflate.rs` conformance tests; chart-level cache metrics |
| **C1** | **First-Class `ImplicitArc` / `ArcChart` Procedural Edges** | `boolean/implicit_arc.rs`, `float_march.rs`, `float_trace.rs`, `result_table.rs` | **~1,100–1,800** | High | Authoritative `ImplicitArc` built directly from M8 `MonotoneAxis` charts (`x_k = t`, $F(x(t)) = 0$); free $y', y''$ from shared 3×3 $F_y$ factorization; 3-tier edge representation (procedural authoritative, cached samples derived, polyline/spline export derived); zero E1 pcurve disagreements on curved Boolean re-entry & curved trims |
| **C2** | **Unified Constrained Solver + `relative_contact` (Morse $A_1$ & Stationary Ridge)** | `boolean/constrained_solve.rs`, `boolean/relative_contact.rs`, `contact_witness.rs` | **~1,100–1,700** | Medium–High | Shared statically specialized systems (CSI 3×3, SSI 4×3, critical 4×4, variable-radius 5×4, 3-support 6×6) with Krawczyk isolation & parametric path check; common graph-chart Morse $A_1$ (touch + 4-branch saddle handoff to regular continuation) and regular stationary ridge $g_w = 0$ + $g_{ww}$ sidedness with honest `UnresolvedContact` when $g \equiv 0$ is unproved |
| **C3** | **Fillets Unified on Procedural Offset SSI + `contact3` + Variable-Radius Canals** | `boolean/blend_curved.rs`, `blend_rewrite.rs`, `constrained_solve.rs` | **~700–1,100** | Medium | Constant-radius spine = $\text{SSI}(O_1, O_2)$; 3-support curved corner = shared 6×6 root inheriting incidence into the 3 pairwise spines + exact characteristic circles; variable-radius canal = 5×4 station law + direct contact-vector characteristic circle (no arc-length/RMF); ordered mixed convex/concave composition via procedural canal re-entry |
| **C4** | **Curved Boundary-First Arrangement + Locality Frontier + Witness/Normal-Cone Oracle** | `boolean/candidate_arrange.rs`, `distance_oracle.rs`, `face_arrangement.rs` | **~2,200–3,600** | High | Extends M7 `candidate_arrange.rs` to curved `SurfaceDef` + `ImplicitArc` UV arrangements with zero explicit 3-D cells (Theorem 1.2); affected-region locality frontier $A$ (Theorem 1.3) handling partial mid-edge seam consumption, oblique/curved end trims ($\text{SSI}(\text{canal}, \text{end})$), disappearing/overflowed faces, curved global shelling, and ruled `Draft` faces; witness-first + normal-cone 6-stage `DistanceOracle` (smooth internal loft seams emit zero edge canals) |
| **C5** | **Declarative Morphology + Python/CLI Bridge + Quarantined Crate Retirement** | `shell_rewrite.rs`, `truck123d/src/{bd_bridge,realize,python}.rs`, `corpus/ttc/door.py`, delete retired `truck-certified`/`fillet/` | **~800–1,400** *(−165k deleted)* | Low–Medium | Declarative `morph_open` / `morph_close` over C4; clean `door.py` ergonomics for guided lofts, variable-radius fillets, shells, and drafts; full 55-row release census + 208-case known-answer guard green; retire quarantined `truck-certified`, `truck-evidence`, and `fillet/` |
| **Total C0–C5** | | | **~7,000–11,200 prod** *(~10k–15.5k w/ tests)* | | **Full parsimonious constructive closure** (~165k live total LOC, ~10× smaller than OCCT modeling core) |

---

## II.3 Audit Checklist for External Reviewer

We specifically invite external CG audit on the following six questions:
1. **Closure contract (§I.1):** Are any implicit assumptions smuggled into Definition 1.1 or the exact local DAG rewrite $O_b(O_a(S)) = O_{a+b}(S)$ on regular charts?
2. **`ImplicitArc` authority vs. `ResultTable` (§I.2.3 & C1):** Does storing `ArcChart` chains keyed by M8 `MonotoneAxis` (`x_k = t`) cover all regular transverse branches including periodic seam crossings and chart-axis switches without losing canonical root identity?
3. **Derivative cascade prevention (§I.2.2 & C0):** For nested features like $\operatorname{Offset}(\operatorname{Canal}(\operatorname{SSI}(O_1, O_2)))$, is the auxiliary-normal formulation $(u, v, n)$ with $n \cdot S_u = n \cdot S_v = 0, \|n\|^2 = 1$ sufficient to keep all hot-path solvers at $\le$ 2nd source derivatives?
4. **Rolling-tangency honesty (§I.3.1 & C2):** Is tracing the regular ridge $g_w = 0$ + requiring structural/algebraic proof of $g \equiv 0$ (otherwise `UnresolvedContact`) the right soundness boundary, or are there common CAD cases (e.g. tangent blends/lofts) that need an additional algebraic witness?
5. **Locality frontier completeness (§I.4 & C4):** What is the minimal sound expansion rule for $A$ ($M_{\text{new}} \triangle M_{\text{old}} \subseteq A$) when an offset/blend overflows onto a non-adjacent face across a narrow gap?
6. **Witness-first normal-cone pruning (§I.5 & C4):** Are there edge/vertex configurations (e.g., non-convex smooth-to-sharp transitions or degenerate cone apexes) where normal-cone pruning could falsely omit a necessary candidate sheet?

---

## II.4 Verification, Metamorphic & Runtime Bar

Every gate **C0–C5** ships with:
1. **Six independent acceptance dimensions:** construction fidelity, audited $(e_0, e_1)$ representation bounds, structural identity/incidence (zero E1 pcurve disagreements), local regularity & non-local embedding, downstream Boolean/feature re-entry, and atomic typed refusal.
2. **Metamorphic invariants:** rigid-motion invariance, uniform dimensional scaling, redundant knot insertion (must emit zero extra offset edge canals under normal-cone pruning!), parameter reversal, and critical-thickness approach $2|t| \pm \epsilon$ vs. exact $2|t|$ refusal.
3. **Runtime witnesses (`boolean/witness.rs`):** `c0.dag_rewrites`, `c0.chart_cache_hits`, `c0.pole_deflations`, `c1.implicit_arc_evals`, `c1.axis_switches`, `c4.frontier_faces_skipped`, `c4.witness_early_exits`, `c4.normal_cone_edges_pruned`.
4. **Mandatory regression guard:** `cargo fmt --all -- --check`, `cargo check --profile quick --locked -j 1 -p truck-shapeops -p truck123d`, `step3_selection_and_rewrite`, `a1_contact_reductions`, `sweep_row` pins, `m2_curved_blend`, plus 55-row release guard and 208-case known-answer comparison before merging `session/cover-domain`.
