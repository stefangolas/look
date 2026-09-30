# Autobuild loop - STATE

[operator 2026-09-30T10:54Z] Read this file, then `loop/ORCHESTRATOR.md`,
then `python loop/slot_status.py`. HEAD on integration/kernel-bg:
c19d5526 at entry (the 10:31Z operator commit, 14th cycle; unchanged this
cycle). WHERE WE ARE: the operator runner is ACTIVE (RUNNER_DISABLED
present); the main-session lock is ABSENT;
ZERO workers live (8 FINISHED + 3 IDLE; cargoq ping {ok:true, queued:0,
running:false}); 3 free slots. NO LANDING THIS CYCLE (the 15th static cycle;
the board is unchanged since MEMO-1 finished): every FINISHED slot
re-verified non-landable by command. Slot 0
LP-ADM-2E-WITNESSES-REGION-FLUX: RESULT status "done" (a landable token)
and merge-tree CLEAN, BUT stop_conditions record `corpus_construct` "did
fire as an honest envelope wall on both target rows ... a harness-envelope
stop, not a typed refusal" -> done-when construct acceptance UNMET,
design-class judgment, no-land (carried). Slot 1 TOPO-LOCAL-M1: status DONE
(landable token) but merge-tree CONFLICTS (exit 1, bd_bridge.rs) and the
registry note is SUPERSEDED by the landed TOPO-LOCAL-M12 -> no-land. Slot 2
LP-DIAG-5 WITHDRAWN (=base, no work). Slot 3 TOPO-E4-ENTRY
DONE_WITH_RECORDED_FAILED_FITNESS, registry SUPERSEDED. Slot 4
TOPO-A12-ROLLE LOCAL_GREEN, registry SUPERSEDED. Slot 5 TOPO-WITNESS-W2
MECHANISM_LANDED_CENSUS_PENDING; 668b5c0e IS an ancestor (landed; registry
READY stale). Slot 7 LP-FLUX-MEMO-1 (commit f842b0f1, base 34e75d62)
remains the one unlanded FINISHED worker; RESULT status
LANDED_FIXTURES_GREEN_CENSUS_BOOKED is neither `done` nor
`done_with_recorded_adaptation` (loop/dispatch_ready.py LANDABLE_STATUSES);
done_when item `census_booked` is explicitly "NOT RUN in this worker
environment" -> adjudication is semantic, carried; f842b0f1 is NOT an
ancestor; merge-tree CLEAN (exit 0); a one-word human land decision releases
LP-FLUX-CAND-1 + LP-FLUX-ARM-1. Slot 8 LP-MONO-BUDGET-1
ALREADY_LANDED_REVERIFIED (merge 5ad0cb66 IS an ancestor; registry READY
stale). Slots 6/10 IDLE with landed commits (3cac6230 / 17aaadfe are
ancestors) and dead workers; slot 9 IDLE, worktree GONE
(loop/slots/9/wt absent), LP-L3-SIGN-TEST registry-DONE (LANDED 191093a5)
-> no reset/re-dispatch.
THE STALE-READY CHAIN (the single thing blocking dispatch; unchanged this
cycle, re-verified): the DIAG/SEED chain is LANDED but its registry rows are
READY with no `landed <sha>` marker, so `dispatch_ready.landed()` (status
DONE OR the `landed <hex>` note marker) returns False and the dependency gate
blocks every downstream row. Exactly 7 unique ids have an ACCEPTED LEDGER
entry AND an ancestor merge AND no marker (all re-verified this cycle):
LP-MONO-BUDGET-1 (5ad0cb66), LP-GATE-DIAG-1 (388272b1), LP-SEED-DIAG-2
(57dbdcd4), LP-ORIGIN-EMIT-1 (0b8f38d9), LP-SEED-DIAG-3 (81eb7772; its
registry row is DUPLICATED), LP-SEED-DIAG-4 (a001816e), LP-GATE-DIAG-5
(80fe3232). Marking these releases LP-SEED-CERT-1 (the only
genuinely-unlanded dependent: needs LP-SEED-DIAG-2 + LP-ORIGIN-EMIT-1). The
reconciler is documented (loop/check_writeset.py annotate_registry: append a
DONE row with note `landed <merge>`); the operator did NOT run it (appending
registry rows for prior landings is not in the enumerated step-2/step-4
mechanical set, and PACKETS.jsonl is outside the three-file operator
allowlist) -> ESCALATED.
STATE OF THE MACHINE, AS LEFT: cargoq UP (ping ok, queued 0, running
false); heartbeat UP exactly ONE (pid 35404; no double-heartbeat this
cycle); watchdog DOWN (0 python processes; known per AWAY_MODE 2026-09-29)
-> janitor live-slot guard blind, harmless with no workers live. Disk C:
16.2 GiB free at exit (above the 15 GB goal; no janitor run this cycle).
RAM 4.3 GB free (above 3 GB). Dispatch 0 this cycle: `dispatch_ready
--max-workers=4` dispatched 0, listing only anchor-failers
(RG-23-CERTIFIED-ENTRY-WIRING, RG-9-REFLECT-SOLID-PRODUCTION,
CORPUS-WAVE-3-EXTRACTION [their packet .md files are ABSENT from
loop/packets/], FHC-G16-ADMISSION-PAIRS-NARROW [A1 48 vs 71, A2 1 vs 2 -
the structures EXIST and grew], LP-PAR-2 [fn merge_partial_envelopes
gone; cites absent loop/results/TOPO-PAR-1.json], LP-GATE-S1 [fn krawczyk /
fn contract_square4 / FaceKey gone]) and dependency-blocked rows
(LP-GATE-DIAG-1 -> SEED-DIAG chain on the stale-READY chain above;
LP-FLUX-CAND-1/ARM-1 on MEMO-1; BD-SPLIT-1 on LP-PAR-2/LP-GATE-S1). No
warm-build exit 101 / 0xc0000409. Registry: check_registry 566 good ids /
0 bad; PACKETS.jsonl 567 rows / 90 READY; the BLOCKED rows re-checked
(carried), none flippable (all carry explicit OWNER_BLOCKED / SUPERSEDED /
BOOKED / AUTHORED holds; `dispatchable` only dispatches READY). NO registry
flips and NO anchor rewrites this cycle (anchor-failers are H-8 semantic
stops: packet absent / named structures gone / a narrowed class's own bare
count).
Next affordance: a HUMAN/ORCHESTRATOR appends the 7 `landed <merge>`
registry rows above (releases LP-SEED-CERT-1), flips LP-FLUX-MEMO-1 to
DONE (or confirms done_with_recorded_adaptation) and lands f842b0f1
(releases LP-FLUX-CAND-1/ARM-1), then LP-FLUX-CAND-1, then LP-FLUX-ARM-1
dispatch; re-scope LP-PAR-2 / LP-GATE-S1; re-author or close RG-23 / RG-9 /
CORPUS-WAVE-3 (no packet file); decide LP-ADM-2E (status "done" but
corpus_construct FIRED - land or close). Any merged-HEAD check MUST use
the warm shared target (CARGO_TARGET_DIR=loop\target-shared), NOT
repo-root ./target.

