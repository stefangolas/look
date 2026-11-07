# WORK PACKET CONTACT-1 — a search-budget pair takes its grade; it never refuses the row

Status: **READY** (2026-11-06). Supersedes R2T-1 (the hang question is already
answered by SWEEP-1 tier 2: `engine_cover_sheets` finishes R2 in 253 s and
refuses R3 in 581 s; the core in 1,175 s). Owner: "do whatever you need to
solve these"; build-first directive (2026-10-28).

Measured:
- C-21/RZ-77: 10,679 candidate pairs, 0 certified, **10,348 "no transverse
  contact could be certified within the search budget"**.
- SWEEP-1 tier 2: `f1/engine_cover_core` refuses R3 `cover_complete` with **117
  carrier-refused cells across 16 leaves** (witnesses: 21,933 slit drops, 13,760
  bridges, 547 retraces); `engine_cover_sheets` refuses with **2 cells**.
- The refusal sites are `carrier_bspline.rs:1701` and `contact.rs:1654`.

The build-first directive is explicit: a decision that cannot be certified
within its budget takes the next grade and construction proceeds. A
search-budget exhaustion currently refuses the whole row. It must instead carry
the best recorded grade — `Snapped { eta <= tau_in }` when the bracket permits,
else `FloatDecided` with the bracket — and the cover/trace consumes it. Only a
**proven** no-contact or a certified transversal contact is `Certified`.
Nothing here is reported as certified.

**Compute budget: ⏱ 2 h, a hard stop.**

```yaml
id: CONTACT-1
class: geometry
crates: [truck-shapeops, truck123d]
needs: [CENSUS-1]
links: [R2-contact, R3-split]
target_level: 2
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/contact.rs
  - vendor/truck/truck-shapeops/src/boolean/carrier_bspline.rs
  - vendor/truck/truck-shapeops/src/boolean/float_trace.rs
  - vendor/truck/truck-shapeops/src/boolean/r2_progress.rs
  - vendor/truck/truck-shapeops/src/boolean/mod.rs
  - truck123d/tests/contact1.rs
  - loop/geomap/f1__engine_cover_core/contact1.json
  - loop/registry/**
budget: {turns: 90, ctx_tokens: 320000}
```

House rules:
- Every cargo invocation goes through the queue. `CARGO_BUILD_JOBS=2`. Run tests
  with `--profile quick`. Never run the full suite.
- **G9:** `nary.rs`, `nclassify.rs`, `nsplit.rs` may not grow. New work lives in
  `contact.rs`/`carrier_bspline.rs` and, for the bounded progress record,
  `r2_progress.rs` (H-1: `#![deny(clippy::unwrap_used)]`).
- `// H-3` on the same line as any float literal.
- **Grades are the contract:** `Certified` only for a certified transversal or
  a proven no-contact; `Snapped { eta <= tau_in }` when the bracket is that
  tight; `FloatDecided` otherwise. The eta, the bracket and the search depth
  are recorded. Never report a graded pair as certified.
- **Never loosen a gate.** A pair with no bracket/eta at all still refuses
  typed; do not guess. A parity/identity refusal is untouched.
- **Must not regress the cut:** the cut's pairs are certified/no-contact, so its
  counts (3,570 faces, 18,038 triangles, volume 607,077,601.69) are unchanged.
- **Registry:** after your last code change, run `cargo build --profile quick -p
  repscan`, then `repscan --check`. Review each new site in RESULT.json; then
  `--write-counts`, `--emit-dataflow`, `--emit-boolean-census`, `--emit
  loop/registry/registry.json`; commit `loop/registry/`.
- RESULT.json at the worktree root, **not committed**. Commit your work.

## Stage 0: the bounded pair table (measurement, ≤ 25 min)

