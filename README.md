# look

`look` is a native Rust **3D renderer** and **constructive CAD kernel** (`truck123d` / `truck-shapeops`) in one workspace:

- **Native renderer (`look`)** — renders **GLB/glTF, STL, and STEP** models directly to PNGs, multi-view GPU atlases, or a self-contained offline HTML viewer via `wgpu` (DX12 / Vulkan / Metal). No browser, Electron shell, VTK layer, or external STEP converter.
- **Constructive CAD kernel (`truck123d` + `truck-shapeops`)** — flat N-ary CSG Booleans, lazy procedural `SurfaceDag` / `ImplicitArc` geometry, variable-radius rolling-ball fillets, guided RMF lofts, analytic & self-intersecting shelling, and declarative morphology (`morph_open` / `morph_close`), driven either from Rust or from Python via `build123d` syntax (`corpus/ttc/door.py`).

<p align="center">
  <img src="docs/images/f1-showroom-turntable.gif" width="760" alt="Formula 1 concept car — 27 subsystems, 1.73M triangles built by truck123d in true color and rendered as a smooth 60-frame 90-degree dark-room showroom sweep by look">
</p>

<p align="center">
  <img src="docs/images/f1-occt-vs-look.png" width="760" alt="Side-by-side comparison of the complete 27-subsystem Formula 1 car: OCCT (build123d, 3.61M tris, 18m 36s) vs LOOK (truck123d, 1.73M tris, 1m 25s, 13.1x faster)">
</p>

**Headline end-to-end demo (Formula 1 concept car — 27 subsystems, 1.73M triangles, release builds on RTX 5050 DX12):**

| Stage | OCCT / F3D 3.5 | `truck123d` + `look` (`release`) | Result |
|---|---|---|---:|
| **Full 27-subsystem Formula 1 car** (build + tess, 1t vs. 1t) | `1,115.6 s` (`18m 36s`, `3.61M` tris) | **`85.2 s`** (`1m 25s`, `1.73M` tris, `0` invalid edges) | **13.1× faster · 0.48× tris** |
| **Hardest F1 shells:** `monocoque` / `engine_cover` / `sidepods` | `175.9 s` / `171.7 s` / `258.1 s` | **`0.41 s`** / **`5.80 s`** / **`7.76 s`** | **30–429× faster** |
| **55-row 3-corpora census** (`f1` + `falcon_heavy` + `hypercar`, 1t) | `472.85 s` | **`111.4 s`** (`55/55`, `0` invalid edges) | **4.24× faster** |
| **`hypercar/body` paired build + tess** (1t vs. 1t) | `154.31 s` | **`8.29 s`** (`8.10 s` build + `0.19 s` tess) | **18.6× faster** |
| **60-frame 90° F1 showroom sweep** (`800×450`, AA PBR, 1.73M tris) | — | **`1.04–2.16 s` total** (~`17–36 ms`/frame in one `look run`) | Native GPU pass |
| **`core_xy.step` STEP → PNG** (5,623 faces, 512×512) | `6,442 ms` (F3D/OCCT) | **`2,005 ms`** (`look` native STEP) | **3.21× faster** |
| **12-blade centrifugal impeller** (24 variable-radius root fillets) | Full radii: **FAILED**; scaled: `114.2 s` (`9.46 s` `MakeFillet`) | **`33.0 ms`** median fresh-process (full radii) | **~287×** vs. scaled `MakeFillet` |

<p>
  <img src="docs/images/f1-iso-showroom.png" width="460" alt="Formula 1 concept car — 1600x900 dark-room showroom spotlight render at 80% frame occupancy">
  <img src="docs/images/centrifugal-impeller-pbr-atlas.png" width="300" alt="12-blade centrifugal compressor impeller with 24 variable-radius root fillets built by truck123d in 33 ms and rendered by look">
</p>

*Left: `1600×900` dark-room showroom render of the complete F1 car (`look --material-mode source --antialias`). Right: 12-blade centrifugal impeller with 24 variable-radius root fillets (`33.0 ms` in `truck123d`, 2×2 PBR atlas).*

<img src="docs/images/damaged-helmet-look-vs-f3d.png" width="640" alt="Khronos Damaged Helmet rendered side by side by look and F3D 3.5">

---

## Install

Linux and macOS:

```sh
curl -fsSL https://raw.githubusercontent.com/stefangolas/look/main/install.sh | sh
```

Windows PowerShell:

```powershell
irm https://raw.githubusercontent.com/stefangolas/look/main/install.ps1 | iex
```

Or build from source:

```console
cargo build --release --locked
```

