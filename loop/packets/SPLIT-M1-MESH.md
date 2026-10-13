# WORK PACKET SPLIT-M1-MESH — bd_bridge split step 1: move the mesh region to `bd_bridge/mesh.rs`

Status: **READY** (authored 2026-10-13). Governing plan:
`docs/BD_BRIDGE_SPLIT_PLAN.md` (module table row #1, sequencing step 1).
Prerequisite BO-068 (dead-code pass 2) is LANDED — the plan required it
so less code moves; verify its merge (25970ac6) is an ancestor of your
base before starting.

Links declared: `L6-emit` is the nearest assembly-map link (the mesh
region carries the emit-leg machinery); the move is behavior-identical,
so the gate is that `python loop/assembly/check.py mono` prints the SAME
levels before and after (levels_before / levels_after in the ledger row;
any drop is a rejection). Target level: unchanged (L6 stays at 2).

```yaml
id: SPLIT-M1-MESH
class: mechanical
crates: [truck123d]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/bd_bridge/mesh.rs
links: [L6-emit]
target_level: 2
```

## Task

Move the **mesh region** of `truck123d/src/bd_bridge.rs` into a new file
`truck123d/src/bd_bridge/mesh.rs`, included from `bd_bridge.rs` with:

```rust
#[path = "bd_bridge/mesh.rs"]
mod mesh;
```

…declared in `bd_bridge.rs` itself (NOT in a child module), because 84
integration harnesses compile `bd_bridge.rs` standalone via
`#[path = "../src/bd_bridge.rs"] mod bd_bridge;` and every `mod` must
resolve from there. The 7 existing `atlas_*` includes in bd_bridge.rs
prove this mechanism works from both the lib and the harnesses — copy
their shape exactly.

**The region, by anchors (re-derive on the tree; the plan's line ranges
were measured at an older HEAD and are stale by construction):** the
region the plan calls R24 — the `Triangle` type and its helpers, the
mesh caches (`MeshCache` and siblings), `solid_mesh` /
`cached_solid_mesh`, `place_part_triangles` / `reflect_triangle` /
`mirror_point` / `part_node_matrix`, the loft/primitive mesh builders,
and the STL/GLB emit writers. Find it by symbol anchors, confirm the
region boundaries by checking that everything you move and everything
you leave compiles, and re-verify independence: the plan's structural
audit found the mesh region has **zero edges in both directions to the
membership region** — re-run that check (an `rg` over the moved symbols'
new home must show no `super::` path reaching into the tree-walk or
membership regions, and membership must not reach into `mesh::` except
through the root-level names it already used).

**BO-070's emit-leg machinery** (`tessellate_result_solid` and its
helpers, if they sit inside the R24 region by your anchor derivation)
moves WITH the mesh region — it is mesh machinery by the plan's own
definition; keep it adjacent to the triangulation code it serves. If it
sits outside the region, leave it and say so in RESULT notes.

**Root re-exports keep every path stable.** `bd_bridge.rs` gains
`pub use mesh::{...};` (or keeps `pub` aliases as the atlas includes
do) so that NO consumer changes: lib.rs re-exports, binding.rs /
facade.rs / stitch.rs, the 84 harnesses, and the pyo3 surface must all
resolve the same names from the same paths as before. The freeze
surface is byte-identical; if you find yourself editing a consumer,
STOP — the move is wrong.

**No signature changes, no behavior changes, no renames.** This is a
pure move. The diff shape should read as: one new file, one `#[path]`
mod line, one re-export block, deletions in bd_bridge.rs. If the diff
shows anything else (a touched `if`, a reordered field, a changed
visibility beyond what the move forces), you have drifted — revert and
re-derive.

## Callers

- Assembly-map link: L6-emit (mono.yaml). The move does not complete a
  link; it preserves one — the gate is levels_before == levels_after
  from `check.py mono`.
- Production callers of the moved symbols: `append_node_mesh` /
  `append_node_mesh_cached` / `collect_node_payloads` / `tree_mesh` /
  `write_tree_stl` / `bd_stl` in bd_bridge.rs, plus the pyo3 entries.
  All stay in the write set via the root re-export rule; none of them
  is edited beyond what deletion-of-moved-code forces.

## Five sections (structural packet — gap = module decomposition)

