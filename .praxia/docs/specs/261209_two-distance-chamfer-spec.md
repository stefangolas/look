# Specification: Asymmetric Two-Distance & Distance-Angle Chamfer (`#7125`)

**Status:** Draft for Track 3 (`#7125`) implementation  
**Scope:** `blend_rewrite.rs`, `blend_curved.rs`, `truck123d` (`bd_bridge.rs`, `csg/ir.rs`, `csg/normalize.rs`, `realize/mod.rs`), `corpus/ttc/door.py`, `tools/brepbench/cases.py`, `parity/`  
**Invariants:** Clean-room `L1 declared` (no OCCT/build123d C++ source), `deny_unknown_fields`, exact `ResultTable` quadrature (`exact_available = true`), rigid-transform invariance, typed R6 refusals on degenerate/overrun limits.

---

## 1. Operation Semantics & Parameterization

A chamfer operation on a realized solid's edge selection `E` accepts:

- **Symmetric:** `chamfer(edges, d)` (`length2 = None, angle = None`) — equivalent to `d1 = d2 = d`, preserving existing `BlendRewriteKind::Chamfer { distance: d }` byte-identically.
- **Two-Distance:** `chamfer(edges, d1, length2=d2, reference=ref)` (`d1 > 0, d2 > 0`, finite) — sets setback distance `d1` on the reference support face of each edge and `d2` on the opposite support face.
- **Distance-Angle:** `chamfer(edges, d1, angle=theta_deg, reference=ref)` (`d1 > 0`, `0 < theta_deg < 180`, finite) — sets setback distance `d1` on the reference support face and bevel angle `theta` measured from the reference face toward the bevel plane.

Specifying both `length2` and `angle` is invalid and refuses typed.

### 1.1 Dihedral Distance Conversion (Distance-Angle)

At an edge station with unit tangent `t`, outward support normals `(n_ref, n_other)`, and in-face unit vectors `(u_ref, u_other)` pointing into each support face perpendicular to `t`:

- The wedge angle `beta in (0, pi)` between the two support half-planes satisfies `cos(beta) = dot(u_ref, u_other)`.
- Admissibility requires `beta + theta < pi - 1e-4` (equivalently, the bevel ray from `Q_ref` at angle `theta` from `-u_ref` must intersect the `u_other` half-plane strictly ahead of the edge).
- By the Law of Sines on triangle `(P_edge, Q_ref, Q_other)`:
  $$d_{\text{other}} = d_{\text{ref}} \frac{\sin\theta}{\sin(\beta + \theta)}$$
  For orthogonal faces (`beta = pi/2`), this simplifies to `d_other = d_ref * tan(theta)`. For concave edges (`sigma = -1`), the exact same formula holds in the void wedge between `u_ref` and `u_other`.

### 1.2 Reference Face Disambiguation (`reference`)

- **Explicit `reference`:** `door.py` accepts a `Face`, a `ShapeList`/iterable of `Face`s, or an `Edge` on a support face, resolving each to logical `FaceId`s (`reference_faces: Vec<u64>`). For each selected edge separating logical face groups `(G_L, G_R)`:
  - If `G_L in reference_faces` and `G_R not in reference_faces`, `G_L` receives `d1` and `G_R` receives `d2`.
  - If `G_R in reference_faces` and `G_L not in reference_faces`, `G_R` receives `d1` and `G_L` receives `d2`.
  - If `reference_faces` is non-empty and matches 0 or both supports of an edge, the kernel emits a typed R6 refusal.
- **Implicit (`reference = None`):** Must be deterministic and **rigid-transform invariant** (never dependent on coordinate-hashed `FaceId` ordering):
  1. If one support is curved and the other is planar (`FaceCarrier::Plane`), select the curved face as reference.
  2. Otherwise, if the two logical face groups differ in exact surface area beyond `1e-9 * max(A_L, A_R, 1)`, select the larger-area logical face (or deterministic orientation fallback when areas are equal, e.g. a cube).

---

## 2. Construction Representation & Wire Schema

