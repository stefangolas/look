# WORK PACKET MEM-3-FUNNEL-ORDERING â€” decide admission before burning the work budget; early-exit hopeless subdivision

Two measured facts (2026-09-16, MEM-2 door probe + MEM-1 probe):
(1) `f1/monocoque` (30.8 s) and `f1/engine_cover` (18.2 s) are typed
refusals `E_UNSUPPORTED_ENVELOPE` on the `spline_loft*spline_loft`
carrier cell, and their wall time is spent inside the membership
funnel's `MAX_WORK = 2^22` box-evaluation budget BEFORE the refusal
fires â€” the carrier pair determines the answer, so the work is paid
for nothing. (2) `f1/power_unit` burns the full 120 s ceiling inside
the native certified boolean admission the same way
(DOOR-ENVELOPE-GATE-WIDEN's honest headline FAIL). OWNER DIRECTIVE:
parts must BUILD quickly; a part the current machinery cannot certify
must refuse in seconds, not minutes, so the construction work
(RATIONAL-PATCH-FLUX) can proceed on honest signal.

```yaml
id:          MEM-3-FUNNEL-ORDERING
contract:    [MEM-3-FUNNEL-ORDERING]
class:       design
crates:      [truck123d]
depends_on:  [MEM-2-FACTS-RUNTIME]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/membership_facts_runtime.rs
read_allow:
  - docs/HANG_DIAGNOSIS_MEMBERSHIP_PROFILING.md
  - loop/results/MEM-2-FACTS-RUNTIME.json
  - loop/results/DOOR-ENVELOPE-GATE-WIDEN.json
tests_required: [truck123d/tests/membership_facts_runtime.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE '\\bfn content_key\\b' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE '\\bMAX_WORK\\b' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 2, cmd: "grep -cE 'Refusal::UnsupportedEnvelope' truck123d/src/bd_bridge.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

Anchors measured 2026-09-16 at the MEM-2 merge HEAD (A1=1; A2/A3 at
their tree counts). Re-measure at dispatch.

## Pre-made judgements (do not relitigate; deviations go in RESULT notes)

1. **Admission before computation.** The carrier-class envelope
   consult (`E_UNSUPPORTED_ENVELOPE` / `NonCanonicalCarrier` /
   `ContactReductionDeferred`) for a boolean pair MUST run before any
   subdivision work for that pair. A pair whose cell the funnel does
   not admit refuses in O(1) with the full typed payload. This is a
   pure re-ordering: the verdict for a given pair is unchanged, only
   its cost.
2. **Early exit on non-convergence.** `isolate_patch_leaves` (and the
   MEM-1 coarse-hierarchy build) tracks a convergence ratio: the
   enclosure diameter of a box relative to its parent's. If, after
   `NONCONV_DEPTH = 12` consecutive levels on a branch, the diameter
   has shrunk by less than a factor of 2 in total (the dependency
   blowup signature â€” the enclosure is not following the O(h^2) hull
   behavior), that branch is abandoned and recorded as unresolved;
   when the unresolved count makes the crossing count
   uncertifiable, the call refuses
   `MembershipRefusal::MembershipIndeterminate` with the
   `budget_exhausted`-style payload naming `nonconvergence`.
   Soundness: abandoning a non-converging branch is the spec's own
   "no interval is narrowed by guessing" rule; the refusal is typed
   and honest.
3. **The budget stays.** `MAX_WORK` remains as the absolute backstop
   (judgement: belt and suspenders â€” the early exit handles the
   measured cases; the budget handles everything else). It must
   become nearly unreachable for valid-carrier refusals: the MEM-2
   probe rows that burned the budget must now refuse via judgement 1
   or 2 in < 2 s each.
4. **No verdict changes for constructing rows.** Cockpit (and any row
   that constructs today) must construct with bit-identical facts
   (the MEM-2 invariant). The ordering change and branch abandonment
   only affect paths that today end in refusal or budget burn.
5. **No public-signature changes.** bd_facts JSON-in/JSON-out stays.

## Done-when

1. `cargo check -p truck123d --tests --locked` green.
2. The extended `membership_facts_runtime` suite green, including new
   tests: (a) an unadmitted carrier pair refuses in O(1) â€” assert no
   box evaluations occur before the refusal (the work counter is the
   assert), (b) a constructed non-converging synthetic (deep spline
   patch pair with a wide enclosure) refuses `nonconvergence` in
   bounded work, (c) cockpit-shaped fixtures still construct with
   bit-identical facts.
3. Existing suites green unmodified (facts_cache, membership,
   membership_subdivision).
4. Door probe re-run (fresh python, serial, 120 s cap), recorded in
   RESULT: f1/monocoque, f1/engine_cover, f1/power_unit â€” each must
   now answer its typed refusal in **< 2 s** (down from 30.8 s / 18.2 s
   / 120 s). f1/cockpit still CONSTRUCTS with wall within 2x of its
   26.4 s MEM-2 baseline.
5. `RESULT.json` at the worktree root.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS
the queue shim). Do not invoke cargo by absolute path. H-3: float
comparisons in tests take a same-line `// H-3` opt-out. Do not edit
`vendor/truck/**` or `corpus/ttc/**`.
