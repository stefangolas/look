# WORK PACKET RZ-22d — leaves: Loft (the critical path)

Status: **READY** (authored 2026-10-14; Wave 2; the program's largest
single risk per spec §11). Base: RZ-22c's merge. `needs: [RZ-00]` — the
real mono loft fixtures are this packet's acceptance data.

```yaml
id: RZ-22d
class: design
crates: [truck123d]
write_allow:
  - truck123d/src/realize/leaf/loft.rs
links: [R1-leaf]
target_level: 1
```

## Task

`build_leaf` + `check_leaf` for Loft (T0/T1) — the recipe family the mono
row actually uses and the one the stitcher's τ_col interning was
compensating for (E6). Design (pre-made judgements):

1. The loft's K is AUTHORED from the station curves: longitudinal edges
   are the interpolated isoparameters at shared parameters; transverse
   edges (the section curves at each station) are constructed ONCE and
   referenced by both adjacent bands (D7 identity — the anti-τ_col).
2. Faces are B-spline patches from the lofting itself; adjacency is the
   authored band structure, never inferred from geometry.
3. RZ-00's outcome table routes the start: topology-failure → build from
   shell closure; geometry-failure → begin from patch regularity
   certification (T0(c)) on the dumped fixture; extraction-failure → the
   fixture names `boundary.rs::extract_local_patches`'s defect.
4. `check_leaf` as RZ-22a, plus: per-edge consistency certificate (each
   shared edge's two referencing faces agree on the edge's geometry
   identity, not its coordinates-within-τ).

## Five sections (compact)

1. **Claim.** The mono loft leaves realize with authored topology — the
   skin/cavity fixtures build closed, oriented, checked solids with NO
   tolerance interning.
2. **Chain.** L1 authored K -> L2 patches regular (T0(c)) -> L3
   check_leaf green on fixtures -> L4 the mono row's leaves pass R1.
3. **Observables.** check_leaf verdicts per fixture; zero distance-based
   interning in the file (grep-asserted, G4-adjacent).
4. **Outcome table.** (a) fixtures pass -> R2 contact work is unblocked on
   real lofts. (b) a fixture fails T0(a)/(b) -> the recipe's authored
   adjacency is wrong; the failure names the edge — file against the
   recipe extraction, do NOT heal (D9). (c) fails T0(c) regularity ->
   `LeafPatchIrregular`'s subject (D4 kind); the certifier's gap is the
   next packet.
5. **Real-data run.** The RZ-00 fixtures (mono skin + cavity lofts)
   through build_leaf + check_leaf in cargo tests; the mono row census
   once R2–R6 exist (not this packet's bar).

## Done-when / traps

fmt/check/tests `-j 2` shim; fixtures green; G9 (≤1,500 lines). The math
is the risk: budget for checker-driven iteration; if T0(c) certification
needs a new numerics capability, STOP with the named gap (that is
truck-certified scope, a separate packet).

## Stop conditions

- Certification of patch regularity requires new truck-certified
  mathematics -> STOP, name the capability (do not approximate).
- The loft recipe's stations are inconsistent (non-corresponding
  parameterizations) -> typed refusal naming the stations; never resample
  to force correspondence (D9).
