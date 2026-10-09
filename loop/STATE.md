# Autobuild loop - STATE

Handoff written 2026-10-09 ~00:30 local (session 71 close, the
audit-and-recovery session). Read this file, then
`loop/ORCHESTRATOR.md`, then `python loop/slot_status.py`. HEAD:
`156e8d20` on integration/kernel-bg. Machinery: cargoq UP, heartbeat
UP. Board: ALL SLOTS FREE. IN FLIGHT (detached, WMI): the DECISIVE
ARMED CENSUS attempt 2 (pid 42472, `loop/census_decisive2.ps1`) —
mono DONE (filed), EC DONE (filed) — both adjudicated below; the
census driver may still be finishing its second determinism runs.

**READ THE OUTCOME block below first, then the owner-review block.**
Everything after them is history and diagnostics.

## [operator 2026-10-09T06:55Z] — cycle status (measured)

Board: heartbeat **1** (pid 6840; a "2" count is the query command line itself
matching `dispatch_heartbeat`, not a second process), watchdog 2 (pids
32276/29424; lock 29424 — advisory duplicate, not killed per charter), cargoq UP
(`/ping` ok: queued 0, running true), disk **10.8 GB free (BELOW the 15 GB
floor; roughly flat this cycle, not falling — the BC-040 build has stopped
growing it; carried escalation)**, RAM 4.1 GB free (above the 3 GB floor; the
dispatch 101/0xc0000409 RAM-zone signature still applies). HEAD `4a314020` on
integration/kernel-bg (unchanged). Slots: 3 WAITING_CARGO/RUNNING (**BC-040**,
pid 43208, alive), 0/1/10/2/5/6 FINISHED, 4 DEAD, 7/8/9 IDLE. Landed this
cycle: **NONE** (third consecutive).

- LANDED this cycle: **NONE.** No FINISHED slot held a landable DONE result.
  The BC shims landed last cycle (BC-SHIM-1 3cbcb728, BC-SHIM-2 e0be5a3c). The
  only DONE-class FINISHED residues are duplicates/old-program: **BC-SHIM-1**
  (slot 0) is the heartbeat's redundant re-dispatch of the already-landed
  packet (worker commit bf50b736 = base 3cbcb728 + a duplicate
  `loop/results/BC-SHIM-1.json`; not an ancestor of HEAD, not landed — benign,
  self-correcting race residue); LP-AUDIT-DOOR-1 (slot 6) already LANDED;
  LP-AUDIT-LIFT-1 (slot 5) is a survey (survey_filed, not a landing).
- ESCALATED — do NOT land (shim/seam owner decisions, see OPERATOR_ESCALATIONS):
  **BC-020** (slot 10) RESULT **SPEC_GAP** — recognition must admit
  `BSplineSurface`, but the concrete spline face carrier was never frozen in
  BC-SHIM-1; adding a `CanonicalSurface` arm is an exhaustive-match ripple into
  files outside write_allow (truck-evidence contact/{mod,implicit2d,instrument},
  plus certified/modeling/shapeops). **BC-030** (slot 2) RESULT **SPEC_GAP** —
  the frozen `SplineSsiEntry` seam is spline×analytic and returns a single root,
  so it cannot express BC-030's spline×spline tracer backend nor consume the
  `crossing_pair` (two-spline) fixture. Both stopped BEFORE any code change
  (FSSI-000-CONTRACT precedent); their claims stay held against duplicate
  re-dispatch until re-authored.
- UNBLOCKED: **none.** Slots 4/7/8/9 are terminal old-program residues
  (TOPO-A12-ROLLE SUPERSEDED - its orphan pid 27412 survived the watchdog's
  kill_tree at 02:25:29 but is now gone; LP-FLUX-CAND-1 / LP-L3-SIGN-TEST DONE;
  LP-MONO-BUDGET-1 WITHDRAWN, restart budget exhausted) — redispatch would
  re-run superseded or already merged work. Slot 3 (BC-040) is alive.
- Registry hygiene: no BLOCKED→READY flip executed. In the BC wave BC-020/030/040
  are already READY; 21 old-program BLOCKED rows now have DONE needs
  (LP-ADM-2N2R2-TIGHTENING / LP-M2-TANGENCY-ARM landed) but stay deliberately
  parked - reactivating the old program is a human call, not an operator flip.
  **BC-010** still fails `gen_packet --check` A5
  (`grep -cE 'LOOK_NEVER_REFUSE' loop/scripts/census_row_driver.py`: floor 1,
  tree 0) — a semantic re-scope (re-point A5 to `corpus/ttc/door.py`, expect 2,
  and add it to read_allow), carried and human-gated.
