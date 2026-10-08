# WORK PACKET LP-AUDIT-SEEDCERT-1 - theorem<->code correspondence: the seed-tangent certification chain (CERT-FIXTURE-1's theorem, the cofactor sites, the polish) (survey, read-only)

Status: READY (2026-10-06, HEAD 19ac36ce; wave member). The seed
certificate is the foundation every downstream claim (traces, exit
seals, lifts, panels) stands on. CERT-FIXTURE-1's soundness theorem
was owner-reviewed as a THEOREM; its site-by-site code correspondence
was never audited.

## Claims

- **S1. Strict containment => regularity, as USED.** (T) CERT-FIXTURE-1:
  strict Krawczyk containment implies S'(X) regular (rank DF = 3) on
  the box (Neumaier/Rump corollary). (C) find the code sites that
  RELY on rank-3 regularity after certification (the cofactor tangent
  consumers) and verify each consumer's precondition is the
  certificate, not a float heuristic. Flag any site that concludes
  geometry from a float proposal (the TRACE-EXIT-4 defect class).
- **S2. certify_direction_root itself.** (T) the d-pinned system's
  Krawczyk test certifies an isolated root - sound even at a
  tangency (the pinning row regularizes). (C) read the pinned-system
  construction, C, r_bar, rho against the claim; the RANK_FLOOR /
  tau_is_zero scale's role. (F) fixtures covering certify, refuse,
  and the dyadic ladder.
- **S3. pivot_minor_sign_definite.** (T) SLAB-CHAIN-1's claim: the
  carrying condition is M_a != 0 on B_phi, asserted via landed
  minor3/det3 - NOT rank DF = 3. (C) verify the assertion tests
  exactly M_a != 0 over the box and nothing stronger/weaker.
- **S4. The cofactor consumer ladder.** (C) the production entry
  continue_trace_leaf_certified_enclosed_compensated: compensated
  cofactor over the ROOT ENCLOSURE first, interval fallback ladder
  second, float cofactor nowhere in a certificate decision. Verify
  the ORDER and that zero-at-certified-root escalates loudly
  (TRACE-EXIT-4's soundness escalation) rather than degrading.
- **S5. polish_node (curve_flux.rs).** (T) a Newton polish on a
  certified node keeps the point in the certified enclosure or is
  discarded. (C) verify the polished node is either certified
  downstream or dropped - never trusted unbouncished.

## Deliverable

SURVEY.json + report.md per the audit-wave contract (verdicts with
file:line evidence; SPEC_GAP over guess; no fixes proposed).

```yaml
id:          LP-AUDIT-SEEDCERT-1
contract:    [LP-AUDIT-SEEDCERT-1]
class:       survey
crates:      [truck123d]
needs:       []
depends_on:  [LP-SEPARATED-RECORDS-1]
write_allow:
  - probe_out/audit_seedcert1/
  - loop/results/LP-AUDIT-SEEDCERT-1.json
read_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/atlas/tangent_tube.rs
  - truck123d/src/atlas/curve_flux.rs
  - truck123d/tests/lp_cert_fixture1.rs
  - truck123d/tests/lp_trace_exit4.rs
  - truck123d/tests/lp_cofactor_dd1.rs
  - docs/SEED_BOTTLENECK_THEORY.md
tests_required: []
anchors:
  - {id: S1, min: 1, cmd: "grep -cE 'fn certify_direction_root' truck123d/src/atlas/characteristic.rs"}
  - {id: S2, min: 1, cmd: "grep -cE 'fn pivot_minor_sign_definite' truck123d/src/atlas/characteristic.rs"}
  - {id: S3, min: 1, cmd: "grep -cE 'fn continue_trace_leaf_certified_enclosed_compensated' truck123d/src/atlas/tangent_tube.rs"}
  - {id: S4, min: 1, cmd: "grep -cE 'fn polish_node' truck123d/src/atlas/curve_flux.rs"}
budget:      {turns: 16, ctx_tokens: 85000}
```
