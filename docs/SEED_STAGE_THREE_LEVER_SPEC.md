# Seed-Stage Recovery — Three-Lever Algorithm Spec

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Owner directive, 2026-09-19. Committed verbatim as delivered in session.
Bookkeeping context: this spec post-dates LP-SEED-LEAF-ACCOUNTING (landed
361e5f2a) and re-orders the fix stack — DIAG-4 runs FIRST (it is unblocked by
the DIAG-1 landing-drift repair), then L3/L2 after clearing (RES-POLY) lands.

## Scope and preconditions

Three levers remove the seed stage as a wall term: pair-level certified
exclusion (L3), float-first search with interval certification only at the
containment step (L2), and component-level seeding with patch-domain handoff
(L1). Together they take the face-solve term on engine_cover from 600–12,000 s
to roughly 1–40 s serial. They do not touch tracing, membership or emit.

Preconditions. Two things must already be true, and neither is part of this
spec:

1. Clearing has landed. Every predicate, Jacobian and conditioning number
   below is about the cleared polynomial system, not the rational quotient.
   Measurements taken on the rational form do not transfer.
2. Seeds are gauge-selected. A seed is a pair (box, slicing constraint) giving
   a square 3×3 system, per rev 4 D4. "Krawczyk on G" is not a well-formed
   operation and does not appear here.

Notation.

| Symbol | Meaning |
| --- | --- |
| P_p, P_q | Rational patches, P_i = N_i / w, w > 0 |
| G | P_p(u,v) − P_q(s,t), rational, 3 equations in 4 unknowns |
| G̃ | N_p·w_q − N_q·w_p, polynomial, same zero set |
| B | A leaf 4-box C_p × C_q ⊆ [0,1]⁴ |
| L(p,q) | The certified leaf cover of the pair |
| γ | Slicing constraint (affine gauge) |
| G̃_γ | The square sliced system, R³ → R³ |
| J | The 3×4 Jacobian of G̃ |
| τ | Curve tangent, the null vector of J |

The cleared system in Bernstein form over a box B, used by L3 and L2 alike:

    G̃(x) = Σ_i c_i(B) β_i(x),  x ∈ B ⊆ [0,1]⁴

where c_i(B) are the control coefficients after de Casteljau restriction to B
and β_i the tensor Bernstein basis. Every certificate below is a statement
about the c_i.

## L3 — Pair-level certified exclusion

A coefficient sign scan on G̃ certifies a pair carries no curve, for
microseconds, before leaf decomposition runs. It is strictly stronger than the
hull test that produced the 6,481 candidates, and its hit count is the answer
to X1.

The predicate. For a box B (the full pair domain at depth 0, or any leaf),
compute the Bernstein control coefficients of each component of G̃ restricted
to B. If for any component k

    min_i c_i^(k)(B) > 0   or   max_i c_i^(k)(B) < 0

then by the convex-hull property that component of G̃ has no zero on B, so
Z(G) ∩ B = ∅. Emit a certificate naming the component index and the
witnessing bound.

Why it beats ranges_separate. The current test asks whether two control hulls
in R³ are separated — a condition on the patches. The sign test asks whether
the difference polynomial has a zero — a condition on the system. Two patches
can have deeply overlapping hulls with no coincidence point anywhere; the hull
test retains those, the sign test kills them.

Placement. Run at two depths, same code:

    BVH candidate pair
      -> sign test depth 0: fires -> certified no-curve, pair closed
      -> passes -> leaf decomposition
           -> sign test per leaf: fires -> leaf excluded with certificate
                                  passes -> seed path

Cost. De Casteljau restriction plus a min/max scan over the coefficient
array: hundreds of subtractions per component, no interval arithmetic, no
subdivision. At depth 0 the coefficients already exist from the patch
representation, so the test is the scan alone.

What it replaces. The loop-free prune currently sits in the exclusion slot
with zero real-geometry hits. It answers a different question — whether a leaf
can contain a closed component — and belongs in the completeness section
below, not here. Do not measure its hit rate as though it were this predicate.

Deliverable beyond runtime. The count of pairs closed at depth 0 is the
curve-bearing fraction. That number currently sets the entire width of the
engine_cover projection band and is carried as open question X1; one pass over
the candidate set retires it.

## L2 — Float-first, certify-last

Search in double precision; pay for interval arithmetic only at the final
containment check. Certificates are unchanged because the float pass proposes
and never decides.

The split. Every operation in the seed path is either a proposer (finds a
candidate point) or a decider (certifies). Only deciders need intervals.

