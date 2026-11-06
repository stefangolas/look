# WORK PACKET HEADREST-1 — the loft end-cap triangles stop skin + headrest at R3

Status: **READY** (2026-11-05). Owner: "Fix the headrest caps and rim-bead
slivers, then fuse the 13 bodies and composites" (the rim bead is a separate
packet).

Measured (GM-2B dump, `f1/grown/headrest_shoulder_skin`; the mirror row has the
same shape):
- R3 stops: `ClassificationParity (Inconclusive)`, cover tier `incomplete`,
  `carrier-refused=19`, every other exclusion class 0.
- Excluded on leaf 1 (headrest): faces **196-207** and bands **0, 12**. Excluded
  on leaf 0 (skin): bands **2134-2138**.
- Faces 196-207 are the end-cap fan at x = -1330: loops `[27, i, i+1]`, all
  sharing vertex 27. `cap` (`truck123d/src/realize/leaf/loft.rs:602`) builds them
  with `triangle_net` (:588), a degree (1,1) net whose `c` row is collapsed. So
  each one has an edge of zero length in the chart and a zero Jacobian along it.
- Arcs exist on the bands: arc 0 runs on leaf 0 face 2134 with partner leaf 1
  face 0. So bands 0/12/2134-2138 carry certified transversal contact.
- Pairs: 65 certified transversal; 231 "no transverse contact could be certified
  within the search budget"; 16 with cause `R2-contact`.

The first question is which predicate refuses each of the 19 cells. **Do not
assume the Jacobian is the cause for all of them,** and do not assume the bands
share the caps' mechanism.

**Compute budget: ≤ 2 h, a hard stop.**

```yaml
id: HEADREST-1
class: geometry
crates: [truck-shapeops, truck123d]
needs: [EC-1, G-6, GM-2B]
links: [R1-leaf, R2-contact, R3-split]
target_level: 2
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/contact.rs
  - vendor/truck/truck-shapeops/src/boolean/float_cover.rs
  - vendor/truck/truck-shapeops/src/boolean/carrier_bspline.rs
  - vendor/truck/truck-shapeops/src/boolean/cap_chart.rs
  - vendor/truck/truck-shapeops/src/boolean/mod.rs
  - truck123d/src/realize/leaf/loft.rs
  - truck123d/tests/headrest1_caps.rs
  - truck123d/tests/g6_mixed_loft_nets.rs   # owner-approved re-pin of capped-leaf witnesses, 2026-11-06
  - loop/geomap/f1__grown__headrest_shoulder_skin/headrest1.json
  - loop/registry/**
budget: {turns: 90, ctx_tokens: 320000}
```

House rules:
- Every cargo invocation goes through the queue. `CARGO_BUILD_JOBS=2`. Run tests
  with `--profile quick`. Never run the full suite.
- **G9:** `loft.rs` and any other over-cap file may not grow. New logic goes in
  the new module `boolean/cap_chart.rs` (H-1: `#![deny(clippy::unwrap_used)]`).
- `// H-3` on the same line as any float literal.
- **Build first, with a recorded grade.** A float-decided or snapped decision is
  allowed, and must be reported as exactly that. Never report it as certified.
- **Never loosen a gate or a refusal to get green.** A cell that is still not
  decided must stay a typed refusal. Do not drop an exclusion to make parity pass.
- **Must not regress the cut:** `f1/monocoque` still constructs with the same face
  and triangle counts (3,570 faces, 18,038 triangles), or you explain any change.
- **Registry:** after your last code change, run `cargo build --profile quick -p
  repscan`, then `repscan --check`. Review each new site in RESULT.json; then
  `--write-counts`, `--emit-dataflow`, `--emit-boolean-census`, `--emit
  loop/registry/registry.json`; commit `loop/registry/`. If only line numbers
  moved fail-open tags, rebuild those files' `failopen.toml` entries from
  `--suggest-failopen` and show the total is unchanged.
- RESULT.json at the worktree root, **not committed**. Commit your work.

## Steps

**Stage 0: name the predicate (no behaviour change).** Reproduce on
`f1/grown/headrest_shoulder_skin` through `truck123d/tests/geomap_rows.rs` (the
tree in `loop/geomap/rows.json`). For each of the 19 cells, record in
`headrest1.json`: the leaf, the face, whether it has arcs or was trace-free, the
exact failure (eval, enclose, jet, or incidence, with its message), and the code
site. Put the result in one of the bins below **before** writing a fix.

**Stage 1: the fix, for the bin Stage 0 found.**
- Caps: give the cap triangle a chart with no collapsed edge for R2 and R3. It is
  a planar triangle, so a plane carrier, or a barycentric chart in
  `cap_chart.rs`, is exact. The face's authored geometry must not change.
- If bands fail for a reason of their own, fix that only if it follows directly;
  otherwise report it as the next blocker with its predicate.

**Stage 2: outcome.** Run the row and its mirror. Record the first refusing stage
and its cause, and how many of the 19 remain.

## Tests (`truck123d/tests/headrest1_caps.rs`)

- **A small real case:** a loft with a collapsed-fan cap, crossed by a box through
  that cap. Before the fix it reports the cap as `carrier-refused`; after it, the
  cap cell is decided. Also assert the failure path: a truly singular cell still
  refuses, typed.
- **Exactness:** the cap chart's image equals `triangle_net`'s image at sampled
  points, within rounding (state the bound with `// H-3`).
- **Row test,** `#[ignore = "measurement tier"]`:
  `f1/grown/headrest_shoulder_skin` gets past R3, or reports the new first
  refusing stage.

## Formal model

- **H1 (measured at L1: the Stage 0 per-cell predicate table):** the 12 cap cells
  fail on the collapsed chart.
- **H2 (measured at L1: the same table):** the 7 band cells fail because they
  neighbour refused caps, or because of a separate predicate that the table names.
- **H3 (measured at L2: the row's first refusing stage):** with the caps decided,
  the row's `carrier-refused` count drops by at least 12 and R3 parity changes.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| caps fail on the collapsed chart; after the fix all 19 clear and R3 passes | the caps were the blocker | merge; report the row's next stage |
| caps clear, the bands still refuse with a named predicate | two mechanisms | merge the cap fix if it regresses nothing; report the band predicate |
| caps clear, R3 parity still fails | parity has another cause | merge if it regresses nothing; report the unpaired cells from the dump |
| the caps fail on something other than the chart | H1 is wrong | STOP; report the predicate before fixing anything |
| the monocoque cut's counts change | the fix reaches beyond these faces | STOP; explain which faces changed |
| a value outside every enumerated class | the map is incomplete | STOP; report |

## Callers (traced 2026-11-05 at 842073a1)

- **Link:** R1-leaf builds the faces (`cap`, `truck123d/src/realize/leaf/loft.rs:602`,
  called from the loft leaf builder). R2-contact classifies each cell in
  `nary_contact` (`vendor/truck/truck-shapeops/src/boolean/contact.rs:64`), through
  `certify_cell` and `pair_outcome` (:847). `upgrade_contacts` feeds the float
  cover. `nary_split` (`boolean/nsplit.rs:45`) is called from
  `truck123d/src/realize/mod.rs:396`, and parity is reported from there.

## Done-when

- Stage 0's table is committed, and the fix (or the STOP) follows from it.
- Tests pass, and the monocoque cut's counts hold.
- The row's first refusing stage and remaining refusals are recorded.
- The registry is regenerated; RESULT.json written; ≤ 2 h.
