# WORK PACKET RZ-40c — Carrier impl: spine-frame sweep

Status: **BOOKED** (authored 2026-10-16; RZ-40 split part 3 of 3; parallel
with RZ-40a/RZ-40b). Base: RZ-40-shim's merge. `needs: [RZ-40-shim]`.

```yaml
id: RZ-40c
class: mechanical
crates: [truck-shapeops]
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/carrier_sweep.rs
links: [R2-contact]
target_level: 1
```

## Task

Fill `carrier_sweep.rs`: the `Carrier` impl for the spine-frame sweep
family (the swept/revolved/extruded leaves — RZ-22b/c's lathe and prism
recipes). Mechanically, this follows RZ-40a's analytic pattern against the
frozen trait: `eval`/`jet` from the sweep's spine and profile; `enclose`
from the spine interval and profile enclosure (sweeps enclose by the
spine's certified range sweeping the profile's certified range); `invert`
via the spine/profile constructive inverses with `ClaimVerdict`; `class`
per the residual-family table. Where a sweep genuinely cannot certify an
operation (e.g. `invert` on a degenerate spine segment), the typed refusal
names it — the walking-skeleton rule, never a guess.

## Checks

- fmt; `check --profile quick -p truck-shapeops --locked` exit 0; the
  shim's contract-pinning tests green.
- A fixture test: one swept leaf pair (a lathe or prism recipe from the
  RZ-22b/c fixtures) through the R2 dispatch produces a real trace set.
- No edits outside the single file. G9 ~800 lines.

## Done-when

The swept family's leaves reach R2 with a real carrier; the shim's
NotBuilt-for-sweep path is gone; everything else behaves identically.

## House rules for this packet

- Every new module in this packet's write set carries
  `#![deny(clippy::unwrap_used)]` at the top of the file (H-1).
- Write `RESULT.json` AT THE WORKTREE ROOT (next to PACKET.md), after your
  final commit, with the commit SHA in it. Nowhere else.
