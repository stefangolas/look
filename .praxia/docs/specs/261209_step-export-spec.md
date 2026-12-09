# Track 2 (`#7124`): STEP AP214 / AP242 Exact B-rep Export Spec

## 1. Goal & Scope
Export realized `truck123d` solids (`SolidSet` / `Realized` / `ResultTable`) to ISO 10303-21 Part 21 STEP files (`AP214` default, optional `AP242`) preserving exact analytic and rational B-rep surface carriers, exact 3D trim curves, shell/face/edge orientations, and multi-shell voids without lossy tessellation or silent faceted fallback.

## 2. Architecture & File Ownership
- `vendor/truck/truck-stepio/src/out/`:
  - `geometry.rs`: fix `CONICAL_SURFACE` to emit standard ISO 10303-42 two-scalar parameters `(radius, semi_angle)`, and fix `IntersectionCurve::fmt` surface index bug (`surface1_idx`).
  - `mod.rs`: add `StepSchema` (`Ap203`, `Ap214`, `Ap242`) and `StepDisplay::with_schema(...)` while keeping `StepDisplay::new` unchanged for existing callers.
  - `topology.rs`: add `StepShell::with_outer_bound(bool)`, `StepSolid::with_outer_bound(bool)`, and `StepModel::with_outer_bound(bool)` so AP214/AP242 B-rep export emits `FACE_OUTER_BOUND` for outer loops (`boundaries[0]`) and `FACE_BOUND` for interior holes (`boundaries[1..]`).
  - `assy.rs`: add `StepDesign::from_models(...)` (and optional part-attrs constructor) so multi-member `SolidSet` compounds serialize all solids cleanly under a single AP214/AP242 representation context.
- `truck123d/Cargo.toml`: add `truck-stepio = { path = "../vendor/truck/truck-stepio" }`.
- `truck123d/src/step_export.rs`: `ResultTable` / `SolidSet` -> exact STEP B-rep (`StepExportSurface` / `StepExportCurve` + `CompressedSolid`), schema/header emission, and typed `Refusal` mapping.
- `truck123d/src/realize/query.rs` & `truck123d/src/python.rs` & `truck123d/src/lib.rs`: expose `write_solid_set_step` / `solid_set_to_step_string` and Python `bd_realize_step(tree_json, step_path, schema="ap214")`.
- `tools/brepbench/run.py`: wire optional `[OUT.step]` CLI argument to `mod.bd_realize_step(tree_json, str(out_step))`.
- `truck123d/tests/step_export_roundtrip.rs`: round-trip parity suite (`bd_realize_step` -> `truck_stepio::r#in::Table` + `look::step` tessellation & topology checks + Linux `libtruck123d.so` Python staging).

## 3. Header, Schema, and Units (AP214 / AP242)
- Default schema: `AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }` (`"ap214"`).
- Optional schema: `AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF { 1 0 10303 442 1 1 4 }` (`"ap242"`).
- Representation context (`StepDesign` in `assy.rs`):
  - 3D `GEOMETRIC_REPRESENTATION_CONTEXT(3)` with `GLOBAL_UNIT_ASSIGNED_CONTEXT`:
    - `LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.)` (millimeters)
    - `PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.)` (radians)
    - `SOLID_ANGLE_UNIT() SI_UNIT($,.STERADIAN.)`
  - `UNCERTAINTY_MEASURE_WITH_UNIT(1.0E-6, ..., 'distance_accuracy_value', 'confusion accuracy')`.

## 4. Exact `ResultTable` Carrier Serialization
Every realized member MUST carry `realized.result_table() == Some(table)`. Each `ResultFace` maps by its `FaceCarrier`:

