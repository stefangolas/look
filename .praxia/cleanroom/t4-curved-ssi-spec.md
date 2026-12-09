# T4 Clean-Room Spec: Curved SSI Acceleration, Cone Apex/Pole Hangs & Cylinder Euler $\chi$ (`#7122` + `#7123`)

**Classification:** `L1 declared` (derived strictly from published CAD/computational-geometry literature; zero copyleft code/identifiers).  
**Companion Process & Acceptance Spec:** [261209_curved-ssi-apex-spec.md](../docs/specs/261209_curved-ssi-apex-spec.md)

---

## 1. Literature & Mathematical Foundations (Clean-Room `L1 declared`)

1. **Bézier Clipping & Interval/Subdivision Algebraic SSI** *(Sederberg & Nishita 1990, "Curve intersection using Bézier clipping", CAD 22(9); Efremov, Havran & Seidel 2005, "Robust and Numerically Stable Bézier Clipping Method for Ray Tracing NURBS Surfaces"; Mourrain & Pavone 2009, "Subdivision methods for solving polynomial equations"; Patrikalakis & Maekawa, *Shape Interrogation for Computer Aided Design and Manufacturing*)*:
   - Given rational patch $S_1(u,v) = \mathbf{A}(u,v)/W(u,v)$ ($W > 0$) and implicit analytic polynomial $F_2(\mathbf{x}) = 0$ of degree $m \in \{1, 2, 4\}$ (plane, sphere, cylinder, cone, torus), the algebraic intersection locus is the bivariate Bernstein polynomial:
     $$G(u,v) = W(u,v)^m F_2\!\left(\frac{\mathbf{A}(u,v)}{W(u,v)}\right) = \sum_{i=0}^{d_u}\sum_{j=0}^{d_v} g_{ij} B_i^{d_u}(u) B_j^{d_v}(v) = 0.$$
   - **Bounding-Plane / Fat-Line Clipping (`Efremov–Havran–Seidel 2005`):** Project the 3D control graph $(u_i, v_j, g_{ij})$ onto the $(u, g)$ and $(v, g)$ coordinate planes. Form the lower and upper convex hulls of $\{(u_i, \min_j g_{ij})\}$ and $\{(u_i, \max_j g_{ij})\}$ (and symmetrically in $v$); intersect the convex-hull strip with $g = 0$ (padded by outward `ArithmeticBound` $\pm \varepsilon_{\text{hull}}$ per **N1**) to clip $[u_0, u_1] \times [v_0, v_1]$ directly without uniform binary bisection.
   - **Mourrain–Pavone Exclusion & Uniqueness:** On each clipped sub-box $B$, test:
     1. *Sign exclusion:* $\min g_{ij} > \varepsilon$ or $\max g_{ij} < -\varepsilon \implies$ empty (prune).
     2. *Critical-point / loop exclusion (`FindInteriorSeeds`):* Simultaneously clip $(G = 0, G_u = 0)$ and $(G = 0, G_v = 0)$ (not just uniform $u$-sampling at 13 stations!). If either $G_u$ or $G_v$ is strictly one-signed on $B$ and $G$ has no boundary crossings, $G = 0$ cannot contain an interior closed loop (`pierce`) or turning point (`wave`/`roots`).
     3. *Bisection fallback:* Whenever Bézier clipping shrinks max box width by $< 20\%$ (e.g., tangent or double-root grazing), bisect along the wider axis so adjacent simple roots are isolated (`A3` completeness).
