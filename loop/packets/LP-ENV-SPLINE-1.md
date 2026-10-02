# WORK PACKET LP-ENV-SPLINE-1 - exact planar polynomial-spline profile edges; un-refuse the prism loop gate

Status: **BOOKED** (authored 2026-10-02 at HEAD fbca1564). Class: design
(exactness extension). Evidence: the LP-TIER1-WAVE-CENSUS attribution -
`envelope_diag total=7 cases=[NonCanonicalCarrier=7] sites=[bd_bridge.rs:4505=7]`.
The monocoque row completes the whole certified seed/tube stage (231s,
75 die-hard refusals aside) and then refuses at the FACADE because its
body-section prism loop carries `ProfileEdge::Spline` edges
(`Edge.make_spline(points)` interpolation samples; bd_bridge.rs ~4502:
"A spline profile edge is not flattenable to its sample polygon").

## Design (pre-made; the worker churns)

1. **The carrier.** `Edge.make_spline(points)` with no tangents/weights
   records a NON-RATIONAL (polynomial) interpolating B-spline. A
   polynomial B-spline decomposes exactly into polynomial Bezier
   segments (knot insertion / Boehm - exact, no approximation). The
   profile loop is PLANAR.
2. **The exactness claim.** For a planar polynomial parametric curve
   segment (x(t), y(t)) on [0,1], the Green's-theorem area moment
   contribution `0.5 * Integral (x y' - y x') dt` is an EXACT closed
   form in the Bernstein coefficients (polynomial x polynomial -> the
   antiderivative is polynomial degree 2n+1, evaluated at 0 and 1).
   The loop's `area_vec`/moments therefore extend to Spline edges
   EXACTLY: decompose each spline edge to Bezier segments (in the
   profile plane's 2D frame), accumulate the exact per-segment
   moments, keep the 3D endpoints/vertices machinery as-is. No
   flattening, no samples-as-polygon, no deviation.
3. **The guard.** If any spline edge arrives RATIONAL (weighted) or the
   decomposition is out of budget (segment count > a recorded cap),
   refuse typed with a NEW named case `RationalProfileSpline` (distinct
   from NonCanonicalCarrier) - never approximate, never silently
   flatten. The 2D frame derivation reuses the landed conic_frame
   conventions.
4. **Scope guard.** The recording arm keeps its sample polyline for the
   mesh path (unchanged). polygon_loop / curved_loop call shapes are
   unchanged; the gate at ~4502 becomes the exact spline accumulator
   instead of a refusal. Every other NonCanonicalCarrier site
   (circle/ellipse-mixed ~4494, arc-angle ~4338, and the other 4 sites)
   is UNCHANGED. Deterministic: the decomposition and accumulation are
   ordered, integer-independent.

## Cost model

Un-refsuses the terminal gate for the whole f1 corpus class (any row
built from `make_spline` body sections - the monocoque is the probe).
The 7 firings are one profile loop; the fix is one accumulator. Risk:
the exact moments must agree with a high-order quadrature reference on
fixtures to 1e-12 relative; the falsifier is a fixture where the
spline's chord polygon area differs from the exact area (the refusal's
whole reason for existing).

## Pass criterion

Fixtures green + the monocoque door facts pass on the prism volume
(exact, not deviation) + determinism.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   qtest green (or the documented queue-ceiling partial per
   LP-PAR-ENV-1 precedent); clippy clean on the diff. Known pre-existing
   failure: `atlas_integrate_fold::two_cluster_union_decomposes_and_sums`
   does not block.
2. Fixtures in `tests/lp_env_spline1.rs`: (i) a planar cubic Bezier
   segment's Green moment matches the closed form to 1e-12 relative;
   (ii) a spline-edge loop's exact area vs a 1000-point adaptive
   quadrature reference: relative error < 1e-9, AND vs the chord-polygon
   area: STRICTLY different (the flattening would have been wrong - the
   falsifier); (iii) a rational/weighted spline refuses typed
   `RationalProfileSpline`; (iv) the door prism volume with a spline
   section matches an independent triangulated volume within the
   enclosure tolerance (the ground-truth lever, first use);
   (v) determinism.
3. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   The RESULT.json `"status"` field MUST be exactly `"done"` (lowercase).
   All cargo invocations go through the queue shim. Write RESULT.json at
   the WORKTREE ROOT, not loop/results/.

```yaml
id:          LP-ENV-SPLINE-1
contract:    [LP-ENV-SPLINE-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-PAR-ENV-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_env_spline1.rs
  - probe_out/
  - loop/results/LP-ENV-SPLINE-1.json
read_allow:
  - loop/results/CENSUS-TIER1-WAVE.json
tests_required: [truck123d/tests/lp_env_spline1.rs]
anchors:
  - {id: A1, min: 55, cmd: "grep -cE 'NonCanonicalCarrier' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 55, cmd: "grep -cE 'EnvelopeCase' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn curved_loop' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'ProfileEdge::Spline' truck123d/src/bd_bridge.rs"}
budget:      {turns: 24, ctx_tokens: 110000}
```
