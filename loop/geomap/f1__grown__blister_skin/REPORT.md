# Geometry map report: f1__grown__blister_skin

| meta | value |
|---|---|
| schema | geomap-1 |
| dump_schema | gm4/2 |
| packet | GM-2B |
| row | f1/grown/blister_skin |
| command | cargo test --profile quick -p truck123d --test geomap_rows -- --ignored --nocapture |
| tau_in | 0.1 |
| units | model |
| reference |  |
| population_note | full per-entity tables from the layered gm4/2 dump; witness.csv carries WIT-1 events and margins |

## Tables

| table | rows | failing rows (any `_ok` = 0) |
|---|---|---|
| adjacency | 25656 | - |
| arcs | 75 | - |
| edges | 6412 | 325 |
| faces | 3252 | 0 |
| fragments | 3326 | 3006 |
| leaves | 2 | 0 |
| pairs | 394 | - |
| seeds | 74 | - |
| tree | 2 | - |
| witness | 2 | - |

## adjacency (25656 rows)

| signature | count | share |
|---|---|---|
| authored | 12972 | 50.6% |
| trace | 12684 | 49.4% |

| column | n | min | median | max |
|---|---|---|---|---|
| shared_v0 | 25656 | 0 | 2818 | 5764607524275748901 |
| shared_v1 | 25656 | 1 | 4.612e+18 | 5764607524275748902 |

## arcs (75 rows)

| signature | count | share |
|---|---|---|
| arc | 75 | 100.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| seed_start | 75 | 4611686018427387904 | 4611686018427387922 | 4611686018427387976 |
| seed_end | 75 | 4611686018427387906 | 4611686018427387954 | 4611686018427387977 |
| length | 75 | 0 | 13.92 | 62.88 |
| two_sided_gap | 75 | 1.271e-13 | 1.605e-11 | 4.597e-11 |

## edges (6412 rows)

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
| (6076 more signatures) | | |

| column | n | min | median | max |
|---|---|---|---|---|
| face_a | 6412 | 0 | 1249 | 2918 |
| face_b | 6412 | 1 | 1318 | 2919 |
| side_gap | 6412 | 0 | 0 | 126.1 |
| side_gap_ok | 6412 | 0 | 1 | 1 |
| length | 6412 | 2.069 | 65.39 | 504.3 |

Failing rows: 325 (first 15)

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

## faces (3252 rows)

| signature | count | share |
|---|---|---|
| net\|id | 3068 | 94.3% |
| net\|None | 184 | 5.7% |

| column | n | min | median | max |
|---|---|---|---|---|
| net | 3252 | 1 | 1 | 1 |
| trim_vertex_count | 3252 | 3 | 4 | 4 |
| trim_is_simple_ok | 3252 | 1 | 1 | 1 |
| bbox_vs_net_hull | 3068 | 1.421e-14 | 1.137e-13 | 4.832e-13 |
| crossed | 3252 | 0 | 0 | 1 |
| arcs_count | 3252 | 0 | 0 | 5 |
| pieces_count | 3252 | 1 | 1 | 2 |
| min_piece_area | 3252 | 2.329 | 1328 | 9881 |
| proxy_deviation | 3068 | 3.491e-06 | 0.4488 | 1.869 |
| degeneracy | 3068 | 132.5 | 1396 | 6453 |

## fragments (3326 rows)

| signature | count | share |
|---|---|---|
| pip_split | 3006 | 90.4% |
| pip_unanimous | 320 | 9.6% |

| column | n | min | median | max |
|---|---|---|---|---|
| area | 3326 | 2.329 | 1327 | 9881 |
| seed_x | 3326 | -1980 | -443.9 | 700 |
| seed_y | 3326 | -396 | 7.693 | 396 |
| seed_z | 3326 | 104.4 | 344.8 | 699 |
| seed_inside_ok | 3326 | 0 | 0 | 1 |

Failing rows: 3006 (first 15)

| fragment | leaf | face | signature | seed_inside_ok |
|---|---|---|---|---|
| 0 | 0 | 0 | pip_split | 0 |
| 1 | 0 | 1 | pip_split | 0 |
| 2 | 0 | 2 | pip_split | 0 |
| 3 | 0 | 3 | pip_split | 0 |
| 4 | 0 | 4 | pip_split | 0 |
| 5 | 0 | 5 | pip_split | 0 |
| 6 | 0 | 6 | pip_split | 0 |
| 7 | 0 | 7 | pip_split | 0 |
| 8 | 0 | 8 | pip_split | 0 |
| 9 | 0 | 9 | pip_split | 0 |
| 10 | 0 | 10 | pip_split | 0 |
| 11 | 0 | 11 | pip_split | 0 |
| 12 | 0 | 12 | pip_split | 0 |
| 13 | 0 | 13 | pip_split | 0 |
| 14 | 0 | 14 | pip_split | 0 |

## leaves (2 rows)

| signature | count | share |
|---|---|---|
| digest=9728307281059754015 | 1 | 50.0% |
| digest=13963800238711418171 | 1 | 50.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| faces_count | 2 | 332 | 1626 | 2920 |
| edges_count | 2 | 638 | 3206 | 5774 |
| vertices_count | 2 | 308 | 1582 | 2856 |
| euler | 2 | 2 | 2 | 2 |
| closed_ok | 2 | 1 | 1 | 1 |

## pairs (394 rows)

| signature | count | share |
|---|---|---|
| float_decided | 330 | 83.8% |
| transversal | 64 | 16.2% |

| column | n | min | median | max |
|---|---|---|---|---|
| min_gap | 373 | 2.933 | 19.21 | 57.85 |
| min_gap_tau | 373 | 29.33 | 192.1 | 578.5 |
| normal_angle_deg | 373 | 19.88 | 83.34 | 179 |
| near_miss | 394 | 0 | 0 | 0 |

## seeds (74 rows)

| signature | count | share |
|---|---|---|
| ssi_seed | 42 | 56.8% |
| ssi_seed\|bulge | 19 | 25.7% |
| ssi_seed\|in_sliver\|bulge | 13 | 17.6% |

| column | n | min | median | max |
|---|---|---|---|---|
| other_leaf | 74 | 0 | 0 | 1 |
| other_face | 74 | 2 | 199.5 | 716 |
| tau | 74 | 0.05222 | 0.515 | 0.9457 |
| degree | 74 | 2 | 2 | 4 |
| side_gap | 74 | 0 | 1.146e-13 | 0.6938 |

## tree (2 rows)

| column | n | min | median | max |
|---|---|---|---|---|
| digest | 2 | 9728307281059754015 | 1.185e+19 | 13963800238711418171 |

## witness (2 rows)

| column | n | min | median | max |
|---|---|---|---|---|
| count | 1 | 560 | 560 | 560 |
| decisions | 1 | 3163952 | 3163952 | 3163952 |
| min_cliff | 1 | 1 | 1 | 1 |

