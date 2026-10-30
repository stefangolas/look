# Geometry map report: f1__monocoque

| meta | value |
|---|---|
| schema | geomap-1 |
| converted_from | loop/geomap/f1_monocoque.json |
| packet | GM-1 |
| base | 70fb47a34d17ffcbb6c756e563875ef61ceb3b0b |
| commit | packet/GM-1 working tree |
| command | cargo test --profile quick -p truck123d --test gm1_mono_geometry_map -- --nocapture |
| wall_seconds | 16.22 |
| tau_in | 0.1 |
| units | model |
| population_note | faces/edges: summary + worst-20 only (worst_*.csv); full tables in GM-2 |

## Tables

| table | rows | failing rows (any `_ok` = 0) |
|---|---|---|
| adjacency_arcs | 36 | 2 |
| arcs | 160 | 6 |
| edges_orientation_sample | 20 | 0 |
| fragments | 4152 | 288 |
| leaves | 2 | 0 |
| split_faces | 144 | 144 |
| worst_edges_raw_side_gap | 20 | - |
| worst_edges_side_gap | 20 | - |
| worst_faces_bbox_vs_net_hull | 20 | - |
| worst_faces_min_jacobian | 20 | - |
| worst_faces_trim_surface_corner_gap | 20 | - |
| worst_fragments_area | 20 | - |
| worst_pairs_curve_to_trim_distance | 20 | - |

## adjacency_arcs (36 rows)

| signature | count | share |
|---|---|---|
| intersection_arc | 36 | 100.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| shared_v0 | 36 | 154 | 8.59e+09 | 8589934769 |
| shared_v1 | 36 | 155 | 8.59e+09 | 8589934770 |
| same_side_ok | 36 | 0 | 1 | 1 |

Failing rows: 2 (first 2)

| fragment | fragment_b | signature | same_side_ok |
|---|---|---|---|
| 3836 | 3922 | intersection_arc | 0 |
| 3836 | 3922 | intersection_arc | 0 |

## arcs (160 rows)

| signature | count | share |
|---|---|---|
| transversal\|separate_sides | 154 | 96.2% |
| transversal\|near_trim\|separate_sides | 6 | 3.8% |

| column | n | min | median | max |
|---|---|---|---|---|
| min_normal_angle_deg | 160 | 80.01 | 89.37 | 100.2 |
| min_trim_distance | 156 | 0.06677 | 0.4783 | 1.739 |
| min_trim_distance_tau | 156 | 0.6677 | 4.783 | 17.39 |
| two_sided_gap | 160 | 2.542e-13 | 1.478e-11 | 9.395e-11 |
| near_trim_ok | 156 | 0 | 1 | 1 |

Failing rows: 6 (first 6)

| arc | pair_left_leaf | pair_left_face | pair_right_leaf | pair_right_face | signature | near_trim_ok |
|---|---|---|---|---|---|---|
| 95 | 0 | 2001 | 1 | 688 | transversal\|near_trim\|separate_sides | 0 |
| 97 | 0 | 2010 | 1 | 697 | transversal\|near_trim\|separate_sides | 0 |
| 98 | 0 | 2069 | 1 | 688 | transversal\|near_trim\|separate_sides | 0 |
| 102 | 0 | 2078 | 1 | 697 | transversal\|near_trim\|separate_sides | 0 |
| 105 | 0 | 2138 | 1 | 771 | transversal\|near_trim\|separate_sides | 0 |
| 110 | 0 | 2145 | 1 | 782 | transversal\|near_trim\|separate_sides | 0 |

## edges_orientation_sample (20 rows)

| signature | count | share |
|---|---|---|
| opposite | 20 | 100.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| face_a | 20 | 0 | 9.5 | 67 |
| face_b | 20 | 2788 | 2796 | 2806 |
| orientation_ok | 20 | 1 | 1 | 1 |

## fragments (4152 rows)

| signature | count | share |
|---|---|---|
| whole\|certified | 3864 | 93.1% |
| split\|certified | 288 | 6.9% |

| column | n | min | median | max |
|---|---|---|---|---|
| side_minus | 4152 | 1 | 10 | 11 |
| side_plus | 4152 | 0 | 0 | 10 |
| certified | 4152 | 1 | 1 | 1 |
| face_seed_shared_ok | 288 | 0 | 0 | 0 |

Failing rows: 288 (first 15)

