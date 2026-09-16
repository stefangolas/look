# WORK PACKET LOFT-1-CERTIFIED-MULTISTATION — exact u-unification for recorded N-station spline lofts with mismatched sample counts

Measured 2026-09-16 (fresh release pyd at merge HEAD `f818efa7`, MEM-3
protocol: one fresh python process per row, serial, staged from
`target/release/truck123d.dll`, installed pyd untouched):

- `f1/floor` refuses `E_UNSUPPORTED_ENVELOPE` / `non_canonical_carrier`,
  **phase: `facts`**, carrier `spline_loft`, via `_facts` (0.8 s).
- `f1/diffuser` refuses identically (phase `facts`).
- The refusal fires inside the LANDED certified N-station arm
  `spline_loft_volume_rows` (`truck123d/src/bd_bridge.rs`): the
  u-unification unifies sections "by span index only" and refuses typed
  when span counts differ. The recorded stacks are UNIFORM single closed
  spline edges (36 floor / 11 diffuser stations, edge kinds all
  `spline`), but the per-station sample counts DIFFER (floor ~88..130
  samples; diffuser 114..130 — measured through the door's own
  `_wire_profile_edges` recorder), so the reconstructed clamped-cubic
  span counts (samples-1) differ and the arm refuses. The R4-era
  "non-canonical carrier" record was this same refusal; it was never a
  boolean/admission blocker — the rows die at their FIRST facts call.

The construction therefore exists (MONO-2 convention + BRIDGE-LOFT-FACTS
are landed); the missing piece is the unification law. This packet adds
it. NO new theory is required.

```yaml
id:          LOFT-1-CERTIFIED-MULTISTATION
contract:    [LOFT-1-CERTIFIED-MULTISTATION]
class:       design
crates:      [truck123d]
depends_on:  []
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/loft_multistation.rs
read_allow:
  - docs/MONO_CLOSURE_BOOKING.md
  - docs/MONO8_THEORY_STATEMENT.md
  - loop/results/MEM-3-FUNNEL-ORDERING.json
  - loop/results/SURVEY-DOOR-ENVELOPE.json
tests_required: [truck123d/tests/loft_multistation.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE '\\bfn station_params\\b' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE '\\bfn v_segments\\b' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 20, cmd: "grep -cE '\\bopen_smooth_loft\\b' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE '\\bfn bernstein_interp_spline\\b' truck123d/src/bd_bridge.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

Anchors measured 2026-09-16 at merge HEAD `f818efa7` (A1=1, A2=1, A3=26,
A4=1). NOTE: LP-ADM-1A (authored, may land first) renames
`spline_loft_volume_rows` -> `spline_loft_boundary_rows`; the anchors
here deliberately avoid that name. Re-measure EVERY anchor at dispatch.

## Pre-made judgements (do not relitigate; deviations go in RESULT notes)

1. **Exact unification by shared-breakpoint splitting.** The canonical
   u-breakpoint law: let K = the max span count over the stack (the
   finest reconstructed section). The u-breakpoint parameter set is the
   normalized chord-length breakpoint set of that finest section. Every
   other section's reconstructed curve (the landed chord-length clamped
   cubic through its recorded samples) is SPLIT EXACTLY (per-span de
   Casteljau / power-basis subdivision — the same exact-subdivision
   discipline MEM-1 certified) at the shared breakpoints. After
   splitting, every section has exactly K-1 spans and the spans
   correspond 1:1 across stations; the v-direction then interpolates
   the unified control rows per span index exactly as landed. Every
   section curve is UNCHANGED by splitting (a split cubic is the same
   polynomial restricted) — the sections are hit EXACTLY, at every
   parameter, not at grid points. No approximation, no resampling, no
   tolerance anywhere.
2. **The v-direction law is untouched.** `station_params`
   (centroid chord length, normalized) and `v_segments` (global degree
   N-1 for N<=9; natural C2 cubic with knots at the station parameters
   for N>=10) are used as landed. The unification only replaces the
   span-count equality check as the gate that decides whether
   splitting is needed: a stack whose span counts already agree must
   take the EXISTING path with bit-identical facts.
3. **No verdict changes for stacks that already unify.** Cockpit and
   every constructing row take the same code path as today. The new
   law engages only where the arm today refuses `open_smooth_loft()`
   for mismatched spans.
4. **Refusals stay typed and named.** A section whose samples are
   non-finite, a degenerate section (zero chord length), a zero total
   station length, or a `volume_facts` patch refusal refuses typed
   through the landed vocabulary — never a guess, never a fallback.
   The split path does not widen what is admitted beyond stacks whose
   recorded sections are the landed spline vocabulary.
5. **Cost is recorded, never bought with approximation.** The unified
   floor stack certifies (K-1) x (N-1) side patches (floor: ~129 x 35).
   The RESULT records the measured patch count and certification wall
   per row. If a row's facts wall exceeds the 120 s door cap, record
   the honest headline number and stop — do NOT thin the sections,
   subsample, or loosen the certification to make it fit.
6. **No public-signature changes.** `bd_facts` JSON-in/JSON-out stays.
   The splitting helpers are internal to the bridge module.

## Done-when

1. `cargo check -p truck123d --tests --locked` green; `cargo fmt --all
   -- --check` clean.
2. New suite `truck123d/tests/loft_multistation.rs` green (NEW FILE:
   state the unwrap discipline explicitly — no `unwrap`/`expect` in
   test helpers without a same-line justification; the file must not
   need an H-1 deny relaxation beyond what the packet text states
   here). Required tests:
   (a) a mismatched-sample-count stack (>= 12 stations, each one closed
   spline with a DIFFERENT sample count) certifies and its facts match
   an independent segment-moment derivation (the pattern of the landed
   `loft_volume_matches_the_segment_moment_derivation` test);
   (b) section-hit exactness: at every station parameter the unified
   surface's control rows equal that section's (split) control rows —
   the assert is exactness, `// H-3` only on the float-equality form;
   (c) an already-uniform stack (equal span counts) produces
   bit-identical facts to the pre-packet arm (regression pin: run the
   landed path's record against the new path's);
   (d) a floor-shaped synthetic (36 stations, sample counts varying
   88..130, realistic per-station chord growth) certifies in bounded
   wall time — the measured wall is recorded in the test output.
