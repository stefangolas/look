# WORK PACKET TT-1B — boundary incidence + two-sided pairing (the TT-1 remainder)

Status: **READY** (authored 2026-10-22; unconditional per build spec §7;
RZ-62 landed the chain/footprint half of TT-1 — this packet lands the
rest). Governing theory: docs/TRACE_TOPOLOGY_THEORY.md §10 (boundary
incidence) and §13 (two-sided SSI consistency). Base: current
integration/kernel-bg.

```yaml
id: TT-1B
class: mechanical
crates: [truck-shapeops]
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/nary.rs
  - vendor/truck/truck-shapeops/src/boolean/contact.rs
  - vendor/truck/truck-shapeops/src/boolean/trace_census.rs
  - vendor/truck/truck-shapeops/src/boolean/carrier_bspline.rs
links: [R2-contact]
target_level: 1
```

## Problem

RZ-62's CertifiedTraceChain classifies every chain end as
interior / boundary-adjacent / undecidable from footprint enclosures —
but a boundary-adjacent end does not yet name WHICH edge and WHERE: the
PS-1 restricted-root 1D certificate (edge, isolated root, side, interval
coordinates) is not implemented, and no record proves the two faces'
one-sided views of a shared trace segment agree. Theory §10 requires the
boundary-incidence certificate; §13 requires two-sided consistency.
Without them, TT-4's arrangement cannot close a cell boundary cycle
against the face's own edges, and a chain that exists on face A but is
unrecorded on face B would be invisible.

## Task

1. **The restricted-root certificate (theory §10 / the RZ-62 packet's
   named PS-1 refinement)**: for a chain end whose footprint is
   boundary-adjacent, restrict the 4D system to the candidate edge's
   parameter line (the face-domain boundary curve) and run the landed
   1D root isolator (vendor/truck/truck-evidence/src/num/roots.rs,
   inari arithmetic) over the restricted scalar function. Where the
   restricted system cooperates, the certificate records: the edge
   identity, the isolated root's interval coordinates in BOTH the edge
   parameter and the chain's own parameters, and the side of the
   endpoint. Where it does not cooperate (the restriction is degenerate),
   the end keeps its footprint classification and records the
   non-cooperation reason — a typed fallback, never a guess.
2. **Two-sided pairing record (theory §13)**: for each pair outcome
   carrying a chain, record the chain's parameter data on BOTH faces
   (the landed per-side trace machinery — SplineTrace::from_component_a/b
   via the assemble adapters — is the substrate). The pairing record
   asserts: the two one-sided enclosures of the same physical segment
   overlap in the shared 3D space (compare via the charts' image
   enclosures), with the comparison recomputed, not asserted.
3. **Census upgrade**: the SegmentCensus gains
   `boundary_incidence_histogram` (edge-named / edge-ambiguous /
   interior / undecidable) and `pairing_agreements` (agreed / disagreed
   / not-applicable). A DISAGREED pairing is a soundness event: census
   reports it loudly; do not silently drop it.
4. **Real-fixture test**: the recorded mono pair
   (corpus/ttc/trees/f1/fixtures/mono_skin.json + mono_cavity.json)
   through the existing test
   the_recorded_mono_pair_trace_census_reads_the_176_crossed_faces
   (truck123d/src/realize/leaf/loft.rs — READ-ONLY for this packet; the
   census lines it prints are the observable). The extended census must
   print the two new histograms on the real pair.
5. **Negative tests**: a corrupted restricted-root certificate (root
   interval not containing the chart's footprint projection) is rejected
   by the record constructor; a pairing record built from non-overlapping
   enclosures is rejected. A checker that has never failed is untrusted
   (ORCHESTRATOR rule).

## Pre-registered outcome table

| Observation | Meaning | Next move |
|---|---|---|
| Boundary-adjacent ends resolve to (edge, root, side) certificates on the mono pair | TT-1 complete; incidence data ready for TT-4's cell cycles | book TT-4 adoption packet |
| Most boundary-adjacent ends fall back (restriction degenerate) | the restricted system's cooperation rate is the real frontier | report the rate; TT-4 consumes footprints only; the refinement rides later |
| A pairing DISAGREES on the real pair | two one-sided traces of one physical segment diverge — a soundness finding | STOP per the soundness rule; register; the census stops interpreting |
| The restricted isolator disagrees with the footprint classification | one of the two instruments is wrong | STOP; differential diagnosis before any further tranche |

## Done-when

- The two new certificate records exist with typed constructors that
  reject corrupted input (negative tests green).
- The census prints the two new histograms on the recorded mono pair;
  the existing 176-face read is unchanged.
- Determinism 2x on the mono test (two census calls identical).
- fmt/check green; truck-shapeops lib tests green.
- RESULT.json at the worktree root; no file outside write_allow touched.
