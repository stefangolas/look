# WORK PACKET LP-AUDIT-LIFT-1 - theorem<->code correspondence: the slab-chain-to-component lift, certificate equivalence, and single coverage (survey, read-only)

Status: READY (2026-10-06, HEAD 19ac36ce; wave member). The lift is
the newest certified-object producer in the chain and the only one
whose inputs are OTHER certificates (the slabs). Its soundness is
entirely an equivalence question: is what it carries the same
certificate object the slab chain produced?

## Claims

- **L1. Slab certified box vs exit-seal certificate.** (T) SLAB-CHAIN-1:
  a sealed exit carries TraceExitSeed.domain = Cert_a(B_phi x T_B)
  with pivot a = face/2 - a Krawczyk-certified enclosure. (C) the
  lift (certified_component_from_trace) consumes Slab.certified
  intervals as node domains: are slab certified boxes the SAME
  certificate object as the exit-seal domains (K(X) intersect X), a
  LOOSER enclosure, or a different thing entirely? Read
  continue_trace_chained's slab acceptance and the Slab.certified
  construction. A mismatch here means the nodes are weaker
  certificates than the doc claims - classify exactly.
- **L2. Node proposer status.** (T) the lift's lambda ordinals and
  point midpoints are PROPOSERS; the certificate is the panel
  ladder's Krawczyk tube test, which re-certifies independently.
  (C) verify curve_flux_panels never TRUSTS a node's domain/pivot
  (bookkeeping only) - grep every consumer of CertifiedArcNode.
- **L3. Direction recomputation.** (C) the lift recomputes
  cofactor_tangent at node midpoints and returns None on failure -
  verify a None NEVER drops the pair silently into eligibility
  (the record must reflect the failure) and that direction is
  bookkeeping downstream.
- **L4. Orientation.** (T/C) the shoelace sign of the nodes' (u,v) -
  is the polygon simple (the lift does not test self-intersection;
  project_trace's non_injective is computed on the 2-D fragment but
  the lift does not consume it)? A non-simple polygon's shoelace sign
  is meaningless - classify whether a self-intersecting (u,v)
  projection can reach the lift and what orientation it gets.
- **L5. Single coverage / dedup (the code half of K6).** (T) one
  certified sign per component; a point covered exactly once rules
  out double traversal. (C) multiple seeds trace the SAME contact
  curve (mono: 396 boundary + 138 critical seeds -> 534 traces ->
  656 stitched components): does ANYTHING deduplicate overlapping
  components before the install's bracket concatenation? If not,
  state precisely what the double-count consequence is (a doubled
  bracket = a wrong volume with a plausible width).
- **L6. The closed flag.** (C) trace.closed -> component.closed:
  verify the trace's closure criterion (dyadic return to the start
  slab?) is a certified closure, not a float proximity.

## Deliverable

SURVEY.json + report.md per the audit-wave contract. No fixes.

```yaml
id:          LP-AUDIT-LIFT-1
contract:    [LP-AUDIT-LIFT-1]
class:       survey
crates:      [truck123d]
needs:       []
depends_on:  [LP-SEPARATED-RECORDS-1]
write_allow:
  - probe_out/audit_lift1/
  - loop/results/LP-AUDIT-LIFT-1.json
read_allow:
  - truck123d/src/atlas/curve_flux.rs
  - truck123d/src/atlas/tangent_tube.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_bridge1.rs
  - truck123d/tests/lp_slab_chain1.rs
tests_required: []
anchors:
  - {id: L1, min: 1, cmd: "grep -cE 'fn certified_component_from_trace' truck123d/src/atlas/curve_flux.rs"}
  - {id: L2, min: 1, cmd: "grep -cE 'fn continue_trace_chained' truck123d/src/atlas/tangent_tube.rs"}
  - {id: L3, min: 1, cmd: "grep -cE 'pub struct CertifiedArcNode' truck123d/src/atlas/curve_flux.rs"}
budget:      {turns: 16, ctx_tokens: 85000}
```
