# Geometry map report: f1__track_rod_left

| meta | value |
|---|---|
| schema | geomap-1 |
| dump_schema | gm4/2 |
| packet | GM-2B |
| row | f1/track_rod_left |
| command | cargo test --profile quick -p truck123d --test geomap_rows -- --ignored --nocapture |
| tau_in | 0.1 |
| units | model |
| population_note | full per-entity tables from the layered gm4/2 dump; witness.csv carries WIT-1 events and margins |

## Tables

| table | rows | failing rows (any `_ok` = 0) |
|---|---|---|
| adjacency | 0 | - |
| arcs | 0 | - |
| edges | 1518 | 274 |
| faces | 1800 | 0 |
| fragments | 0 | - |
| leaves | 9 | 0 |
| pairs | 0 | - |
| seeds | 0 | - |
| tree | 9 | - |
| witness | 0 | - |

## adjacency (0 rows)

(empty)

## arcs (0 rows)

(empty)

## edges (1518 rows)

| signature | count | share |
|---|---|---|
| 0->1 | 5 | 0.3% |
| 1->2 | 5 | 0.3% |
| 2->3 | 5 | 0.3% |
| 3->4 | 5 | 0.3% |
| 4->5 | 5 | 0.3% |
| 5->6 | 5 | 0.3% |
| 6->7 | 5 | 0.3% |
| 7->8 | 5 | 0.3% |
| 8->9 | 5 | 0.3% |
| 9->10 | 5 | 0.3% |
| 10->11 | 5 | 0.3% |
| 11->12 | 5 | 0.3% |
| 12->13 | 5 | 0.3% |
| 13->14 | 5 | 0.3% |
| 14->15 | 5 | 0.3% |
| 15->16 | 5 | 0.3% |
| 16->17 | 5 | 0.3% |
| 17->18 | 5 | 0.3% |
| 18->19 | 5 | 0.3% |
| 19->20 | 5 | 0.3% |
| (855 more signatures) | | |

| column | n | min | median | max |
|---|---|---|---|---|
| face_a | 1518 | 0 | 62 | 386 |
| face_b | 1518 | 1 | 91 | 387 |
| side_gap | 1518 | 0 | 0 | 5.959 |
| side_gap_ok | 1518 | 0 | 1 | 1 |
| length | 1518 | 0.09539 | 3.079 | 83.19 |

Failing rows: 274 (first 15)

| leaf | edge_v0 | edge_v1 | signature | side_gap_ok |
|---|---|---|---|---|
| 0 | 2 | 48 | 295->296 | 0 |
| 0 | 3 | 48 | 296->297 | 0 |
| 0 | 4 | 48 | 297->298 | 0 |
| 0 | 5 | 48 | 298->299 | 0 |
| 0 | 6 | 48 | 299->300 | 0 |
| 0 | 7 | 48 | 300->301 | 0 |
| 0 | 8 | 48 | 301->302 | 0 |
| 0 | 9 | 48 | 302->303 | 0 |
| 0 | 10 | 48 | 303->304 | 0 |
| 0 | 11 | 48 | 304->305 | 0 |
| 0 | 12 | 48 | 305->306 | 0 |
| 0 | 13 | 48 | 306->307 | 0 |
| 0 | 14 | 48 | 307->308 | 0 |
| 0 | 15 | 48 | 308->309 | 0 |
| 0 | 16 | 48 | 309->310 | 0 |

## faces (1800 rows)

| signature | count | share |
|---|---|---|
| quad\|id | 704 | 39.1% |
| net\|id | 548 | 30.4% |
| net\|None | 286 | 15.9% |
| triangle\|None | 256 | 14.2% |
| spline_netless\|id | 6 | 0.3% |

| column | n | min | median | max |
|---|---|---|---|---|
| net | 1800 | 0 | 0 | 1 |
| trim_vertex_count | 1800 | 3 | 4 | 4 |
| trim_is_simple_ok | 1800 | 1 | 1 | 1 |
| bbox_vs_net_hull | 548 | 5.684e-14 | 1.137e-13 | 2.274e-13 |
| crossed | 1800 | 0 | 0 | 0 |
| arcs_count | 1800 | 0 | 0 | 0 |
| pieces_count | 1800 | 0 | 0 | 0 |
| proxy_deviation | 1258 | 2.059e-14 | 1.271e-13 | 0.07084 |
| degeneracy | 1258 | 0.6384 | 2.29 | 285.8 |

## fragments (0 rows)

(empty)

## leaves (9 rows)

| signature | count | share |
|---|---|---|
| digest=16690490533837459460 | 1 | 11.1% |
| digest=2153911986760469059 | 1 | 11.1% |
| digest=5175400772864427556 | 1 | 11.1% |
| digest=10753478886363920882 | 1 | 11.1% |
| digest=15747598785008146857 | 1 | 11.1% |
| digest=2873169864334955317 | 1 | 11.1% |
| digest=4470937836768243429 | 1 | 11.1% |
| digest=7080048774098215024 | 1 | 11.1% |
| digest=15753643738011263599 | 1 | 11.1% |

| column | n | min | median | max |
|---|---|---|---|---|
| faces_count | 9 | 96 | 126 | 388 |
| edges_count | 9 | 0 | 176 | 710 |
| vertices_count | 9 | 66 | 104 | 354 |
| euler | 9 | 2 | 21 | 738 |
| closed_ok | 9 | 1 | 1 | 1 |

## pairs (0 rows)

(empty)

## seeds (0 rows)

(empty)

## tree (9 rows)

| column | n | min | median | max |
|---|---|---|---|---|
| digest | 9 | 2153911986760469059 | 7080048774098215024 | 16690490533837459460 |

## witness (0 rows)

(empty)

