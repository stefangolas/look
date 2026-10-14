> **SUPERSEDED 2026-10-14 (compression): absorbed into RZ-22a — see the absorbing packet and the ledger row. Do not dispatch.**

# WORK PACKET RZ-22b — leaves: Lathe, SectionLathe

Status: **READY** (authored 2026-10-14; Wave 2). Base: RZ-22a's merge.

```yaml
id: RZ-22b
class: mechanical
crates: [truck123d]
write_allow:
  - truck123d/src/realize/leaf/lathe.rs
links: [R1-leaf]
target_level: 1
```

## Task

`build_leaf` + `check_leaf` for Lathe and SectionLathe (T0/T1), reusing
RZ-22a's shared-edge discipline. The lathe's K is authored: profile ring
segments (from the recipe's rational segments) revolved into face bands;
adjacency is AUTHORED (D3) — the τ_col tolerance-interning approach of
`stitch.rs` is exactly what this replaces (E6). Seams: the revolution seam
edge is one edge shared by the two copies of the profile's end faces.

Checker: as RZ-22a plus the axis-contact case (profile touching the
revolution axis — spec §14 Q5): the degenerate cap is part of K or the
recipe refuses `LeafComplexInvalid`'s subject — either way it is EXPLICIT,
never silently welded.

## Done-when

As RZ-22a, on Lathe/SectionLathe fixtures including the mono skin/cavity
profile shapes (RZ-00's dumped fixtures if available — the corpus's
revolved_shell profile shape).

## Stop conditions

- The profile's rational segments cannot close a ring (open profile) ->
  recipe-level refusal, typed, not a weld. STOP if closing it would
  require healing (D9 forbids).
