# WORK PACKET EC-0 — causal test of the slit mechanism: subdivide cavity edge 182–183 (and its mirror) along the true curve, rerun the unchanged cut

Status: **BLOCKED until GM-2A lands** (reads the gm4/1.1 dump fields).
Authored 2026-11-03; owner: "Yeah keep going" to the intervention-probe
proposal. **An experiment, not a fix**: it changes the INPUT of one test run,
never the pipeline.

```yaml
id: EC-0
class: measurement
crates: [truck-shapeops, truck123d]
needs: [GM-2A]
links: [R1-leaf, R3-split, R4-classify]
target_level: 3
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/geomap.rs
  - truck123d/src/realize/mod.rs
  - truck123d/tests/ec0_edge_intervention.rs
  - loop/geomap/ec0/**
  - loop/geomap/f1__monocoque/ec0.json
budget: {turns: 70, ctx_tokens: 260000}
```

House rules:
- Every cargo invocation goes through the queue. `CARGO_BUILD_JOBS=2`.
- **No production behaviour change:** the g2 real-cut lines (`G-2 `,
  `G-3C cover:`, `G-3C2 `, `G-3B R3:`, `G-8 `) are byte-identical before and
  after on the UNMODIFIED operands.
- In `realize/mod.rs` add only one read-only accessor next to
  `gm4_cover_dump`. It returns the cut's leaves (and raw leaves) WITHOUT
  running R2, so the test can modify them and then run the same pipeline
  entry.
- `nary.rs` and `nclassify.rs` are over their G9 size cap: do not edit them.
  If a needed constructor is not public, record `SPEC_GAP` with the item
  and stop.
- `// H-3` on the same line as any float literal in a test.
- Dumps go to `loop/geomap/cache/` (git-ignored), never committed.
- rustfmt changed files only. RESULT.json at the worktree root, **not
  committed**. Commit your work.

## Why

Measured so far on the monocoque cut:
- GM-4 M1: the 2 slit ends share one identity on both faces, so the
  identity hypothesis is refuted. M4: the R4 conflict is the slit (W-SLIT).
- GM-2A M6: the crossing at the slit ends is transversal (85.6°, not
  grazing, H-27 refuted) and lands inside the chord–curve sliver on the
  partner-bulge side (T-SLIVER). 53 of the 130 harmless ends are also
  T-SLIVER.
- So the sliver is necessary-looking but not shown to be causal, and two
  explanations in a row were wrong.

An intervention settles causation where correlation could not: remove the
sliver at the failing edge only, run the unchanged cut, and see whether the
slits and the R4 conflict go away.

## The intervention (test-side only, in `geomap.rs` + the test)

Rebuild leaf 1 (the cavity) with **authored edge 182–183 and its mirror
195–196 subdivided into k spans along the TRUE boundary curve**:
- Insert k−1 new vertices on each edge. Each one is the incident face's
  surface evaluated at the k-th division of the edge's uv side (which lifts
  to the true curve).
- Add the matching uv entries to BOTH incident faces' loops and their net
  `loop_uv`. The faces are 139/140 and 153/154; check the incidence in the
  dump.
- Rebuild through `LeafBoundary::from_parts_with_nets` and
  `LeafSolid::from_boundary`, which run the incidence audit. A rebuild the
  audit refuses is reported, not forced.
- Run the cut through the same entry the g2 test uses, then the GM-4
  exporter, then M1/M4/M6.

**Doses:** k ∈ {1 (the identity control: must reproduce GM-2A byte-for-byte),
2, 4, 8, 16}. Report each dose's realized max chord sagitta on the two
edges. It is expected to fall as about 1/k²: from 0.335 to about 0.084,
0.021, 0.005, 0.0013.

**Negative control:** subdivide instead ONE harmless T-SLIVER edge from
GM-2A's population, at k = 8. Pick the one with the largest
`chord_sagitta`.

## Measurements per dose

