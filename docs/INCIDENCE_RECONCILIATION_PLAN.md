# Incidence reconciliation plan (X2-X7): handoff

Status: **current**, written 2026-11-24 late (session 2h) for the next
session to execute in one sweep. Follows `docs/INCIDENCE_AUTHORITY_PLAN.md`
(P0-P6). Evidence base: `docs/INCIDENCE_DECISIONS.md` (X1 inventory and the X0
census ranking). Read both first.

## Why

Every refusal traced this session was two parts of the pipeline answering one
incidence question with different measures. Fixing one side moved the failure
instead of removing it (auth39 and auth41 each pushed members from R6 to R3).
Fixes that made both sides agree held (auth37 slivers, auth40 m001, auth43
rename bound). So the sweep below changes **every decider of one question
together**, never one site.

## State at handoff

- Branch `session/cover-domain` (worktree `loop/slots/10/wt`). Last commit
  `624d767f` (6e11c5b8 plus a fixup). **Everything below is uncommitted** in
  the worktree: auth33-auth45.
- auth44 census (release, this tree minus the overlay check):
  - F1 **802/815** (auth32 799, baseline memall_hc20 815). 13 refused, no
    timeouts. Since auth37: drivetrain m001 fixed, nothing newly refused.
  - grid **100/111**.
  - hypercar: see STATE (auth44 rows ran after this was written).
  - monocoque ladder/17 constructs, 6866 faces, volume 628915210.02356
    (as auth35), **25.5 s** (auth35 13.7 s). R3 ~17 s: tonight's interior
    scans. See W8.
- Unit tests `truck-shapeops --lib`: 367 pass, 5 fail. All 5 are pre-existing:
  checks r3_to_r6, contact near_tangential, carrier_bspline transverse, seam
  grade_census, healing step_import.
- Two tests changed deliberately:
  - `a_planar_corner_merges_only_to_rounding`: the legacy no-leaves 1e-3
    merge is now refused by the diameter rule.
  - the pair-check fixture places the edge point at each face's own uv.
- Remaining refusals: corner m003 ×2, corner m015 ×2, drivetrain m015,
  m024, m028, m029, m032, power_unit m012, m013, suspension_rear m000,
  m001.

## Invariants (the target)

- **I-1, one point:** an identity's members lie within the band of each other
  (band = 1e-6 × (1 + max\|x\|), `incidence::SAME_POINT * scale_of`).
- **I-2, one place:** on one face, a name has one uv, and that uv's image is
  its point (seam twins excepted).
- **I-3, one decision:** "is this run that edge" has one predicate, read
  everywhere.
- **I-4, one copy:** every copy of one trace arc carries the same names.
- **I-5, one attachment:** an arc end meets a face side only where the record
  says.

Checks, always counted into every log (`G-WIT`); `LOOK_CHECKS=N` and
`LOOK_TWO_PLACES=N` print examples:

| invariant | witness |
|---|---|
| I-1 | `check.i1_class_over_band` |
| I-2 | `cover.one_name_two_places` |
| I-4 | `check.i4_copies_differ` |
| overlay I-2 | `check.overlay_name_two_places` (auth45) |

Each check has a unit test proving it can fail (`incidence.rs` tests
`check_i1_*`, `check_i2_*`, `check_i4_*`).

## Policy (owner-APPROVED 2026-11-24)

Near-band features: **collapse what is exactly coincident (Certified, 1e-9 ×
scale); preserve Snapped (within band, not exact) as real thin geometry in
every stage.** This is what auth40+ does for foreign runs and interior points,
and what fixed the four grid slivers and m001 together. It implies X5 (R4
handles sub-band strips). Approved by the owner 2026-11-24 late; the
alternative (collapse everything within the band) is rejected.

## The sweep, ranked by the X0 census

Each item changes all deciders of one question.
- **Switch:** each item adds a `LOOK_NO_<ITEM>=1` switch that restores the
  old behaviour, so a regression in the final census can be attributed
  without rebuilding.
