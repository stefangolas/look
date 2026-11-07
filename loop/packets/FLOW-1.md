# WORK PACKET FLOW-1 — the construction pipeline's refusing-cell data flow: producer, lost datum, provenance, positive proof

Status: **READY** (2026-11-07, owner: "rigorously establish the exact gaps in the
construction pipeline especially noting data flow and provenance"). Measurement
first: no production behaviour changes. It re-derives every CENSUS-1
disposition from **positive evidence available at the stage boundaries**, records
exactly what each stage carries and what it loses, and diffs against the
CENSUS-1 bins, which are advisory.

**Why.** The CENSUS-1 audit (STATE 2026-11-07) found that its disposition bins
are not proofs:
- `cover_whole` = no identity + no certified contact + no search-budget pair +
  `has_arc==false` + a unanimous **face-centroid** ray. It never requires a
  positive no-contact proof, and `pair_no_contact` is 0 on all 360 such rows.
- On cover-completeness rows the independent trace is **skipped** under the
  2 h budget, so `arc_count=0` there is *unmeasured*, not *absent* - and
  `has_arc` participates in the `cover_whole` decision.
- `need_arc` is a **priority bin** (`certified>0` wins over `search_budget>0`):
  136 of its 155 cells also carry search-budget pairs.
- The 110 "sliver" unpaired 1-cells have `on_shared_authored_edge=false`; only 2
  of the 112 are on shared authored edges (and at uv distance 0.4378, not
  2.8e-8).
- CENSUS-1 was landed by hand on a scoped `cargo check`; no verify gate ran.

**Compute budget: <= 3 h, a hard stop.**

```yaml
id: FLOW-1
class: measurement
crates: [truck123d]
needs: [CENSUS-1]
links: [R2-contact, R3-split, R4-classify]
target_level: 2
write_allow:
  - truck123d/tests/flow1_cells.rs
  - loop/geomap/flow1/**
budget: {turns: 90, ctx_tokens: 320000}
```

House rules:
- Every cargo invocation goes through the queue. `CARGO_BUILD_JOBS=2`. Tests
  use `--profile quick`. Never run the full suite.
- **Measurement only**: no production code change. Read the landed producers
  through their public seams exactly as `truck123d/tests/census1_cells.rs`
  does (`nary_contact`, the G-2 upgrade, `nary_split`, `nary_classify`,
  `trace_operands`). If a fact is not reachable from those seams, record it as
  `not_carried` - that is a finding, not a reason to change the kernel.
- **Absence of evidence is not evidence.** A disposition is written only from a
  named positive proof (below). Anything else is `unknown:<reason>`.
- **Identity, not coordinates:** preserve u64 ids/leaf/face provenance in
  separate columns; never compare identities by coordinate. `// H-3` on the
  same line as any float literal.
- Determinism: two full runs of at least two rows must be byte-identical;
  record the comparison.

## The evidence contract (this is the packet)

For every row in the CENSUS-1 population **except** the synthetic
`f1/loft_cut_pair` (record it last, coarse), and for every excluded cell and
unpaired 1-cell, emit:

### A. Face-level pair closure (the COVER proof)

For an excluded cell's face `F=(leaf L, face f)`, enumerate every face `G` of
every **other** leaf `L'`. For each pair `(F,G)` record:
- `in_contacts`: is `(F,G)` in `Contacts::pairs()`?
- `pair_outcome`: `Certified | Unresolved | Refused | absent`;
- `witness_stage`, `witness_detail` (the `TraceFailure` fields verbatim);
- `enclosure_left`, `enclosure_right`, `enclosure_disjoint: bool` using the
  SAME enclosure rule R2 uses (record the numeric boxes); `not_computable` if
  a face has no enclosure.
- `proof`: `refused | enclosure_disjoint | certified | unresolved |
  absent_unproven`.

Then the face-level verdict:
- `no_contact_proven` iff **every** (F,G) is `refused` or `enclosure_disjoint`;
- `contact_certified` iff some pair is `Certified`;
- `search_budget` iff some pair is `Unresolved` and none Certified;
- `mixed` / `unknown` otherwise (list why).

### B. Cell-level record (what the cover actually carries)

For each `ExcludedLeaf` (and `SingularLeaf`): `leaf`, `face`, `grade`
(`certified`/`snapped`/`float_decided`/`none` - a graded exclusion is consumed
by R3, not a refusal), `witness.stage`, `witness.detail`, parsed class, and
`cell_domain: not_carried` (the cover carries no cell key; see Provenance).
Do not invent a cell box. If the cell-level question cannot be answered
because the domain is absent, say so.

### C. Measured trace (no budget skip on these rows)

Run the independent trace on **every** included row (the census skipped it on
cover-completeness rows under the 2 h budget; this packet must not). Record per
face: `arc_count`, `arc_measured: true`, `per_face_residuals` (kind + detail),
and whether an arc exists on the face at all. Cell-level
`arc_touches_cell` is `unknown_no_cell_domain` for every excluded cell - do not
copy the census's face-level value into a cell-level claim.

### D. Identity record (unpaired 1-cells + the cycle)

For each of the 112 unpaired 1-cells: both uses (`fragment_a/b`, faces), the two
faces' authored-edge relation (`on_shared_authored_edge` independently
recomputed from `Leaves::authored_edges`, not copied), `partner_has_crossing`
recomputed from the **measured** trace on the partner face, the partner face
id, and a classification from the data: `shared_edge_crossing` (both faces
share the authored edge and the partner face's trace carries the crossing),
`partnerless_not_shared` (not on a shared authored edge and the partner face has
no crossing), or `other:<detail>`.
For the rim_bead cycle: the fragment pair, the trace cell ids, the bit, the two
labels, both faces' measured arcs, and an **independent seed rerun** (force the
opposite seed answer) with both outcomes recorded; state whether the cycle is
seed-explained or graph-internal.

