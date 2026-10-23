# WORK PACKET TT-3 — separator and join certificates: the five checkers + the GraphCell upgrade

Status: **READY** (authored 2026-10-22; the TT-3 Addendum is adjudicated
and banked — docs/TRACE_TOPOLOGY_THEORY.md, with A1–A5 binding). Base:
current integration/kernel-bg.

```yaml
id: TT-3
class: mechanical
crates: [truck-shapeops]
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/cert_check.rs
  - vendor/truck/truck-shapeops/src/boolean/nary.rs
  - vendor/truck/truck-shapeops/src/boolean/carrier_bspline.rs
  - vendor/truck/truck-shapeops/src/boolean/contact.rs
links: [R2-contact, B3-contact]
target_level: 1
```

## Contract (the Addendum is normative; this packet implements it)

The architecture: **Exclude cells + exact GraphCells + Join certificates;
F1 separators auxiliary only.** The landed RZ-62 chains are SampleChains
(sampled roots + adjacency, no completeness claim — A1). Only GraphCells
participate in exhaustive composition.

## Task

1. **The GraphCell certificate (A1's upgrade)**: in carrier_bspline,
   a *uniform parameterized Krawczyk* certificate for a chart box:
   existence, uniqueness, and containment for EVERY value of the
   continuation parameter tau over the box's stated interval — the
   fixed-parameter Krawczyk machinery generalized so the acceptance
   conditions hold uniformly, not per-sample. Reuse the landed
   Krawczyk/denominator/rounding substrate; no new arithmetic. A chart
   that cannot be upgraded stays a SampleChain (typed, never guessed).
   New types live beside TraceLink/CertifiedTraceChain in nary.rs
   (`GraphCell`, carrying the uniform witness + the continuation axis
   identity — closing TT-2's recorded known-limitation that the fixed
   axis is not stored).
2. **The five checker families in cert_check.rs** (the Addendum's
   logical interfaces; the existing five families stay):
   - `check_exclude` semantics: a NonzeroWitness over a rational cell
     (componentwise Bernstein exclusion with certified positive
     denominator + sign; or interval/Krawczyk exclusion) — recompute the
     lower bound, require strict positivity;
   - `check_graph`: a ParameterizedRootWitness upgrades to
     Z ∩ B = Γ_B — recompute the uniform Krawczyk conditions from stored
     data; a SampleChain presented as a GraphCell is REJECTED (the A1
     distinction is checker-enforced);
   - `check_join`: over two GraphProofs + a JoinWitness — the
     transition box, common-section unique root, chart compatibility,
     rank witness (certified nonzero 3x3 minor), orientation/incidence,
     join-region coverage;
   - `check_margin`: two GraphProofs + SeparatorWitness — both signed
     difference lower bounds recomputed and strictly positive per piece
     (T3.3; no externally supplied delta is ever an input);
   - `check_partition`: the A2 invariant — every leaf carries exactly
     one LeafKind in {Exclude, Graph, TypedU}; the cover is closed-cell
     with explicit boundary ownership or checked overlap identities (an
     almost-everywhere cover is REJECTED); unresolved ownership is
     nonvacuous (A5: every domain point lands in a classified or
     unresolved leaf).
3. **Negative suite growth** (the ORCHESTRATOR rule): a SampleChain
   masquerading as a GraphCell; a join whose transition box lacks the
   common-section root; a margin whose stored bound disagrees with the
   recompute; a partition cover with a boundary gap; a TypedU leaf used
   as a classified one.
4. **Real-fixture run**: the recorded mono pair through the existing
   census test (truck123d loft.rs — READ-ONLY). The census reports the
   SampleChain -> GraphCell upgrade count. The pair's chains upgrade
   where the uniform certificate passes; the count and the residual are
   the observable. 176/644 and all existing histograms unchanged.
5. Determinism 2x (two nary_contact runs carry identical GraphCells).

## Pre-registered outcome table

| Observation | Meaning | Next move |
|---|---|---|
| Chains upgrade to GraphCells on the real pair; checkers accept; negatives reject | A1 satisfied on real data; TT-4's composition substrate exists | book TT-4 adoption |
| The uniform certificate CANNOT pass on any real chain (every upgrade fails) | the per-sample Krawczyk acceptance is too weak for uniformity — a theory-level finding | STOP; register; the Addendum's A1 route re-examined with the measured obstruction |
| check_graph rejects a landed producer's output | a landed emitter records data its own contract forbids | STOP; soundness rule; the emitter is fixed first |
| Upgrades pass but the mono histograms move | the upgrade changed acceptance semantics | STOP; acceptance must be unchanged — the upgrade adds data, never alters decisions |

## Done-when

- GraphCell lands with the uniform witness; the five checker families
  exist in cert_check.rs with the negative suite green.
- The mono census test passes with the upgrade counts printed; existing
  histograms unchanged; determinism 2x.
- fmt/check green; shapeops lib green.
- RESULT.json at the worktree root; no file outside write_allow touched.