- **Commit:** one commit per item.
- **Build and test:** run `cargo check` and the narrow unit tests per item,
  then one release build and one full guard at the end.

### W1. Trace exit matching within the band (Q3) [census: 6/13, uv_far]

- **Sites:** `float_trace.rs::match_exit_seed` (tau_in at 4 sites, ride
  reach); `float_cover.rs::end_identity`; `fallback_end_edge_without_seed`.
- **Change:** an exit names a seed only within the band of the seed's model
  point. Otherwise the end keeps a fresh name at its true position (the
  march point and its uv). Neighbouring arcs meeting at that exit must get
  the same fresh name: key it by (pair, exit point bits) or by the
  edge-face root the exit lies on. Rule C's mistake was renaming copies of
  one ordinal only.
- **Then retire:** rule C (`incidence::table_point_rules` part C) and the
  end-uv sync (`float_cover.rs`, `LOOK_NO_END_UV_SYNC`), once W1 holds.
- **Expect:** drivetrain m024/m028/m029/m032 and corner m015 lose their
  `end_uv_synced_far` and I-2 counts.
- **Risk:** the highest of the sweep. It touches every member's trace, so
  watch timeouts and unmatched-exit retraces.

### W2. One "same point" (Q2, Q4, Q6, Q8) [Finding 1]

- **Sites:** every `SAME_POINT_ACROSS_LEAVES` (absolute 1e-6) in
  `float_cover.rs`, about 30, listed in INCIDENCE_DECISIONS Q2/Q4/Q6/Q8; the
  plane overlay's `SAME_POINT` at `side_is_straight`, `resolve_names`,
  `root`; `PLANAR_SAME_POINT` and the 1e-6 × tau_in free-seed dedup in the
  trace; `identity_table.rs` vertex classes (`root`, absolute
  `SAME_POINT`).