### E. Provenance ledger (one row per fact class)

Record, with `file:function` anchors, exactly what crosses each stage boundary
and what is lost:
- R2 pair outcome `PairOutcome::{Certified, Unresolved, Refused}` ->
  `Contacts::pairs()`; the pair ids and outcomes are typed. Absence from
  `Contacts` is a broadphase fact, not by itself a no-contact proof - the
  enclosure test is the proof.
- R2 cover -> `ExcludedLeaf { leaf, face, witness, grade }`: **no cell/domain
  key** is carried. The witness is `TraceFailure { stage: String, detail:
  String }` - **only prose**, no typed kind and no pair ids. Both R3's
  `ExclusionClass::of_excluded` and the census parse that prose; record each
  parse site and whether the parse is unambiguous.
- R3 -> refusal/`Fragments`: which exclusions are graded (consumed) vs
  ungraded (refused); the refusal carrier's cause rows.
- R4 -> signature/cycle: the labels and the trace-cell bits.
Each ledger row: `producer_site`, `input_type`, `output_type`, `lost` (empty,
or the datum that does not survive), `consumer_site`.

## Deliverables (tidy, deterministic)

- `loop/geomap/flow1/faces.csv` - one row per (row, excluded face, other-leaf
  face) with section A columns.
- `loop/geomap/flow1/cells.csv` - one row per excluded/singular cell with
  sections B/C columns and the final `verified_disposition`:
  `cover_proven | contact_requires_arc | search_budget | identity_shared |
  identity_partnerless | unknown:<reason>`.
- `loop/geomap/flow1/unpaired.csv`, `cycles.csv` - section D.
- `loop/geomap/flow1/provenance.csv` - section E.
- `loop/geomap/flow1/summary.json` - counts, reconciliation to CENSUS-1's
  denominators, and the **CENSUS-1 diff** (every disagreement, per row).
- `loop/geomap/flow1/REPORT.md` - the data-flow map per class: producer ->
  input -> output -> consumer -> lost datum, and what a downstream packet must
  add (e.g. a typed failure kind / cell key at the cover boundary, or an arc
  producer for `contact_requires_arc`, or a shared-edge propagation for
  `identity_shared`).

## Formal model

- **Objects:** pair outcome (typed), excluded cell (leaf/face/witness/grade),
  measured face arc set, unpaired 1-cell (two uses, ids), cycle (cells, bits).
- **Invariants:** every CENSUS-1 cell appears once and only once in `cells.csv`;
  every pair `(F,G)` of an included face appears once; every disposition cites
  a positive proof; every reconciliation count matches CENSUS-1 (3, 18, 1, 2,
  117, 2, 112, 1) or the difference is reported.
- **H1 (L0):** for `cover_proven` faces, every other-leaf pair is `Refused` or
  enclosure-disjoint; *any* `Unresolved` or `absent_unproven` pair disqualifies.
- **H2 (L1):** `contact_requires_arc` cells have >=1 `Certified` pair and a
  measured face trace with no arc on the face (cell-level unknown stated).
- **H3 (L1):** `search_budget` cells have no Certified outcome and >=1
  Unresolved pair as the first failing fact.
- **H4 (L1):** `identity_shared` is claimed only for 1-cells on a shared
  authored edge with a measured partner crossing; the 110
  `on_shared_authored_edge=false` cells must not be silently re-labelled as
  slivers.
- **H5 (L2):** the independent trace + seed rerun decide the rim_bead cycle's
  cause (seed vs graph).

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| most cover candidates survive H1 | COVER-1 has a proven population; scope it to the surviving faces | COVER-1 |
| most cover candidates fail H1 (unresolved/absent pairs) | COVER-1's predicate does not cover them; they are search/unknown | CONTACT-1 or a new packet |
| `need_arc` cells have certified contact and a measured empty face trace | an arc-production gap, not cover | START-1, with the face list |
| `need_arc` cells have arcs on the face but none on the cell | the loss is at the cell boundary | the provenance ledger names the lost datum; likely FLOW-2 (carry the cell key) |
| 1-cells are `partnerless_not_shared` | the sliver reading is wrong; the missing datum is elsewhere | report; do not scope invariant 2 on them |
| the cycle survives the opposite seed | graph-internal inconsistency, not seed | TRACE-1 invariant 3, with the cycle record |
| a fact is not carried by any seam | a genuine provenance gap | FLOW-2 (a typed, identity-carrying field) |
| all hypotheses hold, conclusion fails | implementation bug | bisect against the record; never re-theorize |
| a value outside every class | the map is incomplete | STOP; report |

## Callers

- None (measurement). It reads the production chain `realize_tree`
  (`truck123d/src/realize/mod.rs:391` R2, `:395` R3, `:414` R4) via the same
  seams as `truck123d/tests/census1_cells.rs`; it writes only its own artifacts
  under `loop/geomap/flow1/`.

## Done-when

- The five artifacts above exist, are deterministic 2x, and reconcile to the
  CENSUS-1 denominators; the CENSUS-1 diff is explicit.
- Each disposition cites a positive proof or `unknown:<reason>`; the provenance
  ledger names every lost datum with file:function anchors.
- No production code changed; RESULT.json at the worktree root, not committed;
  <= 3 h.
