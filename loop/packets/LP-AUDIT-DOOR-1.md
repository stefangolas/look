# WORK PACKET LP-AUDIT-DOOR-1 - theorem<->code correspondence: the scheduler leaf-door contract (the fold's semantics, signs, and the armed==disarmed invariant) (survey, read-only)

Status: READY (2026-10-06, HEAD 19ac36ce; wave member). The door is
where a certified number becomes a volume contribution. A sign or
semantics error here is a WRONG VOLUME with a plausible width - the
worst class in the program - and none of its fixtures can catch it
if they share the sign convention with the bug.

## Claims

- **O1. The leaf bracket's semantic identity.** (T) WIRE-1's claim:
  the certified line-integral bracket enters the SAME bracket
  accumulator with its proof attached, replacing the straddle-cell
  refinement - i.e. fold(task leaf) == the contribution the landed
  path would have computed for that task. (C) read the landed path's
  per-task contribution (region_cache_clear_flux / contact_bracket /
  the refinement loop's terminal fold) and the leaf fold
  (fold_curve_flux_bracket at the seed fork) and state PRECISELY
  whether both compute the same signed quantity (the area of the
  trim region Omega with WHICH sign convention?). The worst-cell
  brackets in the census (lo=-2.99e2, hi=0) suggest signed/negative
  contributions exist - identify what sign the scheduler expects and
  what sign the curve-flux integral produces (Integrand::constant(1.0)
  times the oriented area).
- **O2. curve_flux_task_leaf's consumption order.** (C) the door
  consults by task index at the seed fork; verify a folded task
  seeds NO queue cell (stats.clear_cells += 1; continue) and that an
  ineligible-installed leaf falls through to the landed path
  byte-identically (fixture iii of wire1 - re-verify its content).
- **O3. armed == disarmed invariant.** (C) with the knob unset: no
  producer work, no allocation, byte-identical outcomes AND
  counters; with the knob set but zero leaves installed: ALSO
  byte-identical (this is the state both real rows are in - verify
  the producer overhead (panel fitting) is the ONLY delta, i.e. the
  scheduler's own path is untouched).
- **O4. The global acceptance interaction.** (T) Theorems 25/27 (the
  global best-first scheduler's W <= target_width acceptance): a
  leaf contribution carries its swap-bound width INTO W - verify the
  width accounting in integrate_patches_global treats the folded
  bracket's width like a refined cell's terminal width (no
  double-count, no free width).
- **O5. The run-level fold order.** (C) fold_curve_flux_bracket sums
  into exact_lo/exact_hi - f64 adds in task order; verify the
  determinism claim (same order every run) and whether the summation
  should be DD (the bracket widths are ~1e2-1e6 scale vs target
  widths ~4e4 - quantify the float summation's worst-case
  contribution to W).

## Deliverable

SURVEY.json + report.md per the audit-wave contract. No fixes.

```yaml
id:          LP-AUDIT-DOOR-1
contract:    [LP-AUDIT-DOOR-1]
class:       survey
crates:      [truck123d]
needs:       []
depends_on:  [LP-SEPARATED-RECORDS-1]
write_allow:
  - probe_out/audit_door1/
  - loop/results/LP-AUDIT-DOOR-1.json
read_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_curveflux_wire1.rs
  - truck123d/tests/lp_bridge1.rs
  - truck123d/tests/lp_bridge2.rs
  - docs/CONTACT_ATLAS_SPEC.md
tests_required: []
anchors:
  - {id: O1, min: 1, cmd: "grep -cE 'fn curve_flux_task_leaf' truck123d/src/bd_bridge.rs"}
  - {id: O2, min: 1, cmd: "grep -cE 'fn fold_curve_flux_bracket' truck123d/src/bd_bridge.rs"}
  - {id: O3, min: 1, cmd: "grep -cE 'fn integrate_patches_global' truck123d/src/bd_bridge.rs"}
budget:      {turns: 16, ctx_tokens: 90000}
```
