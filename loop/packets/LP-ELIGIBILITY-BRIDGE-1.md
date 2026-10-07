# WORK PACKET LP-ELIGIBILITY-BRIDGE-1 - the eligibility producer: lift the certified slab chain into CertifiedComponents and populate the scheduler's installed-leaf list (monocoque's last piece)

Status: **READY** (authored 2026-10-06 at HEAD 3d59a2d5). Class: design.
Evidence: the curve-flux core is landed and certified
(`curve_flux_panels`/`curve_flux_integral`, the Green reduction exact in
double-double, the Stokes swap bound, fixtures 8-0); the scheduler door
is landed behind `LOOK_CURVE_FLUX` (`CurveFluxLeafInstall`,
`install_curve_flux_leaf`, `curve_flux_task_leaf` consumed at
`integrate_patches_global`'s seed fork); LP-CURVEFLUX-WIRE-1's honest
escalation names exactly this packet: "the eligibility PRODUCER does not
exist (no TubeFragment -> CertifiedComponent bridge; curve_flux
unregistered by the frozen CT-000 spine) so production's installed-leaf
list is empty and monocoque still refuses".

## What exists (re-derived at authoring; do not re-derive)

- The door: `truck123d/src/bd_bridge.rs` — `CurveFluxEligibility`,
  `curve_flux_eligible`, `CurveFluxLeafInstall`, `install_curve_flux_leaf`,
  consumed at the seed fork of `integrate_patches_global` (the
  `curve_flux_task_leaf(index)` call) when `curve_flux_enabled()`. Unset =
  byte-identical (fixture-proved in `tests/lp_curveflux_wire1.rs`).
- The core: `truck123d/src/atlas/curve_flux.rs` — `CertifiedArcNode`
  (lambda, point, domain, direction, pivot), `CertifiedComponent`
  (ordered nodes, `closed`, `lambda_range`, `oriented_area`),
  `curve_flux_panels(pair, component, config) -> Vec<CurvePanel>`,
  `curve_flux_integral(panels, g) -> ([f64; 2], FluxProof)`.
  The module is compiled by its `#[path]` suites but NOT registered in
  the atlas spine (`atlas/mod.rs` declares no `curve_flux`).
- The slab chain: `truck123d/src/atlas/tangent_tube.rs` — `TraceOutcome`
  { anchors: Vec<Point4>, slabs: Vec<Slab>, closed, ambiguous, steps, ... }
  with `Slab { certified: [Interval; 4], complement, radius, ... }`, all
  fields `pub`. `continue_trace` produces one `TraceOutcome` per seed;
  `project_trace` currently discards the 4-D enclosures into 2-D
  `TubeFragment`s (those are a projection artifact, NOT the lift input).
- The seed stage: `bd_bridge.rs` `pair_projection_census_body` (per
  candidate pair (index_a, index_b) over the two parsed patch lists)
  runs the traces and counts stitched components; the
  `PairCensusWork { census, trace }` it returns is folded by
  `merge_pair_census`. The traces/fragments are dropped after counting.
- The task space: `certify_boolean_volume_impl` builds
  `GlobalPatchTask { patch, others, others_rows, cover, candidates }`
  and calls `integrate_patches_global(&tasks, ...)`. The door keys on
  the task index in that slice.

## Design (pre-made; the worker churns)

**Part 0 — registration.** Append to `truck123d/src/atlas/mod.rs`, in the
CT-500 composition-registration block, exactly the landed adaptation
shape:

```rust
// LP-ELIGIBILITY-BRIDGE-1 (additive): the certified curve-flux leaf.
// Same `cfg(not(test))` adaptation as the rest of the CT-500
// registration, so the established `#[path]` spine harnesses
// (lp_curveflux1, lp_curveflux_wire1) stay unmodified.
#[cfg(not(test))]
pub mod curve_flux;
```

No re-exports; no other mod.rs change.

**Part A — the lift.** In `atlas/curve_flux.rs` add
`pub fn certified_component_from_trace(trace: &TraceOutcome) -> Option<CertifiedComponent>`
(`None` = not liftable: empty anchors, ambiguous trace, or fewer than 2
nodes). Decisions already made:

1. The lift consumes the `TraceOutcome` (the certified slab chain), not
   the 2-D `TubeFragment` — the fragments are projections that discarded
   the 4-D enclosures the `CertifiedArcNode.domain` carries. Say this in
   the doc comment: the WIRE-1 escalation's "TubeFragment ->
   CertifiedComponent" names the POPULATION (the slab-chain output), not
   the 2-D type.
2. One node per slab: `point` = the float midpoint of the slab's
   `certified` box; `domain` = that box verbatim; `lambda` = the node's
   ordinal position over the component's anchor sequence (uniform in
   [0,1]; the panel ladder re-fits against the pair and re-certifies with
   the Krawczyk tube test, so the lift's lambda is a proposer, not a
   certificate — document this).
3. `direction` = the landed cofactor gauge recomputed at the node
   midpoint (`cofactor_tangent(pair, point)`); the lift therefore takes
   the pair as well:
   `pub fn certified_component_from_trace<P: CharacteristicPair>(pair: &P, trace: &TraceOutcome) -> Option<CertifiedComponent>`.
   A node whose cofactor tangent is `None` makes the lift return `None`
   (the eligibility rule will then refuse the task; never drop a node
   silently).
4. `pivot` = the axis of the slab's WIDEST `certified` interval (the
   argmax axis; a tie takes the lowest axis). Document that the pivot is
   bookkeeping for the exit-seal correspondence, not consumed by the
   panel ladder.
5. `closed` = `trace.closed`. `oriented_area` = the signed shoelace area
   of the nodes' (u,v) coordinates in node order, sign only (+1/-1; 0.0
   if the path is degenerate — the eligibility rule refuses it). Note:
   the (u,v) coordinates are `anchors[i][0]`, `anchors[i][1]`.
6. `lambda_range` = `[0.0, 1.0]` (the ordinal convention of item 2).

**Part B — the producer.** In `bd_bridge.rs`:

1. In `pair_projection_census_body`, ONLY when `curve_flux_enabled()`:
   after the projection succeeds, lift one `CertifiedComponent` per
   non-empty non-ambiguous trace and run
   `curve_flux_panels(&adapter, &component, &PanelConfig::default())` on
   each; per component keep
   `PairFluxComponent { bracket: [f64; 2], closed: bool, edge_terminal: bool }`
   where `bracket` is the `curve_flux_integral(&panels,
   &Integrand::constant(1.0)).0` (the per-component trim-flux bracket;
   the door folds the SUM), `closed` = the component's `closed`, and
   `edge_terminal` = NOT closed AND at least one node's (u,v) lies on the
   patch-domain edge within `1e-12` (the landed tolerance scale; a node
   coordinate within 1e-12 of 0.0 or 1.0). A panel ladder refusal
   (`TubeRefusal`) drops that component's bracket and marks the pair
   uncertified for eligibility (typed, counted — never silent).
   Carry `Option<Vec<PairFluxComponent>>` on `PairCensusWork` (`None`
   when disarmed or when the pair did not reach the projection), merged
   through `merge_pair_census`'s existing deterministic fold. Unset =
   no allocation, byte-identical (the retain is inside the armed check).
2. In `certify_boolean_volume_impl`, ONLY when `curve_flux_enabled()`:
   before `integrate_patches_global`, build the per-task eligibility
   facts and install leaves. The mapping rule (the one pre-made
   judgement this packet makes; verify it against the actual
   enumeration in the tree and RECORD what you found in RESULT notes):
   each task's patch is `a_parsed[index_a]` (or the mirrored side —
   follow the tree), its `others` are the `b_parsed` patches, and
   candidate j of the task corresponds to pair (index_a = task patch
   ordinal, index_b = j). For each task:
   - Condition 1 (`component_certified`): EVERY candidate pair of the
     task that reached the seed stage either certified-separated
     (hull-excluded / disjoint / sign-closed / curve-free) or produced
     at least one lifted component with a certified bracket. A pair that
     refused (seed_refused / projection_refused) makes the condition
     FALSE.
   - Condition 2 (`unit_weight_polynomial`): every control-point weight
     of the task's patch AND of every candidate `other` is exactly 1.0.
     (Read the landed weight representation on `Patch` and mirror it;
     a rational patch has non-unit weights.)
   - Condition 3 (`boundary_closed_or_edge_terminal`): every lifted
     component of every candidate pair satisfies `closed || edge_terminal`.
   - Install iff `curve_flux_eligible(&facts)` is `Ok`, with
     `bracket` = the componentwise sum of the pairs' component brackets
     in ascending (candidate, component) order (DETERMINISTIC order —
     the pair census is parallel; the existing merge order is the
     contract). Fail condition 1 or 3 => install NOTHING for that task
     (the door's census counts only installed leaves; the landed path
     runs).
3. Scope guard: the landed path (knob unset) is byte-identical — no new
   fields populated, no allocation in the pair census, no producer pass.
   The producer never weakens a bracket: folded widths are the certified
   swap bounds from `curve_flux_integral`. `vendor/truck` untouched.

**Part C — fixtures** in `truck123d/tests/lp_bridge1.rs` (compile the
atlas leaves under `#[path]` exactly as `lp_curveflux1.rs` /
`lp_curveflux_wire1.rs` do — copy their harness preamble):