2. **Blow-Up / Polar Regularization & Boundary Factor Division at Apexes/Poles** *(Patrikalakis–Maekawa Ch. 5; Farin *Curves and Surfaces for CAGD*; Piegl–Tiller *The NURBS Book*)*:
   - At a cone apex or collapsed rational pole ($v = 1$, $S_u(u, 1) \equiv \mathbf{0}$), the Jacobian $\mathbf{S}_u \times \mathbf{S}_v$ vanishes identically, causing standard surface–surface Newton/Krawczyk steps (`float_march.rs`) to stall or oscillate indefinitely.
   - **Exact Factor Extraction:** Express the homogeneous offset polynomial $(A(u,v) - W(u,v)\mathbf{p}_{\text{apex}})$ along the collapsed edge $v=1$ and divide out the exact Bernstein factor $(1 - v)^k$: $M(u,v) = (1-v)^k M^*(u,v)$. Evaluating $M^*(u,v)$ gives non-zero directional tangent derivatives $\mathbf{S}_u^*(u,1) \ne \mathbf{0}$ across the pole!
   - **Cone Nappe & Axial Exclusion:** For a cone with apex $\mathbf{a}$, unit axis $\hat{\mathbf{d}}$, half-angle $\theta$, exclude the ghost nappe via the exact axial polynomial $H(u,v) = (\mathbf{A}(u,v) - W(u,v)\mathbf{a}) \cdot \hat{\mathbf{d}} \ge -\varepsilon$. When two cones share $\mathbf{a}$ ($\|\mathbf{a}_1 - \mathbf{a}_2\| \le \text{ArithmeticBound}$), reduce the local intersection in shifted spherical coordinates around $\mathbf{a}$ to the exact 1D great-circle / line-direction equation on the unit sphere $S^2$: $\hat{\mathbf{v}} \cdot \hat{\mathbf{d}}_1 = \cos\theta_1$, $\hat{\mathbf{v}} \cdot \hat{\mathbf{d}}_2 = \cos\theta_2$ (yielding 0, 1 tangent, or 2 exact straight ruling rays!).
3. **Deterministic Parallelism (`N2`/`N3`/`N4`) & Euler-Poincaré Manifold Invariants** *(Halperin–Fogel–Wein; `CONSTRUCTIVE_GEOMETRY_KERNEL_SPEC_V2.md` §2)*:
   - Parallel tasks compute pure per-item outputs indexed by canonical sorted keys (`(FaceKey, FaceKey)` or `FaceKey`) via `rayon::par_iter()` and merge in a deterministic sequential `BTreeMap` reduction (zero parallel float sum, zero `HashMap` iteration order, zero atomic ID minting).

---

## 2. Algorithmic & Architectural Blueprint

### 2.1 Packet `W5-2A`: Bézier-Clipping Algebraic SSI (`scalar_ssi.rs`, `carrier_ssi.rs`, `carrier_bspline.rs`)

1. **Convex-Hull Fat-Line Clipping (`scalar_ssi.rs::Bernstein2D` & `find_span_interior_seeds`):**
   - Add `clip_u_range(&self, eps: f64) -> Option<(f64, f64)>` and `clip_v_range(&self, eps: f64) -> Option<(f64, f64)>` using 2D Andrew monotone chain convex hull on `[(i / du, min_j g_ij)]` and `[(i / du, max_j g_ij)]` (padded by outward `ArithmeticBound`).
   - Apply de Casteljau rational/polynomial sub-box restriction `subdivide_box(u0, u1, v0, v1)` directly to the clipped `[u0, u1] x [v0, v1]` instead of fixed binary halves when contraction ratio `< 0.8`.
   - Use simultaneous clipping on `(G, G_u)` and `(G, G_v)` so `find_span_interior_seeds` discovers ALL interior critical zeros (`pierce` small radii `0.01`, `wave` multi-crest crossings, `roots` grazing tangencies) without missing roots between fixed $u$-stations.
2. **Implicit-Explicit Cross-Span Pruning (`carrier_ssi.rs`, `carrier_bspline.rs`):**
   - Cache univariate B-spline-to-Bernstein extraction matrices $E_u, E_v$ per `(degree, knot_vector)` (`Proposition 1.4`) to eliminate repeated allocation in `RationalPatch::enclose` and `compose_implicit_bernstein`.
   - In `carrier_ssi.rs::RegionProof`, prune disjoint sub-span pairs via clipped Bernstein bounding planes before launching `krawczyk_param::<3>` marching.

### 2.2 Packet `W5-2B`: Deterministic `rayon` Trace/Cover & Cone Apex/Pole Resolution (`float_trace.rs`, `float_march.rs`, `seed_float.rs`, `arrangement_snap.rs`, `trim_domain.rs`)

