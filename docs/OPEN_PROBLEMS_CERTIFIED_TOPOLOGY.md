# Open theory problems — certified topology of patch-patch intersection curves

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Compiled 2026-09-25 from a review of `docs/RECURSIVE_TOPOLOGY_SPEC.md` and
`docs/RECURSIVE_TOPOLOGY_ADDENDUM_A12.md`. Every problem below is stated
self-contained: the shared setting is defined in section 0, and no problem
refers to implementation symbols, packet identifiers, or internal jargon.
Provenance is cited only at the end of each problem.

## 0. Shared setting and notation

**Geometry.** Let

    G = (G1, G2, G3),   Gr : R^4 -> R real polynomials,

each G_r a product of tensor-product Bernstein patches over a box
B0 = [a1,b1] x [a2,b2] x [a3,b3] x [a4,b4] (for a pair of bicubic patches,
each G_r has per-variable degree (3,3,3,3)). Let

    Z = { x in B0 : G(x) = 0 },

assumed throughout to be a smooth real space curve: the 4x3 Jacobian DJ has
rank 3 at every point of Z, and the cofactor (minor) vector

    tau = (tau_1, ..., tau_4),   tau_k = (-1)^k det( DJ with row k deleted )

satisfies tau(x) != 0 on Z. tau spans the normal space of Z; tau is
orthogonal to the tangent direction, and |tau(x)| equals (up to sign) the
product of the three nonzero singular values of DJ(x).

**The projection function and its iterates.** For a unit direction
d in R^4 let

    g = d . tau  (a real polynomial on B0),   L_tau = tau . del  (flow
    derivative along the cofactor field — again a polynomial operator),
    g_m = L_tau^m g  (m-fold composition; still a polynomial).

