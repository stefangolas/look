# SURVEY PACKET SURVEY-DOOR-ENVELOPE — the kernel-engine construction coverage map behind `unsupported_envelope`

Class: survey. No kernel writes. The deliverable is `SURVEY.json`:
one row per corpus row that the door refuses with
`{"case": "unsupported_envelope", "envelope": "non_canonical_carrier"}`
(19 F1 rows + hypercar body/chassis/glazing/interior per
`docs/TTC_CENSUS_FINAL.md` R3), classifying WHICH construction verb in
that row's script is the first non-kernel-engine step, and what
machinery would admit it.

## Background (established, do not re-derive)

- The swept-pair admission chain (FSSI-000, ADM-000, ADM-SHIM,
  ADM-L1..L5, ADM-001, ADM-002, ADM-003, ADM-004) is LANDED (all
  notes carry `landed <sha>`; all SHAs are ancestors of HEAD). The
  facade consult `swept_pair_is_admitted` admits every pair carrying
  a funnel carrier.
- The `unsupported_envelope` refusals fire at the DOOR's row-level
  construction envelope gate (`corpus/ttc/door.py` +
  `truck123d::facade`), BEFORE any boolean pair consult: the row's
  construction itself contains a verb that is not a kernel-engine row
  (e.g. a multi-station smooth loft whose output feeds a boolean; a
  general planar-profile boolean; a construction the executor cannot
  express). Widening the boolean consult cannot fix these; the
  construction must become a kernel-engine row.
- Known missing constructions (from the R3 census + the
  2026-09-16 hang diagnosis, `docs/HANG_DIAGNOSIS_MEMBERSHIP_PROFILING.md`):
  (a) certified multi-station smooth loft (MONO-2 landed the
  convention + the honesty refusal; the construction itself is
  unauthored), (b) general planar-profile booleans beyond the recorded
  two-contour section, (c) door envelope-gate rows that may be
  stale — the gate's carrier list may lag machinery that has since
  landed (the hypercar vocabulary DNFs re-classified exactly this way
  in the 2026-09-16 delta).

## The survey task

For EVERY row the R3 census records as `typed-refusal` with
`unsupported_envelope` (use `docs/TTC_CENSUS_FINAL.md` and
`loop/results/TTC-RECENSUS-F1-R3.json` as the row list):

1. Read the row's corpus script (`corpus/ttc/trees/...`), walk its
   construction from the entry function, and identify the FIRST verb
   that the kernel-engine door regime cannot express (the actual gate
   site — trace it, do not guess from the row name).
2. Classify the blocking verb into exactly one of:
   - `LOFT_MULTISTATION` (3+ station smooth loft needed as an operand),
   - `PROFILE_BOOLEAN_GENERAL` (planar profile boolean outside the
     two-contour section),
   - `STALE_GATE` (the verb IS expressible by landed machinery — name
     the landed packet/SHA — and the door gate list needs widening),
   - `OTHER` (describe precisely; propose the machinery).
3. For `STALE_GATE` rows, name the exact door gate site
   (`door.py` line / facade function) that must widen.
4. Propose, per construction class, the minimal packet that would
   admit it (contract sketch only — no kernel writes in this survey).

## Deliverable and validation

`SURVEY.json` at the worktree root: one row per census row with
`{row, script, first_blocking_verb (file:line), class, gate_site,
proposed_packet}`. Every `file:line` must resolve against the tree at
this HEAD (`gen_packet --check` + `packet_lint` run at filing; the
orchestrator reviews every row — a survey whose sites are invented is
worse than none).

```yaml
id:          SURVEY-DOOR-ENVELOPE
contract:    [SURVEY-DOOR-ENVELOPE]
class:       survey
crates:      []
depends_on:  []
write_allow:
  - SURVEY.json
read_allow:
  - docs/TTC_CENSUS_FINAL.md
  - loop/results/TTC-RECENSUS-F1-R3.json
  - loop/results/R4-DELTA-DNF-ROWS/r4_delta_verdicts.json
  - corpus/ttc/door.py
  - corpus/ttc/trees
  - truck123d/src/facade.rs
  - docs/HANG_DIAGNOSIS_MEMBERSHIP_PROFILING.md
tests_required: []
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'unsupported_envelope' docs/TTC_CENSUS_FINAL.md"}
  - {id: A2, min: 1, cmd: "grep -cE '\\bfn swept_pair_is_admitted\\b' truck123d/src/facade.rs"}
budget:      {turns: 40, ctx_tokens: 140000}
```

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS
the queue shim). Do not invoke cargo by absolute path. This survey
runs no cargo gates (no Rust is committed); do not write any file
outside `SURVEY.json`. `RESULT.json` at the worktree root records
the survey's own wall time and the row count per class.
