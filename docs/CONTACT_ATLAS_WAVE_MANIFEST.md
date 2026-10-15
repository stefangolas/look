# Contact Atlas wave manifest

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

The record of record for the Contact Atlas program (build-spec Wave 5,
`CT-500-INTEGRATION`). Every field is re-derived by command, never typed from
memory: the SHAs come from `git log --all --grep=<packet>`, the battery tables
from the acceptance suite at the integrated HEAD, and the anchors from the
tree. No tolerance is introduced here (pre-made judgement 3); a seam
disagreement would be a defect to attribute, not a threshold to widen.

## 1. Integration record

| field | value |
|---|---|
| Wave base SHA | `e4abd2aa458a500ae446523796eefae0ee67efc6` (first parent of the CT-000 landing merge `aa8d6e2`) |
| Final integrated SHA | `ca33835f9e0bc257230ff44c06aa0ccac0594908` (the composed HEAD the battery ran at) |
| Verifier version | `f3a8e833` (last commit touching `loop/verify.py`) |
| Integration amendments | none on any packet branch; the **one-verify amendment** is the program-level integration rule: a packet stays RUNNING until the final battery, and the registry rows carry the `LANDED <sha>` marker only as a bookkeeping record |
| Anchors at dispatch | A1 `grep -cE '\bmod atlas\b' truck123d/src/lib.rs` = **1** (min 1); A2 `grep -cE 'Resolved\|NoPositiveAreaOverlap' truck123d/src/atlas/cosupport.rs` = **9** (min 3) |

## 2. Packet commits and landings

`worker commit` is the packet branch's tip that was merged (the merge's second
parent); `landing merge` is the integration commit (the merge's first parent is
the pre-landing HEAD). All landings were as-delivered.

