# WORK PACKET G-2B — march the exact intersection from every dangling arc end (the mesh SSI only seeds)

Status: **READY** (authored 2026-10-30 from G-2's landed result, C-29/C-30,
H-15). Base: integration/kernel-bg at or after G-2's bookkeeping (4ce39958).
Read `docs/CSG_REALIZATION_BUILD_SPEC.md` §16.2 first (the grade contract).

```yaml
id: G-2B
class: design
crates: [truck-shapeops, truck123d]
needs: [G-2]
links: [R2-contact, R3-split]
target_level: 3
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/float_cover.rs
  - vendor/truck/truck-shapeops/src/boolean/float_march.rs
  - vendor/truck/truck-shapeops/src/boolean/mod.rs
  - truck123d/tests/g2_mono_cut_graded_cover.rs
```

House rules: all cargo invocations go through the queue (the `cargo` on PATH
IS the queue shim). The new module `float_march.rs` carries
`#![deny(clippy::unwrap_used)]`. Vendor edits beyond the listed files are a
rejection. Never report a FloatDecided decision as certified; never widen a
test threshold or `tau_in` to get green. **Do NOT run the full
`cargo test -p truck123d --lib` suite** (~72 min; it blocks every slot). Test
scope: `cargo test -p truck-shapeops --lib boolean`, the g2 real-cut test
(twice), `cargo check -p truck-shapeops -p truck123d --all-targets`.

## Context (all measured, G-2 — C-29, C-30)

- G-2 landed the float-cover producer in `float_cover.rs`: exact
  RationalPatch -> NURBS (176/176), upstream mesh SSI
  (`transversal::intersection_curve::intersection_curves`, 156/192 pairs
  return curves), model-space joins at `tau_in = 0.1`, cross-pair chaining,
  the float face arrangement, honest grades.
- On the real cut: 2 crossed faces split, 18 no-curve faces restored
  FloatDecided, **156 stay excluded** ("float arrangement incomplete: n
  dangling ends"). Dangling ends after chaining: **827 interior** (class d,
  up to 28.4 units from any boundary or arc) and **194 near the face's own
  trim but > tau_in** (class c, up to 2.7 units).
- The upstream SSI builds polylines from MESH interference
  (`extract_interference` -> `construct_polylines`), then refines each
  polyline vertex onto both surfaces. Where the two triangle meshes fail to
  cross cleanly (shallow-angle contact — most of a monocoque cut), the
  polyline simply stops. **H-15:** the interior ends are those breaks, not
  ends of the true intersection.

## What OCCT does here (directive rule 6)

OCCT's `IntPatch_WLine` / `IntWalk_PWalking`: start from seed points, then
WALK the exact intersection — step along the tangent (the cross product of
the two surface normals), correct back onto both surfaces with Newton, and
stop on a face boundary, on a closed loop, or on a singular point. The
mesh only seeds. That is this packet.

## Claim (in gap units)

On the real cut through the production path: **class-d (interior) dangling
ends fall from 827 toward 0, and class-c ends fall from 194**; the faces they
blocked are split and leave the excluded list; the cover's excluded count
falls from 156. If the cover reaches 0 excluded, R3 produces Fragments for
the whole cut and R4–R6's verdict is reported verbatim (G-3's input).

## The design

