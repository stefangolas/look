# External Theory Problems — Certified Contact-Arc Flux Integration (A4 stage 2)

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Authored 2026-09-26 by the orchestrator. These seven problems are
self-contained: an external agent needs NO access to any codebase. Each
problem states its own setting inline; the common mathematical setting is in
§1 and the required soundness conventions in §2. Everything a problem assumes
is either proved here, cited as classical with a reference, or explicitly
listed as part of the deliverable.

Deliverable conventions for every problem:

- **D1.** Theorem statements with COMPLETE proofs. A proof that cites a
  classical result must name it precisely (not "by standard arguments") and
  confirm its hypotheses hold here.
- **D2.** Algorithm pseudocode where the problem asks for one, with every
  branch either proved correct or typed as a refusal (no geometric assertion).
- **D3.** At least one worked numeric example with outward-rounded interval
  arithmetic, carried to enough digits that the rounding directions are
  checkable by hand.
- **D4.** A list of anything the solver could NOT prove, stated as a
  conjecture with the evidence for and against. An honest partial solution is
  acceptable; an overclaimed one is discarded.

Problems are independent except where noted: B, C, D, E, F, G depend only on
§1–§2. A depends on all others' statements but not their solutions.

---

## §1. Common setting and notation

**Patches.** Let

  p : D_p = [0,1]^2 → R^3,   q : D_q = [0,1]^2 → R^3

be polynomial tensor-product Bernstein patches,

  p(u,v) = Σ_{i,j} p_ij B_i^m(u) B_j^n(v),

with control points p_ij ∈ R^3, and similarly q of bidegree (m', n'). All
arithmetic on certificates is **outward-rounded interval arithmetic**: every
interval enclosure [lo, hi] satisfies lo ≤ true value ≤ hi with lo rounded
down and hi rounded up at the working precision.

**Bernstein facts (classical).** The Bernstein basis B_i^n is nonnegative on
[0,1] and Σ_i B_i^n = 1. Consequently p([0,1]^2) lies in the convex hull of
its control points (the convex-hull property), and restriction of a Bernstein
patch to a sub-box has control points obtained by two de Casteljau
subdivisions, which is an affine-stable, exact-in-real-arithmetic operation.

**The intersection system.** Define

  F : R^4 → R^3,   F(u, v, s, t) = p(u, v) − q(s, t),

with Jacobian DF = [p_u, p_v, −q_s, −q_t] ∈ R^{3×4}. For k ∈ {1,2,3,4} let
M_k denote the determinant of the 3×3 matrix obtained from DF by deleting
column k. Each M_k is a polynomial in (u,v,s,t).

**Certified regular arc box** (a standard parametric Krawczyk argument;
stated here as given):

> Let X = Y × T ⊂ R^4, with Y a box in the three dependent coordinates and
> T = [τ⁻, τ⁺] an interval in the remaining (excluded) coordinate τ. Let
> x₀ ∈ Y, let C be a nonsingular real 3×3 matrix, and define the parametric
> Krawczyk operator
>
>   K(Y,T) = x₀ − C[F](x₀,T) + (I − C[D_x F](Y,T))(Y − x₀),
>
> where [·](box) denotes an outward interval enclosure over the box. If
>
>   K(Y,T) ⊆ int Y,
>
> then for every τ ∈ T there exists exactly one x = φ(τ) ∈ Y with
> F(x, τ) = 0; φ is continuous, and if F is C^r then φ is C^r; and
> F⁻¹(0) ∩ (Y×T) = { (φ(τ), τ) : τ ∈ T }. Moreover φ satisfies the
> implicit ODE
>
>   φ'(τ) = −D_xF(φ(τ), τ)⁻¹ F_τ(φ(τ), τ).            (★)

A box X = Y × T satisfying the inclusion is called a **certified regular arc
box**, and the quadruple (X, excluded coordinate τ, C, the inclusion) is its
certificate. On such a box the solution set is a single C¹ arc, graph over τ.

**Transversality given.** We work throughout in the transversal regime: the
patches' tangent planes are nowhere parallel on the contact set. Where a
certificate for transversality over a box is needed, the available instrument
is: the determinant det(d, n_p, n_q) has certified strict sign over the joint
parameter box, where d is a fixed direction, n_p = p_u × p_v and
n_q = q_s × q_t are the unnormalized normals. This certifies rank DF = 3 on
the box (normal cones intersect only away from parallelism).