See [docs/INSTALLATION.md](docs/INSTALLATION.md) for version pinning and release archives.

---

## Usage at a glance

### 1. Render a PNG or multi-view GPU atlas (GLB, STL, STEP)

The `render` subcommand is implied when the first argument is a model path. STEP files are tessellated natively inside the binary:

```console
# Quick smoke test using the included fixture
look tests/fixtures/triangle.stl --output triangle.png --json

# Single isometric view (GLB, STL, or STEP)
look model.glb --view iso --resolution 1024x1024 --output render.png --json
look part.step --view iso --output part.png --json

# 2x2 multi-view atlas in one GPU pass (--resolution is per tile)
look part.step --views front,right,top,iso --atlas 2 --resolution 512x512 --output views.png --json

# Full PBR source materials + antialiasing + orthographic camera
look model.glb --material-mode source --antialias \
  --views front,right,top,iso --camera orthographic \
  --resolution 512x512 --atlas 2 --output pbr_views.png --json
```

Use `--material-mode technical` (default) when only geometry matters — it skips texture decode and upload. Use `--material-mode source` for PBR materials and STEP styled-item colours. Use `--preset f3d-match` only when matching F3D 3.5 framing and lighting.

### 2. Inspect geometry metadata (no GPU required)

```console
look inspect model.glb --json
look doctor --json
```

### 3. Open an interactive offline 3D viewer

Generate a single self-contained HTML viewer (drag to orbit, scroll to zoom, works offline with no server):

```console
# Write and open in your default browser
look model.glb --gui --material-mode source --view iso --output model_viewer.html --json

# Write the viewer file without opening a browser
look ui part.step --output part_viewer.html --json
```

### 4. Reuse a GPU-resident scene across many renders

Avoid repeated parsing, texture decoding, and GPU upload during iterative inspection:

```console
look persist assembly.glb --material-mode source --ttl 600 --json
look render --session SESSION_ID --views front,right,top,iso --atlas 2 --output views.png --json
look inspect --session SESSION_ID --json
look close SESSION_ID --json
```

Manage the local loopback server with `look sessions --json`, `look server status --json`, and `look server stop --json`.

### 5. Run repeatable YAML render jobs

```console
look run examples/technical.yaml --json
```

```yaml
version: 1
scene:
  source: assembly.glb
  up_axis: y
render:
  resolution: [1024, 1024]
  material_mode: technical
  background: "#252525"
  antialias: false
  atlas_columns: 2
lighting:
  preset: technical
  ambient: 0.35
  direction: [-1, -2, -3]
  intensity: 0.85
  color: "#ffffff"
views:
  - id: front
    type: orthographic
    direction: [0, 0, 1]
  - id: iso
    type: perspective
    direction: [1, 1, 1]
output:
  directory: renders
  naming: "{view}.png"
```

Unknown YAML fields fail validation. Every subcommand also exposes built-in help (`look --help`, `look render --help`, `look persist --help`).

---

## Signature example: Formula 1 end to end (`truck123d` + `look`)

Existing `build123d` scripts run through the kernel via `corpus/ttc/door.py` — see [docs/PYTHON_API.md](docs/PYTHON_API.md) for all 71 exported operations and `truck123d` PyO3 bindings, and [docs/REFUSALS.md](docs/REFUSALS.md) for the refusal schema.

The full **28-subsystem, 815-member Formula 1 concept car** (`corpus/ttc/trees/f1/src`) is vendored in this repository and runs directly on our constructive kernel via `corpus/ttc/door.py` using unmodified `build123d` Python syntax — emitting both a colored indexed GLB and a fingerprint STL:

```console
# 1. Build F1 subsystems directly on the truck123d kernel (no external CAD install needed)
python corpus/ttc/door.py --engine truck corpus/ttc/trees/f1/src \
  lib.front_wing build_front_wing "[]" front_wing.stl --glb front_wing.glb

python corpus/ttc/door.py --engine truck corpus/ttc/trees/f1/src \
  lib.monocoque build_monocoque "[]" monocoque.stl --glb monocoque.glb

python corpus/ttc/door.py --engine truck corpus/ttc/trees/f1/src \
  lib.power_unit build_power_unit "[]" power_unit.stl --glb power_unit.glb

# 2. Render a 2x2 PBR atlas PNG in a single GPU pass
look front_wing.glb --views front,right,top,iso --atlas 2 --resolution 512x512 \
  --material-mode source --output front_wing_atlas.png --json

# 3. Or open it in the self-contained interactive offline HTML viewer
look ui front_wing.glb --performance --json
```