1. **Cut `R3.upgrade_contacts` (`trace_total` + `arcs_to_faces`) with Deterministic `rayon`:**
   - **Stage A (`float_trace.rs::trace_operands_inner`):**
     - Build immutable `Arc<TraceSharedInput>` (`leaves`, sorted `FaceData` map, `pair_set`, `incident`).
     - Replace sequential loops over `crossed_edges` (edge–face root finding) and candidate `pair_set` face-pairs (curve tracing + `interior_seeds`) with `rayon::par_iter()` producing `Vec<LocalEdgeSeedBatch>` and `Vec<LocalPairTrace>` keyed by canonical `(leaf, lo, hi)` and `(FaceKey, FaceKey)`.
     - Sequential reduction sorts by canonical key, assigns deterministic `SeedId`s and `TraceArc` ordinals, and updates `TraceReport` counters in canonical order (`N2`/`N3`/`N4` guaranteed!).
   - **Stage B (`float_cover/arrangement_snap.rs::float_cover_inner`):**
     - Partition `trace_face_arcs` and per-face 2D UV arrangement construction across `crossed` faces (`Vec<(usize, u32)>`, sorted ascending) using `par_iter()`. Each face builds its local `FaceArc`s and arrangement independently from immutable `trace` + `identity_table` snapshot, returning `(FaceKey, LocalFaceOutcome)` collected into `BTreeMap`.
   - **Cargo Wiring Note:** `truck-shapeops/Cargo.toml` adds `rayon.workspace = true` (already pinned in `Cargo.lock` — coordinate with `@coordinator` or include in `W5-2B` only if `Cargo.toml` ownership is granted; check `Cargo.lock` has zero new crates).

2. **Cone Apex & Pole Hang Elimination (`float_trace.rs`, `float_march.rs`, `seed_float.rs`):**
   - **Exact Shared-Apex Cone–Cone Analytical Fast Path:** When two `FaceCarrier::Cone` faces share an apex within `ArithmeticBound(coord)` (or an edge-face root lands within `tau_in` of a cone apex / degenerate pole), solve the unit-sphere intersection $\hat{\mathbf{v}} \cdot \hat{\mathbf{d}}_1 = \cos\theta_1$, $\hat{\mathbf{v}} \cdot \hat{\mathbf{d}}_2 = \cos\theta_2$ directly in closed form (0, 1, or 2 exact ruling lines) instead of marching a $0/0$ Jacobian!
   - **Pole Factor Regularization & Step Guard (`float_march.rs`):** When marching enters a neighborhood `||S_u x S_v|| < 1e-10 * scale` near a pole (`v -> 0` or `v -> 1`), switch to polar blow-up `(u, v) -> (r cos u, r sin u)` or divided net $M^* = M / (1-v)^k$, enforce a strict `max_pole_steps = 64` + monotone progress check (`||p_{k+1} - p_k|| >= 1e-12 * step`), and never loop indefinitely; emit `singular_point_touch_dropped` (when `face_on_one_side_near` holds) or typed `TraceResidualKind::Singular`.
   - **C9 Double-Root Completeness (`float_trace.rs`):** When a cubic/polynomial edge–face section finds a double root (tangent), do NOT discard the remaining interval `[0, 1]`; run Bézier-clipping isolation on both sub-intervals `[0, t_root - eps]` and `[t_root + eps, 1]` (`A3`).

### 2.3 Packet `W5-2C`: Cylinder–Cylinder Euler $\chi$ & `LeafSet` Consistency (`face_arrangement.rs`, `identity_table.rs`, `nclassify.rs`)

*(Note: Any `nassemble.rs::result_survey` Euler-hole fix is owned by `W5-1B`; `W5-2C` depends sequentially on `W5-1B` if integration-testing Euler $\chi$, and is 100% file-disjoint from `W5-1B`.)*
1. **Fix Multi-Partner DCEL & `also_flips` Drops (`C4`/`C6`/`C7`):**
   - In `face_arrangement.rs` (currently dropping secondary partners at `L3397`), store a canonical sorted `LeafSet` (`SmallVec` / `BTreeSet<usize>`) of all partner leaves on every DCEL half-edge rather than keeping only the first arriving arc's partner.
   - In `nclassify.rs` (`L731, L869`), honor full `LeafSet` flips during neighbor voting and key `also_cells` by `(owner_leaf, cell_id)` (`C4`), and project fallback/reseed sample points onto exact curved `Cylinder`/`Cone` surfaces (`KERNEL_CORRECTNESS_AUDIT_2026-12.md:97`).
2. **Cylinder Seam & Pinch Identity Unification (`identity_table.rs`):**
   - Ensure periodic seam vertices (`u = 0` and `u = 2*pi` / rational weight boundary) on intersecting/parallel cylinders receive the identical canonical `VertexId` before arrangement export, eliminating false open seam slits and odd-$\chi$ boundary artifacts ($\chi = 3$ with `2` shells -> valid even $\chi = 4$ for 2 shells, or explicit `pinch_vertices = 1` with `normalized_euler_characteristic == 4`).