| Packet | Worker commit | Landing merge |
|---|---|---|
| CT-000-ATLAS-CONTRACT-SHIM | `2f3d82b` | `aa8d6e2` |
| CT-100-SCHEDULER-WRAP | `fbb8997` | `3346eff` |
| CT-101-SELECTOR-SEMANTICS | `146d98f` | `95d3e56` |
| CT-102-FALLBACK-LAWS | `82a4c56` | `6979746` |
| CT-103-DECISION-GATES | `e6d2689` | `9623af2` |
| CT-200-BVH-CORE | `be9d863` | `9b512a8` |
| CT-201-HIERARCHY-CORE | `6b993c5` | `b1a5f92` |
| CT-202-GRAPH-CORE | `072daf1` | `04f971a` |
| CT-203-MEMO-CORE | (satisfied by CT-220's own-volume memo; no separate merge) | — |
| CT-210-INTEGRATE-HIERARCHY | `f87a222` | `15a90d5` |
| CT-220-INTEGRATE-FOLD | `91ed17a` | `cf2d03f` |
| CT-300-COSUPPORT-CORE | `dfccf9b` | `8bb5b46` |
| CT-310-INTEGRATE-COSUPPORT | `d6f2241` | `9809f72` |
| CT-400-TRANSVERSALITY-MARGIN | `f2397f7` | `b6678ca` |
| CT-401A-CHART-INCLUSION | `5097de9` | `5e48458` |
| CT-401B-CHART-EXCLUSION | `31d0ae9` | `1908e87` |
| CT-402A-CHART-COVER | `05297c3` | `00a8e4e` |
| CT-402B-CONTINUATION-CLOSURE | `7e3f693` | `e6907c3` |
| CT-402C-PROJECTION-COVERAGE-JUNCTIONS | `3b7dd53` | `d17f575` |
| CT-403A-DERIVATIVE-ENCLOSURES | `1234101` | `f23db93` |
| CT-403B-APPROXIMANT-REMAINDER | `243dd03` | `c9bbf1e8` |
| CT-403C-TUBE-FLUX-BOUND | `be3e73bb` | `2440818a` |
| CT-403D-TUBE-K3-UPGRADE | `47775c5c` | `1c4ef506` |
| CT-404-ARRANGEMENT | `63c212c` | `dca857a8` |
| CT-405A-RESOLVED-FLUX-POLY | `4e3045b` | `a32b98e` |
| CT-405B-RESOLVED-FLUX-RATIONAL | `4b4219d` | `281caa8` |
| CT-406-ISOLATED-EVENTS | `4e490f6` | `44cf053f` |

The Wave-4 leaves (CT-401B, CT-402B, CT-402C, CT-403A–D, CT-404, CT-405A/B,
CT-406) are deliberately **not registered** in the frozen CT-000
`truck123d/src/atlas/mod.rs`; their suites compile them with `#[path]`, the
CT-202 / CT-400 precedent. The CT-210/220/310 integrations are the only wave
devices that reach the certified boolean funnel (`truck123d/src/bd_bridge.rs`).

## 3. The acceptance battery

`truck123d/tests/atlas_acceptance.rs` runs two batteries at the integrated
HEAD.

### 3.1 Fixture kit (hermetic, run twice; default `cargo test`)

Every row is a construction tree driven through the composed native funnel
(`truck123d.bd_facts`). The second run reproduces the first bit-for-bit
(verdict, volume, both bracket endpoints). The 120 s owner ceiling holds for
every row.

| row | prior verdict | new verdict | runtime | bracket width |
|---|---|---|---|---|
| `atlas_abutting_loft_union` | TYPED-REFUSAL | certified (V = 12) | 1.33 s | 2.665e-14 |
| `atlas_abutting_loft_cut` | TYPED-REFUSAL | certified (V = 8) | 0.06 s | 7.105e-15 |
| `atlas_abutting_loft_intersection` | TYPED-REFUSAL | certified (V = 0) | 0.06 s | 0 |
| `atlas_abutting_rails_fuse` | CEILING | certified (V = 12) | 0.06 s | 1.954e-14 |
| `atlas_two_cluster_fuse` | CEILING | certified (V = 20) | 0.07 s | 6.750e-14 |
| `atlas_nested_union_v5` | GREEN | certified (V = 27) | 7.65 s | 3.553e-14 |
| `atlas_reparameterized_abut` | TYPED-REFUSAL | typed refusal `coincident_support_uncertified` | 0.07 s | — |

The certified rows are the abutting swept-loft class the program claimed to
unlock: the CT-300 oracle certifies the coincident planar interface, Theorem 6
cancels (union/intersection) or retains the A copy (difference), and the
operands' own volumes answer the fold analytically. The V5-net row keeps the
identical CT-220 path (`cosupport_resolved = 0`). The reparameterized row is
still uncertifiable and refuses typed with the pair identity and the sound
bracket (`left_operand=.. left_patch=.. right_operand=.. right_patch=..
bracket=[..]`).

### 3.2 R4 corpus replay (`#[ignore]`d; run with `-- --ignored --nocapture`)

The R4 corpus rows the CT-310 spot check named as the unlock candidates,
driven through `corpus/ttc/door.py --engine truck` at the 120 s owner ceiling.
The replay asserts the discipline (every non-ok exit is a typed refusal; every
green carries well-formed facts) and RECORDS the verdicts; it never widens a
tolerance to flip a row.

| row | prior verdict | new verdict | runtime | carrier |
|---|---|---|---|---|
| `f1/airbox` | TYPED-REFUSAL | TYPED-REFUSAL | 9.8 s | `spline_loft*spline_loft` |
| `f1/beam_wing` | TYPED-REFUSAL | GREEN | 87.0 s | — |
| `f1/details` | TYPED-REFUSAL | TYPED-REFUSAL | 8.1 s | `spline_loft*spline_loft` |
| `f1/drivetrain` | TYPED-REFUSAL | TYPED-REFUSAL | 114.5 s | `spline_loft*spline_loft` |
| `f1/drs_flap` | TYPED-REFUSAL | GREEN | 60.8 s | — |
| `f1/engine_cover` | CEILING | CEILING | > 120 s | — |
| `f1/power_unit` | CEILING | CEILING | > 120 s | — |
| `f1/rear_wing` | TYPED-REFUSAL | CEILING | > 120 s | — |
| `f1/suspension_front` | TYPED-REFUSAL | CEILING | > 120 s | — |
| `f1/suspension_rear` | CEILING | CEILING | > 120 s | — |
| `hypercar/lighting` | CEILING | CEILING | > 120 s | — |
| `hypercar/wheels` | GREEN | TYPED-REFUSAL | 5.6 s | `spline_loft` |

Replay tally at `ca33835f`: **2 GREEN / 6 CEILING / 4 TYPED-REFUSAL** (the
CEILING count is load-sensitive; a lightly loaded run flips some of the
`> 120 s` rows back to GREEN, e.g. `f1/rear_wing` measured GREEN at 30.2 s on
an idle machine).

## 4. Classes that remain

The composed funnel admits the **planar co-support (abutting) interface** — the
CT-300/CT-310 production unlock, exercised by the fixture kit. The real R4
corpus rows do **not** yet flip, and the battery records the two remaining
classes honestly:

1. **`unsupported_envelope` / `non_canonical_carrier` at the swept × swept
   admission.** The F1 `spline_loft*spline_loft` and `spline_loft` rows refuse
   before the co-support oracle is reached: the funnel does not admit a boolean
   between two swept/spline-loft solids end to end (the PB-011C class). This is
   the coverage frontier CT-404/CT-405 (resolved flux over the arrangement) and
   CT-406 (isolated events) are booked to close; at this HEAD those devices are
   landed but not yet wired into the boolean admission, so the class remains.
2. **`CEILING` on the large multi-operand abutting folds** (`f1/power_unit`,
   `f1/suspension_rear`, `f1/engine_cover`, `f1/suspension_front`,
   `hypercar/lighting`). The co-support shortcut resolves the abutting pairs it
   can parse, but the compound folds still exceed the 120 s owner ceiling on
   this hardware. `docs/SLOW_SOLVER_DIAGNOSTICS_R4.md` books the faster solver;
   the ceiling is not widened here.

The fixture kit is the program's own evidence that the composition works; the
corpus replay is the program's own evidence that the remaining coverage and
speed classes are named, not hidden.
