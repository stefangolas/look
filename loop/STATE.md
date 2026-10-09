# Autobuild loop - STATE

Handoff written 2026-10-09 ~00:30 local (session 71 close, the
audit-and-recovery session). Read this file, then
`loop/ORCHESTRATOR.md`, then `python loop/slot_status.py`. HEAD:
`156e8d20` on integration/kernel-bg. Machinery: cargoq UP, heartbeat
UP. Board: ALL SLOTS FREE. IN FLIGHT (detached, WMI): the DECISIVE
ARMED CENSUS attempt 2 (pid 42472, `loop/census_decisive2.ps1`) —
mono DONE (filed), EC DONE (filed) — both adjudicated below; the
census driver may still be finishing its second determinism runs.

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
(S1, fixed in TRIM-1/WIRE-2), closed-only refusing everything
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

### NEXT ACTIONS (in order — the critical path is two small packets)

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
