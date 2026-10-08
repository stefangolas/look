# WORK PACKET LP-FLUX-TRIM-1 - the trim-integral core: oriented-density integrand, the u=1 edge term, certified sup|g|/length, covered-once (P1+P2+P3+P5; the theory is Green + convex hulls + one half-page lemma)

Status: **READY** (authored 2026-10-08 at HEAD 33e7e691). Class:
design. Evidence: the audit wave (LP-FLUX-THEOREM-AUDIT-1 K1-K7,
LP-AUDIT-ATOMS-1 A1-A5, LP-AUDIT-DOOR-1 O1-O5, LP-AUDIT-LIFT-1
L1-L6) named four wrong-number classes; this packet closes the three
that live in the core and the install (P1/P2/P3/P5), per the
audit-first rule - every design below cites its verdict. Prerequisites
dependent on this packet: none; it IS the prerequisite program's main
body. depends_on LP-FLUX-SOUNDNESS-1 (write-set order + its typed
refusals define the baseline).

## The pre-made designs

**1. P1 - the oriented-density integrand (cites DOOR-1 O1).** The
landed scheduler integrates the ORIENTED volume flux per task
(`certify_patch_form(sub, patch.orientation)`;
`density_interval(p,cell).scale(p.orientation)`); the leaf integrates
`Integrand::constant(1.0)` = signed parameter area - a different
quantity. Fix: the producer passes the pair's density polynomial as
the integrand. NOTE (verified at authoring): `Integrand` ALREADY
represents a general polynomial (`pub struct Integrand`, monomial
terms `coeff * u^u_pow * v^v_pow`, curve_flux.rs:793-806) and
`line_integral`'s antiderivative composition is already monomial-wise
(audit K1-C) - the landed `Integrand::constant(1.0)` call is a
CHOICE, not a limitation. The change is therefore in the PRODUCER
(bd_bridge.rs): construct the density `Integrand` from the exact
polynomial `density_interval`'s construction mirrors (read that
site; the homogeneous form restricted to the pair's sub-system),
pass it through the record, and sum the monomial brackets in DD.
The orientation sign applies ONCE, at the record level (SOUNDNESS-1's
consumed orientation) - do not apply it twice. Fixture: a known
polynomial density over a known trim region vs the straddle path's
certified bracket for the same task fixture (agreement inside both
widths).

**2. P2 - the u=1 edge term + the region-choice lemma (cites
THEOREM-AUDIT K2).** For an edge-terminal component the trim
boundary is (contact segment) + (domain-edge path closing it).
Green's identity already covers the closed walk; the audit proved
only the u=1 vertical edge carries a nonzero term (dv != 0, G(1,v)
= int_0^1 g(s,v) ds - a univariate polynomial in v, closed-form
integral; horizontal edges and u=0 vanish). Designs:
- The edge term: `int G(1,v) dv` over the edge's certified v-range,
  DD, added to the component's bracket with the walk's orientation.
- The region-choice lemma (the packet's ONE new proof, half a page,
  goes in docs/SEED_BOTTLENECK_THEORY.md section 15): an open
  certified curve splits the unit square into two candidate regions;
  Omega is the one whose boundary walk is (curve) + (the edge path
  on a stated side). The side is CERTIFIED by one
  `classify_point`-class membership evaluation at a probe point
  constructed from the curve's certified midpoint and the
  orientation sign - the landed membership machinery is the
  certificate; the lemma states the correspondence. The producer
  computes the probe verdict per edge-terminal component and carries
  it on the record (`region_side`); a probe that fails to certify
  refuses the task (typed, counted - never guessed).
