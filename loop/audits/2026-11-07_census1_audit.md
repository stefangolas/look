# CENSUS-1 audit — what the census really established, and the pipeline's exact provenance gaps

Date: 2026-11-07. Subject: CENSUS-1, merged `423f0689`, worker commit `f9e1b001`,
artifacts `loop/geomap/census1/{cells,unpaired,cycles}.csv` + `summary.json`.
This audit was run over the filed artifacts and the disposition code; it did
NOT re-run the census pipeline. Follow-up: FLOW-1 (slot 0, base `d27e317`).

## 0. Verification status

CENSUS-1 was **not** run through `verify.py`. Slot 0's `VERDICT.json` is stale
from `CC-000-CONTRACT` (2026-09-04). The ledger row records an operator
hand-landing: `verdict: DONE`, scoped check
`cargo check --profile quick -p truck123d --all-targets` exit 0 at merged HEAD
`423f0689`. The census's own tests include a ray-oracle known-answer control and
a byte-identical determinism check; the full run took 4,425 s. So the counts are
reproducible measurements, but no acceptance gate certified the bins.

## 1. What the artifacts reproduce (M-form)

- 552 excluded cells, one row each; 112 unpaired 1-cells (all `f1/ladder/02_rim_bead`); 1 cycle.
- Dispositions: `cover_whole` 360, `need_arc` 155, `contact_search` 37, `refuse_unknown` 0.
- Samples: all 552 are `face_centroid`; all 552 are `ray_unanimous=true`.
- Reconciliation to the SWEEP-1 denominators is exact: headrest 3, wb_upper_aft 18,
  track_rod 1, engine_cover_sheets 2, engine_cover_core 117, ladder/02 unpaired 112.

## 2. The disposition code is priority-ordered and weaker than the packet's names

`truck123d/tests/census1_cells.rs::disposition` (in order):

1. `identity` → `identity`;
2. `certified > 0` → `need_arc`;
3. `search_budget > 0` → `contact_search`;
4. `has_arc` → `refuse_unknown`;
5. `unanimous` → `cover_whole`;
6. else `refuse_unknown`.

`cover_whole` therefore means: no identity, **no certified contact**, **no
search-budget pair**, `has_arc == false`, and a unanimous face-centroid ray. It
does **not** require a positive no-contact proof, and `pair_no_contact` is 0 on
**all 360** `cover_whole` rows. The census's own `cover_whole_requires` note says
"no certified contact, no arc, and a unanimous (+ or -) point answer" — a weaker
predicate than COVER-1's ("proven no contact against every other leaf").

The arc column is **unmeasured exactly where `cover_whole` is decided**:
`summary.json` notes that on cover-completeness rows the independent trace is
skipped under the 2 h budget and `arc_count=0` / `arc_touches_cell=false` mean
*unmeasured*. `has_arc` is part of `cover_whole`'s decision.

## 3. Per-bin audit (computed from cells.csv)

| bin | n | certified>0 | search_budget>0 | no_contact>0 | arc_count>0 |
|---|---:|---:|---:|---:|---:|
| cover_whole | 360 | 0 | **0** | **0** | 0 (unmeasured on cover rows) |
| need_arc | 155 | **155** | **136** | 0 | 0 (unmeasured on cover rows) |
| contact_search | 37 | 0 | **37** | 1 | 0 |

- Real rows only (excluding synthetic `f1/loft_cut_pair`): `cover_whole` 88,
  `need_arc` 155, `contact_search` 37.
- `cover_whole` by row: ladder/07 14, ladder/09 28, ladder/15 28,
  `mono_downstream/wb_upper_aft` 18, `loft_cut_pair` 272.
- `need_arc` sub-causes: `no_arcs` 80; `off_intersection;unmatched_exit` 33;
  `edge_side_gap;off_intersection;unmatched_exit` 27; `edge_side_gap` 15.
- **The `need_arc` and `contact_search` classes overlap:** 136 of the 155
  `need_arc` cells also carry search-budget pairs. The exclusive
  `contact_search` count is 37, but **173 cells touch the search-budget class**.
  `certified>0` wins the priority order, so the overlap is invisible in the
  disposition totals.

**Consequence:** "CONTACT-1 owns 37 cells" is the exclusive bin; the search-budget
class touches 173. "COVER-1's predicate is validated for 88" is not established:
those are advisory candidates that pass `search_budget=0` and
`certified=0`, but the positive no-contact proof and the arc measurement are
missing. The headrest (certified contact 2/1/1, no usable arc) and the
engine-core majority (102 `need_arc` of 117) **are** solid bin-level
refutations of the old "cover/search budget" story; the arc-production gap is
real.