1. (i) the lift: a synthetic `TraceOutcome` (closed, 8 slabs with tight
   certified boxes around a known circle in (u,v)) lifts to a
   `CertifiedComponent` whose node count, `closed`, lambda order and
   (u,v) midpoints match the construction; `oriented_area` sign matches
   the walk direction; an ambiguous trace and an empty-anchor trace lift
   to `None`.
2. (ii) the producer end-to-end on a synthetic polynomial unit-weight
   pair (reuse `lp_curveflux1.rs`'s pair fixture): armed, the
   producer's eligibility facts are all-true and the installed leaf's
   bracket agrees with a direct
   `curve_flux_panels` + `curve_flux_integral` call for the same
   component (same bracket, bit-identical); disarmed, no leaf installs
   and the census is zeroed.
3. (iii) the refusal side: a pair with a non-unit weight (or a forced
   panel-ladder refusal) yields the matching
   `CurveFluxIneligibility` and installs nothing.
4. (iv) determinism: two armed producer passes produce bit-identical
   bracket sums and identical door census.
5. (v) the registration: `atlas/mod.rs` declares `curve_flux` and
   `crate::atlas::curve_flux::curve_flux_panels` RESOLVES from a
   production-crate test (the `cfg(not(test))` registration makes the
   module visible to integration tests; assert the path resolves).

**Part D — the validation run (ORCHESTRATOR, not the worker).** The
f1/monocoque `LOOK_CURVE_FLUX=1` census row is orchestrator work on the
record-bearing host (the recorded 4x trap: worker environments cannot
stage the release pyd). The worker does NOT run it; the packet lands on
the fixtures. The orchestrator's post-merge run expects the row to
CONSTRUCT (verdict != refused) with the `curve_flux_diag` census
non-zero (`leaves_folded > 0`) and the straddle population collapsed. If
it still refuses: file the diag and STOP — the escalation is the
eligibility rule's scope, not more wiring.

## Cost model

The straddle population (12,218 frozen cells at depth 12, the 69-97%
serial membership/flux share) is replaced per eligible task by panel
counts (~L/panel-length x a constant, the core's measured ladder). The
falsifier: Part D's row verdict + `leaves_folded > 0` + the volume
bracket agreement with the depth-12 baseline (the two paths compute the
same certified quantity). Per-op cost x op count: panel fit cost
(measured in CURVEFLUX-1's fixtures) x components per row (the census's
stitched_components count) is predicted SMALL against the 79.2s wall;
the door census's `leaves_ineligible` counter exposes a mis-sized
eligibility rule.

## Pass criterion

Registration landed (Part 0) + the lift + producer landed with the
armed-gate scoping (Parts A/B) + fixtures green (Part C) + the knob
unset byte-identical + determinism. Part D is the orchestrator's
post-merge read, not a worker gate.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. `cargo test -p truck123d --locked --test lp_bridge1` green (all five
   fixture groups) AND `cargo test -p truck123d --locked --test
   lp_curveflux1 --test lp_curveflux_wire1` still green (the `#[path]`
   harnesses unbroken by the registration).
3. All cargo through the queue (the `cargo` on PATH IS the queue shim).
   Do not invoke cargo by absolute path; do not unset the shim.
4. RESULT.json at the WORKTREE ROOT (not loop/results/ — the
   orchestrator files it). Status exactly `"done"`. COMMIT BEFORE
   writing RESULT.json. In RESULT notes: (a) what the actual
   task/candidate enumeration is (Part B item 2's recorded finding),
   (b) the exact tolerance used for edge-terminal, (c) the panel
   config used.

```yaml
id:          LP-ELIGIBILITY-BRIDGE-1
contract:    [LP-ELIGIBILITY-BRIDGE-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-CURVEFLUX-WIRE-1, LP-CURVEFLUX-1]
write_allow:
  - truck123d/src/atlas/mod.rs
  - truck123d/src/atlas/curve_flux.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_bridge1.rs
  - probe_out/bridge1/
  - loop/results/LP-ELIGIBILITY-BRIDGE-1.json
read_allow:
  - loop/results/LP-CURVEFLUX-WIRE-1.json
  - truck123d/tests/lp_curveflux1.rs
  - truck123d/tests/lp_curveflux_wire1.rs
  - probe_out/curveflux_wire1/curve_flux_diag.txt
tests_required: [truck123d/tests/lp_bridge1.rs]
anchors:
  - {id: B1, min: 1, cmd: "grep -cE 'fn curve_flux_panels' truck123d/src/atlas/curve_flux.rs"}
  - {id: B2, min: 1, cmd: "grep -cE 'fn integrate_patches_global' truck123d/src/bd_bridge.rs"}
  - {id: B3, min: 1, cmd: "grep -cE 'fn pair_projection_census_body' truck123d/src/bd_bridge.rs"}
  - {id: B4, min: 1, cmd: "grep -cE 'pub struct CertifiedComponent' truck123d/src/atlas/curve_flux.rs"}
  - {id: B5, min: 1, cmd: "grep -cE 'pub fn install_curve_flux_leaf' truck123d/src/bd_bridge.rs"}
  - {id: B6, min: 1, cmd: "grep -cE 'pub fn curve_flux_eligible' truck123d/src/bd_bridge.rs"}
  - {id: B7, min: 1, cmd: "grep -cE 'pub mod tangent;' truck123d/src/atlas/mod.rs"}
budget:      {turns: 24, ctx_tokens: 120000}
```