**The flux functional.** For an oriented parameter region R ⊆ D_p with
piecewise-C¹ boundary, define the volume-flux density

  ρ(u,v) = (σ_p / 3) · p(u,v) · (p_u × p_v)(u,v),

a polynomial for unit-weight patches (σ_p = ±1 is the patch orientation).
Define

  H(u,v) = ∫₀^u ρ(ξ, v) dξ,

also a polynomial. **Bernstein antiderivative fact (given, proved):** if
ρ = Σ_{i=0}^n Σ_j b_ij B_i^n(u) B_j^r(v), define coefficients h by
h_0j = 0 and h_{i+1,j} = h_ij + b_ij/(n+1); then with

  H = Σ_{i=0}^{n+1} Σ_{j=0}^r h_ij B_i^{n+1}(u) B_j^r(v)

one has ∂H/∂u = ρ identically, by the Bernstein derivative identity
d/du Σ h_i B_i^{n+1} = (n+1) Σ (h_{i+1} − h_i) B_i^n.

**Green reduction (given, proved).** For α = H(u,v) dv, dα = ρ du∧dv, so by
Stokes

  ∫∫_R ρ du dv  =  ∮_{∂R} H(u,v) dv.               (Green)

The boundary ∂R consists of (i) portions of the original domain boundary
∂D_p (straight or certified edges of the square) and (ii) contact arcs — the
projection of the SSI solution set into (u,v). Along a contact arc
γ(τ) = (u(τ), v(τ)) the contribution is

  I_γ = ∫_T H(u(τ), v(τ)) · v'(τ) dτ,               (ArcFlux)

with the integrand enclosable from (★) and interval evaluation of H.

**Determinism convention.** Every quantity defined below must be a pure
function of its inputs with no dependence on iteration order of unordered
containers, thread count, or address-hash order. Where an algorithm sums
floating-point numbers, the summation discipline must be fixed by the
algorithm itself.

---

## §2. Common soundness conventions

**S-one-sided.** A computed claim is either (a) certified — carries an
outward enclosure that provably contains the true value; (b) refused — a
typed refusal asserting nothing geometric; or (c) delegated — passed to a
slower sound fallback. No result may be "approximately certified." Every
algorithm below must preserve this: a failed hypothesis produces a refusal,
never a weakened claim.

**S-refinement-closed.** Certified claims survive subdivision: if a predicate
is certified on a box, it is certified on every sub-box (monotonicity of
interval enclosures). If a refusal fires on a box, the algorithm may retry on
sub-boxes; the union of certified results over children plus refusals must
cover the parent's obligation (completeness bookkeeping).

**S-cost.** Where a problem asks for cost bounds, state them as functions of
the geometric quantities named in the problem (arc length, certificate
radius, degree, budget), with explicit constants, not as empirical claims.

---

## Problem A. Minimal certified-primitive inventory

**Difficulty: moderate. Depends on: none (but read all other problems first
if possible).**

The end goal of the whole set is a single theorem-shaped contract:

> Given (i) the two patches p, q with all interval evaluators assumed
> available (evaluation of p, its derivatives up to order 2, q likewise, and
> outward enclosures of each over any parameter box); (ii) a finite certified
> decomposition of the contact set Z = F⁻¹(0) into certified regular arc
> boxes (per §1) and exceptional boxes carrying no geometric claim; (iii) the
> projected contact arcs γ and the labelled connected regions of
> D_p \ γ — produce a certified outward enclosure of ∫∫_R ρ du dv over every
> fully resolved region R, and hence of the total Boolean flux of p, with
> every unresolved piece covered by a typed refusal.

**Task A.1.** Derive the **minimal complete inventory** of certified
primitives (each: exact input contract, exact output contract, failure mode,
cost) into which the computation decomposes. Prove the decomposition: show
that the pipeline (arc certificates → ArcFlux per arc → domain-edge exact
integrals → aggregation) computes the Green identity exactly as stated, and
that each step's correctness needs only its primitive's contract.

**Task A.2.** For each primitive, state which of the other problems (B–G)
supplies its justification, or prove directly that it is classical
(e.g. interval evaluation of a polynomial by Bernstein hull, exact by
outward rounding).

**Task A.3.** Prove a **no-hidden-decision lemma**: the pipeline contains no
branch whose outcome is chosen from floating-point comparisons of uncertified
quantities. Equivalently: every branch predicate is one of — certified strict
sign, certified inclusion, certified emptiness, canonical tie-break on
certified data, or typed refusal.

