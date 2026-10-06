# WORK PACKET LP-BBOX-CARRIER-1 - attribute and fix the carrier-derived bbox divergence (thrust_structure: volume exact to 5e-16, bbox off by 5.66)

Status: **READY** (authored 2026-10-05 at HEAD 1ec705ff). Class: design
(attribution-first + scoped fix). Evidence: LP-CORPUS-RESIDUALS-1 Part
A: `falcon_heavy/thrust_structure` has the certified VOLUME exact to
5e-16 against the converged OCC oracle, but the carrier-derived
bounding box differs by 5.66 on two axes (door
`[[-181.646,-150,1990],[181.646,286.647,2526]]` vs OCC reference
`[[-185.446,-150,1990],[185.446,280.986,2526]]`). A volume exact to
5e-16 with a bbox wrong by 5.66 means the bbox derivation OVER- or
UNDER-approximates independently of the certified volume - the door's
bbox is NARROWER than OCC on x (185.446 -> 181.646: the door MISSES
extent) and WIDER on y (280.986 -> 286.647). A narrower-than-true bbox
is a CORRECTNESS bug (downstream exclusion tests prune real content).

## The hypotheses (pre-made; attribute first)

1. **H1 - a hull-vs-extent gap on one carrier class**: the bbox is
   derived from a control-point hull of a carrier whose control
   points do NOT bound the true extent (e.g. a rational patch whose
   weighted points move the hull inward, or a spline carrier whose
   end tangents overshoot the recorded extent).
2. **H2 - a composited bbox**: the row's bbox is the union of
   sub-bboxes and one sub-carrier's extent is derived from a
   different (stale or padded) source than its volume.
3. **H3 - an OCC-vs-kernel extent convention** (the OCC reference
   includes a tolerance margin the kernel's exact extent does not) -
   in which case the DOOR is right and the comparison band is wrong.

## Design (pre-made; the worker churns)

1. **Attribute**: reconstruct the row's bbox derivation (which
   carriers contribute which axes' extents - the net/carrier
   telemetry names them), and locate the exact sub-carrier whose
   x/y extents diverge. The diag renders
   `[trace] bbox_carrier_diag axis=<a> source=<carrier> extent=<e>
   occ=<o> delta=<d>` per contributing carrier on the LOOK_TRACE
   stream.
2. **Fix the attributed class only**: if the diverging carrier's
   extent is derivable EXACTLY (an analytic extent the hull
   approximates), land the exact derivation for that carrier class;
   if the hull is the certified bound and OCC's extent is the
   convention difference (H3), file the comparison-band correction
   instead - never widen or narrow a bbox to match a reference
   without the attribution saying which is true.
3. **Scope guard.** The certified volume path is UNTOUCHED (it is
   exact to 5e-16 - do not go near it). The bbox is a recorded FACT,
   not a decision input for the certificate chain - but a
   narrower-than-true bbox must be fixed as a correctness bug.
   vendor/truck untouched. Byte-identity for every row whose bbox
   derivation does not change.
4. **The validation run**: f1/thrust_structure via the driver
   (LOOK_TRACE=1): the bbox_carrier_diag table + the row's facts
   comparison post-fix (expected: the x/y deltas close to the
   comparison band, volume unchanged bit-identically).

## Cost model

One row, one or two carriers, one derivation. The falsifier: the
post-fix facts comparison closes the bbox deltas with the volume
bit-identical; if the volume moves AT ALL, the fix touched the wrong
path - STOP.

## Pass criterion

The attribution table complete + the scoped fix (or the H3 band
correction) landed + the validation run's deltas closed + volume
bit-identical + determinism.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_bbox_carrier1.rs`: (i) the diag renders per
   contributing carrier; (ii) the attributed class's exact derivation
   (or band correction) fires on a constructed case; (iii) the volume
   path byte-identical; (iv) determinism.
3. The validation run filed to `probe_out/bbox_carrier1/`.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-BBOX-CARRIER-1
contract:    [LP-BBOX-CARRIER-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-CORPUS-RESIDUALS-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_bbox_carrier1.rs
  - probe_out/bbox_carrier1/
  - loop/results/LP-BBOX-CARRIER-1.json
read_allow:
  - probe_out/corpus_residuals1/part_a.json
  - loop/scripts/census_row_driver.py
tests_required: [truck123d/tests/lp_bbox_carrier1.rs]
anchors:
  - {id: N1, min: 1, cmd: "grep -cE 'bounding_box|bbox' truck123d/src/bd_bridge.rs"}
budget:      {turns: 14, ctx_tokens: 75000}
```
