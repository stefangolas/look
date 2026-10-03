# WORK PACKET LP-LOFT-CARRIER-1 - exact ruled-loft moments for ellipse and line+arc sections; un-refuse the loft gate

Status: **READY** (authored 2026-10-03 at HEAD 0f7692e8). Class: design
(exactness extension; the ENV-SPLINE-1 pattern, third application).
Evidence: the third census's facade walk - `NonCanonicalCarrier x7 @
bd_bridge.rs:5044` (loft_sections: "an ellipse or line+arc section has
no exact ruled-loft carrier"). The monocoque completes its entire seed
stage (129s wall) and then refuses at THIS gate.

## The landed machinery (audited 2026-10-03)

- `loft_sections` (~5031) validates a section stack; refuses
  non-Polygon/Circle LoopKind at ~5041 (THE gate) and mismatched
  vertex counts at ~5049.
- `loft_volume` (~5149): divergence-theorem moments. Polygon branch:
  `side_patch_moment(a0,a1,b0,b1)` per matched edge pair (exact signed
  moment of the ruled quad) + `(1/3) d A` end caps. Circle branch:
  `circle_loft_volume` via `circle_pair_side_moment` (exact conic side
  moments) + the same caps.
- `ProfileLoop` carries exact per-edge data; `curved_loop` already
  computes exact Green's-theorem areas for line+arc loops (the
  ENV-SPLINE-1 + landed arc contributions).

## Design (pre-made; the worker churns)

1. **The new integral.** The ruled side patch between corresponding
   curved segments c0(t), c1(t) (t in [0,1]) is X(s,t) =
   (1-s) c0(t) + s c1(t). Its divergence moment
   `M = DoubleIntegral X . (dX/dt x dX/ds) dt ds` for conic-segment
   edges (circle/ellipse parametrizations: bilinear in s, trigonometric
   in t) has an ELEMENTARY closed form - the integrand is a finite sum
   of products of polynomials in s and sin/cos in t. Derive the closed
   forms; verify against adaptive quadrature (the ENV-SPLINE-1
   falsifier discipline: the chord-polygon value must DIFFER from the
   exact value, else the test proves nothing).
2. **Correspondence.** Sections must stack with matched edge structure:
   same edge-kind sequence and matched arc parameter directions; the
   landed vertex-count check extends to a kind-sequence check. A stack
   whose sections have UNMATCHED curvature structure refuses typed with
   a NEW named case `LoftSectionMismatch` (distinct from
   NonCanonicalCarrier) - never tessellate to force a match.
3. **Wiring.** `loft_sections` accepts LoopKind::Ellipse and Curved
   sections; `loft_volume` routes them to the new per-edge-segment
   moment accumulator; end caps keep the `(1/3) d A` form (the sections'
   exact areas are already landed). Whole-ellipse sections use the
   ellipse parametrization; line+arc loops decompose per edge (lines
   via the landed quad moment, arcs via the new integral), summed in
   deterministic edge order.
4. **Scope guard.** No change to polygon/circle loft behavior (their
   numbers are byte-identical), no change to any other carrier, no
   approximation anywhere. Sections whose edges are rational-weighted
   refuse typed (the ENV-SPLINE-1 guard pattern).

## Cost model

Un-refsuses the terminal gate for the loft-built monocoque panels (7
facade firings). The integral derivations are classical; the risk is
correspondence bookkeeping, mitigated by the typed-mismatch guard.
Falsifier: exact value != chord-polygon value on a curved-section
fixture, and exact value matches adaptive quadrature to 1e-9 relative.

## Pass criterion

Fixtures green + the monocoque door passes the loft gate (its refusal
moves past 5044 - the walk continues or completes) + determinism.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_loft_carrier1.rs`: (i) the ellipse-pair ruled
   moment matches the closed form to 1e-12 relative; (ii) an
   ellipse-section stack's exact volume matches adaptive quadrature of
   the ruled surface to 1e-9 relative AND differs from the
   chord-polygon estimate; (iii) a line+arc stack (the monocoque class)
   likewise; (iv) unmatched section structures refuse typed
   `LoftSectionMismatch`; (v) polygon/circle loft volumes
   byte-identical to landed; (vi) determinism.
3. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-LOFT-CARRIER-1
contract:    [LP-LOFT-CARRIER-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-ENV-SPLINE-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_loft_carrier1.rs
  - probe_out/
  - loop/results/LP-LOFT-CARRIER-1.json
read_allow:
  - loop/results/CENSUS-TRACE-EXIT-3.json
tests_required: [truck123d/tests/lp_loft_carrier1.rs]
anchors:
  - {id: A1, min: 2, cmd: "grep -cE 'fn loft_volume' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn circle_loft_volume' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'enum LoopKind' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 2, cmd: "grep -cE 'NonCanonicalCarrier' truck123d/src/bd_bridge.rs"}
budget:      {turns: 24, ctx_tokens: 110000}
```
