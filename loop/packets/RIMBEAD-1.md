# WORK PACKET RIMBEAD-1 — three unpaired cells stop skin + rim bead at R3

Status: **REWORK** (Review 1 at the end; was READY 2026-11-05). Owner: "Fix the headrest caps and rim-bead slivers".

Measured (GM-2B dump, `f1/grown/rim_bead_skin`):
- R3 stops: `ClassificationParity (Inconclusive)`,
  `unpaired_cells count=3 histogram={1: 3, 2: 23292}`. **So 23,292 cell edges pair
  and 3 don't.**
- The three unpaired edges form one triangle on leaf 1:
  `(986, 2305844109728809457)`, `(986, 4611686018427387988)`,
  `(2305844109728809457, 4611686018427387988)`. That is authored vertex 986, an arc
  point, and seed ...988.
- The seed is about 0.88 mm from vertex 986. Its arc point is flagged `in_sliver`,
  about 0.053 mm from the chord.
- R2 pairs: 30 certified, 632 float-decided (628 "no transverse contact could be
  certified within the search budget").

**Leading hypothesis (not established):** the arc crosses the sliver between a
curved edge and its chord close to a corner, and the arrangement builds a small
triangle there on one side only. Its partner on the other leaf, or its neighbour on
the same leaf, doesn't exist. EC-0 showed that the chord was **not** the cause of
the cut's slits, so don't assume it is here.

**Compute budget: ≤ 2 h, a hard stop.**

```yaml
id: RIMBEAD-1
class: geometry
crates: [truck-shapeops, truck123d]
needs: [EC-1, GM-2B]
links: [R2-contact, R3-split]
target_level: 2
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/face_arrangement.rs
  - vendor/truck/truck-shapeops/src/boolean/float_cover.rs
  - vendor/truck/truck-shapeops/src/boolean/seed_uv.rs
  - vendor/truck/truck-shapeops/src/boolean/sliver_cell.rs
  - vendor/truck/truck-shapeops/src/boolean/mod.rs
  - truck123d/tests/rimbead1_sliver.rs
  - loop/geomap/f1__grown__rim_bead_skin/rimbead1.json
  - loop/registry/**
budget: {turns: 90, ctx_tokens: 320000}
```

House rules:
- Every cargo invocation goes through the queue. `CARGO_BUILD_JOBS=2`. Run tests
  with `--profile quick`. Never run the full suite.
- **G9:** any over-cap file may not grow. New logic goes in the new module
  `boolean/sliver_cell.rs` (H-1: `#![deny(clippy::unwrap_used)]`).
- `// H-3` on the same line as any float literal.
- **Lemma 4 still holds:** identify by exact incidence first, then snap. Do not
  merge the seed and vertex 986 because they are close: 0.88 mm is far above any
  tolerance, and they may be genuinely different points.
- **Build first, with a recorded grade.** Never report a float-decided or snapped
  decision as certified.
- **Never loosen a gate to get green.** Do not drop the unpaired cells, or raise a
  parity allowance. If the triangle is a true feature, it has to pair.
- **Must not regress the cut:** `f1/monocoque` still constructs with the same counts
  (3,570 faces, 18,038 triangles), or you explain any change.
- **Registry:** after your last code change, run `cargo build --profile quick -p
  repscan`, then `repscan --check`. Review each new site in RESULT.json; then
  `--write-counts`, `--emit-dataflow`, `--emit-boolean-census`, `--emit
  loop/registry/registry.json`; commit `loop/registry/`. If only line numbers moved
  fail-open tags, rebuild those files' `failopen.toml` entries from
  `--suggest-failopen` and show the total is unchanged.
- RESULT.json at the worktree root, **not committed**. Commit your work.

## Steps

**Stage 0: reproduce and describe (no behaviour change).** Re-run the row on the
current head, through `truck123d/tests/geomap_rows.rs`. If the refusal differs,
report that and stop. Otherwise record in `rimbead1.json`:
- the face holding the triangle, and its three points in uv and model space;
- whether each edge is authored, arc or chord, and which face should be its partner;
- the arc's full path near the vertex, the seed's two owning faces, and each owner's
  uv for the seed;
- the same corner on the other leaf: what cells does it have, and do they close?

Put the result in one of the bins below **before** writing a fix.

**Stage 1: the fix, for the bin Stage 0 found.** Report the first refusing stage
afterwards, on the row and on the cut.

## Tests (`truck123d/tests/rimbead1_sliver.rs`)

- **The smallest real fixture:** cut the fixture down to the face pair, or the few
  faces, holding the triangle, and assert the cell edges pair. It must fail on base.
- **The failure path:** a planted truly open cell still refuses with
  `unpaired_cells`, so the check can still fire.
- **Row test,** `#[ignore = "measurement tier"]`: `f1/grown/rim_bead_skin` gets past
  R3, or reports its new first refusing stage.

## Formal model

- **H1 (measured at L1: Stage 0's edge table):** the triangle comes from the arc
  passing between a curved authored edge and its chord.
- **H2 (measured at L1: the same table):** the triangle's edges have no partner
  because the neighbour was built from the other representation (chord vs curve) of
  the same edge.
- **H3 (measured at L2: the row's first refusing stage):** with the pairing fixed,
  `unpaired_cells` goes to 0 and the row reaches R4.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| H1 and H2 hold; the fix pairs the cells and R3 passes | a chord-vs-curve near-corner case | merge; report the row's next stage |
| the arc ends short of the true crossing, leaving a dangling trace | a march or seed-ownership problem, not the sliver | fix in `seed_uv.rs`, or report it if it is larger |
| the triangle is a real sliver of material | the arrangement is right and its neighbour is missing | report which face fails to produce the partner |
| after the fix, a different unpaired set appears | the first case hid others | merge if it regresses nothing; report the new set |
| the cut's counts change | the fix reaches beyond this corner | STOP; explain which faces changed |
| a value outside every enumerated class | the map is incomplete | STOP; report |

## Callers (traced 2026-11-05 at 7fe77ea7)

- **Link:** R3-split. `nary_split` (`vendor/truck/truck-shapeops/src/boolean/nsplit.rs:45`)
  is called from `truck123d/src/realize/mod.rs:396` and builds each face's arrangement
  in `face_arrangement.rs`. Seeds come through `seed_uv.rs`'s `owned_uv_table`.
  `unpaired_cells` is counted in `boolean/nclassify.rs:288`.

## Done-when

- Stage 0's table is committed, and the fix (or the STOP) follows from it.
- Tests pass, and the monocoque cut's counts hold.
- The row's first refusing stage is recorded.
- The registry is regenerated; RESULT.json written; ≤ 2 h.

## Review 1 (orchestrator, 2026-11-06, work commit 2e2075c3)

The diagnosis is good: Stage 0 explains all three edges, and the row now reaches R4
with `unpaired_cells 0`. **The fix is not accepted yet, for one reason: its predicate
does not check what its name claims.**

`retraces_an_anchored_arc` returns true for **any** unmatched arc whose start seed is
an anchor on the same face pair. It never looks at the arc's points. So a real second
branch leaving that seed, in a different direction, ending at an unmatched exit, would
be dropped silently, and the intersection would lose a curve. An unmatched exit is a
residual the cover exists to report. Exact seed identity proves the two arcs share an
endpoint, not that they are the same curve.

Change these and nothing else:

1. **Check the retrace.** Drop the arc only if its points really lie along the anchored
   arc on the same face pair, in both faces' uv:
   - Measure first and record in `rimbead1.json`: for arc 53 against arc 54, each
     point's distance to arc 54's polyline, split into points inside the chart and
     points past the far seed or outside the chart.
   - Set the bound from that measurement and the arc's march step, with a `// H-3`
     comment saying why. Grade it honestly: this is a float-decided decision.
   - Only the tail past the anchored arc's far seed may deviate, and only by a bounded
     length, also measured. An arc that fails the check stays in, and the row refuses
     as it did.
2. **Make the drop visible.** One `witness::event_by` per dropped arc
   (`// @witness(cover.retrace_dropped)`), plus a `witness::margin` of the largest
   measured distance. Report the counts for the rim-bead row and the monocoque cut.
3. **State what happens to the residual.** `trace.report.unmatched_items`
   (`float_cover.rs`, about :2715) still lists arc 53's unmatched exit. Say in
   RESULT.json whether the dropped arc's residual is still reported, and why the cover
   passes. A residual must not vanish without a recorded reason. Read the code; do not
   infer it from the row passing.
4. **Failure-path tests** in `rimbead1_sliver.rs`, on the predicate directly:
   - an unmatched arc from an anchored seed that **leaves in another direction** is
     kept;
   - the same arc on a **different face pair** is kept;
   - a real retrace with a short overshoot is dropped.
   The first test must fail against 2e2075c3's predicate. Confirm that and record it.
5. **Root cause, report only.** Arc 53 is a return trace from seed 86 that missed seed
   84 by 2.8e-8 in uv and marched on. Say where its seed match was decided and what
   tolerance missed it. Don't change it here: a follow-up packet decides between that
   and this filter.

Also record in RESULT.json whether Stage 0's table came before the fix. The packet asked
for that order, and the table's file time is later than the module's.

Re-run the row, its monocoque count check, and the repscan registry steps. Budget for
this review: ≤ 1 h.