- Eligibility condition 3 re-expands: certified-closed OR
  (edge-terminal AND certified region_side AND both terminal edges
  of the non-u=1 classes genuinely contribute zero - assert
  horizontal/u=0 in the source with the audit's derivation).
- Fixture: a synthetic half-square trim (curve = a known arc
  entering and exiting through u=1) whose exact trim flux is
  hand-computable; the core's bracket must contain it with the
  edge term present, and MUST NOT without (the K2 reproduction).

**3. P3 - certified width (cites ATOMS A4 + K3-L).** `integrand_upper`
replaced by a rigorous whole-strip bound: sup|g| over the
rho-INFLATED panel box via the Bernstein/monomial convex-hull
coefficient bound (outward-rounded, rho added to the box before the
bound), and `arc_length_upper` replaced by the interval evaluation
of the panel derivative's norm sup over the panel's lambda interval
(outward-rounded; no Lebesgue constant). The degree-8 guard
(SOUNDNESS-1) stays until this lands, then becomes unnecessary -
remove it here. Fixture: a case where the old float bound is BELOW
the true sup (the audit's construction) and the new bound contains
it.

**4. P5 - covered-once (cites K6/L5).** In `install_curve_flux_task`:
before summing, every pair of components (across the task's whole
candidate set) is checked for certified-overlap - conservative
predicate: overlapping (u,v) bounding boxes of the nodes AND
overlapping lambda ranges within tolerance => overlap. Any overlap
refuses the task (typed, counted,
`CurveFluxIneligibility::OverlappingComponents` - new variant).
This is the conservative rule; real dedup is NOT in scope. Fixture:
two synthetic traces over one boundary refuse; two disjoint
components pass.

**5. The wiring audit's two confirmed fixes (cites
LP-FLUX-INSTALL-AUDIT-1 S1/S2 - its real-trace fixture is the
falsifier).** (a) S1: the edge-terminal CLASSIFICATION test changes
from the 1e-12 point test to the CERTIFIED-BOX test - a component is
edge-terminal iff a terminal node's certified box reaches the domain
edge (outward-rounded; the fixture's boxes span [0, 2u] where the
point test saw 1e-6). The 1e-12 point test is deleted or demoted to
a fast pre-filter that can only over-include. (b) S2: the armed
producer must NOT re-run `pair_projection_census(a, b)` at the
install site - reuse the census the funnel already ran (thread the
already-merged census to the install site; the re-run is the
measured +12.7s mono / +137s EC armed overhead).

## Scope guards

- Soundness only: every refusal added here is typed and counted;
  no bracket weakens; the disarmed path stays byte-identical.
- `vendor/truck` untouched. All cargo through the queue.
- Section 15 of docs/SEED_BOTTLENECK_THEORY.md is written by THIS
  packet (SOUNDNESS-1 owns section 14; sequential write-set order).

## Fixtures

`truck123d/tests/lp_flux_trim1.rs`: (i) polynomial-density bracket
agreement (design 1); (ii) the half-square edge-term pair
(design 2); (iii) the region-probe refusal path; (iv) the
old-float-bound repro (design 3); (v) the overlap refusal pair
(design 4); (vi) disarmed byte-identity; (vii) determinism.

## Validation (ORCHESTRATOR, not the worker)

Post-merge: mono + EC armed. The fold MAY now engage on real rows
for the first time - expected: `leaves_folded > 0` on tasks bounded
by certified-closed and certified-edge-terminal components, the
straddle population collapsing for those tasks, and the volume
bracket agreeing with the disarmed run's certified bracket. If the
row still refuses: file the diag; the residual is the 36-gauge-class
tasks' width share (ATTRIB-36-SEED-UNRESOLVED.json), not this
packet's scope.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets`
   green; clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums`.
2. `cargo test -p truck123d --locked --test lp_flux_trim1` green AND
   `--test lp_flux_soundness1 --test lp_bridge1 --test lp_bridge2`
   green.
3. All cargo through the queue. RESULT.json at the WORKTREE ROOT,
   status `"done"`, notes naming: the density polynomial's exact
   construction site, the edge-term integral's site, the
   region-probe's certificate source, the overlap predicate's
   tolerance.

```yaml
id:          LP-FLUX-TRIM-1
contract:    [LP-FLUX-TRIM-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-FLUX-SOUNDNESS-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/curve_flux.rs
  - truck123d/tests/lp_flux_trim1.rs
  - docs/SEED_BOTTLENECK_THEORY.md
  - probe_out/flux_trim1/
  - loop/results/LP-FLUX-TRIM-1.json
read_allow:
  - loop/results/LP-FLUX-SOUNDNESS-1.json
  - loop/results/LP-FLUX-THEOREM-AUDIT-1-REPORT.md
  - loop/results/LP-AUDIT-DOOR-1-SURVEY.json
  - loop/results/LP-AUDIT-ATOMS-1-SURVEY.json
  - loop/results/ATTRIB-36-SEED-UNRESOLVED.json
tests_required: [truck123d/tests/lp_flux_trim1.rs]
anchors:
  - {id: M1, min: 1, cmd: "grep -cE 'fn curve_flux_integral' truck123d/src/atlas/curve_flux.rs"}
  - {id: M2, min: 1, cmd: "grep -cE 'fn integrand_upper' truck123d/src/atlas/curve_flux.rs"}
  - {id: M3, min: 1, cmd: "grep -cE 'fn install_curve_flux_task' truck123d/src/bd_bridge.rs"}
  - {id: M4, min: 1, cmd: "grep -cE 'fn density_interval' truck123d/src/bd_bridge.rs"}
  - {id: M5, min: 1, cmd: "grep -cE 'pub struct Integrand' truck123d/src/atlas/curve_flux.rs"}
budget:      {turns: 22, ctx_tokens: 110000}
```
