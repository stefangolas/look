# Geometry map report: f1__mono_downstream__hoop

| meta | value |
|---|---|
| schema | geomap-1 |
| dump_schema | gm4/2 |
| packet | GM-2B |
| row | f1/mono_downstream/hoop |
| command | cargo test --profile quick -p truck123d --test geomap_rows -- --ignored --nocapture |
| tau_in | 0.1 |
| units | model |
| reference |  |
| population_note | full per-entity tables from the layered gm4/2 dump; witness.csv carries WIT-1 events and margins |

## Tables

| table | rows | failing rows (any `_ok` = 0) |
|---|---|---|
| adjacency | 0 | - |
| arcs | 0 | - |
| edges | 2040 | 128 |
| faces | 1074 | 0 |
| fragments | 0 | - |
| leaves | 1 | 0 |
| pairs | 0 | - |
| seeds | 0 | - |
| tree | 1 | - |
| witness | 0 | - |

## adjacency (0 rows)

(empty)

## arcs (0 rows)

(empty)

## edges (2040 rows)

| signature | count | share |
|---|---|---|
| 0->980 | 1 | 0.0% |
| 48->980 | 1 | 0.0% |
| 0->48 | 1 | 0.0% |
| 1->981 | 1 | 0.0% |
| 980->981 | 1 | 0.0% |
| 0->1 | 1 | 0.0% |
| 2->982 | 1 | 0.0% |
| 981->982 | 1 | 0.0% |
| 1->2 | 1 | 0.0% |
| 3->983 | 1 | 0.0% |
| 982->983 | 1 | 0.0% |
| 2->3 | 1 | 0.0% |
| 4->984 | 1 | 0.0% |
| 983->984 | 1 | 0.0% |
| 3->4 | 1 | 0.0% |
| 5->985 | 1 | 0.0% |
| 984->985 | 1 | 0.0% |
| 4->5 | 1 | 0.0% |
| 6->986 | 1 | 0.0% |
| 985->986 | 1 | 0.0% |
| (2020 more signatures) | | |

| column | n | min | median | max |
|---|---|---|---|---|
| face_a | 2040 | 0 | 500 | 1072 |
| face_b | 2040 | 1 | 550.5 | 1073 |
| side_gap | 2040 | 0 | 0 | 52.3 |
| side_gap_ok | 2040 | 0 | 1 | 1 |
| length | 2040 | 0.7243 | 28.52 | 209.2 |

Failing rows: 128 (first 15)

| leaf | edge_v0 | edge_v1 | signature | side_gap_ok |
|---|---|---|---|---|
| 0 | 0 | 1 | 0->980 | 0 |
| 0 | 0 | 48 | 48->980 | 0 |
| 0 | 1 | 2 | 1->981 | 0 |
| 0 | 1 | 48 | 980->981 | 0 |
| 0 | 2 | 3 | 2->982 | 0 |
| 0 | 2 | 48 | 981->982 | 0 |
| 0 | 3 | 4 | 3->983 | 0 |
| 0 | 3 | 48 | 982->983 | 0 |
| 0 | 4 | 5 | 4->984 | 0 |
| 0 | 4 | 48 | 983->984 | 0 |
| 0 | 5 | 6 | 5->985 | 0 |
| 0 | 5 | 48 | 984->985 | 0 |
| 0 | 6 | 7 | 6->986 | 0 |
| 0 | 6 | 48 | 985->986 | 0 |
| 0 | 7 | 8 | 7->987 | 0 |

## faces (1074 rows)

| signature | count | share |
|---|---|---|
| net\|id | 960 | 89.4% |
| net\|None | 94 | 8.8% |
| spline_netless\|id | 20 | 1.9% |

| column | n | min | median | max |
|---|---|---|---|---|
| net | 1074 | 0 | 1 | 1 |
| trim_vertex_count | 1074 | 3 | 4 | 4 |
| trim_is_simple_ok | 1074 | 1 | 1 | 1 |
| bbox_vs_net_hull | 960 | 2.274e-13 | 2.274e-13 | 4.547e-13 |
| crossed | 1074 | 0 | 0 | 0 |
| arcs_count | 1074 | 0 | 0 | 0 |
| pieces_count | 1074 | 0 | 0 | 0 |
| proxy_deviation | 980 | 5.935e-07 | 0.05304 | 0.2425 |
| degeneracy | 980 | 34.28 | 536.5 | 1142 |

## fragments (0 rows)

(empty)

## leaves (1 rows)

| signature | count | share |
|---|---|---|
| digest=10725245989309228083 | 1 | 100.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| faces_count | 1 | 1074 | 1074 | 1074 |
| edges_count | 1 | 2040 | 2040 | 2040 |
| vertices_count | 1 | 1029 | 1029 | 1029 |
| euler | 1 | 63 | 63 | 63 |
| closed_ok | 1 | 1 | 1 | 1 |

## pairs (0 rows)

(empty)

## seeds (0 rows)

(empty)

## tree (1 rows)

| column | n | min | median | max |
|---|---|---|---|---|
| digest | 1 | 10725245989309228083 | 10725245989309228083 | 10725245989309228083 |

## witness (0 rows)

(empty)

