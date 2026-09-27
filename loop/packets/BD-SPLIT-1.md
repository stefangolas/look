# WORK PACKET BD-SPLIT-1 — split bd_bridge.rs into concern modules (mechanical, verbatim-move)

Status: **READY (wave-boundary gated: dispatch ONLY when no in-flight packet
holds `truck123d/src/bd_bridge.rs` in its write set)**. Class: mechanical.
Theory: none — this is a verbatim-move refactor with a byte-level audit.

## Design (pre-made)

1. **Verbatim-move doctrine:** every line of `truck123d/src/bd_bridge.rs`
   (~28.6k) moves into concern modules under `truck123d/src/bridge/` with
   ZERO behavior change. Proposed partition (adjust by the actual code's
   section structure, discovered during the move — the packet's census is
   authoritative over this list):
   - `bridge/membership.rs` — the membership funnel (is_clear, witnesses,
     escalation ladder, region witnessing wiring)
   - `bridge/boolean.rs` — the boolean funnel (product volume, refusals,
     material-state path)
   - `bridge/emit.rs` — every `*_diag` emitter and census summary
   - `bridge/refusal.rs` — the refusal mapping/vocabulary
   - `bridge/probe.rs` — probe/tube instrumentation
   - `bridge/mod.rs` — the module root + re-exports preserving the public
     surface (`bd_bridge::` paths keep working via re-export or a shim)
2. **Include graph:** the ~100 test binaries reach this file via `#[path]`
   includes of `bd_bridge.rs`. Update ALL include sites atomically in the
   same commit (or keep `bd_bridge.rs` as a pure `mod` shim file so the
   `#[path]` sites are untouched — the shim is preferred if it works; the
   census of include sites decides).
3. **Byte-move audit:** the union of moved content must equal the original
   file modulo (a) `mod`/`pub mod` lines, (b) `use` re-paths, (c) the
   header. The packet ships an audit fixture/script proving: total
   non-comment line count preserved (± the listed deltas), and `git
   diff --find-renames` over the split shows pure moves. No drive-by
   edits, no reformatting, no signature changes.
4. **Gate awareness (session-46 history):** moved files are relocated
   baseline code, not new code — the packet text states this so
   new-file gates are adjudicated with grandfathering; clippy/fmt clean
   on the moved tree is required (fmt may reflow across the new module
   boundaries — that IS allowed, recorded).
5. **Prevent the next monolith:** `truck123d/src/atlas/characteristic.rs`
   (8.9k) gets a header note booking its pre-split before the S3 tube
   packet lands (not part of this packet's diff).

## Cost model

No runtime change (crate recompiles as a unit regardless; per-test-binary
`#[path]` recompiles unchanged). The wins are: worker read time on every
future funnel packet, the wave-conflict class (A2/A3/A4/A4W-style ordered
unions) eliminated for module-scoped edits, and review diff surface.
Falsifier: any fixture/golden change at all = the packet failed.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green
   (all-targets deliberately: the `#[path]` include graph is the risk).
2. Byte-move audit green (the script/fixture from Design 3).
3. The full standard-12 + the atlas suites green, counts identical.
4. `bd_bridge.rs` is either gone or a pure shim ≤ 50 lines.
5. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.

```yaml
id:          BD-SPLIT-1
contract:    [BD-SPLIT-1]
class:       mechanical
crates:      [truck123d]
needs:       []
depends_on:  [LP-RATFLUX-DIAG-1, LP-PAR-2, LP-GATE-S1, TOPO-ATLAS-COMPOSE-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/bridge/
  - probe_out/
read_allow:
  - loop/results/CENSUS-ROW.json
tests_required: []
budget:      {turns: 40, ctx_tokens: 160000}
```
