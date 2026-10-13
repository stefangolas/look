# WORK PACKET SPLIT-M2-SPLINE-MATH — bd_bridge split step 2: the pure-math regions move to `bd_bridge/spline_math.rs`, the boundary-extraction region to `bd_bridge/boundary.rs`

Status: **READY** (authored 2026-10-13). Governing plan:
`docs/BD_BRIDGE_SPLIT_PLAN.md` (module table rows #2 and #3, sequencing
step 2). Prerequisite SPLIT-M1-MESH is LANDED (merge 4af51512 — the
mesh region is already in `bd_bridge/mesh.rs`; boundary's consumers use
`Triangle` through the root re-export, exactly as the plan expected).

Links declared: `L1-operand-brep` (boundary's `extract_local_patches`
feeds the stitcher — the mono map's first link) and `L2-boolean` /
`L6-emit` are the nearest map links; the gate is again that
`python loop/assembly/check.py mono` prints IDENTICAL levels before and
after (the link evidence is EXPECTED to re-resolve into the new homes
via the root re-exports, as it did for M1). Target level: unchanged.

```yaml
id: SPLIT-M2-SPLINE-MATH
class: mechanical
crates: [truck123d]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/bd_bridge/spline_math.rs
  - truck123d/src/bd_bridge/boundary.rs
links: [L1-operand-brep, L2-boolean, L6-emit]
target_level: 2
```

## Task

Two pure moves, in this order, each committed and verified separately:

**Move A — `bd_bridge/spline_math.rs`:** the pure-math regions the plan
calls R6+R7 (lathe/spline/loft math), R10+R11 (mirror and related pure
math), R12 — anchors: the lathe/spline/loft evaluation and geometry
helpers, mirror-frame math, and their immediate private helpers.
Included with `#[path = "bd_bridge/spline_math.rs"] mod spline_math;`
declared in `bd_bridge.rs` itself, plus root re-exports so every
consumer path is stable. The plan's structural audit calls these
regions *nearly independent* — re-verify: any edge you find from these
regions into the tree-walk/membership regions (beyond the root names
they already used) is a STOP-condition finding.

**Move B — `bd_bridge/boundary.rs`:** the boundary-extraction region
the plan calls R8+R9 plus `LocalPatches` and
`extract_local_patches` — anchors: the extraction of local patches
from part solids, the boundary-row machinery, `LocalPatches`. This is
the stitcher's feed (L1-operand-brep's upstream); `stitch.rs` and the
realization path consume it through root names, which the re-exports
keep stable.

Rules identical to SPLIT-M1 (all verified there; re-derive here):

- `#[path]` mod declarations live in `bd_bridge.rs` itself (the 84
  standalone harnesses compile bd_bridge.rs via
  `#[path = "../src/bd_bridge.rs"]`); copy the atlas-include/M1 shape.
- Root re-exports keep every path stable; NO consumer edits. If you
  find yourself editing lib.rs, binding.rs, facade.rs, stitch.rs, or a
  harness, STOP — the move is wrong.
- No signature changes, no behavior changes, no renames. Forced
  visibility marks (`pub(crate)`) are expected and recorded, as in M1.
- Re-derive every region boundary by anchors; the plan's line ranges
  are stale by construction (two moves and three merges since).
- Judgment calls (a symbol whose home is ambiguous) are made on the
  edge rule — moving a symbol that would CREATE a cross-region edge
  means leaving it — and recorded in RESULT like M1's mirror_point.

## Callers

- Assembly-map links: L1-operand-brep (boundary feeds the stitcher),
  L2-boolean and L6-emit (the realization chain consumes the moved
  math). The gate is levels_before == levels_after.
- Production callers: `stitch_placed_operand` /
  `realize_boolean_node` / the mesh-emit path in bd_bridge.rs, plus
  the membership region's reads of the pure math — all through root
  names, all unchanged.

## Five sections

1. **Claim (gap units).** bd_bridge.rs sheds ~4,600 lines (re-measure)
   into two focused modules; the mono-construct map's computed levels
   are unchanged; the full battery is green; the 84-harness standalone
   compile is green.
2. **Causal chain.** L1 regions derived by anchors + independence
   re-verified → L2 move A lands green (commit + narrow tests) → L3
   move B lands green (commit + narrow tests) → L4 `check.py mono`
   levels identical (evidence re-resolving into the new homes counts
   as identical — quote both tables) → L5 full battery green.
3. **One observable per link.** L1: the anchor derivation tables + the
   `rg` independence checks. L2/L3: the per-move diff shapes (mod line
   + re-exports + deletions; forced-visibility marks enumerated). L4:
   the two `check.py mono` tables. L5: the battery pass counts.
4. **Pre-registered outcome table.**
   - (a) A harness fails to resolve a moved symbol → include-path or
     mod-declaration defect; fix the include, never the harness.
   - (b) A level drops in `check.py mono` → a map-named symbol path
     changed beyond the re-export; re-point the map ONLY if the
     re-export rule was correctly applied; otherwise fix the move.
   - (c) A cross-region edge appears (pure math reaching into
     tree-walk/membership, or boundary reaching into mesh beyond root
     names) → the boundary was mis-derived; re-derive, never add
     reachability.
   - (d) The battery fails on a suite naming moved internals → the
     move was not pure; revert that move.
5. **Real-data run.** The battery's bo070_ship_mono (real realized
   boolean through the emit leg) and bc076_wiring are the real-data
   confirmation for a pure move; quote pass counts.

## Done-when

- `cargo fmt --all -- --check` green.
- `cargo check -p truck123d --locked --all-targets` green — **build
  with `-j 2` or lower** (the M1 trap: default parallelism OOM-killed
  rustc on this 16 GB host and left invalid rmeta in the shared target
  dir; re-derive this rule from the M1 RESULT if it is not still in
  CONTEXT).
- The battery green: `cargo test -p truck123d --locked --test
  bo070_ship_mono --test bo060_consumers --test bo061_probe_policy
  --test bc076_wiring --test bo071_tangency_probe` (quote counts).
- `cargo test -p truck123d --locked --test deadcode_probe --no-run`
  green.
- `python loop/assembly/check.py mono` levels identical before/after
  (quote both tables; evidence re-resolving into the new homes is the
  expected form of identical).
- Only `truck123d/src/bd_bridge.rs` and the two new files changed
  (plus the enumerated forced-visibility marks inside the moved code).

## House rules and traps

- All cargo through the `cargo` PATH shim; `CARGO_TARGET_DIR` pinned by
  the spawner to `loop/target-shared`.
- H-3: same-line `// H-3` opt-out for float comparisons in tests.
- RESULT.json AT THE WORKTREE ROOT (`loop/slots/<N>/wt/RESULT.json`).
- bd_bridge.rs is SHARED with FUSE-OBS-1 (running concurrently, owner
  direction): FUSE-OBS-1's region is the grouped-fuse entry and its
  LOOK_TRACE diag; your regions are the pure-math and boundary
  regions. Do not touch the fuse region, the mesh include, the mod
  declarations block beyond adding yours, or the re-export block
  beyond appending yours. Merge cleanliness is a done-when condition.
- Commit after EACH move (two commits expected); RESULT.json is written
  after the final commit and carries both SHAs.

## Stop conditions

- Either region is not independent on the current tree → STOP, file
  SURVEY-class notes; the orchestrator re-plans.
- A consumer outside the write set needs an edit → STOP with the
  consumer list (the freeze surface was wrong).
- Your region boundary would swallow the fuse region or the emit legs
  → STOP (those are owned elsewhere this week).