All 28 F1 subsystems (`front_wing`, `nose`, `monocoque`, `halo`, `cockpit`, `sidepod_{left,right}`, `engine_cover`, `airbox`, `floor`, `diffuser`, `power_unit`, `drivetrain`, `rear_wing`, `drs_{flap,actuator}`, `beam_wing`, `suspension_{front,rear}`, `corner_{fl,fr,rl,rr}`, `steering_rack`, `track_rod_{left,right}`, `details`) construct cleanly on the release kernel with `0` invalid boundary edges.

To fetch the rest of the pinned upstream `earthtojake/text-to-cad` assemblies (`hypercar`, `falcon_heavy`, `motorbike`, `f14d`, `qdd_actuator`, etc.) into gitignored `.cache/ttc/`:

```console
python scripts/fetch_ttc.py
```

### Native Rust C3 example — 12-blade centrifugal impeller

To exercise the kernel directly from Rust (twisted bicubic `RationalNet` blades on a quarter-torus hub + 24 variable-radius root fillets solved in `33.0 ms` via `SurfaceDag` + procedural rolling-ball canals):

```console
cargo run --release --locked -p truck123d --example centrifugal_impeller -- impeller.glb
look impeller.glb --views front,right,top,iso --atlas 2 --resolution 512x512 \
  --material-mode source --output impeller.png --json
```

---

## Measured performance (release builds)

All numbers below come from authoritative `target/release` thin-LTO builds on one physical Windows x64 machine (`NVIDIA GeForce RTX 5050 Laptop GPU`, DX12); see [docs/BENCHMARKS.md](docs/BENCHMARKS.md) for raw samples, hardware fingerprints, and methodology.

| Workload | Baseline | `look` / `truck123d` (`release`) | Result |
|---|---|---|---:|
| 6 glTF samples (fresh process) | F3D 3.5 | `look` | **1.40×** geomean faster (up to **5.94×** on 10.8M-tri Sponza foliage) |
| `core_xy.step` (5,623 faces, 512×512) | F3D 3.5 / OCCT (`6,442 ms`) | `look` (`2,005 ms`) | **3.21×** faster |
| Resident 4-view 512 px atlas | Three.js WebGL2 (`22.5 ms`) / WebGPU (`27.3 ms`) | `look persist` (`8.94 ms`) | **2.5–3.1×** faster |
| 55-row 3-corpora CAD census (1t vs. 1t) | OCCT (`472.85 s`) | `truck123d` (`111.4–130.3 s`, `55/55`, `0` invalid edges) | **3.6–4.2×** faster |
| `hypercar/body` paired build + tess (1t vs. 1t) | OCCT (`154.31 s`) | `truck123d` (`8.29 s`) | **18.6×** faster |
| 12-blade centrifugal impeller (24 variable fillets) | OCCT: full radii **FAILED**; scaled radii `114.2 s` (`9.46 s` `MakeFillet`) | `truck123d` (`33.0 ms` median fresh-process, full radii) | **~287×** vs. scaled `MakeFillet` |

---

## Repository layout

```text
src/            Native `look` CLI, scene compiler, STEP importer, wgpu renderer, HTML viewer
tests/          Renderer, STEP, assembly, geometry-fingerprint, and GPU smoke tests
truck123d/      Constructive CSG IR, leaf realization, ResultTable bridge, Python bindings & examples
vendor/truck/   Vendored geometric kernel (`truck-shapeops` N-ary Boolean/blend/shell core + STEP/mesh stack)
corpus/         `door.py` build123d adapter, vendored F1 scripts, manifests, and offline test pins
scripts/        Corpus fetcher (`fetch_ttc.py`), diagnostic log tools, and regression scripts
docs/           Installation, benchmarks, refusal schema, and active kernel specifications
```

---

## Development

Two build profiles separate fast iteration from measured release builds:

```console
# Fast inner loop (opt-level 2, incremental, artifacts in target/quick/)
cargo qcheck
cargo qbuild
cargo qtest

# Authoritative release (thin LTO, codegen-units=1, artifacts in target/release/)
cargo build --release --locked
```

Never quote `target/quick/` builds for performance numbers. Before committing, run:

```console
cargo fmt --all -- --check
cargo check --locked --all-targets
cargo test --locked --all-targets
cargo test --release --test gpu_smoke -- --ignored --nocapture --test-threads=1
```

See [docs/CROSS_PLATFORM_TESTING.md](docs/CROSS_PLATFORM_TESTING.md), [docs/CONSTRUCTIVE_CLOSURE_BUILD_SPEC.md](docs/CONSTRUCTIVE_CLOSURE_BUILD_SPEC.md), and [AGENTS.md](AGENTS.md).

Licensed under MIT or Apache-2.0.
