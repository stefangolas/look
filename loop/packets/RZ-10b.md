# WORK PACKET RZ-10b — the six §6.3 refusal kinds (the D4 amendment)

Status: **BOOKED** (authored 2026-10-14; gates on decision D4 in
`docs/CSG_REALIZATION_OWNER_DECISIONS.md` — flip to READY on approval).
Base: RZ-10's merge.

```yaml
id: RZ-10b
class: mechanical
crates: [truck-epistemics]
write_allow:
  - vendor/truck/truck-epistemics/src/realize.rs
links: [R9-marshal]
target_level: 1
```

## Task

Add exactly the six kinds of spec §6.3 to `RefusalKind`, each with its
stated backing and raising stage, plus unit tests pinning: (i) serde per
variant, (ii) `property_of` returns the right PropertyId per raising stage
(R1→P1 for kinds 2–3, R4→P2 for 4–5, R6→P1 for 6), (iii) exhaustive match
compiles (no wildcard arms anywhere — a new variant must break every match
site in-crate, which is the point of the closed vocabulary).

D4's sub-question (ii) is answered by construction: kinds 4–5 are
Inconclusive because they certify an UPSTREAM incompleteness (a missing
trace), not a property of the geometry; kind 1 is NotBuilt because it says
nothing about the object; kinds 2 and 6 are Disproven with witnesses.

## Done-when / traps

As RZ-10 (same house rules). Stop: if any match site in-crate already
wildcards RefusalKind, G6 (RZ-13) is not yet landed — STOP and report the
site list; do not add the variant past a wildcard.

H-1 (house rule): any NEW module this packet creates carries #![deny(clippy::unwrap_used)] at the top (the GATE-1 round-trip trap; unwraps are refusals waiting to happen).