- **Change:** all use the band (scale-relative). Where a site's question is
  already answered by the table (a name's class, a list point), read it
  instead.
- **Then retire:** `unify_coincident_shared_points` (its job becomes the
  table's) and `unify_face_placements` (after W3 holds I-2).
- **Expect:** I-2 counts fall. m028 was not repaired by `unify` only because
  the 1e-6 test rejected its 5e-4..4.4e-3 placements.

### W3. The uv invariant in every pass that moves a point (Q6) [I-2]

- **Sites:** `EdgeLists::apply_renames`, rule A on faces without the
  corner, `join_arc_ends_to_lists`, `unify_coincident_shared_points` (until
  retired).
- **Change:** every 3D move re-projects the uv on that face. A draft helper
  (`incidence::sync_point_uv`, not applied) lives in the session scratchpad
  as `patch_uv_invariant.py`; re-derive it rather than trusting the draft.
- **Expect:** I-2 → 0 from these passes. Combined with W1/W2, the check
  should read 0 on constructing members and on the drivetrain group.

### W4. One run predicate (Q5) [I-3]

- **Sites:** `incidence.rs::drop_border_arcs` (band + `SAMPLE_SAG`),
  `complete_foreign_runs` (exact when the partner owns the edge), the uv
  side tests in `trace_face_arcs` (1e-9 / 1e-6 / **1e-4** uv), and
  `shared_edge_flip` (`ON_STRETCH`).
- **Change:** one `run_is_edge(arc points, curve) -> Grade` used by all of
  them, under the policy above.
- **Expect:** no regressions to the grid slivers. The two `touch_*_flat2`
  grid cases are the open test of the exact branch.

### W5. The plane overlay as a producer (Q4, Q7) [power_unit m012/m013, drivetrain m015]

- **Measure first:** the overlay check from auth45 (`ovl2` column in
  `x0_table.py`) on m012, m013 and m015.
- **Change:** overlay nodes become named points in the table (listed on the
  edges they lie on, by the band). Overlay chords become runs (read by W4).
  `plan.reconcile_endpoint` in `trace_face_arcs` goes.
- **Known cases:**
  - m012: chord vs a marched point 2.4e-5 off the plane.
  - m015: a trace arc ends at overlay node 0x76..1b, which no edge lists,
    leaving a slit on leaf 13 face 15.

### W6. Readers: R4 and R6 (X5, X6) [census: low for the current 13]

- **Sites:** `nclassify.rs:610` (inradius < tau_in), `float_cover.rs`
  sliver area < tau_in², `cover_term.rs` 1e-6 contacts,
  `nassemble.rs:317/414/702` (1e-6, 1e-9, tau_in pairing).
- **Change:** read the record; R6 pairs by name only. The X0 census shows no
  arrangement-local ids or bridges on the refusals, so this is a hazard
  rather than a cause today. Do it last, if at all, in this sweep.

### W7. Retirements (X7)

Once W1-W5 hold, remove:
- rule C;
- the end-uv sync;
- auth37's partner-owns-edge branch (subsumed by W4);
- rule B and the join's interior-point cases (auth38-40), if W1-W3 make them
  inert. Check their witnesses first: `considered.table_rule_b`,
  `incidence.rule_b_interior_graze_left`.

Delete, do not just switch off. The census must hold with them gone.

### W8. Timing [monocoque 25.5 s vs 13.7 s]

- R3 grew from 3.7 to ~17 s.
- **Suspect:** rule B's interior scan (every arc point × every edge of its
  face: 28k-296k grazes per member) and the end-uv sync's projections.
- **Fix:** test uv-on-side first (cheap); project only candidates near a
  side. Re-measure on AC power (battery voids timings).

## Verification (end of sweep)

Steps:
1. `cargo fmt --all -- --check` on the files you touched only.
   **Do not run `cargo fmt --all` unformatted**: it reflows foreign files
   under the newer style (repscan, truck123d tests, carrier_bspline).
2. `cargo check --locked --all-targets`.
3. `CARGO_TARGET_DIR=target/session_fast cargo test --profile quick -p truck-shapeops --lib --locked`:
   only the 5 known failures.
4. `cd loop/scripts/session; X=authNN sh work/guard.sh`: build, ladder/17,
   F1 census, grid, 13 hypercar rows.
5. `python work/x0_table.py sweep_row_authNN`: the invariant table against
   the control.

Commit bar:
- F1 ≥ 802, grid ≥ 100, hypercar ≥ auth44's;
- monocoque constructs with the same faces and volume;
- no new refusal unexplained.

Volumes:
- Still unverified against an exact reference: drivetrain m000/m031/m035/m036,
  sidepod m000/m003 (left and right), hypercar glazing (−2.7e-4), lighting
  (+1.2e-6), body (constructs since auth35, 290014148.7).
- Do not claim them right.

## Tools and traps

- **History:** `LOOK_PROVENANCE=1` with `LOOK_ASSEMBLY_TRACE=1` and
  `LOOK_UNPAIRED_TRACE=1` prints each failing piece's endpoint history. Read
  it before any hypothesis.
- **Counters:** `ran.<rule>` and `considered.<rule>` counters tell "not
  compiled in" from "declined".
- **Dumps:** `LOOK_FACE_ARCS=leaf:face`, `LOOK_FACE_ARCS_FULL=1`,
  `LOOK_FACE_CELLS`, `LOOK_PLACEMENT_TRACE`, `LOOK_SPLIT_TRACE=<hex id>`,
  `LOOK_SEED_ALL`, `LOOK_R4_SIDES=leaf:face`.
- **Builds:** `work/build.sh` stamps a source hash (`sweep_row_X.src`) and
  prints `BUILD CONTAMINATED` if sources change mid-build. Do not edit kernel
  sources while a build compiles.
- **Unit suite:** run it on every build. Tonight it was skipped from auth36
  to auth43, and two tests broke unnoticed.
- **The pairwise check** (`LOOK_PAIR_EDGES`) now reads each face's side.
  `LOOK_PAIR_BY_BAND=1` is the old band version, which over-counts grazes.
- **Data before mechanism:** several hypotheses tonight were wrong
  (corner-union for m015, border-drop for m028, the freeze for 0x59).
  Each was refuted by one cheap trace.