- **A. The marcher** (`float_march.rs`, new): given two exact NURBS surfaces
  (G-2's conversion) and a start `(uv0, uv1)` on both, walk the
  intersection in a given direction:
  - tangent `t = n0 × n1` (normalized; oriented to continue the arc's
    direction at that end);
  - predictor step `h` in model units (adaptive: halve on Newton failure or
    on a turn angle above a bound; grow on easy steps; floor `h_min`, cap
    `h_max` — state the values);
  - corrector: Newton on the 4×4 system `S0(u,v) - S1(s,t) = 0` plus the
    plane constraint `(P - P_pred)·t = 0` (the same system as truck-geometry's
    private `decorators::intersection_curve::double_projection`; use the
    public `truck_base::newton::solve`; copy the formulation, do not edit
    truck-geometry);
  - stop conditions, each a typed `MarchStop`: `LeftDomain` (crossed this
    face's trim boundary — clip and return the exact boundary point by
    bisection on the step), `PartnerDomain` (left the partner face's
    domain — the arc continues on the neighbouring pair, which G-2's
    chaining already handles), `MetArc` (within `tau_in` of another arc's
    point on this face — join there), `ClosedLoop`, `Singular` (|n0×n1|
    below a bound: tangential contact — residual, G-5's territory),
    `StepFloor`, `MaxSteps`.
  - every marched point carries its Newton residual; the marched arc is
    graded `FloatDecided` with eta = max residual (model units).
- **B. Wire it in** (`float_cover.rs`): after chaining, march from each
  remaining class-c and class-d end, outward (continuing the arc). Append
  the marched polyline to the arc; then re-run the existing join/chain and
  the arrangement. An end whose march stops `Singular`/`StepFloor`/
  `MaxSteps` stays a dangling residual with the stop reason itemized.
- **C. Report** the per-end march outcome table (counts by `MarchStop`, max
  eta, max marched length, steps), and dangling ends by class
  before/after.

## Causal chain + observables

- **L1** the marcher is right on known geometry: plane–cylinder and
  cylinder–cylinder (orthogonal, equal radius off-axis) unit tests, marched
  points within 1e-9 of both surfaces, the march reaches the domain
  boundary.
- **L2** on the real cut: march outcomes by `MarchStop` over all class-c/d
  ends; max eta.
- **L3** dangling ends by class before/after marching (G-2's counter is the
  baseline: c=194, d=827).
- **L4** faces split / excluded; cover census and grades.
- **L5** R3: Fragments or the itemized refusal; R4–R6 verbatim if reached.
- **L6** determinism 2x.

## Expected counter ranges (binding; K1)

- The 3832 whole-face Certified leaves are bit-identical (marching touches
  only the 156 excluded faces).
- `certified` stays 3832; `snapped == 0`; every marched arc FloatDecided.
- The 2 already-split faces and 18 restored faces are unchanged.
- Hypothesis-dependent: if H-15 holds, most class-d ends stop `LeftDomain`,
  `PartnerDomain` or `MetArc`. If most stop `Singular`, H-15 is wrong in an
  interesting way (the cut is tangential there) — report, do not tune.

## Controls (binding)

- **Positive:** a synthetic plane–cylinder pair whose mesh SSI is broken
  mid-curve (feed the marcher a truncated arc): marching recovers the full
  curve to both boundaries.
- **Negative 1:** a march started off the intersection (residual above
  `tau_in`) is refused, not snapped.
- **Negative 2:** two tangent surfaces (sphere on plane) stop `Singular`;
  no arc is fabricated.
- **Negative 3:** no marched leaf reports `Certified`.

## Cost model (stated BEFORE the run)

G-2's real-cut test ran in ~35 s. Marching ~1000 ends at <= 2000 steps each
with a 4×4 Newton per step: **under 5 minutes** for the real cut at the
quick profile. Wall > 5x -> STOP, report the per-end step distribution.

## Pre-registered outcome table

| Observation | Meaning | Next move |
|---|---|---|
| excluded 0; R3 Fragments for the whole cut | the cut passes R3; the row moves | G-3 (R4–R6 -> solid, P1, render) |
| excluded falls substantially; a residual remains, dominated by one MarchStop | partial; the residual has one cause | report; book that cause |
| most marches stop `Singular` | the cut is tangential where the SSI breaks (H-15 false) | STOP; report; G-5 (TAN-SNAP) moves ahead of G-3 |
| marching changes a Certified leaf | leak into certified faces | STOP |
| wall > 5x | per-step cost is wrong | STOP; step distribution |

## Task

1. `float_march.rs` (A) + L1 unit tests + the controls.
2. Wiring in `float_cover.rs` (B) + the report fields (C).
3. Extend `truck123d/tests/g2_mono_cut_graded_cover.rs` to print L2–L6;
   run it twice.

## Done-when

- The outcome table has a row filled from real data, quoting L1–L6.
- Controls green; `cargo test -p truck-shapeops --lib boolean` green;
  `cargo fmt` clean on changed files; scoped `cargo check`.
- RESULT.json AT THE WORKTREE ROOT: the march outcome table, dangling
  classes before/after, the cover census, grades, R3 (and R4–R6 if
  reached), determinism, wall; observations separated from hypotheses.
  Commit your work. No file outside write_allow touched.