3. Existing suites green unmodified: `facts_cache`,
   `membership_facts_runtime`, `cert_cost_scale`.
4. Door probe re-run (fresh python per row, serial, 120 s cap, staged
   release pyd), recorded in RESULT: `f1/floor` and `f1/diffuser` —
   the `phase: "facts"` typed refusal must be GONE: each row either
   CONSTRUCTS or refuses typed from a LATER phase (admission / boolean
   funnel), with the wall and payload recorded honestly. `f1/cockpit`
   still CONSTRUCTS with facts bit-identical to its landed record.
5. `RESULT.json` at the worktree root. **COMMIT the work BEFORE
   writing RESULT.json** (skipped-commit has cost two sessions this
   week).

## R2 AMENDMENT (orchestrator, 2026-09-16 late) — r1 rejected at scoped re-verification; fix these before anything else

Re-verification evidence (orchestrator, dev profile, clean rebuild at the
r1 commit `d9523fd5`):

- `uniform_stack_is_bit_identical` FAILS on dev: the 12x16 uniform fixture
  records `volume 104.10165435077607, spans 3861` (the union-split path
  ENGAGED) vs the pinned pre-packet `21.68739724822498`. The worker's
  recorded run used `--profile quick` and passed 4/4.
- A verdict that depends on the build profile is a determinism violation.
  Find why dev and quick disagree before touching geometry: stale target
  artifacts, a staging/hash path conditioned on the profile, or genuine
  UB — name it in RESULT.

Judgement corrections r2 must implement:

1. **The packet's judgement 3 was wrong as written.** "Uniform" in the
   landed law means EQUAL SPAN COUNTS; the landed span-index unification
   never compared breakpoint POSITIONS, so an equal-span-count stack with
   differing normalized breakpoints was silently paired positionally.
   The union law is more nearly correct — but then it must engage
   CONSISTENTLY (same profile, same process state) and the judgement-3
   bit-identity promise must be re-scoped: bit-identity holds for stacks
   whose normalized breakpoint sets are IDENTICAL (the true no-op case);
   for equal-span/different-breakpoint stacks the unified surface
   replaces the positionally-paired one. Record the measured volume
   delta for the r1 fixture on both laws and justify which surface is
   geometrically correct (an independent derivation, as test 1 does).
2. **Re-derive the regression pin honestly.** Either (a) the fixture is
   rebuilt so its breakpoints are identical across stations (true no-op
   case, pin = landed value, bit-identical assert stands), or (b) the pin
   is re-derived from the r1 base arm at base + the unified value is
   asserted against an independent derivation with the measured delta
   recorded (never a silent constant swap).
3. **Determinism gate.** The full new suite must pass on BOTH `dev` and
   `--profile quick` (and `--release` for test 4's wall numbers), recorded
   separately in RESULT.
4. Everything else in this packet (exactness judgements, door-probe
   done-when, house rules) is unchanged. The r1 floor/diffuser/cockpit
   door-probe results stand as evidence the core mechanism works on
   mismatched stacks.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the
queue shim). Do not invoke cargo by absolute path. H-3: float
comparisons in tests take a same-line `// H-3` opt-out. Do not edit
`vendor/truck/**` or `corpus/ttc/**`. Door runs are serial, never
concurrent.
