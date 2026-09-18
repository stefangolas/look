# WORK PACKET LP-ADM-2N2R2-TRANSVERSALITY-TIGHTENING — certificate-preserving tightening of the seed-stage transversality test on real rational pairs

Fixes the mechanism CONFIRMED by LP-ADM-2P-SEED-DIAGNOSIS (landed f0f1a5ed,
loop/results/LP-ADM-2P-SEED-DIAGNOSIS.json): the boundary face solve's
transversality test — the interval free 3x3 minor of the pair Jacobian —
overestimates so widely on real rational pairs that it always contains zero,
emitting `boundary_nontransverse` at the arrival box BEFORE any seeding
(directions=0, proposals=0 across all 179 real monocoque transversal pairs).
The SSI stage independently certified those same 179 pairs transversal.
This packet tightens the TEST ONLY: the Krawczyk containment remains the
certificate, refusal semantics are unchanged, and every newly-accepted seed
must still satisfy the landed containment obligation.

Scope guard: ~300-500 production LOC (test tightening + instrumented
measurement; no new algorithms).

```yaml
id:          LP-ADM-2N2R2-TRANSVERSALITY-TIGHTENING
contract:    [LP-ADM-2N2R2-TRANSVERSALITY-TIGHTENING]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  []
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lpadm_2n2r2_transversality.rs
  - loop/scripts/seed_refusal_diagnosis.py
  - loop/results/LP-ADM-2N2R2-CENSUS.json
read_allow:
  - loop/results/LP-ADM-2P-SEED-DIAGNOSIS.json
  - loop/results/MONOCOQUE-CENSUS-PROBE.json
  - docs/RI1_CERTIFIED_FLUX_SPEC.md
tests_required: [truck123d/tests/lpadm_2n2r2_transversality.rs]
anchors:
  - {id: A1, min: 3, cmd: "grep -cE 'boundary_nontransverse' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 4, cmd: "grep -cE 'tangency_width' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 7, cmd: "grep -cE 'krawczyk' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 7, cmd: "grep -cE 'seed_diag' truck123d/src/bd_bridge.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

## Pre-made judgements

1. **Root cause shape (from 2P's evidence)**: the direct interval evaluation
   of the free 3x3 Jacobian minor on a wide arrival box suffers the
   dependency problem — the interval hull of a multilinear expression over
   wide input intervals balloons to contain zero even when the pointwise
   minor is far from it. Tighten in the canonical order:
   (a) **centered form first**: evaluate the minor as
   `m(x) ∈ m(c) + Dm(c)·(x − c)` over the arrival box (exact midpoint c;
   the 2N1 net substrate provides exact restriction and derivative hulls) —
   typically quadratically tighter than the direct Bernstein hull;
   (b) **subdivision-before-test** when the centered form still contains
   zero: dyadically split the arrival box a BOUNDED number of times
   (recorded constant, e.g. depth 2) and re-test per child — a genuinely
   tangential face stays ambiguous in EVERY child; a transversal one
   separates in at least one;
   (c) **cofactor-tangent cross-check**: where 2N1's cofactor machinery is
   consumable, a computed `CofactorTangent::Vector` (rank-3) at the box
   midpoint is admissible EVIDENCE the face is not tangential — the
   Krawczyk containment still decides admission.
2. **Soundness invariants (load-bearing)**: tightening the detection test may
   only ever CONVERT A REFUSAL INTO AN ATTEMPT. A seed is admitted iff the
   landed Krawczyk containment closes — unchanged. The tangency detector may
   only fire `boundary_nontransverse` when the interval evidence for
   possible singularity survives the tightened evaluation; false-negatives
   (admitting a tangential face to the solve) are IMPOSSIBLE by construction
   because containment still certifies. Any change that widens admission
   without containment closing is a soundness break — STOP.
3. **Measurement in-packet**: after the suite is green, re-run the census
   measurement via the LANDED diagnosis script (2B recipe, f1/monocoque,
   LOOK_TRACE=1, 600 s cap, TWO runs for the determinism bookkeeping) and
   write loop/results/LP-ADM-2N2R2-CENSUS.json with the counter deltas:
   seeds_certified (target > 0), seed_codes histogram (expect
   boundary_nontransverse to collapse), projected_traces, fragments,
   stitched_components. The script may be AMENDED minimally to also capture
   the new counters (its write set is shared).
4. **Scope discipline**: characteristic.rs only — the tangency test lives
   there and is included via #[path] by tangent_tube (no tangent_tube.rs or
   bd_bridge.rs edits beyond the script's counter capture). If the fix
   demands touching the Krawczyk operator itself, STOP — that is a
   different packet.
5. **H-1 policy**: no unwrap/expect/panic; typed refusals only.

## Done-when

1. `cargo fmt --all -- --check` exit 0; `cargo check -p truck123d --locked
   --all-targets` green with RUST_MIN_STACK=134217728 and -j 1.
2. New suite green on BOTH profiles. Coverage:
   (a) synthetic transversal pair (2N2's PolyPair substrate): the tightened
   test admits the arrival box to the solve and the seed still certifies —
   no regression on the landed 8/0 suite's outcomes;
   (b) genuinely tangential fixture (2N2's boundary_tangential fixture): the
   tightened test STILL refuses `boundary_nontransverse` — the tightening
   must not silently admit tangential faces;
   (c) a constructed wide-box case where the direct interval minor contains
   zero but the centered form excludes it — assert the tightening engages
   and the refusal is converted to an attempt;
   (d) subdivision-before-test bounded-depth behavior: a case needing depth
   2 separates; a depth ceiling returns the honest refusal;
   (e) determinism — identical input, identical test outcomes.
3. Existing suites green unmodified (the full atlas battery incl.
   lpadm_2n2_seeds 8/0 and lpadm_2p_seed_diagnosis 91/0).
4. clippy: only the 5 recorded pre-existing bd_bridge warnings; clean on the
   diff.
5. `loop/results/LP-ADM-2N2R2-CENSUS.json` written with BOTH door runs'
   counters and the seeds_certified result.
6. RESULT.json at the worktree root AFTER the code commit.

## Stop conditions

- `anchor_mismatch`: any measured anchor below its min — STOP, record counts.
- `seed_still_zero`: if the corpus measurement still yields
  seeds_certified = 0 after the tightening, STOP and record the histogram
  delta — the mechanism conclusion was wrong or incomplete, and the owner
  adjudication re-opens with better evidence.
- `soundness_pressure`: if making the corpus measurement pass requires
  weakening the containment, the tangency detector's refusal semantics, or
  any certificate, STOP immediately and record what pressured the change.
- `scope_guard`: >500 production LOC or any edit outside the write set —
  STOP.
- `existing_suite_regression`: any listed suite failing — STOP.