1. **Claim.** bd_bridge.rs sheds the mesh region (~2,200 lines at the
   plan's measurement; re-measure on the tree) into
   `bd_bridge/mesh.rs`; all computed link levels of the mono-construct
   map are unchanged; the full battery is green; the deadcode probe
   still compiles (the harnesses' view of bd_bridge is unchanged).
2. **Causal chain.** L1 the region is derived by anchors and its
   independence re-verified (no cross-region edges) → L2 the move is
   mechanical (`#[path]` include + root re-exports) → L3 consumers
   resolve unchanged (lib.rs, harnesses, pyo3 untouched) → L4
   `check.py mono` levels identical before/after → L5 battery green.
3. **One observable per link.** L1: the anchor derivation table in
   RESULT (symbol → file:line range) + the `rg` independence check.
   L2: the diff shape (new file + mod line + re-exports + deletions
   only). L3: `cargo check -p truck123d --locked --all-targets` green
   WITHOUT consumer edits (diff proves none) + one harness compile
   (`deadcode_probe --no-run`). L4: the two `check.py mono` tables
   quoted in RESULT. L5: the battery suite list with pass counts.
4. **Pre-registered outcome table.** (a) A moved symbol fails to
   resolve in a harness → the mod declaration is not in bd_bridge.rs
   itself or the include path is wrong — fix the include, never the
   harness. (b) A level DROPS in `check.py mono` → a symbol path
   changed that the map names; re-point the map ONLY if the plan's
   re-export rule was correctly applied and the checker's symbol
   resolution needs the new home recorded — otherwise the move is
   wrong; fix the move. (c) Cross-region edges appear (membership →
   mesh or mesh → membership beyond pre-existing root names) → the
   region boundary was mis-derived; re-derive, do not add reachability.
   (d) The battery fails on a test that names moved internals →
   behavior changed somewhere; the move was not pure; revert.
5. **Real-data run.** The battery includes bo070_ship_mono (which
   meshes a realized boolean result through the emit leg — the mesh
   region's real-data exercise) and bc076_wiring. Their green run IS
   the real-data confirmation for a pure move.

## Done-when

- `cargo fmt --all -- --check` green.
- `cargo check -p truck123d --locked --all-targets` green.
- `cargo test -p truck123d --locked --test bo070_ship_mono --test
  bo060_consumers --test bo061_probe_policy --test bc076_wiring --test
  bo071_tangency_probe` green (quote pass counts).
- `cargo test -p truck123d --locked --test deadcode_probe --no-run`
  green (the standalone-harness compile is the 84-harness proxy).
- `python loop/assembly/check.py mono` levels identical before/after
  (quote both tables).
- Only `truck123d/src/bd_bridge.rs` (mod line + re-exports + deletions)
  and the new `truck123d/src/bd_bridge/mesh.rs` changed.

## House rules and traps (do not relearn)

- All cargo through the `cargo` PATH shim (the queue); never unset it.
  The shim falls back to DIRECT when the server is unreachable — that
  is fine, it logs it.
- `CARGO_TARGET_DIR` is pinned to `loop/target-shared` by the spawner.
  Never build into the repo-root `target/` (stale gnullvm std metadata
  class) and never into the slot worktree.
- H-3 (no bare float-comparison absolutes) applies if you add any test
  assertion: same-line `// H-3` opt-out only, not the line above.
- RESULT.json AT THE WORKTREE ROOT (`loop/slots/<N>/wt/RESULT.json`) —
  never in loop/results/ (the orchestrator files it there on landing).
- Line numbers are anchors' evidence, never anchors. Re-derive every
  region boundary on the tree you were given.
- rustc OOMs on combined two-package checks at low free RAM: you are
  single-package; keep it that way.
- The committed diff is yours to amend while unmerged; commit before
  writing RESULT.json (the commit SHA goes in it).

## Stop conditions

- The mesh region is NOT independent on the current tree (the plan's
  zero-edge finding fails to reproduce): STOP, file SURVEY-class notes
  in RESULT — the split plan's structural audit is stale and the
  orchestrator must re-plan before any module moves.
- A consumer outside the write set needs an edit for the move to
  compile: STOP with the consumer list — that is a plan defect
  (the freeze surface was wrong), not something to paper over.
