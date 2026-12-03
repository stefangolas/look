# Python API Reference (`truck123d` & `corpus/ttc/door.py`)

This document is the current, authoritative reference for the two Python layers that drive the constructive geometry kernel:

1. **Authoring layer (`corpus/ttc/door.py`)** — a `build123d`-compatible Python API (**73 exported names**) that records declarative CSG trees, executes them through `truck123d`, and exports colored GLBs / STLs.
2. **Native extension module (`truck123d`)** — the PyO3 Rust module (`truck123d/src/lib.rs`, `truck123d/src/python.rs`) exposing realization, persistent `ResultTable` queries, 2D analytic/spline offsets, RMF frames, and GLB/STL emission.

> **Note:** [docs/PY_BRIDGE_CONTRACT.md](PY_BRIDGE_CONTRACT.md) is a frozen historical contract (2026-09-05) for the retired `truck_shapeops::facade` layer. Use this document for all active development and agent authoring.

---

## 1. Quick Start

### Run an existing `build123d` script via `door.py`

```console
python corpus/ttc/door.py --engine truck corpus/ttc/trees/f1/src \
  lib.front_wing build_front_wing "[]" front_wing.stl --glb front_wing.glb
```

### Author a part in Python (`build123d` syntax)

```python
import build123d as bd

# Constructive primitives, Booleans, fillets, shelling, and morphology
body = bd.Box(80, 50, 24) - bd.Cylinder(12, 30)
top_edges = body.edges().filter_by(bd.Axis.Z)
filleted = bd.fillet(top_edges, radius=2.5)

# Shell inward with planar top opening, or run C5 morphology
shelled = bd.offset(body, -3.0, openings=body.faces().sort_by(bd.Axis.Z)[-1])
opened = bd.morph_open(body, radius=2.0)

# Attach client metadata (propagated to GLB export)
filleted.label = "housing"
filleted.color = "#850b0a"
```

Every unmapped attribute on the drop-in `bd` module raises a typed `truck123d.Refused` exception with `refusal_code = "E_UNMAPPED_NAME"` rather than an untyped `AttributeError` (see [docs/REFUSALS.md](REFUSALS.md)).

---

## 2. High-Level Authoring API (`corpus/ttc/door.py`, 73 Exported Names)

### 2.1 3D Analytic Primitives

| Name | Signature | Behavior & Notes |
|---|---|---|
| `Box` | `Box(length, width, height, mode=None, align=None)` | Axis-aligned box (centered by default; respects `Align` & active `BuildPart` mode) |
| `Cylinder` | `Cylinder(radius, height, rotation=(0,0,0), mode=None, align=None)` | Right circular cylinder along Z by default |
| `Sphere` | `Sphere(radius, mode=None)` | Exact sphere centered at origin (supports coaxial sphere-in-cylinder set absorption) |
| `Cone` | `Cone(bottom_radius, top_radius, height, mode=None, align=None)` | Frustum or pointed cone along Z |
| `Torus` | `Torus(major_radius, minor_radius, major_angle=360.0, mode=None)` | Full or partial torus around Z |

### 2.2 2D Curves, Profiles & Sketches

