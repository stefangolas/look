# Multi-Span Spline Carriers and Virtual Computational Boundaries — Build Spec

*Drafted 2026-11-27 on `session/cover-domain` (base HEAD `556770f5` + `perf30–32`);
revised 2026-11-27 with the M3/M4 Parsimonious Architecture Revision (P1–P9
consolidated contracts, lazy B-spline support-hull BVH, collapsed cross-span
regular SSI, P6 projection inheritance, coupled 6×6 triples, and negative
certification matrix N1–N13). Status: **ACTIVE** (M0, M1, 1A–1D, and M2 landed;
M3a next); extends `docs/CSG_REALIZATION_BUILD_SPEC.md` (§16 graded
realization) and follows `docs/KERNEL_PARSIMONY_BUILD_SPEC.md` (§2
correctness-preservation doctrine). Owner decisions: §14.*

*Purpose: decouple computational B-spline subdivision from authoritative B-rep
topology so that smooth multi-span NURBS/B-spline surfaces (lofts, sweeps,
generalized blends) remain single authoritative geometric carriers rather than
being shattered into single-span Bézier topological faces. Every existing
certified numerical primitive — Bernstein hull exclusion, Krawczyk isolation,
Polar Exclusion (Theorem E), quotient deck labels, multi-wire homology, and
planar hole CDT — is audited and reused directly rather than rewritten.*

---

## 0. Overarching Invariants

