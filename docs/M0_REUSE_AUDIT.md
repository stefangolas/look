# M0 reuse audit (constructive features roadmap)

Scope: `docs/CONSTRUCTIVE_FEATURES_BUILD_SPEC.md` Rev 2, gate M0. Written
2026-11-30 on `session/cover-domain`. This records what the M1-M8 gates
build on: the live anchors each one extends, and each quarantined module the
spec says to port, with its size, its dependencies, and whether it still
builds and passes its own tests.

Rule (owner, 2026-11-30): port the quarantined modules the spec names. A
module is not skipped because it is unused today; a departure from the
reuse plan needs a stated reason, recorded here.

## Live anchors

| Responsibility | Anchor | Entry points |
|---|---|---|
| Evaluation and jets | `boolean/nary.rs` `RationalNet` | `eval_uv(uv) -> Option<[f64; 3]>`, `eval_jet_uv(uv) -> Option<(p, p_u, p_v)>` (first jet only; M3 adds the second) |
| Span extraction and bounds | `boolean/carrier_spline.rs` `SpanIndex` | lazy `fp_span(iu, iv)`, `interval_grid(iu, iv)`, `span_rational_patch`, coupled Span-BVH `active_span_pairs(&other)` |
| Root finding and continuation | `boolean/float_march.rs` | `march_intersection_with(left, right, start, direction, inside_left, inside_right, met_arc, tau_in, config) -> MarchOutcome` |
| Arrangement and selection | `boolean/face_arrangement.rs`, `nsplit.rs`, `nclassify.rs`, `membership.rs` | `resolve_pair_arrangement`, `lift_float_leaves`, `nary_split`, `nary_classify`, `membership::point_in_leaf` / `on_boundary` |
| Realization and assembly | `boolean/result_table.rs` (22 public methods), `blend_rewrite.rs`, `nassemble.rs` | `ResultTable::replace_faces`, `to_leaf_solid`; `blend_rewrite` planar fillet/chamfer nets |
| Leaf construction | `truck123d/src/realize/leaf/` | `loft::build(&SolidSpec)`, `loft::build_screw`, `prism.rs` (line/arc/spline profiles), `loft_nets.rs`, `reconcile.rs` |
| 2-D offsets today | `corpus/ttc/door.py` `_offset_face` | line loops only, ARC and INTERSECTION joins, one contour; M1 replaces it with a kernel leaf |
| Cycle/wiring reference for M1 | `truck-geometry/src/arrange.rs` (3,116) | pattern only, per the spec (not its dyadic-only restriction) |

## Quarantined modules to port

Sizes are lines including tests. "Foundation" is the crate-internal code a
module needs carried with it.

| Module | Lines | Gate | Foundation it needs | Builds (`quarantined` feature) / own tests |
|---|---:|---|---|---|
| `truck-shapeops/src/fillet/experiment.rs` | 1,600 | M2 | `truck_geometry`, `truck_meshalgo`; fillet `mod.rs` (979) | yes / `fillet` 6 pass (+1 lib) |
| `truck-certified/src/kernel/canal.rs` | 1,683 | M2 | `kernel` | yes / `kernel_canal` 12 pass |
| `construct/canal.rs` | 608 | M2 | `construct`, `hull`, `certified_map` | yes / `construct_canal` 5 pass |
| `construct/setback.rs` | 1,666 | M2 | `construct`, `hull` | yes / `construct_setback` 4 pass |
| `construct/face_consumption.rs` | 567 | M2 | `construct`, `certified_map` | yes / `construct_face_consumption` 4 pass |
| `construct/deflate.rs` | 768 | M2/M3 | `construct` | yes / `deflate_seam_conformance` 8 pass |
| `construct/contact3.rs` | 836 | M2/M3 | `construct`, `hull`, `certified_map`, `kernel`, `truck_base` | yes / `construct_contact3` 5 pass |
| `construct/normal_cone.rs` | 859 | M3/M5 | `construct`, `hull` | yes / 4 unit tests pass |
| `construct/correspondence.rs` | 230 | M4 | `construct` | yes / `construct_correspondence` 7 pass |
| `construct/gordon.rs` | 280 | M4 | `construct`, `truck_geometry` | yes / `construct_gordon` 4 pass |
| `construct/banded.rs` | 275 | M4 | `construct` | yes / `construct_banded` 6 pass |
| `construct/thickness.rs` | 743 | M5/M6 | `construct`, `hull`, `certified_map`, `truck_base` | yes / `construct_thickness` 5 pass |
| `construct/offset_strata.rs` | 656 | M5 | `construct`, `hull`, `certified_map`, `kernel`, `truck_base` | yes / `construct_offset_strata` 5 pass |
| `construct/shell.rs` | 620 | M5 | `construct`, `hull`, `truck_base`, `truck_geometry` | yes / `construct_shell` 5 pass |
| `construct/stars.rs` | 783 | M5 | `construct`, `hull`, `certified_map` | yes / `construct_stars` 5 pass |
| `construct/graphdisk.rs` | 483 | M5 | `construct` | yes / `construct_graphdisk` 6 pass |

