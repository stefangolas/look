> **SUPERSEDED 2026-10-14 (compression): absorbed into RZ-22a — see the absorbing packet and the ledger row. Do not dispatch.**

# WORK PACKET RZ-22c — leaves: Prism, SectionPrism, TrimPrism

Status: **READY** (authored 2026-10-14; Wave 2). Base: RZ-22b's merge.

```yaml
id: RZ-22c
class: mechanical
crates: [truck123d]
write_allow:
  - truck123d/src/realize/leaf/prism.rs
links: [R1-leaf]
target_level: 1
```

## Task

`build_leaf` + `check_leaf` for the prism family (T0/T1), the shared-edge
discipline as RZ-22a. Prism caps from the section curve; TrimPrism's trim
is an AUTHORED boundary (D3) — the trimmed region's edges are constructed
once and referenced (never re-derived per face). Note the prism conics
currently route through a rational fallback (the BO-065 landing) — keep
that carrier data; R1 consumes patches, the Carrier abstraction (RZ-40)
classifies them later.

## Done-when

As RZ-22a on prism-family fixtures.

## Stop conditions

- TrimPrism's trim curve is not shared-closure-consistent between adjacent
  faces -> STOP; that is T0(b)'s subject and a design fact for RZ-22d's
  authored-edge registry.
