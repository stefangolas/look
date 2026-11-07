# Sweep t0

18 of 45 rows construct. Grade: FloatDecided at best. Quick build, so wall times are not performance numbers.

Machine: tier 1: quick build, 2 jobs, 120 s; a worker and builds were active for part of it

| rows | result |
|---|---|
| 19 | timed_out |
| 18 | constructed |
| 3 | refused R3-split: ClassificationParity cover_complete "ClassificationParity (Inconclusive) <- excluded leaf=N faces=N:carri |
| 2 | refused R4-classify: SeedUncertified fragment N: no fragment of leaf N component N has a face enclosure disjoint from leaf N's encl |
| 2 | refused R3-split: ClassificationParity cover_complete "ClassificationParity (Inconclusive) <- excluded leaf=N faces=N:car |
| 1 | refused R3-split: ClassificationParity cover_complete "ClassificationParity (Inconclusive) <- excluded leaf=N faces=N:discon |

| row | outcome | wall s | faces | volume |
|---|---|---|---|---|
| f1/engine_cover_core | timed_out | 120.0 |  |  |
| f1/engine_cover_sheets | timed_out | 120.0 |  |  |
| f1/engine_cover_sill_trimmed | constructed | 0.0 | 143 | 1556085548.7822213 |
| f1/grown/blister_skin | refused | 94.7 |  |  |
| f1/grown/headrest_shoulder_mirror_skin | refused | 80.6 |  |  |
| f1/grown/headrest_shoulder_skin | refused | 81.8 |  |  |
| f1/grown/rim_bead_skin | refused | 101.0 |  |  |
| f1/ladder/00_cut | constructed | 9.9 | 3570 | 607077601.6857116 |
| f1/ladder/01_blister | timed_out | 120.0 |  |  |
| f1/ladder/02_rim_bead | timed_out | 120.0 |  |  |
| f1/ladder/03_headrest_shoulder | timed_out | 120.0 |  |  |
| f1/ladder/04_headrest_shoulder_mirror | timed_out | 120.0 |  |  |
| f1/ladder/05_wb_upper_fwd | timed_out | 120.0 |  |  |
| f1/ladder/06_wb_upper_fwd_mirror | timed_out | 120.0 |  |  |
| f1/ladder/07_wb_upper_aft | timed_out | 120.0 |  |  |
| f1/ladder/08_wb_upper_aft_mirror | timed_out | 120.0 |  |  |
| f1/ladder/09_wb_lower_fwd | timed_out | 120.0 |  |  |
| f1/ladder/10_wb_lower_fwd_mirror | timed_out | 120.0 |  |  |
| f1/ladder/11_wb_lower_aft | timed_out | 120.0 |  |  |
| f1/ladder/12_wb_lower_aft_mirror | timed_out | 120.0 |  |  |
| f1/ladder/13_rack | timed_out | 120.0 |  |  |
| f1/ladder/14_rack_mirror | timed_out | 120.0 |  |  |
| f1/ladder/15_hoop | timed_out | 120.0 |  |  |
| f1/ladder/16_hoop_stay | timed_out | 120.0 |  |  |
| f1/ladder/17_hoop_stay_mirror | timed_out | 120.0 |  |  |
| f1/loft_cut_pair | refused | 0.0 |  |  |
| f1/mono_downstream/blister | constructed | 0.0 | 332 | 14119001.513454491 |
| f1/mono_downstream/headrest_shoulder | constructed | 0.0 | 248 | 8688406.56165073 |
| f1/mono_downstream/headrest_shoulder_mirror | constructed | 0.0 | 248 | 8688215.36871027 |
| f1/mono_downstream/hoop | constructed | 0.0 | 1074 | 9379557.108445833 |
| f1/mono_downstream/hoop_stay | constructed | 0.0 | 143 | 670853.444858615 |
| f1/mono_downstream/hoop_stay_mirror | constructed | 0.0 | 143 | 670775.9627702421 |
| f1/mono_downstream/rack | constructed | 0.0 | 143 | 1004875.9740923011 |
| f1/mono_downstream/rack_mirror | constructed | 0.0 | 143 | 1004875.9740923136 |
| f1/mono_downstream/rim_bead | constructed | 0.1 | 1228 | 843498.0532694609 |
| f1/mono_downstream/wb_lower_aft | constructed | 0.0 | 143 | 363198.34883530426 |
| f1/mono_downstream/wb_lower_aft_mirror | constructed | 0.0 | 143 | 363198.3488353121 |
| f1/mono_downstream/wb_lower_fwd | constructed | 0.0 | 143 | 400370.08173964155 |
| f1/mono_downstream/wb_lower_fwd_mirror | constructed | 0.0 | 143 | 400370.08173965063 |
| f1/mono_downstream/wb_upper_aft | refused | 0.0 |  |  |
| f1/mono_downstream/wb_upper_aft_mirror | refused | 0.0 |  |  |
| f1/mono_downstream/wb_upper_fwd | constructed | 0.0 | 143 | 328888.10206495965 |
| f1/mono_downstream/wb_upper_fwd_mirror | constructed | 0.0 | 143 | 328888.10206495004 |
| f1/monocoque | constructed | 50.8 | 3570 | 607077601.6857116 |
| f1/track_rod_left | refused | 14.6 |  |  |
