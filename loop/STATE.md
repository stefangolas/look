# Autobuild loop - STATE

Handoff written 2026-10-12 ~14:30 local. Read this file, then
`loop/ORCHESTRATOR.md`, then `python loop/slot_status.py`. HEAD:
`f5567c77` on integration/kernel-bg. Machinery: cargoq UP; heartbeat
pid 21488 UP; **watchdog + operator runner OFF** (owner instruction -
landings are the main session's job; the heartbeat refills slots
mechanically). Board: **BO-068 RUNNING** (slot 10, dead-code removal,
1 file changed). Prior STATE (through 2026-10-10) archived verbatim in
`loop/STATE_2026-10-10_archive.md` — the LEDGER.jsonl, loop/results/,
and git history carry the per-packet record.

## [main-session 2026-10-11/12] HANDOFF - the construction wave landed; BO-070 (mono ships) is the next dispatch

**THE PROGRAM IS NOW THE BOOLEAN BUILDOUT**
(`docs/BOOLEAN_BUILDOUT_BUILD_SPEC.md` + its spine
`docs/BOOLEAN_BUILDOUT_ASSEMBLY_MAP.md`). The governing §4 outcome
test: the row's emitted mesh differs from every operand, the result
solid passes P1, it tessellates and renders; volume is REPORTED only
and is **never a gate** (owner directive, restated 2026-10-10/11).

### THE OUTCOME (lead with it)

**The full 40-row honest census is banked** (`loop/results/BO-SWEEP-*.json`,
48 min, ceiling 120): 2 constructed (track rods - genuinely, through the
real pipeline), 7 unverified->constructed (the zero-boolean harness fix
is LANDED: door.py `boolean_count` + the driver's
`verified_constructive`), 11 refused (EVERY one mapped to an authored
packet), 20 ceiling (the speed queue; per-row timing histograms banked).
Nothing is unexamined.

**The construction wave LANDED** — 16 packets this program, all with
composed-battery verification:
- BO-010 (honest verdicts: the census stops failing open; the funnel-arm
  demotion retires `deviation_uncertified` from the probe path)
- BO-020 (the contract shim: 5 frozen seam types + 4 manifest edges
  truck123d -> shapeops/topology/geometry/modeling, acyclic, owner-approved)
- BO-030 (the operand stitcher: provenance propagation + vertex/edge
  interning + Face/Shell/Solid assembly; L7 = the first boolean_op call,
  the typed lift refusal as pre-registered)
- BO-040/050 (SEAM-0/1/2: splines enter shapeops' boolean; the split
  adapter - the no-precedent one - landed clean)
- BO-060 (consumer wiring: classify/emit/probes/door-list-subtract;
  LOCAL_GREEN tier, DONE held for the real-pair sweep)
- BO-061 + BO-065 (volume OFF the generation path entirely - tree_facts
  never certifies, facts volume = arithmetic operand-prior bracket; the
  grouped-fuse contract honored; prism conics route through the rational
  fallback)
- BO-062/063/064/080 (the four-way wave: sidepods containment rung 4,
  mirror-of-boolean placement, mixed extraction routing, EC hardening -
  landed after two one-field seam amendments, composed battery PASS)
- BC-077 (coverage frontier) + BO-110 (cover tree + instrumentation).

**BO-068 RUNNING** (dead-code removal wave 1): the reachability probe is
committed as a permanent instrument
(`truck123d/tests/deadcode_probe.rs` - production-roots reachability,
92 unreachable items harvested in `loop/deadcode_probe_output.txt`).
Known families: an entire alternative scheduler, the Construction
identity system (superseded by RootKey/DecisionKey), the facade-report
family, stale telemetry, retired producers, interval orphans. The
two-pass methodology (owner-directed): reachability is the TELL, then
classify SUPERSEDED/BROKEN (remove) vs USEFUL-LATER/HARNESS-ONLY (keep
with `// ISLAND:` markers naming the link).

**A grep-proven island warning (the critical one):**
`stitch_solid_spec`/`boolean_op_stitched`/`record_realized_result` had
ZERO production callers — the emit leg still meshes `boolean.a`.
**BO-070 (authored, READY) is the fix**: the Boolean arm of
`append_node_mesh` stitches both operands, runs `boolean_op_stitched`,
records the realization, tessellates; the `boolean.a` fallback is
DELETED and construction refusals propagate typed. Then the §4 census
of f1/monocoque (120s, 2 runs, stackdump armed) + the render vs
`probe_out/2026-10-09_construction/ref_occ_views.png` — **the
monocoque's first real construction attempt**.

### REALIZATION-FEEDBACK (the owner-tightened frame — BO-072 to author)

