# Geometry patterns register

Every input-geometry fact that stalled a packet, with the measurement that
would have shown it before the packet was written. Each row is a standing
field of the row geometry map (`loop/geomap/<row>.json`, produced by GM
packets). A new surprise adds a row here AND a field to the map before the
next packet on that line is authored (ORCHESTRATOR, "Directive: measure the
possibility space first").

The full enumeration (every cell that CAN occur, per layer, with predefined
bins including AMBIG and OUT) is `loop/POSSIBILITY_ATLAS.md`; each row here
is one atlas cell (atlas §9).

Status: `measured` = the map has the field; `booked` = a GM packet owes it.

## Representation (per face / per leaf)

| # | pattern | bit us in | measurement (map field) | status |
|---|---|---|---|---|
| P1 | trim loop_uv order transposed against the surface's own corner parameterization | G-2, G-2B, G-2C (3 packets of dangling-end repair) | `face.trim_surface_corner_gap` and `edge.side_gap` (one shared edge evaluated from both faces), max and histogram | measured (GM-1; faces/edges summary only, full tables GM-2) |
| P2 | face bounding box from loop corners, not the control net (spline bulge outside the box) | RZ-63 (broadphase completeness silently false) | `face.bbox_vs_net_hull` excess | measured (GM-1; faces/edges summary only, full tables GM-2) |
| P3 | mixed line/spline faces built without a net (netless spline face) | G-4, C-25 (13 downstream bodies) | `face.kind` histogram incl. `spline_netless` | measured (GM-1; faces/edges summary only, full tables GM-2) |
| P4 | non-quad faces (earclip triangles, n-gons) with no net | RZ-67..RZ-69 | `face.kind` = triangle / ngon, with/without net | measured (GM-1; faces/edges summary only, full tables GM-2) |
| P5 | trimmed composition faces (prism trimmed by a recorded composition) | RZ-70 | `face.trim_vertex_count`, `face.trim_is_simple` | measured (GM-1; faces/edges summary only, full tables GM-2) |
| P6 | periodic splines recorded as clamped open chains | RZ-48 | `face.net_periodic_closure_gap` (first/last control row distance) | measured (GM-1; faces/edges summary only, full tables GM-2) |
| P7 | parameterization orientation inconsistent between neighbouring faces | G-2C (lead hypothesis for the loop-backs) | `edge.orientation_agrees` (shared edge traversed opposite ways by its two faces; parameter normal vs outward normal sign per face) | measured (GM-1; faces/edges summary only, full tables GM-2) |
| P8 | degenerate / near-singular patches (collapsed edge, zero-area corner) | (latent) | `face.min_jacobian`, `face.collapsed_edges` | measured (GM-1; faces/edges summary only, full tables GM-2) |

| P10 | membership / tessellation proxy deviation: a curved face vs the triangle fan of its loop vertices (spline faces bulge up to 14.7 beyond their corner hull) | R4 "certified" seeds are certified against the proxy (spec §18.1) | `face.proxy_deviation` (max surface-to-fan distance per face) | booked (GM-2) |
| P9 | feature size and near-miss gaps comparable to `tau_in` (smallest edge / face / wall; smallest gap between non-touching surfaces, each / `tau_in`) | (latent; decides whether graded float merges are safe) | `scale.min_edge`, `scale.min_face_area`, `scale.min_wall`, `scale.near_miss_gaps` histogram in units of `tau_in` | booked (GM-2) |

## Tree and operands

| # | pattern | bit us in | measurement | status |
|---|---|---|---|---|
| T1 | the same tool leaf applied twice (duplicate subexpression), whole-leaf coincidence | RZ-59, RZ-61, RZ-74 | `tree.duplicate_leaf_digests` | measured (GM-1; faces/edges summary only, full tables GM-2) |
| T2 | operand not closed / not manifold (open sheet, non-2 edge use) | (guarded by the LeafBoundary incidence audit) | `leaf.closed`, `leaf.euler_characteristic`, `leaf.edge_use_histogram` | measured (GM-1; faces/edges summary only, full tables GM-2) |

## Pairs (the contact between operands)

| # | pattern | bit us in | measurement | status |
|---|---|---|---|---|
| C1 | intersection curve hugging a face edge (curve in the u >= 1-1e-7 slab) | RZ-75 | `pair.curve_to_trim_distance` min / histogram along each traced arc | measured (GM-1; faces/edges summary only, full tables GM-2) |
| C2 | shallow-angle / near-tangent contact | G-2 (mesh SSI broke there) | `pair.normal_angle_along_curve` min / histogram per arc; count below 1, 5, 15 degrees | measured (GM-1; faces/edges summary only, full tables GM-2) |
| C3 | coincident or overlapping faces between operands | RZ-60, RZ-72 | `pair.coincidence_candidates` (sampled two-sided distance below tau_in over area) | measured (GM-1; faces/edges summary only, full tables GM-2) |
| C4 | edge-edge corner coincidences (degree-3 seeds) | G-2D (4 itemized) | `seed.degree` histogram with identities | measured (G-2D L2) |
| C5 | broadphase misses | RZ-63 | `seed.broadphase_misses` | measured (G-2D L2) |

| C6 | an independent reference for the whole result (expected volume, Euler characteristic) | (none: the pipeline has no outside check of its answer) | `reference.volume`, `reference.euler` from a pipeline-independent method (mesh Boolean / voxel volume) | booked (GM-2) |

## Stage hand-offs

| # | pattern | bit us in | measurement | status |
|---|---|---|---|---|
| S1 | producer delivers measure-completeness, consumer demands count-completeness | TT-6B (H-10) | each stage's accepted-input predicate run on the producer's real output (`handoff.<stage>.accepts`) | booked (GM-1 for R4) |
| S2 | adjacent fragments classify on different sides | G-2D -> R4 | `fragment.adjacency`, `fragment.side` per classifier probe, disagreeing pairs itemized with geometry | measured (GM-1; faces/edges summary only, full tables GM-2) |
| S3 | float pieces of one intersection arc computed separately on its two faces (R6 needs exact shared edges) | predicted for G-3 | `arc.two_sided_model_gap` (the arc as evaluated through face A's piece vs face B's piece) | measured (GM-1; faces/edges summary only, full tables GM-2) |

## Instruments (measurement soundness)

| # | pattern | bit us in | rule |
|---|---|---|---|
| I1 | instrument measured a different function from the one claimed | RZ-72 (same-parameter gap map), RZ-73 (unsound residual product form) | every instrument states its formula and passes a known-answer control before its numbers enter a claim |
| I2 | a metric that can be inflated without covering anything (leaf share) | TT-5 | prefer measure/identity metrics; state how the metric could be gamed |
| I3 | a baseline that does not reproduce | G-2B 8232 vs G-2C 833 | every packet re-measures its baseline on its own base first (L0) |