| Operation | Role | Arithmetic |
| --- | --- | --- |
| Bernstein sign test (L3) | decider | interval or exact on coefficients |
| Face root-finding | proposer | double |
| Tangent / gauge selection | proposer | double |
| Newton refinement of a candidate | proposer | double |
| Krawczyk containment on G̃_γ | decider | interval |
| Loop-freeness bound (below) | decider | interval |

Soundness. A float proposer returns a point x̂ with no guarantee attached. The
decider takes a small box around x̂ and runs Krawczyk on the square gauged
system. If containment holds, the certificate is exactly the one issued today
— the provenance of x̂ is irrelevant to it. If containment fails, x̂ is
discarded and the box is bisected. A wrong proposal costs one failed
containment check; it cannot produce a false certificate.

Expected gain. Interval operations run 4–10× scalar with rounding-mode
control on top. Moving all proposer work to double is 3–8× on every remaining
search term.

Consequence for the node budget. The 4,096-node branch-and-bound cap per face
is a uniform-subdivision budget. A float Newton on a square 3×3 face system
either converges in roughly five iterations or diverges, and either outcome is
known in microseconds. Once proposers are float, the adaptive-budget
experiment queued in the leaf-accounting follow-up measures a quantity that
has mostly stopped existing; run it only if float convergence rates come back
poor.

Numerical care. Evaluate in Bernstein basis, not monomial — de Casteljau is
backward stable and the basis is non-negative on the box, so the float pass
does not need its own conditioning study. Refine the gauged square system,
never the 3×4 system directly.

## L1 — Component-level seeding and march

Seed once per curve component, not once per patch pair. An intersection curve
passes through many pairs; when it leaves one patch domain it arrives at a
known point in the adjacent pair, already localized and already conditioned.
That arrival point is a seed requiring no face solve and no search.

Where seeds are actually needed. Only two places, by the standard SSI
decomposition:

1. Border points — the component enters through the boundary of the trimmed
   surface region. A surface-boundary condition, not a patch-pair condition.
2. Turning points — components closed inside a region, reachable from no
   boundary. This is the completeness gap, specified in the next section.

Everything between them is marching, which the tracer already does at roughly
zero measured cost post-wiring.

The order inverts. Today: decompose every pair, face-solve every leaf, seed
independently, trace fragments, stitch them into global curves. The stitch
stage is the evidence — it exists precisely because per-pair fragments were
computed without reference to each other. Proposed:

    Surviving pairs after L3
      -> border-point seeds on trimmed boundaries
      -> turning-point search per region
      -> march the component
           -> exits patch domain? yes -> hand off to adjacent pair via patch
              adjacency -> continue march
           -> closes -> component complete

Handoff. When the tracer reaches a patch-domain face, the exit point has known
coordinates in the neighbouring patch's parameter domain. Continue the march
there with that point as the start, gauge selected from the tangent already in
hand. No leaf decomposition, no face solve, no proposal search for that pair.

Cost consequence. Face-solve count drops from the number of curve-bearing
leaves — roughly 7,000 on engine_cover — to the number of critical seeds,
which is the count of boundary crossings plus loops. Tens, not thousands.
Tracing cost is unchanged: total curve length is a property of the geometry,
not of how it was seeded.

Two reads decide whether this is a build or a repackaging.

- Can the tracer exit a patch-domain boundary and report the exit point, or
  does it terminate at the domain edge?
- Is patch adjacency available outside the stitch stage, or is it
  reconstructed there from geometry?

If the tracer reports exits and adjacency is queryable, L1 is a re-ordering of
components that already exist. If adjacency is inferred geometrically inside
stitch, it must be lifted to an explicit structure first, and that is a real
packet.

## Completeness obligations

L1 makes loop-freeness load-bearing. Under per-pair seeding a missed loop was
one missing curve among many; under component marching, turning points are the
only thing standing between border-point seeds and a complete answer. The
certificate must exist before L1 can claim completeness.

The certificate. On a box B, the curve tangent τ is the null vector of J(G̃).
If some coordinate axis e_k satisfies

    inf_{x ∈ B} |⟨τ(x), e_k⟩| > 0

over an interval evaluation of J on B, then the curve is strictly monotone in
coordinate k on B and cannot close. B is loop-free.

Why this and not the CTE cascade. This is one interval evaluation of a 3×4
Jacobian over a box. It shares its input with gauge selection in D4 — both
want τ — so it costs nearly nothing where seeding already runs. The CTE
cascade is a 10k-LOC classifier for near-tangency, a different problem; routing
to it here would be the expensive answer to the cheap question.

Failure is graceful. The bound fails near turning points, which is correct: a
turning point is where τ loses its dominant component. On failure, bisect B
and retry. Depth-limit reached with no bound → the box plausibly contains a
turning point → run the explicit turning-point search there, or fall to the
typed refusal arm with the residue reported.

