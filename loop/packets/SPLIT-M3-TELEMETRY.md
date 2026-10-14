# WORK PACKET SPLIT-M3-TELEMETRY — bd_bridge split step 3: the telemetry/trace region moves to `bd_bridge/telemetry.rs`

Status: **READY** (authored 2026-10-13). Governing plan:
`docs/BD_BRIDGE_SPLIT_PLAN.md` (module table row #4, sequencing step 3).
Prerequisites LANDED: SPLIT-M1-MESH (4af51512), SPLIT-M2-SPLINE-MATH
(fda53c45). The plan called this step "the dense seam" and estimated a
300+ call-site rewrite; M1 and M2 proved a better mechanism — **the
root re-export absorbs consumer paths entirely** (M1's map evidence
re-resolved into `bd_bridge/mesh.rs` with zero consumer edits). This
packet applies the proven pattern; call-site edits are the FALLBACK,
not the strategy.

Links declared: the telemetry region carries the funnel's observables
(F2-F6's emit_stage/emit_pair_ledger plumbing); the gate is again
`check.py --all` levels identical before/after. Target level: unchanged.

```yaml
id: SPLIT-M3-TELEMETRY
class: mechanical
crates: [truck123d]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/bd_bridge/telemetry.rs
links: [F2-drive, F6-ledger]
target_level: 2
```

## Task

Move the **telemetry/trace region** into
`truck123d/src/bd_bridge/telemetry.rs`, included with
`#[path = "bd_bridge/telemetry.rs"] mod telemetry;` declared in
`bd_bridge.rs` itself (the M1/M2 pattern; the 84 standalone harnesses
compile bd_bridge.rs via `#[path]`), plus root re-exports
(`pub use telemetry::{...};`) so every consumer path is stable.

**The region, by anchors (re-derive on the tree; the plan's line
ranges are stale):** the `look_trace` recorder family, the phase
timers (`add_phase` and the `PHASE_*` statics), the stats/counter
recorders, and the **cross-module state seams** — `BUDGET_SPENT`,
`COSUPPORT_DETAIL`, `REFUSAL_DETAIL`, and the `look_trace`/
topo-probe/`PAIR_TRACE` trio. The plan names these as the file's only
true shared-state seams; they move WITH telemetry, and their access
paths must remain stable through the root re-export (they are globals;
the same names must resolve for membership, the atlas children, and
the harnesses exactly as before).

**The facade strategy (this packet's one pre-made judgment):** ZERO
call-site edits. The membership region's `super::record_*` /
`super::look_trace` calls resolve through bd_bridge's root names,
which the re-exports keep identical — exactly as M1's consumers
re-resolved into `mesh.rs` and M2's into `spline_math.rs`. Explicit
call-site edits are permitted ONLY where the compiler forces them
(a visibility mark the move changes), and each is recorded in RESULT.
If you find yourself editing more than a handful of call sites, the
re-export set is incomplete — fix the re-exports, not the callers.

**Judgment calls** (ambiguous homes) follow the edge rule and are
recorded like M1's `mirror_point`: a recorder used by exactly one
region may stay in that region if moving it would create a cross-region
edge; a recorder with callers in multiple regions moves.

**No signature changes, no behavior changes, no renames.** The diff
shape: one new file, one `#[path]` mod line, one re-export block,
deletions in bd_bridge.rs, plus enumerated forced-visibility marks.

## Callers

- Assembly-map links: F2-drive and F6-ledger (the funnel's diag and
  ledger emission ride the moved recorders); the gate is
  levels_before == levels_after from `check.py --all`.
- Production callers: effectively the whole membership region plus the
  emit/facts paths — all through root names, all unchanged.

## Five sections

1. **Claim.** bd_bridge.rs sheds the telemetry region (~1,500-2,000
   lines re-measured); all computed map levels are unchanged across all
   four pipelines; the battery is green; the 84-harness standalone
   compile is green; ZERO consumer edits (or the enumerated exception
   list).
2. **Causal chain.** L1 the region + the four state seams are derived
   by anchors -> L2 the move lands (mod line + re-exports) -> L3
   consumers resolve unchanged -> L4 `check.py --all` levels identical
   -> L5 battery green.
3. **One observable per link.** L1: the anchor table + the state-seam
   list with their accessor paths. L2: the diff shape. L3: check +
   deadcode probe green without consumer edits. L4: the two `check.py
   --all` tables. L5: battery pass counts.
4. **Pre-registered outcome table.**
   - (a) A harness fails to resolve a recorder -> include-path defect;
     fix the include, never the harness.
   - (b) A level drops -> a map-named symbol path changed beyond the
     re-export; re-point the map only if the re-export rule was
     correctly applied; else fix the move.
   - (c) A state seam resolves but its storage moved such that two
     modules now see DIFFERENT instances (the classic
     `#[path]`-duplicate hazard the plan flags for atlas traits) -> the
     seam must live in exactly one compilation unit; verify with a unit
     test that writes through one path and reads the other. If it
     duplicates, STOP and file — that is the plan's duplicated-trait
     hazard in state form.
   - (d) The battery fails on a suite naming moved internals -> not a
     pure move; revert.
5. **Real-data run.** The battery's bo061_probe_policy (the funnel's
     diag-heavy suite) and bo070_ship_mono are the real-data
     confirmation; quote pass counts.

## Done-when

- `cargo fmt --all -- --check` green.
- `cargo check -p truck123d --locked --all-targets` green at `-j 2` or
  lower (the M1/M2 OOM trap).
- `cargo test -p truck123d --locked --test bo061_probe_policy --test
  bo070_ship_mono --test bo060_consumers --test bc076_wiring --test
  bo071_tangency_probe` green (quote counts).
- `cargo test -p truck123d --locked --test deadcode_probe --no-run`
  green.
- `python loop/assembly/check.py --all` levels identical before/after
  (quote both tables).
- Only `truck123d/src/bd_bridge.rs` and the new
  `truck123d/src/bd_bridge/telemetry.rs` changed (plus enumerated
  forced-visibility marks).
- A unit test (or a cited existing one) proving a state seam is
  single-instance across two access paths (outcome table (c)).

## House rules and traps

- All cargo through the `cargo` PATH shim; `CARGO_TARGET_DIR` pinned by
  the spawner; `-j 2` or lower; H-3 same-line opt-outs; RESULT.json AT
  THE WORKTREE ROOT; **commit BEFORE writing RESULT.json**.
- bd_bridge.rs is shared with BO-072's aftermath only if the census
  adjudication spawns an amendment — check `loop/slots/*` live truth
  before assuming; your regions are the telemetry recorders and the
  four state seams.

## Stop conditions

- The state seams cannot move without duplicating storage (outcome
  (c)) -> STOP and file; the orchestrator decides (a shared-state
  module may need to land before telemetry, or the seams stay).
- A consumer outside the write set needs an edit -> STOP with the list.
