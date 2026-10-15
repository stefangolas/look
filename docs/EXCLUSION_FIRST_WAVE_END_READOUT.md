# EXCLUSION-FIRST WAVE-END READOUT — 2026-09-21

> **Historical — point-in-time record (2026-10-14 markdown audit).** These are measurements and results as of the date below. Later work has moved the numbers and the code, so do not cite them as current. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Composed HEAD `c92f87b8` at writing time (row census still in flight; engine_cover
running, sidepods pending — their rows append to `loop/results/ROWCENSUS-*.json`).
Owner directive honored: this readout PRICES decisions and validates the cost
model; it does not gate shipping.

## 1. The wave, as landed

All 15 packets of the exclusion-first program are landed, adjudicated, and
battery-green at composed HEAD:

| Packet | Merge | Note |
|---|---|---|
| W1-MECHANICAL-EVAL | bdd76dd7 | mechanical eval, byte-identical verdicts |
| W2-G2-HULL-HISTOGRAM | d728dea3 | separation_certificate wired |
| WAVE2-T2-STRENGTHEN | 5986cbb1 | Bernstein-hull NLT into loop_free_prune |
| WAVE2-HULL-GATE | cd403b43 | certified front gate live |
| WAVE2-SIGMA-MIN | adcd74e0 | 3x4 rank-margin adapter |
| WAVE2-E5-TRANSPLANT | 91a12e4b | tightened exclusion into leaf arm |
| W3-A3-ABSENCE | 38d5cfeb | absence certificate at the leaf path |
| W3-CONTRACTION | 4895f7ff | iterated Krawczyk contraction, ladder stays dead |
| W4-RADIUS-SELECT | ca4aec8c | derived radius first, ladder unchanged on miss |
| W3-FACE-MEMO | 566183df | per-pair shared-face memoization |
| W4-SCT-CONE | 3db2a06d | tangent cone + NLT + B4 gate (standalone leaf) |
| W4-CERT-ATLAS | 62e0f776 | per-pair node-keyed certificate atlas |
| (+ FHC-G16, L1, L3 — prior landings) | | |

Zero stop-condition round trips on the five late-wave packets.

## 2. Wave-end composed battery — verdict: the wave COMPOSES

Build green (jobs=2, warm shared target). Execution: 279+ test binaries green
at composed HEAD, including every wave suite (`lp_*`/`lpadm_*`), the full
`#[path]` spine, and the boolean integration tests.

19 panics, ALL in the corpus/integration layer, NONE in wave code:

1. **6x NotFound** (triangulation, stepio, healing): the recorded PATH/OCC
   environment class, pre-existing at base.
2. **4x recorded-constant drift** (`atlas_selector_semantics` x3, `cert_cost_scale`
   x1): the 2026-09-13/14 constants — the exact LP-W4-BASELINE-REANCHOR defects,
   firing as predicted. REANCHOR's scope is now measured, not guessed.
3. **9x recorded-outcome drift** (census_names AttributeError-class,
   extraction_breadth_b, fuse_fold, mono_row_assembly, stepio table): matches the
   S1-saga pre-existing-at-base corpus failures; base-revert adjudication owned
   by REANCHOR.

**Confirmed live at composed HEAD: `multi_contour_sections` hangs with 0 CPU** —
the corpus 2N census with no ceiling. The Wave II-IV levers did NOT fix it as a
side effect; it needs the typed ceiling/envelope amendment REANCHOR owns. The
battery ran to verdict with it skipped (recorded in `loop/wave_end_battery.log`).

## 3. Row census — results at writing time

Driver: `census_row_driver.py` (two-run determinism bar, LOOK_TRACE=1), 600 s
ceiling. Canonical rows ran in seconds each.

| Verdict | Rows |
|---|---|
| exit 0 (constructed, deterministic) | 5 canonical (chamber, turbopump, fairing, +) |
| exit 4 (facts vs reference mismatch — old-base references) | 8 canonical |
| exit 2 (typed refusal) | hypercar/wheels |
| exit 6 after 2x600 s (ceiling, both runs) | **f1/monocoque** |
| in flight | f1/engine_cover, f1/sidepod_left/right |

Notes: exit 6 is NOT in the driver's documented code set (0/2/3/4/5) — the
ceiling class needs a documented code. The exit-4 rows still harvest full
counters; the reference gate stays honest (old-base references, not a tuning
target).

