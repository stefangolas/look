# Geometry map report: f1__engine_cover_core

| meta | value |
|---|---|
| schema | geomap-1 |
| dump_schema | gm4/2 |
| packet | GM-2B |
| row | f1/engine_cover_core |
| command | cargo test --profile quick -p truck123d --test geomap_rows -- --ignored --nocapture |
| tau_in | 0.1 |
| units | model |
| reference |  |
| population_note | full per-entity tables from the layered gm4/2 dump; witness.csv carries WIT-1 events and margins |

## Tables

| table | rows | failing rows (any `_ok` = 0) |
|---|---|---|
| adjacency | 0 | - |
| arcs | 10227 | - |
| edges | 10994 | 1798 |
| faces | 5863 | 0 |
| fragments | 0 | - |
| leaves | 20 | 0 |
| pairs | 25245 | - |
| seeds | 6967 | - |
| tree | 20 | - |
| witness | 0 | - |

## adjacency (0 rows)

(empty)

## arcs (10227 rows)

| signature | count | share |
|---|---|---|
| arc | 10227 | 100.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| seed_start | 10227 | 4611686018427387904 | 4611686018427390954 | 4611686018427394870 |
| seed_end | 6702 | 4611686018427387909 | 4.612e+18 | 4611686018427394869 |
| length | 10227 | 0 | 0.125 | 47.71 |
| two_sided_gap | 10227 | 0 | 9.166e-13 | 5.042 |

## edges (10994 rows)

| signature | count | share |
|---|---|---|
| 0->1 | 19 | 0.2% |
| 1->2 | 19 | 0.2% |
| 2->3 | 19 | 0.2% |
| 3->4 | 19 | 0.2% |
| 4->5 | 19 | 0.2% |
| 5->6 | 19 | 0.2% |
| 6->7 | 19 | 0.2% |
| 7->8 | 19 | 0.2% |
| 8->9 | 19 | 0.2% |
| 9->10 | 19 | 0.2% |
| 10->11 | 19 | 0.2% |
| 11->12 | 19 | 0.2% |
| 12->13 | 19 | 0.2% |
| 13->14 | 19 | 0.2% |
| 14->15 | 19 | 0.2% |
| 15->16 | 19 | 0.2% |
| 16->17 | 19 | 0.2% |
| 17->18 | 19 | 0.2% |
| 18->19 | 19 | 0.2% |
| 19->20 | 19 | 0.2% |
| (4493 more signatures) | | |

| column | n | min | median | max |
|---|---|---|---|---|
| face_a | 10994 | 0 | 343 | 1734 |
| face_b | 10994 | 1 | 395 | 1735 |
| side_gap | 10994 | 0 | 0 | 500.9 |
| side_gap_ok | 10994 | 0 | 1 | 1 |
| length | 10994 | 2.4 | 36.66 | 1815 |

Failing rows: 1798 (first 15)

| leaf | edge_v0 | edge_v1 | signature | side_gap_ok |
|---|---|---|---|---|
| 0 | 0 | 1 | 0->1500 | 0 |
| 0 | 1 | 2 | 1->1501 | 0 |
| 0 | 1 | 59 | 1500->1501 | 0 |
| 0 | 2 | 3 | 2->1502 | 0 |
| 0 | 2 | 59 | 1501->1502 | 0 |
| 0 | 3 | 4 | 3->1503 | 0 |
| 0 | 3 | 59 | 1502->1503 | 0 |
| 0 | 4 | 5 | 4->1504 | 0 |
| 0 | 4 | 59 | 1503->1504 | 0 |
| 0 | 5 | 6 | 5->1505 | 0 |
| 0 | 5 | 59 | 1504->1505 | 0 |
| 0 | 6 | 7 | 6->1506 | 0 |
| 0 | 6 | 59 | 1505->1506 | 0 |
| 0 | 7 | 8 | 7->1507 | 0 |
| 0 | 7 | 59 | 1506->1507 | 0 |

## faces (5863 rows)