1. **Partition Independence (primary architectural invariant):**
   > **Computational subdivision may change arbitrarily without changing the
   > authoritative geometry or certified topology of the resulting solid.**
   Inserting redundant knots (Böhm's algorithm) or choosing a finer/coarser
   internal span partition may affect internal computational work, never the
   output B-rep faces, edges, vertices, Euler characteristic, or geometry.
2. **Geometry Preservation & Certified Extraction Enclosure:** This is a
   geometry-preserving architectural migration. Do not refit, approximate,
   resample, or alter the input rational B-spline surfaces. While Böhm knot
   insertion and Bézier extraction are algebraically exact in real arithmetic,
   floating-point implementations incur rounding; therefore fast floating-point
   span control nets are paired with lazily constructed **interval-enclosed
   control nets** (`P_exact ∈ [P]`) computed in outward-rounded `inari::Interval`
   arithmetic whenever certification is requested.
3. **Graded-Realization Honesty (`CSG_REALIZATION_BUILD_SPEC.md` §16):**
   Construction is never gated on certification. Every virtual-seam handoff,
   exclusion, and merge records an honest grade (`Certified`,
   `Snapped { eta <= tau_in }`, or `FloatDecided`) using `truck-epistemics`.
   Never promote a float residual into `Certified`.
4. **Freeze & Oracle Boundaries:** `truck_base::evidence` stays frozen; new
   epistemic/carrier vocabulary lives in `truck-epistemics`, `truck-certified`,
   or `truck-shapeops`. `truck123d/src/atlas/` remains an independent test
   oracle — production code never borrows from it.

---

## 1. Context, Motivation & Crate Graph

### 1.1 Why Single-Span Decomposition Dominates Curved Corpora

Today, `truck123d/src/realize/leaf/loft.rs` decomposes every smooth recorded
loft spline edge via `BSplineCurve::bezier_decomposition()` (and even inserts
extra `C⁰` knots at interior sample points via `spline_net_split_at_samples`),
minting one topological `LeafFace` per `(u_span, v_station)` Bézier quad.

That representational coupling causes cascading quadratic/superlinear inflation
across every downstream stage:

| Production model | Current single-span loft faces | Smooth multi-span carriers | Primary bottleneck amplified by artificial seams |
|---|---:|---:|---|
| `f1/monocoque` canopy | 745 | ~40 | R2 broadphase, R3 trace/arrange, R4 classify, R6 assemble |
| `hypercar/body` lofts | 740 | ~150 | R2 outer×inner nested shells, R3 seeds/arcs, R4 components |
| `f1/pillar_structure` | ~600+ | ~60 | 2.7 s in R2–R4 due to span-pair fan-out across smooth strips |

Every artificial interior knot line creates:
- 2 topological half-edges and artificial vertices on the leaf boundary;
- artificial edge–face `SeedId`s wherever another operand crosses the smooth
  surface;
- artificial `TraceArc` splits and endpoint matching obligations;
- separate 2D face arrangements and `DcelFace` builds per span;
- separate R4 fragment-graph components, R5 selections, R6 welds, and R8
  tessellation seams.

Eliminating artificial knot-span topology shrinks face counts on lofted solids
by **3–5×** (up to **18×** on dense canopies) and moves our geometry/topology
separation in line with industrial B-rep kernels (OCCT/Parasolid) while keeping
our stronger certified numerical machinery intact.

### 1.2 Relevant Crate Dependency Graph (Zero New External Dependencies)

Verified against `vendor/truck/truck-shapeops/Cargo.toml` and
`vendor/truck/truck-certified/Cargo.toml`:

```text
truck-base (frozen evidence)
   ↑
truck-evidence (inari outward-rounded Interval, generic krawczyk<N>, ParallelotopeFrame)
   ↑
truck-certified (construct/bie/{ssi4, closure}, formal/{quotient, planar_holes, exact}, spade 2.15.1)
   ↑
truck-shapeops (also depends on truck-epistemics, truck-geometry, truck-topology, rustc-hash)
   ↑
truck123d (R0/R1 authoring, loft.rs, materialize.rs, observe/mesh.rs)
```

**Key audit finding:** `truck-shapeops` **already** depends directly on
`truck-certified`, `truck-evidence`, and `truck-epistemics`. Reusing Polar
Exclusion (`truck_certified::construct::bie::closure`), periodic deck labels
(`truck_certified::formal::quotient`), or a multi-loop CDT triangulator
(`spade`, already in `truck-certified`) requires **zero** new Cargo workspace
edges.

---

## 2. Audit of the 9 Single-Span / Single-Loop Assumptions

Before writing code, every site in `truck123d` and `truck-shapeops` that
hardcodes single-span or single-loop assumptions was audited and classified into
either a **Representational Artifact** (must be eliminated) or a **Genuine
Mathematical Requirement** (must be preserved at Layer 2):

| # | Assumption | Affected files & symbols | Artifact vs. Math | Required Change |
|---|---|---|---|---|
| **A1** | Geometric carrier ≡ topological face | `nary.rs` (`FaceRef = (leaf, face_u32)`), `contact.rs`, `float_trace.rs` (`FaceKey`), `float_cover.rs`, `identity_table.rs`, `realization.rs`, `incidence.rs`, `nassemble.rs` | **Artifact** | Decouple `CarrierId` (surface identity) from `FaceRef` (trimmed topological face). Multiple faces may share one `CarrierId`. |
| **A2** | Every face occupies a single rectangular `[0,1]²` Bézier domain | `carrier_bspline.rs:225,246,1197-1221` (`RationalPatch::new`, `seam_patch`), `plane_overlay.rs:1052-1112` (`eval_net`), `carrier.rs:146-147` (`face_carrier`), `fast_surface.rs:85-96` (`SurfaceKind::Bezier`), `float_cover.rs:4318-4329` (`square_side`) | **Math at Layer 2; Artifact at Layer 3** | Keep `RationalPatch` over `[0,1]²` as the Layer-2 span kernel; dispatch from Layer-1 `SplineCarrier` per span; generalize `eval_net`, `face_carrier`, `FastSurface`, and `square_side` to arbitrary clamped knot domains. |
| **A3** | Every knot-span boundary is a physical face boundary | `truck123d/src/realize/leaf/loft.rs:184-264` (`recorded_spans`, `spline_spans`, `spline_net_split_at_samples`) | **Artifact** | Emit one multi-span `RationalNet` per smooth (`C¹+`) loft strip; split into separate faces *only* at genuine `C⁰` creases or physical profile vertices. |
| **A4** | Every intersection with a computational boundary creates a topological vertex | `float_trace.rs:58-71` (`SeedId`), `identity_table.rs:28-77` (`IdentityTable`), `nassemble.rs:388-470` | **Artifact** | Distinguish physical boundary `SeedId` from `VirtualSeamCrossing` (internal continuation record); never emit a B-rep vertex for a virtual crossing. |
| **A5** | Every trace exit terminates a topological intersection arc | `float_trace.rs:123-140` (`TraceArc`), `float_march.rs` (`MarchStop`) | **Artifact** | When marching hits a virtual knot line, perform a certified/validated span handoff (`MarchStop::VirtualSeam`) and continue the *same* `TraceArc` in global carrier UV. |
| **A6** | Every face has exactly one outer boundary and zero interior holes | `nary.rs:315-319` (`LeafFace::loop_`), `float_cover.rs:1460` (`FaceTrim::polygon`), `nassemble.rs:388` (`for loop_ in geometry.loops()`), `cert_check.rs:1970` (`loops.len() != 1`), `nassemble::triangulate_loop`, `truck123d/src/observe/mesh.rs` | **Artifact** | Add first-class `holes: Vec<Vec<usize>>` to `LeafFace` and `FaceTrim`; stop flattening loops in `nassemble.rs`; update `cert_check.rs`; replace single-loop ear-clipping with hole-capable CDT. |
| **A7** | Every UV coordinate is local to a single Bézier span | `float_cover.rs`, `plane_overlay.rs::eval_net`, `carrier_bspline.rs::RationalPatch`, `incidence.rs::EdgeCurve` | **Artifact (top-level) / Math (kernel)** | Authoritative trims, `Realization::uv`, and `TraceArc` points live in global carrier `(u, v)`; every Layer-2 Bernstein/Krawczyk kernel maps `(u, v) → (ξ, η) ∈ [0,1]²` affinely per span. |
| **A8** | Geometric identity can be inferred from patch identity | `float_trace.rs` (`SeedId` keyed by `other_face`), `identity_table.rs` (`SharedEdgeStretch`), `incidence.rs` (`EdgeCurve`) | **Artifact** | Key carrier-level curve/point incidence on authoritative `(leaf, carrier_id)` and global parameter / model identity, never on transient computational span index. |
| **A9** | Every computational cell participates independently in classification and shell assembly | R4 `nary_classify` (`fragment_components`), R5 `nary_select`, R6 `nary_assemble`, R7 facts, R8 tessellation | **Artifact** | R4–R8 operate strictly on Layer-3 topological faces (or post-quotient merged carrier faces in M1), never on computational spans. |

---

## 3. Comprehensive Reuse Inventory (Do Not Reinvent)

Every module in the workspace relevant to multi-span splines, certified SSI,
trimming, holes, periodicity, and homology was audited. Future sessions **must**
reuse the modules classified as **Direct Reuse** or **Targeted Adaptation**
rather than building parallel implementations (per
`KERNEL_PARSIMONY_BUILD_SPEC.md` §2).

| Crate / Module | Key Types & Functions | Existing Capability | Disposition | Role in This Program |
|---|---|---|---|---|
| `truck-shapeops/src/boolean/enclosure.rs` | `FaceEncloser::new`, `enclose`, `Decision::{On, Off, Unresolved}`, `ROUNDING_PAD` | **Already** decomposes any multi-span `NurbsSurface<Vector4>` via `bezier_decomposition` along `u` then `v` into `Vec<Patch { u, v, grid }>` with outward-padded homogeneous de Casteljau restriction! | **Direct Reuse** (extract/share `BezierGrid`) | Layer-1 cached Bézier extraction & certified sub-box surface enclosure. Zero rewrite needed. |
| `truck-shapeops/src/boolean/nary.rs` | `RationalNet` (`L153–307`), `control_net_enclosure`, `FaceSlab` (`L363`) | `RationalNet` **already** stores arbitrary multi-span clamped knot vectors (`knots.len() >= 2*(deg+1)`); `FaceSlab` provides exact positive-weight separating slabs. | **Direct Reuse + Extend** | Layer-1 authoritative net storage; generalize `FaceSlab` to every node of the carrier Span-BVH. |
| `truck-shapeops/src/boolean/carrier_bspline.rs` | `RationalPatch`, `bernstein_interval`, `bernstein_interval_derivative`, `PairExclusionSystem`, `certify_profile` | Complete single-span `[0,1]²` rational Bernstein enclosure, derivative bounds, normal-cone & Krawczyk exclusion. | **Direct Reuse (Layer 2)** | The single-span numerical kernel called on each `(iu, iv)` extracted `Patch` of a `SplineCarrier`. |
| `truck-certified/src/construct/bie/closure.rs` | `PolarSystem4` (**Theorem E**), `should_escalate`, `slope_bound`, `solve_pair_region` | Proves **no interior closed loops** in a 4D product cell via `P(x) = (F(x), det[DF \ col_free])` on landed `krawczyk::<4>`; includes deterministic subdivision & escalation scheduler. | **Direct Reuse (M3)** | Solves §6 Case F (closed interior loops) with real certification instead of `LOOP_FREE_GRID = 5` heuristics. |
| `truck-certified/src/construct/bie/ssi4.rs` | `Ssi3System`, `Ssi4System`, `FForm`, `choose_free_axis`, `minor_sign_expansion`, `certify_restricted_pair` | Metric-normalized `σ` boxes, exact Shewchuk `Expansion` 3×3 minor sign, N=3 boundary seeding, N=4 parallelotope continuation. | **Direct Reuse / Adapt** | Template & engine for certified virtual-seam root isolation (N=3 on `u = u_i`) and branch continuation across spans. |
| `truck-evidence/src/num/{krawczyk.rs, parallelotope.rs}` | `krawczyk<N>`, `KrawczykSystem`, `KrawczykProof`, `ParallelotopeFrame`, `theta_rho_step` | Generic outward-rounded `inari::Interval` Krawczyk solver with deterministic bisection & budget. | **Direct Reuse** | Instantiate `KrawczykSystem` for span-pair systems; never fork `krawczyk.rs`. |
| `truck-certified/src/formal/quotient.rs` | `DeckRank`, `AmbientLatticeId`, `DeckContext`, `CertifiedDeckLabel`, `DeckSignature` | Rank-0/1/2 lattice-bound integer deck labels & canonical gauge-invariant relative signatures (no modulo coordinate wrapping). | **Direct Reuse (M4)** | Authoritative representation for periodic spline seams (§6 Case H). |
| `truck-shapeops/src/boolean/face_arrangement.rs` | `PlanarDcel`, `DcelFace { cycle, seed, bounded, signature, preimages, holes }`, `attach_holes` (`L328–342, L3281`) | **Already** supports multiply-connected 2D arrangement faces with interior `holes: Vec<Vec<usize>>`! | **Direct Reuse + Wire** | Wire existing `DcelFace::holes` through `float_cover` and `nassemble` instead of dropping/flattening them. |
| `truck-shapeops/src/gates/homology.rs` | `mod2_homology` (`L215`), `chi_homology_gate` | **Already** handles multi-wire faces (annuli / faces with holes) via deterministic virtual cross-cuts preserving exact `V - E + F` and mod-2 homology! | **Direct Reuse** | Zero changes needed for multi-loop topological validation! |
| `truck-certified/src/formal/planar_holes.rs` | `certify_region_with_holes`, `final_validity_with_holes`, `spade` CDT with holes, `chi = 1 - h` check | Landed Jordan proof + pairwise boundary disjointness + strict containment + constrained Delaunay triangulation with holes + independent mesh-validity battery. | **Reference / Extract Helper** | Extract or share its `spade` CDT-with-holes + `chi = 1 - h` verifier for `LeafFace` tessellation (`nassemble` / `mesh.rs`). |
| `truck-shapeops/src/boolean/arrangement.rs` | `build`, `trace_tube`, `trace_march`, `partition`, `build_face` | E0-moved certified planar arrangement, tube flux bound, and A2 pair-domain cover driver. | **Direct Reuse** | Pair-domain cover & certified face arrangement driver. |
| `truck-shapeops/src/boolean/identity_table.rs` | `IdentityTable`, `SharedEdgeStretch`, `VERTEX_CLASS_BASE`, `CROSSING_CLASS_BASE` | Single authority for "same point" per evaluation, grade tracking, resolution contractions. | **Targeted Adaptation** | Keep as sole point-identity authority; add virtual-seam exclusion so internal crossings do not mint output B-rep vertex classes. |
| `truck-shapeops/src/boolean/realization.rs` | `Realizations`, `Realization { uv, image, residual, grade, validity }` | Per-face parameter realization with explicit 3D residual charge and honest `P2Grade`. | **Targeted Adaptation** | Store global carrier `(u, v)` in `Realization::uv`; validate against multi-loop `FaceTrim`. |
| `truck-shapeops/src/boolean/incidence.rs` | `Incidence`, `EdgeCurve`, `FaceRegion`, `EdgeLists`, `SupportPoint` | Single authority for curve/face incidence and edge split lists. | **Targeted Adaptation** | Support multi-span curve evaluation and `FaceRegion` with inner hole loops. |
| `truck-shapeops/src/boolean/fast_surface.rs` | `SharedSurface`, `FastSurface`, `SurfaceKind::{Planar, Bilinear, Bezier, General}` | `Arc`-backed zero-clone evaluator; stack Bernstein for single-span `<= 3x3`. | **Targeted Adaptation (M2)** | Add `SurfaceKind::MultiSpanBezier` (Span-BVH + stack Bernstein per span) so multi-span lofts never fall back to the 50×50 `General` grid. |
| `truck-shapeops/src/boolean/float_march.rs` | `march_intersection`, `MarchOutcome`, `MarchStop` | Predictor-corrector exact intersection marcher along `n0 × n1`. | **Targeted Adaptation (M3)** | Add `MarchStop::VirtualSeam` / seamless span switching during march without terminating the arc. |
| `truck-shapeops/src/boolean/ray_cert.rs` | `CertifiedCrossing`, `CrossingVerdict`, `ray_exit_t` | Outward-rounded interval ray×carrier crossing verdicts. | **Direct Reuse** | Reference pattern for certified R4 point-in-solid ray queries against multi-span Span-BVHs. |
| `truck-shapeops/src/boolean/nclassify.rs` | `fragment_graph_and_partner_sets`, BFS parity propagation, cycle check | **Already** implements R4 graph-integration parity propagation & cycle-sum verification. | **Already Established** | Consume certified `TransitionKind::TransverseFlip` from M3b to skip redundant ray-seed fallbacks. |
| `truck-shapeops/src/boolean/select.rs` | `nary_select` (`keep ⇔ f(σ⁻) ≠ f(σ⁺)`, `flip = f(σ⁺)`) | **Already** implements unified two-sided Boolean boundary extraction (P9). | **Already Established** | Zero new code; keep intact. |
| `truck-certified/src/ssi.rs` | `SquareSystem3`, `krawczyk3_certificate` | Homogeneous polynomial SSI `vP - wQ = 0` + 3×3 Krawczyk. | **Already Established** | Reuse for single-span rational cells; no new polynomial system needed. |
| `truck-certified/src/construct/{injectivity,graphdisk,normal_cone,loft_validity}.rs` | `δ = 2σ/L`, `GraphDisk`, Theorem B1 normal cone, loft validity | Certified injectivity & normal-cone machinery for curved strips turning `> 90°`. | **Direct Reuse + Extend** | Fallback when fast `InjectivityCert` (`ProjectedContraction` / `MonotoneLoft`) returns `Unverified`. |
| `truck-certified/src/formal/rank1_annulus.rs` | Rank-1 periodic annulus topology | Solves noncontractible periodic bands cleanly on cylinder/tube quotients. | **Direct Reuse (M4)** | Pair with `quotient.rs` for periodic lofts (Case H). |
| `truck-shapeops/src/boolean/roi.rs` | `BoolFn::implied_vars` | Captures ~90% of CSG active-zone pruning already. | **Deferred Optimization** | Full Rossignac–Voelcker active zones `Δ_i b(w)` deferred to M5. |
| `truck-certified/src/construct/contact3.rs` | Affine 3-support contact3 | Narrow flat-offset-support triple contact only. | **Do Not Stretch** | For curved triple-surface intersections use `krawczyk::<6>` on `(S-T, S-R) = 0`. |
| `truck-evidence/src/fid/{isotopy,one_sheet}.rs` | Isotopy bridge lemmas (`L-TUBE`, `L-FEDERER-PATCH`, `L-COVERING`, `L-SEPARATES`) | **All 4 bridge lemmas currently OPEN.** | **Reference / Honest Grade** | M3c emits `CorridorDisjoint` as a condition witness, never falsely claiming closed ambient isotopy. |
| `truck123d/src/atlas/` | Contact atlas & volume membership engine | Independent differential test oracle. | **Oracle Only (DO NOT BORROW)** | Keep strictly decoupled from production (Parsimony §2). |

### 3.1 Consolidated Mathematical Contracts (P1–P9)

Rather than maintaining separate bespoke algorithms for every virtual-seam case,
the M2–M4 pipeline composes nine explicit mathematical contracts. Partition
independence (I-1) follows from their composition:

| Contract | Mathematical Proposition & Exact Hypotheses | Evidence Consumed → Produced | Honest Grade & Inapplicability | Existing Reuse & Minimal Extension |
|---|---|---|---|---|
| **P1 — Carrier validity** | Authoritative clamped `RationalNet`, exact `NaturalBoundary::{UMin,UMax,VMin,VMax}` restriction, separated `(ParametricContinuity, GeometricRegularity, BoundaryProvenance)`, and sufficient `InjectivityCert`: (P1a) on convex $D_{\text{carrier}}$, $\sup_D\|I - C P DS\|_\infty \le q < 1$ with $C = \operatorname{mid}(P[DS])^{-1}$; (P1b) exact $u$-invariant $z_{ij} \equiv z_j$, $[h_v](D) > 0$, and monotone section projection $d\cdot [S_u](D) > 0$. | `RationalNet` → `SplineCarrier`, `NaturalBoundary`, `InjectivityCert` | `Certified` when contraction/monotone holds; `Unverified` on $>90^\circ$ wraps or non-monotone lofts (never blocks construction). Local certs never promoted to global (N6). | `carrier_spline.rs` + fallback `construct::{injectivity, graphdisk}`. |
| **P2 — Enclosure soundness** | Lazy B-spline local support-hull BVH (`(du+1)×(dv+1)` window, zero eager Bézier extraction) refines lazily to per-span outward-rounded `IntervalGrid` ($P_{\text{exact}} \in [P]$). Cross-span `CrossSpanJet1` hulls global `(S, Su, Sv)` with $1/[\Delta u], 1/[\Delta v]$ scaling across overlapped spans; `SpanIntervalJet` (`D²S`) stays strictly single-span. | `SplineCarrier` + global box → `Aabb3`, `FaceSlab`, `CrossSpanJet1`, `SpanIntervalJet` | `Certified` when all weights $> 0$ & finite; `None` if weight can hit $0$. Cross-span $D^2$ forbidden across `BasisC0` / `BasisCk{1}` (N5). | `carrier_spline::SpanIndex` + `nary::FaceSlab`. |
| **P3 — Local arc characterization** | On a regular neighborhood $X \times I$, parameterized Krawczyk $K(X,I) \subset \operatorname{int}(X)$ with affine predictor $x_c(\lambda) = x_0 + \tau_x(\lambda - \lambda_0)$ and $\|I - C[D_x F](X,I)\|_\infty \le q < 1$ certifies a unique continuous root graph $\gamma(\lambda)$ (including across smooth `C¹` virtual seams via piecewise contraction when $q < 1$). | `CrossSpanJet1` → `ArcWitness::{ParamContraction, MonotoneBoundary, FloatMarched}` | `Certified` when $K \subset \operatorname{int}(X)$ & $q < 1$; falls back to separator split on strong speed-jump `G¹` seams, or `FloatMarched` / `Unresolved` at tangencies/saddles (N7, N8, N12). | `truck-evidence/src/num/krawczyk.rs` (+~50 LOC `krawczyk_param`) + `parallelotope.rs` + `float_march.rs`. |
| **P4 — Certified gluing** | Two segments meeting a canonical separator hyperplane $H(x)=0$ glue iff they reference the **same** single-solve `SeamEventId` of $Q=(F,H)$ with certified unique root box and opposite approach signs $\operatorname{sgn}(\nabla H \cdot \tau_{\text{in}}) = -\operatorname{sgn}(\nabla H \cdot \tau_{\text{out}})$. | Two incident `ArcWitness`es + single `SeamEventId` → glued continuous branch | `Certified` when `krawczyk::<3>` proves unique root & opposite signs; rejects overlapping multi-root boxes (N1) and same-side approach (N2). | `ssi4::Ssi3System`, `SeamEventLedger`, `CurveTerminal::SeamEvent`. |
| **P5 — Recursive completeness** | Exhaustive partition tree `RegionProof::{Empty, Arc, CoveredByTube, Split, Exceptional, Unresolved}` over $D_S \times D_T$. `CoveredByTube(arc)` proves *no undiscovered branches* in $L \subset N$ (never single-arc leaf topology without clipping, N9). `PolarSystem4` runs **only** on unresolved residual cells (and span-locally across `C¹` seams). | `SpanIndex × SpanIndex`, tubes → `RegionProof` tree | `Certified` iff every leaf is `Empty`, `Arc`, or `CoveredByTube` (and residual cells polar-excluded); any `Exceptional`/`Unresolved` leaf keeps root incomplete (N3). | `arrangement::partition`, `closure::PolarSystem4`. |
| **P6 — Projection inheritance** | For `DeckRank::Rank0`, if the **opposite** carrier $T$ is certified injective (`InjectivityCert`), then $\pi_S|_Z : Z \to D_S$ is a topological embedding (and symmetrically $S$ injective $\implies \pi_T|_Z$ embedded). | `InjectivityCert(T)` + 4D `ArcWitness` → simple embedded UV arc in $D_S$ | `Certified` when opposite carrier has `ProjectedContraction`/`MonotoneLoft` and `DeckRank::Rank0`; `Unverified` on periodic or self-intersecting carriers (M4 uses `CertifiedDeckLabel`). | `SplineCarrier::certify_injectivity()`. |
| **P7 — Arrangement equivalence** | Projected arcs + physical trim loops + coupled 6×6 `krawczyk::<6>` triple-carrier roots `(S-T, S-R) = 0` build `PlanarDcel` (`DcelFace { cycle, holes }`) with pairwise corridor-disjointness witness `CorridorDisjoint` from `trace_tube` bounds. | Projected arcs, 6×6 `EventId`, `trace_tube` → `PlanarDcel`, `CorridorDisjoint` | `CorridorDisjoint` records condition witness; **never** overclaims closed ambient isotopy while `fid/isotopy.rs` bridge lemmas remain OPEN (N10). | `face_arrangement::PlanarDcel`, `arrangement::trace_tube`, `krawczyk::<6>`. |
| **P8 — Material-label integration** | Transverse crossing direction $\mathbf{m} = (\mathbf{n}_A \times \mathbf{n}_B) \times \mathbf{n}_A$ with certified $\|\mathbf{n}_A \times \mathbf{n}_B\| > 0$ emits `TransitionKind::TransverseFlip(sign)` feeding `nclassify.rs` parity graph + cycle check. | Normal cones + `PlanarDcel` → two-sided material labels $(\sigma^-, \sigma^+)$ | `Certified` only when normal cross-product excludes $0$ AND anchor grade is `Certified`; tangencies emit `UnresolvedContact` (N11); cycle parity never upgrades anchor grade (N13). | `nclassify.rs` (already established) + `TransitionKind`. |
| **P9 — Boolean boundary extraction** | Keep oriented face fragment iff $f(\sigma^-) \neq f(\sigma^+)$, flip iff $f(\sigma^+)$ is inside; assemble multi-loop `LeafFace`s (`outer + holes`) with `spade` CDT & `mod2_homology`. | $(\sigma^-, \sigma^+)$ + `BoolFn` → `Realized` solid | Inherits P7–P8 grades; homology & `LeafBoundary::audit` verify closed manifoldness. | `select.rs`, `nassemble.rs`, `planar_holes.rs`, `gates/homology.rs` (all already established). |

#### Upstream-to-Downstream Proof Inheritance
- **M3a → R2/R3:** `NaturalBoundary` eliminates boundary refitting, natural-edge reprojection, and self-incidence checks; `InjectivityCert` eliminates per-curve projected self-intersection proofs in M3c (P6).
- **M2 → M3b:** `(ParametricContinuity, GeometricRegularity, BoundaryProvenance)` governs cross-span $D^1$ vs span-local $D^2$ admissibility and suppresses artificial knot vertices without re-inspecting control nets.
- **M3b → M3c/R4:** Joint 4D `ArcWitness` eliminates 3-curve reconciliation and supplies direct chord error bounds $\frac{M h^2}{8}$; certified `TransitionKind::TransverseFlip` eliminates redundant R4 ray-casting on both sides of transverse cuts.

---

## 4. Target 3-Layer Architecture & Data Model

The redesign enforces a strict three-layer separation inside `truck-shapeops`
(with `truck123d` authoring into Layer 1 + Layer 3).

```text
┌──────────────────────────────────────────────────────────────────────┐
│ Layer 3 — Authoritative Topological Faces                            │
│   LeafFace { outer, holes, carrier: Option<CarrierId>, trim_uv }     │
│   • Owns physical B-rep boundaries, holes, orientation, incidences.  │
│   • Multiple faces may share one CarrierId.                          │
│   • Consumed by R4 classify, R5 select, R6 assemble, R7/R8 mesh.     │
└───────────────────────────────────┬──────────────────────────────────┘
                                    │ references CarrierId + global UV
                                    ▼
┌──────────────────────────────────────────────────────────────────────┐
│ Layer 1 — Authoritative Geometric Carriers                           │
│   SplineCarrier { id, net: RationalNet, domain, continuity,          │
│                   periodicity: DeckRank, cache: OnceLock<SpanIndex> }│
│   • Single mathematical truth for evaluation & derivatives.          │
│   • Lazily caches BezierGrid (from FaceEncloser) + Span-BVH.         │
└───────────────────────────────────┬──────────────────────────────────┘
                                    │ partitions dynamically
                                    ▼
┌──────────────────────────────────────────────────────────────────────┐
│ Layer 2 — Computational Subdivisions (Ephemeral / Derived)           │
│   ComputationalSpan { carrier, iu, iv, u_box, v_box, patch,          │
│                       aabb, slab: Option<FaceSlab>, normal_cone }    │
│   • Runs RationalPatch, Bernstein hulls, Krawczyk, PolarSystem4.     │
│   • NEVER owns a B-rep vertex, edge, or face.                        │
└──────────────────────────────────────────────────────────────────────┘
```

### 4.1 Layer 1: `SplineCarrier` & `SpanIndex`

Lives in a new module `vendor/truck/truck-shapeops/src/boolean/carrier_spline.rs`
(alongside `carrier_bspline.rs` and `enclosure.rs`).

**Critical separation of three independent seam properties:**
Knot multiplicity alone **never** establishes a physical crease or creates
authoritative B-rep topology. Inserting the same redundant knot `p` times into
a smooth degree-`p` spline leaves the curve geometrically unchanged, yet gives
`mult == p`; classifying that knot as a physical crease would directly violate
**I-1 (Partition Independence)**. Instead, every interior knot line separates
three independent properties:

| Property | Type | Determines |
|---|---|---|
| **Guaranteed parametric continuity** | `ParametricContinuity` (`C^{p-m}` from `(degree, mult)`) | Which numerical algorithms and derivative bounds are admissible (e.g., `C¹` seams require piecewise 2nd-derivative bounds) |
| **Actual geometric regularity** | `GeometricRegularity` (`SmoothG1`, `CreaseC0`, `Unresolved`) | Whether left/right unit tangents/normals actually match (`G¹`) or exhibit a genuine geometric kink (`C⁰`) |
| **Authoritative boundary provenance** | `BoundaryProvenance` (`PhysicalBoundary`, `VirtualComputationalSeam`) | Whether a B-rep feature edge exists (from authored profile edges, genuine creases, or intersections — never from knot multiplicity alone) |

```rust
/// Stable identity of one authoritative smooth carrier within a LeafBoundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CarrierId(pub u32);

/// Basis-guaranteed parametric continuity `C^(degree - mult)` across a knot line.
/// Governs numerical algorithm admissibility ONLY — never mints topology.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParametricContinuity {
    /// `mult >= degree`: basis guarantees only C^0 (second/first derivatives
    /// must be bounded piecewise on each side).
    BasisC0,
    /// `mult < degree`: basis guarantees C^order with `order = degree - mult >= 1`.
    /// Note: `order == 1` still requires piecewise second-derivative bounds!
    BasisCk { order: u8 },
}

/// Actual geometric regularity across an interior knot line, determined from
/// left/right limit tangents/normals (never from knot multiplicity alone).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeometricRegularity {
    /// Left and right tangent planes match (G^1+); redundant high-multiplicity
    /// knots on a smooth spline classify here, not as creases.
    SmoothG1,
    /// Genuine geometric angle/normal jump (physical feature crease).
    CreaseC0,
    /// Degenerate tangent or inconclusive numeric check (handled conservatively).
    Unresolved,
}

/// Authoritative B-rep boundary provenance of a knot line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoundaryProvenance {
    /// Computational subdivision seam only; NEVER creates output B-rep topology.
    VirtualComputationalSeam,
    /// Authoritative feature boundary (physical profile edge or genuine C^0 crease).
    PhysicalBoundary,
}

/// Authoritative multi-span rational B-spline surface carrier.
#[derive(Clone, Debug)]
pub struct SplineCarrier {
    pub id: CarrierId,
    /// Exact input rational B-spline net (never refitted or approximated).
    pub net: RationalNet,
    /// Unique interior knot values and separated seam classifications along u and v.
    pub u_knots: Vec<f64>,
    pub v_knots: Vec<f64>,
    pub u_parametric: Vec<ParametricContinuity>,
    pub v_parametric: Vec<ParametricContinuity>,
    pub u_geometric: Vec<GeometricRegularity>,
    pub v_geometric: Vec<GeometricRegularity>,
    pub u_provenance: Vec<BoundaryProvenance>,
    pub v_provenance: Vec<BoundaryProvenance>,
    /// Periodic quotient rank (Rank0 for open lofts; Rank1/Rank2 in M4).
    pub deck_rank: DeckRank,
    /// Lazily built Bézier extraction grid + hierarchical Span-BVH.
    /// Transparent to PartialEq (same pattern as LeafBoundary::cache).
    span_index: Arc<OnceLock<SpanIndex>>,
}
```

`SpanIndex` implements a **lazy hierarchical numerical representation (§11)**:
1. **Zero eager Bézier extraction:** On construction, each `(iu, iv)` leaf
   computes its conservative 3D `aabb` and positive-weight `FaceSlab` directly
   from the `(du + 1) × (dv + 1)` local B-spline support window of the
   authoritative control net (the rational B-spline convex-hull property holds
   directly without Bézier extraction).
2. **Bottom-up 2D Span-BVH:** Internal nodes cache outward-rounded 3D `aabb` and
   conservative `slab: Option<FaceSlab>` over descendant support hulls, so
   disjoint carrier pairs and localized cuts prune entire subtrees with **zero**
   Bézier extraction (`m2.span_fp_extracted == 0`).
3. **Lazy per-span extraction on demand:** Only spans touched by evaluation,
   narrow-phase refinement, or interval certification run local single-span Böhm
   extraction into independent `OnceLock` caches:
   - `fp_cache: Arc<OnceLock<Option<ExtractedFpSpan>>>` (`fp_grid`, tighter
     `bezier_aabb` / `bezier_slab`, `FastBezier3x3`, `normal_cone`),
   - `iv_cache: Arc<OnceLock<Option<IntervalGrid>>>` (outward-rounded
     `inari::Interval` Böhm extraction guaranteeing $P_{\text{exact}} \in [P]$).
4. **Cross-span first-order enclosure vs. span-scoped second-order jet (§10):**
   - `SpanIndex::enclose_jet1_cross_span(u_iv, v_iv) -> Option<CrossSpanJet1>`
     conservatively hulls global `(S, ∂S/∂u, ∂S/∂v)` across all overlapped
     spans using lazy `iv_cache` and global $1/[\Delta u], 1/[\Delta v]$ chain
     rule scaling.
   - `SpanIndex::interval_jet(iu, iv, xi_iv, eta_iv) -> Option<SpanIntervalJet>`
     exposes second derivatives (`duu, duv, dvv`) **strictly within a single
     span**, preventing unsound cross-span $D^2$ hulling across `C¹`-only seams.
5. **Exact natural boundaries & cheap injectivity certificates (§5, §7):**
   - `NaturalBoundary::{UMin, UMax, VMin, VMax}(CarrierId)` tags exact
     iso-parameter restrictions without refitting or reprojection.
   - `SplineCarrier::certify_injectivity() -> InjectivityCert` tries
     `ProjectedContraction` (P1a, preconditioned at `mid(P * [DS])^{-1}` over
     the full convex carrier domain) and `MonotoneLoft` (P1b, exact
     `u`-invariant coordinate rows + certified `[h_v] > 0` + monotone section
     projection), returning `Unverified` conservatively otherwise.

### 4.2 Layer 2: `ComputationalSpan` & `ExtractedFpSpan`

```rust
/// Lazily extracted floating-point Bézier payload of one ComputationalSpan.
#[derive(Clone, Debug)]
pub struct ExtractedFpSpan {
    pub fp_grid: Vec<Vec<[f64; 4]>>,
    pub proj_points: Vec<[f64; 3]>,
    pub all_weights_positive: bool,
    pub bezier_aabb: ([f64; 3], [f64; 3]),
    pub(crate) bezier_slab: Option<FaceSlab>,
    pub fast_bezier: Option<FastBezier3x3>,
    pub normal_cone: Option<DirCone>,
}

/// One computational span of a SplineCarrier.
/// Built initially from local (du+1) x (dv+1) B-spline support hulls (zero
/// eager Bézier extraction). Ephemeral numerical substrate — never owns topology.
#[derive(Clone, Debug)]
pub struct ComputationalSpan {
    pub carrier: CarrierId,
    pub iu: usize,
    pub iv: usize,
    pub ku_idx: usize,
    pub kv_idx: usize,
    /// Global carrier parameter box `[u0, u1] x [v0, v1]`.
    pub u_range: (f64, f64),
    pub v_range: (f64, f64),
    pub all_weights_positive: bool,
    pub support_points: Vec<[f64; 3]>,
    /// Outward-rounded 3D B-spline support-window enclosure.
    pub aabb: ([f64; 3], [f64; 3]),
    /// Conservative support-window separating slab (when all weights > 0).
    pub slab: Option<FaceSlab>,
    /// Lazily extracted FP Bézier payload (single-span Böhm).
    fp_cache: Arc<OnceLock<Option<ExtractedFpSpan>>>,
    /// Lazily extracted outward-rounded interval Bézier net `P_exact ∈ [P]`.
    iv_cache: Arc<OnceLock<Option<IntervalGrid>>>,
}
```

Exact affine coordinate conversion (used at every Layer 1 ↔ Layer 2 boundary):
- **Local → Global:** `u = u0 + ξ * (u1 - u0)`, `v = v0 + η * (v1 - v0)`
- **Global → Local:** `ξ = (u - u0) / (u1 - u0)`, `η = (v - v0) / (v1 - v0)`
- **Chain rule for derivatives:** `∂S/∂u = (∂P/∂ξ) / Δu`, `∂S/∂v = (∂P/∂η) / Δv`
  (computed piecewise per span using outward-rounded interval arithmetic on
  `interval_grid` when driving Krawczyk or Polar Exclusion; second derivatives
  are ALWAYS bounded piecewise across `C¹` seams where `∂²S` may jump).

### 4.3 Layer 3: Multi-Loop `LeafFace` & Decoupled `CarrierId`

Additive extension to `vendor/truck/truck-shapeops/src/boolean/nary.rs`:

```rust
#[derive(Clone, Debug, PartialEq)]
pub struct LeafFace {
    /// Outer boundary loop (CCW in face orientation): vertex indices.
    loop_: Vec<usize>,
    /// Carrier class of each outer loop edge.
    carriers: Vec<CarrierClass>,
    /// Interior hole loops (CW relative to outer, pairwise disjoint,
    /// strictly inside outer). Empty for simply-connected faces.
    holes: Vec<Vec<usize>>,
    /// Carrier class of each hole edge (parallel to `holes`).
    hole_carriers: Vec<Vec<CarrierClass>>,
    /// Authored rational net (retained for backward compatibility during M1–M2;
    /// superseded by `carrier_id` pointing into `LeafBoundary::carriers` in M2–M3).
    net: Option<RationalNet>,
    /// Reference to the shared Layer-1 authoritative carrier, when present.
    carrier_id: Option<CarrierId>,
    /// Global carrier UV polygons for `holes` (parallel to `holes`; outer UV
    /// remains on `net.loop_uv()` or `outer_uv`).
    hole_uvs: Vec<Vec<[f64; 2]>>,
}
```

**Accessor safety rule (no silent hole dropping):** Callers must never silently
ignore `holes`. Provide explicit `outer_loop()`, `holes()`, `all_loops()`, and
`single_loop() -> Option<&[usize]>` (returning `None` whenever `!holes.is_empty()`),
and audit every remaining `loop_()` consumer across `truck-shapeops` and
`truck123d` so every site either handles `all_loops()` / `triangulate_face` or
explicitly gates on `holes.is_empty()`.

And on `LeafBoundary`:
- `carriers: Vec<SplineCarrier>` (empty for purely analytic/planar leaves — zero
  overhead on box/cylinder/lathe leaves like `falcon_heavy`).
- `carrier_groups: Vec<Option<CarrierId>>` (used already in M1 to tag single-span
  loft faces belonging to the same smooth source loft strip so the M1 quotient
  pass knows which seams are virtual!).

---

## 5. Virtual Computational Boundaries & Seam Taxonomy

Every curve/boundary segment in a carrier's parameter space carries an explicit
semantic classification — never inferred from whether a knot exists:

| Boundary Kind | Definition | May Split SSI Trace Numerically? | Creates Output B-rep Edge/Vertex? | Can Flip Boolean Material Side? |
|---|---|---|---|---|
| **`PhysicalBoundary`** | Authoritative outer trim loop or inner hole loop of a `LeafFace`. | Yes (terminates arc at `SeedId`) | **Yes** | **Yes** |
| **`VirtualKnotSeam`** | Interior knot line (`u = u_i` or `v = v_j`) with `GeometricRegularity::SmoothG1` and `BoundaryProvenance::VirtualComputationalSeam` (regardless of redundant knot multiplicity!). | Internal span handoff only | **NEVER** | **NEVER** |
| **`GeometricDiscontinuity`** | Interior knot line with genuine `GeometricRegularity::CreaseC0` (verified tangent/normal jump, never inferred from knot multiplicity alone) or authored profile break (`PhysicalBoundary`). | Yes | **Yes** (physical feature edge) | Only if also an intersection |
| **`PeriodicChartSeam`** | Chart identification boundary on a periodic carrier (`u_min ~ u_max`). | Yes (deck shift `δ ∈ Z^r` via `quotient.rs`) | **NEVER** (unless physical) | **NEVER** |
| **`ParametricSingularity`** | Degenerate boundary where `‖S_u × S_v‖ = 0` (pole / collapsed loft tip). | Special pole guard | Vertex/collapsed edge per source topology | N/A |

### Core Algebraic Property of `VirtualKnotSeam`

Because adjacent spans `(iu - 1, iv)` and `(iu, iv)` are exact Bézier
extractions of the **same** B-spline control net across a `C^k` (`k >= 1`) knot
`u = u_i`:
1. The left patch at `ξ = 1` and right patch at `ξ = 0` represent the **exact
   same rational curve** `C(v) = S(u_i, v)` and the **exact same tangent plane**
   along it (differing numerically only by certified extraction rounding
   `<= ROUNDING_PAD`).
2. Therefore, crossing `u = u_i` **never** requires approximate geometric sewing,
   distance snapping, or minting a second identity authority. Both sides evaluate
   the same global parameter `(u_i, v)`.

---

## 6. Certified Carrier-Level SSI & Continuity Across Virtual Seams

For two carriers `S` (on leaf `A`) and `T` (on leaf `B`), the authoritative
intersection set is:

$$Z_{S,T} = \{(u, v, s, t) \in D_S \times D_T \mid F(u, v, s, t) = S(u, v) - T(s, t) = 0\}.$$

### 6.1 Hierarchical Coupled Traversal (R2 → R3)

1. Traverse `S.span_bvh` × `T.span_bvh` simultaneously.
2. Prune any `(node_S, node_T)` pair whose outward-rounded AABBs are disjoint OR
   whose `FaceSlab`s are strictly separated (`faces_slab_disjoint`).
3. Surviving leaf pairs `P = (iu, iv) × (js, jt)` form the **active span-pair
   graph** `G_active`, where two active pairs are adjacent if they share a
   virtual knot seam on `S` or `T`.
4. All local numerical predicates (Bernstein hull exclusion, interval Jacobian,
   Krawczyk isolation, normal-cone transversality, Polar Exclusion) execute on
   individual active pairs `P` in normalized `[0,1]⁴` coordinates via existing
   `RationalPatch` and `krawczyk::<N>`.

### 6.2 Unified Cross-Span Regular SSI & Separator Fallback (Collapsing Cases A–E)

Under the 2026-11-27 architecture revision, the five previously separate
virtual-seam special cases (**A** transverse crossing, **B** seam grazing,
**C** 4-span / 8-cell grid corner, **D** nearby branches on a seam, and **E**
coincident curve along a virtual seam) **collapse into one unified cross-span
regular continuation mechanism** operating directly on global carrier coordinates
`(u, v, s, t)` via `CrossSpanJet1`:

1. **Float/Graded Hot Path (M3b-1 — Build First):** `SharedSurface::MultiSpanBezier`
   evaluates `(S, Su, Sv, Suu, Suv, Svv)` smoothly across every smooth virtual
   knot line in global `UvDomain`. `float_march::march_intersection` and
   `float_trace::trace_operands` therefore march continuously across virtual
   seams, seam grazings, and grid corners without terminating or splitting the
   `TraceArc`, minting zero virtual `SeedId`s.
2. **Certified Regular Continuation Across Virtual Seams (M3b-2 — Certify as Coverage):**
   - **Parameterized Krawczyk (`krawczyk_param`, ~50 LOC in `truck-evidence/src/num/krawczyk.rs`):**
     For a free continuation axis $\lambda \in I$ and dependent 3-vector $x \in X$
     with affine predictor $x_c(\lambda) = x_0 + \tau_x(\lambda - \lambda_0)$,
     certifies $K(X, I) \subset \operatorname{int}(X)$ and
     $\|I - C[D_x F](X, I)\|_\infty \le q < 1$ over `CrossSpanJet1`, establishing
     a unique continuous root graph $\gamma(\lambda)$ directly across one or
     more `C¹+` virtual seams (including grazing seams and 2D/4D knot corners!)
     by piecewise contraction (P3).
   - **Single-Authority `SeamEventLedger` Separator Fallback (P4):** Used **only**
     when a split is genuinely required — adaptive subdivision boundaries,
     physical boundaries, or strong parametric speed-jump `G¹` seams where
     $S_u(u_i^+) = \lambda S_u(u_i^-)$ prevents a single constant preconditioner
     $C$ from contracting on both sides. Each separator root is solved **once**
     via `Q = (F, H)` (`krawczyk::<3>`) into a single `SeamEventId` and glued
     only with certified uniqueness and opposite approach sign
     $\operatorname{sgn}(\nabla H \cdot \tau_{\text{in}}) = -\operatorname{sgn}(\nabla H \cdot \tau_{\text{out}})$.
3. **Recursive Completeness Tree & Residual `PolarSystem4` (P5):**
   Instead of a separate global 4D residual Boolean engine, `arrangement::partition`
   builds a structural `RegionProof` tree (`Empty`, `Arc { arc_id, witness }`,
   `CoveredByTube { arc_id }`, `Split { children }`, `Exceptional`, `Unresolved`):
   - `CoveredByTube` certifies *completeness only* (no undiscovered branches in
     leaf $L \subset N$); it never claims single-arc leaf topology without
     explicit clipping (preventing re-entering-arc bugs, N9).
   - `truck_certified::construct::bie::closure::PolarSystem4` (Theorem E) is
     invoked **only** on unresolved residual cells (and strictly span-locally
     where seams are `C¹`-only, since $D^2 F$ may jump across `C¹` seams, N5).
4. **Carrier-Level Arrangements, Triple Events & R4/R5 Reuse (M3c, P6–P9):**
   - **P6 Projection Inheritance:** When the opposite carrier has a certified
     `InjectivityCert` (and `DeckRank::Rank0`), the projected curve $\pi_S|_Z$ is
     automatically an embedding without per-curve self-intersection proofs.
   - **Coupled 6×6 Triple-Carrier Events:** Unresolved 3-carrier intersections
     use `krawczyk::<6>` directly on $(S(u,v) - T(s,t),\, S(u,v) - R(a,b)) = 0$
     to emit one canonical `EventId` shared across all three faces.
   - **Corridor Disjointness → `PlanarDcel`:** Reuse `face_arrangement::PlanarDcel`
     + `attach_holes` with a `CorridorDisjoint` witness over `trace_tube` bounds
     (honestly graded because `truck-evidence/src/fid/isotopy.rs` bridge lemmas
     remain OPEN).
   - **R4 / R5 Reuse:** Emit `TransitionKind::{TransverseFlip(sign), CoincidentBoundary, UnresolvedContact}`
     directly into existing `nclassify.rs`, and keep existing `select.rs` unchanged.

### 6.3 Remaining Intrinsic Cases (F–H) & Coincident Seam Ownership

| Case | Scenario | Exact Rule & Proof Obligation | Reuse Target |
|---|---|---|---|
| **A–D (Collapsed)** | Transverse crossing, grazing, 4-/8-span grid corner, nearby parallel branches across virtual seams. | Handled uniformly by cross-span regular continuation (`CrossSpanJet1` + `krawczyk_param` with affine predictor); automatic fallback to single-authority `SeamEventLedger` (P4) only on speed-jump `G¹` seams or adaptive separators. Nearby branches separate naturally via disjoint Krawczyk contraction neighborhoods (N7). | `CrossSpanJet1`, `krawczyk_param`, `SeamEventLedger`, `float_march` |
| **E. Coincident curve along a virtual seam** | An intersection curve runs *along* `u = u_i` for a positive interval `[v_a, v_b]`. | Cross-span continuation tracks the curve once in global `(u, v)` without duplicating across spans; sampled residual coincidence carries **only** `FloatDecided` / `Snapped` grade (never promoted to `Certified`). | `identity_table::SharedEdgeStretch`, `incidence.rs` |
| **F. Closed interior loops** | An intersection component is a closed loop strictly inside `D_S × D_T` (may stay in 1 span or straddle 2–4 spans). | Handled via `RegionProof` recursive completeness (P5): `PolarSystem4` (Theorem E) excludes undiscovered *regular* closed components on residual cells (span-locally across `C¹` seams) after open-branch tubes are accounted for. On `FloatDecided` paths: span-local normal-cone test + interior seeding, followed by continuous cross-span marching until closure (`closed = true`). | **`truck_certified::construct::bie::closure::PolarSystem4`**, `RegionProof` |
| **G. Parametric singularities (poles)** | `‖S_u × S_v‖ = 0` on a collapsed boundary (e.g., dome apex, pinched loft tip). | Explicitly tagged `ParametricSingularity` at carrier construction (checked via control-row collapse). Never treated as a virtual seam; guarded by existing pole exclusion / `cap_chart` / typed refusal if an SSI branch enters a singular neighborhood. | `cap_chart.rs`, `RefusalKind` |
| **H. Periodic chart seams** | Closed periodic carrier (`u_min` identified with `u_max`, e.g., closed loft tube or periodic NURBS). | Tagged `PeriodicChartSeam` with `DeckRank::Rank1` (or `Rank2`). Marching across `u_max` applies integer deck displacement `δ = +1` (continuing at `u_min` with updated `CertifiedDeckLabel`), without modulo-wrapping coordinates. Noncontractible loops on a periodic carrier use `quotient.rs` + `rank1_annulus.rs` directly (M4). | **`truck_certified::formal::{quotient, rank1_annulus}`** |

---

## 7. Parameter Conditioning, Trimming & Multiply-Connected Faces

### 7.1 Dual-Coordinate Discipline (Global Identity, Span-Local Numerics)

Multi-span splines exported by CAD kernels frequently have wildly non-uniform
knot spacing (e.g. `Δu = 1e-4` on a fillet blend adjacent to `Δu = 1.0` on a
body panel).

- **Authoritative Layer-1 / Layer-3 coordinates:** Every trim vertex,
  `Realization::uv`, `TraceArc` sample, and 2D arrangement vertex is stored in
  **global carrier parameter space** `(u, v) ∈ [u_min, u_max] × [v_min, v_max]`.
  Where the carrier parameterization is injective, this gives a single canonical
  coordinate per point without seam jumps; singularities, folds, and periodic
  seams require explicit multi-preimage or `CertifiedDeckLabel` handling.
- **Layer-2 numerical coordinates:** Every Bernstein evaluation, derivative
  hull, de Casteljau restriction, and Krawczyk/Newton iteration runs in
  **span-local `[0, 1]²`** with coordinates shifted by the span control-net
  origin (`FastSurface::Bezier` already uses this origin-shift technique at
  `fast_surface.rs:87-88`!). This improves numerical conditioning on narrow
  spans (though it cannot by itself eliminate cancellation from near-singular
  Jacobians, extreme rational weights, or nearly tangential surfaces).

### 7.2 Multiply-Connected Faces (`outer` + `holes`)

Once interior knot seams disappear, a single smooth carrier (e.g., a canopy
panel with a mounting boss cutout or intake hole) naturally yields a face with
**1 outer loop and `h >= 1` interior holes** (or multiple disconnected retained
faces sharing the same `CarrierId`).

Required end-to-end changes (all landed in **M1**, reused unchanged by M2–M4):

1. **`nary.rs` (`LeafFace`):** Add `holes: Vec<Vec<usize>>`,
   `hole_carriers: Vec<Vec<CarrierClass>>`, `hole_uvs: Vec<Vec<[f64; 2]>>`.
   Provide unambiguous `outer_loop()`, `holes()`, `all_loops()`, and
   `single_loop() -> Option<&[usize]>` (returning `None` when holes are present)
   and audit every existing `loop_()` reader so no caller can silently ignore
   holes.
2. **`float_cover.rs` (`FaceTrim`):** Extend `FaceTrim { polygon: Vec<[f64; 2]>,
   holes: Vec<Vec<[f64; 2]>> }`. Update `FaceTrim::side` / `contains_strict` /
   `contains_closed` so a point is `Inside` iff it is strictly inside `polygon`
   AND strictly outside every loop in `holes`, and `Boundary` iff it lies on any
   outer or hole side.
3. **`face_arrangement.rs`:** `DcelFace` **already** carries
   `pub holes: Vec<Vec<usize>>` populated by `attach_holes` (`L3281`). Lift
   `DcelFace::holes` directly into `FragmentGeometry` (`loops()[0]` = outer,
   `loops()[1..]` = holes) instead of dropping or detaching them.
4. **`nassemble.rs` (`L388`):** Stop looping `for loop_ in geometry.loops()` to
   create one `LeafFace` per loop! Instead, emit **one** `LeafFace` with
   `loop_ = mapped_loops[0]` and `holes = mapped_loops[1..]`. Update
   `homology_passes` and `realize_single_leaf` to iterate `all_loops()`. Note:
   `gates::homology::mod2_homology` **already** handles multi-wire faces via
   deterministic virtual cross-cuts (`homology.rs:253–274`).
5. **`cert_check.rs` (`L1970`):** Relax `clipped.cell.loops().len() != 1` to
   verify `loops[0]` against `face.cycle` and `loops[1..]` against `face.holes`
   in canonical order.
6. **Triangulation (`nassemble::triangulate_face` & `truck123d/src/observe/mesh.rs`):**
   Replace single-loop ear-clipping on multi-loop faces with Constrained
   Delaunay Triangulation (`spade`, already vendored in `truck-certified`),
   validating every emitted 2D polygonal triangulation with the exact `chi = 1 - h`
   and boundary-edge-equality battery from
   `truck-certified/src/formal/planar_holes.rs` (`final_validity_with_holes`).
   Note: CDT boundary equality certifies the **polygonal trim mesh** only; 3D
   curved-surface trimming and chordal tessellation error require separate
   validation.

---

## 8. Certified Seam Elimination (Face-Patch Transaction)

Whether executed as a **post-R5 / pre-R6 quotient transaction (M1)** or directly
prevented upstream during **native carrier arrangement (M3)**, eliminating a
virtual seam edge `e` shared between retained fragments `F_1, F_2` is
implemented as a **Certified Face-Patch Transaction** rather than an ad-hoc
Euler-check rewrite.

### Transaction Preconditions & Invariants

1. **Carrier Identity & Orientation:** `F_1` and `F_2` lie on the **same**
   authoritative `(source_leaf, carrier_id)` with identical surface orientation
   (`flipped_1 == flipped_2`) and identical R4/R5 material side signature.
2. **Computational-Only Removal:** Every removed half-edge pair `(u -> v, v -> u)`
   on `e` has `BoundaryProvenance::VirtualComputationalSeam` and
   `GeometricRegularity::SmoothG1` (never a `Trace` intersection curve, never a
   genuine `CreaseC0`, never a physical profile boundary). Every removed
   interior vertex on `e` has degree 2 in the merged boundary graph and is
   incident to no external/other-carrier face.
3. **External Boundary Preservation:** The multiset of surviving directed
   boundary edges equals the exact symmetric cancellation of opposite virtual
   seam half-edges across the merged fragments (modulo valid edge coalescence).
4. **Retained Region & Embedded Topology Preservation:** The union of the
   retained parameter/geometric regions is unchanged (no area gain/loss, no hole
   swallowed or invented). Walking surviving directed edges yields simple cycles
   where every resulting connected face component has one outer cycle strictly
   containing all its inner hole cycles (holes pairwise disjoint, mutually
   exterior, opposite orientation to outer).
5. **Local Manifoldness & Exact Euler Accounting:**
   - Vertex links and edge incidence remain locally manifold (`uses == 2`,
     `fwd == 1`, `bwd == 1` across the shell; no pinched non-manifold vertex fans
     created).
   - **Case 1 (`F_1 != F_2`, open chain of `k` virtual edges between distinct faces):**
     `ΔF = -1`, `ΔE = -k`, `ΔV = -(k - 1)`, `Δh = 0` → `Δχ_shell = 0`.
   - **Case 2 (`F_1 == F_2`, open chain of `k` virtual edges closing around a hole):**
     `ΔF = 0`, `ΔE = -k`, `ΔV = -(k - 1)`, `Δh_face = +1`. The individual face's
     Euler characteristic `χ_face = 1 - h_face` **decreases by 1**, while the
     closed shell's Euler characteristic `χ_shell = V - E + Σ_f (1 - h_f)` is
     preserved: `Δχ_shell = -(k - 1) - (-k) + (-1) = 0`.
6. **Independent Postconditions:** After the transaction commits, shell-wide
   `LeafBoundary::audit` (closed manifold orientation) and `mod2_homology` /
   `chi_homology_gate` run as independent verification checks (never as
   substitutes for the local transaction invariants above).

**Why M1 builds the Quotient Pass first:** Implementing Certified Seam
Elimination right after R5 on carrier-tagged single-span lofts exercises the
**entire** Layer-3 multi-loop stack (`LeafFace::holes`, `nassemble`,
`cert_check`, `mod2_homology`, `spade` CDT tessellation, and the metamorphic
partition-independence test) in ~1 week *without* changing a single line of R2
or R3! Once M1 is rock-solid on all 828 corpus rows, M3 moves the same
invariants upstream into R1/R2/R3 for the 3–5× runtime speedup.

---

## 9. Spatial Acceleration, Thin-Shell Exclusion & Knot Management

### 9.1 `FastSurface::MultiSpanBezier` (Eliminating the 50×50 `General` Fallback)

Currently (`fast_surface.rs:85–96`), only single-span degree `<= 3×3` patches
get the fast stack-allocated Bernstein path (`BEZIER_PRESEARCH_DIV = 12`); any
multi-span NURBS falls back to `SurfaceKind::General`, which runs `truck-geometry`'s
generic 50×50 grid search with heap allocations per call.

In **M2**, add `SurfaceKind::MultiSpanBezier { index: Arc<SpanIndex> }`:
- **Point evaluation / derivatives `(S, Su, Sv, Suu, Suv, Svv)`:** O(log nu + log nv)
  binary search on `u_knots`/`v_knots` to locate `(iu, iv)`, then zero-allocation
  stack Bernstein evaluation on `span.fast_bezier` (for `du, dv <= 3`), scaled
  by `1/Δu`, `1/Δv` for derivatives.
- **Nearest-parameter projection (`search_nearest_parameter`):** Priority-queue
  branch-and-bound over `SpanIndex`'s Span-BVH using exact AABB lower-bound
  distance. Early termination is allowed **only when** the minimum remaining
  AABB lower-bound distance in the queue exceeds the best verified surface-point
  upper-bound distance (guarantees exact global optimum across all spans).

### 9.2 Thin-Shell & Offset Exclusion

Nested thin-wall shells (`hypercar/body` outer skin vs. inner skin offset by a
few mm) currently generate thousands of false-positive AABB overlaps.

1. **Hierarchical `FaceSlab` OBB Culling (M2):** Every internal and leaf node of
   `SpanIndex`'s Span-BVH stores a conservative `FaceSlab` (reusing `nary.rs`'s
   exact positive-weight slab construction). Two nested curved shells whose
   spans are roughly parallel and separated by `d > 0` are rejected at the BVH
   node level before any Newton root-solving or Bernstein subdivision begins.