### Session 64 (2026-09-29, in progress) - state

**THE WAVE THIS SESSION — the frontier moved, then the audit named the
next wall:**

1. **LP-TANGENT-ROUTE-3 LANDED** (attempt 0001, commit 58539b86, merge
   118c0911, bookkeeping 4b5bae77). Battery GREEN (route3 93/93,
   route1 90/90, route2 92/92, fmt/check/clippy clean). The one qtest
   failure, `atlas_integrate_fold::two_cluster_union_decomposes_and_sums`
   (union volume 17 vs 16), was REPRODUCED at pre-merge HEAD 4de481c4 —
   pre-existing, outside the write set, BOOKED for its own dispatch; do
   not treat it as a regression.
2. **The deciding census (LP-TANGENT-ROUTE-3-CENSUS, 600s cap): verdict
   `ceiling` = PROGRESS.** `seed_certified` verdicts 168 (was 20
   certified in the whole ROUTE-2 census); seed stage 82.5s on the first
   funnel call; fold proposals collapsed 3,464 → 1,288 (0 converged —
   the demoted last-resort site); the row now runs PAST the seed
   refusals into projection and stitch/refine — the integration stages
   that had NEVER executed on a real row. Both runs hit the cap mid-
   refine, so the door-level counter dump (split_route_*, fold_route_*)
   never rendered — the counters exist; the runs were killed. A 3600s
   re-run was dispatched and then KILLED by owner direction (run faster
   on the tortuous steps instead).
