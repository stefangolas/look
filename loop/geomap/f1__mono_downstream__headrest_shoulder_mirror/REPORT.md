# Geometry map report: f1__mono_downstream__headrest_shoulder_mirror

| meta | value |
|---|---|
| schema | geomap-1 |
| dump_schema | gm4/2 |
| packet | GM-2B |
| row | f1/mono_downstream/headrest_shoulder_mirror |
| command | cargo test --profile quick -p truck123d --test geomap_rows -- --ignored --nocapture |
| tau_in | 0.1 |
| units | model |
| reference |  |
| population_note | full per-entity tables from the layered gm4/2 dump; witness.csv carries WIT-1 events and margins |

## Tables

| table | rows | failing rows (any `_ok` = 0) |
|---|---|---|
| adjacency | 940 | - |
| arcs | 0 | - |
| edges | 470 | 104 |
| faces | 248 | 0 |
| fragments | 248 | 0 |
| leaves | 1 | 0 |
| pairs | 0 | - |
| seeds | 0 | - |
| tree | 1 | - |
| witness | 0 | - |

## adjacency (940 rows)

| signature | count | share |
|---|---|---|
| authored | 940 | 100.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| shared_v0 | 940 | 0 | 104 | 222 |
| shared_v1 | 940 | 1 | 119 | 223 |

## arcs (0 rows)

(empty)

## edges (470 rows)

| signature | count | share |
|---|---|---|
| 0->196 | 1 | 0.2% |
| 27->196 | 1 | 0.2% |
| 0->27 | 1 | 0.2% |
| 1->197 | 1 | 0.2% |
| 196->197 | 1 | 0.2% |
| 0->1 | 1 | 0.2% |
| 2->198 | 1 | 0.2% |
| 197->198 | 1 | 0.2% |
| 1->2 | 1 | 0.2% |
| 3->199 | 1 | 0.2% |
| 198->199 | 1 | 0.2% |
| 2->3 | 1 | 0.2% |
| 4->200 | 1 | 0.2% |
| 199->200 | 1 | 0.2% |
| 3->4 | 1 | 0.2% |
| 5->201 | 1 | 0.2% |
| 200->201 | 1 | 0.2% |
| 4->5 | 1 | 0.2% |
| 6->202 | 1 | 0.2% |
| 201->202 | 1 | 0.2% |
| (450 more signatures) | | |

| column | n | min | median | max |
|---|---|---|---|---|
| face_a | 470 | 0 | 102.5 | 246 |
| face_b | 470 | 1 | 131.5 | 247 |
| side_gap | 470 | 0 | 0 | 36.33 |
| side_gap_ok | 470 | 0 | 1 | 1 |
| length | 470 | 6.25 | 42.88 | 145.3 |

Failing rows: 104 (first 15)

| leaf | edge_v0 | edge_v1 | signature | side_gap_ok |
|---|---|---|---|---|
| 0 | 0 | 1 | 0->196 | 0 |
| 0 | 1 | 2 | 1->197 | 0 |
| 0 | 1 | 27 | 196->197 | 0 |
| 0 | 2 | 3 | 2->198 | 0 |
| 0 | 2 | 27 | 197->198 | 0 |
| 0 | 3 | 4 | 3->199 | 0 |
| 0 | 3 | 27 | 198->199 | 0 |
| 0 | 4 | 5 | 4->200 | 0 |
| 0 | 4 | 27 | 199->200 | 0 |
| 0 | 5 | 6 | 5->201 | 0 |
| 0 | 5 | 27 | 200->201 | 0 |
| 0 | 6 | 7 | 6->202 | 0 |
| 0 | 6 | 27 | 201->202 | 0 |
| 0 | 7 | 8 | 7->203 | 0 |
| 0 | 7 | 27 | 202->203 | 0 |

## faces (248 rows)

| signature | count | share |
|---|---|---|
| net\|id | 196 | 79.0% |
| net\|None | 52 | 21.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| net | 248 | 1 | 1 | 1 |
| trim_vertex_count | 248 | 3 | 4 | 4 |
| trim_is_simple_ok | 248 | 1 | 1 | 1 |
| bbox_vs_net_hull | 196 | 2.274e-13 | 2.274e-13 | 2.274e-13 |
| crossed | 248 | 0 | 0 | 0 |
| arcs_count | 248 | 0 | 0 | 0 |
| pieces_count | 248 | 1 | 1 | 1 |
| min_piece_area | 248 | 8.978 | 1172 | 3754 |
| proxy_deviation | 196 | 0.005573 | 0.3728 | 0.8015 |
| degeneracy | 196 | 540.1 | 1275 | 3637 |

## fragments (248 rows)

| signature | count | share |
|---|---|---|
| pip_split | 248 | 100.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| area | 248 | 8.978 | 1172 | 3754 |
| seed_x | 248 | -1975 | -1620 | -1330 |
| seed_y | 248 | -325.3 | -228.8 | -126.6 |
| seed_z | 248 | 515.3 | 619.2 | 727.5 |

## leaves (1 rows)

| signature | count | share |
|---|---|---|
| digest=6721048959371211152 | 1 | 100.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| faces_count | 1 | 248 | 248 | 248 |
| edges_count | 1 | 470 | 470 | 470 |
| vertices_count | 1 | 224 | 224 | 224 |
| euler | 1 | 2 | 2 | 2 |
| closed_ok | 1 | 1 | 1 | 1 |

## pairs (0 rows)

(empty)

## seeds (0 rows)

(empty)

## tree (1 rows)

| column | n | min | median | max |
|---|---|---|---|---|
| digest | 1 | 6721048959371211152 | 6721048959371211152 | 6721048959371211152 |

## witness (0 rows)

(empty)

