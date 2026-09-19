# Runtime Recovery Report — the seed-stage investigation, synthesized

Status: FINAL for this investigation cycle. Author: main session,
2026-09-19. Evidence class: MEASURED throughout (door probes, landed
surveys, instrumented runs). Companion documents:
`CENSUS_RUNTIME_RECOVERY_SPEC.md` (the program), `DIAGNOSTICS.md` (the
ladder), `MEGASTRUCTURE_CONNECTION_SURVEY.md` (the dark-code inventory).

## 1. Executive summary

The certified census was failing its performance doctrine on every large
corpus row: f1/engine_cover and f1/sidepod_left/right never complete two
600 s instrumented runs; f1/monocoque took ~1,215 s with 48% of its
transversal pairs refusing. Over this investigation the wall was
attributed, fixed, and re-attributed twice — an onion pattern in which
each fix exposed the next layer:

1. **v0 (assumed):** the seed stage's dovetail dominates (~5 s/pair).
   Wrong, but productively wrong — it motivated the instrumentation.
2. **v1 (audit, measured):** the TUBE stage is 96.9% of monocoque's wall
   (~45 s per certified curve in `continue_trace`'s slab loop); the seed
   stage refuses 86/179 pairs with **zero proposals and zero Krawczyk
   attempts** because its point-Newton polish fails on every sampled
   start; the loop-free prune is consulted once per pair and has fired
   zero times on real geometry.
3. **v2 (root cause, code-read):** the broad-phase already computes
   certified depth-5 parametric contact boxes — the curve's location,
   ~3.2 per pair — and discards them; the seed stage re-searches the full
   [0,1]^4 domain. An interval inclusion over a 32x-wider-per-axis box
   cannot propose. `proposals=0` is the expected full-box outcome.
4. **v3 (fix landed, M0 measured):** wiring the leaf boxes into the seed
   stage (`LP-SEED-DOMAIN-WIRING`) **collapsed the tube pathology to
   ~0** — well-conditioned start points fixed the 45 s/curve tracer —
   but exposed the next layer: the boundary face solve now re-runs per
   leaf box, making the seed stage ~20 s/pair (504 s over the first 25
   pairs, median 13 s, max 84 s). Certification rate is unchanged
   (4/25 ≈ 16%, vs 14.5% pre-fix).

**Current wall model (monocoque, post-wiring, measured):** SSI ~0.1 s;
tube/projection/stitch ~0; **seed ~20 s/pair (face-solve-per-leaf
multiplication)**; extrapolated row wall ~3,600 s serial; membership/emit
unmeasured. The next fix is known, small, and surgical: hoist the face
solve to pair level.

## 2. The evidence chain

| Step | Evidence | Commit/file |
|---|---|---|
| Ceiling refusals on 3 rows | 2 x 600/720 s kills, no output | engine_cover/sidepod_left RESULT files |
| Stage counters | per-stage walls + per-pair elapsed_us | LP-DIAG-1 (75709686) |
| Root cause of proposals=0 | point-Newton polish fails every start; prune never fires; face-stage refusals return pre-dovetail | 2N-RUNTIME-AUDIT (74 rows, 0 bad) |
| The discarded hierarchy | `hull_contact_leaf_boxes` computed then counted; seed searches [0,1]^4 | M1-M2-CENSUS-STRUCTURE.json |
| The fix | per-leaf seeding, first certifying leaf wins | LP-SEED-DOMAIN-WIRING (c9f9bb27) |
| Post-fix attribution | tube ~0; seed ~20 s/pair via per-leaf face solves; 4/25 certified | M0-POST-WIRING-RUN1.json |
| Machinery inventory | all 9 lazy components have landed bases; trim representation exists in 5 type families; A3 oracle exists but heavy | LAZY-MACHINERY-INVENTORY (212 rows, 0 bad) |

## 3. The three root causes found

1. **Full-box seeding (FIXED).** The seed stage searched the entire
   parameter domain with an interval predicate that cannot localize a
   thin curve at that width. Fixed by wiring the broad-phase's certified
   leaf boxes as the seed domains — which also collapsed the tube cost,
   because leaf-derived start points are well-conditioned in a way
   full-box-derived ones never were.
2. **Per-leaf face-solve multiplication (OPEN — the current wall).** The
   boundary face solve is pair-level geometry but now executes once per
   leaf box. Remedy: solve once per pair, restrict per leaf; add
   leaf-scale exclusion *before* the face solve; emit `seed_diag`
   immediately per pair (today it is emitted at census end and is lost
   on every killed run).
3. **The certification-rate frontier (OPEN — the completeness
   frontier).** 16% of transversal pairs certify (4/25), statistically
   unchanged by the wiring. Whether the residue is interval
   conditioning (fix: RES-POLY's clearing + preconditioning) or
   near-tangency (fix: route to the dark CTE cascade — Prop 8's g^-4
   mechanism) is decided by DIAG-3's conditioning reports.

Bounded non-issues the investigation closed: the funnel is already tight
(BVH prunes 298x; E1's residual value is small, gated on X1); trim
domains do not exist in the census representation (lazy Source B is
structurally N/A; trims are expressed as tree booleans); the stitch
stage is not currently a wall term (tube-adjacent costs collapsed with
the wiring).

## 4. Runtime trajectory

| Stage | monocoque | engine_cover |
|---|---|---|
| Pre-investigation | ~1,215 s, 48% refused | never completed |
| Today (post-wiring) | ~3,600 s extrapolated (seed-bound), 16% certified | untested at scale; same seed-bound shape expected |
| After face-solve hoisting (R1) | target: seed sub-second/pair; row wall = face solves + membership/emit | same fix applies |
| After certification-rate work (R2/R3/R6) | more curves certify; tube is ~0 so newly-certifying pairs are nearly free | engine_cover becomes tractable: ~2,000 curves x (ms-scale trace + classification) |
| With E-layers (E2/E1a/E4/E5) | doctrine-clean (~10-30 s) | ~20-30 s at 8 cores (the doctrine target) |

The 120 s doctrine trajectory: monocoque-class rows plausibly go
doctrine-clean after R1-R3; the big rows need the E-layers (E5 parallelism
and E2 caching) on top, and their conversion runs double as the E-layers'
acceptance tests. Conversion of doctrine-clean rows can begin as soon as
R1 lands and M0 confirms the wall split; the big rows' conversion waits
for the E-layer gate per the owner doctrine.

## 5. Recommendations (ordered)

- **R1 — Face-solve hoisting packet (immediate, small).** Pair-level face
  solve reused across leaf boxes; leaf-scale exclusion before the face
  solve; per-pair immediate `seed_diag` emission. Acceptance: monocoque
  seed stage measured x2 with the per-pair elapsed distribution; certified
  set unchanged or grown; counters additive.
- **R2 — Dispatch LP-DIAG-3-NEWTON-PROBE (queued).** 256-start damped
  least-squares on both refusal classes; conditioning + boundary-distance
  reports discriminate conditioning vs near-tangency vs upstream domain
  defects. Its per-found-zero conditioning number is also the Prop 8 test.
- **R3 — RES-POLY unchanged (queued).** Denominator clearing +
  midpoint preconditioning at leaf scale: the convergence exponent on the
  leaf-scale search. Acceptance per its packet; certification-rate growth
  is the measured deliverable.
- **R4 — Tube attack demoted to booked follow-up.** The wiring collapsed
  the 96.9% term. Keep the `ssi_trace` F4 wiring booked for the case
  where per-curve cost resurfaces at corpus scale (engine_cover traces
  ~2,000 curves; if per-curve cost is ~10 ms the term is ~20 s and does
  not need it).
- **R5 — Membership/emit instrumentation (new, small).** The last
  unmeasured term. Stage counters exist for ssi/seed/tube/projection/
  stitch; the boolean's membership and emit stages have none. Book a
  DIAG-4 counter packet so the post-R1 wall model closes.
- **R6 — Certification-rate frontier (R2 decides the branch).** If
  conditioning: R3 lands and the rate should climb. If near-tangency:
  wire the CTE cascade adapter (connection-survey gap M3; the 10k-LOC
  dark classifier) — routing, not tuning, per Prop 8.
- **R7 — Conversion campaign, split by measured wall.** Doctrine-clean
  rows convert as soon as R1 lands (end-to-end proof on real geometry);
  big rows wait for the E-layers and double as their acceptance tests.
  Caps re-scaled from measured stage walls only — never invented.
- **R8 — Lazy architecture: held, re-priced upward, no action.** All nine
  components have landed bases (2 reuse, 7 extend, 0 new); representation
  exists in five type families; the build would be bridging-plus-extends.
  Deferred behind its preconditions (refusal rate ~0, sigma bound,
  halt-on-refusal semantics); revisit on product demand for deep-tree or
  interactive workloads.

## 6. Meta-findings (process)

1. The diagnostics ladder paid for itself at every rung: each attribution
   was earned by a counter or a code read, and the two wrong attributions
   (v0, v1) were each corrected by measured evidence within one cycle.
2. The anchor/lint discipline caught the invented-row batch before
   dispatch, and the encoding trap (PS 5.1 inline -replace) damaged one
   spec file — repaired, and the rule stands: edits via tools or script
   files only.
3. The operator runner remains disabled; main-session adjudication held.
   The heartbeat was still dispatching falsified-envelope rows — the four
   remaining CW1 rows are HELD (BLOCKED) pending this program.
4. Instrumentation gaps found and fixed en route: driver stackdump
   arming (was disarmed), full-stderr archiving, `seed_diag` emission
   timing (open, folded into R1).

## 7. Open questions

1. What fraction of the 6,481 transversal engine_cover pairs genuinely
   carry curves (X1)? Decides the funnel lever and the tracing workload.
2. What does the membership/emit stage cost per row (R5)?
3. Is the certification-rate residue conditioning or tangency (R2/R6)?
4. Is the boundary face solve's ~10.5 s/pair fit real, and does it share
   the rational residual (R1's measurement + RES-POLY judgement 0)?


## 8. Addendum — owner review round 3 (2026-09-19, post-M0)

Five amendments accepted against the landed WIRING packet and this
report; the corrective packet LP-SEED-LEAF-ACCOUNTING is dispatched.

1. **The wiring packet carries a completeness bug: first-certifying-leaf
   wins.** Confirmed in the landed code (characteristic.rs:703, return
   Ok on the first certifying leaf). A pair with disjoint curve branches
   in different leaves certifies one branch and silently drops the rest
   - a certified exit, no refusal, no runtime signal. The M0 wall
   attribution stands, but the certified counts are per-first-branch and
   the fixture coverage missed it. The corrective packet replaces
   early-win with full leaf accounting (certified / excluded-with-
   certificate / refused per leaf; pair aggregates the union) and adds
   the two-branch regression fixture.
2. **R1 hoisting re-scoped.** The per-leaf face solves solve DIFFERENT
   problems (leaf-boundary crossings, mostly interior to [0,1]^4 - the
   seeds for curves never touching the domain boundary); a pair-level
   solve restricted to a leaf is not a substitute and is generally empty.
   What is pair-invariant is the SETUP (cleared-denominator forms,
   preconditioner bases) - that is hoistable; the solves stay per leaf.
3. **R1 target corrected; exclusion is load-bearing.** ~20 s/pair over
   ~3.2 leaves is ~6 s/leaf - far too large for a local solve on a
   leaf-sized domain, implying the face solve is a global-subdivision
   search whose cost does not shrink with the box. Deduplication alone
   buys 3.2x (~1,080 s/row), nowhere near sub-second/pair. The
   load-bearing mechanism is leaf-scale exclusion BEFORE the face solve,
   and its acceptance criterion is the face-solve elimination fraction.
4. **R6 gains a third branch: no curve at all.** Hull contact is
   conservative; a refusing pair may carry no curve. X1 is the
   denominator question for the 16%, not a funnel question - and 4/25 vs
   26/179 cannot distinguish the hypotheses (the interval on 4/25 spans
   roughly 5-36%). If leaf-scale exclusion emits a CERTIFICATE, one
   mechanism simultaneously cuts face-solve count, fixes the
   certification-rate denominator, and answers X1. DIAG-3's
   near-tangency branch is gated until exclusion lands: 256-start probes
   on no-curve pairs would misread as tangency evidence.
5. **R4 demotion is premature.** The tube collapse was measured on 4
   certified curves - the easy ones. Newly-certifying curves (after
   conditioning work) are by construction the ill-conditioned and
   near-tangent cases where step control degrades; the ssi_trace wiring
   re-evaluation trigger is rate-based (after R3 moves the rate), not
   scale-based. R5 addition accepted: the 3,600 s figure is a LOWER
   BOUND on the row wall (membership/emit unmeasured); the trajectory
   table reads as a lower bound from here on.
