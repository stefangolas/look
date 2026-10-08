# WORK PACKET LP-FLUX-CLOSURE-1 - the certified closure criterion: the tracer emits closure as a certificate, not a float margin (P4; the lemma is a corollary of landed section-12 branch-chaining)

Status: **READY** (authored 2026-10-08 at HEAD 33e7e691). Class:
design (small, tracer-side; write set DISJOINT from
LP-FLUX-TRIM-1's - they dispatch in parallel). Evidence:
LP-AUDIT-LIFT-1 L6 MISMATCH: `TraceOutcome.closed` is the
margin-expanded containment of a float Newton anchor in a certified
reach box (`domain_margin` 0.05) - a heuristic, not a certificate -
and it flows verbatim into `CertifiedComponent.closed`, which
SOUNDNESS-1's eligibility consumes as if certified.

## The pre-made design

**The closure lemma (half a page,
docs/SEED_BOTTLENECK_THEORY.md section 16 - written by this packet).**
The slab chain certifies the branch uniquely from node to node (the
landed section-12 branch-chaining: each slab's tube certificate
covers the continuation). Therefore: if the FINAL slab's certified
box `K(X_end)` intersects the FIRST slab's certified box `K(X_0)`
(outward-rounded non-empty intersection), the branch returns to its
start neighborhood, and the curve closes through the glued
certificate chain - PROVIDED the walk's covered arcs are unique
(the covered-once rule; LP-FLUX-TRIM-1's overlap predicate guards
the component level). This is a corollary of landed theory, not new
math.

**The implementation.** In `tangent_tube.rs`'s trace outcome
construction: `closed` becomes a two-variant fact -
`ClosedCertified` (the K(X_end) cap K(X_0) intersection is
non-empty, outward-rounded, and the chain is unambiguous) or
`ClosedHeuristic` (the current margin behavior). The lift maps
`ClosedHeuristic` to `closed = false` for eligibility purposes (the
component may still exist; it just cannot close a trim boundary) -
SOUNDNESS-1's closed-only rule then consumes only certified
closures. `TraceOutcome` gains the variant or a companion flag (the
worker's one named judgement: variant vs flag, recorded in RESULT
notes); every existing consumer of `.closed` is grepped and its
behavior pinned (the projection/census consumers keep the heuristic
meaning - it is a SCHEDULING fact there, not a certificate).

**Scope guards.** Soundness only: no trace changes course, no
certificate tightens or loosens; the flag is ADDITIVE telemetry +
the lift's consumption change. The disarmed path is byte-identical
(the flag is computed regardless - it is cheap - but nothing
consumes it outside the eligibility rule). `vendor/truck` untouched.

**Fixtures** (`truck123d/tests/lp_flux_closure1.rs`): (i) a
synthetic closed trace whose end/start boxes overlap certifiably
=> ClosedCertified; (ii) a near-miss trace (end box adjacent but
disjoint after outward rounding) => ClosedHeuristic => the
component refuses eligibility (the L6 repro, previously
unobservable); (iii) the projection/census consumers unchanged;
(iv) disarmed byte-identity; (v) determinism.

## Validation (ORCHESTRATOR, not the worker)

Post-merge (with TRIM-1): the armed run's eligibility consumes only
certified closures; the census counters separate
ClosedCertified/ClosedHeuristic populations on real rows - that
split is the first honest measurement of how much of monocoque's
trim boundary is certifiably closed (it feeds the construct-probability
estimate directly).

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets`
   green; clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums`.
2. `cargo test -p truck123d --locked --test lp_flux_closure1` green
   AND `--test lp_bridge1 --test lp_slab_chain1` green.
3. All cargo through the queue. RESULT.json at the WORKTREE ROOT,
   status `"done"`, notes naming: the variant-vs-flag choice, the
   intersection test's site, every `.closed` consumer's pinned
   behavior.

```yaml
id:          LP-FLUX-CLOSURE-1
contract:    [LP-FLUX-CLOSURE-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-FLUX-SOUNDNESS-1]
write_allow:
  - truck123d/src/atlas/tangent_tube.rs
  - truck123d/src/atlas/curve_flux.rs
  - truck123d/tests/lp_flux_closure1.rs
  - docs/SEED_BOTTLENECK_THEORY.md
  - probe_out/flux_closure1/
  - loop/results/LP-FLUX-CLOSURE-1.json
read_allow:
  - loop/results/LP-FLUX-SOUNDNESS-1.json
  - loop/results/LP-AUDIT-LIFT-1-SURVEY.json
  - truck123d/tests/lp_slab_chain1.rs
tests_required: [truck123d/tests/lp_flux_closure1.rs]
anchors:
  - {id: C1, min: 1, cmd: "grep -cE 'pub struct TraceOutcome' truck123d/src/atlas/tangent_tube.rs"}
  - {id: C2, min: 1, cmd: "grep -cE 'domain_margin' truck123d/src/atlas/tangent_tube.rs"}
  - {id: C3, min: 1, cmd: "grep -cE 'fn certified_component_from_trace' truck123d/src/atlas/curve_flux.rs"}
budget:      {turns: 16, ctx_tokens: 85000}
```
