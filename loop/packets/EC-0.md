# WORK PACKET EC-0 — causal test of the slit mechanism: one seed split into two arrangement vertices (E) vs the chord sliver (A)

Status: **DONE (experiment, not merged)** 2026-11-04, branch packet/EC-0 @3c5913bc; result loop/results/EC-0.json. Arm 1 causal (R4 passes, realize_tree constructs); arm 3 not causal; arm 2 over-unifies corner seeds (R3 refuses). Was: **READY**. Needs the gm4/1.1 dump, with arc uv
images). Re-planned 2026-11-03 after the audit addendum
(`loop/audits/2026-11-03_slit_evidence.md` §9).

Owner: "Yeah keep going". **An experiment on a throwaway branch: it is never
merged.** The orchestrator adjudicates by the outcome table, not by verify.

```yaml
id: EC-0
class: measurement
crates: [truck-shapeops, truck123d]
needs: [GM-2A]
links: [R2-contact, R3-split, R4-classify]
target_level: 3
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/face_arrangement.rs
  - vendor/truck/truck-shapeops/src/boolean/float_cover.rs
  - vendor/truck/truck-shapeops/src/boolean/float_trace.rs
  - vendor/truck/truck-shapeops/src/boolean/geomap.rs
  - truck123d/src/realize/mod.rs
  - truck123d/tests/ec0_edge_intervention.rs
  - loop/geomap/ec0/**
  - loop/geomap/f1__monocoque/ec0.json
budget: {turns: 70, ctx_tokens: 260000}
```

House rules:
- Every cargo invocation goes through the queue. `CARGO_BUILD_JOBS=2`.
  Run every test with `--profile quick` (never the dev default: unoptimized
  geometry turns a minute into an hour).
- **Each arm is its own commit** on this branch, so arms can be compared and
  reverted. Arm 0 (instrumentation) must leave the g2 real-cut lines
  (`G-2 `, `G-3C cover:`, `G-3C2 `, `G-3B R3:`, `G-8 `) byte-identical.
- Dumps go to `loop/geomap/cache/` (git-ignored), never committed.
- `nary.rs` and `nclassify.rs` are over their G9 size cap: do not edit them.
- `// H-3` on the same line as any float literal in a test.
- RESULT.json at the worktree root, **not committed**. Commit your work.

## The finding to test (audit §9)

In cavity face 140's DCEL, seed index 4 (identity 4611686018427387908, on
SKIN edge 1324–1392, inside cavity face 140) is **two vertices**:
- the two arcs meeting there, arc 44 (skin 1324) and arc 40 (skin 1323),
  each computed their own uv image of the seed on face 140;
- |Δu| = 1.08e-12, which exceeds `POINT_TOL = 1e-12`, so `build_dcel`'s
  `canonical_points` did not merge them;
- face 153 is the same at seed index 6.

Of the 48 seeds lying inside a partner face, 46 have bit-identical per-arc
uv, and the 2 with gap > 1e-12 are exactly the failures.

## Arms

0. **Instrument (no behaviour change).** For seeds 4 and 6, record where
   each arc's endpoint uv on the partner face comes from:
   - the function and route (stored seed uv, inversion of the model point,
     traced polyline end, snap);
   - the Newton start and iteration count, if an inversion.

   Do the same for 3 of the 46 bit-identical seeds as controls. Answer:
   why do these two differ?
1. **Tolerance probe (E, causal).** Set `POINT_TOL` to 2e-12 in
   `face_arrangement.rs` only, rerun the cut and dump, and run
   M1/M3/M4/M5/M6. A crude intervention, done only to test causation.