The shared foundation is small: `construct/mod.rs` (267), `hull.rs` (541),
`certified_map.rs` (696), `kernel/mod.rs` (158), about 1,660 lines. The
items the candidates use most are `construct::refusal`, `construct::Interval`
and `construct::loft`. Porting plan: move the foundation pieces a gate needs
into `truck-shapeops/src/boolean/` when that gate's first module lands (the
spec's "abstraction only with a concrete consumer" rule), not ahead of it.

## Removed in M0

| Removed | Lines | Why |
|---|---:|---|
| `truck-shapeops/src/transversal/{integrate,divide_face,faces_classification,loops_store}` | ~2,545 | The legacy truck boolean (`and`/`or`); its only consumers were one probe test and one example, both removed |
| `truck-shapeops/src/alternative.rs` | ~40 | Used only by the removed `integrate` |
| `truck123d/src/probe_tub.rs` + `tests/lp_topo_probe{1,2,3}.rs` | ~5,100 | Harness-only probe; nothing in production references it |
| `truck123d/tests/{coincidence_diagnostic,engine_cover_census}.rs` | | Did not compile since `c51727c9` (missing `carrier_spline`, `boolean::diag`) |
| `truck123d/tests/g0_tolerance_boolean_probe.rs`, `examples/punched-cube-shapeops.rs` | | Only consumers of the removed `and`/`or` |

Kept: `transversal/intersection_curve` and `polyline_construction`, now
`#[cfg(test)]`. The float cover's tests compare against them. (STATE marked
all of `transversal/` dead; that was wrong.)

Also fixed: six test targets (`m0_multispan_metamorphic`, `g6_mixed_loft_nets`,
`lpadm_loft_admission`, `row_census`, `realize_oracle`) did not compile since
Step 3 added `TreeNode::BlendRewrite`. `cargo check --workspace --all-targets`
is clean again.

## Baseline counters

Event-only (no behavior change), read from the `G-WIT` line:

| Counter | Meaning | Existing or new |
|---|---|---|
| `m2.span_fp_extracted`, `m2.span_iv_extracted` | span Bezier grids materialized (float, interval) | existing |
| `m0.span_node_pairs_visited` | Span-BVH node pairs popped in `active_span_pairs` | new |
| `m0.span_pairs_active` | leaf span pairs surviving the BVH | new |
| `m0.general_ssi_marches` | calls of the general surface-surface march | new |
| `excluded` / `unresolved` cells | R3 cover cells left undecided | existing (G-2/COVER-1 lines) |

Not added: `scalar_ssi_calls` and `distance_nodes_visited` count code that
lands in M3 and M5; they are added with it.

Baseline values (quick profile, realize path, upstream text-to-cad rows,
2026-11-30, the last `G-WIT` line of each row's process):

| Row | `m0.general_ssi_marches` | span counters |
|---|---:|---|
| examples/circular_flange | 522 | 0 |
| examples/l_bracket | 1,079 | 0 |
| examples/pulley_wheel | 420 | 0 |
| examples/spur_gear_blank | 67 | 0 |
| examples/keyed_shaft_hub | 444 | 0 |
| dfm/sheet | 8,589 | 0 |
| dfm/cnc | 263 | 0 |
| motorbike/front_fork | 63 | 0 |
| motorbike/handlebar | 16 | 0 |
| motorbike/headlight | 374 | 0 |
| motorbike/rear_wheel | 94 | 0 |
| motorbike/front_wheel | 90 | 0 |

These rows are all analytic (no spline carriers), so the span counters are
zero; spline-heavy rows (lofts) are where M3 must show its reduction. Wall
times are not recorded: on this host they varied about 3x between identical
runs of the same build on 2026-11-30, so they are not evidence.

## Stated departures from the reuse plan

- **`face_arrangement::VertexGrid2D` is not reused by M1's `offset2d.rs`.**
  It is a spatial index fixed to the UV snapping tolerance (`POINT_TOL =
  1e-12`) and switches on only above 64 vertices, below which it falls back
  to a sorted scan. Offset profiles have tens of vertices in model units;
  using it would mean changing the tolerance contract of a live hot path for
  no gain. `offset2d.rs` matches endpoints directly.
