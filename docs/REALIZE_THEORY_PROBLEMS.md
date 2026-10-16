# Realize program — open formal theory problems (for external adjudication)

Authored 2026-10-16 by the orchestrator. Each problem is stated abstractly:
no codebase knowledge required. Each names what its solution unlocks in the
realization pipeline. Difficulty annotations are honest. Problems P1, P4, P5
are the genuinely novel ones; P2, P3 are classical theory with a certified
decision twist. Proofs should be constructive where the pipeline must
implement them.

---

## P1 — Certified envelopes for rational surfaces (the rational-weight problem)

**Setting.** A rational B-spline surface S(u,v) = N(u,v)/W(u,v), u,v in a
compact domain D ⊂ R², with polynomial numerator N: D → R³ and denominator
W: D → R built from control points P_i ∈ R³ and weights w_i ∈ R that may be
non-positive or sign-changing over D.

**Task.**
(a) Give a *sound and complete characterization* of the sub-domains D' ⊆ D
    on which a positivity certificate for W is attainable by interval
    evaluation of the homogeneous polynomial form: i.e. characterize exactly
    when interval bounds [W, W̄] on a sub-box B ⊆ D satisfy W̄ > 0 or W < 0,
    and prove that the regions where no sub-division of B admits such a
    certificate are precisely the regions where W has a zero in B̄.
(b) Prove a *convergence-rate bound*: the interval enclosure of S over B
    obtained via the homogeneous form (evaluate N, W with interval
    arithmetic; take the quotient) versus the direct rational evaluation —
    which is tighter, by how much as a function of the degree d and the
    weight spread, and is the gap bounded independently of the weight
    distribution?
(c) Consequence: the refusal condition `NonPositiveW` at a box B is *exact*
    — prove that the pipeline's refusal (no positivity certificate
    attainable) coincides with W having a zero in B̄, so the refusal names
    precisely the degenerate geometry.