| Name | Signature | Behavior & Notes |
|---|---|---|
| `Line` | `Line(p0, p1)` | Straight line edge |
| `Polyline` | `Polyline(*points, close=False)` | Ordered chain of straight edges |
| `FilletPolyline` | `FilletPolyline(*points, radius, close=False)` | Polyline with circular corner fillets |
| `Polygon` | `Polygon(*points)` | Closed planar polygonal profile |
| `RegularPolygon` | `RegularPolygon(radius, side_count, rotation=0.0, major_radius=True)` | Regular $n$-gon profile |
| `Rectangle` | `Rectangle(width, height, rotation=0.0)` | Planar rectangle |
| `RectangleRounded` | `RectangleRounded(width, height, radius, rotation=0.0)` | Rounded rectangle profile |
| `Circle` | `Circle(radius)` | Exact closed circle |
| `Ellipse` | `Ellipse(x_radius, y_radius, rotation=0.0)` | Exact closed ellipse |
| `ThreePointArc` | `ThreePointArc(*points)` | Circular arc through 3 points |
| `CenterArc` | `CenterArc(center, radius, start_angle, arc_size)` | Circular arc by center, radius, and angles (degrees) |
| `Spline` | `Spline(*points, periodic=False)` | Smooth cubic interpolating spline curve |
| `Bezier` | `Bezier(*cntl_pnts, weights=None, mode=None)` | Non-rational / rational Bézier curve |
| `Helix` | `Helix(pitch, height, radius, center=(0,0,0), direction=(0,0,1), cone_angle=0.0, lefthand=False)` | Exact cylindrical or conical helix path |
| `SlotOverall` | `SlotOverall(width, height, rotation=0.0)` | Stadium slot by overall width & height |
| `SlotCenterToCenter` | `SlotCenterToCenter(center_separation, height, rotation=0.0)` | Stadium slot by arc center distance |
| `SlotCenterPoint` | `SlotCenterPoint(center, point, height, rotation=0.0)` | Stadium slot by center & end point |
| `SlotArc` | `SlotArc(*args)` | Arc-shaped slot |
| `make_face` | `make_face(*objs)` | Planar `Face` bounded by one or more closed wires/contours (supports holes) |
| `make_hull` | `make_hull(*args)` | Planar 2D convex hull over coplanar circles |

### 2.3 Sweep, Extrude, Loft, Revolve & Draft

| Name | Signature | Behavior & Notes |
|---|---|---|
| `extrude` | `extrude(shape, amount, both=False, mode=None)` | Extrude planar face/sketch along its normal (`both=True` symmetric) |
| `revolve` | `revolve(shape, axis=None, revolution_arc=360.0, start_angle=0.0)` | Revolve planar profile around `Axis` (full or partial arc) |
| `sweep` | `sweep(section=None, path=None, mode=None, closed=False)` | Sweep section along path (Double-Reflection RMF via `bd_compute_rmf`) |
| `loft` | `loft(*sections, ruled=False, mode=None, closed=False)` | Smooth or ruled multi-section loft (supports guide rails/centerline & apex lofts with `LOOK_LOFT_APEX=1`) |
| `draft` | `draft(profile, height, angle=0.0, both=False)` | **C5 ergonomics:** extrude planar profile with ruled draft angle (degrees) |
| `thicken` | `thicken(to_thicken, amount, normal_override=None, both=False)` | Thicken a **planar** `Face` along its normal (curved open-sheet thickening not yet wired; refuses typed) |

### 2.4 Booleans, Blends, Shelling, Morphology & Transforms

| Name / Operator | Signature | Behavior & Notes |
|---|---|---|
| `+`, `-`, `&` | `a + b`, `a - b`, `a & b` | Union, difference, intersection; normalized by `csg::normalize` into flat N-ary `BoolFn` |
| `fillet` | `fillet(edges, radius)` | Constant-radius analytic & curved rolling-ball fillet (`TreeNode::BlendRewrite` over persistent `ResultTable`) |
| `chamfer` | `chamfer(edges, length, length2=None, angle=None, reference=None)` | Equal-distance / asymmetric planar & cylindrical chamfer (`TreeNode::BlendRewrite`) |
| `offset` | `offset(objects, amount, openings=None, kind=None)` | 2D planar face offset (M1/M6 `bd_offset2d`) **or** 3D solid shelling (`TreeNode::ShellRewrite`: `auto`, `local`, `global_miter`, `global_round`; `openings` takes planar realized face refs) |
| `morph_open` | `morph_open(part, radius)` | **C5 declarative opening:** $(M \ominus B_r) \oplus B_r$ via `ShellRewriteMode::MorphOpen` with full Boolean re-entry |
| `morph_close` | `morph_close(part, radius)` | **C5 declarative closing:** $(M \oplus B_r) \ominus B_r$ via `ShellRewriteMode::MorphClose` with full Boolean re-entry |
| `split` | `split(objects=None, bisect_by=None, keep=Keep.TOP, mode=None)` | Half-space plane split (`Keep.TOP`, `Keep.BOTTOM`, `Keep.BOTH`) |
| `mirror` | `mirror(shape, about=None, mode=None)` | Mirror across a `Plane` |
| `scale` | `scale(objects, by)` | Uniform or per-axis scaling about world origin (uniform scale also distributes across Boolean, BlendRewrite, ShellRewrite, and Compound results) |