2. **Exact Distance Lower Bound via `FaceEncloser`:** When a carrier pair has
   known offset provenance (or survives slab culling only due to curvature over
   a wide subtree), descending 1–2 BVH levels narrows each span's slab thickness
   quadratically (`O(h²)` for smooth `C²` surfaces), proving disjointness with
   certified outward-rounded bounds — never an uncertified heuristic gap.

### 9.3 Knot Removal Policy (Explicitly Deferred & Gated)

Lossless knot removal (removing redundant zero-jump knots introduced by upstream
CAD exporters) is **strictly out of scope** for M0–M4. Input geometry must
remain bit-identical to the recorded NURBS. Any future knot-removal
optimization must live in a separate opt-in pre-pass gated by an exact
control-net residual certificate (`= 0` within rounding) and zero census diffs.

---

## 10. Formal Invariants Checklist (I-1 to I-10)

Every milestone PR/commit must uphold all ten invariants:

- **I-1 Partition Independence:** Arbitrary redundant knot insertion on any
  multi-span carrier produces identical authoritative output topology (same face,
  edge, vertex, hole counts, Euler characteristic, and volume within `1e-12`).
- **I-2 Certified Extraction Enclosure:** Every `ComputationalSpan` carries a
  fast floating-point control net plus a lazily constructed interval-enclosed
  control net (`P_exact ∈ [P]`) via outward-rounded Böhm extraction; zero
  refitting or resampling.
