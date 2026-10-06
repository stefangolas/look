# WORK PACKET LP-SWEEP-RESAMPLE-1 - the tube() carrier-fidelity fix: resample the spline path so the swept surface tracks the true path (the 5-row under-integration class)

Status: **READY** (authored 2026-10-05 at HEAD 16d4bfec). Class: design
(the computed fix for the tube() under-integration class; TUBESHELL-
READ-1's brief). Evidence: the tube() spline-path-sweep shells
under-integrate by 0.18-1.68% (4 falcon rows + engine_prototype at
8.3e-4) because the swept surface is the RULED LOFT between the
spline's recorded DEFINING STATIONS (3-5 per tube, NO path
resampling) - the swept surface deviates from the true spline-path
tube by station coarseness, per-tube deficits 0.08-36% tracking
station count/curvature. The chord-deficit hypothesis was falsified
(MESH_SEGMENTS=64 is fixed; the facts arm integrates the exact
circle).

## Design (pre-made; the worker churns)

1. **The resampling.** The sweep carrier resamples the spline path
   through the landed exact spline decomposition (ENV-SPLINE-1's
   polynomial Bézier segments) at a station density where the ruled
   segment between consecutive samples deviates from the true path by
   less than the carrier's own certified tolerance - the deviation
   bound is computable from the path's second derivative over the
   sample interval (the same hull machinery that bounds the
   restriction rounding; pre-make the formula: the sagitta bound
   |c''| h^2 / 8 per segment). The segment count adapts to the path's
   curvature (straight regions cheap, tight regions dense), capped by
   a sane maximum.
2. **The soundness contract.** The resampled swept surface is an
   APPROXIMATION of the true spline-path tube - state this in the doc
   comment with the deviation bound: the recorded facts' volume
   carries the deviation as part of its comparison band, exactly like
   the deflection parameter already does for the ring segmentation
   (`sweep_segments(radius, deflection)` is the landed precedent for
   a declared approximation parameter). The alternative - an exact
   swept-spline carrier - is the register's design project and is NOT
   this packet.
3. **The validation run (the worker runs it).** The 5 rows (feed,
   gas_generator, turbine_exhaust, harness, engine_prototype) through
   the driver: EXPECTED - each row's kernel-vs-oracle margin closes
   into the comparison band (the under-integration was 0.18-1.68% and
   the resampling removes the dominant term), with the volumes MOVING
   (they must - the under-integration was real). If a row's margin
   does not close, its residual is a finding (file per row).
4. **Scope guard.** The resampling changes the sweep carrier's
   station density ONLY; the ring segmentation, the flux integration,
   and the certification machinery are untouched. Rows without
   spline-path sweeps are byte-identical. vendor/truck untouched.

## Cost model

The deficit tracks station coarseness: resampling at the
sagitta-bound density reduces the along-path deviation below the
band. The falsifier: the 5 rows' margins close per row; a row that
does not close files its residual (heterogeneous causes per row are
possible - the table discriminates).

## Pass criterion

The adaptive resampling landed + the deviation bound documented + the
5 rows' margins closed (or the per-row residuals filed) +
determinism + non-sweep rows byte-identical.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_sweep_resample1.rs`: (i) the adaptive count
   respects the sagitta bound on a constructed curved path (straight
   path => minimum stations; tight curve => dense); (ii) a swept tube
   over a curved path's volume moves toward the true value vs the
   coarse baseline; (iii) a straight-path tube is byte-identical;
   (iv) determinism.
3. The 5-row validation filed to `probe_out/sweep_resample1/`.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-SWEEP-RESAMPLE-1
contract:    [LP-SWEEP-RESAMPLE-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-TUBESHELL-READ-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_sweep_resample1.rs
  - probe_out/sweep_resample1/
  - loop/results/LP-SWEEP-RESAMPLE-1.json
read_allow:
  - probe_out/tubeshell_read1/decision_brief.md
  - probe_out/tubeshell_read1/four_row_prediction_table.json
tests_required: [truck123d/tests/lp_sweep_resample1.rs]
anchors:
  - {id: P1, min: 1, cmd: "grep -cE 'fn sweep_segments' truck123d/src/bd_bridge.rs"}
  - {id: P2, min: 1, cmd: "grep -cE 'fn sweep_ring_mesh' truck123d/src/bd_bridge.rs"}
budget:      {turns: 16, ctx_tokens: 80000}
```
