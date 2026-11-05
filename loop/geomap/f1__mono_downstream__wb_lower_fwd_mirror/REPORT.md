# Geometry map report: f1__mono_downstream__wb_lower_fwd_mirror

| meta | value |
|---|---|
| schema | geomap-1 |
| dump_schema | gm4/2 |
| packet | GM-2B |
| row | f1/mono_downstream/wb_lower_fwd_mirror |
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
| edges | 235 | 106 |
| faces | 143 | 0 |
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

## edges (235 rows)

| signature | count | share |
|---|---|---|
| 0->49 | 1 | 0.4% |
| 48->49 | 1 | 0.4% |
| 0->48 | 1 | 0.4% |
| 1->50 | 1 | 0.4% |
| 49->50 | 1 | 0.4% |
| 0->1 | 1 | 0.4% |
| 2->51 | 1 | 0.4% |
| 50->51 | 1 | 0.4% |
| 1->2 | 1 | 0.4% |
| 3->52 | 1 | 0.4% |
| 51->52 | 1 | 0.4% |
| 2->3 | 1 | 0.4% |
| 4->53 | 1 | 0.4% |
| 52->53 | 1 | 0.4% |
| 3->4 | 1 | 0.4% |
| 5->54 | 1 | 0.4% |
| 53->54 | 1 | 0.4% |
| 4->5 | 1 | 0.4% |
| 6->55 | 1 | 0.4% |
| 54->55 | 1 | 0.4% |
| (215 more signatures) | | |

| column | n | min | median | max |
|---|---|---|---|---|
| face_a | 235 | 0 | 40 | 141 |
| face_b | 235 | 1 | 84 | 142 |
| side_gap | 235 | 0 | 0.07893 | 39.35 |
| side_gap_ok | 235 | 0 | 1 | 1 |
| length | 235 | 0.4327 | 27.28 | 157.4 |

Failing rows: 106 (first 15)

| leaf | edge_v0 | edge_v1 | signature | side_gap_ok |
|---|---|---|---|---|
| 0 | 0 | 1 | 0->49 | 0 |
| 0 | 0 | 48 | 48->49 | 0 |
| 0 | 1 | 2 | 1->50 | 0 |
| 0 | 1 | 48 | 49->50 | 0 |
| 0 | 2 | 3 | 2->51 | 0 |
| 0 | 2 | 48 | 50->51 | 0 |
| 0 | 3 | 4 | 3->52 | 0 |
| 0 | 3 | 48 | 51->52 | 0 |
| 0 | 4 | 5 | 4->53 | 0 |
| 0 | 4 | 48 | 52->53 | 0 |
| 0 | 5 | 6 | 5->54 | 0 |
| 0 | 5 | 48 | 53->54 | 0 |
| 0 | 6 | 48 | 54->55 | 0 |
| 0 | 7 | 48 | 55->56 | 0 |
| 0 | 8 | 48 | 56->57 | 0 |

## faces (143 rows)

| signature | count | share |
|---|---|---|
| net\|None | 94 | 65.7% |
| net\|id | 48 | 33.6% |
| spline_netless\|id | 1 | 0.7% |

| column | n | min | median | max |
|---|---|---|---|---|
| net | 143 | 0 | 1 | 1 |
| trim_vertex_count | 143 | 3 | 3 | 4 |
| trim_is_simple_ok | 143 | 1 | 1 | 1 |
| bbox_vs_net_hull | 48 | 5.684e-14 | 5.684e-14 | 5.684e-14 |
| crossed | 143 | 0 | 0 | 0 |
| arcs_count | 143 | 0 | 0 | 0 |
| pieces_count | 143 | 0 | 0 | 0 |
| proxy_deviation | 49 | 0 | 0.03944 | 0.1821 |
| degeneracy | 49 | 56.22 | 561.8 | 821.1 |

## fragments (0 rows)

(empty)

## leaves (1 rows)

| signature | count | share |
|---|---|---|
| digest=12598984086288201833 | 1 | 100.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| faces_count | 1 | 143 | 143 | 143 |
| edges_count | 1 | 235 | 235 | 235 |
| vertices_count | 1 | 98 | 98 | 98 |
| euler | 1 | 6 | 6 | 6 |
| closed_ok | 1 | 1 | 1 | 1 |

## pairs (0 rows)

(empty)

## seeds (0 rows)

(empty)

## tree (1 rows)

| column | n | min | median | max |
|---|---|---|---|---|
| digest | 1 | 12598984086288201833 | 12598984086288201833 | 12598984086288201833 |

## witness (0 rows)

(empty)