| `FaceCarrier` | STEP Entity | Orientation (`FACE_SURFACE.same_sense`) | Placement / Notes |
|---|---|---|---|
| `Plane { origin, normal, u_axis, v_axis }` | `PLANE` + `AXIS2_PLACEMENT_3D` | `.T.` (or `.F.` if loop normal opposes `normal`) | `z_axis = normal`, `x_dir = u_axis` orthogonalized. |
| `Cylinder { origin, axis, radius, outward_radial, .. }` | `CYLINDRICAL_SURFACE` + `AXIS2_PLACEMENT_3D` | `outward_radial` | `x_dir` oriented opposite patch centroid radial so patch stays clear of `theta = 0` seam. |
| `Cone { apex, axis, half_angle, outward_radial, .. }` | `CONICAL_SURFACE` + `AXIS2_PLACEMENT_3D` | `outward_radial` | `z_axis` oriented from `apex` toward the active face vertices; placed at `apex + z_min * z_axis` with `radius = z_min * tan(half_angle)` (or `apex` with `radius = 0.0` if touching apex) and `semi_angle = half_angle`. |
| `Sphere { center, radius, outward_radial, .. }` | `SPHERICAL_SURFACE` + `AXIS2_PLACEMENT_3D` | `outward_radial` | `x_dir = -normalize(patch_centroid - center)` and `z_axis` orthogonal to `x_dir` so patch interior stays at `u ~ pi/2, v ~ pi` away from poles and seam. |
| `Torus { center, axis, major_radius, minor_radius, outward_radial, net }` | `RATIONAL_B_SPLINE_SURFACE` (when `net.is_some()`) or `TOROIDAL_SURFACE` + `AXIS2_PLACEMENT_3D` | `outward_radial` (or `uv_area` when using `net`) | Uses exact non-periodic `[0, 1]^2` `RationalNet` patch when attached (avoids periodic `v = 0` seam wraparound without `PCURVE`s); otherwise emits `TOROIDAL_SURFACE` for `major_radius > minor_radius` and refuses spindle tori lacking `net`. |
| `Rational { net }` | `B_SPLINE_SURFACE_WITH_KNOTS` (unit weights) or `(BOUNDED_SURFACE() ... RATIONAL_B_SPLINE_SURFACE(...) ...)` | Matches `signed_uv_area(net.loop_uv())` cross-checked against loop outward normal | Control grid transposed from `i + control_u * j` to `control_points[i][j]` (`u` outer, `v` inner). |
| `Faceted` | **Refused (`RefusalUnsupported`)** | — | Never exports a tessellated fallback. |

## 5. Exact 3D Trim Curves & Seam Preservation
Every boundary loop edge `{u, v}` in `outer` and `holes` MUST receive an exact 3D curve (`edge_start != edge_end` so full periodic circles never collapse to zero-length arcs):
1. **Logical `EdgeCarrier::Line`**: `LINE` between `vertices[u]` and `vertices[v]`.
2. **Logical `EdgeCarrier::Circle { center, axis, radius, .. }`**: `CIRCLE` centered at `center` with `z_axis` oriented so `u -> v` traverses CCW around `+z_axis`, `x_dir = normalize(p_u - center)`. Multi-segment `Circle` chains keep existing patch-junction vertices so every arc is `< 180 deg`.
3. **Logical `EdgeCarrier::Polyline { points }`**:
   - If the chain spans internal degree-2 vertices (not shared by a third face), collapse those internal vertices into a single edge (splitting closed loops at midpoint into two open halves so `edge_start != edge_end`) and fit a smooth C2 cubic `B_SPLINE_CURVE_WITH_KNOTS` interpolating `points` (with Gauss-Newton midpoint projection onto analytic incident carriers when chord sag exceeds `1e-9 * scale`).
   - If only 2 endpoints exist (`points.len() == 2`), resolve via `RationalNet` iso-curve extraction (4) or planar `LINE` when both faces are planar.
4. **Smooth Patch Seams (`is_artificial` / adjacent `RationalNet` boundaries)**:
   - On `Cylinder` / `Cone` rulings: exact `LINE`.
   - On `Cylinder` / `Cone` parallel rings: exact `CIRCLE`.
   - On `Sphere` patches: exact great-circle `CIRCLE` through `(center, p_u, p_v)` when verified against the `RationalNet` iso-curve midpoint within `1e-9 * radius`.
   - On any `RationalNet` (`Torus`, `Rational`, `Blend`, `Loft`, `Lathe`, `Tube`): exact 1D rational B-spline iso-curve extracted at constant `u` or `v` and trimmed to `[t0, t1]` via Boehm knot insertion (`BSplineCurve<Point3>` or `NurbsCurve<Vector4>`).

## 6. Shell Partitioning, Holes, and Voids
- Face loops keep `FACE_OUTER_BOUND` for `outer` and `FACE_BOUND` for `holes`, all with `orientation = .T.` (matching `ResultTable`'s CCW outer / CW hole convention).
- Faces are partitioned into edge-connected closed shells:
  - Any open edge (`uses != 2`) or non-manifold edge refuses typed (`RefusalUnsupported` / `AssemblyNonManifold`).
  - Shells are classified by signed volume: positive-volume shells become `MANIFOLD_SOLID_BREP` solids; negative-volume shells (interior cavities from `ShellRewrite`) attach to their enclosing positive shell as `BREP_WITH_VOIDS` (`ORIENTED_CLOSED_SHELL(..., .T.)`).

## 7. Typed Refusals & Failure Modes
- Empty `SolidSet` or missing `ResultTable` (`realized.result_table().is_none()`) -> `RefusalNotBuilt` (`Stage::R9`, `RefusalKind::NotBuilt { link: "R9-step-export" }`).
- `FaceCarrier::Faceted`, non-finite coordinates/parameters, degenerate radius/angle, unrepresentable 2-point curved edge without iso-curve/analytic carrier, or open/non-manifold shell -> `RefusalUnsupported` (`Stage::R9`, `RefusalKind::TranscendentalCarrier` / `AssemblyNonManifold`).
- Invalid STEP schema tag or unwritable path -> `PyValueError` / `PyRuntimeError` at Python boundary; never panics across FFI.
