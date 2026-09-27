# Autobuild loop - STATE

Rewritten at session end 2026-09-27 for handoff. Read this file, then
`loop/ORCHESTRATOR.md`, then `python loop/slot_status.py`. HEAD after
handoff commits on integration/kernel-bg. Operator runner remains DISABLED
(`loop/RUNNER_DISABLED`); the main session owns the loop. cargoq server is
UP (restarted after a host reboot); **watchdog + heartbeat are DOWN** — all
dispatches this session were manual, keep it that way until the board drains.

### Session 62 (2026-09-26/27, the retarget session) - state at handoff

**THE STORY OF THIS SESSION, in one paragraph.** The A-ladder (A2→A4W, five
landings, ~3.2k deliverable LOC) landed complete and green but moved the
measured wall ≈ zero — because PAR-1's stage table had already falsified the
ladder's premise (the serial remainder is classify+flux, not integration) and
the orchestrator kept the downstream sequence anyway. The retarget was forced
by the full census + a diagnosis packet, which named the monocoque blocker as
a ONE-CONSTANT budget issue. The next session's work is already sequenced by
measured stage costs. THE DOCTRINE THIS BUYS: no packet dispatches without
(1) a substrate audit (grep PACKETS.jsonl + LEDGER.jsonl for the domain
FIRST — RATFLUX-1 was withdrawn pre-dispatch because M12/FHC-G1/RI1A-D had
already landed its "new" machinery), and (2) falsifiers that are
census-summary fields read against the stage table.

**LANDINGS THIS SESSION (all merged to integration/kernel-bg):**
- TOPO-ATLAS-A2 (region witnessing) - merge b21d8892. witness_calls_total
  10001→8678 (13% cut; NOT the predicted small-constant — same-patch-only
  adjacency is the recorded degradation; cross-patch merging needs provenance,
  see PROVENANCE_IDENTITY_THEORY).
- TOPO-PAR-1 (funnel parallelism) - merge 962c801a. Determinism proven
  bitwise (73 exact counter fields + refusal payload across thread counts).
  COST MODEL FALSIFIED: cover 1.76s not 15-25s; serial remainder is
  classify_point + clear_flux. Stop condition 2 fired (host contention;
  walls ~2x inflated; counters unaffected).
- TOPO-ATLAS-A3 (certified regular arc boxes + arrangement) - merge a68093ec.
  Additive/inert; arc_boxes=0 in production (arming hook unwired → COMPOSE-1).
- TOPO-ATLAS-A4 (exact flux reduction primitives) - merge 37c44c6e. T15
  antiderivative over exact Rat, T18 tube envelope, T16 line integral, T23E
  canonical sum, FluxReductionCensus. Production wiring deferred → A4W.
- TOPO-ATLAS-A4W (stage-2 production wiring) - merge 71a7611c. Transverse-
  split routing armed-by-certified-direction (inert until armed), stitched-arc
  resolved path, E.2 exact-endpoint aggregation LANDED (the
  LP-W4-BASELINE-REANCHOR class discharges here), SegBound gate. Fitness ≥5x
  NOT_MEASURED honestly (census booked; transverse routing needs armed arcs).
- LP-RATFLUX-DIAG-1 (first diagnosis-class packet) - merge 7f2a075b. Six-
  stage stage-trace instrument + THE MONOCOQUE DIAGNOSIS: classification
  (a) BUDGET — `VolumeOptions::max_cells` default 500000; the loft rows are
  unit-weight (0/62496 non-unit, TOPO-PROBE-3) so the flux cascade reaches
  the exact ConstantWeight stage; `RationalFluxInconclusive` unreachable on
  the weight-hull path. kappa=0/0/0 is a hardcoded Budget::new(0,0,0)
  (instrument defect). Fixture: max_cells 1000000 certifies.
  Secondary latent: stage-6 reciprocal-power tail is not a typed gate for
  genuinely rational carriers — A4S2 D.2a Hermite branch is the unlanded
  candidate (booked alongside the §1 rows).

**RUNNING AT HANDOFF:** LP-MONO-BUDGET-1 (slot 7, pid 31732, base 6e74bcc) —
the budget fix: max_cells → 1M + the kappa display fix. Its census is THE
twice-transferred acceptance criterion finally evaluating on a real row
(admit within 600s or certified-different witness payload). Booked census:
LP-MONO-BUDGET-1-CENSUS quiet-host.