Regularized booleans are total over point sets; what isn't closed is
the patch-row representation. Denotation stays total over recipes;
call-by-value realization is the partial certified evaluator; soundness
theorem: success means the result denotes the r-set within recorded τ.
Three tightened obligations: (1) trims are intersection curves, NOT
Bernstein-exact — carried symbolically as (surface A ∩ surface B) with
the numeric curve as witness (default), or the funnel's contract widens
to enclosure-valued trims; (2) closedness of a realized solid is a
topological fact + per-edge consistency certificate; (3) refusal
semantics: BOTH operand refusals are collected (deterministic,
better attribution), not first-wins. The margin ledger is a CHAIN
(each step exact for inputs within τ_i of the previous output) —
backward errors don't pull back to recipe leaves. **Denotationally-
equal rewrites are legal fallbacks when one evaluation order refuses.**
Acceptance test: mono's grouped fuse consumes the cut's realized result
(this is ALSO on mono's critical path — the fuse's base operand is the
cut result; BO-070's §4 run may surface it).

### NEXT ORDERS, IN ORDER

1. **BO-068 lands** (running) → adjudicate + merge per the manual
   landing procedure (below).
2. **BO-070 dispatches** (the heartbeat does it) → the §4 census of
   mono + the render. Its pre-registered outcome table governs
   adjudication; the IB/IC tables in
   `docs/BOOLEAN_BUILDOUT_ASSEMBLY_MAP.md` §7 apply.
3. **BO-071 (the three-way near-tangency probe)** dispatches alongside
   the chain (gates on nothing). Its classification decides the
   details fix: PARAMETRIC -> re-param packet (BO-067 authors
   immediately); GEOMETRIC -> the snap POLICY decision comes to the
   owner (τ certified < local feature size; a narrow wall rim still
   refuses); ENCLOSURE-SLACK -> subdivision/enclosure tightening
   (mechanical, no decision); BY_CONSTRUCTION -> a provenance-shortcut
   arm.
4. **BO-066** (region mode folds, door-side) dispatches when a slot
   frees.
5. **BO-072 (realization-feedback)** authors after BO-070's run —
   the frame above is the spec; mono's fuse-over-cut is the acceptance
   test.
6. Then: the re-census (all 40 rows — the flips + the probe collapse
   should move most of f1), the bd_bridge split wave
   (`docs/BD_BRIDGE_SPLIT_PLAN.md` — fully specced, 9 modules,
   sequenced; BO-068 is its prerequisite), dead-code wave 2,
   hypercar rational flux (sized by the banked histograms).

### THE MANUAL LANDING PROCEDURE (the operator is OFF; the main session lands)

The operator runner's 12-15-min budget cannot fit the merged-HEAD
`cargo check -p truck123d --all-targets` (~32 min). Procedure that
worked three times:
1. `git merge --no-ff packet/<ID>` (the operator pre-verifies the
   worker RESULT + merge cleanliness in its cycles).
2. Detach the scoped checks via WMI (the landing-scripts pattern:
   `Temp/opencode/bo061_065_landing.ps1` — check --all-targets +
   the packet's suite + neighbor pins + fmt, verdict to a file).
3. On PASS: archive `loop/slots/<N>/wt/RESULT.json` ->
   `loop/results/<ID>.json`, append the LEDGER row (with link levels),
   flip the registry row DONE, commit.
4. The heartbeat auto-dispatches dependents.

**Harness traps paid this session (all recorded in the commits):**
- The dispatcher's write-set clash check is PRE-COMMIT-BLIND: it
  over-dispatched four workers onto bd_bridge.rs in one window. Fix
  pending: read live worktree diffs, not committed state.
- The composed battery caught two one-field seam errors (E0063
  placement) + one pin contract (bc075 volume) — all fixed as
  orchestrator amendments. THE BATTERY IS LOAD-BEARING: byte-identity
  landing alone would have shipped a broken composition.
- The door's `tree_src` arg must be ABSOLUTE (the pyd changes CWD
  mid-build; relative paths break imports mid-row).
- rustc OOM-ICEs ("memory allocation failed") on the combined
  two-package --all-targets check at ~4 GB free RAM: split
  per-package + CARGO_BUILD_JOBS=2.
- The repo-root `target/` carries stale/corrupt gnullvm std metadata
  (the LSP stub-error class): ALWAYS pin CARGO_TARGET_DIR to
  `loop/target-shared`.
- cargo clean -p refuses `--profile debug` (reserved; use no flag).
- `opencode.db` was a 32.65 GB whale (old session transcripts) —
  pruned to 0.42 GB via the sqlite reachability prune
  (`Temp/opencode/db_prune.py`); re-prune periodically.

### PENDING OWNER DECISIONS

1. **Snap policy** (waits on BO-071's classification): if
   GEOMETRIC — backward-error snap as a distinct typed outcome
   (exact vs certified-within-τ), τ recorded per decision, τ
   certified < local feature size.
2. **Brakes realization-feedback scope** — folded into BO-072
   (mono's fuse needs it too).

### IN FLIGHT / QUEUE

- RUNNING: BO-068 (slot 10).
- READY (gates met, awaiting slots): BO-070 (mono ships), BO-071
  (tangency probe), BO-066 (region folds; door-side).
- Authored+landed: everything else in the BO series (see LEDGER).
- Unauthored, identified: BO-072 (realization-feedback, frame above),
  the details fix (post-BO-071), hypercar rational flux family
  (BO-100, sized), perf wave 2 (sized), the split wave (specced),
  dead-code wave 2.

### STANDING RULES (do not relearn)

- The 120s cap stands; ceiling is a MEASURED verdict (the speed
  queue), never a reason to raise the cap.
- `unverified` is never reported as `constructed`.
- Volume is reported, never gating; the certified funnel has NO
  generation-path callers (BO-061); end-of-row §4 certification is
  explicit.
- All cargo through the cargoq shim; CARGO_TARGET_DIR =
  loop/target-shared; CARGO_BUILD_JOBS=2 for the battery.
- Never commit to main; every landing carries its merge SHA.
- The five-section experiment discipline + the assembly-map link
  levels (applied by hand until `loop/assembly/check.py` exists —
  still unbuilt; build order item 1 of the ORCHESTRATOR machinery
  section).
- opencode.json/modern toolchain LSP diagnostics remain UNTRUSTED
  (stale rmeta noise); verify from cargo.