3. **The audited new wall (line-level, this session): the certified
   boolean-volume flux scheduler** `integrate_patches_global`
   (bd_bridge.rs ~18823), reached via `_boolean → _kernel_facts`:
   single-threaded best-first refine loop, 26k+ refinements ~3.8ms each.
   Ranked hot spots: (i) EVERY `q_has_contact_ranged` node re-derives
   `sub_net` — a full de Casteljau from the ROOT net into fresh Vecs —
   for the same (patch, cell) pairs millions of times per boolean op
   (`from_parent` telemetry = 0 everywhere; separation_depth 14,
   SEPARATION_BOX_CAP 4096); (ii) the contact band refines ISOTROPICALLY
   because the A4W arc-direction arm (`arm_certified_arc_direction`,
   ~17807) has ZERO callers — dead-armed machinery, so band cell count
   grows by area, not arc length; (iii) clear-child witness/region path;
   (iv) the O(queue) pop-scan + bracket re-sum is ~1% (initially
   over-ranked; the audit demoted it).
4. **LP-FLUX-MEMO-1 DISPATCHED** (slot 7 RUNNING, attempt 0001, base
   34e75d6, pid at dispatch 28288): the audited #1 cost, as a pure
   per-run MEMO of `sub_net`/`sub_weight_net` keyed by (patch identity,
   cell bits) — bit-identical BY CONSTRUCTION, deliberately NOT the
   incremental parent-bit path (no last-ulp re-ordering question).
   Install/clear per integrate call (face-memo guard pattern; pointer
   keys unsound across ops). Cost model: ≥90% hit rate, is_clear_ns
   down 3-10x, refine wall down 1.5-3x; falsified by low hit rate or an
   unmoved wall; certificates + `refinements` bit-identical is the PASS
   BAR. Adjudication identity: `refinements` MUST equal the pre-packet
   run's at the same options.
5. **BOOKED + AUTHORED, OVERNIGHT WAVE (operator loop empowered):**
   after MEMO-1 lands: **LP-FLUX-CAND-1** (candidate-set inheritance;
   parent-certified separation = child-certified separation via de
   Casteljau hull containment; BIT-IDENTICAL pass bar; the heap rider
   audited and DEMOTED — ~1% and it would break bit-identity) and
   **LP-FLUX-ARM-1** (arm the dead A4W arc direction: per-task certified
   arc samples via the PatchCharPair adapter + seed_pair +
   cofactor_tangent_point, consumed directly at the refine pop site with
   a 4-then-isotropic staleness guard; SCHEDULE-ONLY posture —
   refinements are EXPECTED to change, ~5-25x count lever; the pass bar
   is fixture-bracket validity + ARM/pre-ARM overlap + determinism, NOT
   bit-identity). Both write bd_bridge.rs — the dispatcher serializes
   them; expect them to alternate with adjudications through the night.
   Registered at e9dee432. Still unauthored: parallelize-the-integrate
   (needs a deterministic batch-round design first — round-based
   top-K-by-width refinement preserves determinism; author next session),
   projection attribution, the deferred list below.

**ATTRIBUTION NOTE:** an unstripped release build (temp profile override)
was made for the RIP-sampler campaign; the attribution run DIED in a
memory/paging crunch (0x800705AF, 0.5 GB disk) with no samples; the
janitor reclaimed 22.1 GB and the profile override was REVERTED (never
committed). The staged unstripped pyd survives in TEMP for a later
symbolization pass. Recorded numbers remain stripped-release only.

**THE 1a READING (done, restated):** the tracer consumer contract
(tangent_tube.rs ~1228-1335) — boundary seeds spawn one-direction traces
keyed by (axis, side), critical seeds two-direction, every seed must be
covered by some slab reach or typed `uncovered_seed`; the tracer knows
nothing about leaves. It pre-made ROUTE-3's merge semantics and doubles
as the projection-attribution prep.

