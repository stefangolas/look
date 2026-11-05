# Geometry map report: f1__grown__headrest_shoulder_mirror_skin

| meta | value |
|---|---|
| schema | geomap-1 |
| dump_schema | gm4/2 |
| packet | GM-2B |
| row | f1/grown/headrest_shoulder_mirror_skin |
| command | cargo test --profile quick -p truck123d --test geomap_rows -- --ignored --nocapture |
| tau_in | 0.1 |
| units | model |
| reference |  |
| population_note | full per-entity tables from the layered gm4/2 dump; witness.csv carries WIT-1 events and margins |

## Tables

| table | rows | failing rows (any `_ok` = 0) |
|---|---|---|
| adjacency | 0 | - |
| arcs | 65 | - |
| edges | 6244 | 342 |
| faces | 3168 | 0 |
| fragments | 0 | - |
| leaves | 2 | 0 |
| pairs | 312 | - |
| seeds | 64 | - |
| tree | 2 | - |
| witness | 0 | - |

## adjacency (0 rows)

(empty)

## arcs (65 rows)

| signature | count | share |
|---|---|---|
| arc | 65 | 100.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| seed_start | 65 | 4611686018427387904 | 4611686018427387922 | 4611686018427387966 |
| seed_end | 51 | 4611686018427387905 | 4611686018427387951 | 4611686018427387967 |
| length | 65 | 0.128 | 17.56 | 70.04 |
| two_sided_gap | 65 | 4.687e-13 | 8.496e-12 | 7.117e-11 |

## edges (6244 rows)

| signature | count | share |
|---|---|---|
| 0->1 | 2 | 0.0% |
| 1->2 | 2 | 0.0% |
| 2->3 | 2 | 0.0% |
| 3->4 | 2 | 0.0% |
| 4->5 | 2 | 0.0% |
| 5->6 | 2 | 0.0% |
| 6->7 | 2 | 0.0% |
| 7->8 | 2 | 0.0% |
| 8->9 | 2 | 0.0% |
| 9->10 | 2 | 0.0% |
| 10->11 | 2 | 0.0% |
| 11->12 | 2 | 0.0% |
| 12->13 | 2 | 0.0% |
| 13->14 | 2 | 0.0% |
| 14->15 | 2 | 0.0% |
| 15->16 | 2 | 0.0% |
| 16->17 | 2 | 0.0% |
| 17->18 | 2 | 0.0% |
| 18->19 | 2 | 0.0% |
| 19->20 | 2 | 0.0% |
| (5988 more signatures) | | |

| column | n | min | median | max |
|---|---|---|---|---|
| face_a | 6244 | 0 | 1292 | 2918 |
| face_b | 6244 | 1 | 1360 | 2919 |
| side_gap | 6244 | 0 | 0 | 126.1 |
| side_gap_ok | 6244 | 0 | 1 | 1 |
| length | 6244 | 2.069 | 65.39 | 504.3 |

Failing rows: 342 (first 15)

| leaf | edge_v0 | edge_v1 | signature | side_gap_ok |
|---|---|---|---|---|
| 0 | 0 | 1 | 0->2788 | 0 |
| 0 | 1 | 2 | 1->2789 | 0 |
| 0 | 1 | 67 | 2788->2789 | 0 |
| 0 | 2 | 3 | 2->2790 | 0 |
| 0 | 2 | 67 | 2789->2790 | 0 |
| 0 | 3 | 4 | 3->2791 | 0 |
| 0 | 3 | 67 | 2790->2791 | 0 |
| 0 | 4 | 5 | 4->2792 | 0 |
| 0 | 4 | 67 | 2791->2792 | 0 |
| 0 | 5 | 6 | 5->2793 | 0 |
| 0 | 5 | 67 | 2792->2793 | 0 |
| 0 | 6 | 7 | 6->2794 | 0 |
| 0 | 6 | 67 | 2793->2794 | 0 |
| 0 | 7 | 8 | 7->2795 | 0 |
| 0 | 7 | 67 | 2794->2795 | 0 |

## faces (3168 rows)

| signature | count | share |
|---|---|---|
| net\|id | 2984 | 94.2% |
| net\|None | 184 | 5.8% |

| column | n | min | median | max |
|---|---|---|---|---|
| net | 3168 | 1 | 1 | 1 |
| trim_vertex_count | 3168 | 3 | 4 | 4 |
| trim_is_simple_ok | 3168 | 1 | 1 | 1 |
| bbox_vs_net_hull | 2984 | 1.421e-14 | 1.137e-13 | 4.832e-13 |
| crossed | 3168 | 0 | 0 | 1 |
| arcs_count | 3168 | 0 | 0 | 6 |
| pieces_count | 3168 | 0 | 0 | 0 |
| proxy_deviation | 2984 | 3.491e-06 | 0.433 | 1.869 |
| degeneracy | 2984 | 132.5 | 1387 | 6453 |

## fragments (0 rows)

(empty)

## leaves (2 rows)

| signature | count | share |
|---|---|---|
| digest=9728307281059754015 | 1 | 50.0% |
| digest=6721048959371211152 | 1 | 50.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| faces_count | 2 | 248 | 1584 | 2920 |
| edges_count | 2 | 470 | 3122 | 5774 |
| vertices_count | 2 | 224 | 1540 | 2856 |
| euler | 2 | 2 | 2 | 2 |
| closed_ok | 2 | 1 | 1 | 1 |

## pairs (312 rows)

| signature | count | share |
|---|---|---|
| float_decided | 247 | 79.2% |
| transversal | 65 | 20.8% |

| column | n | min | median | max |
|---|---|---|---|---|
| min_gap | 261 | 1.7 | 14.06 | 48.37 |
| min_gap_tau | 261 | 17 | 140.6 | 483.7 |
| normal_angle_deg | 261 | 47.65 | 146.3 | 179.1 |
| near_miss | 312 | 0 | 0 | 0 |

## seeds (64 rows)

| signature | count | share |
|---|---|---|
| ssi_seed\|bulge | 36 | 56.2% |
| ssi_seed | 21 | 32.8% |
| ssi_seed\|in_sliver\|bulge | 6 | 9.4% |
| ssi_seed\|in_sliver | 1 | 1.6% |

| column | n | min | median | max |
|---|---|---|---|---|
| other_leaf | 64 | 0 | 0 | 1 |
| other_face | 64 | 0 | 2146 | 2690 |
| tau | 64 | 0.03668 | 0.6208 | 0.9994 |
| degree | 64 | 1 | 2 | 3 |
| side_gap | 64 | 0 | 0.1239 | 4.089 |

## tree (2 rows)

| column | n | min | median | max |
|---|---|---|---|---|
| digest | 2 | 6721048959371211152 | 8.225e+18 | 9728307281059754015 |

## witness (0 rows)

(empty)

