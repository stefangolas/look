# Geometry map report: f1__mono_downstream__blister

| meta | value |
|---|---|
| schema | geomap-1 |
| dump_schema | gm4/2 |
| packet | GM-2B |
| row | f1/mono_downstream/blister |
| command | cargo test --profile quick -p truck123d --test geomap_rows -- --ignored --nocapture |
| tau_in | 0.1 |
| units | model |
| reference |  |
| population_note | full per-entity tables from the layered gm4/2 dump; witness.csv carries WIT-1 events and margins |

## Tables

| table | rows | failing rows (any `_ok` = 0) |
|---|---|---|
| adjacency | 1276 | - |
| arcs | 0 | - |
| edges | 638 | 87 |
| faces | 332 | 0 |
| fragments | 332 | 0 |
| leaves | 1 | 0 |
| pairs | 0 | - |
| seeds | 0 | - |
| tree | 1 | - |
| witness | 0 | - |

## adjacency (1276 rows)

| signature | count | share |
|---|---|---|
| authored | 1276 | 100.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| shared_v0 | 1276 | 0 | 146 | 306 |
| shared_v1 | 1276 | 1 | 161 | 307 |

## arcs (0 rows)

(empty)

## edges (638 rows)

| signature | count | share |
|---|---|---|
| 0->280 | 1 | 0.2% |
| 27->280 | 1 | 0.2% |
| 0->27 | 1 | 0.2% |
| 1->281 | 1 | 0.2% |
| 280->281 | 1 | 0.2% |
| 0->1 | 1 | 0.2% |
| 2->282 | 1 | 0.2% |
| 281->282 | 1 | 0.2% |
| 1->2 | 1 | 0.2% |
| 3->283 | 1 | 0.2% |
| 282->283 | 1 | 0.2% |
| 2->3 | 1 | 0.2% |
| 4->284 | 1 | 0.2% |
| 283->284 | 1 | 0.2% |
| 3->4 | 1 | 0.2% |
| 5->285 | 1 | 0.2% |
| 284->285 | 1 | 0.2% |
| 4->5 | 1 | 0.2% |
| 6->286 | 1 | 0.2% |
| 285->286 | 1 | 0.2% |
| (618 more signatures) | | |

| column | n | min | median | max |
|---|---|---|---|---|
| face_a | 638 | 0 | 144.5 | 330 |
| face_b | 638 | 1 | 173.5 | 331 |
| side_gap | 638 | 0 | 0 | 45.5 |
| side_gap_ok | 638 | 0 | 1 | 1 |
| length | 638 | 2.289 | 44 | 182 |

Failing rows: 87 (first 15)

| leaf | edge_v0 | edge_v1 | signature | side_gap_ok |
|---|---|---|---|---|
| 0 | 0 | 1 | 0->280 | 0 |
| 0 | 1 | 2 | 1->281 | 0 |
| 0 | 1 | 27 | 280->281 | 0 |
| 0 | 2 | 3 | 2->282 | 0 |
| 0 | 2 | 27 | 281->282 | 0 |
| 0 | 3 | 4 | 3->283 | 0 |
| 0 | 3 | 27 | 282->283 | 0 |
| 0 | 4 | 5 | 4->284 | 0 |
| 0 | 4 | 27 | 283->284 | 0 |
| 0 | 5 | 6 | 5->285 | 0 |
| 0 | 5 | 27 | 284->285 | 0 |
| 0 | 6 | 7 | 6->286 | 0 |
| 0 | 6 | 27 | 285->286 | 0 |
| 0 | 7 | 8 | 7->287 | 0 |
| 0 | 7 | 27 | 286->287 | 0 |

## faces (332 rows)

| signature | count | share |
|---|---|---|
| net\|id | 280 | 84.3% |
| net\|None | 52 | 15.7% |

| column | n | min | median | max |
|---|---|---|---|---|
| net | 332 | 1 | 1 | 1 |
| trim_vertex_count | 332 | 3 | 4 | 4 |
| trim_is_simple_ok | 332 | 1 | 1 | 1 |
| bbox_vs_net_hull | 280 | 5.684e-14 | 1.137e-13 | 2.274e-13 |
| crossed | 332 | 0 | 0 | 0 |
| arcs_count | 332 | 0 | 0 | 0 |
| pieces_count | 332 | 1 | 1 | 1 |
| min_piece_area | 332 | 2.329 | 1284 | 4144 |
| proxy_deviation | 280 | 0.0156 | 0.4868 | 1.241 |
| degeneracy | 280 | 146.9 | 1314 | 4057 |

## fragments (332 rows)

| signature | count | share |
|---|---|---|
| pip_split | 332 | 100.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| area | 332 | 2.329 | 1284 | 4144 |
| seed_x | 332 | -170 | 247.5 | 580 |
| seed_y | 332 | -129.9 | 10.99 | 129.9 |
| seed_z | 332 | 292.9 | 521.8 | 606.4 |

## leaves (1 rows)

| signature | count | share |
|---|---|---|
| digest=13963800238711418171 | 1 | 100.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| faces_count | 1 | 332 | 332 | 332 |
| edges_count | 1 | 638 | 638 | 638 |
| vertices_count | 1 | 308 | 308 | 308 |
| euler | 1 | 2 | 2 | 2 |
| closed_ok | 1 | 1 | 1 | 1 |

## pairs (0 rows)

(empty)

## seeds (0 rows)

(empty)

## tree (1 rows)

| column | n | min | median | max |
|---|---|---|---|---|
| digest | 1 | 13963800238711418171 | 13963800238711418171 | 13963800238711418171 |

## witness (0 rows)

(empty)