| fragment | leaf | face | signature | face_seed_shared_ok |
|---|---|---|---|---|
| 3832 | 0 | 1256 | split\|certified | 0 |
| 3833 | 0 | 1256 | split\|certified | 0 |
| 3834 | 0 | 1257 | split\|certified | 0 |
| 3835 | 0 | 1257 | split\|certified | 0 |
| 3837 | 0 | 1259 | split\|certified | 0 |
| 3838 | 0 | 1259 | split\|certified | 0 |
| 3839 | 0 | 1323 | split\|certified | 0 |
| 3840 | 0 | 1323 | split\|certified | 0 |
| 3841 | 0 | 1324 | split\|certified | 0 |
| 3842 | 0 | 1324 | split\|certified | 0 |
| 3843 | 0 | 1327 | split\|certified | 0 |
| 3844 | 0 | 1327 | split\|certified | 0 |
| 3845 | 0 | 1328 | split\|certified | 0 |
| 3846 | 0 | 1328 | split\|certified | 0 |
| 3847 | 0 | 1391 | split\|certified | 0 |

## leaves (2 rows)

| signature | count | share |
|---|---|---|
| closed=1\|euler=2 | 2 | 100.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| faces_count | 2 | 1088 | 2004 | 2920 |
| edges_count | 2 | 2136 | 3955 | 5774 |
| vertices_count | 2 | 1050 | 1953 | 2856 |
| euler | 2 | 2 | 2 | 2 |
| closed_ok | 2 | 1 | 1 | 1 |

## split_faces (144 rows)

| signature | count | share |
|---|---|---|
| pieces=2\|seeds=1 | 144 | 100.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| pieces_count | 144 | 2 | 2 | 2 |
| distinct_seeds_count | 144 | 1 | 1 | 1 |
| seeds_outside_own_loop_count | 144 | 1 | 1 | 1 |
| seed_inside_ok | 144 | 0 | 0 | 0 |

Failing rows: 144 (first 15)

| leaf | face | signature | seed_inside_ok |
|---|---|---|---|
| 0 | 1256 | pieces=2\|seeds=1 | 0 |
| 0 | 1257 | pieces=2\|seeds=1 | 0 |
| 0 | 1259 | pieces=2\|seeds=1 | 0 |
| 0 | 1323 | pieces=2\|seeds=1 | 0 |
| 0 | 1324 | pieces=2\|seeds=1 | 0 |
| 0 | 1327 | pieces=2\|seeds=1 | 0 |
| 0 | 1328 | pieces=2\|seeds=1 | 0 |
| 0 | 1391 | pieces=2\|seeds=1 | 0 |
| 0 | 1396 | pieces=2\|seeds=1 | 0 |
| 0 | 1458 | pieces=2\|seeds=1 | 0 |
| 0 | 1459 | pieces=2\|seeds=1 | 0 |
| 0 | 1464 | pieces=2\|seeds=1 | 0 |
| 0 | 1465 | pieces=2\|seeds=1 | 0 |
| 0 | 1526 | pieces=2\|seeds=1 | 0 |
| 0 | 1533 | pieces=2\|seeds=1 | 0 |

## worst_edges_raw_side_gap (20 rows)

| column | n | min | median | max |
|---|---|---|---|---|
| value | 20 | 120.9 | 124.7 | 140.7 |
| face_a | 20 | 827 | 2868 | 2892 |
| face_b | 20 | 869 | 2868 | 2893 |

## worst_edges_side_gap (20 rows)

| column | n | min | median | max |
|---|---|---|---|---|
| value | 20 | 106.9 | 116.2 | 126.1 |
| face_a | 20 | 2867 | 2876 | 2895 |
| face_b | 20 | 2868 | 2878 | 2896 |

## worst_faces_bbox_vs_net_hull (20 rows)

| column | n | min | median | max |
|---|---|---|---|---|
| value | 20 | 14.14 | 14.6 | 14.71 |

## worst_faces_min_jacobian (20 rows)

| column | n | min | median | max |
|---|---|---|---|---|
| value | 20 | 0.3444 | 0.3444 | 0.3444 |

## worst_faces_trim_surface_corner_gap (20 rows)

| column | n | min | median | max |
|---|---|---|---|---|
| value | 20 | 120.3 | 120.6 | 123.5 |
| corner | 20 | 1 | 2 | 3 |

## worst_fragments_area (20 rows)

| column | n | min | median | max |
|---|---|---|---|---|
| value | 20 | 6416 | 8711 | 9881 |

## worst_pairs_curve_to_trim_distance (20 rows)

| column | n | min | median | max |
|---|---|---|---|---|
| value | 20 | 0.06677 | 0.1265 | 0.1816 |

