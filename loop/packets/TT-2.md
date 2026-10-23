# WORK PACKET TT-2 — the Gate-1 certificate checker skeleton (unconditional)

Status: **READY** (authored 2026-10-22; unconditional per build spec §7).
Governing theory: docs/TRACE_TOPOLOGY_THEORY.md §14 (certificate algebra),
§5 (partition identity). Base: current integration/kernel-bg.

```yaml
id: TT-2
class: mechanical
crates: [truck-shapeops]
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/mod.rs
  - vendor/truck/truck-shapeops/src/boolean/cert_check.rs
links: [R2-contact]
target_level: 1
island: true
island_link: R2-contact
```

## Problem

The trace line is about to grow several certificate families (restricted
roots, pairings, separators, joins, the partition identity). The theory's
correctness contract (§18) requires every emitted claim to be CHECKED
from data alone — the checker does arithmetic and comparisons, never
search, and must reject corrupted witnesses. Today the census validates
only its own aggregates; there is no independent checker that a later
arrangement stage (or an external auditor) can run over a certificate
set. TT-2 lands that checker's skeleton and the discipline it enforces
(shall not accept what it cannot recompute), growing one module per
certificate family as the tranches land.

## Task

New module `vendor/truck/truck-shapeops/src/boolean/cert_check.rs` (one
`pub mod` line in mod.rs; island per the assembly-map gate — its
production consumer is TT-4's arrangement, which consumes it at
adoption). **H-1 house rule: the new module carries
`#![deny(clippy::unwrap_used)]` at the top of cert_check.rs.**

1. **Chain checks (over the landed CertifiedTraceChain / TraceLink
   data, nary.rs:780/829)** — recompute, never trust:
   - adjacency: for each consecutive link pair, the guard-box overlap in
     all four parameters recomputes from the stored boxes (TRACE_ADJACENCY_GUARD);
   - enclosure sanity: each link's interval_parameters is a well-formed
     interval box (lower <= upper per axis, finite bounds, the fixed
     parameter degenerate as recorded);
   - footprint consistency: each end's classification (interior /
     boundary-adjacent) recomputes from the stored footprint against the
     owning face's domain — a mismatch is a CHECK FAILURE naming the link;
   - maximality: `maximal_chains` count agrees with the stored
     predecessor/successor indices (no dangling indices, no cycles).
2. **Exclusion-cause checks (over the census's cause records)**: every
   recorded exclusion cause parses to its class vocabulary; counts sum to
   the recorded totals (the classes must sum to the total — the additive
   ledger rule).
3. **The corrupted-witness suite (negative tests, mandatory)**: for each
   check above, at least one deliberately corrupted input is REJECTED
   with a named error: a widened box breaking adjacency, a NaN bound, a
   flipped footprint class, a dangling successor index, a cause count
   that does not sum. A checker that has never failed is untrusted.
4. **Entry point**: `cert_check::check_contacts(&Contacts) ->
   Result<CertReport, CertFailure>` over the landed Contacts type —
   one call, full report (per-family pass/fail counts, failures with
   file:line-locatable link indices). The census does NOT call it yet
   (that wiring rides TT-4); the module's tests are its first consumers.

## Pre-registered outcome table

| Observation | Meaning | Next move |
|---|---|---|
| All checks recompute clean on the synthetic fixture set; corrupted inputs rejected | the skeleton is trustworthy; TT-4 consumes it | book TT-4 adoption (held on PZ-73 + TQ8) |
| A landed certificate family FAILS its own recompute (e.g. a stored chain's guard boxes do not overlap) | a landed emitter records data its own contract forbids — a soundness finding | STOP; register; the emitting tranche is fixed before anything builds on it |
| The Contacts type cannot support recomputation (missing stored data) | the certificate types are under-recording | record the exact missing fields; the amendment goes to the owning type, not around the checker |

## Done-when

- cert_check.rs lands with the chain + cause checks and the full
  negative suite; `check_contacts` compiles over the real Contacts type.
- All shapeops lib tests green including the negative suite; fmt/check
  green.
- RESULT.json at the worktree root naming: the check families, the
  negative cases, and (if run) any real-data outcome.
