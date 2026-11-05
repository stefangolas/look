# Geometry map report: f1__loft_cut_pair

| meta | value |
|---|---|
| schema | geomap-1 |
| dump_schema | gm4/2 |
| packet | GM-2B |
| row | f1/loft_cut_pair |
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
| edges | 508 | 56 |
| faces | 272 | 0 |
| fragments | 0 | - |
| leaves | 2 | 0 |
| pairs | 0 | - |
| seeds | 0 | - |
| tree | 2 | - |
| witness | 0 | - |

## adjacency (0 rows)

(empty)

## arcs (0 rows)

(empty)

## edges (508 rows)

| signature | count | share |
|---|---|---|
| 0->19 | 2 | 0.4% |
| 0->1 | 2 | 0.4% |
| 1->2 | 2 | 0.4% |
| 2->3 | 2 | 0.4% |
| 3->4 | 2 | 0.4% |
| 4->5 | 2 | 0.4% |
| 5->6 | 2 | 0.4% |
| 6->7 | 2 | 0.4% |
| 7->8 | 2 | 0.4% |
| 8->9 | 2 | 0.4% |
| 9->10 | 2 | 0.4% |
| 10->11 | 2 | 0.4% |
| 11->12 | 2 | 0.4% |
| 12->13 | 2 | 0.4% |
| 13->14 | 2 | 0.4% |
| 14->15 | 2 | 0.4% |
| 15->16 | 2 | 0.4% |
| 16->17 | 2 | 0.4% |
| 17->18 | 2 | 0.4% |
| 18->19 | 2 | 0.4% |
| (357 more signatures) | | |

| column | n | min | median | max |
|---|---|---|---|---|
| face_a | 508 | 0 | 52.5 | 174 |
| face_b | 508 | 1 | 73 | 175 |
| side_gap | 508 | 0 | 0 | 0.7616 |
| side_gap_ok | 508 | 0 | 1 | 1 |
| length | 508 | 0.2 | 0.6325 | 2.561 |

Failing rows: 56 (first 15)

| leaf | edge_v0 | edge_v1 | signature | side_gap_ok |
|---|---|---|---|---|
| 0 | 2 | 19 | 141->142 | 0 |
| 0 | 3 | 19 | 142->143 | 0 |
| 0 | 4 | 19 | 143->144 | 0 |
| 0 | 5 | 19 | 144->145 | 0 |
| 0 | 6 | 19 | 145->146 | 0 |
| 0 | 7 | 19 | 146->147 | 0 |
| 0 | 8 | 19 | 147->148 | 0 |
| 0 | 9 | 19 | 148->149 | 0 |
| 0 | 10 | 19 | 149->150 | 0 |
| 0 | 11 | 19 | 150->151 | 0 |
| 0 | 12 | 19 | 151->152 | 0 |
| 0 | 13 | 19 | 152->153 | 0 |
| 0 | 14 | 17 | 155->156 | 0 |
| 0 | 14 | 18 | 156->157 | 0 |
| 0 | 14 | 19 | 153->157 | 0 |

## faces (272 rows)

| signature | count | share |
|---|---|---|
| net\|id | 200 | 73.5% |
| net\|None | 72 | 26.5% |

| column | n | min | median | max |
|---|---|---|---|---|
| net | 272 | 1 | 1 | 1 |
| trim_vertex_count | 272 | 3 | 4 | 4 |
| trim_is_simple_ok | 272 | 1 | 1 | 1 |
| bbox_vs_net_hull | 200 | 2.22e-16 | 8.882e-16 | 8.882e-16 |
| crossed | 272 | 0 | 0 | 0 |
| arcs_count | 272 | 0 | 0 | 0 |
| pieces_count | 272 | 0 | 0 | 0 |
| proxy_deviation | 200 | 0 | 3.462e-16 | 9.992e-16 |
| degeneracy | 200 | 0.2 | 0.4 | 0.4 |

## fragments (0 rows)

(empty)

## leaves (2 rows)

| signature | count | share |
|---|---|---|
| digest=6829715483179526249 | 1 | 50.0% |
| digest=6835014308906121837 | 1 | 50.0% |

| column | n | min | median | max |
|---|---|---|---|---|
| faces_count | 2 | 96 | 136 | 176 |
| edges_count | 2 | 174 | 254 | 334 |
| vertices_count | 2 | 80 | 120 | 160 |
| euler | 2 | 2 | 2 | 2 |
| closed_ok | 2 | 1 | 1 | 1 |

## pairs (0 rows)

(empty)

## seeds (0 rows)

(empty)

## tree (2 rows)

| column | n | min | median | max |
|---|---|---|---|---|
| digest | 2 | 6829715483179526249 | 6.832e+18 | 6835014308906121837 |

## witness (0 rows)

(empty)

