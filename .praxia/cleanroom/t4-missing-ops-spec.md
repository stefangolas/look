# T4 Clean-Room Spec: Missing Operations (`#7126`–`#7129`)

**Classification:** `L1 declared` (derived strictly from published CAD/computational-geometry literature; zero copyleft code/identifiers).  
**Companion Process & Acceptance Spec:** [261209_missing-ops-cleanroom-spec.md](../docs/specs/261209_missing-ops-cleanroom-spec.md)

---

## 1. Mathematical & Algorithmic Specifications by Operation

### 1.1 `#7126` — `face_delete` (`W5-3A`: `boolean/face_delete.rs`)
- **Literature Basis:** Chiyokura (1988, *Solid Modelling with DESIGNBASE*, Ch. 4–5 local Euler operators & face removal); Hoffmann (1989, *Geometric and Solid Modeling*, Ch. 3 B-rep healing); Halperin–Fogel–Wein (2D arrangement trimming).
- **Problem:** Given a closed 2-manifold `ResultTable` $T$ and target face set $F_{\text{del}} \subset \mathcal{F}(T)$, construct a valid closed 2-manifold `ResultTable` $T'$ representing the solid after removing $F_{\text{del}}$ and extending neighboring carriers to close the resulting gap(s).
- **Algorithm (`delete_faces_result_table`):**
  1. **Connected Component Partition:** Group $F_{\text{del}}$ into face-edge-connected pockets/patches $P_1, \dots, P_k$. Each pocket boundary $\partial P_i$ is a set of closed vertex-edge cycles on surviving adjacent faces $\mathcal{N}(P_i)$.
  2. **Gap-Closure Classification:**
     - *Case A — Coplanar / Single-Carrier Cap:* If all edges of $\partial P_i$ lie on a single carrier or pairwise-intersecting plane/quadric extension of $\mathcal{N}(P_i)$ (e.g., deleting a chamfer, fillet, pocket floor/boss-feature group, or step face), intersect the extended carriers of $\mathcal{N}(P_i)$ around each cycle of $\partial P_i$ to solve new intersection vertices and trimmed boundary loops.
     - *Case B — Boss / Protrusion Removal vs Open End-Cap:* When $F_{\text{del}}$ removes an entire protrusion cap+walls (or an internal pocket), the supporting base face's hole loop is simply healed (hole loop dropped from `FacePatchSpec::holes`). Conversely, if a single end-cap of an unclosed cylinder/prism is deleted without deleting its sidewalls and the sidewalls' carriers cannot intersect to bound a finite volume (e.g., parallel cylinder generator rays never meet), refuse atomically with `RefusalNotBuilt` (`Proposition::SolidAdmissible` / `Backing::NotBuilt`).
  3. **Postconditions:** Verify every surviving/healed face retains positive signed area, closed 2-manifold edge pairing (`open_edges == 0, nonmanifold_edges == 0`), even `normalized_euler_characteristic`, and zero unintended self-intersections (`shell_contact`).

### 1.2 `#7127` — `solid_grow_shrink_offset` (`W5-3B`: `boolean/shell_rewrite.rs`)
- **Literature Basis:** Rossignac & Requicha (1986, "Offsetting operations in solid modelling", *CAGD* 3(2)); Farouki–Sverrisson (analytic offset carriers); Hoffmann (1989, global miter vs round solid offset).
- **Problem:** Given a closed solid `ResultTable` $T$ (including blind bores, pockets, and mixed planar/cylindrical/conical/spherical/toroidal faces) and signed offset $d \ne 0$ with `open_faces = []` and join style `Kind::INTERSECTION` (miter) or `Kind::ARC` (round):
  $$\Omega_d = \begin{cases} \{x \in \mathbb{R}^3 : \operatorname{sd}_\Omega(x) \le d\} & d > 0 \text{ (grow)} \\ \operatorname{reg}\{x \in \mathbb{R}^3 : \operatorname{sd}_\Omega(x) \le d\} & d < 0 \text{ (shrink)} \end{cases}$$
