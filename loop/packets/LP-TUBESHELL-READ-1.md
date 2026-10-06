# WORK PACKET LP-TUBESHELL-READ-1 - attribute the tube() spline-path-sweep under-integration (4 falcon rows, 0.18-1.68% below the converged OCC oracle)

Status: **READY** (authored 2026-10-05 at HEAD 1ec705ff). Class: survey
(attribution-first; the fix books from the attribution). Evidence:
LP-CORPUS-RESIDUALS-1 Part A: four falcon_heavy rows
(feed_assembly 1.68%, gas_generator 0.66%, turbine_exhaust 0.407%,
harness 0.179%) have the certified kernel's volume BELOW the converged
OCC oracle by those exact margins, all on build123d `tube()` over
spline paths. The kernel-side carrier machinery includes
`sweep_segments(radius, deflection)` (bd_bridge.rs:10931) and
`sweep_ring_mesh` (12293) - a SEGMENTED RING MESH.

## The hypotheses (pre-made; the read discriminates)

1. **H1 (prior) - the polygonal chord deficit.** The tube shell's
   boundary carrier is the segmented polygon (an INSCRIBED
   approximation of the true circular tube section); the certified
   flux integrates the polygon, whose area deficit vs the true circle
   is `1 - N/(2pi) sin(2pi/N)` per ring - for plausible segment counts
   this lands exactly in the measured 0.18-1.68% band. Discriminator:
   compute the predicted deficit from each row's actual
   segment count/deflection and compare against the measured margin -
   if they match per-row, H1 is proven and the fix is the EXACT swept
   carrier (the register's known-open cell), not a flux change.
2. **H2 - straddle under-reporting**: the flux brackets over the
   sweep's own trim cells report one-sided values (the monocoque
   mechanism). Discriminator: the per-cell bracket signs at the
   shell's trim.
3. **H3 - end caps**: a missing/mistated cap term. Discriminator: the
   deficit's dependence on path length vs radius.

## Design (pre-made; the worker churns)

1. **Instrument the tube carrier path**: on the sweep-carrier
   construction, emit `[trace] tubesweep_diag segments=<n>
   deflection=<d> ring_count=<n> predicted_chord_deficit=<frac>` per
   tube shell, and thread the row's measured margin alongside in the
   census driver output.
2. **The per-row prediction table**: for each of the 4 rows, the
   predicted chord deficit from the carrier's own parameters vs the
   measured kernel-vs-oracle margin. H1 is CONFIRMED if they agree
   within the bracket tolerance; the table goes in RESULT notes.
3. **NO fix in this packet.** The fix branches on the attribution:
   H1 => the exact swept-tube carrier packet (a register cell with
   the measured payoff attached); H2 => the curve-flux wave absorbs
   it; H3 => a small cap fix. The brief names the branch.
4. **Scope guard.** INSTRUMENTATION ONLY: the carrier's construction,
   the mesh, and every verdict unchanged; trace-off no-op;
   byte-identical outputs. vendor/truck untouched.

## Cost model

Four rows, one cause hypothesis with a computable prediction. The
falsifier: the predicted-deficit table either matches the measured
margins (H1) or it does not (H2/H3) - no ambiguity survives the table.

## Pass criterion

The instrumentation landed + the four-row prediction table complete +
the attribution branch named + determinism + byte-identity.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_tubeshell_read1.rs`: (i) the diag renders on
   a constructed tube shell with the correct segment parameters;
   (ii) the predicted-deficit computation matches the closed-form
   circle formula on a unit case; (iii) trace-off no-op;
   (iv) determinism.
3. The four-row table filed to `probe_out/tubeshell_read1/`.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-TUBESHELL-READ-1
contract:    [LP-TUBESHELL-READ-1]
class:       survey
crates:      [truck123d]
needs:       []
depends_on:  [LP-CORPUS-RESIDUALS-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_tubeshell_read1.rs
  - probe_out/tubeshell_read1/
  - loop/results/LP-TUBESHELL-READ-1.json
read_allow:
  - probe_out/corpus_residuals1/part_a.json
  - loop/scripts/census_row_driver.py
tests_required: [truck123d/tests/lp_tubeshell_read1.rs]
anchors:
  - {id: K1, min: 1, cmd: "grep -cE 'fn sweep_segments' truck123d/src/bd_bridge.rs"}
  - {id: K2, min: 1, cmd: "grep -cE 'fn sweep_ring_mesh' truck123d/src/bd_bridge.rs"}
budget:      {turns: 14, ctx_tokens: 75000}
```
