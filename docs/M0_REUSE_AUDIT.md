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

## M2 port record (2026-12-01)

What each M2 module became on the live `ResultTable` + `RationalNet` path,
and what was not ported, with the reason.

| Module | Ported as | Not ported (reason) |
|---|---|---|
| `kernel/canal.rs` (R7 joint station) | `blend_curved::solve_station`: one Newton state authors centre and both springs on exact signed-distance offsets; every analytic station is Krawczyk-certified (`certify_station`, private outward-rounded intervals) | The interval tube certificate between stations: the surface between stations is measured (`canal_deviation`), not proved. Rational (net) supports have no interval field yet. |
| `construct/canal.rs` | Sector regularity `1 - r k (N.e)` (Theorem 5.1, constant radius) | Variable-radius terms: no variable-radius blend exists yet. |
| `construct/setback.rs` | `blend_rewrite`'s degree >= 4 corner: the corner-advance rule, Hermite ribbons whose first two rows reproduce the arc and its cross-derivative, hub quads over consecutive rail pairs. A fillet's cut arc is the exact rational quadratic raised to degree 3 (so ribbon and fillet share one curve with one parameter); rails and spokes carry one parameter on both faces. | The delivered cross step: there is no upstream trace delivering it, so the advance is the largest fraction of each cut (0.5, 0.25, ...) keeping every hub rail at least half its chord along it. The four interval certification counts (boundary, G1 hull, regularity hull, graph-disk embeddedness) depend on `graphdisk`, `banded` and `residual_solve`; the port checks regularity and outward orientation at samples instead (`FloatDecided`). Planar supports only, as the spec requires until curved cross-derivative conditions are derived. |
| `construct/face_consumption.rs` | Its closed-chord envelope, on curved supports: when every spring lies on the patch beyond a seam, the patches between edge and seam are consumed whole and the patch beyond takes the spring rail (`blend_curved`, `beyond` / `vanished`). | The general trimmed-pcurve arrangement (partial chords, a seam crossed mid-edge): it needs the UV arrangement with cell labels; refused today ("spring crosses a support seam that does not bound a strip"). |
| `construct/contact3.rs` | — | No consumer yet: a corner where three curved fillets meet (the three-support ball) is not built in M2; planar triple corners use the closed-form sphere. Booked with that corner. |
| `construct/deflate.rs` | — | No M2 consumer: curved blends refuse nets with a pole, and every blend seam is identified by construction (shared vertex ids, one curve and parameter on both faces, checked by the incidence table's E1), not by coefficient identity. Its collapsed-edge certificate belongs with the loft-apex work (M3/M4). |
| `fillet/experiment.rs` | Superseded: its relay spheres, circle arcs and Bezier interpolation are what `blend_curved` does with exact stations, exact rational arcs and adaptive homogeneous interpolation. | The module itself is a truck-topology prototype (`IntersectionCurve`, `PCurve` over NURBS shells) with no path onto `ResultTable`; porting it would add a second fillet implementation. |

## M4 port record (2026-12-01)

| Module | Ported as | Departures (spec-mandated or noted) |
|---|---|---|
| `construct/correspondence.rs` | `truck123d::realize::leaf::guided_loft::resolve_correspondence`: explicit anchor first (validated, never second-guessed), then strict separation-margin `VertexSumSq` argmin refusing `AmbiguousCorrespondence` on ties. | **Rev 2 audit fix (§I.3 L1):** The quarantined `r = 2` forced shift-0 bypass is deliberately removed because two arcs do not imply a unique correspondence without an explicit anchor or strict margin. |
| `construct/banded.rs` | `guided_loft::BandedFactor`: no-pivot totally-positive banded LU factorization over Schoenberg–Whitney collocation matrices (de Boor–Pinkus stability), cached across all 4 homogeneous channels, refusing `SingularInterpolationSystem` on zero pivots. | Float pivots with recorded `min_pivot_abs` (`FloatDecided`) rather than interval `BandedFactor` (matches live graded-realization architecture). |
| `construct/gordon.rs` | `guided_loft::gordon_surface`: factorized `S = S_u + S_v - S_uv` reusing only two 1-D banded factorizations (`factor_u`, `factor_v`), delivering live `RationalNet` + `build_gordon_solid_leaf`. | Extended per Rev 2 §I.3 L3/L4 with: (1) explicit `CrossingPolicy` (no silent averaging, Prop 3.4); (2) rational log-weight cycle check + per-curve rescaling over the crossing bipartite graph; (3) common-basis refinement across arbitrary multi-span knot vectors; (4) global denominator positivity audit via M3's `SeparableExtractor`. |

## M5 port record (2026-12-01)

| Module | Ported as | Departures (spec-mandated or noted) |
|---|---|---|
| `construct/thickness.rs` | `shell_rewrite::check_analytic_focal_homotopy` + `check_spline_focal_homotopy` (via M3 `RationalNet::eval_jet2_uv`): Theorem 6.1 signed focal-homotopy check across `[0, t]` using both principal factors and conservative `1 + K_lo τ² - 2 τ H_*`. | **Rev 2 audit fix (§I.6 Thm 6.1 & 6.3):** Checks BOTH `1 - τ κ₁ > 0` and `1 - τ κ₂ > 0` across `[0, t]` (catching double-inverted post-focal regions); bottleneck screening uses hierarchical `DistanceOracle` (not blind adjacent-face exclusion). |
| `construct/offset_strata.rs` | `shell_rewrite::offset_analytic_carrier` (`Plane`/`Cylinder`/`Sphere`/`Cone`/`Torus` exact analytic offsets + focal collapse refusal). | Edge canals and corner spheres for global self-intersecting offsets land in M7's `candidate_arrange.rs`. |
| `construct/stars.rs`, `construct/graphdisk.rs` | `shell_rewrite::find_star_projection`: positive-projection direction search (`w · n_i > 0`) for local vertex/seam stars. | Graded float star check (`FloatDecided`) matching live `ResultTable` architecture. |
| `construct/shell.rs` | `shell_rewrite::shell_result_table` + `distance_oracle::DistanceOracle` (Theorem 6.4 threshold-first early exits + Theorem 6.3 sound separation + planar zero-offset openings + atomic `ResultTable` assembly). | Replaces `truck_evidence::contact` flat-patch funnel with shared BVH `DistanceOracle` + exact `LeafBoundary` incidence assembly; supports R2–R6 Boolean re-entry directly. |

---

## C0–C5 Port & Quarantine Retirement Record (2026-12-02)

| Quarantined Source | Live Replacement | Status |
|---|---|---|
| `truck-shapeops/src/fillet/` (4 files, 3,154 LOC) + `tests/fillet.rs` (500 LOC) | `boolean/blend_rewrite.rs`, `boolean/blend_curved.rs` (+ `procedural` C3 offset-SSI / `contact3` / variable-radius canals) | **DELETED in C5** |
| `truck-certified/src/construct/deflate.rs` (768 LOC) | `boolean/proc_geom.rs` (`ChartRegularity`, `deflate_rational_net`, `certify_deflated_interior`, `seam_identified_nets`) | **PORTED in C0** |
| `truck-certified/src/construct/contact3.rs` (836 LOC) | `boolean/constrained_solve.rs` (`solve_three_support_corner_6x6`) + `boolean/blend_curved.rs::procedural::CurvedTripleCorner` | **PORTED in C2/C3** |
| `truck-certified/src/construct/normal_cone.rs` (859 LOC) | `boolean/proc_geom.rs::NormalCone` + `boolean/distance_oracle.rs::classify_edge_normal_cone` | **PORTED in C0/C4** |
| `truck-certified/src/construct/face_consumption.rs` (567 LOC) | `boolean/candidate_arrange.rs::curved::arrange_curved_sheet_uv` (Theorem 1.2) + `LocalityFrontier` (Theorem 1.3) | **PORTED in C4** |
| Remaining `vendor/truck/truck-certified/` (122k LOC) & `vendor/truck/truck-evidence/` (40k LOC) | All constructive math now lives on `ResultTable` + `SurfaceDag` + `ImplicitArc`. Remaining workspace references live outside `loop/IN_SESSION_EDITS` scope (`Cargo.toml`, `Cargo.lock`, `tests/{admission_v5_battery,certified_phase2_floor}.rs`, `showcases/src/cc_ports.rs`, plus legacy non-realize `truck123d/src/{bd_bridge,atlas,oracle/membership}.rs`). | **Ready for out-of-scope workspace removal packet** |
