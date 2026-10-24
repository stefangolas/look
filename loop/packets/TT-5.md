# WORK PACKET TT-5 — the Stage-A1 exclusion driver: producing the completeness identity

Status: **READY** (authored 2026-10-23; both gates cleared — GO-3
survey: all production-feeding Krawczyk sites matrix-compliant; GO-5:
the certificate stack declares certified RN+ulp with hazards H-1..H-5
BOUNDING this packet, see the declared-hazards section). Governing:
docs/TRACE_TOPOLOGY_THEORY.md §2 (exclusion primitives), §5 (partition
identity), §6 (conditional termination), the TT-3 Addendum (T3.1's
Nonzero primitive + ExclusionRegionCertificate fields), GO-5 §19.
Base: current integration/kernel-bg.

```yaml
id: TT-5
class: mechanical
crates: [truck-shapeops]
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/arrangement.rs
  - vendor/truck/truck-shapeops/src/boolean/nary.rs
  - vendor/truck/truck-shapeops/src/boolean/cert_check.rs
  - vendor/truck/truck-shapeops/src/boolean/carrier_bspline.rs
  - vendor/truck/truck-shapeops/src/boolean/contact.rs
links: [B3-contact, R2-contact]
target_level: 3
```

## Claim (in gap units)

TT-4 measured the frontier: the smallest real crossed pair partitions to
6 Graph leaves + **3,612 TypedU residues (99.83% of leaves)** — the
driver consumes certificates nobody produces. This packet claims: **the
exclusion driver reduces the smallest real pair's TypedU share from
99.83% to a measured residue (target: < 5% of leaves; the residual is
itemized by cause class), and, where the residue reaches zero, the
partition identity (theory §5) is EMITTED as a certificate for that
pair.** The census verdict upgrades from the tier flag to the
certificate where the identity holds.

## Causal chain + observables (one per link, on real geometry)

- **L1** the driver subdivides a pair domain and emits NonzeroWitnesses:
  observable `exclude_cells_generated` + `exclude_accepts` /
  `exclude_rejects` counters in the census line.
- **L2** every generated witness passes `check_exclude` (the landed
  checker — tampered inputs were already proven rejected): observable
  `check_exclude_passes == exclude_accepts`.
- **L3** the A2 partition consumes the Exclude leaves and the TypedU
  share collapses: observable `typed_u_share_of_leaves` before/after on
  the same pair (99.83% -> measured).
- **L4** where TypedU = 0, the completeness identity certificate is
  emitted and `check_partition` accepts it as Complete: observable
  `completeness_certificates_emitted`.

## Cost model (the law — stated BEFORE the machinery ships)

Per-cell exclusion cost: the landed predicate class (Bernstein range
hull over a box; the Krawczyk wrap) — measured at ~2 ms/box order on
the mono pair's R2 stage (10,538 boxes in ~21s of carrier work).
Predicted cell count for the smallest pair's 4D domain: **10^3–10^5
subdivision cells** depending on granularity; predicted wall for the
smallest pair: **seconds to ~3 minutes** at the measured per-cell cost.
The FALSIFYING counter: `cells_subdivided` and the wall per pair are
printed; if the wall exceeds 5x the prediction, the cost model was
wrong — STOP and re-derive before scaling to the full sweep. The
65,536-piece partition budget is re-examined against the measured cell
counts (H-4: budget refusal stays an honest typed outcome).

## Task

1. **The exclusion generator** (arrangement.rs, beside the partition
   driver): over a pair domain, the subdivision loop emits
   NonzeroWitnesses via the landed componentwise Bernstein exclusion
   (certified positive denominator + sign) with the Krawczyk exclusion
   as the second predicate; the bisection stack + Budget semantics come
   from the landed truck-evidence operator. Every generated witness is
   admitted by `check_exclude` BEFORE it enters the cover (the TT-4
   discipline: the checker is the admission authority).
2. **Feed the A2 partition**: Exclude leaves join Graph/TypedU in
   `partition_pair` exactly as TT-4 structured; the driver and the
   partition stay two stages with the checked-witness seam between.
3. **The completeness certificate**: where a pair domain's partition
   reaches zero TypedU leaves, emit the §5 identity as a typed
   certificate (the ExclusionRegionCertificate fields per T3.1 +
   partition record); `check_partition` gains the
   completeness-acceptance branch (a cover with ANY TypedU leaf can
   never be accepted Complete — already enforced; the new branch is the
   positive emission).
4. **The census verdict upgrade**: the census reports, per crossed face
   pair: the certificate (Complete identity) or the itemized TypedU
   residue with DISTINCT cause classes (near-tangency / boundary /
   budget / undecomposed) and the rho_f share — the §17 census
   obligations ride here.
5. **Real-data run (staged)**: the smallest real crossed pair first
   (the TT-4 evidence pair); then the FULL 154-pair sweep — the cost
   question TT-4 deferred, now answered with the driver's counters.

## Declared hazards (GO-5 §19 — BINDING on this packet's outcome table)

- **H-1**: a tolerance-merged vertex or tolerance-accepted closure is
  never promoted to certified incidence.
- **H-2**: adjacency-guard loss under tighter boxes is a typed refusal,
  never disconnection evidence.
- **H-3**: the exclusion margin is sign-sound but NOT a certified
  magnitude — the census reports signs and shares, never the quotient
  as a bound.
- **H-4**: budget exhaustion is an honest typed outcome; survival of a
  budget is not a monotone consequence.
- **H-5**: the sampled 2D arrangement stays structural — the
  completeness identity is claimed in the PAIR domain only (A3 gates
  the face-domain claims, unchanged).

## Pre-registered outcome table

| Observation | Meaning | Next move |
|---|---|---|
| TypedU collapses (< 5%) on the smallest pair; identities emit; the 154-pair sweep completes inside the cost model | Stage A1 works; the covers can go Complete | book TT-6 (the vertical slice) — the endgame |
| TypedU remains concentrated on specific regions (itemized causes) | the honest measured frontier — near-tangency/boundary residue = the TT-7 numbers | the TT-7 commissioning decision goes to the owner WITH these numbers |
| The cell count explodes past the 65,536 budget on real pairs | the granularity/strategy question | report; the driver's subdivision strategy amends (coarser cells with per-cell certificates, or the budget revisits) |
| Wall > 5x the cost-model prediction | the cost model was wrong | STOP; re-derive before the sweep |
| check_exclude rejects a generated witness | the generator produced an unsound certificate — a soundness finding | STOP; the generator is fixed before anything consumes it |
| A pair previously certified (Graph leaves) loses certification | acceptance regression | STOP; acceptance is unchanged is binding |

## Done-when

- The smallest real pair: TypedU share measured (target < 5%; the
  residual itemized), counters printed, determinism 2x.
- The 154-pair sweep completes (or the budget/STOP row fired with the
  evidence) inside the predicted wall band.
- Where identities emit: the census line carries the certificate count;
  the mono census test's existing histograms are unchanged.
- fmt/check green; shapeops lib green; truck123d lib green.
- RESULT.json at the worktree root; no file outside write_allow touched.