- DISPATCH: `dispatch_ready --max-workers=4` → **dispatched 0.** BC-040 is
  already claimed/running; BC-010 is refused by the dispatcher's own anchor
  gate; BC-020/030 claims are held by their pending RESULTs; the rest of the
  READY board is the suspended old program. No warm-build failures to clean.
- Carried (semantic, unchanged): **LP-ADM-2E-WITNESSES-REGION-FLUX** (slot 1)
  RESULT `done` but 226+ commits behind integration HEAD and never compiled —
  suspended-program artifact, human ruling required; the anchor-failers
  (FHC-G16, LP-PAR-2, LP-GATE-S1, RG-23, RG-9, CORPUS-WAVE-3); and the 45
  BLOCKED old-program rows (deliberately not flipped).

## OUTCOME — f1/monocoque (this block is always first)

**Outcome check at HEAD `6bc36567` (2026-10-09): CANNOT RUN — the
kernel does not construct boolean geometry.** Verified by code read AND by
render (observation session 72): OCC reproduces the mono reference
bit-identically (volume 634,804,090.918, 6,971 tris); the kernel constructs
and renders the skin operand alone (365,568 tris, volume 738.8e6 vs OCC
736.2e6, 0.37%) — a smooth closed skin, no cockpit opening, no rim, no
bosses. Artifacts: `probe_out/2026-10-09_construction/{ref_occ_views.png,
kernel_skin_views.png, monocoque_truck.json, skin_operand_truck_head.json}`.
The kernel's would-be boolean output IS that skin.
- `bd_bridge.rs` `top_volume_bracket_uncached`: a Swept x Swept boolean goes
  to `admit_swept_pair`, which returns only a volume certificate.
- `dispatch_boolean` only classifies the carrier pair.
- `append_node_mesh` / `append_node_mesh_cached`: "A routed boolean row's
  mesh is its base operand's mesh".
- `truck123d` has no shapeops dependency.

Even with every refusal cleared, today's door would emit the uncut skin.

**Picture vs last session:** DONE (session 72). Both images exist under
`probe_out/2026-10-09_construction/`; the picture confirms the code read.

**Outcome gap list (draft, to be confirmed by the first session's
observation):**
1. **Boolean result construction.** Trim each operand's faces along the
   traced intersection curves, classify the kept and discarded pieces,
   assemble the shell, emit its mesh. Blocks every cut and fuse in the row.
   Not built.
2. **Intersection curves for every contact.** Substrate EXISTS (CENSUS-
   DECISIVE2: 233 candidate pairs, 123 with certified seeds, 534 projected
   traces, 14 closed loops, 1,068 fragments, 656 stitched components).
   36 pairs are seed-refused, 2 projection-refused. Curve-end
   classification is wrong on the production path (S1, owner-review
   block). Fitness *for trimming* has never been tested.
3. **Row composition** (mirror, group, the remaining fuse operations in
   `mono_tub`/`mono_halo`): status unknown. List the operations first.

**Next actions (outcome-linked, in order):**
0. **LAUNCHED 2026-10-09 ~01:05 local (session 72, owner-directed).**
   The packet set is dispatching: **BC-SHIM-1 (slot 0) and BC-SHIM-2
   (slot 10) RUNNING** at base d231fbe2; wave-1 packets
   (BC-010/020/030/040) authored, registered with needs edges, dispatch
   when the shims land (BC-030/BC-040 serialize on bd_bridge.rs). The
   in-session exception is RETIRED (owner launch authorization); the six
   old READY rows are SUSPENDED. Operator runner + heartbeat + watchdog
   relaunched (pids 23568 / 6840 / 32276); AWAY_MODE armed with the
   overnight context and the taken decisions D4 (0.1 mm budgets) / D5
   (default policy) / D7 (PROVISIONAL: FloatDecided permitted →
   `constructed_with_notes`, revisit at I2) / D6 (outcome test = spec
   §4 five clauses). Morning session: adjudicate shim RESULTs, run I1's
   capability probe after wave-1 lands, recalibrate BC-050/BC-060 from
   the probe, measure the η distribution against D4 at I2.
1. ~~Confirm the gap by looking.~~ DONE (session 72): both renders
   exist under `probe_out/2026-10-09_construction/`; the picture
   confirms the code read.