Parametrizing Z by arc length (gamma, |gamma'| = 1), g o gamma = (d . t_hat)|tau|,
where t_hat is the unit tangent. Zeros of g o gamma are exactly the critical
points of the linear projection l_d(x) = d . x restricted to Z. If such a
zero p* has order m (the order of the zero of g o gamma at p*), then: m = 1
is a nondegenerate fold; odd m is a strict extremum of l_d on Z; even m is a
stationary pass-through. The curvature vector kappa = d t_hat/ds at p*
satisfies grad g(p*) . tau(p*) = |tau|^2 d . kappa(p*), so:
d . kappa(p*) != 0 forces m = 1; kappa(p*) != 0 with d perp kappa(p*) forces
m >= 2 in that direction (class B1); kappa(p*) = 0 forces m >= 2 in every
direction (class B2, the space-curve inflection). If l_d is constant on a
germ of Z then g o gamma is identically zero there (the non-isolated class).

**Bernstein enclosures.** For a polynomial p in tensor-product Bernstein
form on a box X (coefficient grid b^X_I over multi-indices I, per-variable
degrees n_i(X)), the range enclosure is

    [[p]](X) = [ min_I b^X_I , max_I b^X_I ]   (valid by convex hull),

and subdivision is the de Casteljau split: the coefficients of a child
X' ⊂ X are convex combinations of the parent's. Define the enclosure
constant

    D_i(p; X) = max_I | Bernstein coefficient of d/dx_i p on X |,
    L(p; X)   = sum_i D_i(p; X).

Two classical identities (proved, and used silently below): (i) the
Bernstein coefficients of d/dx_i p on X are n_i(X) (b^X_{I+e_i} − b^X_I) /
w_i(X), where w_i(X) is the i-th side length; (ii) subdivision coefficients
are convex combinations of the parent's, hence for every subbox
X ⊆ X0, L(p; X) <= L(p; X0). Consequently the hull width satisfies
width([[p]](X)) − (true range width) <= L(p; X) w(X).

**The certificate radius.** With

    tau_min = min |tau| and sigma_min = min sigma_3(DJ) over the
              eta-neighborhood of Z (eta = min(reach(Z), sigma_min/(2 L1))),
    Jhat    = max |coefficient of dG_r/dx_i| over r, i (coefficient scale),
    L1      = max_{r,i} sum_j D_j(dG_r/dx_i),
    L_tau   = 36 Jhat^2 L1,

define

    r* = min( tau_min / (3 L_tau) ,  min(sigma_min, 1) / (20 L1) ).

The two structural theorems consume r*: (a) every sufficiently small box
meeting the gate hypotheses certifies (Krawczyk contraction for the locating
system; the Rolle test below); (b) the leaf count of the subdivision tree is
O(Lambda / r*), Lambda = length of Z in parameter space. All enclosures are
computed in outward-rounded interval arithmetic over binary64 floating point;
the correctness of that rounding model is an external obligation (problem P5).

**The Rolle certificate.** On a leaf box X whose boundary Z ∩ dX consists of
2k certified transversal crossings, if [[g_m]](X) does not contain 0 for some
m >= 1, then Z ∩ X is exactly k open arcs (k = 0 certifies emptiness), there
are no closed components, and l_d has at most m critical points per arc
counted with multiplicity. Proof: the flow of tau preserves Z; along each
flow line f(t) = g(phi_t(p)) has m-th derivative f^(m) = g_m o phi_t of
constant sign, so iterated Rolle bounds the zeros of f and a periodic f
would force a sign-definite integral to vanish. The ladder tries
m = 1, 2, ..., M_cap (an operational cost cap, currently 3–4) and falls
through on exhaustion.

---

## P1 — Local monotonicity of the enclosure constant under subdivision

**Statement.** Let p be a real polynomial in tensor-product Bernstein form
on a box X, and X' ⊂ X a de Casteljau child. Define L as in section 0.
Prove or disprove:

    (H)   L(p; X') <= L(p; X).

**Known.** For p given directly as a Bernstein grid, (H) is essentially a
corollary: by identity (i) the child's scaled differences are the Bernstein
coefficients of d/dx_i p on X', and by identity (ii) those are convex
combinations of the coefficients of d/dx_i p on X; taking maxima preserves
the inequality. This also yields the weaker root-bound form
L(p; X_k) <= L(p; X0) for every descendant X_k, which is all that the depth
prediction k_m = log2( w0 * L(g_m; X0) / |g_m(p*)| ) needs to be a genuine
upper bound on certification depth.

**Open.** Three things are not written down, and one of them is load-bearing
for the implemented path:

1. *Composition commutes with subdivision?* The polynomial g_m is not
   evaluated; it is constructed by m-fold symbolic composition of the
   operator tau . del on coefficient grids (degree growth per composition:
   per-variable increment (A_j − 1), where a_r = per-variable degree vector
   of G_r and A = a_1 + a_2 + a_3). The descendant grid of g_m is obtained
   by subdividing the composed grid. Prove that subdividing the composed
   grid equals composing the operator on the subdivided grids (exact
   arithmetic), i.e. that de Casteljau commutes with the substitution the
   composition performs. If it does, (H) holds for g_m by the corollary
   above; if it does not, the monotonicity claim must be re-proved for the
   composed representation directly.
2. *The outward-rounded analogue.* All enclosures are outward-rounded.
   State and prove the rounded form: L computed with directed rounding on
   the child's grid satisfies L(p; X') <= L(p; X) + eps(degree, m,
   coefficient scale), and quantify eps well enough that the depth
   prediction absorbs it (one or two bits).
3. *Rate.* Nothing is claimed about how fast L shrinks with depth. Under
   (H) the local constants are monotone; whether they decrease geometrically
   (at a rate coupled to the width shrink) determines whether per-depth
   adaptive budgets can be tightened below the root-constant budgets. Even
   a one-dimensional counterexample or proof would settle the shape of the
   adaptive policy.

**Why it matters.** The adaptive-budget instrument and the depth-prediction
calibration both consume L as if monotone. The root-bound form (provable)
makes the *predictions* sound; only local monotonicity makes *per-child
recomputation* sound, i.e. budgets that tighten as the recursion deepens.
The gap between "asserted with a proof sketch" and "proven in the exact and
rounded setting" is one lemma plus one rounded lemma away — but until
written, every adaptive ceiling is an empirical constant.

**Falsifier.** A polynomial and split with L(p; X') > L(p; X) in exact
arithmetic (convexity argues none exists for a direct grid, so any
counterexample must route through the composition or the rounding).

*Provenance: addendum A12.5 (stated as Hypothesis (H) with a proof sketch);
spec E1/E3/E4 (the two identities, proved there).*

---

## P2 — A certified lower bound for the certificate radius

**Statement.** Produce an algorithm that, given the Bernstein coefficient
grids of G on B0 and a rational eta > 0, outputs rational numbers
(t, s, rho) together with a machine-checkable proof that

    |tau(x)| >= t   and   sigma_3(DJ(x)) >= s

for every x in the eta-neighborhood of Z inside B0 — and hence that

    rho = min( t / (3 L_tau) , min(s, 1) / (20 L1) )  <=  r*

is a certified lower bound on the certificate radius, with the additional
check rho > r_eps (the precision floor of problem P5).

**Known.** The formula for r* and its role (termination; leaf count
O(Lambda / r*)) are proved. Current practice computes tau_min and sigma_min
by *sampling* — at certified boundary crossings and at the centers the
recursion actually visited. This is a heuristic in both directions, though
the hazard is COMPLETENESS, not soundness: every certificate is
self-validating at use time (an interval hull clearing zero, or a Krawczyk
contraction test, on the actual box — sound at any width), so a wrong r*
never fabricates a verdict. What it corrupts is termination and cost: an
overestimate routes leaves to refusal earlier than the theory justifies
(the persistent-R class); an underestimate burns budget subdividing past
where certification was already available. The off-curve exclusion constant g_eta = min |G(x)| over
dist(x, Z) >= eta has exactly the same gap.

**Open.**

1. *Containment.* Any cover-based certificate must first prove that the
   union of the covered boxes contains Z. The standard instrument (interval
   exclusion: discard a box when 0 does not lie in [[G]]) produces a cover
   whose size is itself O(Lambda / r*) — the same order as the leaf budget
   the certificate is supposed to justify. Is there a cheaper instrument?
   Candidates: (a) per-leaf local verification only — verify |tau| >= t and
   sigma_3 >= s on the leaf's own box at certification time, replacing the
   global r* by per-leaf constants (the theorems are local; the global bound
   may be unnecessary); (b) propagation along the flow of tau from certified
   crossings; (c) a theorem that the sampled minimum over the recursion's
   visited set underestimates the true tube minimum by at most a bounded
   factor under the transversality hypothesis. None is currently proved.
2. *The reach.* eta depends on reach(Z) (the minimal radius of curvature),
   which is neither computed nor certified. Either eliminate reach from the
   statement (restate the tube with eta = sigma_min / (2 L1) and re-derive
   the Taylor bound |G| >= sigma_min delta / 2 under the larger tube), or
   certify reach by the same cover machinery.
3. *The floor check.* r_eps ≈ eps_mach * max|coefficient| / tau_min must be
   shown below r* for the corpus at hand; for the iterated rungs g_m the
   coefficient scale GROWS with m (problem P5, item 2), so the floor is
   rung-dependent and the check must be per-rung.

**Why it matters.** Every adaptive depth/node ceiling and the Tangential
routing amendment consume r* as if it were a true lower bound. With a
sampled r*, termination of the amended routing is empirical, and the
unsound direction (certifying outside the theorem's hypotheses) is
reachable by a factor-small sampling error.

**Resolution shapes.** (a) The per-leaf verified-constant variant is the
cheapest and matches the structure of the theorems (all hypotheses are
local); (b) a one-time global certificate amortized over the corpus; (c) a
sampling-error bound. The falsifying measurement for any of them: a pair
where the sampled tau_min exceeds the true tube minimum (the certificate
would then catch it; the sampler cannot).

*Provenance: spec section 7 (Theorem C, constants), section 8 item 1–3;
the sampling practice is the adaptive-budget instrument booked against
Theorem C.*

---

## P3 — The multiplicity cap: completing the refined Bezout argument

**Statement.** Let G = (G1, G2, G3) be a regular sequence on R^4 (rank 3
system of parameters at the point), with per-variable degree vectors
a_1, a_2, a_3 in N^4, and let g = d . tau have degree vector b. At any
p* in Z with rank DJ(p*) = 3 and l_d non-constant on the germ of Z at p*,
the order m of g o gamma at p* satisfies

    m <= per[ a_1 ; a_2 ; a_3 ; b ],

the permanent of the 4x4 matrix of degree vectors (the multihomogeneous
Bezout bound on (P^1)^4), and the same bound caps the SUM of m over all
isolated points of the complex variety V(G, g). For the bicubic corpus
(a_r = (3,3,3,3)): m <= 5346 for coordinate d, m <= 5832 for general d.

**Known (local part, proved).** Rank 3 makes G a regular system of
parameters of the local ring O = C{x}_{p*}, so O/(G) ≅ C{t} via the
complexified analytic parametrization, g maps to (unit) . t^m, hence
dim_C O/(G, g) = m; O regular is Cohen–Macaulay, so this length equals the
proper-intersection multiplicity. This already gives the per-point
dichotomy: either some finite rung has g_m(p*) != 0, or g o gamma is
identically zero on the germ.

**Open (global part).** What the local argument does NOT give is a uniform,
degree-only computable M. That comes from the global intersection theory:

1. *The refined bound.* The standard multihomogeneous Bezout theorem gives
   a sum-of-products-of-permanents form (over subsets of the four P^1
   factors); the single-permanent bound caping the sum over distinguished
   varieties needs the Chow-form / refined Bezout inequality. The intended
   citation (Fulton, Intersection Theory, chapters 7 and 12) has NOT been
   verified to theorem-number precision. Either verify the citation and
   record the exact theorem, or give a self-contained proof of the
   permanent bound for sections of O(a_r) on (P^1)^4 (the factors are
   globally generated, so the standard hypothesis is met).
2. *Positive-dimensional components.* When g vanishes identically on a
   component of Z (the non-isolated class), V(G, g) has positive-dimensional
   parts and the "sum over isolated points" statement must absorb or exclude
   them — the refined inequality bounds contributions of distinguished
   varieties, and the reduction from that to isolated-point multiplicities
   is exactly the step that must be written.
3. *Sharpness.* Equality cases are unexamined; only the upper bound is used,
   so this is a minor open end (it matters only if the cap ever needs to be
   lowered to a sharp value).

**Why it matters.** The dichotomy "some rung m <= M has g_m(p*) != 0, or the
non-isolated class" is the ONLY soundness anchor that lets rung exhaustion
carry geometric meaning. With it, "all rungs up to M vanish" PROVES
isolation failure; without it, rung exhaustion at the operational cap is
pure routing (see P4). The bound also makes the search space finite in
principle: finiteness per germ is analyticity, but a degree-only M is what
makes the ladder's search well-defined without per-point order computation.

*Provenance: addendum A12.4 (the citation is explicitly flagged as
unverified there).*

---

## P4 — Certification coverage above the operational rung cap

**Statement.** The ladder certifies a leaf box containing a critical point
of true order m only if the test at some rung j <= M_cap succeeds, which
requires j >= m (g_j(p*) != 0 iff j >= m for a point of exact order m, and
the interval hull must clear zero at the leaf's width). For cap < m <= M:

- every rung j <= M_cap fails at EVERY depth (the point value g_j(p*) is
  zero for all j < m);
- the calibration instrument of A12.6 does not reach either: it certifies a
  regular root of (G, g_{m-1}), and regularity there is
  grad g_{m-1} . tau* = g_m(p*) != 0 — for m > M_cap the system (G, g_j)
  with j <= M_cap has a SINGULAR root at p* (grad g_j . tau* = g_{j+1}(p*) = 0),
  so the locating Krawczyk does not apply either.

Consequently the leaf containing a critical point of order > M_cap is
uncertifiable by the entire current instrument set at any depth; it
subdivides until the node/depth absolutes fire and terminates as a typed
refusal.

**Open.**

1. *A bounded-cost certificate for the high-order class.* Candidates:
   (a) deflation within the certified setting — Krawczyk on a rank-
   deficiency-revealing system (the spec's named out-of-scope item X1
   suggests exactly this); (b) a structural theorem for the corpus: orders
   above the cap force algebraic conditions on the patch coefficients
   ( vanishing of a resultant / Chow form associated to g_1, ..., g_M_cap )
   that an interval test can exclude on a leaf — proving "high order implies
   a detectable algebraic fingerprint" would convert the refusal into an
   exclusion; (c) accept refusal but prove its cost is bounded: the
   sub-r_m region has radius r_m = |g_m(p*)| / (2 sup |grad g_m|), which
   SHRINKS with m, so the unresolved region is geometrically tiny — derive
   the leaf count of the forever-refusing region and check it is
   O(1) per high-order point at the depth where the absolutes fire.
2. *The cost crossover.* The operational cap is chosen where composition
   cost (grid size N_m grows like product of per-variable degrees: for the
   bicubic corpus, rung m has bidegree <= (9+8m, 8+8m, 8+8m, 8+8m), i.e.
   ~1.2M coefficients at m = 3) overtakes the cost of subdividing deeper.
   This crossover is currently a measured guess. Open: derive it — the
   comparison is between the composition cost (degree growth per rung) and
   the subdivision cost (leaf count to reach r_m for rung m, times per-leaf
   cost), both explicit functions of m; the crossover rung is where they
   cross. A derivation would either justify the cap 3–4 or move it.
3. *The non-isolated class.* When g o gamma ≡ 0 on a germ (l_d constant),
   every rung fails and the calibration system is singular; the fall-through
   is a direction change. Soundness of that escape needs: for every arc of Z
   and every FIXED direction d with g ≡ 0 on the arc, some coordinate
   direction e_k has e_k . tau not identically zero on the arc (true, since
   tau != 0 on Z — but this must be stated as a lemma with the quantifier
   over ARCS, not points: tau could vanish on one direction's zero set
   pointwise without vanishing identically); plus a bound on the number of
   direction retries before the ladder applies in some direction; plus
   census semantics guaranteeing that a direction-changed certification is
   REPORTED as certified (not as a refusal class).

**Why it matters.** The composition "ladder → direction change → subdivide"
is the gate's completeness story for folds. Today its coverage is: certified
for order <= cap; routed (refused) for order in (cap, M]; routed-then-
certified for the non-isolated class. Turning the middle cell into either a
certificate or a bounded-cost refusal is the remaining completeness gap.

*Provenance: addendum A12.4 (cap semantics: routing, not degeneracy
certificate), A12.6 (the regularity obstruction for m > cap is visible in
the calibration construction), A12.7 (case resolution), spec section 9 X1.*

---

## P5 — Depth floors, leaf counts, and the precision floor for the actual split family

**Statement.** The depth and leaf-count theorems are derived for dyadic
midpoint splits of the longest side (width halves every 4 levels; depth
floor ~ 4 log2(w0 / r*)). The implemented recursion splits the MIDDLE HALF
of each edge (a 4-candidate dodge family per axis), for which the width
shrinks by 3/4 per 4 levels along the split axis. Open:

1. *Re-derive the floors for the actual family.* The covering argument
   (Weyl tube formula near Z + far-field bound away from it) is split-family
   agnostic in structure but not in constants: the per-level shrink factor,
   the number of children, and the anisotropy of middle-half splits all
   enter the leaf count and the depth floor. Restate the tube/far-field
   covering for the middle-half family and derive the two constants; verify
   the depth ceiling actually configured (an empirical absolute) exceeds
   the derived floor with margin.
2. *The rung-dependent precision floor.* Certification is impossible below
   r_eps ≈ eps_mach * (coefficient scale) / tau_min. For the composed rungs
   the coefficient scale GROWS (per-variable degree (9+8m, ...) multiplies
   the coefficient magnitudes by combinatorial factors), so the floor for
   rung m is higher than for rung 0. Open: the explicit rung-m floor bound
   (max |coefficient of g_m| bounded from the composition's Leibniz
   structure), and the corpus check r_eps(m) < r_m for every rung the
   ladder attempts. If some rung's floor exceeds its certification radius,
   that rung can never fire in binary64 — knowing this in advance converts
   a would-be infinite-subdivision mystery into a configured exclusion.
3. *The rounding obligation, stated.* Every theorem consumes: an
   outward-rounded interval library over binary64 with correctly rounded
   +, -, *, / and the monotonicity of the rounding on the used operations
   (no division, no square root, no transcendentals appear in the
   enclosure path — verify). This is currently an external obligation
   inherited from the interval library. State it as a checkable
   specification (the exact operation list, the directed-rounding contract,
   and a test that each operation's rounding is verified on the golden
   values), so the obligation is dischargeable by a test suite rather than
   by trust.

**Why it matters.** Items 1 and 2 are the difference between "the budget
absolutes are configured constants" and "the budget absolutes are derived
floors with margin" — the current absolutes (depth 60, node count 2^18 per
pair) sit above some measurements but below no theorem. Item 3 is the
soundness substrate for everything above; it is cheap to state and currently
held by trust.

*Provenance: spec section 7.4 (depth and precision floors, derived for
midpoint splits), section 9 X5; the middle-half family is the implemented
dodge/split structure.*