2. **Identity-keyed merge (E, causal, the design candidate).** With
   `POINT_TOL` back at 1e-12: before `build_dcel`, unify arc endpoints that
   carry the same seed identity to ONE uv (the seed's own partner-face uv
   if it has one, else the first arc's). Rerun.
3. **Chord control (A).** On the arm-0 code, subdivide cavity edge 182–183
   and its mirror 195–196 into k = 8 spans along the true curve (insert
   vertices = the face surface at the uv side's divisions; add their uv to
   both incident faces' loops and nets; rebuild via
   `LeafBoundary::from_parts_with_nets` + `LeafSolid::from_boundary`, in
   `geomap.rs` / the test). Rerun.

Per arm, report:
- face 140/153 DCEL duplicate-vertex count;
- the slit count (`slit_drops_at_face` on 140/153; 158 at base);
- the R4 outcome: refused (where) / passes / reaches R5 or R6;
- the M4 witness, if R4 still refuses;
- R3 `unpaired` / `foreign_ids`;
- M5 W1/W2;
- wall time.

## Formal model

**H-30 (causal):** the slits and the R4 conflict are caused by one seed
becoming two arrangement vertices (a uv gap > POINT_TOL between per-arc
inversions). Predictions:
- arm 1 and arm 2 each give 0 duplicates and 0 slits, and R4 no longer
  refuses on 3992/3994 (it passes, or refuses elsewhere: record it);
- arm 3 alone leaves the duplicates and slits unchanged, unless it happens
  to perturb the inversion noise. If it removes them, report the
  per-seed uv gap after it.

**Consequence for EC-1:** if H-30 holds, the fix is identity-keyed
arrangement insertion (a seed's per-face uv computed ONCE and owned by the
seed), not the edge-curve representation. The edge curve stays a separate
correctness item (M3 bin C: 0.57% area vs OCC).

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| arms 1 and 2 remove duplicates and slits; R4 passes; arm 3 changes nothing | E is the slit mechanism; A was co-located only | EC-1 = identity-keyed vertex insertion (seed owns its per-face uv); edge curve booked separately |
| arms 1 and 2 remove the slits but R4 still refuses elsewhere | E was one defect; another site exists | M4 on the new refusal; EC-1 still identity-keyed |
| arm 1 works, arm 2 does not | merging by identity misses a case that the tolerance hides | report which seeds; do NOT adopt the wider tolerance as the fix |
| neither arm changes the slits | E is not causal despite the perfect separation | STOP: re-diagnose |
| arm 3 removes the slits too | the chord perturbs the inversion that splits the vertex (A and E linked) | report the uv gaps after arm 3; EC-1 must cover both |
| arm 0 changes the g2 lines | the instrumentation is not neutral | STOP: fix the experiment |
| all hypotheses hold, conclusion fails (duplicates gone, slits gone, R4 passes, but R6 assembly fails) | a further defect downstream | report the R6 refusal (good news: the row advanced two stages) |
| a value outside every enumerated class | the map is incomplete | STOP; report |

## Callers (traced 2026-11-03)

- **Link:** none completed (an experiment; the branch is not merged).
- **Production chain touched by arms 1–2:** `float_cover` → the per-face
  arrangement `face_arrangement::build_dcel`
  (`vendor/truck/truck-shapeops/src/boolean/face_arrangement.rs:1954`), via
  `canonical_points` (:2259) and `close_points` (:2482), on the real
  monocoque cut. The test caller is
  `truck123d/tests/ec0_edge_intervention.rs` (in this write set), next to
  `realize::gm4_cover_dump` (`truck123d/src/realize/mod.rs:302`).

## Anchors (verified 2026-11-03 at the integration head; count exact, `rg -c`)

| file | pattern | expect |
|---|---|---|
| `vendor/truck/truck-shapeops/src/boolean/face_arrangement.rs` | `pub const POINT_TOL: f64 = 1.0e-12;` | 1 |
| same | `fn canonical_points\(` | 1 |
| same | `fn close_points\(` | 1 |
| `truck123d/src/realize/mod.rs` | `pub fn gm4_cover_dump\(` | 1 |

If a count differs, STOP: `ANCHOR_MISMATCH`.

## Done-when

Arms 0–3 committed separately, with their rows recorded; arm 0's g2
identity holds; RESULT.json with the per-arm table, arm 0's answer (why
these two seeds differ) and the outcome row; work committed. The branch is
NOT merged.
