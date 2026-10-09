# WORK PACKET BC-SHIM-1B - shim amendment 2: SplineFaceCarrier moves to truck-geometry (resolves the dependency cycle BC-020 caught)

Status: **READY** (authored 2026-10-09). Class: contract move (BC-SHIM-1A
amendment). Why: BC-020 correctly stopped SPEC_GAP —
`recognize_spline_surface` cannot live in `truck-geometry/src/recognize.rs`
with return type `SplineFaceCarrier` while the carrier lives in
truck-evidence: `truck-evidence` depends on `truck-geometry`, so the
prescribed signature would close a Cargo cycle. The carrier is a GEOMETRY
type (it wraps `BSplineSurface<Vector4>`, a truck-geometry type); it
belongs in truck-geometry. truck-evidence's seam trait imports it upward
(the existing dependency direction). Nothing consumes the carrier yet
(BC-020/BC-030 stopped before work), so the move is clean.

## Task

1. Move `SplineFaceCarrier` + `Periodicity` (+ their refusing
   constructors and serde derives) from
   `vendor/truck/truck-evidence/src/contact/spline_pair.rs` to
   `vendor/truck/truck-geometry/src/spline_carrier.rs` (new module,
   wired into truck-geometry's lib). Doc-comments move verbatim, with a
   provenance line: "BC-SHIM-1A froze this in truck-evidence; BC-SHIM-1B
   moved it to truck-geometry (the dependency cycle BC-020 caught:
   evidence depends on geometry, so geometry cannot name evidence
   types)."
2. `spline_pair.rs` keeps `SplineSplineSsiEntry`, the registry, and the
   outcome types; it now `use`s the carrier from truck-geometry. Any
   re-export for compatibility (`pub use truck_geometry::spline_carrier::
   SplineFaceCarrier;`) is allowed — verify no other consumer exists
   first (tree-wide grep; BC-020/030 stopped before work).
3. Tests: move the carrier tests from
   `truck-evidence/tests/bc_shim_1a_spline_pair.rs` into a new
   `truck-geometry/tests/bc_shim_1b_spline_carrier.rs`; the seam/registry
   tests stay in truck-evidence. All suites green; existing evidence
   tests unchanged except the moved carrier tests.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the
queue shim). Do not invoke cargo by absolute path; do not unset the shim.
New modules carry `#![deny(clippy::unwrap_used)]` (H-1). Float
comparisons: `// H-3` same line. Results at the WORKTREE ROOT as
`RESULT.json`. COMMIT BEFORE writing RESULT.json.

## Done-when

1. fmt green; `cargo check -p truck-geometry -p truck-evidence --locked
   --all-targets` green; clippy clean on the diff; workspace `cargo check
   --locked --all-targets` green.
2. `cargo test -p truck-geometry -p truck-evidence --locked` green
   (moved carrier tests + untouched seam tests + all existing suites).
3. RESULT.json at the WORKTREE ROOT, status "done". COMMIT FIRST.

```yaml
id:          BC-SHIM-1B
contract:    [BC-SHIM-1B]
class:       mechanical
crates:      [truck-geometry, truck-evidence]
needs:       []
depends_on:  [BC-SHIM-1A]
write_allow:
  - vendor/truck/truck-geometry/src/spline_carrier.rs
  - vendor/truck/truck-geometry/src/lib.rs
  - vendor/truck/truck-geometry/tests/bc_shim_1b_spline_carrier.rs
  - vendor/truck/truck-evidence/src/contact/spline_pair.rs
  - vendor/truck/truck-evidence/tests/bc_shim_1a_spline_pair.rs
  - loop/results/BC-SHIM-1B.json
read_allow:
  - docs/BOOLEAN_CONSTRUCTION_BUILD_SPEC.md
  - docs/BOOLEAN_CONSTRUCTION_PACKET_SET.md
tests_required: [vendor/truck/truck-geometry/tests/bc_shim_1b_spline_carrier.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'pub struct SplineFaceCarrier' vendor/truck/truck-evidence/src/contact/spline_pair.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'pub trait SplineSplineSsiEntry' vendor/truck/truck-evidence/src/contact/spline_pair.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'BSplineSurface' vendor/truck/truck-evidence/src/contact/spline_pair.rs"}
budget:      {turns: 12, ctx_tokens: 70000}
```
