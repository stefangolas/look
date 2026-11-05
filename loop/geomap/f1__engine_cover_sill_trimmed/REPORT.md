# Geometry map report: f1__engine_cover_sill_trimmed

| meta | value |
|---|---|
| schema | geomap-1 |
| dump_schema | gm4/2 |
| packet | GM-2B |
| row | f1/engine_cover_sill_trimmed |
| command | cargo test --profile quick -p truck123d --test geomap_rows -- --ignored --nocapture |
| tau_in | 0.1 |
| units | model |
| reference |  |
| population_note | full per-entity tables from the layered gm4/2 dump; witness.csv carries WIT-1 events and margins |

## Tables

| table | rows | failing rows (any `_ok` = 0) |
|---|---|---|
| adjacency | 478 | - |
| arcs | 0 | - |
| edges | 92 | 92 |
| faces | 143 | 0 |
| fragments | 143 | 0 |
| leaves | 1 | 0 |
| pairs | 0 | - |
| seeds | 0 | - |
| tree | 1 | - |
| witness | 0 | - |

## adjacency (478 rows)

| signature | count | share |
|---|---|---|
| authored | 478 | 100.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| shared_v0 | 478 | 0 | 37 | 96 |
| shared_v1 | 478 | 1 | 58 | 97 |

## arcs (0 rows)

(empty)

## edges (92 rows)

| signature | count | share |
|---|---|---|
| 50->52 | 1 | 1.1% |
| 54->56 | 1 | 1.1% |
| 56->58 | 1 | 1.1% |
| 58->60 | 1 | 1.1% |
| 60->62 | 1 | 1.1% |
| 62->64 | 1 | 1.1% |
| 64->66 | 1 | 1.1% |
| 66->68 | 1 | 1.1% |
| 68->70 | 1 | 1.1% |
| 70->72 | 1 | 1.1% |
| 72->74 | 1 | 1.1% |
| 74->76 | 1 | 1.1% |
| 76->78 | 1 | 1.1% |
| 78->80 | 1 | 1.1% |
| 80->82 | 1 | 1.1% |
| 82->84 | 1 | 1.1% |
| 84->86 | 1 | 1.1% |
| 86->88 | 1 | 1.1% |
| 88->90 | 1 | 1.1% |
| 52->90 | 1 | 1.1% |
| (72 more signatures) | | |

| column | n | min | median | max |
|---|---|---|---|---|
| face_a | 92 | 49 | 94.5 | 140 |
| face_b | 92 | 51 | 98.5 | 142 |
| side_gap | 92 | 0.4955 | 20 | 500.9 |
| side_gap_ok | 92 | 0 | 0 | 0 |
| length | 92 | 80 | 508.5 | 1815 |

Failing rows: 92 (first 15)

| leaf | edge_v0 | edge_v1 | signature | side_gap_ok |
|---|---|---|---|---|
| 0 | 1 | 48 | 50->52 | 0 |
| 0 | 2 | 4 | 54->56 | 0 |
| 0 | 2 | 5 | 56->58 | 0 |
| 0 | 2 | 6 | 58->60 | 0 |
| 0 | 2 | 7 | 60->62 | 0 |
| 0 | 2 | 8 | 62->64 | 0 |
| 0 | 2 | 9 | 64->66 | 0 |
| 0 | 2 | 10 | 66->68 | 0 |
| 0 | 2 | 11 | 68->70 | 0 |
| 0 | 2 | 12 | 70->72 | 0 |
| 0 | 2 | 13 | 72->74 | 0 |
| 0 | 2 | 14 | 74->76 | 0 |
| 0 | 2 | 15 | 76->78 | 0 |
| 0 | 2 | 16 | 78->80 | 0 |
| 0 | 2 | 17 | 80->82 | 0 |

## faces (143 rows)

| signature | count | share |
|---|---|---|
| net\|None | 94 | 65.7% |
| quad\|id | 49 | 34.3% |

| column | n | min | median | max |
|---|---|---|---|---|
| net | 143 | 0 | 1 | 1 |
| trim_vertex_count | 143 | 3 | 3 | 4 |
| trim_is_simple_ok | 143 | 1 | 1 | 1 |
| crossed | 143 | 0 | 0 | 0 |
| arcs_count | 143 | 0 | 0 | 0 |
| pieces_count | 143 | 1 | 1 | 1 |
| min_piece_area | 143 | 0.548 | 1.03e+04 | 4.784e+06 |
| proxy_deviation | 49 | 0 | 5.65e-14 | 8.526e-14 |
| degeneracy | 49 | 1.04e+05 | 1.044e+05 | 4.784e+06 |

## fragments (143 rows)

| signature | count | share |
|---|---|---|
| pip_split | 143 | 100.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| area | 143 | 0.548 | 1.03e+04 | 4.784e+06 |
| seed_x | 143 | -3490 | -2650 | -1650 |
| seed_y | 143 | -1300 | 0 | 1300 |
| seed_z | 143 | 90 | 372.3 | 593 |

## leaves (1 rows)

| signature | count | share |
|---|---|---|
| digest=18334048207421047760 | 1 | 100.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| faces_count | 1 | 143 | 143 | 143 |
| edges_count | 1 | 92 | 92 | 92 |
| vertices_count | 1 | 98 | 98 | 98 |
| euler | 1 | 149 | 149 | 149 |
| closed_ok | 1 | 1 | 1 | 1 |

## pairs (0 rows)

(empty)

## seeds (0 rows)

(empty)

## tree (1 rows)

| column | n | min | median | max |
|---|---|---|---|---|
| digest | 1 | 18334048207421047760 | 18334048207421047760 | 18334048207421047760 |

## witness (0 rows)

(empty)