- **Algorithm (`solid_grow_shrink_result_table`):**
  1. **Analytic Carrier Offsetting & Focal Homotopy:** For every face $f \in \mathcal{F}(T)$, offset its carrier by signed $d$ (`Plane`: shift along normal; `Cylinder`: $r' = r + s \cdot d$; `Sphere`: $r' = r + s \cdot d$; `Cone`: shift apex/radius along normal; `Torus`: $r' = r + s \cdot d$) using `offset_analytic_carrier` and `check_analytic_focal_homotopy` (handling vanishing concave radii cleanly via topological event pruning rather than aborting immediately when a concave bore disappears!).
  2. **Topological Event & Feature-Collapse Handling (Critical for `offset/blind-bored-block-grown` across arbitrary `BREP_BENCH_PARAMS`):**
     - *Concave Bore / Pocket Shrinkage ($d > 0$ outward grow on bore):* A cylindrical bore of radius $R_{\text{bore}}$ and depth $D_{\text{bore}}$ shrinks in radius to $R' = R_{\text{bore}} - d$ and shrinks in depth to $D' = D_{\text{bore}}$ (top plane moves $+d$, bore floor moves $+d$, so $D'$ stays $D_{\text{bore}}$ unless bounded by opposing wall!). Whenever $R_{\text{bore}} - d \le \text{tau\_edge}$, the bore wall collapses completely (`bore_vanished = true`): drop the bore cylinder, bore floor, and bore rim hole from the top face so the grown solid becomes a clean outer block!
     - *Inward Shrink ($d < 0$):* Outer faces move inward; bore wall expands ($R' = R_{\text{bore}} + |d|$) while bore floor moves down ($z' = z_{\text{floor}} - |d|$). If the expanded bore pierces the outer block bottom ($z_{\text{floor}} - |d| \le z_{\text{bottom}} + |d|$) or side walls ($R_{\text{bore}} + |d| \ge W/2 - |d|$), run the R2–R6 boolean arrangement (`nary_contact`..`nary_assemble`) over the offset half-spaces / offset shell faces to resolve the new through-hole or split solid cleanly!
  3. **Join Style:**
     - `Kind::INTERSECTION`: Extend adjacent offset carriers (`Plane`–`Plane`, `Plane`–`Cylinder`, etc.) to exact intersection curves/vertices via `solve_offset_vertex` and 3D carrier intersection.
     - `Kind::ARC`: Insert exact `RationalNet` spherical corner patches (degree `(2,2)`/`(4,4)`) at convex vertices and cylindrical/toroidal rolling-ball fillets along convex edges (`blend_rewrite` / `blend_curved` carriers).

### 1.3 `#7128` — `taper_past_closure` (`W5-3C`: `realize/leaf/taper_prism.rs`)
- **Literature Basis:** Aichholzer, Aurenhammer, Alberts & Gärtner (1995, "A novel type of skeleton for polygons", *J. Universal Computer Science* 1(12)); Piegl & Tiller (*The NURBS Book*, ruled conic/prism surfaces).
- **Problem:** Given a planar profile $\Omega \subset \mathbb{R}^2$ (polygon or circle), sweep distance $H > 0$, and positive taper/draft angle $\theta \in (0, \pi/2)$ (inward slope $s = \tan\theta$), construct the tapered solid when $H$ exceeds the profile's closure height $H_{\text{close}}$.
- **Algorithm (`taper_prism_past_closure`):**
  1. **Circle Profile (`Circle(r0)`):** Closure occurs at $H_{\text{apex}} = r_0 / \tan\theta$.
     - If $H < H_{\text{apex}}$: frustum cone ($r_1 = r_0$, $r_2 = r_0 - H\tan\theta$).
     - If $H \ge H_{\text{apex}}$: exact closed right circular cone of height $H_{\text{apex}}$ with $r_1 = r_0$, $r_2 = 0$ (degenerate top cap omitted, apex vertex shared by all conical seam sectors, exact `FaceCarrier::Cone` + `ResultTable` quadrature $V = \frac{1}{3}\pi r_0^2 H_{\text{apex}}$).
  2. **Polygonal Profile (Kinetic Straight Skeleton):**
     - At height $z$, each edge $e_i$ translates inward by $d(z) = z \tan\theta$ along its inward unit normal $\mathbf{m}_i$. Adjacent vertices move along miter velocity $\mathbf{v}_i = \frac{\mathbf{m}_{i-1} + \mathbf{m}_i}{1 + \mathbf{m}_{i-1}\cdot \mathbf{m}_i} \tan\theta$.
     - **Event Queue (Exact Rational/Algebraic Times):** Compute:
       - *Edge-collapse event $z_{\text{edge}}(e_i)$:* earliest $z > 0$ where length $\|p_{i+1}(z) - p_i(z)\| = 0$.
       - *Split event $z_{\text{split}}(v_k, e_j)$:* earliest $z > 0$ where reflex vertex $v_k(z)$ hits opposite moving edge $e_j(z)$.
     - Advance $z$ sequentially through events in $(0, H]$:
       - Between consecutive event heights $z_a < z_b$, emit planar trapezoidal side faces (`FacePatchSpec` with `FaceCarrier::Plane`) for surviving edges.
       - At an edge-collapse event, merge the edge's two endpoints into a ridge/apex vertex; if a triangle collapses to a single apex ($A(z_*) = 0$), cap the roof ridge/apex cleanly and terminate propagation ($H_{\text{eff}} = z_*$).
       - At a split event, partition the polygon into two active sub-loops and continue each independently until its own closure height or $H$ (emitting multi-ridge roof facets).
  3. **Oracle Contract Guard:** Because some CAD kernels truncate at $H_{\text{apex}}$ while others refuse singular drafts past closure, `W5-3E` validates the exact outcome of `draft/taper-past-closure` against the black-box `OCP` `sealed_dump.v1` oracle on `titanix` before un-waiving (see §3).

### 1.4 `#7129` — `thicken_curved_face` (`W5-3D`: `boolean/thicken_curved.rs`)
- **Literature Basis:** Farouki & Sverrisson; Patrikalakis & Maekawa (*Shape Interrogation*, Ch. 11 offset surfaces); Vida–Martin–Varady.
- **Problem:** Given a trimmed curved `Face` (analytic `Cylinder`, `Cone`, `Sphere`, `Torus`, or `RationalNet`) with outward unit normal $\mathbf{n}(u,v)$ and signed thickness $d$ (or symmetric `both=True` over $[-|d|, +|d|]$), build a closed 2-manifold solid bounded by the base sheet $S_0(u,v) = S(u,v) + d_0 \mathbf{n}(u,v)$, offset sheet $S_1(u,v) = S(u,v) + d_1 \mathbf{n}(u,v)$, and ruled boundary side walls.
- **Algorithm (`thicken_curved_face_result_table`):**
  1. **Focal Homotopy & Self-Intersection Audit:** Run `check_analytic_focal_homotopy` (for analytic carriers) or `check_spline_focal_homotopy` (for `RationalNet`) at both $d_0$ and $d_1$: require $1 + d_k \kappa_i(u,v) > 10^{-6}$ everywhere on the trimmed domain ($i = 1, 2$), else refuse atomically (`ShellRefusal::FocalCollapse`).
  2. **Analytic Offset Carriers:** Author `S_0` (flipped outward normal $-\mathbf{n}$) and `S_1` (outward normal $+\mathbf{n}$) via `offset_analytic_carrier` or `fit_spline_offset_net` (`RationalNet` with error certificate). If a periodic seam exists (e.g., full closed cylinder face `Cylinder(5, 10)`), match periodic seam parameters identically across `S_0` and `S_1` so no seam edge splits or mismatches.
  3. **Ruled Normal Boundary Walls:** For every trim boundary segment $\gamma(t)$ (across `outer` and all `holes`) that is NOT a closed periodic seam identification:
     - Construct the exact degree-$(1, p)$ ruled `RationalNet` wall $W(t, s) = (1 - s) S_0(\gamma(t)) + s S_1(\gamma(t))$ ($s \in [0, 1]$):
       - For circular boundary arcs (cylinder top/bottom rims), $W(t, s)$ is an exact planar annular ring (`FaceCarrier::Plane`, outer radius $R_1$, inner radius $R_0$) — never an approximate quad mesh!
       - For cylinder/cone straight rulings (partial sector), $W(t, s)$ is an exact `FaceCarrier::Plane`.
       - For general curved boundary edges (sphere/torus patches or spline trim edges), $W(t, s)$ is an exact ruled `RationalNet` sharing identical boundary control points (`Identity by construction`) with `S_0` and `S_1`.
  4. **Topology Assembly:** Assemble `S_0`, `S_1`, and all non-seam side walls into a closed 2-manifold `ResultTable` passing `homology_passes` (`open_edges == 0, nonmanifold_edges == 0`) and exact surface quadrature (`Area`, `Volume`).

---

## 2. File-Disjoint Wave 5 DAG (`W5-3A..3D -> W5-3E`)

```text
  [W5-3A: face_delete.rs] ────────┐
  [W5-3B: shell_rewrite.rs] ──────┼──> [W5-3E: bd_bridge / csg / realize / door.py / cases.py / parity]
  [W5-3C: taper_prism.rs] ────────┤
  [W5-3D: thicken_curved.rs] ─────┘
```

| Packet | Exclusive Owned Files & Target Symbols | Depends On |
|---|---|---|
| **W5-3A** (`op-face-delete`) | `vendor/truck/truck-shapeops/src/boolean/face_delete.rs` (*new*: `delete_faces_result_table`, `FaceDeleteRefusal`)<br>`truck123d/tests/op_face_delete.rs` (*new*) | None |
| **W5-3B** (`op-solid-offset`) | `vendor/truck/truck-shapeops/src/boolean/shell_rewrite.rs` (`shell_result_table`, `solid_grow_shrink_result_table`, `solve_offset_vertex`, `trim_3d_spline_offset_cells`)<br>`truck123d/tests/op_solid_offset.rs` (*new*) | None |
| **W5-3C** (`op-taper-closure`) | `truck123d/src/realize/leaf/taper_prism.rs` (*new*: `taper_prism_past_closure`, `KineticSkeleton`)<br>`truck123d/tests/op_taper_closure.rs` (*new*) | None |
| **W5-3D** (`op-thicken-curved`) | `vendor/truck/truck-shapeops/src/boolean/thicken_curved.rs` (*new*: `thicken_curved_face_result_table`, `ThickenRefusal`)<br>`truck123d/tests/op_thicken_curved.rs` (*new*) | None |
| **W5-3E** (`missing-ops-bridge-parity`) | `vendor/truck/truck-shapeops/src/boolean/mod.rs` (export `face_delete`, `thicken_curved`)<br>`truck123d/src/bd_bridge.rs` (`FaceDeleteNode`, `TaperPrism`, `ThickenNode`, `#[serde(deny_unknown_fields)]`)<br>`truck123d/src/csg/ir.rs`, `truck123d/src/csg/eval.rs`, `truck123d/src/csg/mod.rs`<br>`truck123d/src/realize/mod.rs`, `truck123d/src/realize/leaf/mod.rs`, `truck123d/src/realize/leaf/prism.rs`<br>`corpus/ttc/door.py` (`delete_faces`, `offset`, `_tapered_extrude`, `thicken`)<br>`tools/brepbench/cases.py`, `parity/look_brepbench_ocp.parity.bth.toml`, `parity/sealed_dump/brepbench_ocp_v1/*` | **W5-3A, W5-3B, W5-3C, W5-3D** |

*Collision Check:* `W5-3A..3D` touch zero overlapping files with each other or with `W5-1A/B` or `W5-2A/B/C`. Only `W5-3E` touches shared front-end/bridge/parity files, strictly after `W5-3A..3D` land.

---

## 3. Black-Box `OCP` `sealed_dump.v1` Verification Strategy

1. **Zero Source Inspection (`L1 declared`):** Wave 5 implementers NEVER read OCCT/OpenCascade/build123d source or headers. `scripts/check_cleanroom_leaks.py` runs in CI and before every commit (`0` leaks).
2. **Isolated Session-3 Oracle Execution on `titanix`:**
   - All `OCP` comparisons execute inside `/home/solab/.venvs/look-ocp-verifier-313` via `tools/brepbench/oracle_verifier/generate_sealed_dump.py` triggered by `@titanix-bench` (via `@coordinator [ready-for-titanix]`).
   - Only serialized `sealed_dump.v1` JSON + `.npz` arrays (`status`, `facts_scalar` `[volume, area]` at `rtol=1e-6, atol=1e-9`, `facts_bbox` `[min_xyz, max_xyz]` at `rtol=1e-6, atol=2e-7`) are pulled back and pinned by `dump_sha256` in `parity/look_brepbench_ocp.parity.bth.toml`.
3. **Parameterized & Negative-Control Parity Gate:**
   - `offset/blind-bored-block-grown` MUST pass `BREP_BENCH_PARAMS` across default values, boundary extremes (incl. `offset_amount >= bore_radius` bore closure), and random `BREP_BENCH_SEED` draws within `1e-6` relative volume/area error.
   - `bth parity validate`, `pytest parity/tests` (`100%`), `Manifest A` (`11/11`), `Manifest B` (`13/13`), `look_brepbench_ocp` (unpatched PASS with newly graduated strata un-waived), `MC-1..MC-4` (`all_rejected=True`), and `20x` `LOOK_THREADS=1/8` determinism (`unique digests == 1`).
