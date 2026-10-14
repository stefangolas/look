> **SUPERSEDED 2026-10-14 (compression): absorbed into RZ-22a — see the absorbing packet and the ledger row. Do not dispatch.**

# WORK PACKET RZ-22e — leaves: Member, Filleted

Status: **READY** (authored 2026-10-14; Wave 2). Base: RZ-22c's merge.

```yaml
id: RZ-22e
class: mechanical
crates: [truck123d]
write_allow:
  - truck123d/src/realize/leaf/member.rs
  - truck123d/src/realize/leaf/fillet.rs
links: [R1-leaf]
target_level: 1
```

## Task

`build_leaf` + `check_leaf` for the remaining two recipe families (T0/T1,
shared-edge discipline as RZ-22a): Member (the structural profile family)
and `Recipe::Filleted` (the N3 rewrite target — the fillet's blend patches
are part of the leaf's authored K; the fillet radius must satisfy the
authored-edge incidence, else typed refusal).

## Done-when / Stop conditions

As RZ-22a on member/fillet fixtures. Stop: a fillet radius that swallows
an edge's adjacent faces entirely (the blend has no domain) → typed
refusal; never shrink the radius to force success (D9).
