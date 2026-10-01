# Autobuild loop - STATE

Handoff written 2026-10-01 (session 65, the audit-and-bootstrap session).
Read this file, then `loop/ORCHESTRATOR.md`, then
`python loop/slot_status.py`. HEAD: 72bf324b on integration/kernel-bg.
Machinery at handoff: cargoq UP (pid 8444 — note: the WMI spawn method
failed three times this session; `Start-Process -FilePath python
-ArgumentList ...server.py` works), operator runner UP (pid 35228),
watchdog UP (14424), disk 11.3 GB, both slots IDLE, nothing in flight.

### Session 65 (the audit-and-bootstrap session) - state at handoff

**THE STORY, one paragraph.** The monocoque row completed a full run for
the first time (553s, LP-FLUX-WAVE-CENSUS) and the wall's anatomy was
settled by evidence, not argument: a correctness/units audit resolved
every conflicting counter (they were different populations; no wave
regression), a live RIP-sampler campaign named >60% of in-module CPU as
unmemoized `sub_net`/`blossom` + allocator churn in the seed-side hull
machinery, and the DIAG-2 discriminator record showed the 75 die-hard
pairs are gauge-class regular contact — not width-limited, not folds.
That produced the Bootstrap Exit Theorem chain (trace-exit boundary
route), which is ASSEMBLY of landed machinery, not new theory. Five
packets landed this session; four more are authored and queued.

**LANDINGS THIS SESSION (all adjudicated with merged-content batteries
GREEN):**

- LP-TANGENT-ROUTE-3 (merge 118c0911) - the split-first flow repair at
  boundary_nontransverse (dyadic split along the largest FREE axis,
  children re-seeded, fold demoted to last resort, typed on exhaustion).
- LP-FLUX-MEMO-1 (merge 80410cb2) - the per-run net memo; MEASURED 16.9:1
  hit rate; the row went 600s-killed → 553s-complete.
- LP-FLUX-CAND-1 (merge 836bfc9d) - live-candidate inheritance
  (de Casteljau hull containment); MEASURED 56k/163k scans saved (35%).
- LP-FLUX-ARM-1 (merge 53fab3e6) - the A4W arming; CORPUS-FALSIFIED
  (zero samples at domain-scale consults) — the honest failure that
  authored ARM-2.
- LP-SEED-CLOSE-1 (merge 09d462f8) - certified-disjoint pairs close as
  certified:curve_free (the 84 phantom projection refusals die);
  battery 92/0.
- LP-H7-RENDER-1 (merge b6e5330b) - FOLDED packet: Part A the route
  telemetry at the door level (trap-4 fixed; per-pair immediacy survives
  killed runs); Part B the trace-exit bootstrap route (the Bootstrap
  Exit Theorem chain — see below). Batteries 91/0 + 7/0.

**THE AUDIT (every hypothesis resolved with evidence — do not re-derive):**
- H1: the 84/0/168 certification counts are THREE POPULATIONS
  (certified-disjoint pairs / my grep artifact `verdict:(\w+:\w+)`
  missing plain `transversal` / per-leaf gate-diag). NO WAVE REGRESSION.
- H2: `pair_wall_us` is a COMPLETION TIMESTAMP (micros_since(run_start),
  bd_bridge:24041), not a duration.
- H3: ARM-1's producer certified ZERO corpus samples (domain-scale
  consults refuse — coarse-box class, third instance).
- H5: RIP sampling (two batches, unstripped pyd): >60% of in-module CPU
  = unmemoized sub_net/blossom + allocator cluster in the SEED-side hull
  machinery; ~96% of thread samples foreign (wait) — pair elapsed is
  queue-inflated on top.
- H6: 84 of 233 pairs are CERTIFIED DISJOINT (net_gap 9-15) that
  mis-routed into projection and refused NoTrace.
- H7: the split/fold/E4 counters did not render at the door level —
  FIXED by H7-RENDER-1 Part A.
