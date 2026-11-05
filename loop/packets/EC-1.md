# WORK PACKET EC-1 — a seed owns its uv: identity-keyed, role-aware arc endpoints (the slit fix)

Status: **MERGED** 8cef5a65 (2026-11-05). The monocoque cut constructs. See the ledger row and loop/results/EC-1.json.
derivation in `loop/audits/2026-11-04_slit_causal_report.md`, read §§2–7
first). Owner: "keep it going too with EC-1".

**Compute budget: ≤ 2 h, a hard stop.** Never run the full suite. Run only
the tests named here. Each real monocoque run costs about 5 min (realize) or
15–25 min (dump). Plan for at most 2 realize runs and 1 dump.

```yaml
id: EC-1
class: fix
crates: [truck-shapeops, truck123d]
needs: [EC-0]
links: [R2-contact, R3-split, R4-classify]
target_level: 3
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/float_cover.rs
  - vendor/truck/truck-shapeops/src/boolean/seed_uv.rs
  - vendor/truck/truck-shapeops/src/boolean/mod.rs
  - vendor/truck/truck-shapeops/src/boolean/face_arrangement.rs
  - truck123d/tests/ec1_seed_owned_uv.rs
  - truck123d/tests/rep1_map_and_registry.rs   # orchestrator amendment 2026-11-05: its mono-cut test required a refusal; now covers both outcomes
  - loop/registry/**
  - loop/geomap/f1__monocoque/ec1.json
budget: {turns: 80, ctx_tokens: 280000}
```

House rules:
- Every cargo invocation goes through the queue (`python loop/cargoq/cargoq.py
  ...`). `CARGO_BUILD_JOBS=2`. Run every test with `--profile quick`, never
  the dev default.
- **Do not change `POINT_TOL`.** Raising it is rejected as a fix (report
  Lemma 1).
- `nary.rs` and `nclassify.rs` are over their G9 size cap: do not edit them.
  If `float_cover.rs` would grow past its cap, put the new logic in a new
  module `boolean/seed_uv.rs`.
- A new module (`seed_uv.rs`) carries `#![deny(clippy::unwrap_used)]` (H-1).
- `// H-3` on the same line as any float literal in a test.
- rustfmt changed files only (edition 2024 for `truck123d`).
- Never weaken an assertion. Never update a golden or pinned value. If a test
  that passed at base changes outcome, STOP for that test and report it.
- Dumps go to `loop/geomap/cache/` (git-ignored), never committed.
- RESULT.json at the worktree root, **not committed**. Commit your work.

## What EC-0 established (do not re-test)

- The slits and the R4 refusal are caused by one seed becoming two DCEL
  vertices on cavity faces 140/153 (seed identities …908 and …910).
- The two images: one arc endpoint is the seed's stored partner-face uv
  (`EdgeFaceSeed::uv_other`, from `edge_face_roots`' Newton inversion). The
  other is the marcher's corrected start, which moves that value by about
  1.09e-12, above `POINT_TOL` = 1e-12.
- Arm 1 (`POINT_TOL` = 2e-12) gives 0 duplicates and 0 slits, R4 passes, and
  `realize_tree` on the cut returns Ok.
- Arm 2 unified *every* endpoint of an identity to a stored uv, applied
  after the side snap. It broke the two cross-leaf corner groups (seeds 1/48,
  identity …905; seeds 45/127, identity …949): their incident-face endpoint
  had been snapped bit-exactly onto a chart side, and arm 2 overwrote it
  with `u = 3.2e-16`. R3 then refused (`unpaired_cells` = 6) and slits moved
  to faces 0/924.
- Arm 2's code (`git show 91d6bd79` on branch `packet/EC-0`) is the
  reference for what NOT to do. Read it.

## The fix (specification; derived in the report §6, Lemma 4)

In `trace_face_arcs` (`float_cover.rs`), for each arc endpoint that is a seed
(`arc.start` / `arc.end`) on face `key`:

1. **The endpoint's role on `key`:**
   - **incident:** `key` is one of the seed's edge's incident faces, i.e. in
     `seed.uv_incident`. The seed lies on a chart side of `key`;
   - **partner:** `key` is `(seed.id.other_leaf, seed.id.other_face)`. The
     seed lies in the face's interior.

   Use the seed group's representative (`rep_of`/`members`, as
   `snap_arc_endpoint` does).
2. **One owned uv per (identity, face)**, computed ONCE before the arc loop
   in a table, the same for every arc:
   - **partner role:** the representative seed's `uv_other`;
   - **incident role:** the representative seed's `uv_incident[key]`, then
     `snap_endpoint_to_side` applied to that one value. Unify first, snap
     second, so every arc gets the same bit-exact snapped point.