**Acceptance.** The inventory table plus the decomposition proof plus the
no-hidden-decision lemma. A reviewer unfamiliar with CAD must be able to
implement the pipeline from the table alone.

---

## Problem B. A priori segment-width bound for arc continuation

**Difficulty: moderate. Depends on: §1–§2 only.**

Inside one certified regular arc box the arc is a graph; adjacent boxes are
stitched by continuation (splitting T and re-certifying). The practical
question is: **how wide may the parameter segment T be while the Krawczyk
inclusion is still provable?** — answered BEFORE evaluating anything
expensive, from cheap interval bounds.

Fix notation: y = mid Y, r = rad Y (componentwise; ρ = ‖r‖_∞), A = [D_xF](Y×T),
C = (mid A)⁻¹, κ = ‖C‖_∞, Δ = rad A (componentwise; δ = ‖Δ‖_∞),
g = ‖[F_τ](y,T)‖_∞, L_xx = ‖[D²_xF](Y×T)‖_∞, L_xτ = ‖[D_xτF](Y×T)‖_∞, where
‖·‖_∞ is the operator norm induced by the ∞-norm, and all bracketed
quantities are outward enclosures over the stated boxes.

**Task B.1.** Prove the sufficient condition:

> If κ·δ < 1 and κ·φ/(1 − κ·δ) < ρ, where φ = ‖[F](y,T)‖_∞, then
> K(Y,T) ⊆ int Y.

(Here Δ enters through the contraction term, φ through the residual; note
the contraction condition does NOT multiply by diam Y — the diameter enters
only through the residual. Verify this carefully; a wrong dependence here is
the classic error.)

**Task B.2.** Under the derivative bounds above, prove:

  δ ≤ L_xx·ρ + L_xτ·w,   φ ≤ g·w   (w = rad T),

and that taking ρ = 2κ·g·w satisfies the residual condition whenever
κ·δ ≤ 1/2, yielding the **a priori segment bound**

  w ≤ 1 / ( 2κ ( 2κ g L_xx + L_xτ ) ).               (SegBound)

State precisely which hypotheses each step needs, and confirm the algebra.

**Task B.3 (necessity of narrowing).** Prove the counterexample: let
F(x, τ) = R_z(τ) x − c, where R_z(τ) is rotation about the z-axis by angle τ
and c ≠ 0 is any point off the axis. This F is regular everywhere
(det D_xF = 1), yet over any T containing [0, π] no single matrix C can
satisfy ‖I − C·D_xF‖ < 1 uniformly: for the τ = 0 and τ = π blocks this
would force ‖I − C‖ < 1 and ‖I + C‖ < 1 simultaneously, whence
‖I − C‖ + ‖I + C‖ ≥ ‖2I‖ = 2 — a contradiction. Conclude: segment narrowing
(subdivision of T) is necessary in general, and (SegBound) is the a priori
predictor of where.

**Task B.4.** Deliver the **gate algorithm**: inputs are the enclosure
bounds (κ, g, L_xx, L_xτ); output is either "accept segment of width w" or
"split T" — with proofs that (i) acceptance implies the Krawczyk inclusion
is certifiable at that width (not that it IS certified — the inclusion check
still runs), and (ii) repeated splitting terminates (each split halves w, so
any positive target width is reached in ⌈log₂(T_width/w)⌉ splits).

**Task B.5.** Worked example: F(x,τ) = R_z(τ)x − c with c = (1,0,0),
Y = [0.9,1.1]³, T = [−0.1, 0.1]. Compute all bounds, apply (SegBound), and
state the widest certified segment.

**Acceptance.** B.1–B.4 as theorems with complete proofs; B.5 with explicit
outward-rounded numbers.

---

## Problem C. Canonical chart selection for arc boxes

**Difficulty: moderate–hard. Depends on: §1–§2 only.**

A certified regular arc box needs a choice of excluded coordinate τ ∈
{u, v, s, t} and dependent triple. Several minors may be certifiable nonzero
on the same box. The choice must be **canonical** (determinism) and must not
destabilize the stitching of adjacent arc boxes into one continuous curve.

**Task C.1.** Define a canonical rule — for example: "among all columns k
whose minor M_k has certified strict sign on the box, choose the smallest
index; if none, the box is exceptional (no chart)" — or a better rule of
your design. Prove whatever regularity the rule needs: the rule is a total
function on certified boxes, computable from certified data only (S: no
floating-point comparisons of uncertified quantities).