- The die-hards' regime is MEASURED (DIAG-2 record): class_hwidth = 0
  (width hypothesis dead), class_hdisjoint = 0 (genuine contact),
  class_hgauge/hmeasured ≈ 47/53 (gauge regime), fold route consulted
  and refuses (not folds). The cure is the trace-exit route, landed.

**THE BOOTSTRAP EXIT THEOREM CHAIN (landed in H7-RENDER-1 Part B; the
program's central mechanism now):** E4 proposal (d = normalized cofactor
tangent, landed verbatim) → certify_direction_root (certify_square4 with
the constant-dᵀ(x−x̂) pinning row swap; strict contraction certifies
unique root + rank DF = 3 + dᵀτ ≠ 0 over the box for free; d is a frozen
constant, NEVER certified) → continue_trace SeedKind::Interior from p
(landed verbatim) → generalized leaf-plane exit_face/bisect_exit with
h-ENCLOSURE straddle detection (graze straddled at minimum width refuses
typed `trace_exit_unresolved` — never dropped; each straddle bisects
independently; TraceExitSeed carries branch ordering because near-graze
exit enclosures may overlap) → TraceExitSeed boundary seeds, replacing
the leaf's face solves on bootstrap success. It is the LAST resort at
boundary_nontransverse: split → fold → trace-exit → typed. No Δⱼ
anywhere. Soundness = composition (Krawczyk + Theorem-18 slabs +
certified bisection); coverage is inherited from the landed
seed-completeness contract.

**THE QUEUED TIER-1 WAVE (authored, registered cbac6653, dispatch in
order — all write bd_bridge.rs so they serialize):**
1. LP-FLUX-ARM-2 — the flux arc producer consults at JOINT cover-cell
   scale (the ARM-1 falsification fixed). Falsifier: `flux_arm_diag`
   non-zero on f1/monocoque. The 533s membership lever (refine count
   28k → 1-5k predicted).
2. LP-ENV-1 — instrument all 61 envelope sites + the attribution run.
   The terminal gate `E_UNSUPPORTED_ENVELOPE` gets a named case. NO fix
   claimed — the fix is authored against the attribution.
3. LP-PAR-FUNNEL-1 — `LOOK_FUNNEL_THREADS` cap + `funnel_par_diag`
   effective-parallelism. Thread-count independence is the pass bar; an
   order-sensitive counter is a latent nondeterminism to FIX.
4. LP-AGG-1 — per-funnel-call `funnel_diag` lines; per-op sums == door
   aggregates exactly.