- **I-3 Graded Honesty:** Every decision carries an honest `P2Grade`
  (`Certified`, `Snapped`, `FloatDecided`); no float check is labeled
  `Certified`.
- **I-4 Single Identity Authority:** `IdentityTable` and `SeamEventLedger`
  remain the sole authorities for point and seam-crossing identity; virtual seam
  crossings never mint duplicate point classes or B-rep vertices.
- **I-5 Zero Artificial Topology:** No `VirtualKnotSeam` (including redundant
  multiplicity-`p` knots on a smooth spline!) appears as a B-rep edge or vertex
  in any assembled `Realized` solid.
- **I-6 Multi-Loop Topological Soundness:** Every emitted `LeafFace` satisfies
  disjoint simple boundary loops, strict containment of every hole inside
  `outer`, mutual exteriority of holes, exact `χ_face = 1 - h` and `Δχ_shell = 0`
  accounting, local vertex/edge manifoldness, and closed-shell `mod2_homology`.
- **I-7 Span-Local Conditioning:** All Bernstein hull, piecewise derivative, and
  Krawczyk solves execute on span-local `[0, 1]²` coordinates (with origin
  shift), never raw global knot intervals.
- **I-8 Global Component Completeness:** Whenever certified completeness is
  claimed on a carrier pair, it is backed by the Global Intersection-Component
  Ledger (empty regions, `SeamEventLedger`, continuation tubes, `PolarSystem4`
  for regular interior loops, and explicit residual-domain accounting).