- **Consumer contract (tangent_tube.rs `project_pair_tubes`, ~1228-1335):**
  every boundary seed spawns `continue_trace` with
  `SeedKind::Boundary { axis: face/2, side: face % 2 }` — a ONE-direction
  march inward; every critical seed a two-direction march
  (`SeedKind::Interior`); every seed point must lie on SOME trace's slab
  reach or the pair refuses typed `uncovered_seed` (line ~1304). The
  tracer knows NOTHING about leaves — it consumes certified points of C in
  pair-domain coordinates.
- **Decision (a), pre-made:** internal split-face crossings are DROPPED
  from the merged seed set (interior points of C, covered by traces from
  the real seeds; `uncovered_seed` is the mechanical backstop); merged set
  = original-face boundary seeds + critical seeds, deduped; children run
  `face_margin: 0`.
- **Decision (b), pre-made:** at the `boundary.nontransverse` site
  (characteristic.rs ~2343) SUBDIVIDE FIRST — dyadic split along the
  largest FREE axis of the tangential face (never xⱼ: the face xⱼ=c is
  retained by one child, so an xⱼ-split cannot separate two crossings
  lying on that face); children re-seeded through the unchanged
  `seed_pair_inner_impl`, depth cap 3. The fold route demotes to the
  exhausted-minimal-child LAST resort, where a true fold's Krawczyk closes
  (the census failure was the coarse box scale, not the mathematics).
  Exhaustion keeps the typed refusal.
- **Decision (c), pre-made:** completeness claimed (every original-face
  crossing + every interior critical point certified); PAIRING IS NOT
  claimed (owner-corrected §8.3(3): per-piece monotonicity + loop-freeness
  + unique critical point at the consumer).

**STILL DEFERRED (unchanged substance):** projection attribution
(0-for-20; the consumer-contract read is its prep); gate-Resolved
boundary merge (unblocked — the 1a read is done); parent-bit incremental
de Casteljau wiring (the MEMO packet deliberately does NOT take it; the
`from_parent` telemetry stays); PAR-2, BD-SPLIT-1, pool-utilization
attribution, row-level counter aggregation (e4 9,720 / totality 141
across several funnel calls); CERT-1 retarget-or-withdraw; the
pre-existing `atlas_integrate_fold::two_cluster_union` failure. The
session process note stands: warm builds and verifies never run in a
foreground tool call — spawn detached, poll.

**TRAP PAID OVERNIGHT (session 64 → 65): a packet that lets the worker
invent a RESULT status token feeds the operator an unlandable RESULT.**
LP-FLUX-MEMO-1's worker wrote
`status: LANDED_FIXTURES_GREEN_CENSUS_BOOKED`; the operator's
landable-status list is closed (`done` etc.), so it correctly ESCALATED
for 15 static cycles instead of forcing a landing — the charter worked
exactly as designed and the wave still stalled, on vocabulary. The wave
lost ~7 h of wall to it. Remedy landed: the queued packets (CAND-1,
ARM-1) pin `status: "done"` verbatim in done-when 3. Rule for every
future packet: the done-when NAMES the exact RESULT status string the
operator can land, or the packet must say the main session adjudicates.

### Session 63 (2026-09-27, the flow-defect session) - state at handoff

**THE STORY OF THIS SESSION, in one paragraph.** The five-round
"0% certification" stall on the monocoque row was solved, and the answer is
a FLOW DEFECT, not a theory gap: the failing cut's 233-pair funnel is
consumed by the release-only recursive certified gate (`gate_partitions=1`
per pair, `sdi_calls=0`, both interior entries 0 — the dovetail/ψ_a
machinery every prior fix targeted NEVER RUNS on this row); the gate's
partitions resolve cleanly (no residual leaves; the door-level 141
totality violations and the 9,720 E4 answers belong to OTHER funnel calls
in the same model build — the row is several boolean ops and the door
counters aggregate across them); and the pairs actually refuse at the
LEAF level where a tangential face arrival triggered an immediate
`BoundaryNontransverse` refusal that discarded the leaf's certified
boundary roots, with the pair-level label hardcoded to
`seed_direction_unresolved` — a misnomer that misdirected the entire
diagnosis chain, including two rounds of this session's own analysis.
Three instances of the proposer-starvation pattern (float proposers gated
on the quotient-form polish whose cancellation floor exceeds its
acceptance) were closed along the way. The repair chain
TANGENT-ROUTE-1/2 landed the routing + cleared-form fold proposer; the
final census shows the fold route LIVE (3,464 attempts, 433 stagnation
fallbacks) but ZERO certifications — the failing faces hold TWO CLOSE
CROSSINGS (near-tangency), not folds, so Sⱼ has no root there and the
correct lever is dyadic subdivision + re-seed (ROUTE-3, authored spec
below, NOT yet dispatched). THE DOCTRINE THIS BUYS: additive fixes
without a trusted measurement path are noise; the audit discipline
(read the live path, prove the counters, arithmetic-identity provenance,
probe-armed censuses) is what converted five rounds of fog into one
located seam.