### 2.5 Frames, Placement, Builders, Joints & Selection

| Category | Exported Names | Key Notes |
|---|---|---|
| **Geometry & Metadata Carriers** | `Vertex`, `Vector`, `Color`, `Axis`, `Edge`, `Wire`, `Face`, `Shape`, `Part`, `Solid`, `Compound` | Pure `.moved(loc)` returns a copy without mutating the prototype; `Compound.children` & `_Shape.shape` work uniformly; `.label` & `.color` survive placement |
| **Frames & Transforms** | `Location`, `Plane`, `Pos`, `Rot`, `Rotation`, `Align` | `Location()` (0-arg) returns the identity frame; `Pos(x,y,z) * Rot(rx,ry,rz)` composes right-to-left |
| **Context Builders** | `BuildPart`, `BuildSketch`, `Locations`, `PolarLocations`, `GridLocations`, `add`, `Mode` | Standard `build123d` `with bd.BuildPart():` / `Mode.ADD` / `Mode.SUBTRACT` / `Mode.INTERSECT` |
| **Joints** | `RigidJoint`, `RevoluteJoint` | Assembly kinematic attachment frames |
| **Selectors & Enums** | `GeomType`, `SortBy`, `Keep`, `Kind`, `Transition` | On realized shapes (`_REALIZE=True`), `.edges()`, `.faces()`, `.vertices()`, `.filter_by(...)`, `.filter_by_position(...)`, `.sort_by(...)`, `.group_by(...)` query the authoritative `ResultTable` via `bd_realize_edges` / `bd_realize_faces` |
| **Export** | `export_stl(part, path, tolerance=None, angular_tolerance=None)` | Writes binary STL via kernel tessellation; `door.py --glb <path>` exports colored indexed GLB |

---

## 3. Native PyO3 Extension Module (`truck123d`)

Defined in [`truck123d/src/lib.rs`](../truck123d/src/lib.rs) and [`truck123d/src/python.rs`](../truck123d/src/python.rs). All geometry calls release the Python GIL (`gil::with_kernel_gil_released`) and map kernel refusals to typed exceptions (never panicking across FFI).

### 3.1 Exceptions & Types

| Export | Kind | Description |
|---|---|---|
| `TruckError` | Exception | Base exception for all `truck123d` errors |
| `Refused` | Exception (`TruckError`) | Typed kernel or authoring refusal; carries `.payload` (`{kernel, client, extensions}`), `.refusal_code`, `.typed = True` |
| `Unresolved` | Exception (`TruckError`) | Typed unresolved decision carrying witness / ledger payload |
| `TruckSolid` | Class | Opaque kernel handle carrying `.kind` |

### 3.2 Core Realization & Geometry Functions (Active)