## 4. THE HEADLINE: monocoque's hot path, in the formal algorithm's terms

Both monocoque runs hung at the identical stack:
`build_monocoque -> build_tub_bodies -> _tub_solid -> cut (boolean __sub__) ->
door._boolean -> _kernel_facts` — a certified-seed call that never returned
inside 2 x 600 s.

The active formal algorithm is the certified seed stage:

```
seed_pair_over_leaves
  per leaf:  certified-exclusion arm (hull gate -> tightened depth-2 exclusion
             -> A3 absence)  ->  direction dovetail fallback
  per direction a:  contract_square4  ->  solve S_a = (F, psi_a):
             float Newton proposal -> Krawczyk certification (certify_square4),
             minors/expanded routes, budget = base << min(idx, 6)
```

The trace (run 2, 203 `_diag` entries):

| Candidate | Directions | Proposals -> Accepts | Wall | Outcome |
|---|---|---|---|---|
| 5 | **144** | 0 -> 0 | **145.7 s** | `seed_direction_unresolved` |
| 43 | **193** | 2 -> 2 | 141.2 s | certified (2 seeds) |
| 47 | 24 | 0 -> 0 | 17.5 s | refused |
| >=48 | — | — | **>580 s, no diag** | the kill |

Formal cost decomposition:

- Per leaf: `T = c_excl + sum_over_directions B(idx)`, `B(idx) = base * 2^min(idx,6)`
  — the dovetail budget schedule is EXPONENTIAL in the direction index; these
  pairs walk to 144-193 directions (cumulative ~2^8 x base).
- **Every cheap arm certified nothing on this geometry**: `contraction_excluded=0,
  tightened=0` (30 contraction steps, zero shrink — near-tangential spline pairs
  defeat midpoint-Jacobian preconditioning), `face_memo hits=0` (no shared
  hyperfaces under this pair's subdivision), A3 absence inapplicable
  (tangential => regularity premise fails).
- **`proposals=0` is the tell**: the float Newton proposer never converges on
  these pairs, so every direction degrades to pure interval B&B at full budget.
  The dovetail — the designed BACKSTOP — is doing all the work at worst-case
  cost.

## 5. The priced decision: the integration packet is the leverage point

The two devices built to break exactly this cost class are landed but NOT wired
at this call site (both recorded as accepted deviations at landing):

- **SCT-CONE's k<=1 / k=0 gate** would terminate such leaves BEFORE the dovetail
  at cone cost (four signed 3x3 minors + NLT witness + boundary count) — its
  production wiring is a deferred integration packet.
- **CERT-ATLAS's Hull + DerivativeBounds facts** are implemented but unwired
  (their consumers sat outside the packet's write set).

Monocoque is running the PRE-Wave-IV formal algorithm with Wave-IV instruments
on the shelf. The next leverage point in the program is one integration packet:
wire the B4 gate into the leaf path ahead of the dovetail (and the atlas's
remaining fact kinds into their consumers). Expected formal effect on exactly
this trace: the 145.7 s refused leaf becomes a certified SUBDIVIDE/NoCurve/TraceReady
verdict at cone cost, and the >=48 stall candidate either terminates or prunes
to a budgeted remnant.

## 6. What this readout does NOT yet price

- The F1 sidepod rows (in flight at writing time).
- p (radius-selection hit rate) and g (atlas inheritance depth) on real corpus
  geometry — the counters are landed and recorded per row; aggregate once the
  census completes.
- The k>=2 fraction over the corpus (needs the wired gate to observe).
- The 16-logical thrash validation (rides a post-reboot clean-room battery rerun;
  this boot's pagefile state is the recorded environment-limit class).

## 7. Booked follow-ups, in leverage order

1. **Integration packet**: wire SCT-CONE's B4 gate into the characteristic leaf
   path ahead of the dovetail; wire CERT-ATLAS's Hull/DerivativeBounds into
   their consumers (bd_bridge/margin now touchable in a fresh write set).
2. **REANCHOR** (authored on this substrate): the measured failing tests are
   enumerated in section 2; the multi_contour ceiling amendment is its third leg.
3. **Driver hygiene**: document exit code 6 (ceiling); the monocoque 600 s
   ceiling itself is a knob the readout should re-run once (1) lands.