---

## 3. Wave 5 `file:symbol` Write-Ownership Plan (Zero Collisions)

| Packet | Exclusive Owned Files & Target Symbols | Upstream Depends On |
|---|---|---|
| **W5-2A** (`ssi-bezier-clip`) | `vendor/truck/truck-shapeops/src/boolean/scalar_ssi.rs` (`Bernstein2D::clip_u_range`, `clip_v_range`, `find_span_interior_seeds`, `march_scalar_ssi`)<br>`vendor/truck/truck-shapeops/src/boolean/carrier_ssi.rs` (`RegionProof`, `SeamEventLedger`, `corridor_disjointness`)<br>`vendor/truck/truck-shapeops/src/boolean/carrier_bspline.rs` (`RationalPatch::enclose`, `BSplineCarrier::invert`) | None |
| **W5-2B** (`trace-apex-rayon`) | `vendor/truck/truck-shapeops/src/boolean/float_trace.rs` (`trace_operands_inner`, `edge_face_roots`, `interior_seeds`, `cone_apex_ruling_solve`, `common_root`)<br>`vendor/truck/truck-shapeops/src/boolean/float_march.rs` (pole blow-up & step termination)<br>`vendor/truck/truck-shapeops/src/boolean/seed_float.rs` (canonical `SeedId` deduplication)<br>`vendor/truck/truck-shapeops/src/boolean/float_cover/arrangement_snap.rs` (`float_cover_inner`, `trace_face_arcs` parallel map + `BTreeMap` reduce)<br>`vendor/truck/truck-shapeops/src/boolean/float_cover/trim_domain.rs` (periodic seam & pole containment) | None *(note: if `truck-shapeops/Cargo.toml` needs `rayon.workspace = true`, sequence cleanly or grant `Cargo.toml` exclusively to `W5-2B`)* |
| **W5-2C** (`cyl-euler-chi`) | `vendor/truck/truck-shapeops/src/boolean/face_arrangement.rs` (DCEL `LeafSet` preservation, curved chord lifting)<br>`vendor/truck/truck-shapeops/src/boolean/identity_table.rs` (`IdentityTable::build`, `authored_vertex_classes`, seam vertex unification)<br>`vendor/truck/truck-shapeops/src/boolean/nclassify.rs` (`nary_classify`, `classify_census`, `also_flips` neighbor voting, curved seed projection)<br>`truck123d/tests/curved_ssi_apex_regression.rs` (new fixture-first test) | `W5-1B` (for `nassemble.rs::result_survey` Euler consistency) & `W5-2A`/`W5-2B` (for integration verification) |

---

## 4. Verification & Acceptance Criteria

1. **Fixture-First Regression (`cargo test --profile quick -p truck123d`):**
   - `curved_ssi_apex_regression`: covers `pierce` (`r=0.01`), `wave` (`amp=0.05/0.5`), `roots` double-root + nearby simple root, `thin_wall` (`eps=1e-6`), coincident-apex cone–cone (disjoint, tangent, 2-ruling crossing) with strict wall-time bound (`< 100 ms`), and cylinder–cylinder 2-shell / pinch Euler $\chi$ verification.
   - `truck-shapeops --lib -- --test-threads=1` (`<= 8` baseline failures), `truck123d --lib` (`<= 14` baseline failures), `exact_area` (`12/0`).
2. **Sweeps, Performance & Determinism (`--release` on `titanix`):**
   - `curved.py --quick`: **`> 90%`** (`>= 332 / 368` passing, up from `64.7%` = `238/368`), `0` wrong-volume answers.
   - `cylinders.py --quick`: `0` `topo_invalid` (`odd normalized euler` / `euler mismatch`) and `0` `topo_not_invariant`, total pass `>= 1410`.
   - `N=5` `ProbeRecord`s (`LOOK_NO_REALIZE_CACHE=1`, `LOOK_STAGE_TIMING=1`): `R3.upgrade_contacts` (`trace_total` + `arcs_to_faces`) **`>= 2.0x` faster** on `curved_quick_30` and `adv_30`, **`>= 1.5x` faster** on `drivetrain_m017`, `vol_diff == 0.00e+00`.
   - `20x` `LOOK_THREADS=1/8` determinism: `unique digests == 1`.
   - `scripts/check_cleanroom_leaks.py`: `0 leaks`, `0 license violations`.
