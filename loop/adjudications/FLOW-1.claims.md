# FLOW-1 (measurement) - 2026-11-08, merge 0ffa0195, measurement commit 518b84a2.
# The worker wedged in a model turn at 23:10:35; the orchestrator committed the WIP,
# filed the takeover RESULT, killed the worker, and the per-row cargoq jobs it had
# submitted finished all 13 rows server-side. The disposition counts below are the
# merged artifacts of that run (re-merged by the orchestrator after the takeover).

```
C-90  ⊢ on the whole CENSUS-1 population (13 rows, 552 excluded cells), the
      dispositions re-derived from positive proofs are: cover_proven 70,
      contact_requires_arc 80, search_budget 37,
      unknown:arc_on_face_cell_domain_absent 75,
      unknown:no_other_leaf_faces 18, unknown:coarse_loft_row 272,
      identity_partnerless 108, identity_shared 2,
      unknown:other_unpaired_relation 2; face pairs 1,614,066
      Proven  M[loop/geomap/flow1/cells.csv + summary.json; cargo test --profile quick -p truck123d --test flow1_cells -- --ignored --nocapture flow1_measure; 518b84a2]
C-91  ⊢ every CENSUS-1 bin is accounted for by the measured population (no
      advisory bin remains): cover_whole 360 = cover_proven 70 + no_other_leaf 18
      + coarse 272; need_arc 155 = contact_requires_arc 80 +
      arc_on_face_cell_domain_absent 75; contact_search 37 = search_budget 37;
      the reconciliation counts match the CENSUS-1 denominators
      (3, 18, 1, 2, 117, 2, 112, 1)
      Proven  M[loop/geomap/flow1/summary.json census1_diff + reconciliation; the flow1_measure test; 518b84a2]
C-92  ⊢ the f1/grown/rim_bead_skin R4 cycle (fragments 3735/3736 on leaf 0
      face 1526) is graph-internal: both conflicting paths descend from root
      seed fragment 0, and the public seam carries no seed override
      (seed_rerun = not_carried)
      Proven  M[loop/geomap/flow1/cycles.csv; the flow1_measure test; 518b84a2]
C-93  ⊢ two full runs of f1/grown/rim_bead_skin + f1/track_rod_left are
      byte-identical on cells.csv, faces.csv, unpaired.csv, cycles.csv,
      summary.json and REPORT.md
      Proven  M[loop/results/FLOW-1.json; cargo test --profile quick -p truck123d --test flow1_cells -- --ignored --nocapture flow1_determinism_two_rows; 518b84a2]
C-94  ⊢ the 112 unpaired 1-cells are 108 identity_partnerless, 2 identity_shared
      (the shared-authored-edge cases) and 2 unknown:other_unpaired_relation;
      the "sliver" reading is not supported
      Proven  M[loop/geomap/flow1/unpaired.csv; the flow1_measure test; 518b84a2]
H-90  ? the 18 f1/mono_downstream/wb_upper_aft excluded faces have no
      other-leaf face in their pair closure at all (the carrier enclosure is not
      a finite cell box and no pair exists), so their cover_whole bin is not a
      no-contact proof; hypothesis: the recorded row's operand pair set is
      effectively single-leaf / the pair broadphase has no candidate
      Inconclusive(the row's recording was not inspected); falsifier: read the
      recorded row's leaf count and the R2 broadphase pair list for those faces
H-91  ? the other 11 rows' measurements are deterministic too
      Inconclusive(only the two-row determinism test ran); falsifier: the 2x
      byte comparison per row (about 4-6 h of compute for the slow rows)
```

Outcome rows from the packet's pre-registered table:
- "most cover candidates survive H1": COVER-1 has a proven population (70 cells).
- "need_arc cells have certified contact and a measured empty face trace": START-1 (80 cells).
- "need_arc cells have arcs on the face but none on the cell": the cell-domain loss (75 cells, engine_core's majority) -> FLOW-2.
- "1-cells are partnerless_not_shared": 108; do not scope invariant 2 on them.
- "the cycle survives the opposite seed": graph-internal -> TRACE-1 invariant 3.
- wb_upper_aft: a class outside the table (no other-leaf face) -> H-90, reported not binned.