**Unlocks:** the rational Carrier impl (RZ-40's third arm); hypercar/body's
`NonPositiveNurbsWeight` refusal becomes either constructible or exactly
named. **Difficulty: high — (a) is likely tractable; (b) is the open core.**

---

## P2 — Transversality margin and classification stability

**Setting.** S₁, S₂: D → R³ surfaces with certified interval extensions and
known Lipschitz constants L₁, L₂ for their normals. Let Γ = S₁ ∩ S₂ ∩ K for
compact K, and assume Γ is a C¹ curve. Define the transversality margin
μ(p) = ‖n₁(p) × n₂(p)‖ for p ∈ Γ (nᵢ unit normals), and μ₀ = min_K μ > 0.

**Task.**
(a) Prove an *explicit stability radius*: there exists
    δ = δ(μ₀, L₁, L₂, diam K) > 0, computable from the certified constants,
    such that the inside/outside classification of S₁ ∖ S₂ (which side of
    each surface a query point lies on) is constant on balls of radius δ
    centered at any point of Γ.
(b) Prove the *converse (tightness)*: for every ε > 0 there exist surfaces
    with margin μ < ε where the classification changes inside a ball of
    radius independent of ε — i.e. no stability radius exists without the
    margin hypothesis. This shows the margin is load-bearing, not a proof
    artifact.
(c) **Algorithmic form:** a decision procedure that, given certified
    interval extensions (not the surfaces symbolically), verifies the
    hypotheses of (a) on a box and outputs a valid δ for that box. (This is
    the version the pipeline can run; it is the certified content of the
    H1 precondition.)

**Unlocks:** the H1 typed-refusal conversion (RZ-30's amendment); the
near-tangency regime boundary becomes a computed constant rather than a
debug_assert. **Difficulty: medium — (a) is implicit-function-theorem
bookkeeping made explicit; (c) is the novel implementation-facing part.**

---

## P3 — Certified local structure of tangential contact

**Setting.** S₁, S₂ analytic surfaces, tangent at p (n₁(p) = ±n₂(p)), with
transversality vanishing to finite order k ≥ 1 at p. Classical singularity
theory (contact of two surfaces; Tougeron/Mather) classifies the local
intersection: an isolated point, a cusp, or an osculating k-fold curve,
according to the finite jet of the difference of defining functions.

**Task.** A *certified decision procedure*: given only interval evaluations
of the two surfaces' defining functions and their derivatives up to order
k+1 on a box B ∋ p, decide which local case holds, with a proof that the
decision is correct whenever the relevant jet coefficients are bounded away
from the decision boundaries — and characterize the ambiguous residual set
(the jets where no finite order decides).

**Unlocks:** the tangential rung of the contact ladder (today the ladder
refuses `boundary_nontransverse`/`seed_direction_unresolved` there); the
mono pairs stuck at seed-stage unresolved partly live here.
**Difficulty: medium-high — the classification is classical; the certified
finite-jet decision and its ambiguity characterization are the new part.**

---

## P4 — Exhaustiveness of certified curve tracing

**Setting.** A compact domain K ⊂ D, two surfaces with certified interval
extensions, all intersection components transversal with margin ≥ μ₀ (P2's
hypothesis). A marcher: starts from certified seed points, predicts along
the certified tangent, corrects back onto the intersection, and terminates
a component when it closes or exits K.

**Task.** State and prove conditions — step-size bounds as functions of
μ₀, L₁, L₂, and the curvature bounds — under which the marcher's output
component set equals the true component set of Γ ∩ K:
(a) no component is missed (every true component passes within the
    capture radius of some seed, given a seed set that is δ-dense on K ∩
    the boundary strata), and
(b) no two traced components are the same component (no spurious merges),
    with the Euler-characteristic identity of the arrangement as the
    global consistency check.
(c) The algorithmic form: a *verifiable exhaustiveness certificate* — a
    record emitted by the marcher that a checker (not the marcher) can
    verify proves completeness.

**Unlocks:** the exhaustiveness statement in R2's contract becomes a
proved property with a checkable certificate, replacing "the tracer
believes it found everything". **Difficulty: medium-high — (c) is the
novel deliverable; the analysis techniques (Plantinga–Vegter-style
subdivision guarantees) exist in the adjacent literature.**

---

## P5 — Soundness of the mixed exact/interval stage chain

**Setting.** A pipeline of stages S₁,…,S_n. Each stage is a function that
is *exact* on inputs within τᵢ of its nominal input (backward error
contract). Interleaved with the stages are *topological decision points*
D₁,…,D_m: predicates (a fragment exists; two fragments are adjacent; a
component closed) each of which is a locally constant function of its
input on a neighborhood whose radius is the predicate's *certified margin*
mⱼ.

**Task.**
(a) Prove the composition theorem: the pipeline output is correct (the
    realized object denotes the intended set) provided that for every
    decision point Dⱼ, the accumulated forward error from S₁…S_{j} is
    strictly less than mⱼ — and give the propagated-error recurrence.
(b) Prove the *converse necessity*: if the accumulated error at some Dⱼ
    exceeds mⱼ, there exist inputs within contract for which the pipeline
    outputs a wrong topology (construct the adversarial example) — so the
    margin inequality is not sufficient-looking conservatism but exact.
(c) **The transfer lemma:** characterize which topological decisions can
    inherit their margin from a *metric* certificate (e.g. a transversality
    margin μ₀ licenses the "fragment exists" decision within radius
    δ(μ₀) — P2's output) and which cannot (give a decision that is
    genuinely combinatorial: no metric margin implies it).

**Unlocks:** the formal statement of the pipeline's soundness theorem
("success means the result denotes the set within recorded τ") with the
exact conditions under which τ-composition is valid — the theory document
states this as doctrine; P5 makes it a theorem with the adversarial
converse. **Difficulty: high — this is the most original of the five; (c)
is the conceptual core (where topology tolerates and where it does not).**

---

## What is NOT open

For completeness: the n-ary selection rule (T2) is proved (exhaustive
n ≤ 4 property test + independent checker); T1 (affine/orientation), T5
(n-ary ≡ binary fold), T6 (facts only from realized) are landed with
checkers; the alpha-equivalence basis of the consolidation is externally
re-verified (parsimony spec §13.2). The open problems above are exactly the
frontier the census's downstream refusals will reach in order: P2/P3 when
contact lands (RZ-30), P4 as the tracer's exhaustiveness obligation, P1 at
the rational Carrier (RZ-40), P5 as the pipeline's soundness theorem — the
program's own §2 statement upgraded from doctrine to proof.

---

## External adjudication 2026-10-16 — RESOLVED (conditional form)

An external agent adjudicated P1-P5. Verdict per problem: **conditionally
proved** - sound theorems under explicitly enumerated certificate hypotheses.
Key corrections to the ORIGINAL statements (the framer was wrong twice):

- P2(a) as stated was FALSE (classification is not constant on balls centered
  on a transversal intersection). Replacement: quantitative regular-chart
  stability (four-sector persistence via a verified implicit-function chart).
- P4(a) as stated was FALSE (boundary-dense seeds cannot detect closed
  interior components). Replacement: certified-cover exhaustiveness - the
  whole domain is partitioned into Excluded/RegularChart/SingularChart leaves
  with incidence matching; the marcher becomes an optimization, not the
  completeness authority.
- P1's obstruction is denominator ZEROS (0 in W(B)), not nonpositive weights;
  removable singularities (N=W) are representation-level, not geometric;
  admission condition is inf|W|>0 (negative weights normalize by -1).
- P5's converse must be exact-radius (distance to the opposite-decision set)
  + reachability, not certified-margin violation; certified margins are
  sufficient proof objects, exact margins generally unnecessary.

Three reusable certificate objects: Exclusion, RegularChart, GlobalCover.
P2.1's regular-chart theorem is the Krawczyk primitive the parsimony spec
already banks - the new theory is mostly WIRING. Narrowed theorem set R1-R7
(replaces the 15 sub-problems): Bernstein sign-cover completeness; conditioned
centered-residual convergence; quantitative regular-chart existence/uniqueness;
Hessian+rank-one contact classification; cover-based intersection-graph
completeness (with independent-checker soundness); mixed exact/interval
composition soundness; local-metric+coverage-to-global-topology transfer.

The Certified Realization Theorem (conditional form): with valid denominator
certificates, exhaustive verified chart decompositions, certified incidences,
stage denotational contracts, and verified decision robustness, the accepted
output satisfies the composed denotation contract and the component graph is
complete. Remaining obligations: rank-zero/higher-order singular contacts
(typed refusals until then); termination fairness of the actual cover
generator; the per-primitive denotational contracts (split/select/assemble
preserve set semantics).

Full adjudication text archived at loop/results/THEORY-ADJUDICATION-1.md.
The seven theorems map to packet acceptance criteria: R2 -> RZ-29/30 (the
regular-chart certificate IS the H1 conversion), R4/R5 -> R2's exhaustiveness
record, R1/R2 -> the rational Carrier (RZ-40), R6/R7 -> the soundness
theorem the spec section 2 states as doctrine.