3. **Every arc endpoint carrying that identity on that face takes the owned
   value.** Neither the marcher's corrected start nor a per-arc snap of a
   per-arc value may reach `build_dcel` for a seed.
4. Interior (non-seed) arc points are unchanged.
5. **The residual check (report §7.3).** For every seed endpoint where the
   arc's own value differed from the owned value, record
   `|S_key(owned) − P_model|` and `|S_key(arc) − P_model|`, where `P_model` is
   the seed's canonical model point. Report the counts:
   - owned value better;
   - arc value better;
   - equal.

   If the arc's own value is better at more than half of the differing
   endpoints, STOP and report: the choice of owned value is a design question
   for the orchestrator.

Add a counter `dup_vertex_ids` to the per-face DCEL build in
`face_arrangement.rs`: the number of identities that occur as more than one
DCEL vertex. Accumulate it process-wide, as `DCEL_CHAINED_TOTAL` does, and
print it on the `G-3C cover:` line. Expect 2 at base and 0 after the fix.
The count must come from the identities the vertices carry, not from uv
distance.

**Representation tags (REP-2 coverage gap, report §8):**
- Tag the owned-uv table and the arc endpoint uv with `@rep` forms that
  name their producers, following REP-1's tag syntax in
  `loop/registry/tags.toml`.
- Rerun `repscan --check` and `--emit-dataflow`, and report whether R2-a
  now inspects the `canonical_points`/`close_points` comparisons, and the
  new `unresolved_operands`.
- R2-b's seed count in `recovered_identities.json` should drop. Report the
  before/after.
- The ratchet counts may only go down. Lower the count files to match.

## Tests (`truck123d/tests/ec1_seed_owned_uv.rs`, plus unit tests in the module)

Synthetic unit tests (fast, in the default suite):
- **U1, the slit shape.** One seed inside a partner face, and two arcs whose
  endpoint uv differ by 1.1e-12 (`// H-3`). After the fix: one DCEL vertex,
  `dup_vertex_ids` = 0, and the face is split into 2 cells. It must fail at
  base: show it, by running it with the fix reverted, and record that in
  RESULT.json.
- **U2, the arm 2 regression.** A corner seed whose incident-face endpoint
  snaps to `u = 0.0`, with a stored `uv_incident` 3.2e-16 off the side. After
  the fix the endpoint is bit-exactly `0.0` on every arc. Show that arm 2's
  rule (unify after the snap, from the stored value) fails this test.
- **U3, a control.** A seed whose arcs already agree bit-exactly: nothing
  changes, bit for bit.

Real-row tests (`#[ignore = "measurement tier: EC-1 real monocoque cut"]`):
- **R1:** `realize_tree` on the monocoque cut (reuse the EC-0 harness's
  `cut_tree()` pattern; it lives on `packet/EC-0`, copy what you need).
  Print `EC1 realize outcome=... ms=...` and the `G-3C cover:` line.
- **R2:** the gm4 cover dump, then GM-4's M3 script
  (`loop/geomap/gm4/m3_*.py`). Record bins A–F and OUT, count and area, in
  `loop/geomap/f1__monocoque/ec1.json`.

## Formal model

- **H1 (the identity invariant):** after the fix, for every face, the map
  from seed identity to DCEL vertex is injective (`dup_vertex_ids` = 0).
  Measured on U1 and on the real cut.
- **H2 (incidence is preserved):** every incident-role endpoint lies
  bit-exactly on its snapped side. U2, and R3 `unpaired_cells` = 0 on the
  real cut.
- **H3 (the row advances):** the monocoque cut gets past R4: `realize_tree`
  returns Ok, or refuses at R5/R6 (record which).
- **H4 (no regressions):** every test that passed at base still passes,
  checked by verify. No row in the `G-3C cover:` line regresses except
  `slits_dropped` 158 → 0 and `dup_vertex_ids` 2 → 0.

## Observables

- **L0:** at base, `dup_vertex_ids`, `slits_dropped`, and the R4 outcome
  (expect 2 / 158 / refuses).
- **L1:** U1–U3, each failing at base as stated.
- **L2:** the real-cut realize outcome, the G-3C line, and R3
  `unpaired_cells`/`foreign_ids`.
- **L3:** the M3 bins after the fix, compared with EC-0 arm 1:

  | bin | arm 1 count | arm 1 area |
  |---|---|---|
  | A | 2948 | 4.95 M |
  | B | 27 | 21.3 k |
  | C | 1061 | 2.15 M (28.96%) |
  | E | 130 | 299 k |
  | F | 0 | 0 |

  Report the bin C area fraction, and the 10 largest bin C fragments: their
  leaf/face and whether they touch a shared edge whose surface-to-surface
  gap exceeds τ (the gm4 dump has the edge gaps). **Do not try to fix bin
  C.** It is the next packet's question.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| H1–H4 hold, realize Ok, bin C ≈ arm 1's (within ±2 points) | the fix is the role-aware form of arm 1; the row constructs | orchestrator: merge; the bin C investigation (CORR-1) is next for this row |