- **I-9 Determinism:** Canonical ordering of `CarrierId`, `(iu, iv)` spans,
  virtual handoffs, `holes`, and CDT triangles yields bit-identical output
  across runs and thread counts.
- **I-10 Oracle Independence:** `truck123d/src/atlas/` is never imported by
  `truck-shapeops` or `truck123d/src/realize/`.

---

## 11. Phased Implementation Plan (Milestones M0–M4)

Guided by the owner's **"Build first, certify as coverage"** directive
(`AGENTS.md`): each milestone lands a complete, tested vertical slice measurable
on the 828-row production corpus, with zero multi-week dark periods.

### Milestone M0 — Real-Geometry Fixtures & Metamorphic Harness (~1–2 days)
- **Scope:** `truck123d/tests/`, `truck-shapeops/tests/` (test-only; zero
  production behavior change).
- **Deliverables:**
  1. Dump real multi-span loft pairs from `f1/monocoque` (canopy × cockpit
     cutter) and `hypercar/body` (outer skin × inner skin × panel box) as
     deterministic `cargo test` fixtures.
  2. Build the **Metamorphic Partition-Independence Harness**: helper
     `refine_carrier_knots(net, extra_knots)` using exact `BSplineCurve::add_knot`
     (Böhm's algorithm) that runs any Boolean fixture under 3 distinct knot
     partitions (original, 2× uniform refinement, skewed `1:100` refinement) and
     asserts I-1 (identical face/edge/vertex/hole counts, `mod2_homology`, and
     volume).
  3. Record the post-`perf32` 3-corpus timing & face-count baseline (`B0`) in
     `loop/STATE.md`.
- **Exit gate:** Fixtures run in `< 1 s` under `cargo test --profile quick`;
  metamorphic harness explicitly demonstrates the *current* failure mode (face
  count scales linearly with inserted knots) as the red baseline test.

### Milestone M1 — Multi-Loop `LeafFace::holes` + `spade` CDT + Post-R5 Virtual-Seam Quotient (~1 week)
*Smallest viable vertical slice proving Layer-3 multi-loop topology end-to-end.*
- **Scope:** `nary.rs`, `float_cover.rs` (`FaceTrim`), `nassemble.rs`,
  `cert_check.rs`, `truck123d/src/realize/leaf/loft.rs` (tagging only),
  `truck123d/src/observe/mesh.rs` (CDT triangulation), plus a new
  `truck-shapeops/src/boolean/seam_quotient.rs`.
- **Deliverables:**
  1. Extend `LeafFace` and `FaceTrim` with first-class `holes`.
  2. Wire `DcelFace::holes` through `nassemble.rs` (stop flattening loops) and
     update `cert_check.rs`.
  3. Add multi-loop `spade` CDT triangulation validated by `chi = 1 - h`
     (reusing/extracting from `truck-certified/src/formal/planar_holes.rs`).
  4. Tag smooth single-span loft faces in `loft.rs` with their shared
     `CarrierId` (`LeafBoundary::carrier_groups`) without changing R1 face
     splitting yet.
  5. Implement `seam_quotient.rs` enforcing the 5 preconditions of §8 between R5
     and R6 (guarded by `LOOK_NO_SEAM_QUOTIENT=1` rollback switch during rollout).
- **Exit gate:**
  - Full 828-row corpus: `0` outcome regressions, `0` volume diffs (`<= 1e-10`),
    `0` homology failures; canopy/body output face counts drop dramatically.
  - GPU smoke test passes with zero visual regressions on rendered lofted models.
  - Metamorphic harness passes on output face/edge/vertex/hole topology!

### Milestone M2 — Layer-1 `SplineCarrier` + Lazy Support-Hull Span-BVH + `FastSurface::MultiSpanBezier` (**LANDED**)
*Builds the Layer-1 / Layer-2 geometric & spatial substrate (including §7/§10/§11
refinements) without yet changing R1 loft emission.*
- **Scope:** New `carrier_spline.rs`, `enclosure.rs`, `fast_surface.rs`,
  `carrier_bspline.rs`, `plane_overlay.rs` (`eval_net`), `carrier.rs`,
  `nary.rs`, `contact.rs`.
- **Deliverables:**
  1. `SplineCarrier`, lazy B-spline local support-hull `SpanIndex` (zero eager
     Bézier extraction; lazy per-span `OnceLock` for both `ExtractedFpSpan` and
     outward-rounded `IntervalGrid`), adaptive homogeneous de Casteljau slab
     halving for thin offset shells (Case #15), `CrossSpanJet1` (§10),
     span-scoped `SpanIntervalJet`, `NaturalBoundary` (§5), and
     `InjectivityCert` (§7.1–7.2).
  2. `SurfaceKind::MultiSpanBezier` in `fast_surface.rs` with BVH-accelerated
     exact branch-and-bound `search_nearest_parameter` and stack Bernstein
     evaluation (`du, dv <= 3`).
  3. Generalized `plane_overlay::eval_net`, `carrier::face_carrier`, and
     `carrier_bspline::seam_span_patches` for multi-span `RationalNet`s.
  4. Lazy `BoundaryCache::span_indices` + `faces_span_bvh_disjoint` pair culling
     in `contact.rs`.
- **Exit gate:**
  - 9/9 `carrier_spline` unit tests (lazy 0-extraction pruning, cross-span
    corner jet, positive & negative N6 injectivity certs, skewed `1e-4 : 1`
    knots, high-degree `5×4` rational NURBS Case #16, exact analytical cylinder
    oracle, seam regularity vs multiplicity + `C¹` piecewise `D²`, Case #15 thin
    `0.01 mm` offset shells, BVH global `nearest_uv`), `fast_surface`,
    `float_cover`, `nassemble`, M0/M1/G2 tests, and real-row census `0` diffs.

### Milestone M3 — Native Multi-Span Lofts (R1) + Unified Cross-Span SSI & Carrier Arrangements (R2–R4)
*Structured strictly as independently testable vertical slices under **"Build
first, certify as coverage"** (~1,400 new prod LOC total vs ~3,500+ in the
pre-revision 5-seam-algorithm design).*
- **Scope:** `loft.rs`, `truck-evidence/src/num/krawczyk.rs` (+~50 LOC
  `krawczyk_param`), new `truck-shapeops/src/boolean/carrier_ssi.rs`,
  `contact.rs`, `float_trace.rs`, `float_march.rs`, `identity_table.rs`,
  `realization.rs`, `incidence.rs`, `float_cover/`, `face_arrangement.rs`,
  `arrangement.rs`, `nclassify.rs`.
- **Deliverables:**
  1. **M3a — Native Multi-Span Lofts (`loft.rs`, gated by `LOOK_NO_MULTISPAN_CARRIERS=1`):**
     Emit **one** multi-span `RationalNet` + `LeafFace` per smooth `G¹` loft
     strip (splitting only at genuine `CreaseC0` creases or authored profile
     vertices, never at interior knot lines or sample points), tagging exact
     `NaturalBoundary` provenance and computing non-blocking `InjectivityCert`.
  2. **M3b-1 — Cross-Span Float/Graded Parity & 828-Row Corpus:**
     Run continuous global-UV cross-span marching (`SharedSurface::MultiSpanBezier`
     + `UvDomain`) across virtual seams, fixing any multi-span edge cases in
     `float_trace.rs`, `incidence.rs`, `float_cover/`, `face_arrangement.rs`,
     and `membership.rs`. Flip `LOOK_NO_MULTISPAN_CARRIERS` to opt-out once
     828/828 rows pass with `0` outcome/volume regressions.
  3. **M3b-2 — Unified Certified Regular SSI & Residual Polar Completeness (`carrier_ssi.rs`):**
     Add `ParamKrawczykSystem` / `krawczyk_param` (with affine predictor
     centering $x_c(\lambda)$), `ArcWitness`, `RegionProof` recursive
     completeness tree, `SeamEventLedger` separator fallback for adaptive splits
     and speed-jump `G¹` seams, and residual span-local `PolarSystem4`
     exclusion, verified against minimal analytical SSI fixtures and negative
     tests N1–N9, N11–N12.
  4. **M3c — Carrier-Level Arrangements, P6 Inheritance, Coupled 6×6 Triples & R4 Transitions:**
     - Inherit projected curve simplicity from opposite carrier's `InjectivityCert` (P6).
     - Wire coupled 6×6 `krawczyk::<6>` (`certify_triple_carrier_root`) for
       triple-carrier events into `arc_crossings` / `weld_triple_points`.
     - Add pairwise `CorridorDisjoint` check over `arrangement::trace_tube`
       feeding `PlanarDcel` (honestly graded while `fid/isotopy.rs` bridge
       lemmas remain OPEN; N10).
     - Emit `TransitionKind::TransverseFlip` into `nclassify.rs` (P8, N11, N13);
       reuse `select.rs` (P9) unchanged.
- **Exit gate:**
  - All 828 corpus rows pass (`0` outcome/volume regressions).
  - Metamorphic partition-independence test passes across R1→R8 with **zero**
    dependency on M1's post-R5 merge for native multi-span lofts.
  - All negative-certification tests N1–N13 pass.
  - Release benchmark `B3` shows targeted 3–5× speedup on loft-heavy rows
    (`f1/monocoque`, `f1/pillar_structure`, `hypercar/body`) with zero
    regression on analytic/box rows (`falcon_heavy`, `f1/corner_fl`).

### Milestone M4 — Periodic Seams, Singularities & Full Adversarial Certification
- **Scope:** `carrier_spline.rs`, `float_trace.rs`, `face_arrangement.rs`,
  `truck-certified/src/formal/{quotient, rank1_annulus}.rs` integration, full
  adversarial suite.
- **Deliverables:**
  1. Periodic spline carriers (`DeckRank::Rank1` / `Rank2`) using
     `DeckContext`, `CertifiedDeckLabel`, `DeckSignature`, and
     `rank1_annulus.rs` (Case H) without modulo-wrapping coordinates.
  2. Explicit `ParametricSingularity` handling for collapsed loft tips / poles
     (Case G).
  3. Complete 19-case adversarial suite (§13) + N1–N13 negative matrix (§13.1)
     green.
  4. Final 4-configuration release benchmark report & `loop/STATE.md` closeout.

### Explicitly Deferred Optimizations (Post-M4 / M5)
- **Full Rossignac–Voelcker Active Zones ($\Delta_i b(w)$):** Deferred (`roi.rs::implied_vars` already captures ~90% of pruning).
- **Gale–Nikaidô P-matrix global univalence:** Deferred (add only if §7.1 contraction + §7.2 monotone loft + `graphdisk` miss production lofts).
- **Alternative `ArcWitness::MonotoneBoundary` (no-loop + exact 2-root boundary count):** Deferred / optional fallback only if `krawczyk_param` stalls on wide low-curvature cells.
- **Lossless knot removal:** Explicitly out of scope (§9.3).

---

## 12. Complexity Analysis & Benchmark Protocol

### 12.1 Asymptotic Impact (Smooth Carrier with `M` Surfaces × `K` Spans Each)

| Pipeline Stage | Current (`F = M·K` faces) | Target (`M` multi-span carriers) | Expected Speedup on Lofts (`K ≈ 5–18`) |
|---|---|---|---|
| R1 Leaf build & check | `O(M·K)` faces, `O(M·K)` corner/probe checks | `O(M)` faces, `O(M·K)` cached Bézier extraction once | 2–4× |
| R2 Broadphase (`nary_contact`) | `O(M² K²)` face pairs (or BVH over `M·K` leaves) | `O(M²)` carrier pairs + hierarchical Span-BVH (`FaceSlab`) culling | **3–10×** (huge on nested skins) |
| R3 Seeding & Marching (`float_trace`) | Seeds on every interior knot edge; restarts march every span | Physical-boundary seeds only; continuous cross-span march | **3–6×** |
| R3 Arrangement (`float_cover`, `face_arrangement`) | `M·K` separate 2D arrangements & DCELs | `M` carrier-level arrangements | **4–8×** |
| R4 Classification (`nary_classify`) | `O(M·K)` fragment graph nodes + ray casts | `O(M)` fragment nodes (fewer connected components) | **3–5×** |
| R5/R6 Select & Assemble | `O(M·K)` welds & homology edges | `O(M)` faces, `O(M)` physical edges | **3–5×** |
| R8 Tessellate (`mesh.rs`) | Forced triangulation vertices along every knot line | Smooth CDT over physical trims only | 1.5–3× + cleaner meshes |

### 12.2 Authoritative 4-Configuration Benchmark Protocol

All published numbers must be collected from `target/release/` (`lto="thin"`,
`codegen-units=1`, never `target/quick/`), recording hardware fingerprint from
`look doctor --json`, at both **4 threads** and **1 thread**, compared against
OCCT in-process on all 3 corpora (F1 27 rows, Hypercar 13 rows, Falcon Heavy 14
rows) plus full 828-row correctness verification:

- **`B0` (Baseline):** Post-`perf31` single-span lofts (`75.88 s` 4t / `127.25 s`
  1t across 53 matched 3-corpus rows vs OCCT `494.23 s`; recorded in `STATE.md`).
- **`B1` (M1):** Single-span R1–R5 + multi-loop `LeafFace::holes` + post-R5
  Certified Seam Quotient (measures output topology reduction & CDT cost).
- **`B2` (M2):** `B1` + Layer-1 `SplineCarrier` Span-BVH + `FaceSlab` culling +
  `FastSurface::MultiSpanBezier` (measures pure spatial/evaluator speedup).
- **`B3` (M3):** Native multi-span lofts + cross-span SSI + carrier-level
  arrangement (measures full architectural speedup).

Track per row: wall time (1t & 4t), peak RSS, R1–R8 stage breakdown, input face
count, active span-pair count, output face/edge/vertex/hole counts, `vol_rel` vs
OCCT, and grade distribution (`Certified` / `Snapped` / `FloatDecided`).

### 12.3 Lightweight Witness Instrumentation Counters

Reusing `truck_shapeops::boolean::witness::event` (zero hot-path overhead when
observer inactive):
- **M2 lazy representation:** `m2.span_fp_extracted`, `m2.span_iv_extracted`,
  `m2.bvh_support_pruned`, `m2.bvh_slab_pruned`.
- **M3a authoring:** `m3.carriers_emitted`, `m3.natural_boundary_edges`,
  `m3.injectivity_certified`.
- **M3b–M3c SSI & arrangements:** `m3.cross_span_arcs`,
  `m3.seam_splits_fallback`, `m3.krawczyk_param_ok`, `m3.polar_residual_calls`,
  `m3.triple_6x6_certified`, `m3.corridor_disjoint_ok`,
  `m3.r4_flip_inherited`, `m3.r4_ray_queries`.

---

## 13. Adversarial, Analytical & Negative-Certification Verification Matrix

Every case below must become an automated `cargo test` before M4 closes (cases
1–6 land in M0/M1; cases 7–15 in M2/M3; cases 16–19 in M4):

| # | Test Case | Milestone | Invariant / Edge Case Verified |
|---|---|---|---|
| 1 | **Metamorphic uniform knot insertion** (1×, 2×, 4× knots on curved loft Boolean) | M0/M1/M3 | I-1 Partition independence: identical topology & volume |
| 2 | **Metamorphic skewed knot insertion** (`1e-4 : 1` knot ratio next to cut) | M0/M2/M3 | I-1 & I-7 conditioning on extreme span aspect ratios |
| 3 | **Single through-hole strictly inside one multi-span face** (cylinder piercing multi-span loft spanning 4 knot cells) | M1/M3 | I-5, I-6 `LeafFace::holes`, CDT `chi = 0`, `mod2_homology` |
| 4 | **Multiple holes + island inside a hole** (nested cutouts on one smooth carrier) | M1/M3 | I-6 strict containment, mutual exteriority, disconnected faces sharing 1 `CarrierId` |
| 5 | **Hole boundary touching physical outer edge at 1 point / segment** | M1/M3 | Outer loop indentation vs interior hole classification |
| 6 | **Genuine `C⁰` crease vs `C²` interior knot vs redundant `mult = p` knot on same loft** | M1/M3 | I-1, I-5: genuine tangent-jump `CreaseC0` preserved as physical edge; both `C²` knot and redundant `mult = p` (`SmoothG1`) knot eliminated |
| 7 | **Transverse SSI crossing 5 consecutive virtual knot seams** | M3 | §6 Case A: 1 continuous `TraceArc`, 0 artificial vertices |
| 8 | **SSI curve tangent / grazing a virtual knot seam** (`u = u_i`) | M3 | §6 Case B: straddling chart / free-axis switch; no split or hang |
| 9 | **SSI curve passing directly through a 2D knot-grid corner** `(u_i, v_j)` | M3 | §6 Case C: 4-span corner neighborhood, 0 orphaned vertices |
| 10 | **Simultaneous knot crossing on both carriers** `(u_i, s_k)` | M3 | §6 Case C: 8-cell product corner handoff |
| 11 | **Two nearby parallel SSI branches crossing the same virtual seam** (separated by `1e-3` mm) | M3 | §6 Case D: disjoint Krawczyk boxes, zero branch swapping |
| 12 | **Coincident SSI curve lying directly along a virtual knot line** `u = u_i` | M3 | §6 Case E: single physical arc owned deterministically, no duplicate |
| 13 | **Closed interior loop inside a single span** | M3 | §6 Case F: `PolarSystem4` (Theorem E) finds loop; no miss |
| 14 | **Closed interior loop straddling 2 and 4 virtual knot spans** | M3 | §6 Case F: closed loop reconstructed as 1 continuous loop (and 1 hole) |
| 15 | **Thin nested offset multi-span shells** (gap `1e-2` mm, curved `hypercar/body` geometry) | M2/M3 | §9.2 Span-BVH `FaceSlab` exclusion rejects all pairs without false positives |
| 16 | **High-degree rational NURBS** (degree 4×3 and 5×4, non-uniform positive weights) | M2/M3 | Exact homogeneous de Casteljau restriction & `RationalPatch` fallback |
| 17 | **Periodic closed loft seam crossing** (Boolean cut crossing `u_min ~ u_max`) | M4 | §6 Case H: `quotient.rs` `CertifiedDeckLabel` continuity, no modulo wrap bug |
| 18 | **Annular band on periodic carrier** (two circumferential cuts around closed tube) | M4 | §6 Case H: rank-1 quotient face topology & `mod2_homology` |
| 19 | **Collapsed loft tip / pole singularity** near a cut | M4 | §6 Case G: `ParametricSingularity` guard, clean topology or typed refusal |

### 13.1 Negative-Certification Test Matrix (N1–N13)

Every contract in §3.1 must fail *closed* (never overclaim `Certified`) on the
following invalid proof compositions:

| # | Invalid Proof Composition Attempted | Required Rejection / Honest Grade |
|---|---|---|
| **N1** | Two overlapping root boxes enclosing *two distinct* roots of $Q=(F,H)$ | `krawczyk::<3>` refuses `Unique` (bisects until separated or `Unresolved`); never glued. |
| **N2** | Two branch segments approaching the same `SeamEventId` from the *same* side ($\operatorname{sgn}(\nabla H \cdot \tau)$ equal) | Glue validator returns `Err(SameSideApproach)`. |
| **N3** | `RegionProof` tree leaving an uncovered child or budget-exhausted cell | Root completeness returns `Incomplete` / `Unresolved`, never `Certified`. |
| **N4** | `CrossSpanJet1` / `enclose_subbox` evaluated without outward-rounded Böhm extraction | Exact analytical cylinder oracle catches under-enclosure; FP-only net forbidden on certified path. |
| **N5** | Cross-span $D^2 F$ query across a `C¹`-only seam (discontinuous $S_{uu}$) | `interval_jet` enforces single-span scoping; cross-span $D^2$ refuses `UnsmoothSecondDerivative`. |
| **N6** | Claiming global injectivity on a $270^\circ$ cylinder from locally injective $90^\circ$ strips | `InjectivityCert` returns `Unverified`; local certs never promoted to global (tested in M2). |
| **N7** | Parameterized Krawczyk box containing two nearby parallel branches ($y^2 - \epsilon^2 = 0$) | $K(X, I) \not\subset \operatorname{int}(X)$ or $\|I - C D_x F\|_\infty \ge 1$; refuses `Unique`. |
| **N8** | Treating directional monotonicity ($a^\top \tau > 0$) as single-arc uniqueness on $y^2 - \epsilon^2 = 0$ | Type system separates `MonotoneNoLoop` from `ArcWitness`. |
| **N9** | Re-entering curve inside a tube-covered subdivision leaf $L \subset N$ | `RegionProof::CoveredByTube` discharges completeness only; never mints single-arc leaf topology without clipping. |
| **N10** | Two individually monotone polylines whose chords cross spuriously inside overlapping corridors | `CorridorDisjoint` fails; arrangement stays `FloatDecided` (or refines until corridors separate). |
| **N11** | Tangential contact ($S: z=0,\, T: z=y^2$) fed to `TransitionKind` | Normal cross-product interval contains $0 \implies$ `UnresolvedContact`, never `TransverseFlip`. |
| **N12** | Saddle branch junction ($S: z=0,\, T: z=x^2-y^2$) at origin | Regular `ArcWitness` fails at $(0,0,0,0)$; escalated to `Exceptional` / `Unresolved`. |
| **N13** | Valid `nclassify` parity graph seeded from a wrong anchor | Grade records anchor grade (`FloatDecided` vs `Certified`); cycle consistency never upgrades anchor grade. |

### 13.2 Minimal Analytical SSI Test Fixtures (M3b-2 / M3c)

Before testing certified SSI on full CAD lofts, M3b-2/M3c must verify exact
analytical ground truth on seven tiny exact-B-spline fixtures:
1. Transversal plane × plane (straight line across 3 knots);
2. Cylinder × tilted plane (ellipse straddling 4 knots);
3. Paraboloid $z = x^2 + y^2$ × plane $z = c$ (closed interior loop straddling 4 knots, Case #14);
4. Two nearby parallel branches $y^2 - \epsilon^2 = 0$ (N7/N8);
5. Tangential kiss $z = 0$ × $z = y^2$ (N11);
6. Saddle crossing $z = 0$ × $z = x^2 - y^2$ (N12);
7. Triple-surface meeting $x=0, y=0, z=0$ perturbed onto curved multi-span B-splines (6×6 `krawczyk::<6>`).

---

## 14. Open Design Decisions for Owner Sign-Off

| ID | Decision | Options | Recommendation |
|---|---|---|---|
| **O1** | Sequencing of M1 vs M3 | **A (Recommended):** Land M1 first (multi-loop `LeafFace::holes` + CDT + post-R5 quotient), then M2 Span-BVH, then M3 native multi-span R1–R3.<br>**B:** Jump directly to M3 native multi-span R1–R3. | **Option A.** De-risks multi-loop topology, `nassemble`, `cert_check`, and `spade` CDT on all 828 rows in ~1 week before modifying R2/R3 SSI. |
| **O2** | Home of the multi-loop `spade` CDT helper | **A (Recommended):** Expose a minimal, pure 2D multi-loop CDT + `chi = 1 - h` verifier function from `truck-certified::formal::planar_holes` (already uses `spade 2.15.1` and is already a dependency of `truck-shapeops`).<br>**B:** Add `spade` directly to `truck-shapeops` and `truck123d`. | **Option A.** Zero new crate dependencies and shares one audited triangulation + validity battery (Parsimony §2). |
| **O3** | Crate location of `SplineCarrier` / `SpanIndex` | **A (Recommended):** Start in `truck-shapeops::boolean::carrier_spline` (where `enclosure::FaceEncloser`, `nary::RationalNet`, and `FaceSlab` already live); move to `truck-certified` later only if STEP import needs it.<br>**B:** Put `SplineCarrier` in `truck-certified` immediately. | **Option A.** Avoids moving `RationalNet` / `FaceSlab` across crate seams during active R2/R3 iteration. |
| **O4** | Default mode for `PolarSystem4` loop exclusion in M3 | **A (Recommended):** Run `PolarSystem4` (Theorem E) on certified paths and on spans whose normal-cone test is inconclusive; keep `FloatDecided` graded tracing unblocked when a cell hits `Unresolved` (per CSG §16).<br>**B:** Gate construction on certified `PolarSystem4` everywhere. | **Option A.** Strictly obeys the owner's "Build first, certify as coverage" directive while upgrading loop detection from sampled heuristics to certified exclusion wherever possible. |