| Function | Signature | Returns (JSON string) |
|---|---|---|
| `bd_realize` | `bd_realize(tree_json: str) -> str` | Realizes a `TreeNode` JSON through R0–R6 and returns outcome, stage timings, and refusal/result metadata |
| `bd_realize_facts` | `bd_realize_facts(tree_json: str) -> str` | Realizes (cached by tree JSON) and returns authoritative `ResultTable` volume, area, bbox, face/edge counts |
| `bd_realize_edges` | `bd_realize_edges(tree_json: str) -> str` | Returns authoritative logical `EdgeHandle` manifest (`id`, endpoints, midpoint, length, curve `GeomType`, adjacent faces) |
| `bd_realize_faces` | `bd_realize_faces(tree_json: str) -> str` | Returns authoritative logical `FaceId` manifest (`id`, centroid, normal, area, surface `GeomType`, bounding edges) |
| `bd_realize_glb` | `bd_realize_glb(tree_json: str, path: str, deflection=0.02, surface_tol=None) -> str` | Realizes (cached) and writes an indexed binary `.glb` with adaptive shared-edge + curved-face interior tessellation (`{"ok": true, "parts": N, "triangles": M, "accuracy": {...}}`). Setting `surface_tol` applies an end-to-end error budget across fitting, construction `Policy`, and tessellation |
| `bd_realize_accuracy` | `bd_realize_accuracy(tree_json: str, surface_tol=0.01) -> str` | Runs adaptive curved-surface tessellation under `surface_tol` and returns the end-to-end `AccuracyReport` (`requested_budget`, `max_fit_error`, `max_construction_error`, `max_tessellation_error`, `total_error`, `worst_part`, `worst_face`, `curved_faces`, `edge_subdivisions`, `interior_points_added`, `within_budget`, `grade`) |
| `bd_offset2d` | `bd_offset2d(request_json: str) -> str` | M1/M6 exact 2D planar offset over `Line`, `Arc`, and `Spline2` contours (round Euclidean vs. miter/bevel joins) |
| `bd_compute_rmf` | `bd_compute_rmf(request_json: str) -> str` | M4 Double-Reflection Rotation-Minimizing Frames along a 3D path |

### Variable-radius canals and guided polygon lofts

Both corpus aliases expose `bd.variable_fillet(left, right, *, signs, fixed_idx,
stations, seed, radius, corner=None)`. The native binding takes the same fields
as one JSON object in `truck123d.bd_variable_fillet(request_json)`.

Supply two support dictionaries. Analytic supports use `kind` of `plane`,
`cylinder`, `cone` or `torus` and a right-handed orthonormal frame. A bicubic
support takes a 4 by 4 `grid[v][u]` of XYZ poles with optional positive
`weights[v][u]`. A general multi-span B-spline support uses `kind="bspline"`
with `degree_u`, `degree_v`, clamped `knots_u`, `knots_v`, `grid[v][u]`, and
optional positive `weights[v][u]`. The seed contains both UV pairs and an initial radius.
`fixed_idx` selects one of the four UV coordinates. The increasing stations
are values of that coordinate, and the radius polynomial coefficients run
from constant term upward. Signs select each side of the supports.

The result includes the floating-point grade, converged contact pairs,
residuals, and characteristic circle frames. A third support passed as
`corner=dict(support=..., sign=..., uv=..., at_end=True)` also returns the
spherical corner contacts, inherited seeds and three boundary arcs. The OCCT
reference evaluates OCP surfaces and independently solves the contact equations.
The operation returns geometry data. Construct a solid explicitly to export
it through `bd_realize_glb`. See `corpus/ttc/tests/impeller_parity.py`.

For `loft(..., centerline=..., rails=...)`, supply polygon faces in local XY
when using a centerline. Pass an ordered XYZ station sequence for the spine.
The first local axis is projected world X (world Y near the X pole). Rotation-
minimizing frames transport the profiles. Optional polyline rails run in world
coordinates, one per polygon vertex, all sampled at the common stations.
Rails must pass through each specified profile. The resulting panels are ruled
between consecutive stations. With rails alone, profiles are in world coordinates.

### Compressor model and display tessellation

