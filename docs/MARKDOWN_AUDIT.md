# Markdown audit — what is live, what is superseded, what is a record

*2026-10-14, HEAD `526af9f8`. Nothing was moved or deleted. The five hazards
in §2 are **fixed** (owner-directed, same day). The archive moves in §5 still
wait for the owner.*

## 0. Method

For every tracked `*.md` outside `vendor/` and `loop/packets/` (258 files,
of which `docs/` holds 180 / ~65k lines), the following were measured:

- the last commit date;
- citations from code and scripts (`*.rs *.py *.ps1 *.toml *.yaml`);
- citations from the authority files (`AGENTS.md`, `README.md`,
  `loop/STATE.md`, `loop/ORCHESTRATOR.md`, the CSG and parsimony specs);
- citations from **non-terminal** packets (READY / BLOCKED / BOOKED /
  SUSPENDED in `loop/PACKETS.jsonl`);
- the doc's own status line.

Classification is by role, not by age. A doc is **live** only when it carries
one of these:

- the current program;
- the product;
- a contract cited by code;
- a non-terminal packet that is actually going to run.

## 1. Summary

| Bucket | Files | Lines | Proposed disposition |
|---|---:|---:|---|
| A. Current program (CSG realization + parsimony) | 8 | 4.8k | keep in `docs/` |
| B. Product (look the renderer) | 6 | 1.8k | keep |
| C. Reference contracts cited by code | 5 | 1.1k | keep; re-verify `BREP_GENERATION_API` |
| D. Theory of record cited by code comments | 15 | 9.5k | keep, move to `docs/theory/` with citation rewrite |
| E. STEP-import track (separate product path) | 2 + 45 | 12.7k | keep, move to `docs/step_import/` |
| F. Was live only through September packets (now DONE/SUSPENDED) | 15 | 6.2k | bannered; archive with G–I |
| G. Superseded: the boolean / admission era (2026-09-08 → 10-12) | 39 | 11.5k | archive |
| H. Superseded: earlier kernel programs (2026-08-16 → 09-08) | 28 | 12.1k | archive |
| I. Point-in-time results and handoffs | 19 | 4.8k | archive |

E counts `docs/defects/` (25 files) and `docs/handoffs/` (20 files)
separately from its two root docs.

