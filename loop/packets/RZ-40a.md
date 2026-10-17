# WORK PACKET RZ-40a — Carrier impl: analytic

Status: **BOOKED** (authored 2026-10-16; RZ-40 split part 1 of 3; parallel
with RZ-40b/RZ-40c). Base: RZ-40-shim's merge. `needs: [RZ-40-shim]`.

```yaml
id: RZ-40a
class: mechanical
crates: [truck-shapeops]
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/carrier_analytic.rs
links: [R2-contact]
target_level: 1
```

## Task

Fill `carrier_analytic.rs`: the real `Carrier` impl for the analytic family
(Box, Cylinder, Cone, Sphere, Torus — the RZ-22a leaves) over the frozen
trait from RZ-40-shim. The analytic surfaces certify exactly: `eval`/`jet`
closed-form; `enclose` from the recipe's parameters (interval arithmetic on
constants); `invert` returns genuine `ClaimVerdict`s (the analytic inverse
is constructive — certify it, do not guess); `class` per the spec's
residual-family table. No `NotBuilt` remains in this file except where the
frozen trait has an operation the analytic family genuinely cannot support —
then the typed refusal names it.

## Checks

- fmt; `check --profile quick -p truck-shapeops --locked` exit 0;
  the shim's contract-pinning tests stay green (behavior preservation).
- A fixture test: one analytic leaf pair through the R2 dispatch produces
  a real trace set (the carrier is exercised, not just compiled) — use the
  RZ-24/RZ-00 analytic fixtures.
- No edits outside the single file. G9 ~800 lines.

## Done-when

The analytic family's leaves reach R2 with a real carrier; the shim's
NotBuilt-for-analytic path is gone; everything else behaves identically.

## House rules for this packet

- Every new module in this packet's write set carries
  `#![deny(clippy::unwrap_used)]` at the top of the file (H-1).
- Write `RESULT.json` AT THE WORKTREE ROOT (next to PACKET.md), after your
  final commit, with the commit SHA in it. Nowhere else.