2. **Owner confirms Article I's outcome test** if it needs any wording change.
   The owner has already stated precision is out of scope, so this is a
   quick confirmation, not a blocker for step 3's experiment design.
3. **First build experiment (spec step S3/S4, in-session, experiment
   observables):** one real skin/cavity patch pair from the 123
   seed-certified pairs. Trim both faces along their traced curve in plain
   floating point, emit the piece, render it. The pre-registered outcomes
   are about whether the curves are fit for trimming: closed or reaching
   the edges, accurate, consistent between the two operands. Fixture: dump
   the pair from the real row. (S4 also folds in the S1 certified-box edge
   fix — without it, "fit for trimming" is unmeasurable: 0 closed / 302
   open is the point-test artifact.)
4. Scale from that result. Gap list item 1 grows into the full cut; item 2's
   36 refused pairs get work only if the render shows they matter.

**Working mode (owner, 2026-10-09):** `loop/IN_SESSION_EDITS` is ACTIVE.
- **Program:** boolean construction for monocoque and engine cover —
  **the governing spine document is now
  `docs/BOOLEAN_CONSTRUCTION_BUILD_SPEC.md`** (S0–S9 critical path, the
  construction predicate, contracts C1–C4, merge bar, manifest; written
  session 72 at the owner's direction; the overarching goal is to SHIP the
  two rows). The epistemics plan remains as diagnosis + S9 backlog.
  (`docs/BOOLEAN_REFUSAL_EPISTEMICS_PLAN.md` header updated to point at
  the spec.)
- **Branch:** `session/boolean-construction`.
- **Scope:** truck123d, door.py, census_row_driver, and the shapeops,
  modeling, geometry, evidence and meshalgo crates.
- **Rules:** AGENTS.md § "In-session kernel edits".
- **Loop effect:** the dispatcher holds overlapping packets, and the operator
  does not touch the branch.
- **Operational traps paid (session 72):** session door runs must stage the
  fresh pyd on `PYTHONPATH` (the stdlib dir holds a stale Sep-16 pyd that
  wins over `PATH` prepends); the flux producer + `LOOK_FLUX_DUMP` need
  `LOOK_CURVE_FLUX=1` beyond `LOOK_TRACE=1`; `look.exe` builds to
  `loop\target-shared\quick\look.exe` via `cargo qbuild` (~33 min cold).

Minimal path for the two rows (plan §5, trimmed to what they need):
1. Volume becomes reported (not gating), and the census fails if a boolean's
   output equals an operand.
2. Phases 4–7.
3. Chained booleans (both rows chain; the door refuses depth > 1 today).
4. Whatever extra carriers the fuses need, added as refusals name them.

**Suspended (no outcome link):** the gauge-rotation
probe, covered-once dedup, the P3b certified-length rework, and the curve-flux
fold program. They serve the volume certificate, which is not part of the
outcome. Each may be re-proposed only with an outcome link.

## [owner-review 2026-10-09] COURSE CORRECTION — the gap ledger, three corrections, gated next actions

*(Written before the OUTCOME block. Its bracket ledger is now a DIAGNOSTIC,
not the scoreboard. Its next actions are SUPERSEDED by the OUTCOME block above
wherever they conflict. Its corrections and harness proposals stand.)*

### THE GAP LEDGER (diagnostic only)

| row | bracket | target | gap | Δ since 2026-10-05 |
|---|---|---|---|---|
| f1/monocoque | 1.26456470207929611e6 | 4.01382308343058248e4 | 31.5x | **0** (bit-identical; frozen 12,218, cells 29,874) |
| f1/engine_cover | 7.60657995561355352e6 | (see diag) | — | **0** (bit-identical; frozen 25,565, cells 181,885) |

About ten ACCEPTED packets landed between BUDGET-READ-1 (2026-10-05) and
CENSUS-DECISIVE2 (2026-10-09). None moved either row's bracket by one bit.
That is the fact this program has to start from.

What the monocoque width looks like (CENSUS-DECISIVE2 `frozen_width_diag`,
`solver_budget_diag`):
- The widths sum exactly to the bracket (1,264,564.70), so the ledger is
  additive and complete.
- **The width is spread out.** The 16 widest tasks (8 mirror pairs:
  1261/1548 29.7k, 1303/1508 28.9k, 2976/3172 27.1k, 1291/1496 24.5k, …) hold
  only about 31% of it. Each single pair is already about 1.5x the entire
  target. Constructing needs about 97% of the width removed, so a fix that
  covers a subset of tasks cannot flip the row.