| signature | count | share |
|---|---|---|
| net\|id | 4644 | 79.2% |
| net\|None | 1170 | 20.0% |
| quad\|id | 49 | 0.8% |

| column | n | min | median | max |
|---|---|---|---|---|
| net | 5863 | 0 | 1 | 1 |
| trim_vertex_count | 5863 | 3 | 4 | 4 |
| trim_is_simple_ok | 5863 | 1 | 1 | 1 |
| bbox_vs_net_hull | 4644 | 2.274e-13 | 4.547e-13 | 9.095e-13 |
| crossed | 5863 | 0 | 0 | 1 |
| arcs_count | 5863 | 0 | 0 | 237 |
| pieces_count | 5863 | 0 | 0 | 0 |
| proxy_deviation | 4693 | 0 | 0.2854 | 3.759 |
| degeneracy | 4693 | 11.51 | 901.1 | 4.784e+06 |

## fragments (0 rows)

(empty)

## leaves (20 rows)

| signature | count | share |
|---|---|---|
| digest=13434838670615764626 | 1 | 5.0% |
| digest=12101360876967689852 | 1 | 5.0% |
| digest=18334048207421047760 | 1 | 5.0% |
| digest=15745955840133544992 | 1 | 5.0% |
| digest=5901941613976127576 | 1 | 5.0% |
| digest=6384700859879349114 | 1 | 5.0% |
| digest=12717861760760479688 | 1 | 5.0% |
| digest=10181101542662689810 | 1 | 5.0% |
| digest=4424490249267298444 | 1 | 5.0% |
| digest=2192467478768663842 | 1 | 5.0% |
| digest=15284312498385775942 | 1 | 5.0% |
| digest=5203634777022046804 | 1 | 5.0% |
| digest=16256258469707187752 | 1 | 5.0% |
| digest=15381953265189082918 | 1 | 5.0% |
| digest=11829960125794559946 | 1 | 5.0% |
| digest=1739053494243932996 | 1 | 5.0% |
| digest=6300443956259929731 | 1 | 5.0% |
| digest=7532649598798888029 | 1 | 5.0% |
| digest=7968681386860330876 | 1 | 5.0% |
| digest=2951366590353213752 | 1 | 5.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| faces_count | 20 | 56 | 56 | 1736 |
| edges_count | 20 | 92 | 94 | 3414 |
| vertices_count | 20 | 40 | 40 | 1680 |
| euler | 20 | 2 | 2 | 149 |
| closed_ok | 20 | 1 | 1 | 1 |

## pairs (25245 rows)

| signature | count | share |
|---|---|---|
| float_decided | 23436 | 92.8% |
| transversal | 1694 | 6.7% |
| disjoint | 115 | 0.5% |

| column | n | min | median | max |
|---|---|---|---|---|
| min_gap | 13562 | 0.6648 | 14.14 | 386.6 |
| min_gap_tau | 13562 | 6.648 | 141.4 | 3866 |
| normal_angle_deg | 13562 | 0.0095 | 4.598 | 179.9 |
| near_miss | 25245 | 0 | 0 | 0 |

## seeds (6967 rows)

| signature | count | share |
|---|---|---|
| ssi_seed\|bulge | 3591 | 51.5% |
| ssi_seed | 3264 | 46.8% |
| ssi_seed\|in_sliver\|bulge | 101 | 1.4% |
| ssi_seed\|in_sliver | 11 | 0.2% |

| column | n | min | median | max |
|---|---|---|---|---|
| other_leaf | 6967 | 0 | 1 | 19 |
| other_face | 6967 | 0 | 860 | 1657 |
| tau | 6967 | 0 | 0.5596 | 1 |
| degree | 6967 | 1 | 2 | 8 |
| side_gap | 6967 | 0 | 0.1437 | 8.676 |

## tree (20 rows)

| column | n | min | median | max |
|---|---|---|---|---|
| digest | 20 | 1739053494243932996 | 9.075e+18 | 18334048207421047760 |

## witness (0 rows)

(empty)