Reuse R2T-1's design rather than its 75-minute run. Add `r2_progress.rs`, off
unless `LOOK_R2_PROGRESS=1`; when on, record per pair: wall time, outcome
class, search depth/ladder level reached, the best contact bracket and eta, and
the slowest 20 pairs. Run `f1/engine_cover_core` and `engine_cover_sheets`
through the GM-2B entry under a hard 25-min watchdog; write
`loop/geomap/f1__engine_cover_core/contact1.json`. With the variable unset, the
monocoque cut's G-lines must be byte-identical (the neutrality check).

## Stage 1: the decision rule

At the two refusal sites, replace a budget-exhaustion refusal with a graded
outcome:
- if the recorded bracket is `eta <= tau_in` (the construction policy), return
  `Snapped { eta }` with the witness;
- else return `FloatDecided` carrying the bracket, the eta and the search
  depth, and mark the pair outcome so the cover can carry it as a graded
  unresolved region (COVER-1 consumes the same record);
- if no bracket exists (the search produced no estimate), keep the typed
  refusal.

The cover must accept the graded near-contact; the trace may use it as a
graded contact and still must not report it certified. The row-level refusal
then only fires for a genuinely undecided pair.

## Stage 2: outcome

Run both engine-cover rows and the cut. Record the first refusing stage, the
certified/snapped/float_decided pair census, and the excluded-cell count. If the
row constructs, record faces/triangles/volume; OCC comparison is adjudication.

## Tests (`truck123d/tests/contact1.rs`)

- **Budget exhaustion, bracket present:** a synthetic pair whose search hits
  the cap returns a graded pair (Snapped when eta is tight, FloatDecided
  otherwise), not a refusal; the grade/eta is recorded.
- **Budget exhaustion, no bracket:** still refuses typed (never guesses).
- **Certified / proven no-contact:** unchanged, bit-identical.
- **Neutrality:** the monocoque cut's G-lines are byte-identical with the
  variable unset.
- **Real rows,** `#[ignore = "measurement tier"]`: core and sheets.

## Formal model

- **Objects and invariants.** A pair decision is one of
  `Certified | Snapped{eta<=tau_in} | FloatDecided{bracket, eta} | ProvenNoContact |
  Undecided`. The search budget moves a decision from `Undecided` to a graded
  class only when a bracket/eta exists; it never produces `Certified`.
- **H1 (measured at L0):** the core's 117 cells are dominated by
  search-budget pairs with a usable bracket.
- **H2 (measured at L1):** with graded outcomes, the core's R3 cover loses its
  carrier-refused cells or names a different class.
- **H3:** the cut is unchanged (no search-budget pairs on its path).

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| the core loses its 117 cells and constructs or moves | budget exhaustion was the blocker | merge; re-sweep; COVER-1 consumes the graded near-contacts |
| some cells become graded near-contacts but the cover still refuses | COVER-1's termination rule is the next piece | merge; COVER-1 |
| a pair has no bracket | genuinely undecided | keep the typed refusal; report the pair |
| the cut changes | the rule reached a certified/no-contact pair | STOP; explain |
| a value outside every class | the map is incomplete | STOP; report |

## Callers (traced 2026-11-06 at 8991f65b; re-derive by symbol)

- R2: `nary_contact` `vendor/truck/truck-shapeops/src/boolean/contact.rs:64`;
  the budget refusal `contact.rs:1654`; the carrier-side refusal
  `carrier_bspline.rs:1701`; the trace budget in `float_trace.rs`.
- Realize: `truck123d/src/realize/mod.rs:391` (`nary_contact`), `:395`
  (`nary_split`), `:414` (`nary_classify`).
- Row dumps: `truck123d::realize::gm2b_row_dump`
  (`truck123d/src/realize/mod.rs:319`).

## Done-when

- `r2_progress.rs`, the graded outcomes and the test are committed;
  `contact1.json` carries the Stage 0 table and the outcome row.
- The cut's counts hold; the registry regenerated; `repscan --check` green.
- RESULT.json at the worktree root; ⏱ 2 h.