**Task C.2 (stability under refinement).** Prove: if a box B has certified
minor M_k with margin μ > 0 (i.e. 0 ∉ enclosure of M_k with distance ≥ μ
from 0 — define margin rigorously from the outward enclosure), then every
sub-box B' ⊆ B also has M_k certified with margin ≥ μ. Conclude the chosen
chart is constant along any refinement chain that starts below a
margin-μ box: chart thrash cannot occur inside a certified region, only at
its frontier.

**Task C.3 (compatibility on overlaps).** Two adjacent certified regular arc
boxes whose closures overlap: prove the graph representations agree on the
overlap — i.e. the unique zero of F in the overlap is simultaneously
φ₁(τ₁) for both charts, so stitching is well-defined and yields a single
C¹ curve. (This is where uniqueness from the Krawczyk inclusion does the
work; state it as a lemma with proof.)

**Task C.4 (ties).** If two different minors are both certified on the same
box, prove that the induced graph representations are the same set of points
in R⁴ (both are F⁻¹(0) ∩ box), so the choice affects only the numerical
conditioning, never the geometry. Conclude that a canonical tie-break is
required for determinism but cannot affect correctness.

**Task C.5 (exceptional frontier).** Prove: the union of (a) certified
regular arc boxes and (b) boxes refused for want of a certified minor covers
every solution point of F = 0 in the initial domain — i.e. a solution point
lying in no certified arc box must lie in some refused box, and if the
refinement of refused boxes is continued exhaustively, every solution is
either eventually charted or lies in a box on which no minor has a
certified sign at any refinement depth. State the completeness statement
precisely and prove it by compactness.

**Acceptance.** The rule with its totality proof, C.2–C.5 as lemmas with
complete proofs, and pseudocode of the per-box chart decision (≤ 20 lines).

---

## Problem D. Rational-weight flux: how far does exactness go?

**Difficulty: hard. Depends on: §1–§2 only.**

For unit-weight patches the density ρ is polynomial and the Green primitive
H is polynomial: the pipeline is exact (up to outward rounding of interval
evaluations). Real CAD patches carry positive rational weights W(u,v):

  P(u,v) = N(u,v)/W(u,v),   N, W tensor Bernstein, W > 0 on D_p.

Background fact (given, proved): for the symmetric divergence field
F_a(x) = (x − a)/3 with any fixed center a, the volume-flux integrand of the
rational patch is

  g(u,v) = (1/3) · det(Q, Q_u, Q_v) / W³,   Q := N − a·W,

where Q and its derivatives are polynomial and the numerator det(Q,Q_u,Q_v)
is a polynomial. (The symmetric choice of field is load-bearing: it is what
makes N and aW combine homogeneously into Q.)

**Task D.1.** Determine the exact structure of the Green primitive for the
rational case: seek α = H dv with ∂H/∂u = g. Prove whether H can be chosen
rational with an explicit denominator (e.g. a cumulated form of
det(Q,Q_u,Q_v)/W² — derive what is actually true), and characterize exactly
what is lost relative to the unit-weight case.

**Task D.2 (the exact/enclosed split).** Prove a theorem of the form:

> The flux over a region R with piecewise-C¹ boundary decomposes as
> (exact polynomial boundary integral over ∂D_p portions) + (one-dimensional
> integrals along contact arcs and certified domain edges whose integrands
> are (polynomial in arc parameters) × (W ∘ γ)^(−k) for explicit small k),
> and each such 1D integrand is enclosable by the negative-binomial
> reciprocal expansion below whenever W ≥ w₀ > 0 is certified on a tube
> around the arc.

Derive the value(s) of k and the exact polynomial factors.

**Task D.3 (reciprocal expansion).** On a box where W = c + z with c > 0
certified and |z| ≤ ρc with ρ < 1: W⁻³ = c⁻³ Σ_{k≥0} (−1)^k C(k+2,2) z^k.
Prove the certified tail bound

  |W⁻³ − c⁻³ Σ_{k=0}^{K} (−1)^k C(k+2,2) z^k| ≤ M_z · c⁻³ · T_K(ρ),

where M_z bounds |z|·(interval-correctly) on the box, and verify in closed
form that T_K(1/2) = (K² + 7K + 14)/2^{K+1}. Give the general T_K(ρ) and
prove the order bound K_ε = O(log(1/ε) + log log(1/ε)) for target ε.