The same `assembly.compressor_module()` entry builds through either corpus
alias. `faceted_solid(vertices, faces, nets=None, face_nets=None)` and
`brep_solid(vertices, faces, nets, face_nets)` take a closed indexed boundary
with outward-oriented faces and optional rational B-spline surface carriers
(`RationalNet` + per-face `loop_uv` + recorded `fit_error`) on curved faces.
Each compressor blade side carries an adaptively fitted multi-span cubic
B-spline surface (fit error `<= 0.002 mm`) through construction; the general
realized GLB path (`bd_realize_glb(..., surface_tol=0.01)` /
`bd.realize_accuracy(obj, 0.01)`) subdivides shared curved topological edges
once and adaptively refines curved face interiors with a metric-scaled 2D CDT
so the combined fit + construction + tessellation bound meets the requested
end-to-end budget without cracking seams.

Run the following in a fresh Python process from the worktree with the staged
extension on `PYTHONPATH`. For an OCCT run set `door.ENGINE = "occ"` before
calling `run_entry`.

```python
import json, sys
sys.path.insert(0, "corpus/ttc")
import door
import truck123d

door.ENGINE = "truck"
assembly = door.run_entry("corpus/ttc/trees/gas_turbine/src", "assembly", "compressor_module", [])
truck123d.bd_realize_glb(json.dumps(assembly._node()), "compressor.glb")
```

Choose a display tolerance for the **closest intended view**. In an orthographic
view spanning 100 mm at 512 pixels, a quarter pixel corresponds to about
0.049 mm. The default review export uses 0.02 model units (0.02 mm in this model). An enlarged detail view may need
a smaller tolerance.

A positive GLB deflection controls angular sampling on standalone cylinders,
cones, spheres, tori and revolved profiles. The display mesh carries explicit
vertex normals, split at 45-degree creases. Results of Boolean operations use
their realized boundary. A polyhedral input retains its authored facets.
For a curved blade, sample the source surface at sufficient chordwise and
spanwise resolution to resolve its silhouette. Rerender with half the
deflection and denser source sampling at the same camera and resolution.
Compare the silhouette, curved highlights and machined edges.
The two-argument call and the truck door?s standard GLB export use the review settings.
Pass a positive `deflection` (or CLI `--deflection`) to override the display density.
Pass `deflection=None` directly to `bd_realize_glb` for the original boundary triangulation.

### 3.3 Legacy / Diagnostic Exports

- `bd_facts(tree_json)`, `bd_stl(tree_json, path, deflection)`, `bd_glb(tree_json, path, deflection)` — legacy bridge executor entrypoints (retained for existing `door.py` CLI flows).
- `facade_submit(payload_json)`, `marshal_refused(payload_json)`, `marshal_unresolved(payload_json)`, `kernel_evidence_compose(a_json, b_json)` — low-level marshaling and contract test helpers.
- `set_flux_arm_enabled(enabled: bool)`, `flux_arm_census()` — diagnostic producer counters.

---

## 4. Known Boundaries (Honest Scope)

| Feature | Current Python API Status |
|---|---|
| Constant-radius analytic & curved fillets (`fillet`), chamfers (`chamfer`), analytic + global shelling (`offset`), `morph_open`, `morph_close`, `draft`, guided/apex lofts, N-ary Booleans | **Supported end-to-end** |
| C3 variable-radius rolling-ball contacts and three-support corners | Both corpus backends expose `variable_fillet`. The result contains section and corner geometry for constructing trims and lofts. |
| **Curved opening faces in `offset` / `ShellRewrite`** | Planar opening faces only at top level; curved opening dispatch pending |
| **Curved open-sheet `thicken`** | Planar `Face` only in `door.py`; curved-sheet thickening (`TreeNode::ThickenSheet`) not yet wired |
| **Per-part color & label propagation in `bd_realize_glb`** | **Supported end-to-end** — `Part`, `Group` inheritance, `Boolean`, `BlendRewrite`, and `ShellRewrite` propagate client sRGB color & label constitutively through `SolidMember` into emitted GLB materials & node names |