**LANDINGS THIS SESSION (all merged to integration/kernel-bg, all
adjudicated with merged-HEAD batteries GREEN):**

- LP-MONO-BUDGET-1 (merge 5ad0cb66) - max_cells 500k → 1M (the
  fixture-proven constant) + the real-κ payload recording at the four
  solver-budget gates (the hardcoded Budget::new(0,0,0) misdirection dies).
  The booked census RAN: verdict refused, certified-different payload,
  wall 105.8/62.2s (vs 231s pre-fix), κ 29,874/1M — the budget hypothesis
  is falsified as the blocker.
- LP-GATE-DIAG-1 (merge 388272b1) - the pair ledger + filter/fan-out/memo/
  region instruments (additive, inert). Corpus readings: top-decile pair
  wall 31.2% (no concentration), hull depth-0 settle 28.2%, fan-out max 13
  vs m=1092, face-memo distinct 90.1% (FACE-MEMO demotion CONFIRMED),
  no seam-suspect pairs (min net_gap 2.31).
- LP-SEED-DIAG-2 (merge 57dbdcd4) - the three-hypothesis discriminator
  (H-WIDTH/H-DISJOINT/H-GAUGE) + the fix-A preview ladder + classify.
  Fixtures MEASURED for all three; corpus reading deferred (instruments
  were null on the production path — see the trap).
- LP-SEED-DIAG-3 (merge 81eb7772) - pre-containment probe records +
  per-job origin fold. Worker survived a mid-flight janitor reclaim of
  its live target (watchdog guard down) and cold-rebuilt.
- LP-SEED-DIAG-4 (merge a001816e) - thread-independent atomic
  discriminators (site/ok/flagoff), path counters (sdi_calls, entries,
  gate_partitions), thread ids, origin inc/fold atomics.
- LP-GATE-DIAG-5 (merge 80fe3232) - the gate-path instrument:
  per-pair gate_diag line, totality-record dump, classify_residual_box
  (the owner-corrected trichotomy probe).
- LP-TANGENT-ROUTE-1 (merge ee02a96a) - the tangential-arrival flow
  repair: the nontransverse site routes to fold certification
  (Sⱼ=(F,τ*ⱼ) on the UNCLIPPED ε-inflated box) + transverse-axis split
  (face_margin 0 = hard boundary) + V2 true-code propagation
  (the hardcoded `seed_direction_unresolved` default DIES;
  SeedCodeHistogram populates).
- LP-TANGENT-ROUTE-2 (merge 9c7bba07) - the fold proposer runs on the
  ClearedPair wrapper (cleared polynomial form; the quotient cancellation
  floor sat above the 1e-14 acceptance — proposer starvation, third
  instance) + polish_tracked best-iterate stagnation fallback
  (the proposer cannot veto the judge).

**THE DECIDING CENSUS (LP-TANGENT-ROUTE-2-CENSUS, 2 runs, walls 344s —
up from 96s: the fold attempts cost ~250s of futile work):** fold route
LIVE (3,464 attempts, 433 stagnation fallbacks) but `fold_propose_
converged=0` and 0 certifications — because the failing faces hold TWO
CLOSE CROSSINGS (near-tangency), NOT folds: Sⱼ has no root there and
face Krawczyk fails at the gate's shallow box scale (gate_max_depth=3).
The armed float probe reads 136/139 refused pairs with genuine contact
zeros (residuals ~1e-13, conditioning ~3.4 — well-conditioned, regular
points). Verdicts are now TRUE: 138 `boundary_nontransverse` + 1
`seed_direction_unresolved` + 20 `projection` + 74 hull_excluded.

