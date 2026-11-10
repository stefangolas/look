# CAP-1 REWORK 2 item 3: every rim edge of a cap triangle carries its curve

The chart extension (`cap_chart::triangle_chart`) accepts a rational span on
each loop edge (`a -> b`, `b -> c`, `c -> a`); an empty row is a straight
chord. `loft.rs::cap` now passes `cap_edge` for all three slots of every
ear-clipped cap triangle.

## What changed in the join

The REWORK-1 bin rule is unchanged (`join_bins_rework2.py`, `tau_in = 0.1`,
`HUB_VALENCE = 8`). The chorded set is the REWORK-2 item-2 set
(`chorded_row_edges_after_item3.csv`, identical edge set to item 2 because the
triangulation did not move): the rim edges that item 1 still passed as chords.

| row | item1 crossings | item3 crossings | item1 ON_CHORDED_RIM | item3 ON_CHORDED_RIM |
|---|---:|---:|---:|---:|
| f1/grown/headrest_shoulder_skin | 0 | 19 | 0 | 0 |
| f1/ladder/02_rim_bead | 26 | 26 | 0 | 0 |
| f1/ladder/07_wb_upper_aft | 0 | 127 | 0 | 1 |
| f1/track_rod_left | 149 | 150 | 0 | 0 |

The 86 over-`tau_in` chorded rim edges of `chorded_rim.csv` are no longer the
explanation of any crossing: ON_CHORDED_RIM is 0, 0, 1, 0.

## Residual crossings

After item 3 the crossings lie on interior cap diagonals: the local-crossings
probe records `edge_face_sizes = 3;3` (two cap triangles) and
`created_by = arrangement-vertex-no-arc`, and the bin is AT_HUB_ONLY /
ELSEWHERE, not ON_CHORDED_RIM. Relative to item 1 the measured unpaired count
rises on headrest (0 -> 39) and ladder/07 (0 -> 249), and is unchanged on
ladder/02 (54) and track_rod_left (238). Item 3 closes the authored rim curves;
the residual is the cap's interior diagonals, a different (pre-existing)
family-A source, not a rim chord.

## Controls

All four controls still construct with the same faces and triangles as item 1;
volume moves only in the last digits, and `f1/ladder/00_cut` keeps
`ours_vs_occ_exact_rel = -0.0031458976547009566` (OCC exact
608993432.6973633). See `rework2_item3_controls.csv`.