The three-valued outcome stands. Per rev 4, a pair resolves as exactly one of:

| Outcome | Requires |
| --- | --- |
| Certified no-curve | L3 sign test fires on the pair, or on every leaf |
| Certified curve set | Every component seeded, and every region loop-free or its turning points found |
| Unsealed | Typed procedural refusal, accounted residue reported |

Anything outside these three is a silent completeness lie. In particular, the
first-leaf early return flagged in rev 4 must be gone before L1 lands, or
component marching inherits it. (LANDED: LP-SEED-LEAF-ACCOUNTING, merge
361e5f2a — this precondition is now satisfied.)

## Landing order and acceptance

DIAG-4 runs first, ahead of all three levers. It is a counter packet of hours,
and until it reports, membership and emit are an unmeasured term sitting
second-largest in the projection — the same structural position the tube stage
occupied before instrumentation.

| # | Packet | Depends on | Acceptance |
| --- | --- | --- | --- |
| 0 | DIAG-4 membership/emit counters | — | Per-row membership and emit walls measured on monocoque; wall model closes |
| 1 | L3 sign test, depth 0 + per leaf | clearing landed | Pairs closed at depth 0 counted; X1 retired; no pair closed that later yields a curve |
| 2 | L2 float proposers | clearing landed | Seed-stage wall ÷3 or better; certified set bit-identical to pre-change |
| 3 | Loop-freeness bound | L2 (shares τ) | Bound succeeds on ≥ some measured fraction of leaves; failures localize to turning points |
| 4 | L1 component march | 3, adjacency read | Face-solve count drops to O(components); curve set matches per-pair baseline on monocoque |

Two non-negotiable acceptance rules. The certified curve set after each packet
must equal the set before it, or differ only by growth with each new curve
independently confirmed. And counters stay additive — per-stage walls must sum
to the row wall, so a newly hidden term cannot masquerade as a saving.

Instrumentation each packet must add.

- L3: pairs and leaves closed, by depth, with the witnessing component index.
- L2: proposer convergence rate, failed-containment count, float vs interval
  time split.
- Loop-freeness: bound successes, bisections required, depth-limit failures.
- L1: seeds by class (border, turning, handoff), face solves actually
  executed, marches per component.

All four emit per pair immediately, never at census end. The seed_diag
emission bug — diagnostics lost on every killed run — is the reason the first
three attributions took three cycles. (LANDED: per-pair-immediate emission is
part of LP-SEED-LEAF-ACCOUNTING.)

Baseline before any of it lands. Re-run monocoque with current code and the
DIAG-4 counters in place. Every multiple claimed above is against that run,
not against the 1,215 s pre-investigation number or the 3,600 s extrapolation.

## Open reads and failure modes

Four reads gate this spec, all small, none yet done.

1. Does the tracer report patch-domain exits? Decides whether L1 is
   repackaging or a build.
2. Is patch adjacency available outside the stitch stage? Same decision; if
   adjacency is inferred geometrically inside stitch, lifting it is a
   prerequisite packet.
3. Is the transversality floor a certified σ_min bound or a sampled estimate?
   A certificate makes the near-tangency branch dead by construction among
   transversal pairs. A sampled estimate is not a certificate and must not
   gate the seed path. This has been carried as open across two revisions and
   is one file read.
4. Is the face solve a branch-and-bound because the system was rational? On a
   3-face the cleared system is square, so interval Newton applies natively.
   If the B&B predates clearing, it may simply be deletable rather than
   optimizable.

Failure modes, in order of how much they would cost.

| Mode | Signal | Consequence |
| --- | --- | --- |
| Membership scales with cells | DIAG-4 returns hundreds of seconds on engine_cover | Levers succeed and the row wall barely moves; the next wall is elsewhere |
| Adjacency is stitch-internal | Read 2 | L1 becomes a real build, not a re-ordering; sequence L3 and L2 first and re-price |
| Curve-bearing fraction is near 1 | L3 closes almost no pairs at depth 0 | L3's runtime value collapses; its X1 answer still lands, and L1 becomes the only large lever |
| Loop bound fails broadly | High bisection counts, many depth-limit failures | Turning-point search becomes a first-class packet; completeness claim stops at boundary-crossing components until it lands |
| Hard-residue tracing resurfaces | Certification rate climbs and tube cost returns | The ~0 tube measurement was taken on 4 easy curves; ssi_trace F4 wiring comes off the shelf |

What invalidates this spec outright. If the clearing change does not land,
every predicate here is stated about a system the code does not use, and the
whole document is about the wrong Jacobian.