**AFTER THE TIER-1 WAVE: the decision census.** It reads: the
trace-exit conversion rate on the 75 die-hards (THE number that decides
whether monocoque's seed stage closes), `arm_samples`/`refinements`
(the 533s membership lever), the curve-free closes (84 expected), and
the wall (predicted 553s → ~400-520s from MEMO-2 alone; ~100-250s if
ARM-2 engages). The envelope attribution then decides whether
`constructed` is a patch or a design project. UNAUTHORED beyond that:
the die-hard residual (shape unknown until measured), the envelope fix,
the completeness/dovetail argument (§9, deferred twice), and
ground-truthing the chain against an independent mesh-based volume
computation (never done — the chain is self-consistent, never
externally validated on real geometry). Tier 3 per the kernel-v2
booking: integration/arrangement first real execution, the
end-of-program full verification battery, the pyo3 binding translation.

**TRAPS PAID THIS SESSION (add to the accumulated doctrine):**

1. **A packet that lets the worker invent a RESULT status token feeds
   the operator an unlandable RESULT.** MEMO-1's worker wrote a custom
   status; the operator correctly escalated for 15 static cycles (~7h of
   wall). Remedy: every packet's done-when now pins
   `"status": "done"` verbatim.
2. **An operator killed at its 15-min timeout mid-landing leaves an
   UNCONCLUDED MERGE (MERGE_HEAD staged).** Paid twice (CAND-1's and
   H7's landings). Rule: check `git status`/MERGE_HEAD before any merge;
   the staged content is usually exactly the verified merge.
3. **A worker can commit on a DETACHED HEAD** (the branch was held by a
   premature fork when its slot forked) — the work lands nowhere. H7's
   work sat detached for hours; found only because the merge said
   "already up to date". Rule: before merging, confirm the branch tip
   contains the worker's commit (`git branch --contains`); rebind with
   `checkout -B <branch> <commit>` in the worker's worktree if needed.
4. **The operator runner dies SILENTLY** (three times: memory crunches,
   unhandled errors) and its pid file stays stale — the loop stalls for
   hours with no signal. Check `Get-Process -Id (Get-Content
   loop/operator_runner.pid)` at every session start.
5. **cargoq dies with the machine's memory crunches and the WMI spawn
   method fails to revive it** (binds, then gone). `Start-Process
   -FilePath python -ArgumentList ...server.py` works. Ping before
   every dispatch.
6. **Warm builds OOM-abort (alloc error handler panic, cargo exit 101)
   when run concurrently with a working slot's compile spikes.** The RAM
   inequality includes the warm spike; serialize warm builds behind
   working slots, never retry blindly.
7. **`loop/target-shared` is the third disk consumer** (23.6 GB at peak —
   the LOOK_SHARED_TARGET cache both workers build into). It is
   load-bearing while ANY worker is live; reclaim after the wave lands.
   Slot worktree targets were only ~5 GB of the story.
8. **A battery spawned during a disk-full crunch dies with an EMPTY log**
   (no error, no output — the process never got to write). If a log is
   0 bytes after minutes, assume the process died at spawn; check disk
   first, then respawn.

**STANDING HEALTH NOTE:** RAM floor ~2.1-2.4 GB free at rest with one
worker running; the queue's RAM HOLD guard (min_free_gb) is doing real
work — do not bypass it. Disk floor: keep >8 GB; target-shared and the
TEMP python tmp dirs are the recurring consumers.

### Session 64 (2026-09-29/30) - condensed for the record

The flux wave: LP-TANGENT-ROUTE-3 (split-first at tangential faces),
LP-FLUX-MEMO-1 (net memo), LP-FLUX-CAND-1 (candidate inheritance),
LP-FLUX-ARM-1 (A4W arming, corpus-falsified) — all landed, batteries
green, the monocoque row went refused-at-344s → complete-at-553s. The
tracer consumer contract read (tangent_tube project_pair_tubes: boundary
seeds spawn one-direction traces keyed by (axis, side), critical seeds
two-direction, uncovered_seed the backstop) is written into the ROUTE-3
packet and doubles as the projection-attribution prep. The first census
(LP-TANGENT-ROUTE-3-CENSUS, 600s ceiling) and the wave census
(LP-FLUX-WAVE-CENSUS, 553s complete) are the baselines; both full
stderr traces are in loop/results.

### Session 63 (2026-09-27) - the flow-defect session, condensed

Five rounds of "0% certification" solved as a flow-defect chain: the
release-only recursive certified gate never ran the dovetail machinery
the fixes targeted; the pair-level refusal label was a hardcoded
default; three proposer-starvation instances (float proposers gated on
the quotient-form polish whose cancellation floor exceeds its
acceptance). Doctrine: additive fixes without a trusted measurement path
are noise; subtractive audits are first-class fixes; trust no counter
until its provenance is proven.

### The theory document

`docs/SEED_BOTTLENECK_THEORY.md` — §1-7 the pipeline theory and the
anomaly sequence; §8 the tangential-arrival defect (V1 evidence
discarding, V2 mislabeling, V3 telemetry invisibility; the split-along-
transverse-axis repair; degenerate "cusps" are flat tangencies — where
τ* ≠ 0, C is smooth); §9 open items (the per-call aggregation split —
AGG-1 addresses it; the projection stage; integration/arrangement
unexecuted).