**THE MEASURED FRONTIER (census CENSUS-ROW.json, quiet host, 2 runs bitwise
identical — this is the stage table to sequence against):**
- Wall 231.0/208.3s, refusal SOLVER_BUDGET after full admission computation.
- SERIAL stages: classify_point 41.7s (8678 witnesses × full-m-scan),
  cell_flux 41.3s (42092 contact cells), is_clear 17.0s (59814 calls),
  ranges_separate 17.06s (2,384,069 calls ≈ 7.2µs/op), restriction 16.8s,
  cover 0.73s.
- PARALLEL stage (E5 per-pair, 10-core): thread-sums face_us 204.9s (151,725
  face-interval nodes), krawczyk_us 145.3s, dovetail_us 130.6s, newton_us
  59.6s, hull_us 5.2s → ≈ 55s wall. Contraction is nearly free (0.04s).
- arc_boxes = 0 (arming unwired); kappa display hardcoded; post-admission
  stages NEVER MEASURED (integration ~256s extrapolation, arrangement,
  output — first admission census is mandatory when MONO-BUDGET-1 lands).
- Correctness rows: 9 green; 3 budget-blocked (the fix is running); ~6
  rational-carrier rows (typed-gate gap, D.2a); ~19 named-carrier/attribute
  rows; 2 cost-scaling.

**THE QUEUED WAVE (authored + registered, in dispatch order):**
1. LP-MONO-BUDGET-1 — RUNNING (above).
2. LP-PAR-2 — parallelize the witness/flux folds via the landed E.2
   merge_partial_envelopes (the ordered-summation constraint is discharged).
   Predicted: 83s serial → ~15-20s wall (4-6×), row wall ~165-180s (~25%).
3. TOPO-ATLAS-COMPOSE-1 — **RESCOPE PENDING (packet text not yet edited):**
   authoring theory said cross-patch merging + arming, but the substrate
   audit found cross-patch merging has NO substrate (funnel rows are
   anonymous; EntityId/provenance greps = 0). Rescope to ARMING ONLY
   (certify_regular_arc has ZERO production callers; arm_certified_
   arc_direction exists unused). Registry note already says arming-only.
4. LP-PROV-1 — provenance identity (AUTHORIZATION READY: owner rulings R1-R5
   recorded in PROVENANCE_IDENTITY_THEORY.md addendum — L3 self-seam schema
   REQUIRED (revolves), extraction-time identity as projection-of-seam-output
   with hard-fault EntityId consistency obligation, SourceEntityId vocabulary
   decision owed, coincident-support-within-operand excluded by the seam
   certificate not L1, open shells enforced twice, corpus fragmentation
   check). Author after the extraction audit (map where non-box operands
   become funnel rows; facade.rs may enter the write set).
5. COMPOSE-2 — cross-patch merging, depends on PROV-1.
6. LP-GATE-S1 — gate mechanicals (preconditioner reuse radius, de Casteljau
   restriction discipline, cell-level candidate bitsets). Theory: the
   adjudicated tube-architecture addendum in GATE_STAGE_RUNTIME_PROBLEM.md.
7. BD-SPLIT-1 — split bd_bridge.rs (~28.6k lines, the ONLY owned 10k+ file;
   characteristic.rs 8.9k is the next watch) into bridge/ concern modules,
   verbatim-move + byte audit. Wave-boundary gated: dispatch only when no
   in-flight packet holds bd_bridge.rs.

**THEORY PROGRAM STATE (filed + committed):**
- docs/A4S2_EXTERNAL_THEORY_PROBLEMS.md + SOLUTIONS — the external solution
  is ADJUDICATED ACCEPTED; it corrected FOUR orchestrator-spec errors (B.3
  norm/block claim, B.5 infeasible box, D.3 spurious M_z, F-floor
  conflation) and repaired two as-stated problems (E.2 per-step rounding is
  order-dependent — counterexample verified; C smallest-index chart is not
  refinement-stable → sticky rule). B+E+F complete = the three hardest A4s2
  fixtures pre-made. The R₃ mixed-partial notation in G.1 needs fixing
  before fixture encoding.
- docs/GATE_STAGE_RUNTIME_PROBLEM.md — P-1..P-7 (the 162s gate cascade as
  formal problems) + the adjudicated tube-architecture addendum (orthogonal-
  frame tube marcher, SegBound as step controller, preconditioner reuse
  radius lemma, bulk complement 𝓔 ⊎ 𝓣 ⊎ 𝓧 via blended-functional + tube-
  normal shell certificates, admission-density ordering p_i/c_i, §12
  covering lower bound N = Ω(∫ L_DF/σ_min ds) — no h⁻⁴). Composition with
  the W packets mapped: CONTRACTION/RADIUS-SELECT/SCT-CONE/CERT-ATLAS/E5-PAR
  compose (SCT-CONE promoted: the cone's cofactor direction IS the marching
  frame); FACE-MEMO demoted (not removed); TOPO-LOCAL-C's retirement
  partition IS the 𝓔 ⊎ 𝓣 ⊎ 𝓧 shape. Honest win estimate: stage A 162s →
  ~20-40s in three packets (S1 mechanical, S2 additive exclusion
  certificate, S3 architectural).
