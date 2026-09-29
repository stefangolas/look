# Autobuild loop - STATE

Rewritten at session end 2026-09-27 (session 63, the flow-defect session)
for handoff. Read this file, then `loop/ORCHESTRATOR.md`, then
`python loop/slot_status.py`. HEAD after handoff commits on
integration/kernel-bg. Operator runner remains DISABLED
(`loop/RUNNER_DISABLED`); the main session owns the loop. cargoq server UP;
watchdog + heartbeat still DOWN (consequence: the janitor's live-slot guard
is BLIND — see traps). Slot 7 IDLE, no census running.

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

**THE QUEUED WAVE (authored specs below; dispatch order):**

1. **LP-TANGENT-ROUTE-3 (NEXT — to author first thing).** Design packet.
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