| H1–H4 hold, realize Ok, bin C far from arm 1 | the fix and arm 1 differ elsewhere (arm 1 also merged other points) | report which faces' labels changed; merge if H4 holds |
| H1–H3 hold, realize refuses at R5 or R6 | a further defect downstream; the row still advanced past R4 | report the refusal; merge |
| `dup_vertex_ids` = 0 but R3 `unpaired_cells` > 0 | the role rule misses a case (as in arm 2) | STOP; report the seeds and their roles |
| `dup_vertex_ids` > 0 after the fix | some seed endpoints bypass the owned table | STOP; report which arcs and routes |
| the residual check favours the arc value | the stored inversion is the worse image | STOP; report the residual counts (a design question) |
| a test that passed at base fails | regression | STOP for that test; report it |
| all hypotheses hold, conclusion fails (dups 0, incidence exact, but R4 still refuses at 3992/3994) | EC-0's arm 1 succeeded by merging something other than these seeds | report M4's witness; compare with arm 1's merged pairs |
| a value outside every enumerated class | the map is incomplete | STOP; report |

## Callers (traced 2026-11-04 at 30162887)

- **Link:** R3-split.
- **Production chain:**
  - `realize_tree` at `truck123d/src/realize/mod.rs:93`;
  - → the float cover;
  - → `trace_face_arcs` at
    `vendor/truck/truck-shapeops/src/boolean/float_cover.rs:2026`. Its four
    callers are `float_cover.rs:2645`, `:3317`, `:3700` and `:4127`. The
    fix lives inside the function, so all four are covered;
  - → per-face `build_dcel` at `face_arrangement.rs:1954`, via
    `canonical_points` (`face_arrangement.rs:2259`) and `close_points`
    (`face_arrangement.rs:2482`).
- **Side snap:** `snap_endpoint_to_side` (`float_cover.rs:1940`) and
  `snap_arc_endpoint` (`float_cover.rs:1981`), both called inside
  `trace_face_arcs`.
- **Seed groups:** `seed_identities` (`float_cover.rs:1829`), which returns
  `seed_ids, seed_models, rep_of, members`.

## Anchors (verified 2026-11-04 at the integration head; count exact, `rg -c`)

| file | pattern | expect |
|---|---|---|
| `vendor/truck/truck-shapeops/src/boolean/float_cover.rs` | `fn trace_face_arcs\(` | 1 |
| same | `fn snap_endpoint_to_side\(` | 1 |
| same | `fn snap_arc_endpoint\(` | 1 |
| same | `fn seed_identities\(` | 1 |
| `vendor/truck/truck-shapeops/src/boolean/face_arrangement.rs` | `pub const POINT_TOL: f64 = 1.0e-12;` | 1 |
| same | `fn canonical_points\(` | 1 |

If a count differs, STOP: `ANCHOR_MISMATCH`.

## Done-when

- U1–U3 pass, and each was shown to fail at base or under arm 2's rule.
- R1 has run, with its outcome recorded.
- R2 has run, with the M3 bins and the bin C top 10 recorded.
- H1–H4 recorded, plus the residual check and the REP-2 before/after.
- `cargo check -p truck-shapeops -p truck123d --all-targets --profile quick`
  passes; rustfmt is clean on the changed files.
- RESULT.json written with the table and the outcome row; work committed;
  ≤ 2 h of compute.

## Orchestrator amendments (2026-11-05, recorded)

Verify rejected the worker's commit 7e60a4b9 four times on mechanical grounds,
fixed in-branch by the orchestrator, with no behaviour change:
1. `7199dad2` (V3): redundant `super::super::float_trace` qualifications.
2. `b30b9635` (V3): `entry` API instead of `contains_key`+`insert`; test-only
   lints allowed on seed_uv's test module with a reason.
3. `2521e1fe` (V4 H-3): marker on a test comment quoting 1.1e-12.
4. (V5) `rep1_map_and_registry::the_mono_cut_trace_is_a_prefix_of_the_map`
   began with `Ok(_) => panic!("the mono cut must reach its typed refusal")`,
   so it fails because the fix works. Rewritten to assert the same property
   (the trace is a prefix of the map's link order and every stage before the
   last is ok) for both outcomes. A refusal keeps every prior assertion; a
   construction must run through R6 with the last stage ok. **Flagged for the
   owner's review: an existing test's precondition changed.** The REP-2
   freshness/ratchet failures were the registry going stale; it is
   regenerated with REP-3's linter after merging integration (e4abe87d).
