# WORK PACKET CORR-1 — why 29% of the built monocoque's area disagrees with OCC: operand mismatch, oracle artefact, or a wrong label

Status: **READY** (2026-11-05). Owner: "Yeah do all that". After EC-1 the
monocoque cut constructs, but M3 (the independent label oracle) puts
**1,061 fragments, 28.96% of fragment area, in bin C**. Bin C means the
three-axis ray-parity test against the other operand agrees with itself and
disagrees with containment in OCC's reference mesh of the same cut. Before
EC-1, bin C was 0.57%, but that figure only covered the 55 labelled
fragments; 3,954 were unlabelled because R4 refused.

**Measurement only. No kernel code changes.** Python over existing dumps and
tables.

**Compute budget: ≤ 1 h, a hard stop.** No cargo run is needed. If you think
one is, STOP and say why.

```yaml
id: CORR-1
class: measurement
crates: [truck123d]   # measurement-only (python); named so verify can run its gates
needs: [EC-1, GM-2B]
links: [R1-leaf, R4-classify]
target_level: 2
write_allow:
  - loop/geomap/corr1/**
  - loop/geomap/f1__monocoque/corr1.json
budget: {turns: 60, ctx_tokens: 240000}
```

House rules:
- No kernel, test or registry edits. Scripts go in `loop/geomap/corr1/`, each
  with a `--selftest` on known-answer inputs (the GM-4 script pattern).
- Read, never rewrite, the existing M-scripts (`loop/geomap/gm4/*.py`).
- RESULT.json at the worktree root, **not committed**. Commit your work.

## Inputs (all present; read-only)

- Dumps, in the **main checkout** (git-ignored, so not in your worktree;
  read them by absolute path):
  - `C:/Users/stefa/look/loop/geomap/cache/f1__monocoque/ec1_gm4.json.gz`: the
    post-EC-1 gm4 dump. It carries the M3 inputs: per-fragment ray-parity
    axes and `occ_stl` containment.
  - `C:/Users/stefa/look/loop/geomap/cache/f1__monocoque/gm2b_dump.json.gz`:
    the GM-2B layered dump of the same cut.
- Tables, in your worktree, `loop/geomap/f1__monocoque/`:
  - `faces.csv`: per face, including `proxy_deviation`;
  - `edges.csv`: per shared edge, including `side_gap` and `side_gap_ok`;
  - `fragments.csv`, `worst_faces_trim_surface_corner_gap.csv`, and
    `ec1.json`, which holds EC-1's bin table and the bin C top 10.
- `loop/geomap/gm4/m3_label_oracle.py` (the bin definitions) and `common.py`.

## The question, as three exclusive classes per bin C fragment

1. **C-operand: our operand surface is not OCC's surface there.**
   - The fragment's face has a large surface-to-reference distance (the
     F metric, or a direct sample: face points versus the STL), **or** it
     borders a shared edge whose two faces' surfaces are more than τ apart
     (GEO-004).
   - Then "inside OCC's solid" and "inside ours" can differ although the
     Boolean is right.
2. **C-oracle: the oracle is unreliable at that fragment.**
   - A ray-parity sample point lies within a few τ of an open seam, or the
     three axes agree only after a near-graze.
   - Or the STL containment point is within the STL's chordal error of the
     reference surface. Report which, with the distances.
3. **C-label: neither applies.** Our surface is within τ of OCC's there, no
   seam is near, and the oracle is clean, yet the label disagrees. This is a
   real classification or selection error in our result.

Assign each bin C fragment to exactly one class by that precedence. Report
counts and **area** per class, the 10 largest per class (fragment, leaf,
face, area, the distances that decided it), and per-leaf (skin / cavity)
splits.

Also report, for context:
- the area-weighted bin table per leaf;
- how many bin C fragments lie on faces with `proxy_deviation` > 1τ,
  > 10τ and > 50τ;
- whether bin C clusters near the 356 over-τ shared edges, as a histogram of
  distance to the nearest over-τ edge;
- for bin A (agree), the same distances, as the control.

## Formal model

- **H1 (the leading hypothesis):** most bin C area is C-operand. Our leaves
  differ from OCC's solid, so a correct Boolean on our operands disagrees
  with OCC's Boolean on its operands.
- **H2:** C-label is a small minority of the area.
- **Control:** bin A fragments, which agree, should be far from open seams
  and on faces with small deviation more often than bin C fragments. If bin
  A looks the same as bin C on these distances, the distances don't explain
  C.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| C-operand ≥ 80% of bin C area, C-label < 5% | the Boolean is right on our operands; the operands differ from OCC | fix the leaves (GEO-004 at leaf build: the chord-vs-spline edges, the 126 mm seams); M3 stays the yardstick |
| C-label ≥ 20% of bin C area | a real classification or selection error | report the clusters; the classify/select fix packet comes next |
| C-oracle ≥ 30% | the yardstick is unreliable near seams | report; a better oracle (finer STL, seam-aware sampling) before any fix |
| the bin A control shows the same distances as bin C | distances don't explain bin C | STOP; report; re-diagnose |
| all hypotheses hold, conclusion fails (classes sum wrong, or the area doesn't reconcile with EC-1's bin table) | an implementation bug in the scripts | fix it; report |
| a value outside every enumerated class | the map is incomplete | STOP; report |

## Callers

- **Link:** none (measurement over dumps). No production caller.

## Done-when

- The scripts and their `--selftest` are committed in `loop/geomap/corr1/`.
- `loop/geomap/f1__monocoque/corr1.json` is committed with the per-class
  counts and areas, the top 10s, the control comparison, and the outcome
  row.
- The bin C area reconciles with EC-1's table (2,148,612.68 model units², ±0.1%).
- RESULT.json written; ≤ 1 h.
