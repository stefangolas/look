# FLOW-1: the construction pipeline's refusing-cell data flow

Measurement only. No production code was changed. This report maps, per fact class, what crosses each stage boundary and what is lost, and it states the verified disposition population.

## Population

| row | stage | leaves | excluded | singular | graded | cells | face pairs | unpaired | cycles | trace |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| f1/grown/blister_skin | constructed | 2 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | False |
| f1/grown/rim_bead_skin | R4-classify | 2 | 0 | 0 | 0 | 0 | 0 | 0 | 1 | True |
| f1/grown/headrest_shoulder_skin | R3-split | 2 | 3 | 0 | 0 | 3 | 6088 | 0 | 0 | True |
| f1/ladder/01_blister | constructed | 3 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | False |
| f1/ladder/02_rim_bead | R3-split | 4 | 0 | 0 | 0 | 112 | 0 | 112 | 0 | True |
| f1/ladder/07_wb_upper_aft | R3-split | 9 | 24 | 0 | 0 | 24 | 146426 | 0 | 0 | True |
| f1/ladder/09_wb_lower_fwd | R3-split | 11 | 45 | 0 | 0 | 45 | 289869 | 0 | 0 | True |
| f1/ladder/15_hoop | R3-split | 17 | 70 | 0 | 0 | 70 | 557740 | 0 | 0 | True |
| f1/engine_cover_core | R3-split | 20 | 117 | 0 | 0 | 117 | 610515 | 0 | 0 | True |
| f1/engine_cover_sheets | R3-split | 2 | 2 | 0 | 0 | 2 | 3232 | 0 | 0 | True |
| f1/track_rod_left | R3-split | 3 | 1 | 0 | 0 | 1 | 196 | 0 | 0 | True |
| f1/mono_downstream/wb_upper_aft | R3-split | 1 | 18 | 0 | 0 | 18 | 0 | 0 | 0 | True |
| f1/loft_cut_pair | R3-split | 2 | 272 | 0 | 0 | 272 | 0 | 0 | 0 | False |

## Verified dispositions

| disposition | count |
|---|---:|
| contact_requires_arc | 80 |
| cover_proven | 70 |
| identity_partnerless | 108 |
| identity_shared | 2 |
| search_budget | 37 |
| unknown:arc_on_face_cell_domain_absent | 75 |
| unknown:other_unpaired_relation | 2 |
| unknown:unknown:coarse_loft_row | 272 |
| unknown:unknown:no_other_leaf_faces | 18 |

Every disposition cites a positive proof:

