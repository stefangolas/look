# bd_bridge split plan — the module decomposition and its sequencing

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

*Authored 2026-10-12 from the full structural audit (line-range evidence
throughout; all anchors verified at the then-HEAD). Prerequisite:
BO-068's dead-code removal lands FIRST so the modules move less.
Status: **BOOKED** — executes as packets after the current wave
(BO-062/063/064/080) is fully landed and verified.*

## Facts that shape the split

1. **The file is 39,756 lines** (1.79 MB); `pub mod membership` is an
   inline module spanning **15211-37504 (~22,294 lines, 56% of the
   file)**.
2. **84 integration test harnesses** compile `bd_bridge.rs` standalone
   via `#[path = "../src/bd_bridge.rs"] mod bd_bridge;`. Consequence:
   **every `mod` declaration must stay in `bd_bridge.rs` itself** using
   `#[path = "bd_bridge/<name>.rs"]` (the 7 existing `atlas_*` includes
   already prove this mechanism works from both the lib and the
   harnesses).
3. **The freeze surface** (externally consumed symbols that must keep
   resolving): lib.rs re-exports (`ProfileEdge`, `TreeNode` family,
   `tree_facts`, `tree_mesh_triangles`, `realized_result_of`/
   `record_realized_result`/`result_facts`, the 5 pyo3 entries,
   `membership::{Patch, patch_from_nets, edge_terminal_by_certified_box,
   trace_patch_pair}`), plus binding.rs/facade.rs/stitch.rs/
   probe_tub.rs/spline_ssi.rs consumers and the 84 harnesses' symbol
   reach (batch_tool_indices, boolean_chain, certify_*,
   classify_*, Iv, ParamCell, census knobs, ...).
4. **Membership → outer is the only dense seam**: 321 `super::` uses
   over ~40 items, dominated by `look_trace` (76), the atlas child mods
   (145), and stats/telemetry recorders — all small side-effecting
   recorders, ideal for a narrow `telemetry` facade.
5. **Mesh is fully independent**: zero edges both directions between
   the mesh region (12944-15210) and membership. The pure-math regions
   (lathe/spline/loft/mirror, 1511-7637) are nearly independent.
6. **The pyo3 entries are the hub** — they touch everything; split
   last, keep as a thin shell.
7. **Cross-module state seams** (the only true ones):
   `BUDGET_SPENT`, `COSUPPORT_DETAIL`/`REFUSAL_DETAIL`, and the
   `look_trace`/topo-probe/`PAIR_TRACE` trio. Everything else is
   region-local.
8. **A duplicated-trait hazard**: :31987 impls
   `crate::atlas::characteristic::CharacteristicPair` while :32027
   impls the same source file re-included as
   `bd_bridge::atlas_tangent_tube::characteristic::...` — the pair
   impls must move together with the atlas includes.
9. **Keep the one-directional edge**: membership must never call
   tree-walk. That asymmetry is what keeps the split acyclic.

## The 9 target modules

Root `bd_bridge.rs` keeps ONLY: the `use` block, the 7 atlas
`#[path]` includes, and `#[path = "bd_bridge/<name>.rs"] mod`
declarations + the freeze-surface `pub use`s.

| # | Module | Moves | Risk |
|---|---|---|---|
| 1 | `mesh.rs` | 12944-15210 (R24: Triangle, caches, emit, solid_mesh, loft_mesh, primitives, STL/GLB) | **Lowest** — zero reverse deps |
| 2 | `boundary.rs` | 3649-4493 (R8+R9), `LocalPatches`, `extract_local_patches` | Low; consumed by stitch.rs |
| 3 | `spline_math.rs` | 1511-3648 (R6+R7), 4527-7187 (R10+R11), 7188-7637 (R12) | Low; pure math |
| 4 | `telemetry.rs` | 92-589 (R1), 8299-8726 (R15), 10435-10590 (trace trio) | Medium — mechanical rewrite of 300+ membership call sites, identical signatures |
| 5 | `tree.rs` | 7638-7812 (R13), 8727-10434 (R16+R17), 10592-11434 (R18-R20) — walk/dispatch/coverage/brackets as ONE unit (mutually recursive) | Medium-high |
| 6 | `vocab.rs` | 654-942 (R3), 1178-1510 (R4+R5), 7813-8298 (R14: memos + CanonicalHash + content_key) | High fan-out, low depth |
| 7 | `membership/` directory | 15211-37504 (M) — first moved WHOLE via `#[path]`, then subdivided: interval, census, hierarchy, patchops, flux, netmemo, cover, escalation, curveflux, gates, funnel, ssi, sandwich, fold | **Highest** (321 super:: sites; the duplicated-trait hazard; subdivision_tests moves inside) |
| 8 | `pyo3.rs` | 37505-38326 (R25-R27: probes, parse glue, entries, refusal_to_pyerr) | Low if last |
| 9 | `tests.rs` | 38327-39756 (`mod tests`) | Trivial |

## Sequencing (each step: `cargo qcheck`/`qtest` green before the next)

1. `mesh.rs` (zero reverse edges; `Triangle` re-exported from root)
2. `spline_math.rs`, then `boundary.rs` (imports Triangle from #1)
3. `telemetry.rs` (the recorder facade; mechanical call-site rewrite)
4. `vocab.rs` (types + memos + hash; root re-exports keep paths stable)
5. `tree.rs` (walk/dispatch/coverage as one unit)
6. `membership` — whole-file move first (behavior-identical), then
   subdivide bottom-up: interval → census → hierarchy → patchops →
   flux → netmemo → cover → escalation → curveflux → gates → funnel →
   fold → ssi → sandwich
7. `pyo3.rs`, `tests.rs` — last

## Prerequisite

**BO-068 (dead-code removal) lands first** — the probe census found 92
unreachable items (~the scheduler family, the Construction identity
family, the facade-report family, stale telemetry, retired producers);
removing them before the split means less code moves and the module
boundaries land cleaner.
