# WORK PACKET LP-ARM-KNOB-1 - expose the flux-arm knob to the census surface; make the paired armed/unarmed measurement possible

Status: **SUPERSEDED** (folded into LP-ARM-BLOSSOM-1, 2026-10-03) (authored 2026-10-03 at HEAD a349ed37). Class: design
(measurement enablement). Evidence: the ARM-2 packet's prescription
"the required suite and the corpus census arm it explicitly" was never
landed as a mechanism - `set_flux_arm_enabled` (bd_bridge.rs:19305) is
Rust-internal and the pyo3 surface exports only 3 functions (none of
them the knob). Every census run to date (553s / 231s / 129s) was
DISARMED, so ARM-2's predicted refinement cut (28k -> 1-5k) is
UNMEASURED. The 40s RIP attempt's admission refusal also demonstrated
the door is env-sensitive, so the knob must be an explicit opt-in, not
ambient state.

## Design (pre-made; the worker churns)

1. **The pyo3 export.** `#[pyfunction] set_flux_arm_enabled(enabled:
   bool)` and `#[pyfunction] flux_arm_census() -> <dict>` (the run's
   arm-producer counters: arm_samples, refused consults,
   q_cover_builds) added to the pyo3 surface. Pure re-export of the
   landed internals - no logic.
2. **The door knob.** `door.py` reads `LOOK_FLUX_ARM=1` and calls
   `truck123d.set_flux_arm_enabled(True)` before the engine build
   (after import, before the measurement entry). Unset = exactly the
   landed disarmed behavior, byte-identical.
3. **The census recipe.** The paired measurement: census driver runs
   the row twice (armed + unarmed) when LOOK_FLUX_ARM toggles; the
   RESULT records both walls, both refine counts, and
   `flux_arm_diag`'s arm_samples/refused (ARM-2's engagement counters).
   ARM-1's bar applies to the armed run: counter values may change
   (schedule-only), certification outcomes may not.
4. **Scope guard.** Disarmed-by-default is UNCHANGED (the knob is
   opt-in). No producer logic touched. No correctness surface touched:
   the armed run's certified outcomes must equal the unarmed run's
   (the schedule-only invariant, asserted by the fixtures).

## Cost model

Trivial (~30-60 LOC). The value: unblocks the measurement that decides
whether the program's biggest predicted speed lever (533s -> 100-250s
class) exists at all on real geometry - the ARM-1 lesson says "predicted
to engage" is worthless until the counter says engaged.

## Pass criterion

Fixtures green + the knob toggles the producer (armed run shows
arm_samples > 0 on a fixture that exercises the flux arc; unarmed shows
0 and byte-identical output) + determinism.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff.
2. Fixtures in `tests/lp_arm_knob1.rs`: (i) the exported knob toggles
   FLUX_ARM_ENABLED; (ii) an armed fixture consult produces
   arm_samples > 0 and flux_arm_diag renders; (iii) unarmed
   byte-identity; (iv) determinism.
3. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-ARM-KNOB-1
contract:    [LP-ARM-KNOB-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-LOFT-CARRIER-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - corpus/ttc/door.py
  - truck123d/tests/lp_arm_knob1.rs
  - probe_out/
  - loop/results/LP-ARM-KNOB-1.json
read_allow:
  - loop/results/CENSUS-TRACE-EXIT-3.json
tests_required: [truck123d/tests/lp_arm_knob1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn set_flux_arm_enabled' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn flux_arm_census' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'LOOK_TRACE' loop/scripts/census_row_driver.py"}
budget:      {turns: 14, ctx_tokens: 70000}
```