### 2.1 `BlendRewriteNode` (`truck123d/src/bd_bridge.rs`)

Preserve `#[serde(deny_unknown_fields)]` and existing JSON serialization for symmetric fillets/chamfers by adding optional fields with `#[serde(default, skip_serializing_if = ...)]`:

- `size2: Option<f64>` — second chamfer distance (`length2`).
- `angle: Option<f64>` — chamfer angle in degrees (`angle`).
- `reference_faces: Vec<u64>` — disambiguating logical `FaceId`s.

### 2.2 `BlendRewriteKind` (`truck123d/src/csg/ir.rs`, `normalize.rs`, `realize/mod.rs`)

Keep `Fillet { radius }` and `Chamfer { distance }` untouched, and add:

- `ChamferTwoDistance { distance1: f64, distance2: f64, reference_faces: Vec<u64> }` (with canonical hashing over `canonical_f64_bits` and sorted/deduped `reference_faces`).
- `ChamferDistanceAngle { distance: f64, angle_deg: f64, reference_faces: Vec<u64> }`.

Note: `BlendRewriteKind` drops `Copy` and derives `Clone` (or stores small slice/Vec); all match sites in `csg/normalize.rs` and `realize/mod.rs` are updated cleanly.

### 2.3 `truck_shapeops::boolean::blend_rewrite::BlendKind`

Add corresponding variants `ChamferTwoDistance` and `ChamferDistanceAngle` (owning `Vec<u64>` or slice reference) routed through `rewrite_blend`, `rewrite_planar_network`, `rewrite_circular_rim`, and `blend_curved::rewrite_curved_edge`.

---

## 3. Trimmed Carrier & Corner Construction

### 3.1 Planar–Planar Straight Edges (`blend_rewrite.rs`)

Each `PlanarEdgeSpec` stores independent `setback_left: f64` and `setback_right: f64`:
$$Q_L(s) = P_{v0} + s\,t + d_L u_L, \qquad Q_R(s) = P_{v0} + s\,t + d_R u_R.$$
Because `Q_L(s)` and `Q_R(s)` are parallel lines along `t`, the resulting bevel face is always an exact `FaceCarrier::Plane`. Its outward unit normal is computed from `(Q_R(start) - Q_L(start)) x t` (strictly non-degenerate even when an end curve has >2 vertices).

#### Vertex-Corner Meeting Rules
- **Degree 1 (Terminal trim):** Project `Q_L(0)` and `Q_R(0)` along `t` onto the planar terminal face `(P_v, n_term)`. Works identically for arbitrary `(d_L, d_R)`.
- **Degree 2 (Miter / Asymmetric step):**
  - Intersect the two contact lines on `F_shared` to obtain `Q_s`.
  - Compute `Q1_o` (where `s1`'s contact line on `F_o1` hits `F_o2` along `d_other`) and `Q2_o` (where `s2`'s contact line on `F_o2` hits `F_o1` along `d_other`).
  - If `|Q1_o - Q2_o| <= tol`: standard planar miter along `(Q_s, Q_o)`.
  - If `|Q1_o - Q2_o| > tol`: let `s_deep` be the edge whose contact hits `d_other` farther from `P_v` along `d_other_away`, and `s_shallow` the other. Intersect `s_shallow`'s contact line on `F_other_shallow` with `s_deep`'s bevel plane `P_deep` to obtain `Q_m`. Verify `Q_m` lies strictly past `Q_shallow_o` along `s_shallow`'s contact line. Then `F_shared` takes `[Q_s]`, `F_other_deep` takes `[Q_deep_o]`, `F_other_shallow` takes `[Q_deep_o, Q_m]` (in face CCW order), `P_deep` ends at `[Q_s, Q_m, Q_deep_o]`, and `P_shallow` ends at `[Q_s, Q_m]`. Both bevel faces remain exact planes and form a closed 2-manifold.