- the slit count (GM-4's 158 on the mono cut);
- the slit-end count in M1;
- the R4 outcome: refused (at what) / passes R4 / later stage;
- the M4 witness bins, if R4 still refuses;
- the M6 bins of the new seeds on the subdivided edges;
- R3's `unpaired` / `foreign_ids`, and the M5 weld (W1, W2);
- the wall time.

## Formal model

- **H-28 (causal):** the slits and the R4 conflict are caused by the
  chord–curve sliver on edge 182–183 / 195–196. Prediction:
  - at k = 1, GM-2A's numbers exactly (identity control);
  - the slits on faces 140/153 disappear once the sagitta < tau_in
    (k ≥ 2 at 0.084 < 0.1);
  - R4 no longer refuses on 3992/3993;
  - the negative control changes nothing on faces 140/153.
- If H-28 holds, an authoritative edge curve (EC-1) is SUFFICIENT for the
  monocoque's slits. If it fails, the sliver is not causal: the
  measurement-to-fix chain must stop and re-diagnose before EC-1.

## Observables

- **L0:** the g2 identity on the unmodified operands; the k = 1 control
  equals GM-2A.
- **L1:** the dose table (k, sagitta, slits, R4 outcome, witness bins,
  W1/W2).
- **L2:** the negative-control row.
- **L3:** wall time per dose.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| slits → 0 and R4 passes once sagitta < tau_in; control unchanged | the sliver on this edge is causal (H-28) | EC-1 = authoritative edge curve; the expected first effect is the mono cut passing R4 |
| slits → 0 but R4 still refuses at another site | the sliver was one defect; a second exists | M4 on the new refusal; EC-1 still needed, plus the new site |
| slits shrink but not to 0 at any k | the deviation contributes, but is not the whole mechanism | report the residual slits' M1/M6 rows |
| slits unchanged at every k | the sliver is NOT causal | STOP: re-diagnose before EC-1 (the hidden variable is elsewhere) |
| k = 1 differs from GM-2A | the rebuild path is not neutral | STOP: fix the experiment, not the kernel |
| the incidence audit refuses the subdivided leaf | the rebuild breaks an invariant | report which; try the subdivision on a copy of the face net |
| all hypotheses hold, conclusion fails (slits vanish but the cut refuses earlier, at R1/R2) | the intervention perturbed something upstream | report the stage and cause |
| a value outside every enumerated class | the map is incomplete | STOP; report |

## Callers (traced 2026-11-03)

- **Link:** none completed. It is an experiment over R1 input → R3/R4 on
  the monocoque cut.
- **Production caller:** none, by design. The new accessor sits next to
  `realize::gm4_cover_dump` (`truck123d/src/realize/mod.rs:302`), and the
  experiment next to `geomap::gm4_cover_dump`
  (`vendor/truck/truck-shapeops/src/boolean/geomap.rs:5807`). Both are called
  only from `truck123d/tests/ec0_edge_intervention.rs` (in this write set).
  The leaf rebuild uses the public `LeafBoundary::from_parts_with_nets`
  (`nary.rs:412`) and `LeafSolid::from_boundary` (`nary.rs:576`).

## Anchors (verified 2026-11-03 at the integration head; count exact, `rg -c`)

| file | pattern | expect |
|---|---|---|
| `vendor/truck/truck-shapeops/src/boolean/nary.rs` | `pub fn from_parts_with_nets\(` | 1 |
| same | `pub fn from_boundary\(` | 1 |
| `truck123d/src/realize/mod.rs` | `pub fn gm4_cover_dump\(` | 1 |
| `vendor/truck/truck-shapeops/src/boolean/geomap.rs` | `pub fn gm4_cover_dump\(` | 1 |

If a count differs, STOP: `ANCHOR_MISMATCH`.

## Done-when

The L0 identity and the k = 1 control hold; the dose table and the negative
control are recorded; `cargo check -p truck-shapeops -p truck123d
--all-targets` passes; rustfmt clean; RESULT.json with the outcome row;
work committed.