**THE MEASURED FRONTIER (the failing cut, provenance:
LP-TANGENT-ROUTE-2-CENSUS.json + the earlier censuses):**

- 233 candidate pairs: 74 hull-excluded, 159 funnel pairs → 20 certified
  (boundary+interval routes), 139 refused (138 boundary_nontransverse +
  1 seed_direction_unresolved per the NOW-TRUE codes), 20 projection
  refusals on certified pairs (projection = gate 2, unattributed).
- Pair-stage economics: flat (top decile 31%), no hot pairs, no
  memoization headroom (90% distinct), no degeneracy (min net_gap 2.31),
  pool utilization ~41%.
- Row-level counter aggregation across the row's multiple funnel calls
  remains an open accounting item (e4 9,720; totality 141 vs the cut's
  own distribution).

**THE QUEUED WAVE (authored specs below; dispatch order — superseded by
session 64's section above for items 1-2; kept for the reasoning):**

1. **LP-TANGENT-ROUTE-3 (DISPATCHED session 64 — see the session-64
   section; packet at loop/packets/LP-TANGENT-ROUTE-3.md).** Design packet.
   At the boundary_nontransverse site: dyadic-split the leaf and re-seed
   children (bounded depth, seed-set merge, typed refusal on exhaustion)
   — the standard subdivision cure that separates the two close
   crossings; keep the fold route ONLY for probe-confirmed true
   tangencies. Design decisions to write explicitly: (a) child-face
   crossing semantics — how fine-scale crossings feed the decomposition
   (READ the tracer/projection consumer contract first — the same
   question as the gate-Resolved boundaries drop, which stays out of
   scope until that read); (b) the discrimination order at the
   tangential site (subdivide vs fold-certify vs typed — the fold-first
   ordering cost 250s of futile wall; do not stack); (c) the
   completeness/pairing argument (unique-critical-point + loop-freeness +
   monotonicity per piece — owner-corrected; completeness ≠ connectivity).
   NO new theory needed — assembly of landed theorems (shrinking-monotone
   enclosures, Mourrain–Pavone separation, Morse decomposition, the
   owner's pairing corrections) plus ONE reading task (the tracer
   consumer contract).
2. Post-ROUTE-3 census (LOOK_TRACE + LOOK_NEWTON_PROBE=1, cancel OFF):
   the wall either falls or the remaining refusals carry true codes that
   name the next layer.
3. **Projection attribution** (0-for-20 on certified pairs): the second
   gate; the tracer consumer contract read (1a) doubles as its prep.
4. **Integration/arrangement**: first real execution once pairs admit
   (~256s extrapolation meets reality).
5. CERT-1 (registered) is SUPERSEDED in its current form — its design
   targets the dovetail/ψ_a machinery and the leaf-scale fold route; the
   surviving pieces (never-gate-the-judge-on-the-proposer; cleared-form
   proposers) already landed via ROUTE-1/2. Retarget or withdraw at
   ROUTE-3's adjudication.
6. Deferred runtime items: gate-Resolved boundary merge (needs 1a),
   parent-bit wiring (incremental de Casteljau; the origin telemetry is
   landed and the baseline from_parent=0 recorded), PAR-2 (fold
   parallelism ~25% wall), BD-SPLIT-1, pool-utilization attribution.

**THEORY PROGRAM STATE:** `docs/SEED_BOTTLENECK_THEORY.md` (5df01dd6 +
5536b454 + d41906aa) — §1-7 the formal pipeline theory, the five-round
anomaly sequence, the fix program (owner-corrected ranking: monotonicity
first with the pairing gap stated; exclusion second with the honest
preconditioner caveat — without it the cleared hull degenerates to the
polynomial hull; a-posteriori point certification demoted unless a
consumer is stated; never gate the judge on the proposer); §8 the
tangential-arrival defect formal statement (V1 evidence discarding, V2
verdict mislabeling, V3 telemetry invisibility; the split-along-
transverse-axis repair; the fold/singularity case split — "degenerate
cusp" is the wrong term: where τ* ≠ 0, C is smooth, so a degenerate
critical point of xⱼ|_C is flat/higher-order tangency; cusps belong to
the singular-point case); §9 open items.

**TRAPS PAID THIS SESSION (added to the accumulated doctrine):**

1. **Anchor derivation must use the authoritative tool.** A
   case-insensitive stand-in over-counted an anchor (10 vs 6); the
   dispatch preflight caught it. `grep -cE` only, re-derived at HEAD.
2. **Fixtures cannot validate release-only paths.** Two instrument
   generations passed every fixture while reading zeros on the corpus:
   the corpus takes the `cfg(not(test))` SCT recursive-gate route that
   no fixture executes. Instruments must be exercised on the measured
   configuration or they are decoration.
3. **Thread-local telemetry reads zeros under data parallelism.**
   Worker-thread increments are invisible to coordinator drains; every
   census struct needs the PAR-1 per-job delta fold. Found twice
   (GateDiagCensus origin; the seed probe ledger), fixed by per-job
   folds.
4. **A counter's absence from door output is a finding.**
   `boundary_nontransverse` folded but never rendered; the leading
   refusal class was unobservable for weeks.
5. **Verdict labels are claims.** The pair-level
   `seed_direction_unresolved` was a hardcoded else-branch default that
   mislabeled leaf-level failures and misdirected the whole chain. True
   codes now propagate (V2).
6. **Population conflation.** 141 (door-level totality violations,
   several funnel calls) vs 139 (the failing cut's refusals) — always
   state which population a before/after number refers to.
7. **Arithmetic-identity provenance.** 33,480 = 465×8×9 (float starts,
   not certification attempts) and 18,958 = cover_work_spent — the
   identities catch stale-carried numbers cheaply.
8. **The janitor is blind while the watchdog is down.** It reclaimed a
   LIVE slot's target mid-battery (the worker cold-rebuilt and survived).
   Never run `janitor.py ensure` with workers live, or restart the
   watchdog first.
9. **Killed workers leave orphaned children.** Killing the cmd wrapper
   left the worker's opencode.exe agent alive, holding events.jsonl and
   blocking the slot reset. Kill the process TREE, confirm every pid,
   then reset.
10. **Cargoq DLL churn (exit 3221225781 = 0xC0000135 STATUS_DLL_NOT_FOUND)
    during target churn is environmental.** The worker's rebuild-rerun
    loop is the correct response; do not misread it as a correctness
    failure.
11. **Anchors: ERE escaping matters.** `point_in_domain..&root, cell.`
    matches nothing (double-counted paren); use `\(...\)` literally.
12. **Proposer starvation is a pattern, not an accident.** Three
    instances (face arm, interior route, fold route): every float
    proposer must run on the cleared form with a rounding-scale
    acceptance, and the judge must run on the best iterate regardless.
13. **Wall-clock regression on a refusal path is a smell, not a cost.**
    TANGENT-ROUTE-2's wall rose 96→344s because the fold route burned
    3,464 futile attempts — the reading that the attempts were
    structurally inapplicable came from the probes, not the timer.

**HEALTH:** disk ~24 GB free (post-janitor; see trap 8 before running it
again), RAM unchanged (the 0xC0000409/ENOMEM floor — run batteries
serially), cargoq UP, watchdog/heartbeat DOWN, runner DISABLED, main
session owns the loop. Slot 7 IDLE and clean. The mojibake packet-file
corruption (LP-PAR-2.md / LP-GATE-S1.md) was restored early in the
session; working tree is clean except runtime logs.

**THE PROCESS CORRECTION (this session's legacy):** the additive trap.
Five rounds landed correct implementations of fixes aimed at paths the
row never executes; each round's fixtures validated its own addition
while the measured pipeline stayed byte-identical. The corrected loop
discipline: (1) trust no counter until its provenance is proven
(arithmetic identities); (2) validate instruments on the measured
configuration; (3) before ANY fix packet, walk the live path line-by-line
and reconcile every measured contradiction — a contradiction between two
trusted counters is a bug in the model of the flow, and finding it is
the work; (4) subtractive audits (reading, deletion, relabeling) are
first-class fixes — the biggest defect of the session was found by
deleting an assumption, not by adding a certificate.