- **The uncertainty is membership, not precision.** Every worst cell reads
  `lo = -w, hi = 0` exactly: the cell either counts fully or not at all.
- **The worst cells stack along the v = 0 patch edge**, in adjacent v-rows
  (v ∈ [0, 0.0625]). That is not yet explained. Render it before
  theorizing (ORCHESTRATOR rule 8).

### CORRECTIONS TO THE SESSION-71 ENTRY (each verified against source/data)

1. **S1 is NOT fixed on the production path.** The certified-box
   edge test exists only in `atlas/curve_flux.rs`
   `curve_flux_component_facts`, which has **no production caller**. The
   producer that builds `PairFluxComponent` (bd_bridge.rs, the
   `let edge_terminal = !component.closed && component.nodes.iter().any(…)`
   block) still uses the 1e-12 POINT test. That block feeds `region_side`
   (the u=1 edge term) and condition 3. Real-data symptom: the
   1,834-record mono dump (`probe_out/flux_dump_decisive/flux_dump.txt`)
   totals **edge_terminal = 0, interior_open = 3,770, closed = 150**. An
   intersection curve of two patches cannot end in the interior of both
   except at degenerate points, so "a genuinely open curve, correctly
   typed" is almost certainly a misclassification.
   **[CORRECTED session 72: that dump file is POLLUTED —
   `census_decisive2.ps1` pointed BOTH rows (mono, engine_cover, ×2 runs
   each) at ONE append-mode file. True mono at HEAD (fresh pyd,
   LOOK_CURVE_FLUX=1): 159 unique pairs (= 123 seed-certified + 36
   seed-refused), 0 closed, 0 edge_terminal, 302 interior_open, 41 pairs
   panel-refused (`krawczyk_open`). EC is 759 pairs. The 918/150 figures
   above are mono+EC mixed. Dump:
   `probe_out/2026-10-09_construction/flux_dump_head3.txt`.]**
2. **"Fully attributed" counts tasks, not width.** The verdict table
   (no_candidates 3,484 / cond1 114 / overlapping 42 / empty 20 / open
   2+2) has never been joined to frozen width. No artifact says how much
   of the 1.26e6 sits on the 156 cond1+overlap tasks. The claim that the
   gauge probe plus dedup is "the path to constructing" has no headroom
   number. It is a hypothesis, not a measured plan. It is also not "zero new
   theory": the roadmap sizes covered-once/arrangement at 2–3 packets plus a
   lemma.
3. **Instrument defects found in the decisive runs:**
   - The TIMERS-1 frozen-width log2 histogram puts all 12,218 cells in
     bucket 0, though cell widths range from about 1 to 300. The bucketing
     is broken. Per ORCHESTRATOR rule 3, a degenerate instrument has
     failed.
   - Decisive-1's expected read `fold_leaves` is the T3 topology-fold
     counter (`atlas/characteristic.rs`), not curve-flux installs.
   - Task ids (a_kept-then-b_kept order) cannot be joined to the dump's
     (a, b) patch indices from census output alone. The join needs a
     task→patch map in the diag.
   - The 66s vs 531s wall difference is mostly machine state (the same
     HEAD did 52s on the second run). Do not credit S2 with it.

### NEXT ACTIONS — REPLACES the session-71 list's order (items there are now hypotheses)

0. **The gap-ledger probe (observation, read-only on the kernel, survey or
   orchestrator):** on HEAD, emit for monocoque (and EC):
   - every frozen cell (task, patch side+index, u, v, width);
   - each task's install verdict;
   - for cond3/open components, the terminal slabs' certified boxes.

   Deliver:
   - (a) width by install verdict, summing to 1,264,564.70. This is the
     **headroom number** for the gauge probe and for dedup.
   - (b) width on tasks with **no contact candidates**. Any width there is
     out of curve-flux's reach entirely.
   - (c) a render of frozen cells on the monocoque patches.
   - (d) the widest mirror pairs dumped as **real-task cargo fixtures**
     (ORCHESTRATOR rule 7).
1. **Wire the S1 certified-box test into the production producer**, as a
   packet in the new five-section format. L-chain observable: dump
   edge_terminal count. Pre-registered: (i) edge_terminal rises to most of
   the 3,770 → the classification was the artifact, re-read cond3 and
   overlap; (ii) it stays near 0 → real traces stop short of patch edges.
   That is a tracer and exit-seal finding: check `straddle_after_budget`
   exits and terminal-slab boxes.
