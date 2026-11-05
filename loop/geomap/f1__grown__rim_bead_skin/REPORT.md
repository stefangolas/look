# Geometry map report: f1__grown__rim_bead_skin

| meta | value |
|---|---|
| schema | geomap-1 |
| dump_schema | gm4/2 |
| packet | GM-2B |
| row | f1/grown/rim_bead_skin |
| command | cargo test --profile quick -p truck123d --test geomap_rows -- --ignored --nocapture |
| tau_in | 0.1 |
| units | model |
| reference |  |
| population_note | full per-entity tables from the layered gm4/2 dump; witness.csv carries WIT-1 events and margins |

## Tables

| table | rows | failing rows (any `_ok` = 0) |
|---|---|---|
| adjacency | 0 | - |
| arcs | 117 | - |
| edges | 8204 | 288 |
| faces | 4148 | 0 |
| fragments | 0 | - |
| leaves | 2 | 0 |
| pairs | 662 | - |
| seeds | 104 | - |
| tree | 2 | - |
| witness | 0 | - |

## adjacency (0 rows)

(empty)

## arcs (117 rows)

| signature | count | share |
|---|---|---|
| arc | 117 | 100.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| seed_start | 105 | 4611686018427387904 | 4611686018427387931 | 4611686018427388006 |
| seed_end | 116 | 4611686018427387906 | 4.612e+18 | 4611686018427388007 |
| length | 117 | 0.1106 | 11.64 | 60.73 |
| two_sided_gap | 117 | 3.265e-13 | 6.921e-13 | 1.726e-12 |

## edges (8204 rows)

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
| (7016 more signatures) | | |

| column | n | min | median | max |
|---|---|---|---|---|
| face_a | 8204 | 0 | 1000 | 2918 |
| face_b | 8204 | 1 | 1050 | 2919 |
| side_gap | 8204 | 0 | 0 | 126.1 |
| side_gap_ok | 8204 | 0 | 1 | 1 |
| length | 8204 | 1.24 | 47.55 | 504.3 |

Failing rows: 288 (first 15)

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

## faces (4148 rows)

| signature | count | share |
|---|---|---|
| net\|id | 3964 | 95.6% |
| net\|None | 184 | 4.4% |

| column | n | min | median | max |
|---|---|---|---|---|
| net | 4148 | 1 | 1 | 1 |
| trim_vertex_count | 4148 | 3 | 4 | 4 |
| trim_is_simple_ok | 4148 | 1 | 1 | 1 |
| bbox_vs_net_hull | 3964 | 1.421e-14 | 1.137e-13 | 6.821e-13 |
| crossed | 4148 | 0 | 0 | 1 |
| arcs_count | 4148 | 0 | 0 | 7 |
| pieces_count | 4148 | 0 | 0 | 0 |
| proxy_deviation | 3964 | 3.491e-06 | 0.1903 | 1.869 |
| degeneracy | 3964 | 37.86 | 1046 | 6453 |

## fragments (0 rows)

(empty)

## leaves (2 rows)

| signature | count | share |
|---|---|---|
| digest=9728307281059754015 | 1 | 50.0% |
| digest=10242332906858465944 | 1 | 50.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| faces_count | 2 | 1228 | 2074 | 2920 |
| edges_count | 2 | 2430 | 4102 | 5774 |
| vertices_count | 2 | 1204 | 2030 | 2856 |
| euler | 2 | 2 | 2 | 2 |
| closed_ok | 2 | 1 | 1 | 1 |

## pairs (662 rows)

| signature | count | share |
|---|---|---|
| float_decided | 632 | 95.5% |
| transversal | 30 | 4.5% |

| column | n | min | median | max |
|---|---|---|---|---|
| min_gap | 662 | 0.5153 | 7.462 | 26.06 |
| min_gap_tau | 662 | 5.153 | 74.62 | 260.6 |
| normal_angle_deg | 662 | 87.79 | 153.5 | 179.4 |
| near_miss | 662 | 0 | 0 | 0 |

## seeds (104 rows)

| signature | count | share |
|---|---|---|
| ssi_seed\|in_sliver\|bulge | 50 | 48.1% |
| ssi_seed | 30 | 28.8% |
| ssi_seed\|bulge | 18 | 17.3% |
| ssi_seed\|in_sliver | 6 | 5.8% |

| column | n | min | median | max |
|---|---|---|---|---|
| other_leaf | 104 | 0 | 0 | 1 |
| other_face | 104 | 34 | 1602 | 2078 |
| tau | 104 | 0.01218 | 0.3722 | 0.9878 |
| degree | 104 | 2 | 2 | 4 |
| side_gap | 104 | 0 | 0.04028 | 0.4994 |

## tree (2 rows)

| column | n | min | median | max |
|---|---|---|---|---|
| digest | 2 | 9728307281059754015 | 9.985e+18 | 10242332906858465944 |

## witness (0 rows)

(empty)