## 4. Identity evidence (unpaired.csv, cycles.csv)

- 112 unpaired 1-cells, all on `f1/ladder/02_rim_bead`.
- `partner_has_crossing`: 110 false, 2 true.
- `on_shared_authored_edge`: **110 false**, 2 true — the same two.
  The 2 exceptions are leaf 3 `(20,27)` and `(1196,1203)` at
  `crossing_distance_uv = 4.378704607e-1`; neither is a 2.8e-8 sliver.
- Therefore the earlier READING "110 = the shared-edge sliver class →
  TRACE-1 invariant 2" is **not supported** by these columns: 110 are
  partnerless **and not on a shared authored edge**; only 2 are shared-edge
  cases, at 0.4378 uv. The census itself says "the sliver class is not the
  whole story."
- `cycles.csv`: 1 row, `f1/grown/rim_bead_skin`, fragments 3735/3736, leaf 0
  face **1526** (the older note said leaf 1 face 257), trace cell
  `2305843010813821046:2305843010813821048`, bit 1, existing=true,
  incoming=false, `partner_has_crossing=false`,
  `seed_answer_independent=not_measured`. The cycle is measured; its cause
  (seed vs graph) is not.

## 5. The exact data-flow / provenance gaps (file:function anchors)

1. **The witness is prose, not typed data.** `TraceFailure { stage: String,
   detail: String }` (`nary.rs:1630`); both R3's
   `ExclusionClass::of_excluded` (`nsplit.rs:305`) and the census's
   `failure_kinds` parse `detail` text. There is no typed failure kind, no pair
   id, no cell id. A prose change silently changes classifications.
2. **The excluded cell loses its domain.** `ExcludedLeaf { leaf, face, witness,
   grade }` (`nary.rs:2292`); no cell/uv key and no cell ordinal. Producers:
   `contact.rs:146/155/756`, `face_arrangement.rs:467/481/529/533`,
   `float_cover.rs:3357`. Consumers (R3 refusal/census) see leaf/face only.
   Cell-level "does an arc touch this cell" is therefore not answerable from the
   cover payload.
3. **Absence from `Contacts` is not a no-contact proof.** `Contacts`
   (`nary.rs:2574`), `pairs()` (`nary.rs:2618`), pair outcomes
   `PairOutcome::{Certified, Unresolved, Refused}` (`nary.rs:1654`-region).
   `Refused` is the positive "provably no transverse trace"; `Unresolved` is
   located-not-certified (search budget). A pair absent from `Contacts` is a
   broadphase fact; the proof must come from the enclosure test.
   `pair_no_contact=0` on all 360 `cover_whole` rows means no `Refused` pair was
   counted there.
4. **The independent trace is per-face.** `TraceOutcome` (`float_trace.rs:226`)
   with `per_face` (`:232`) and `per_face_residuals` (`:236`). The census's
   `arc_touches_cell` is really a face-level fact; cell-level attribution has no
   carrier.
5. **The covered cell's grade matters.** `ExcludedLeaf::graded` marks a
   band-resolved exclusion that R3 consumes; `incomplete_cover` skips graded
   exclusions. The census iterates `cover.excluded()` and does not separate
   graded from ungraded in its dispositions.

## 6. What this means for the next packets

- **COVER-1** needs a face-level positive proof: for face `F(leaf L)`, every
  pair `(F, G)` over every other leaf is `Refused` or enclosure-disjoint. The
  census's `cover_whole` is a candidate list, not that proof.
- **START-1** (new) owns the measured `certified-contact + no-usable-arc`
  class; it must be scoped from the measured trace, not the skipped column.
- **CONTACT-1** owns 37 exclusive search-budget cells and shares another 136
  with `need_arc`; its scope is 173 cells touching search budget, not 37.
- **TRACE-1 invariant 2** must not be scoped on the "sliver" reading: 110 of the
  112 are partnerless and **not** on shared authored edges; the 2 shared-edge
  exceptions are at 0.4378 uv. The cycle is face 1526 and needs an
  independent-seed rerun.
- **FLOW-1** is the packet that turns all of the above into a measured table:
  face-level pair closure with enclosure boxes, the independent trace without
  the budget skip, identity/cycle re-derivation including the opposite seed,
  and this provenance ledger. No production code change.