**Task D.4 (decision rule).** State and prove the final decision rule: for
which certified weight profiles is the arc contribution *exact* (no
truncation), for which is it *enclosed with explicit tail*, and for which is
it refused. The rule may use only certified data (minimum of W on a tube,
from the admission certificate).

**Acceptance.** D.1–D.4 as theorems with complete proofs. The theorem of
D.2 is the deliverable's centerpiece; a proof that H is NOT rational with
any low-degree denominator (if that is the truth) is as valuable as the
positive statement.

---

## Problem E. Order-independent aggregation of certified contributions

**Difficulty: moderate. Depends on: §1–§2 only.**

The arc contributions and exact edge integrals are aggregated into one
outward enclosure of the total flux. Aggregation must be **bitwise identical
regardless of evaluation order and thread count** (determinism convention,
§1). Three disciplines are candidates:

  (a) exactly-rounded summation (Shewchuk expansion arithmetic or a
      superaccumulator);
  (b) a fixed-shape pairwise reduction tree independent of thread count;
  (c) interval accumulation with a running outward enclosure.

**Task E.1.** Prove for (a): summing n floats with Shewchuk's
expansion algorithm (TwoSum/TwoProduct error-free transformations)
communicatively yields a final rounding (add the expansion components in any
order, then round once) that equals the correctly-rounded exact sum of the
inputs — hence is independent of summation order. State precisely the
required final-rounding step and prove order-independence. Address the
standard subtlety: the expansion itself may depend on order, but its exact
real value does not; the final rounding of an exact real value is unique.

**Task E.2.** Prove for (c): accumulating interval contributions
([a_i^lo, a_i^hi]) into a running outward enclosure, with each partial sum
computed by exactly-rounded arithmetic and rounded outward, yields a final
enclosure that contains the exact interval sum and is bitwise independent of
order. (Note the enclosure sum is itself order-independent as a real
interval; the content is showing the computed rounding is too.)

**Task E.3.** For (b), prove the best available error bound relative to the
exact sum (standard floating-point pairwise-sum error bound, with explicit
constant), and state the condition on thread scheduling under which the
"fixed shape" claim holds. If thread-count independence cannot be proven for
(b) without constraining the scheduler, prove that instead and say so.

**Task E.4 (attribution diagnostic).** A natural audit: across processes and
thread counts, record the multiset of pairs (item_id, contribution.to_bits()).
Prove: identical multisets across all runs imply any residual nondeterminism
is confined to the aggregation step; differing multisets imply upstream
nondeterminism that no summation discipline can fix. State this as a theorem
about the pipeline of Problem A.

**Task E.5.** Recommend one discipline for the aggregation of Problem A
(consider: contribution counts are large — millions of cell/arc terms;
interval inputs; the requirement is bitwise determinism, not maximal
accuracy), with cost in flops per term relative to naive summation, and
prove the recommendation satisfies the determinism convention.

**Acceptance.** E.1 and E.2 as theorems with complete proofs; E.3–E.5 with
proofs or explicitly labeled conjectures.

---

## Problem F. Tolerance budget allocation across boundary integrals

**Difficulty: moderate. Depends on: §1–§2 only (D.3 helpful but not
required).**

There are N one-dimensional certified integrals (contact arcs and certified
domain-edge portions, per Problem A). Each arc i has:

- an **intrinsic floor** f_i > 0: even with perfect quadrature, the arc's
  certificate only encloses its parameter path to rad(φ) > 0, so the
  contribution enclosure cannot be tighter than
  f_i = rad(φ_i) · L_i · sup|integrand| (arc length × integrand sup) —
  prove this floor statement rigorously from the ArcFlux formula and the
  Krawczyk certificate;