- docs/PROVENANCE_IDENTITY_THEORY.md — the funnel identity theory + owner
  rulings R1-R5 (normative addendum).

**TRAPS PAID THIS SESSION (in addition to the accumulated doctrine):**
1. **Substrate audit before authoring, or a worker cycle dies.** RATFLUX-1
   was authored, registered, and nearly dispatched to build machinery that
   M12 + FHC-G1 + RI1A-D had landed weeks earlier. RULE: grep
   PACKETS.jsonl + LEDGER.jsonl for the domain BEFORE writing the packet;
   the BIE substrate-audit table is the template.
2. **Anchor preflight format:** `grep -rcE` prints `path:count` (dir) and
   can print it for files — three dispatch refusals this session. RULE:
   single-file `grep -cE` only; re-derive every anchor by command at HEAD
   before committing the packet.
3. **Battery ordering:** the merged-HEAD battery must run AFTER the merge.
   Running it at pre-merge HEAD gave a false RED (new_suite 101) and cost a
   kill/restart. (Also: the first WMI spawn of the A3/A4W-era died silently
   twice — if the log doesn't appear within ~30s, check the pid before
   assuming it's queued.)
4. **WMI-spawn before the script exists dies silently** (no log, no
   process). Write the script, THEN spawn, then verify the log appeared.
5. **changed=0 in slot_status means clean worktree, not empty diff.** A3's
   real 760-insertion landing was nearly misread as a false LANDED claim.
   Read the branch tip, not just the flag.
6. **Slot branch names are reused across packets** (slot 7 showed
   packet/LP-RATFLUX-1 while running LP-RATFLUX-DIAG-1). Check which branch
   the finished commits actually sit on before merging.
7. **Refusal-payload display is not data:** kappa=0/0/0 was hardcoded for
   months and misdirected the monocoque diagnosis. The DIAG packet's
   stage-trace is the instrument that fixed attribution. Payload fields are
   claims; census counters are evidence.
8. **Merging a packet branch whose write set includes loop/results/*.json
   collides with the adjudicator's untracked copy** — remove the untracked
   copy first (the worker commits the artifact itself when write_allow
   includes it).
9. **new_slot.py outlives the 120-180s tool timeout but completes** — check
   the worktree branch before re-forking; double-fork risk.
10. **Census LOOK_TRACE diags live in run.stderr_full inside the JSON, not
    as JSON fields** — grep stderr_full for region_witness_diag /
    arc_atlas_diag / flux_reduction_diag / cover_phase0_diag.
11. **Host reboot kills machinery but not committed work:** cargoq server +
    watchdog die; slots finish pre-crash stay FINISHED with clean worktrees;
    leases litter slots (delete after confirming pids dead). Restart cargoq
    manually; do NOT restart the watchdog while stale pids exist.
12. **The uncommitted-spec class re-hit:** CONTACT_ATLAS_BUILD_SPEC.md held
    an uncommitted 2026-09-25 rewrite while workers read the stale
    committed version. Specs land committed BEFORE the packets that cite
    them (re-learned; both specs landed in 596ab0bf).

**HEALTH:** disk ~12.5 GB free (tight-ish; janitor owns reclaim), RAM ~5 GB
free (the 0xC0000409 fmt abort fired once under pressure — solo re-run
decides; ENOMEM floor unchanged), cargoq UP, watchdog/heartbeat DOWN,
LP-W4-BASELINE-REANCHOR DISCHARGED (A4W's E.2 landing), D.2a Hermite branch
booked (the §1 typed-gate gap), quiet-host censuses booked: MONO-BUDGET-1
(running next), PAR-2, COMPOSE-1, GATE-S1, A4W (the ≥5x rule — note it
cannot fire until arcs arm).

**THE PROCESS CORRECTION (owner-directed, this session's legacy):**
instrumentation-first sequencing. The stage table above is the ordering
authority; every packet's falsifiers must be census-summary fields; a
diagnosis packet (cheap, attribution-with-self-check) precedes any fix
packet whose target stage is merely suspected. The A-ladder ran downstream
for five packets against a known-falsified premise — do not repeat it.
