# WORK PACKET CI-1 — construction-intent census over every row's build script (geometry panel class E)

Status: **READY** (Python only, no kernel build; no write-set overlap with
any kernel packet). Authored 2026-11-02. Spec: `loop/GEOMETRY_PANEL.md`
class E. Owner context: the monocoque's only failing site traced back to its
build script (a straight cavity wall written as collinear points through an
interpolating spline, at the cockpit opening's near-tangent rear end).

```yaml
id: CI-1
class: measurement
crates: [truck123d]
needs: []
links: [R1-leaf]
target_level: 2
write_allow:
  - loop/geomap/intent/**
budget: {turns: 60, ctx_tokens: 220000}
```

House rules:
- Python only. Do not edit `corpus/ttc/**` (the vendored build scripts and
  the door) or any Rust.
- Trace by **wrapping** build123d / OCC calls from your own script before
  importing a tree module (monkeypatching inside your process). Never edit
  the scripts.
- Run every build under `door.py --engine occ`, the OCC baseline, so the
  splines are OCC's exact ones.
- RESULT.json at the worktree root, **not committed**. Commit your work.

## Why

Classes A–C of the panel (edge-realization disagreement, grazing contact,
intersection events) are produced by construction choices that can be read
off the modelling program before any kernel runs. The one failing site on the
monocoque is such a choice. A census over all rows finds the other such sites
before their Booleans are attempted.

## What to measure (per row, every recorded tree under `corpus/ttc/trees/`)

For every **section curve** passed to a loft (`bd.Spline` inside
`surfaces.section_face` / `surfaces.half_section_face`, and any other spline
a tree builds), record its defining points and OCC's curve. Then:

1. **E1 intent runs:** maximal runs of ≥3 consecutive defining points that
   are collinear (or co-circular) within 1e-6 relative to the section's
   size.
2. **E2 realized deviation:** for each run, the maximum distance between
   OCC's spline and the intended line or arc over the run's spans, 64
   samples per span. Report it in units of tau_in = 0.1 and in model units.
3. **E3 loft sampling:** for every loft, per station interval:
   - Δx (or the station spacing along the loft path);
   - the change in section shape: max point displacement between matched
     defining points / Δx;
   - flag intervals where the change rate exceeds 2× the loft's median.
4. **E4 near-tangent placement:** for every Boolean the script performs
   (`cut`, `fuse`, `intersect`), the minimum distance between the tool's and
   the target's faces where they do NOT intersect, and, where they do, the
   minimum dihedral angle along OCC's intersection edges (sampled). Flag
   minimum distance < 5·tau_in or dihedral < 10°.
5. **E5 degenerate inputs:** spans shorter than tau_in; sections whose
   width is below 5·tau_in; repeated defining points.

Output `loop/geomap/intent/<row>.json` (schema `ci1/1`: per row, per loft,
per section, per finding, with station x, point indices, value, bin) and
`loop/geomap/intent/SUMMARY.json` (per row: counts per E-class, the worst 10).
Deterministic.

## Known-answer control (must pass before any claim)

On f1/monocoque, the cockpit trough cutter (`mono_tub._cavity`):
- the station x ≈ −565.92 must carry an **E1 run on the vertical wall**
  (`_cavity_pts`: points `(cw, z0 .. 760)`);
- that run's **E2 deviation must be 0.335 ± 0.01** (GM-3 / GM-4 measured
  0.335 on cavity edge 182–183);
- and the cut `surfaces.cut(skin, _cavity())` must carry an **E4 flag** near
  the cavity's rear end (x ≈ −500 to −600).

If the control fails, stop and report: the census cannot see its own
incident.

## Formal model

- **Claim (relative):** every intent run and near-tangent Boolean in the
  traced calls is reported. Builds that do not go through the wrapped calls
  are not seen; count them per row (`untraced_calls`).
- **Hypotheses, bound to measurements:**
  - H1 (the control) the monocoque site is found with the measured
    deviation;
  - H2 (measured at L1) E1/E2 findings above 1·tau_in occur in fewer than
    20% of sections across all rows (if not, intent defects are pervasive
    and the edge-curve design must assume them everywhere);
  - H3 (measured at L1) every row whose Boolean currently refuses at R2–R4
    has at least one E2 ≥ 1·tau_in or E4 flag within 50 model units of its
    refusal site. Refusal sites: f1/monocoque (cavity edge 182–183), and the
    others from GM-2 when it has landed; otherwise record "untested".

## Observables

- **L0:** the control.
- **L1:** SUMMARY.json over all rows: counts per class, the worst 10 per
  class, `untraced_calls`.
- **L2:** H3's table, one row per refusing row: its nearest E-finding and
  the distance.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| control passes; H2 holds; H3 holds | construction intent predicts failure sites | PANEL-1 uses E as the source of the risk-site prior; the edge-curve design treats intent runs as exact primitives |
| H2 fails (intent defects everywhere) | interpolating splines through intended primitives are the norm | the edge-curve design must reproduce OCC's spline exactly, not the intended primitive; report the share |
| H3 fails for a row | that row's failure is not construction-borne | it goes to GM-2's contact layer for diagnosis |
| control fails | the tracer misses the calls the monocoque uses | stop; report which call escaped |
| all hypotheses hold, conclusion fails (a refusing row's nearest E-finding is far from its refusal) | the tracing or the distance join is wrong | report the row and the join |
| a value outside every enumerated class | the map is incomplete | STOP; report |

## Anchors (verified 2026-11-02; count exact, `rg -c`)

| file | pattern | expect |
|---|---|---|
| `corpus/ttc/trees/f1/src/lib/mono_tub.py` | `def _cavity_pts\(` | 1 |
| same | `def _cavity\(` | 1 |
| `corpus/ttc/trees/f1/src/lib/surfaces.py` | `def half_section_face\(` | 1 |
| same | `def section_face\(` | 1 |
| `corpus/ttc/door.py` | `--engine` | 3 |

If a count differs, STOP: `ANCHOR_MISMATCH`.

## Done-when

The control passes; L1 and L2 recorded; outputs deterministic (two runs,
same sha256); RESULT.json with the outcome row and H2/H3 results; work
committed.