- a **refinement response**: with order-r validated quadrature on segments
  of width h, the integrated remainder is O(h^{r+2}) (prove this from
  Taylor's theorem with outward derivative bounds — the local remainder is
  O(h^{r+1}, integration adds one power);
- a **cost model**: c_i(h) segments of width h cost ∝ L_i/h evaluations.

The **global budget** is absolute: the sum of enclosure widths must satisfy
Σ_i w_i ≤ ε · |V_enclosure|, where V_enclosure is the a priori bounding-box
volume of the solid (given, finite) and ε the target relative tolerance.

**Task F.1.** Formalize allocation: choose per-arc target widths w_i to
minimize total cost Σ c_i(w_i) subject to Σ w_i ≤ B, w_i ≥ f_i. Prove the
feasibility characterization: a solution exists iff B ≥ Σ f_i.

**Task F.2 (floor infeasibility).** If B < Σ f_i, prove that no integration
discipline can meet the budget: the floors are properties of the
certificates, not of the quadrature. Conclude the only sound moves are
(θ1) re-certify arcs at smaller rad(φ) (a certificate-quality action, not an
integration action), or (θ2) typed refusal of the budget claim. State the
refusal's content precisely (what it asserts and does not assert).

**Task F.3 (greedy optimality).** For the equal-cost-per-refinement model
(each unit of width reduction on any arc costs the same), prove the
**max-width-first greedy rule** is optimal for reaching Σ w_i ≤ B: an
exchange argument — if a feasible schedule refines a smaller available item
while a larger one is unrefined, swapping never increases total refinement.
Write the proof completely, including the floor constraints.

**Task F.4.** For the unequal-cost model c_i(h) = k_i/h, derive the optimal
allocation (Lagrange/KKT: marginal cost per unit width equalized across
arcs, floors respected) and prove it. Compare with F.3's greedy rule: state
when they coincide.

**Task F.5.** Termination: prove the refinement loop that (1) repeatedly
applies the allocation, (2) refines the chosen arc's quadrature, (3) shrinks
the arc's enclosure width, terminates with every width within its floor and
the budget met or the F.2 refusal fired. Bound the iteration count in terms
of the initial widths, floors, and r.

**Acceptance.** The floor theorem (F.1's first part) proved from the ArcFlux
formula — this is the intellectual core; then F.1–F.5 with complete proofs.

---

## Problem G. Certified derivative recursion for the arc integrand

**Difficulty: moderate. Depends on: §1–§2 only.**

High-order validated quadrature of I_γ = ∫_T H(u(τ),v(τ)) v'(τ) dτ needs
certified enclosures of the integrand's derivatives up to order r on each
segment. The arc path satisfies the implicit ODE (★) and its higher
derivatives follow by repeated differentiation of F(φ(τ), τ) = 0.

**Task G.1.** Derive the explicit recursion: given outward enclosures of
F, its partial derivatives up to order r+1 on the box, and the Krawczyk
certificate (C ≈ (D_xF)⁻¹), give recursive formulas for enclosures of
φ', φ'', …, φ^(r) and prove each is a valid outward enclosure. The recursion
involves only: (i) interval evaluation of F's partials, (ii) products and
sums, (iii) one fixed interval matrix inversion via C. Make every step
explicit — no "and so on".

**Task G.2.** For the flux integrand
h(τ) = H(u(τ), v(τ)) · v'(τ): H is a polynomial with known Bernstein
coefficients, so H and its partial derivatives H_u, H_v, H_uv, … are exactly
computable coefficient-wise (Bernstein derivative identity). Derive
h^(j)(τ) as an explicit finite combination of {H's partials at (u(τ),v(τ))}
and {φ's derivatives up to order j+1} (Faa di Bruno or a manageable
Bell-polynomial form), and prove the combination is exhaustive: no other
terms appear.

**Task G.3.** Prove the enclosure composition: outward intervals for each
factor, multiplied outward, yield a valid outward enclosure of h^(j)(τ) on
a segment; state the width growth as a function of j, rad(φ), and the
F-partials' enclosure widths, and prove the growth bound.

**Task G.4.** Conclude the quadrature theorem: with the recursion of G.1–G.3,
validated Taylor quadrature of order r produces a certified enclosure of
I_γ with integrated remainder O(h^{r+2}) per segment of width h; state the
complete error budget (Taylor remainder + enclosure widths) and prove it.
Note where the intrinsic floor of Problem F enters and confirm consistency:
as rad(φ) → 0 with fixed r, the enclosure width is dominated by the floor,
not the quadrature.

**Acceptance.** G.1–G.4 with complete proofs and one worked example:
F(x,τ) = R_z(τ)x − c as in B.5, computing φ', φ'' enclosures and the
order-2 quadrature bound explicitly.

---

## Consumption notes (for the orchestrator, not the external agent)

- Problems B, C, E, F map directly onto packet fixtures: B → the O2
  pre-continuation gate; C → chart selection determinism; E → the
  aggregation contract (discharges the LP-W4-BASELINE-REANCHOR class); F →
  the per-arc tolerance share; G → the T16/T17 integrand machinery; D → the
  exactness scope decision; A → the substrate audit's shape.
- A solution that arrives with proofs for B + E + F is already sufficient to
  author the A4 stage 2 packet with its three hardest fixtures pre-made.
