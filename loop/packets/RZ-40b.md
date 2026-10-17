# WORK PACKET RZ-40b — Carrier impl: B-spline+rational, and the H1 typed refusal

Status: **BOOKED** (authored 2026-10-16; RZ-40 split part 2 of 3; parallel
with RZ-40a/RZ-40c). Base: RZ-40-shim's merge. `needs: [RZ-40-shim]`.

```yaml
id: RZ-40b
class: design
crates: [truck-shapeops, truck123d]
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/carrier_bspline.rs
  - truck123d/src/atlas/tangent_cone.rs
links: [R2-contact]
target_level: 1
```

## Task

Two deliverables, one packet (they share the certificate machinery):

1. **The B-spline+rational `Carrier` impl** (the RZ-22d loft leaves'
   family — the one every F1/hypercar row waits for): `eval`/`jet` over
   the B-spline patches; `enclose` via Bernstein/interval bounds over the
   patch; `invert` returns `ClaimVerdict` and refuses uncertifiable cases;
   `class` per the residual-family table. Rational weights follow P1's
   admission rule from the theory adjudication (denominator zeros are the
   obstruction; `inf|W| > 0` admits; negative weights normalize by −1 —
   the RegularChart certificate machinery from RZ-29's seam is the
   primitive).
2. **The H1 conversion** (transferred from RZ-30 by amendment 2, deferred
   there by the worker's accepted analysis): replace
   `certified_tangent_cone`'s `debug_assert!` (tangent_cone.rs:248-252)
   with the typed refusal at the exact site. RZ-26 measured the assert
   panicking on 138/233 real pairs in dev and being compiled out
   (silently unsound) in release. The typed refusal's kind joins the
   realize taxonomy (existing kinds only — if a new kind is required,
   STOP and name it; the taxonomy is frozen at RZ-10's 17 kinds plus the
   spec 6.3 additions).

## Checks

- fmt; check both crates; the shim's contract-pinning tests green.
- A real-pair fixture: a dumped spline leaf pair (RZ-00's mono fixtures)
  through the R2 dispatch produces certified components or typed
  refusals — 0 panics (the RZ-26 defect class is closed at the site).
- The 138 dev-panic pairs from RZ-26: each must now produce either a
  certified result or the typed refusal — the registry Mutex can no longer
  be poisoned by a panic path (no `catch_unwind` band-aids; the refusal is
  at the site).
- No edits outside the two files. G9 ~900 lines.

## Done-when

Spline-carrier faces stop refusing at R2 for certificate-capable pairs;
the H1 assert is gone from the codebase; the census mono row's next refusal
is past R2-contact for spline pairs.

## House rules for this packet

- Every new module in this packet's write set carries
  `#![deny(clippy::unwrap_used)]` at the top of the file (H-1).
- Write `RESULT.json` AT THE WORKTREE ROOT (next to PACKET.md), after your
  final commit, with the commit SHA in it. Nowhere else.