2. **Only then:** the gauge-rotation probe and/or covered-once dedup, each
   with a claim in width units taken from 0(a), and a packet budget
   (proposed: curve-flux line gets 3 packets to first Δbracket > 0, then
   mandatory re-diagnosis).
3. Fix the frozen-width histogram bucketing and add the task→patch map to
   the diag. Small; fold it into item 0 or 1.

### HARNESS PROPOSALS (owner-review; none built yet — each is small)

1. **land_packet / ledger flip refuses unless the packet SHA is an ancestor of
   integration HEAD.** This makes the missed-merge class mechanically
   impossible instead of a rule to remember.
2. **census_row_driver preflight.** Two checks:
   - `--expect-packets <sha…>`: ancestor check, refuse if any is missing.
   - `--expect-diag <name…>`: after the run, exit nonzero if any named diag
     line is absent.

   Also record free RAM and whether Chrome is running next to every wall
   time, so wall numbers stop needing archaeology.
3. **A standing gap-ledger emitter.** One diag line per run, stable schema:
   gap, target, width by cause class, width by install verdict, task→patch
   map, summing exactly. Prefer it over a new ad-hoc `*_diag` per packet;
   bd_bridge.rs already carries about 60 diag line types. Retire per-packet
   diags when their hypothesis is settled.
4. **Ledger effect fields.** Each LEDGER row for a row-targeted packet
   records `predicted_delta` and `observed_delta` in gap units, plus
   `broken_link`. The ledger has about 480 ACCEPTED and 3 REJECTED; it
   records contract compliance, so make it record effect too.
5. **The skipped-commit class (6 occurrences)**: commit for the worker in
   run_packet post-flight, as this session already proposed.
6. **Correctness censuses on the `quick` profile** after one A/B run
   confirming bit-identical brackets and counters against release. Release
   stays the only source of timing numbers (AGENTS.md). This cuts the
   ~645s release build out of every observation.
7. **Real-task fixture dump** (`LOOK_TASK_DUMP=<task ids>` writes serialized
   patch pairs plus the expected per-cell outcome). This removes "workers
   cannot run real rows" as a constraint.

### OPEN QUESTION FOR THE OWNER (blocks nothing above, matters for the plan)

The green-row predicate (Annex C, `docs/MONO_CLOSURE_BOOKING.md`) makes a
certified volume bracket of width ≤ target a construction gate. That came
from the owner's words "The certification stamp is not useful", read as
"the kernel's own certificates are the certification". Monocoque's refusal
is `deviation_uncertified` at admission. The boolean is refused because the
volume bracket did not converge, not because the solid could not be built.
Confirm that a certified volume bracket is a requirement for "constructs".
If it is not, a large part of this program is optional.

## [main-session 2026-10-09] session 71 — the audit wave found four wrong-number classes, the soundness+prerequisite program landed, the missed-merge recovery, and the fold's zero-install is now FULLY ATTRIBUTED (mono: 114 gauge-cascade + 42 overlap; EC: 206 + 154)

### THE SESSION IN ONE PARAGRAPH