- `cover_proven`: every other-leaf `(F,G)` pair is `Refused` or `enclosure_disjoint` (R2's own inclusive AABB rule). Any `Unresolved` or `absent_unproven` disqualifies.

- `contact_requires_arc`: at least one `Certified` pair and a measured empty independent face trace. The arc is missing on the face, so this is an arc-production gap, not a cover gap.

- `search_budget`: no `Certified` pair and at least one `Unresolved` pair as the first failing fact.

- `identity_shared`: the 1-cell is on a shared authored edge and the measured trace of the partner face crosses it.

- `identity_partnerless`: the 1-cell is not on a shared authored edge and the partner face has no measured crossing.

- `unknown:<reason>`: the map is incomplete for that cell; the reason is in `cells.csv`.

## Data-flow map

| fact | producer | input | output | lost | consumer |
|---|---|---|---|---|---|
| R2 pair outcome | `contact.rs:nary_contact` / `pair_outcome` | `LeafSolid` faces + `face_bbox` | `Contacts::pairs()`: typed `FacePairContact` | none for the pairs; absence is a broadphase fact, not a no-contact proof | `nary.rs:Contacts::pairs`; R3/R4 read the cover |

| R2 cover exclusion | `contact.rs:certify_cell` / `cell_trace_deferred` / `cell_coincident` / `cell_disconnected` | `(leaf, face)` + `TraceFailure` | `ExcludedLeaf {leaf, face, witness, grade}` | **cell/domain key**, typed failure kind, producing pair ids; the witness is prose | `nsplit.rs:ExclusionClass::of_excluded` |

| R3 exclusion parse | `nsplit.rs:ExclusionClass::of_excluded` | `TraceFailure::detail()` prose | `ExclusionClass` (5 variants) | unambiguous typed kind (substring parse), cell domain, pair ids | `nsplit.rs:witness_rows` |

| R3 refusal / fragments | `nsplit.rs:nary_split` / `check_r3_identities` / `incomplete_cover` | cover + leaves | `Result<Fragments, Cause>` | structured per-cell rows (cause rows are prose), cell domain | `realize/mod.rs:realize_csg_uncached` |

| R4 signature / cycle | `nclassify.rs:nary_classify` / `nary_conflict_census` | fragments + leaves | `Signatures` / `ConflictCensus` | seed rule/origin, witness kind, pair/arc provenance of the conflicting 1-cell | `realize/mod.rs` R4; measurement |

## What a downstream packet must add

- **A typed failure kind and a cell/domain key at the cover boundary.** `ExcludedLeaf` carries only `(leaf, face, prose, grade)`. Both R3 and this measurement parse the prose. Any packet that must decide a cell (not a whole face) needs a typed `TraceFailure` kind and a carried domain box/seed on `ExcludedLeaf`.

- **An arc producer for `contact_requires_arc`.** These cells have certified contact and a measured empty face trace. The missing datum is the trace-segment carrier on the cell, not a cover proof.

- **A shared-edge propagation for `identity_shared`.** The 1-cell identity is on a shared authored edge with a measured partner crossing; the pipeline's R3 incidence check still sees it as unpaired because the partner face is not in the same fragment set.

- **A seed-origin record for R4 cycles.** `ConflictCensus` names the conflicting 1-cell and the two roots, but not the seed rule (arc-side vs enclosure) or the enclosure answer that chose each root.

## CENSUS-1 diff

```json
{
  "agreements": 0,
  "available": true,
  "census_rows": 552,
  "disagreements": [
    {
      "census1": "need_arc",
      "face": "1001",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "1037",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "1038",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "1061",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "1062",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "1097",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "contact_search",
      "face": "112",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "1122",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "contact_search",
      "face": "1207",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "contact_search",
      "face": "1252",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "contact_search",
      "face": "308",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "contact_search",
      "face": "351",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "contact_search",
      "face": "487",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "contact_search",
      "face": "532",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "contact_search",
      "face": "67",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "738",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "761",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "contact_search",
      "face": "788",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "798",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "821",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "contact_search",
      "face": "831",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "858",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "881",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "918",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "941",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "978",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "1001",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "1",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "1038",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "1",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "1061",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "1",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "1097",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "1",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "1122",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "1",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "1157",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "1",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "1182",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "1",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "contact_search",
      "face": "19",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "1",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "798",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "1",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "821",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "1",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "858",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "1",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "881",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "1",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "918",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "1",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "941",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "1",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "978",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "1",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "29",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "10",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "37",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "10",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "47",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "10",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "55",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "10",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "9",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "10",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "29",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "11",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "37",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "11",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "47",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "11",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "55",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "11",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "9",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "11",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "29",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "12",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "37",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "12",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "47",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "12",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "55",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "12",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "9",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "12",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "29",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "13",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "37",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "13",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "47",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "13",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "55",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "13",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "9",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "13",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "29",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "14",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "37",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "14",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "47",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "14",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "55",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "14",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "9",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "14",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "29",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "15",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "37",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "15",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "47",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "15",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "55",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "15",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "9",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "15",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "29",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "37",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "47",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "55",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "9",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "29",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "17",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "37",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "17",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "47",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "17",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "55",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "17",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "9",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "17",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "238",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "18",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "303",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "18",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "355",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "18",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "356",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "18",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "contact_search",
      "face": "42",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "3",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "contact_search",
      "face": "45",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "3",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "133",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "4",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "134",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "4",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "135",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "4",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "136",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "4",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "133",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "5",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "134",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "5",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "135",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "5",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "136",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "5",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "29",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "6",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "37",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "6",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "47",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "6",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "contact_search",
      "face": "51",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "6",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "55",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "6",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "9",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "6",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "29",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "7",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "37",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "7",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "47",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "7",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "contact_search",
      "face": "51",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "7",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "55",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "7",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "9",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "7",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "29",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "8",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "37",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "8",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "47",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "8",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "55",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "8",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "9",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "8",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "29",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "9",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "37",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "9",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "47",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "9",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "55",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "9",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "need_arc",
      "face": "9",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "9",
      "row": "f1/engine_cover_core"
    },
    {
      "census1": "contact_search",
      "face": "1526",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "1",
      "row": "f1/engine_cover_sheets"
    },
    {
      "census1": "contact_search",
      "face": "19",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "1",
      "row": "f1/engine_cover_sheets"
    },
    {
      "census1": "need_arc",
      "face": "2132",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/grown/headrest_shoulder_skin"
    },
    {
      "census1": "need_arc",
      "face": "216",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "1",
      "row": "f1/grown/headrest_shoulder_skin"
    },
    {
      "census1": "need_arc",
      "face": "217",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "1",
      "row": "f1/grown/headrest_shoulder_skin"
    },
    {
      "census1": "need_arc",
      "face": "2132",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "need_arc",
      "face": "2151",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "need_arc",
      "face": "216",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "4",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "need_arc",
      "face": "217",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "4",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "need_arc",
      "face": "216",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "5",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "need_arc",
      "face": "217",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "5",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "100",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "108",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "111",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "112",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "113",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "119",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "121",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "contact_search",
      "face": "127",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "8",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "contact_search",
      "face": "128",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "8",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "contact_search",
      "face": "129",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "8",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "contact_search",
      "face": "132",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "8",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "140",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "141",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "142",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "96",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "97",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "98",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "99",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/07_wb_upper_aft"
    },
    {
      "census1": "need_arc",
      "face": "2132",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "need_arc",
      "face": "2151",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "need_arc",
      "face": "344",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "need_arc",
      "face": "46",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "10",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "need_arc",
      "face": "95",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "10",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "need_arc",
      "face": "216",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "4",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "need_arc",
      "face": "217",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "4",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "need_arc",
      "face": "216",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "5",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "need_arc",
      "face": "217",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "5",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "100",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "108",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "111",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "112",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "113",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "119",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "121",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "contact_search",
      "face": "127",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "8",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "contact_search",
      "face": "128",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "8",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "contact_search",
      "face": "129",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "8",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "contact_search",
      "face": "132",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "8",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "140",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "141",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "142",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "96",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "97",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "98",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "99",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "100",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "108",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "111",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "112",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "113",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "119",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "121",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "contact_search",
      "face": "127",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "9",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "contact_search",
      "face": "128",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "9",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "contact_search",
      "face": "129",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "9",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "contact_search",
      "face": "132",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "9",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "140",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "141",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "142",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "96",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "97",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "98",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "cover_whole",
      "face": "99",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/09_wb_lower_fwd"
    },
    {
      "census1": "need_arc",
      "face": "2132",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "2151",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "344",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "403",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "46",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "10",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "95",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "10",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "46",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "11",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "95",
      "flow1": "unknown:arc_on_face_cell_domain_absent",
      "flow1_face_verdict": "contact_certified",
      "leaf": "11",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "1000",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "1037",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "1038",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "1039",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "1040",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "1041",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "1042",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "1043",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "1044",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "1045",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "1046",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "1047",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "990",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "991",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "992",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "993",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "994",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "995",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "996",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "997",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "998",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "999",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "16",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "216",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "4",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "217",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "4",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "216",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "5",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "need_arc",
      "face": "217",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "5",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "100",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "108",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "111",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "112",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "113",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "119",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "121",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "contact_search",
      "face": "127",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "8",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "contact_search",
      "face": "128",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "8",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "contact_search",
      "face": "129",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "8",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "contact_search",
      "face": "132",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "8",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "140",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "141",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "142",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "96",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "97",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "98",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "99",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "8",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "100",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "108",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "111",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "112",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "113",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "119",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "121",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "contact_search",
      "face": "127",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "9",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "contact_search",
      "face": "128",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "9",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "contact_search",
      "face": "129",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "9",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "contact_search",
      "face": "132",
      "flow1": "search_budget",
      "flow1_face_verdict": "search_budget",
      "leaf": "9",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "140",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "141",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "142",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "96",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "97",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "98",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "99",
      "flow1": "cover_proven",
      "flow1_face_verdict": "no_contact_proven",
      "leaf": "9",
      "row": "f1/ladder/15_hoop"
    },
    {
      "census1": "cover_whole",
      "face": "0",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "1",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "10",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "100",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "101",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "102",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "103",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "104",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "105",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "106",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "107",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "108",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "109",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "11",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "110",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "111",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "112",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "113",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "114",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "115",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "116",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "117",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "118",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "119",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "12",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "120",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "121",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "122",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "123",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "124",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "125",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "126",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "127",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "128",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "129",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "13",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "130",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "131",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "132",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "133",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "134",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "135",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "136",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "137",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "138",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "139",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "14",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "140",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "141",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "142",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "143",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "144",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "145",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "146",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "147",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "148",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "149",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "15",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "150",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "151",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "152",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "153",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "154",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "155",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "156",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "157",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "158",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "159",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "16",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "160",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "161",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "162",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "163",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "164",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "165",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "166",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "167",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "168",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "169",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "17",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "170",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "171",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "172",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "173",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "174",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "175",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "18",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "19",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "2",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "20",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "21",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "22",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "23",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "24",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "25",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "26",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "27",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "28",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "29",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "3",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "30",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "31",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "32",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "33",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "34",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "35",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "36",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "37",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "38",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "39",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "4",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "40",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "41",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "42",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "43",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "44",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "45",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "46",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "47",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "48",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "49",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "5",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "50",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "51",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "52",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "53",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "54",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "55",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "56",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "57",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "58",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "59",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "6",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "60",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "61",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "62",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "63",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "64",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "65",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "66",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "67",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "68",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "69",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "7",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "70",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "71",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "72",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "73",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "74",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "75",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "76",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "77",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "78",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "79",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "8",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "80",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "81",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "82",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "83",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "84",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "85",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "86",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "87",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "88",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "89",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "9",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "90",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "91",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "92",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "93",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "94",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "95",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "96",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "97",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "98",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "99",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "0",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "0",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "1",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "10",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "11",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "12",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "13",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "14",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "15",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "16",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "17",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "18",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "19",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "2",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "20",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "21",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "22",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "23",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "24",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "25",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "26",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "27",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "28",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "29",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "3",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "30",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "31",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "32",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "33",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "34",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "35",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "36",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "37",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "38",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "39",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "4",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "40",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "41",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "42",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "43",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "44",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "45",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "46",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "47",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "48",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "49",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "5",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "50",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "51",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "52",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "53",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "54",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "55",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "56",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "57",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "58",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "59",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "6",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "60",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "61",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "62",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "63",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "64",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "65",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "66",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "67",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "68",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "69",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "7",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "70",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "71",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "72",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "73",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "74",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "75",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "76",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "77",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "78",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "79",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "8",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "80",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "81",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "82",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "83",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "84",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "85",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "86",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "87",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "88",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "89",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "9",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "90",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "91",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "92",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "93",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "94",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "95",
      "flow1": "unknown:unknown:coarse_loft_row",
      "flow1_face_verdict": "unknown:coarse_loft_row",
      "leaf": "1",
      "row": "f1/loft_cut_pair"
    },
    {
      "census1": "cover_whole",
      "face": "100",
      "flow1": "unknown:unknown:no_other_leaf_faces",
      "flow1_face_verdict": "unknown:no_other_leaf_faces",
      "leaf": "0",
      "row": "f1/mono_downstream/wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "108",
      "flow1": "unknown:unknown:no_other_leaf_faces",
      "flow1_face_verdict": "unknown:no_other_leaf_faces",
      "leaf": "0",
      "row": "f1/mono_downstream/wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "111",
      "flow1": "unknown:unknown:no_other_leaf_faces",
      "flow1_face_verdict": "unknown:no_other_leaf_faces",
      "leaf": "0",
      "row": "f1/mono_downstream/wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "112",
      "flow1": "unknown:unknown:no_other_leaf_faces",
      "flow1_face_verdict": "unknown:no_other_leaf_faces",
      "leaf": "0",
      "row": "f1/mono_downstream/wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "113",
      "flow1": "unknown:unknown:no_other_leaf_faces",
      "flow1_face_verdict": "unknown:no_other_leaf_faces",
      "leaf": "0",
      "row": "f1/mono_downstream/wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "119",
      "flow1": "unknown:unknown:no_other_leaf_faces",
      "flow1_face_verdict": "unknown:no_other_leaf_faces",
      "leaf": "0",
      "row": "f1/mono_downstream/wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "121",
      "flow1": "unknown:unknown:no_other_leaf_faces",
      "flow1_face_verdict": "unknown:no_other_leaf_faces",
      "leaf": "0",
      "row": "f1/mono_downstream/wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "127",
      "flow1": "unknown:unknown:no_other_leaf_faces",
      "flow1_face_verdict": "unknown:no_other_leaf_faces",
      "leaf": "0",
      "row": "f1/mono_downstream/wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "128",
      "flow1": "unknown:unknown:no_other_leaf_faces",
      "flow1_face_verdict": "unknown:no_other_leaf_faces",
      "leaf": "0",
      "row": "f1/mono_downstream/wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "129",
      "flow1": "unknown:unknown:no_other_leaf_faces",
      "flow1_face_verdict": "unknown:no_other_leaf_faces",
      "leaf": "0",
      "row": "f1/mono_downstream/wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "132",
      "flow1": "unknown:unknown:no_other_leaf_faces",
      "flow1_face_verdict": "unknown:no_other_leaf_faces",
      "leaf": "0",
      "row": "f1/mono_downstream/wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "140",
      "flow1": "unknown:unknown:no_other_leaf_faces",
      "flow1_face_verdict": "unknown:no_other_leaf_faces",
      "leaf": "0",
      "row": "f1/mono_downstream/wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "141",
      "flow1": "unknown:unknown:no_other_leaf_faces",
      "flow1_face_verdict": "unknown:no_other_leaf_faces",
      "leaf": "0",
      "row": "f1/mono_downstream/wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "142",
      "flow1": "unknown:unknown:no_other_leaf_faces",
      "flow1_face_verdict": "unknown:no_other_leaf_faces",
      "leaf": "0",
      "row": "f1/mono_downstream/wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "96",
      "flow1": "unknown:unknown:no_other_leaf_faces",
      "flow1_face_verdict": "unknown:no_other_leaf_faces",
      "leaf": "0",
      "row": "f1/mono_downstream/wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "97",
      "flow1": "unknown:unknown:no_other_leaf_faces",
      "flow1_face_verdict": "unknown:no_other_leaf_faces",
      "leaf": "0",
      "row": "f1/mono_downstream/wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "98",
      "flow1": "unknown:unknown:no_other_leaf_faces",
      "flow1_face_verdict": "unknown:no_other_leaf_faces",
      "leaf": "0",
      "row": "f1/mono_downstream/wb_upper_aft"
    },
    {
      "census1": "cover_whole",
      "face": "99",
      "flow1": "unknown:unknown:no_other_leaf_faces",
      "flow1_face_verdict": "unknown:no_other_leaf_faces",
      "leaf": "0",
      "row": "f1/mono_downstream/wb_upper_aft"
    },
    {
      "census1": "need_arc",
      "face": "38",
      "flow1": "contact_requires_arc",
      "flow1_face_verdict": "contact_certified",
      "leaf": "0",
      "row": "f1/track_rod_left"
    }
  ],
  "disagreements_per_row": {
    "f1/engine_cover_core": 117,
    "f1/engine_cover_sheets": 2,
    "f1/grown/headrest_shoulder_skin": 3,
    "f1/ladder/07_wb_upper_aft": 24,
    "f1/ladder/09_wb_lower_fwd": 45,
    "f1/ladder/15_hoop": 70,
    "f1/loft_cut_pair": 272,
    "f1/mono_downstream/wb_upper_aft": 18,
    "f1/track_rod_left": 1
  },
  "path": "loop\\geomap\\census1\\cells.csv"
}
```

## Determinism

```json
{
  "status": "not_recorded"
}
```