- **Degree 3 (3-way corner):** On each face `F_k`, intersect the two incident edges' asymmetric contact lines to obtain `T_k`. The bevel planes meet at `(T_0, T_1, T_2)` forming one exact planar corner triangle `FaceCarrier::Plane`. Refuse if the corner triangle normal opposes `n_0 + n_1 + n_2`.
- **Degree >= 4:** Emit typed R6 refusal (`AssemblyNonManifold`).

### 3.2 Periodic Plane–Cylinder Rims (`blend_rewrite.rs::rewrite_circular_rim`)

Resolve `(d_plane, d_cyl)` from `BlendKind` and `reference_faces`. Construct:
- `r_plane = big_r + radial_sign * d_plane`
- `z_cyl = cyl_side * d_cyl`
- `h_apex = z_cyl * r_plane / (r_plane - big_r)`
- `half_angle = d_plane.atan2(d_cyl)`

Emit seam-aligned exact degree-(2,1) rational `FaceCarrier::Cone` patches (`build_cone_rim_patch_net`).

### 3.3 Open Circular Rims & General Curved Edges (`blend_curved.rs`)

Generalize `BlendSection` with:
- `Flat { dist_a: f64, dist_b: f64, side: f64 }`
- `FlatAngle { dist: f64, angle_rad: f64, ref_is_a: bool, side: f64 }`

At each station `(e, t, ga, gb)`:
1. Solve `(e)` on `fa = 0, fb = 0, t . (e - v) = 0`.
2. For `FlatAngle`, compute the local wedge angle `beta = acos(dot(dir_a, dir_b))`, verify `beta + angle_rad < pi - 1e-4`, and compute `d_other = dist * sin(angle_rad) / sin(beta + angle_rad)`.
3. Solve `spring_a` on `fa = 0` at chord distance `dist_a` and `spring_b` on `fb = 0` at chord distance `dist_b` in the normal plane `t . (x - e) = 0`.
4. Author ruled linear sections (`meridian_chords = 1` or `ARC_CHORDS` along end meridian) interpolated as a cubic B-spline `RationalNet`, refining `sub_n` up to `MAX_SUBSTATIONS` until `CANAL_TARGET` and `support_chart` shared-edge agreement are satisfied.

---

## 4. Exact `ResultTable` Quadrature & Typed R6 Refusals

- **Quadrature:** All planar faces (including bevel faces and corner triangles), exact `Cone` rim bands (via `AnalyticChart::Cone`), and cubic B-spline `Rational` bands are integrated via `ResultTable::exact_volume_and_area`, setting `exact_available = true`.
- **Typed R6 Refusals (`RefusalKind::AssemblyNonManifold`, `Backing::NotBuilt`):**
  - Non-positive or non-finite distances / out-of-range angle (`angle <= 0` or `beta + angle >= pi - 1e-4`).
  - `reference` mismatch (matches 0 or 2 supports).
  - Contact curve inversion along `sp.tangent` (`<= 1e-6 * scale_ref`).
  - Planar face/hole collapse or self-intersection (`validate_trimmed_planar_face` enforced on ALL planar faces in both `blend_rewrite.rs` and `blend_curved.rs`).
  - Curved support chart overrun (`invert_on_net` off-surface `> 1e-7 * scale` or loop area inversion/self-intersection).
  - Periodic rim overrun (`cyl_extent <= d_cyl + tol` or `r_plane <= tol`).

---

## 5. Verification & BRepBench Un-Waiving

- Fixtures in `truck123d/tests/two_distance_chamfer.rs` covering `chamfer/box-two-distance`, `chamfer/sector-rim-distance-angle` across multiple `BREP_BENCH_PARAMS` probes against exact Pappus volume/area, `reference` flip, degree-2/3 asymmetric corners, and overrun R6 refusals.
- `tools/brepbench/cases.py`: move `two_distance_chamfer` into `CAPABILITY_IMPLEMENTED_STRATA` with `expected_outcome="ok"`.
- `parity/look_brepbench_ocp.parity.bth.toml` & `parity/look_bathos_adapter.py`: un-waive `two_distance_chamfer` (grading `use-facts-scalar` + `use-facts-bbox` against regenerated Session-3 OCP `sealed_dump.v1`).