**Net:** `docs/` would go from 180 files to about 36 at the root (A–D plus E's two root docs)
plus two subdirectories. About 35k lines (G + H + I) leave the working set
immediately, and another ~6k (F) now that its packets are DONE or SUSPENDED.

**Nothing needs deleting.** An archive move keeps every basename, so a
`git grep <NAME>` from a code comment still lands on the file.

## 2. The hazards — found and fixed (2026-10-14)

1. **`AGENTS.md` named the wrong kernel design** (*"The approved kernel
   design is `docs/CONSTRUCTIVE_GEOMETRY_PLAN.md`"*, a 2026-08-31 doc).
   **Fixed:** it now names `CSG_REALIZATION_BUILD_SPEC` (theory:
   `CONSTRUCTIVE_GEOMETRY_KERNEL_SPEC_V2`), then `KERNEL_PARSIMONY_BUILD_SPEC`,
   and points here for every other doc.

2. **`loop/ORCHESTRATOR.md` routed to retired specs.**
   **Fixed:**
   - "The current program" now names the CSG realization build and lists
     the kernel v2 swarm and the boolean construction/buildout programs as
     finished or superseded.
   - It states that a doc with a Historical banner is a record.
   - It says the later spec names in the file (the generation build spec at
     the QUESTION.md rule, the phase-2 booking) are the instance each rule
     was written against. Both spots are annotated.

   Trimming the file's superseded sections is still open (§4).

3. **The packet registry misreported its own state.** The first pass of this
   audit counted ~90 September rows as READY/BLOCKED and asked whether the
   heartbeat could dispatch one (e.g. `ADM-000-CONTRACT`). **That was
   overstated.**
   - **Already landed:** 69 of those READY rows carry an explicit
     `LANDED <sha>` stamp in their note. `dispatch_ready.landed()` already
     treats them as landed, so they could never dispatch. Each SHA was
     checked against its commit subject; every one is the packet's work.
     `ADM-000-CONTRACT`, for example, landed as `862602f`.
   - **What was wrong:** the status *field* lied. That fooled any reader
     that trusts it, including this audit's first pass and the parsimony
     spec's §4.9.

   **Fixed** (`loop/PACKETS.jsonl`; 117 rows; every other line
   byte-identical; `check_registry.py`: 705 good ids, 0 bad lines):
   - **69** READY rows with a LANDED stamp → `DONE`. The note is appended
     with "status normalized".
   - **1** row (`SEM-PCURVE-MASTER-001-FIX`) whose note already said
     SUPERSEDED → `SUPERSEDED`.
   - **47** unlanded rows that target admission-funnel / `bd_bridge` /
     membership-atlas machinery, which CSG §8.1 deletes or moves to the
     oracle → `SUSPENDED`. The note gives the prior status and "review
     against CSG §8 and parsimony §4.9 before re-arming". This follows the
     2026-10-09 suspension precedent. The rows:
     - BD-SPLIT-1;
     - the LP-GATE / LP-SEED / LP-ORIGIN diagnostic chain (its dependency
       LP-MONO-BUDGET-1 is WITHDRAWN, so it could never run);
     - the 15 LP-CW1/W2/W3 census-construct rows;
     - TOPO-2/4/6, TOPO-LOCAL-D/E/F/M1/M2 and TOPOLOCAL-ACCEPT;
     - TOR-C, MONO-10, RT-1/2, PATCH-HIERARCHY-1, GPU-MEMBERSHIP,
       CORPUS-WAVE-1/2, MEGAPORT-1B and ALL-54-RECENSUS-R2.

   **Deliberately left alone:**
   - the RZ and EVID rows (the current program; STATE keeps EVID READY);
   - BC-090 and SURVEY-SEAM-EVIDENCE (finished in slots, awaiting the
     orchestrator's adjudication);
   - the DEF-* STEP/tessellation defects (product path);
   - RDEF-M4/M5 (parsimony PLANNED);
   - TTC-*-VENDOR (owner-dormant);
   - BG-AUD-FIX-004 (owner-blocked);
   - BG-CK-SPLINE-CENSUS;
   - LP-DIAG-2-STACK-SAMPLER (an evergreen profiler);
   - FLOOR-EMIT-DETERMINISM, BRAKES-LIST-OPERAND-ADMISSION and
     CORPUS-STRAYS (real row bugs the realize census will meet again).

   **After the fix:** a `dispatch_ready.py --dry-run` lists only RZ and EVID
   rows and dispatches nothing. Rows awaiting work (READY/BLOCKED/BOOKED): 161 → 45 (19 READY, 14 BOOKED, 12 BLOCKED); SUSPENDED 7 → 54.

   **Knock-on correction:** parsimony spec §4.9 called `kernel/tracer`,
   `ssi_trace` and `pair_dispatch` (and `torus_section`, `ruled_pair`)
   PLANNED because of "open" packets. All five packets landed. Those modules
   landed and were never wired, so they are REUSE-CANDIDATE. Only
   `tangency/a2` (RDEF-M4) is PLANNED. §4.9 and the PZ-63 / E-table lines
   are corrected in place.

4. **Dangling citations.** **Fixed** by resolution rather than recreation.
   The key below is the target of a sentence in every banner.
   `CERTIFICATE_MAPPING.md` (the one live doc citing a missing file) is
   annotated inline.

   | Cited name | Where it actually is |
   |---|---|
   | `CERTIFIED-KERNEL-PLAN.md` | root of the sibling `truck-fork` repository |
   | `truck-fork/CONSTRUCTIVE-GEOMETRY-BUILD-SPEC.md` | same, `truck-fork` root |
   | `../look-collapsed-boundary/*` (defect records) | the sibling repository `look-collapsed-boundary` (pushed as `stefangolas/look-collapsed-boundary`) |
   | `docs/ABC_BAND_SWEEP.md`, `docs/ABC_CONE_BAND_SWEEP.md`, `docs/RESIDUAL_DIAGNOSTICS.md`, `docs/CODE_NAVIGATION_INDEX.md` | pruned in `8b28449e`; read with `git show 8b28449e^:docs/<name>` |
   | `docs/CERTIFIED_PHASE1_FLOOR.md` | only on branch `packet/BG-CK-P1-FLOOR` (`42617ffc`), never merged |
   | `docs/CERTIFIED_SPLINE_CENSUS.md` | only on branch `packet/BG-CK-SPLINE-CENSUS` (`eadbd164`), never merged |
   | `docs/BREP_SYSTEM.md`, `docs/audits/BREP_{SOLVER,TOPOLOGY,BENCHMARK}_AUDIT.md`, `audits/BREP_SYSTEM_GAPS.md` | never committed (the `8b28449e` message records this); not retained |
   | `RANK_DEFICIENT_THEORY_PLAN.md` | an unpublished draft, retired by `RANK_DEFICIENT_CONTACT_SPEC` (which says so) |
   | `ACCURACY_{BOWTIE_HANDOFF,HANDOFF,PHASE_FINDINGS,TRACKB_FINAL}.md` | pre-repo handoffs named in `handoffs/MERGE_AUDIT.md`; not retained |

5. **Superseded docs opened with live-looking status lines.** **Fixed:** 130
   docs carry a one-paragraph banner directly under their title. The edit
   is insert-only, and no packet anchors on a line of any of them (checked).
   - **"Historical — superseded"** (bucket G, 39): superseded by the CSG
     spec.
   - **"Historical — earlier kernel program"** (bucket H, 28).
   - **"Historical — point-in-time record"** (bucket I, 19; the 17 uncited
     handoffs; `CL-005-STOP-QUESTION`).
   - **"Historical — program landed or suspended"** (12 of bucket F; every
     packet they booked is now DONE or SUSPENDED).
   - **"Theory of record"** (bucket D, 14): the definitions and proofs stay
     authoritative where code cites them; the program framing is
     historical.

   The original status lines are untouched under each banner.

## 3. Bucket contents

### A. Current program — keep

- `CSG_REALIZATION_BUILD_SPEC` — **the active line is its §16 (graded
  realization, 2026-10-27) and the G packets in §16.3**; §16 wins over the
  rest of the spec where they conflict.
- `TRACE_TOPOLOGY_BUILD_SPEC` and `TRACE_TOPOLOGY_THEORY` — current as the
  *coverage* program under CSG §16 (they raise decisions from FloatDecided
  to Certified; they no longer gate construction). Added 2026-10-28; the
  build spec was untracked until 536814ed.
- `CSG_REALIZATION_OWNER_DECISIONS`
- `KERNEL_PARSIMONY_BUILD_SPEC`
- `PARSIMONY_THEORY_QUESTIONS`
- `CONSTRUCTIVE_GEOMETRY_KERNEL_SPEC_V2` (the CSG spec's governing theory)
- `SEMANTIC_PIPELINE_MAP_SPEC`
- `ROUTE_DECISION_RECORD_SPEC`
- `EMISSION_INSPECTION_GUIDE`. Its Part III is a subset of the CSG spec's
  RDR records, so it is a candidate to fold once RZ-12 lands.

### B. Product — keep

- `BENCHMARKS`, `CROSS_PLATFORM_TESTING` and `INSTALLATION` (AGENTS and
  README cite them)
- `REFUSALS` (README, `door.py` and `binding.rs` cite it; it is the door
  schema)
- `DIAGNOSTICS` (evergreen)
- `TT_TIMING_RESULTS` (README cites it for published numbers)
- `images/README`

### C. Reference contracts cited by code — keep

- `CERTIFICATE_MAPPING` (11 code citations; fix its dangling "authority"
  line)
- `PY_BRIDGE_CONTRACT`
- `PY_BRIDGE_COMPAT_SURFACE` (`compat/mod.rs`, `census.py`)
- `OP_CAPABILITY_MATRIX` (`pb_op_matrix.rs`)
- `BREP_GENERATION_API`. It says "post-M2, session 39" and claims to be
  re-derived from the tree. Re-verify it or demote it to bucket H.

### D. Theory of record, cited from Rust comments — keep, regroup

These are cited by `// see X §n` in code that stays (or moves into the
oracle crate). Moving them needs a mechanical citation rewrite. Keeping the
basenames and adding `docs/theory/` to the citation convention is enough.

| Doc | Code citations (where they are) |
|---|---|
| `CONTACT_ATLAS_SPEC` | 19, atlas/* |
| `THEORY_GAPS_ADMISSION_CONTACT` | 11, atlas/* |
| `SOLVER_FAMILY_PLAN` | 8, truck-base bvh/contact |
| `CERTIFIED_LOFT_AND_SHELL_THEORY_SPEC` | 4, construct/* |
| `CERTIFIED_TANGENCY_EXACT_CONTACT_SPEC` | 2 |
| `RANK_DEFICIENT_CONTACT_SPEC` | 3 |
| `CERTIFIED_CONSTRUCTION_CONTRACTS` | 1, loft.rs |
| `TORUS_SECTION_THEORY` | 1, torus_section.rs |
| `TORUS_CONTACT_THEORY` | 1, a test |
| `ADMISSION_WITNESS_REDUCTION_THEORY` | 2 |
| `RI1_CERTIFIED_FLUX_SPEC` | 1, atlas/flux.rs |
| `SEED_BOTTLENECK_THEORY` | 2, bd_bridge |
| `BC_THEORY_NOTES_T1_T9` | 3, bd_bridge, epistemics identity.rs |
| `CL-005-STOP-QUESTION` | 1, a test. This is a stop record, not theory: move it to `loop/results/` and repoint. |
| `FORMAL_SYSTEM_BREP_GENERATION` | the FS axiom base the BC and CSG docs cite |

Where a citing module is deleted by CSG §8.1 (the bd_bridge facts walks), the
doc drops to bucket G when that RZ-51x packet lands. PZ packets that delete
code should carry "re-home or retire the cited doc" as a checklist line.

### E. STEP-import track — keep, regroup

- `MATHEMATICAL_FOUNDATION` (5 code citations) and
  `FORMAL_SYSTEM_STEP_INGESTION`.
- `docs/defects/*` (25 files). These are the defect registry; their IDs are
  in meshalgo and geometry tests and in `defect_regressions.rs`.
- `docs/handoffs/*` (20 files, all 2026-08-12/16). 17 of them have zero
  citations and could go to the archive. `REFINEMENT_AUDIT`,
  `CORRECTNESS_GAP_REGISTER` and `HANDOFF` are cited from
  `src/step.rs`, `examples/face_census.rs` and `formal/*`, so they stay.

This track is the shipping STEP renderer, not the kernel program. The CSG
spec does not supersede it, and it should not be swept up with the kernel
archive.

### F. Was live only through September packets — now bannered

Re-checked after the registry fix (§2.3). The "live packets" were almost all
landed rows whose status field still read READY:

| Doc | Its packets now |
|---|---|
| `CONTACT_FAST_PATH_BUILD_SPEC` | CFP-000…010 all DONE (landed 09-06 → 09-08) |
| `SWEPT_PAIR_ADMISSION_SPEC` | ADM-000/001/002, ADM-SHIM, ADM-L1…L5 all DONE |
| `TOPO_LOCAL_SPEC`, `TOPO_LOCAL_THEORY`, `TOPO_LOCAL_THEORY_M2`, `TOPO_SEED_1_INTEGRATION_MAP` | TOPO-LOCAL-* SUSPENDED 2026-10-14 |
| `TRUCK123D_PY_BRIDGE_SPEC` | PB-009/010/012/013/014 and TTC-EXECUTOR-BINDING all DONE |
| `FSSI_BUILD_SPEC` | FSSI-000/004 DONE |
| `SOLVER_COVERAGE_SPEC` | SOLVER-CHECKER DONE |
| `RECURSIVE_TOPOLOGY_SPEC`, `RECURSIVE_TOPOLOGY_ADDENDUM_A12` | registration scripts; 4 code citations |
| `F1_HYPERCAR_GAP_REGISTER` | FHC-G15 DONE, FHC-G16 SUSPENDED; `door.py` and `refusal_metadata.rs` cite gap IDs |

Those 12 carry the "program landed or suspended" banner. Three docs are not
bannered:

- `SOLVER_COVERAGE_AUDIT` and `SOLVER_COVERAGE_AUDIT.deliberate-gap` are
  regenerated by `loop/solver_coverage/checker.py`, which would overwrite a
  banner. Archive them with the checker or leave them.
- `TTC_BENCHMARK_EXPANSION_PLAN` is an owner-dormant booking (TTC-*-VENDOR
  BLOCKED by owner directive), not a superseded one.

Cross-check against the parsimony spec's §4.9: only RDEF-M4 is a genuinely
open packet there. The tracer, SSI-trace and pair-dispatch packets landed
(§2.3). Nothing else in F has a forward consumer in the CSG or parsimony
specs.

### G. Superseded — the boolean / admission era — archive

These docs are superseded by `CSG_REALIZATION_BUILD_SPEC`. It is "one path
from recorded tree to certified solid; supersedes the multi-route structure
it diagnoses", and its O5 explicitly retires `BD_BRIDGE_SPLIT_PLAN`.

- **Boolean construction and buildout:**
  - `BOOLEAN_CONSTRUCTION_BUILD_SPEC` and `BOOLEAN_CONSTRUCTION_PACKET_SET`
    (one live row: BC-090, whose rational-flux attribution the emission
    review already showed is wrong);
  - `BOOLEAN_BUILDOUT_BUILD_SPEC`, `BOOLEAN_BUILDOUT_ASSEMBLY_MAP` and
    `BOOLEAN_REFUSAL_EPISTEMICS_PLAN`;
  - `BOOLEAN_MACHINERY_THEORY_GAP`, `BC_ROADMAP_THEORY` and
    `BC_THEORY_PROBLEMS`.
- **bd_bridge decomposition:** `BD_BRIDGE_SPLIT_PLAN` and
  `BRIDGE_DECOMPOSITION_SPEC`.
- **Admission funnel:** `LP_ADM_AUDIT`, `LP_ADM_1A_TOPOLOGY_ADDENDUM`
  (LP-ADM-2E is SUSPENDED) and `MEGASTRUCTURE_CONNECTION_SURVEY`.
- **Monocoque closure:** `MONO_CLOSURE_BOOKING`, `MONO_WAVE3_THEORY_BRIEF`,
  `MONO8_THEORY_STATEMENT` and `RATIONAL_PATCH_FLUX_DESIGN`.
- **Row unblocking and coverage:** `F1_HYPERCAR_COMPLETION_BUILD_SPEC`,
  `ROW_UNBLOCKING_ROADMAP`, `COVERAGE_GAPS_NEVERSEEN` and
  `CARRIER_COVERAGE_MATRIX`.
- **Runtime and seed stage:** `CENSUS_RUNTIME_RECOVERY_SPEC`,
  `EXCLUSION_FIRST_BUILD_SPEC`, `SEED_STAGE_THREE_LEVER_SPEC` and
  `SEED_STAGE_LEVER_REUSE_MAP`.
- **Contact atlas, witness reduction and flux:**
  `CERTIFIED_FLUX_CALCULUS_INTEGRATION_MAP`, `WITNESS_REDUCTION_BUILD_SPEC`,
  `CONTACT_ATLAS_BUILD_SPEC`, `CONTACT_ATLAS_ADMISSION_THEORY` and
  `CONTACT_ATLAS_WAVE_MANIFEST`. `CONTACT_ATLAS_SPEC` itself stays in D,
  because the atlas becomes the oracle.
- **Proposals, problem sets and diagnostics:**
  - `PROVENANCE_IDENTITY_THEORY` (a proposal, never adopted) and
    `RECURSIVE_CERTIFIED_GATE_SPEC`;
  - `OPEN_PROBLEMS_CERTIFIED_TOPOLOGY`, `TOPO_SEED_1_PROBLEM_STATEMENTS`,
    `A4S2_EXTERNAL_THEORY_PROBLEMS` and `A4S2_EXTERNAL_THEORY_SOLUTIONS`;
  - `SLOW_SOLVER_DIAGNOSTICS_R4`, `HANG_DIAGNOSIS_MEMBERSHIP_PROFILING` and
    `RDEF_PROOF_OBLIGATIONS`.

**Worth salvaging before archiving.** These hold *proved results* that the
CSG and parsimony work may reuse:

- `A4S2_EXTERNAL_THEORY_SOLUTIONS` (accepted proofs, including the Krawczyk
  item B.5, which is relevant to parsimony TQ15/TQ18);
- `TOPO_LOCAL_THEORY` (T1–T4 proved);
- `ADMISSION_WITNESS_REDUCTION_THEORY`.

A one-page `docs/theory/PROVED_RESULTS_INDEX.md` should list each proved
statement with its file and section. That way the proofs stay findable
without the surrounding program prose.

### H. Superseded — earlier kernel programs — archive

- **Kernel build programs:**
  - `GENERATION_KERNEL_BUILD_SPEC` (3,086 lines; cited by
    `.cargo/config.toml` and ORCHESTRATOR:531; 80 terminal packets);
  - `KERNEL_AUTOBUILD_LOOP` (cited by `Cargo.toml` and `schedule.py`
    comments);
  - `KERNEL_V2_BUILD_SPEC` and `KERNEL_V2_SWARM_BOOKING`;
  - `CONSTRUCTIVE_GEOMETRY_PLAN` (see hazard 1).
- **Certified-kernel phases:**
  - `CERTIFIED_PHASE1_BOOKING`, `CERTIFIED_PHASE2_BOOKING` and
    `CERTIFIED_PHASE2_FLOOR`;
  - `CERTIFIED_INTERLEAVE_BUILD_SPEC` and `CERTIFIED_PREVALENCE` (a
    measurement record cited by `tests/certified_prevalence.rs`; a
    candidate for bucket I).
- **Construction, interaction-engine and tangency programs:**
  - `CERTIFIED_CONSTRUCTION_BUILD_SPEC`;
  - `CERTIFIED_INTERACTION_ENGINE_SPEC`, `CERTIFIED_INTERACTION_ENGINE_BUILD_SPEC`
    and `BIE_BUILD_SPINE`;
  - `CTE_BUILD_SPINE` and `CERTIFIED_TANGENCY_BUILD_SPEC`.
- **Other program plans:** `CARRIER_LIFT_BUILD_SPEC`,
  `BUILD123D_COVERAGE_PLAN`, `TORUS_CONTACT_PROGRAM` and
  `EXCLUDED_SIX_DEMAND_MAP`.
- **Audits:**
  - `AUDIT_MATH_CODE_CORRESPONDENCE` and `AUDIT_SEEDRAY_AVOIDANCE` (DEF-SEEDRAY-C
    READY);
  - `TRUCK_GENERATION_AUDIT`;
  - the four `BREP_*` static audits of 2026-09-08. The parsimony spec
    cites them as history only.
- **Harness doctrine:** `PACKET_ECONOMICS`. Fold any rule still in force
  into ORCHESTRATOR.

For the files cited from build config (`.cargo/config.toml`, `Cargo.toml`),
rewrite those comments in the same commit that moves them.

### I. Point-in-time results and handoffs — archive

These docs are already superseded by later measurements; their numbers are
history:

- **ABC corpus and face recovery:** `ABC_REMAINDER_DIAG`,
  `CIRCLE_PROVENANCE_RESULT` and `WAVE_4A_WINDING_PARITY`. The useful
  lessons are already in memory, for example "never merge the two
  decoders".
- **STEP import:** `ASSEMBLY_PLACEMENT_AUDIT`, `ASSEMBLY_PLACEMENT_FINAL`,
  `FORMULA1_SURFACE_CONVERSION_IMPLEMENTATION_PLAN`,
  `PARAMETER_FRONTIER_A_FINAL` and `STEP_IMPORT_FRONTIER_RESULTS`.
- **Performance and build speed:** `AUTORESEARCH_LOOP_PLAN`,
  `BUILD_SPEEDUP_PLAN`, `BUILD_SPEEDUP_RESULTS` and
  `UNSEEN_MODEL_PERFORMANCE_AUDIT`.
- **text-to-cad corpus:** `TEXT_TO_CAD_INTEGRATION`, `FH_CENSUS`,
  `HYPERCAR_CENSUS`, `TTC_CENSUS_FINAL` and `TT_MODEL_CODEPATH_AUDIT`.
- **Readouts:** `RUNTIME_RECOVERY_REPORT` and
  `EXCLUSION_FIRST_WAVE_END_READOUT`.

## 4. Outside `docs/`

| Where | What | Proposal |
|---|---|---|
| `loop/OPERATOR_LOG.md` | 19.5k lines, last touched 10-11; the operator is OFF | archive |
| `loop/OPERATOR_ESCALATIONS.md` | 6.5k lines | archive |
| `loop/STATE_2026-10-10_archive.md`, `loop/STATE_session70_archive.md` | 4.8k lines, already archives | move under `loop/archive/` |
| `loop/ORCHESTRATOR.md` | 1,224 lines, read every session; parts marked superseded inline | separate edit: cut superseded sections to `loop/archive/ORCHESTRATOR_history.md` |
| `loop/results/*.QUESTION.md` (34) | packet stop records | keep (they are evidence; the ledger points at them) |
| `probe_out/**/*.md` (16) | probe reports | keep with their data |
| `loop/audits/*` (4) | BG-AUDIT-001 etc. | keep (small, cited) |
| `loop/packets/*.md` (677) | 512 DONE, 21 SUPERSEDED, 4 WITHDRAWN | optional: move terminal packets to `loop/packets/done/` if `verify.py` and the dispatcher resolve the path from `PACKETS.jsonl` (to check before doing it) |
| `scratch/*.md` (untracked, 13) | session scratch | the owner's call; not tracked |

## 5. Execution

1. **Authority pointers.** DONE 2026-10-14 (§2.1, §2.2).
2. **Packet grooming.** DONE 2026-10-14 (§2.3). SUSPENDED rather than
   SUPERSEDED: suspension is reversible and makes no claim the audit did not
   verify packet by packet. A row moves to SUPERSEDED when a CSG/PZ packet
   actually absorbs it.
3. **Archive move** (mechanical).
   - `git mv` buckets G, H, I and the uncited handoffs into
     `docs/archive/<bucket>/`, with no content edits.
   - Add a stub `docs/archive/README.md` saying "historical; superseded by
     X; do not cite as current".
   - Rewrite the citing comments in `.cargo/config.toml`, `Cargo.toml`,
     ORCHESTRATOR and the scripts.
   - Check: `git grep` for each moved basename resolves, and
     `cargo check --locked --all-targets` passes (comment-only changes in
     Rust).
4. **Regroup D and E** into `docs/theory/` and `docs/step_import/`, with a
   scripted citation rewrite.
5. **Bucket F** moves with step 3 (its packets are now DONE or SUSPENDED).
6. **`docs/README.md` index.** One line per surviving doc: role, authority,
   and what it supersedes.

Steps 3–6 (not done; they wait for the owner) touch Rust files only in comments, but several of those files are
under `vendor/truck/**`. Under AGENTS.md that needs a packet or an
`IN_SESSION_EDITS` scope, even for comments. If that is not worth it, leave
the vendor citations pointing at the old path and make the archive README
the redirect. A `docs/` path that no longer exists is acceptable, because
the basename still greps.