Four consecutive "one more packet" rounds (WIRE-1 → BRIDGE-1 →
SEPARATED-RECORDS-1, plus the near-miss edge-terminal guess) each
landed green synthetic fixtures while both real rows stayed
bit-identical to disarmed. The owner called it and directed a full
correctness audit (math + code). Six surveys + a theorem
correspondence audit ran; they found FOUR classes that would have
folded WRONG NUMBERS (K2 missing edge terms, O1 quantity/sign
mismatch, A4 uncertified sup|g|, L6 uncertified closure) plus
doc-drift (including two errors in the orchestrator's own §13 lemma
— the math survived, the prose didn't). The audit-licensed fix
program landed: SOUNDNESS-1 (typed refusals), TRIM-1 core,
CLOSURE-1, TIMERS-1, WIRE-2 (the wiring completion). The decisive
armed census then ran WITH observability and produced the first
honest numeric attribution: the fold installs zero leaves because of
exactly two named blockers — the 36 gauge-regime pairs cascading into
cond1_blocked (mono 114 / EC 206) and the conservative covered-once
refusals (mono 42 / EC 154). Both are scoped packets (~half a day
each). The zero-install era is over: every task is classified and
counted.

### WHY MONOCOQUE DID NOT UNBLOCK IN THIS SESSION (the honest answer)

The original wiring was wrong in layers: condition-1 None semantics
(fixed, SEPARATED-RECORDS-1), the 1e-12 point test vs certified boxes
(S1, fixed in TRIM-1/WIRE-2 — **[CORRECTED by owner-review: fixed only in
the unused helper; the production producer still uses the point test]**), closed-only refusing everything
(by design, SOUNDNESS-1), then the four wrong-number classes (fixed
by WIRE-2/CLOSURE-1). What remained at session end is NOT wiring:
114/206 tasks are blocked by genuinely uncertified pairs (gauge
regime) and 42/154 by the conservative covered-once rule. The fixes
are the roadmap's next two packets, both scoped in
`docs/ROW_UNBLOCKING_ROADMAP.md` cluster 1.

### THE AUDIT WAVE (all ACCEPTED, all filed in loop/results/)

- **LP-FLUX-THEOREM-AUDIT-1** (K1-K7, 22 verdicts, validate_survey
  22/0): K2 MISMATCH — the u=1 domain-edge term is MISSING from the
  line integral and the eligibility rule admitted exactly that class
  (every edge-terminal fold would be a plausible-width WRONG NUMBER).
  K1-orientation (sign(u0+v0), oriented_area never consumed), K3-L
  (float length bound, Lebesgue constant unguarded), K5 ("exact in
  DD" overstated), K6 (no dedup/covered-once), K7 (no edge-terminal
  fixture) all MISMATCH. Green: the Green identity, the strip
  majorization, the Krawczyk test, the split-then-certify ladder.
- **LP-AUDIT-DDLEMMA-1**: the §13 lemma SURVIVES independent
  re-derivation. Two DOC errors found — both the orchestrator's:
  eps is 2^-52 (f64::EPSILON) not 2^-53 (the code was MORE
  conservative), and the RESTRICT_ETA citation was bogus (a
  geometric margin constant, not an fma discipline). Doc corrected
  in-tree.
- **LP-AUDIT-ATOMS-1**: A4 the sup|g| bound is neither rigorous nor
  whole-strip and the Stokes swap consumes it (bracket widths can be
  UNDER-reported); A2 the ENV-SPLINE-1 decomposition is chord-clamped
  interpolation NOT exact knot insertion (the landing knew — its
  falsifier fixture exists — but the EXACT claim was wrong); A1 f64
  integration without outward rounding; A5 flux_poly is an
  unregistered dead leaf for this chain.
- **LP-AUDIT-LIFT-1**: L1 GREEN (Slab.certified IS the true
  K(X)∩X certificate — the lift transports real certificates); L6
  MISMATCH (closed is a 0.05-margin float heuristic, not a
  certificate); L5 confirms K6 double-counting; L4 orientation on
  float anchors, never consumed, non_injective unread.
- **LP-AUDIT-DOOR-1**: O1 MISMATCH (THE QUANTITY BUG): the scheduler
  integrates ORIENTED VOLUME FLUX
  (density_interval.scale(p.orientation)) while the leaf integrated
  constant-1 parameter area — a folded leaf would have been a
  different quantity entirely. O2/O3/O5 green.
- **LP-FLUX-INSTALL-AUDIT-1**: S1 CONFIRMED with a real-trace
  fixture (the 1e-12 point test vs certified boxes spanning [0,2u]);
  S2 CONFIRMED (the armed census re-run = the +12.7s/+137s
  overhead); per-task verdicts + component census + LOOK_FLUX_DUMP
  landed.

### THE LANDINGS (all ACCEPTED, rows DONE)

- **LP-FLUX-SOUNDNESS-1** (53973a68 → d00a200c): closed-only
  eligibility, orientation CONSUMED (zero/mismatch refuses),
  single-component-per-pair (OverlappingComponents), degree-8
  Lebesgue guard, doc honesty, theory §14. lp_flux_soundness1 93-0.
- **LP-FLUX-TRIM-1** (e65bee93 → 305659ab, ACCEPTED_PARTIAL): the
  implementable core — density_integrand_from_net + exactness
  fixture, the certified length bound IMPLEMENTED BUT DEFERRED (real
  finding: the monomial L1 interval form widens brackets past the
  volume budget), the theory §15. P1-wiring/P2/P5/S2 deferred to
  WIRE-2 on a spec conflict (see traps). lp_flux_trim1 95-0.
- **LP-FLUX-CLOSURE-1** (7abec6da → 0c175c07): the certified closure
  criterion — ClosedCertified (K(X_end)∩K(X_0) outward-rounded, the
  §16 corollary) vs ClosedHeuristic (the old margin heuristic,
  retained for scheduling semantics); the lift consumes only
  Certified. lp_flux_closure1 92-0.
- **LP-SCHED-TIMERS-1** (2e24eb19 → ab3237b3): real serial-stage
  timers (stage_membership/emit were WHOLE-RUN WRAPPERS — trap 12),
  phase_wall_diag on every exit path incl. ceiling-kill tails, the
  frozen-width log2 histogram + per-task width top-K. lp_sched_timers1
  91-0.
- **LP-FLUX-WIRE-2** (6e266bfe, attempt 2) → merged: P1 the density
  Integrand feeds curve_flux_integral from the producer (O1 fixed),
  P2 region_side certified probes + the u=1 edge term + condition-3
  re-expansion (K2 fixed), P5 covered-once via certified 4-D
  footprints (K6/L5 fixed), S2 census reuse, and the FIVE mandated
  suites updated to the new contract (in write allow this time).
  lp_wire2 95-0, all six neighbors green.
- **LP-FLUX-INSTALL-AUDIT-1 RECOVERY** (900c6f11 merged BY HASH →
  f8dee0ae; suite fixes a03c3276): the dump hook + verdict counters +
  component census + refusal-path diag. See the trap below — this
  merge was MISSED and the branch orphaned.

### THE DECISIVE CENSUS NUMBERS (both rows filed, loop/results/)

- **mono** (CENSUS-DECISIVE2-MONOCOQUE.json): refused, wall 66.2s
  (the fastest ever — S2 reuse + no wasted panels; census-8 was
  79.2s). Install attribution: no_candidates=3,484 (clear patches,
  correct), **cond1_blocked=114** (the 36 gauge + 2 projection pairs
  cascade), **overlapping=42** (conservative covered-once),
  empty_set_skipped=20, cond3/open_boundary=2+2, installed=0.
- **EC** (CENSUS-DECISIVE2-ENGINE-COVER.json): refused, wall 247.8s.
  **cond1_blocked=206** (the 17 refused pairs cascade),
  **overlapping=154**, empty_set_skipped=2,723, no_candidates=157,
  installed=0.
- `curve_flux_diag` renders on the refusal path (the trap-13 hole is
  closed). The LOOK_FLUX_DUMP capture (1,834 lines for mono) reads
  per-pair component classifications.
- **OPEN ANOMALY**: decisive-1 ran 531.2s (membership 472.8s) at
  ff20292f; decisive-2 ran 66.2s (membership 46.8s) at the recovery
  HEAD. The 8x membership discrepancy is UNEXPLAINED — candidates:
  machine state (Chrome open during part of decisive-1), or an
  interaction the recovery merge changed. One more clean run
  classifies it; do not book perf claims off decisive-1.

### NEXT ACTIONS (SUPERSEDED in order by the owner-review block above — items 1-2 are hypotheses gated on its item 0 headroom number)

1. **The gauge-rotation probe packet** (~150-300 LOC,
   characteristic.rs/tangent_tube.rs): at gauge-degenerate seeds,
   retry alternative certified gauges (sign-pinnings/rotations), each
   re-certified through the d-pinned Krawczyk test. Unblocks the 36
   pairs → 114 mono tasks / 17 pairs → 206 EC tasks. ATTRIB-36
   (loop/results/ATTRIB-36-SEED-UNRESOLVED.json) is the fixture
   brief. Zero new theory.
2. **The covered-once dedup packet** (~300-500 LOC + half a page):
   certified same-branch merging — two components whose 4-D
   certified boxes overlap and are both tube-certified are the same
   branch (Krawczyk uniqueness); stitch them. Unblocks 42 mono / 154
   EC tasks. Substrate: the stitching machinery + ComponentFootprint.
3. **Re-run the armed census after each** — the fold engages when
   cond1/overlapping go to zero; the volume bracket must agree with
   the disarmed run (the authoritative O1 verification).
4. **The P3b certified-length rework** (the monomial-L1 finding) —
   required before the fold's widths are fully certified; until then
   the degree-8 guard stands.
5. Then the roadmap: `docs/ROW_UNBLOCKING_ROADMAP.md` (per-cluster:
   details/sidepods, chassis, aero decision, ceilings, the
   arrangement program) and `docs/COVERAGE_GAPS_NEVERSEEN.md`
   (measure-first adjacency classes).

### TRAPS PAID THIS SESSION (each with its evidence)

- **THE MISSED MERGE (worst of the session):** LP-FLUX-INSTALL-AUDIT-1
  was adjudicated with ledger `merge: PENDING` and never merged; a
  later slot re-fork re-aligned the stale branch tip to integration
  HEAD, ORPHANING the worker commit (reachable only by hash
  900c6f11). The observability hole it created cost the decisive-1
  census its diagnostics. RULE NOW IN FORCE: **a row does not flip
  DONE without the merge SHA in the same commit** — `merge: PENDING`
  is a blocking TODO, not a note.
- **The last-fix fallacy** (3 zero-install rounds in one day): a
  producer that installs nothing on real geometry gets INSTRUMENTED
  before it gets amended. Codified in STATE; the audit wave is the
  proof it works.
- **Authoring lesson (4th instance):** a packet that changes a
  contract must put the suites PINNING the old contract inside
  write_allow — and enumerate the pin set by
  `grep -rl 'StructName {' tests/`, never by belief (WIRE-2 attempt
  1 STOPPED on exactly this; the pin set was 5 suites/16 sites, the
  packet listed 3).
- **dispatch_ready's running_writes uses REGISTRY row status, not
  live slot writes** — CLOSURE-1 parallel-dispatched onto
  curve_flux.rs + the theory doc while TRIM-1 (row still READY) was
  running. Benign this time (different regions), but the gap is
  real: fix = the dispatcher should read live slot packet branches'
  write sets too.
- **The dispatcher does not recognize outcome=STOPPED as
  stop-class** — WIRE-2's honest stop left a RESULT in the slot and
  the silent-skip path hid the row; the reset needed a hand-removed
  RESULT file.
- **Skipped-commit-step class: 6 occurrences** (SOUNDNESS-1,
  CLOSURE-1, TIMERS-1, WIRE-2 this session alone). Every one
  committed AS DELIVERED after scoped verification. Consider a
  run_packet post-flight that commits for the worker.
- **cargoq RAM guard** holds jobs below ~1.2 GB free + 3.8% commit
  headroom; a Chrome-closed machine clears it. A repo-root cargo
  test for a slot-only test file fails exit-101 fast — run scoped
  checks with the slot worktree as cwd (Push-Location), or
  --manifest-path.
- **The LSP diagnostics channel remains UNTRUSTED** (fabricated
  packet content twice in prior sessions; environmental errors
  since). Author only from command-verified data.
- **Worker environments cannot stage the release pyd** — census rows
  and LOOK_FLUX_DUMP runs are ORCHESTRATOR work (WMI-spawned
  drivers, loop/*.ps1 pattern).

### HARNESS CHANGES THIS SESSION

- **Survey dispatches now pass --no-warm and scale the disk floor to
  3 GB** (dispatch_ready parses the packet class; new_slot refuses at
  3 GB for no-warm slots). Evidence: three audit surveys held at
  7.9 GB free while read-only.
- **target-shared's debug/incremental is the disk whale** (13.8 GB
  regrown in a day); the trim is safe whenever cargoq is idle. The
  sccache deployment remains BOOKED, NOT DEPLOYED (owner declined
  for now; the tradeoff memo is in this session's history: scope
  RUSTC_WRAPPER to new_slot warm builds + orchestrator builds ONLY
  — sccache disables incremental and would wreck the worker edit
  loop).
- census_row_driver: unchanged this session; TIMERS-1 added
  stable_counters exclusions for the new wall keys.

### THE PROGRAM'S RULES (codified this session — do not re-learn)

1. Audit-first: a producer/stage that misbehaves gets INSTRUMENTED
   before it gets amended.
2. Measure prevalence before building machinery.
3. No silent folds: every new class enters as a typed, counted
   refusal, then earns its way to a certificate.
4. The certificates' prose is audited as hard as the code.
5. Synthetic fixtures prove wiring; real-trace fixtures prove
   geometry.

## Prior sessions

Session 70 and earlier: see `loop/STATE_session70_archive.md` (the
pre-session-71 STATE, preserved verbatim) plus `loop/LEDGER.jsonl`,
`loop/results/`, and the git log — the ledger is the authoritative
per-packet record.
