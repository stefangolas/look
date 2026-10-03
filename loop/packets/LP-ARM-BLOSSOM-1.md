# WORK PACKET LP-ARM-BLOSSOM-1 - fold: the flux-arm census knob + scratch-threaded hot consult paths

Status: **READY** (authored 2026-10-03 at HEAD b2179d12, folding
LP-ARM-KNOB-1 + LP-BLOSSOM-SCRATCH-1 - both are small, both touch
bd_bridge.rs, one dispatch replaces two; the PAR-ENV-1 fold precedent).
Class: design (measurement enablement + perf). Parts adjudicate
independently; status stays exactly `"done"` only if BOTH parts' bars
hold.

## Part A - the flux-arm census knob (was LP-ARM-KNOB-1)

Evidence: ARM-2's prescription "the corpus census arms it explicitly"
was never landed - `set_flux_arm_enabled` (bd_bridge.rs:19305) is
Rust-internal and the pyo3 surface exports only 3 functions, so every
census to date (553s / 231s / 129s) was DISARMED and ARM-2's predicted
refinement cut (28k -> 1-5k) is UNMEASURED.

1. **The pyo3 export.** `#[pyfunction] set_flux_arm_enabled(enabled:
   bool)` and `#[pyfunction] flux_arm_census() -> <dict>` (the run's
   arm-producer counters: arm_samples, refused consults,
   q_cover_builds). Pure re-export of the landed internals - no logic.
2. **The door knob.** `door.py` reads `LOOK_FLUX_ARM=1` and calls
   `truck123d.set_flux_arm_enabled(True)` after import, before the
   measurement entry. Unset = exactly the landed disarmed behavior,
   byte-identical.
3. **The paired recipe.** The census runs the row twice (armed +
   unarmed) when the knob toggles; RESULT records both walls, both
   refine counts, and `flux_arm_diag`'s arm_samples/refused. ARM-1's
   schedule-only bar on the armed run: counter values may change,
   certification outcomes may not.

## Part B - scratch-threaded hot consult paths (was LP-BLOSSOM-SCRATCH-1)

Evidence: RIP-ATTRIBUTION-SEED-BLOCK (loop/rip_histogram.txt) - 2,247
in-module samples on the f1/monocoque funnel: `blossom_into`
(bd_bridge.rs:14657-14659) = ~33%, Vec ALLOCATION machinery
(push_mut/raw_vec grow/swap_chunk/write) = ~22%+. The allocating
wrapper `blossom` (bd_bridge.rs ~14504) constructs fresh work/next
Vecs per call and is STILL ON HOT CONSULT PATHS despite MEMO-2's
scratch-based `blossom_into`.

1. **The audit.** Enumerate EVERY call site of the allocating wrappers
   (`blossom`, `sub_net`, and any other per-call-allocating evaluation
   helper in the consult path). Classify: hot (inside
   run_pair_census/gate/trace consult flows) vs cold (setup, one-shot).
2. **The fix.** Hot sites call the scratch variants with caller-owned
   or thread-local scratch (the landed MEMO-2 pattern:
   NET_SUBDIV_SCRATCH RefCell). The allocating wrappers survive ONLY
   for cold sites, each marked with a comment naming the cold
   justification. No arithmetic changes: MEMO-2's bit-identical
   invariant.
3. **The falsifiable cost model (packet law).** Predicted: the
   allocation-frame sample share (~22%+) collapses below 5% in a
   re-profile of the same funnel window (loop/rip_inline2.py against
   the fixed profiled build), and wall drops proportionally (target:
   10-20% of the untimed seed block). Falsifying counter: the re-profile
   showing alloc frames still above 5% - a fix whose falsifying counter
   does not move does not land.

## Scope guard (both parts)

Disarmed-by-default UNCHANGED (Part A's knob is opt-in). No memo
semantics change, no consult-order change, no arithmetic change (Part
B). Byte-identical outputs on the whole suite except through the
explicit armed knob.

## Pass criterion

Part A: fixtures green + the knob toggles the producer (armed fixture
consult shows arm_samples > 0; unarmed 0 and byte-identical).
Part B: fixtures green + bit-identity asserted + the re-profile falsifier
moved. Parts adjudicate independently (the PAR-ENV-1 convention);
RESULT records the split.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_arm_knob1.rs` (Part A): (i) the exported knob
   toggles FLUX_ARM_ENABLED; (ii) an armed fixture consult produces
   arm_samples > 0 and flux_arm_diag renders; (iii) unarmed
   byte-identity; (iv) determinism.
3. Fixtures in `tests/lp_blossom_scratch1.rs` (Part B): (i) bit-identical
   outputs between the wrapper path and the scratch path on fixed
   inputs; (ii) a hot-path call-site census: zero allocating-wrapper
   calls reachable from run_pair_census (source-pinned); (iii)
   determinism.
4. **The re-profile** (Part B): loop/rip_inline2.py against the fixed
   profiled build on the monocoque funnel window; the histogram in
   RESULT.json with the alloc-frame share before/after.
5. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-ARM-BLOSSOM-1
contract:    [LP-ARM-BLOSSOM-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-LOFT-CARRIER-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/characteristic.rs
  - corpus/ttc/door.py
  - truck123d/tests/lp_arm_knob1.rs
  - truck123d/tests/lp_blossom_scratch1.rs
  - probe_out/
  - loop/results/LP-ARM-BLOSSOM-1.json
read_allow:
  - loop/results/CENSUS-TRACE-EXIT-3.json
  - loop/rip_histogram.txt
tests_required: [truck123d/tests/lp_arm_knob1.rs, truck123d/tests/lp_blossom_scratch1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn set_flux_arm_enabled' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn flux_arm_census' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'LOOK_TRACE' loop/scripts/census_row_driver.py"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn blossom_into' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn sub_net_into_scratch' truck123d/src/bd_bridge.rs"}
  - {id: A6, min: 1, cmd: "grep -cE 'NET_SUBDIV_SCRATCH' truck123d/src/bd_bridge.rs"}
budget:      {turns: 24, ctx_tokens: 120000}
```
