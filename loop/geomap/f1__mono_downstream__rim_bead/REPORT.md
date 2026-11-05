# Geometry map report: f1__mono_downstream__rim_bead

| meta | value |
|---|---|
| schema | geomap-1 |
| dump_schema | gm4/2 |
| packet | GM-2B |
| row | f1/mono_downstream/rim_bead |
| command | cargo test --profile quick -p truck123d --test geomap_rows -- --ignored --nocapture |
| tau_in | 0.1 |
| units | model |
| reference |  |
| population_note | full per-entity tables from the layered gm4/2 dump; witness.csv carries WIT-1 events and margins |

## Tables

| table | rows | failing rows (any `_ok` = 0) |
|---|---|---|
| adjacency | 4860 | - |
| arcs | 0 | - |
| edges | 2430 | 50 |
| faces | 1228 | 0 |
| fragments | 1228 | 0 |
| leaves | 1 | 0 |
| pairs | 0 | - |
| seeds | 0 | - |
| tree | 1 | - |
| witness | 0 | - |

## adjacency (4860 rows)

| signature | count | share |
|---|---|---|
| authored | 4860 | 100.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| shared_v0 | 4860 | 0 | 594 | 1202 |
| shared_v1 | 4860 | 1 | 609 | 1203 |

## arcs (0 rows)

(empty)

## edges (2430 rows)

| signature | count | share |
|---|---|---|
| 0->1176 | 1 | 0.0% |
| 27->1176 | 1 | 0.0% |
| 0->27 | 1 | 0.0% |
| 1->1177 | 1 | 0.0% |
| 1176->1177 | 1 | 0.0% |
| 0->1 | 1 | 0.0% |
| 2->1178 | 1 | 0.0% |
| 1177->1178 | 1 | 0.0% |
| 1->2 | 1 | 0.0% |
| 3->1179 | 1 | 0.0% |
| 1178->1179 | 1 | 0.0% |
| 2->3 | 1 | 0.0% |
| 4->1180 | 1 | 0.0% |
| 1179->1180 | 1 | 0.0% |
| 3->4 | 1 | 0.0% |
| 5->1181 | 1 | 0.0% |
| 1180->1181 | 1 | 0.0% |
| 4->5 | 1 | 0.0% |
| 6->1182 | 1 | 0.0% |
| 1181->1182 | 1 | 0.0% |
| (2410 more signatures) | | |

| column | n | min | median | max |
|---|---|---|---|---|
| face_a | 2430 | 0 | 592.5 | 1226 |
| face_b | 2430 | 1 | 621.5 | 1227 |
| side_gap | 2430 | 0 | 0 | 4.042 |
| side_gap_ok | 2430 | 0 | 1 | 1 |
| length | 2430 | 1.24 | 8 | 67.34 |

Failing rows: 50 (first 15)

| leaf | edge_v0 | edge_v1 | signature | side_gap_ok |
|---|---|---|---|---|
| 0 | 1 | 27 | 1176->1177 | 0 |
| 0 | 2 | 27 | 1177->1178 | 0 |
| 0 | 3 | 27 | 1178->1179 | 0 |
| 0 | 4 | 27 | 1179->1180 | 0 |
| 0 | 5 | 27 | 1180->1181 | 0 |
| 0 | 6 | 27 | 1181->1182 | 0 |
| 0 | 7 | 27 | 1182->1183 | 0 |
| 0 | 8 | 27 | 1183->1184 | 0 |
| 0 | 9 | 27 | 1184->1185 | 0 |
| 0 | 10 | 27 | 1185->1186 | 0 |
| 0 | 11 | 27 | 1186->1187 | 0 |
| 0 | 12 | 27 | 1187->1188 | 0 |
| 0 | 13 | 27 | 1188->1189 | 0 |
| 0 | 14 | 27 | 1189->1190 | 0 |
| 0 | 15 | 27 | 1190->1191 | 0 |

## faces (1228 rows)

| signature | count | share |
|---|---|---|
| net\|id | 1176 | 95.8% |
| net\|None | 52 | 4.2% |

| column | n | min | median | max |
|---|---|---|---|---|
| net | 1228 | 1 | 1 | 1 |
| trim_vertex_count | 1228 | 3 | 4 | 4 |
| trim_is_simple_ok | 1228 | 1 | 1 | 1 |
| bbox_vs_net_hull | 1176 | 1.137e-13 | 1.137e-13 | 6.821e-13 |
| crossed | 1228 | 0 | 0 | 0 |
| arcs_count | 1228 | 0 | 0 | 0 |
| pieces_count | 1228 | 1 | 1 | 1 |
| min_piece_area | 1228 | 0.1179 | 119.4 | 520.8 |
| proxy_deviation | 1176 | 5.645e-06 | 0.07596 | 0.1305 |
| degeneracy | 1176 | 37.86 | 121.3 | 517 |

## fragments (1228 rows)

| signature | count | share |
|---|---|---|
| pip_split | 1228 | 100.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| area | 1228 | 0.1179 | 119.4 | 520.8 |
| seed_x | 1228 | -1373 | -794 | -490.2 |
| seed_y | 1228 | -256 | 0 | 256 |
| seed_z | 1228 | 630.1 | 670.2 | 697.7 |

## leaves (1 rows)

| signature | count | share |
|---|---|---|
| digest=10242332906858465944 | 1 | 100.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| faces_count | 1 | 1228 | 1228 | 1228 |
| edges_count | 1 | 2430 | 2430 | 2430 |
| vertices_count | 1 | 1204 | 1204 | 1204 |
| euler | 1 | 2 | 2 | 2 |
| closed_ok | 1 | 1 | 1 | 1 |

## pairs (0 rows)

(empty)

## seeds (0 rows)

(empty)

## tree (1 rows)

| column | n | min | median | max |
|---|---|---|---|---|
| digest | 1 | 10242332906858465944 | 10242332906858465944 | 10242332906858465944 |

## witness (0 rows)

(empty)

