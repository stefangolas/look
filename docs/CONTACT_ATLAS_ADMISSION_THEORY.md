# Certified Contact-Atlas Admission Solver

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Author: Stefan Golas, 2026-09-25. Archived verbatim as the theory of record
for `docs/CONTACT_ATLAS_BUILD_SPEC.md` (owner-authored; adopted after
orchestrator verification - see the spec's section 1 for the verification
notes and implementation caveats).

## 0. Setting and notation

Let

p: D_p = [0,1]^2 -> R^3

be a polynomial tensor-product Bernstein patch of dA, and let

Q = {q_1, ..., q_m},   q_j: D_j = [0,1]^2 -> R^3

be polynomial tensor-product Bernstein patches whose oriented union is dB.

For every parameter box U subset D_p, let H_p(U) denote the outward-rounded
axis-aligned hull of the restricted Bernstein control net of p|_U. Likewise,
for V subset D_j, H_qj(V) denotes the corresponding certified hull.

By the Bernstein convex-hull property,

p(U) subset H_p(U),   q_j(V) subset H_qj(V).   (0.1)

For compact boxes X, Y subset R^3, write X _|_ Y when some coordinate axis
strictly separates them. Define

Sep(U, V)  <=>  H_p(U) _|_ H_q(V).

All interval and Bernstein enclosures below are outward-rounded.

A failed certificate carries no geometric assertion.

## Part I. Certified hierarchical exclusion

Theorem 1 (Bernstein hull separation). If Sep(U,V), then p(U) cap q(V) = {}.

Proof. By (0.1), p(U) subset H_p(U) and q(V) subset H_q(V). If the two
hulls are strictly separated along some coordinate k, then no point can
belong to both hulls. Hence H_p(U) cap H_q(V) = {}, and therefore
p(U) cap q(V) = {}. []

Definition 1 (Certified opposing hierarchy). A certified hierarchy T_B is a
finite rooted tree whose node N represents a collection of restricted
opposing patches and carries a box H_N satisfying

union over (q,V) in L(N) of q(V)  subset  H_N,   (1.1)

where L(N) is the set of leaf patch restrictions below N. No requirement is
made that H_N be tight.

Theorem 2 (Hierarchical subtree exclusion). Let N in T_B. If
H_p(U) _|_ H_N, then p(U) cap q(V) = {} for every leaf restriction
(q,V) in L(N).

Proof. By Definition 1, q(V) subset H_N for every descendant leaf. Since
p(U) subset H_p(U) and H_p(U) _|_ H_N, H_p(U) cap H_N = {}. Consequently
p(U) cap q(V) = {} for every descendant. []

Corollary 2.1 (One predicate may discharge arbitrarily many patches). If a
hierarchy node N contains r leaf restrictions and Theorem 2 succeeds at N,
all r associated pair-disjointness obligations are discharged by one
certified test. This is an exact logical compression; no geometric
approximation is introduced.

## Part II. Persistent candidate inheritance

Definition 2 (Candidate cover). For a parameter cell U subset D_p, a set of
opposing restrictions C(U) is a candidate cover if

p(U) cap dB  subset  union over (q,V) in C(U) of p(U) cap q(V).   (2.1)

Equivalently, every opposing restriction omitted from C(U) has already been
certified disjoint from p(U).

Theorem 3 (Candidate inheritance). Suppose C(U) is a candidate cover and
U = U_1 u ... u U_r. For each child define

C(U_i) = { (q,V) in C(U) : not Sep(U_i, V) }.   (3.1)

Then C(U_i) is a candidate cover for U_i. Furthermore C(U_i) subset C(U). (3.2)

Proof. Take any x in p(U_i) cap dB. Since U_i subset U, x in p(U) cap dB.
By the candidate-cover hypothesis, there exists some (q,V) in C(U) such
that x in p(U_i) cap q(V). By Theorem 1, Sep(U_i,V) cannot hold. Hence
(q,V) in C(U_i). Thus every possible intersection remains represented in
C(U_i), proving (3.1). Equation (3.2) follows immediately from
construction. []

Corollary 3.1 (Certified exclusions are permanent down the tree). If an
opposing restriction is removed at cell U, it need never be tested against
any descendant of U.

Proof. If U' subset U and H_p(U) _|_ H_q(V), then the geometric conclusion
already proved is p(U) cap q(V) = {}. Since p(U') subset p(U), necessarily
p(U') cap q(V) = {}. The certificate may therefore be inherited without
reevaluation. []

Theorem 4 (Product-frontier completeness). Consider a recursive traversal
of pairs (U,N) in T_p x T_B beginning at the two roots. At every pair
perform exactly one of:

1. certify H_p(U) _|_ H_N and discard the pair;
2. replace U by children covering U;
3. replace N by children whose represented restrictions cover those
   represented by N;
4. retain (U,N) as unresolved.

Then every solution p(u,v) = q(s,t) (4.1) is represented by at least one
unresolved descendant pair unless it belongs to a pair subsequently resolved
by a stronger certified predicate.

Proof. Initially every solution is represented by the root pair. Suppose
inductively that a solution is represented by (U,N). Case 1 cannot discard
the solution because Theorem 2 proves that no intersection occurs in that
pair. If U is subdivided, its children cover U, so the parameter (u,v)
belongs to at least one child. If N is subdivided, its children
collectively represent every restriction represented by N, so the
responsible q(s,t) belongs to at least one child. Thus subdivision
preserves representation of the solution. Induction proves the claim. []

## Part III. Finite separation of genuinely disjoint pairs

Lemma 5 (Bernstein hull convergence under dyadic restriction). Let
f: [0,1]^d -> R^n be a fixed polynomial Bernstein patch. For a nested
sequence of dyadic boxes X_0 superset X_1 superset ..., diam(X_k) -> 0, the
diameter of the restricted Bernstein hull satisfies diam H_f(X_k) -> 0. (5.1)

Proof. A polynomial map is uniformly continuous on a compact domain. Under
affine restriction to a box of diameter h, all restricted Bernstein control
points converge to the common value f(x_*) as h -> 0. Equivalently, the
first-order variation is O(h), with higher-order terms vanishing faster.
Hence the diameter of the restricted control hull tends to zero. []

Theorem 6 (Eventual hierarchical separation). Let U_k and V_k be nested
dyadic cells converging respectively to parameter points u_* and v_*. If
p(u_*) != q(v_*), then for sufficiently large k, H_p(U_k) cap H_q(V_k) = {}.
Indeed the boxes are separated along at least one coordinate.

Proof. Let a = p(u_*), b = q(v_*). Since a != b, there exists some
coordinate j with delta = |a_j - b_j| > 0. By Lemma 5, choose K such that
for k >= K, H_p(U_k)_j subset (a_j - delta/4, a_j + delta/4) and
H_q(V_k)_j subset (b_j - delta/4, b_j + delta/4). These intervals are
disjoint. Hence the boxes are axis-separated. []

Corollary 6.1 (Subdivision work concentrates asymptotically on the contact
locus). Infinite refinement cannot persist around a parameter pair whose
image points remain distinct. Any nonterminating subdivision chain must
accumulate at a solution of p(u,v) = q(s,t). Thus the asymptotic
refinement set is contained in the surface-surface intersection set.

## Part IV. Regular surface-surface intersection

For a pair p, q, define F(u,v,s,t) = p(u,v) - q(s,t) in R^3. (7.1)
Its Jacobian is DF = [p_u  p_v  -q_s  -q_t], (7.2) a 3x4 matrix.
For k in {1,2,3,4}, let M_k be the determinant of the 3x3 matrix obtained
by deleting column k.

Theorem 7 (Certified regularity by a Jacobian minor). Let X subset R^4 be a
parameter box. If for some k, 0 not in [M_k](X), (7.3) where [M_k](X) is a
certified interval enclosure, then rank DF(x) = 3 for all x in X. (7.4)
Consequently F^{-1}(0) cap X contains no singular point.

Proof. Condition (7.3) proves M_k(x) != 0 for every x in X. Thus the
corresponding 3x3 submatrix of DF(x) is nonsingular throughout X.
Therefore rank DF(x) >= 3. Since DF has only three rows, rank DF(x) = 3.
Hence zero is a regular value locally at every zero in X. []

Corollary 7.1 (Local one-dimensionality). Under Theorem 7, every nonempty
component of F^{-1}(0) cap int X is locally a C^1 one-dimensional manifold.

Proof. Immediate from the regular level-set theorem, since
4 - rank DF = 4 - 3 = 1. []

## Part V. Certified graph boxes

Suppose M_4 is the nonvanishing minor. Write x = (u,v,s) in R^3, tau = t,
and regard F(x, tau) = 0 (8.1) as three equations in the three unknowns x,
parameterized by tau. Let X = Y x T.

Theorem 8 (Parametric interval-Newton graph theorem). Assume there exists
x_0 in Y and a nonsingular real matrix C such that the parametric Krawczyk
operator

K(Y,T) = x_0 - C[F](x_0,T) + (I - C[D_xF](Y,T))(Y - x_0)   (8.2)

satisfies K(Y,T) subset int Y. (8.3)

Then for every tau in T there exists exactly one x = phi(tau) in Y such
that F(x, tau) = 0. Moreover phi is continuous; if F is C^r, then phi is
C^r. Hence F^{-1}(0) cap (Y x T) = {(phi(tau), tau) : tau in T}. (8.4)

Proof. For each fixed tau in T, (8.3) is a uniform Krawczyk inclusion for
the square system x |-> F(x, tau). The standard interval-Newton/Krawczyk
existence-and-uniqueness theorem therefore gives exactly one zero in Y.
Since the same inclusion holds uniformly over all tau in T, the solution
exists uniquely for every parameter value. Nonsingularity of D_xF follows
from the inclusion and equivalently from the certified minor condition. The
classical implicit-function theorem therefore supplies local smooth
dependence on tau. Uniqueness causes the local branches to agree on
overlaps, yielding a single global graph phi: T -> Y. []

Definition 3 (Certified regular arc box). A box satisfying Theorem 8 is
called a certified regular arc box. Its certificate consists of
(X, k, C, K) together with the verified inclusion K(Y,T) subset int Y.

Corollary 8.1 (No branching inside a regular arc box). A certified regular
arc box contains exactly one intersection strand and cannot contain: a
branch point; two disjoint strands; a self-crossing in four-dimensional
parameter space; an isolated intersection point. This follows immediately
from the graph representation (8.4).

Validated interval methods for SSI have been used specifically to obtain
continuous rigorous bounds on traced intersection curves and exclude
phenomena such as straying and looping.

## Part VI. Exhaustive contact atlas

Definition 4 (Complete contact atlas). An exhaustive subdivision of the
unresolved product frontier terminates each leaf box as exactly one of

Empty,  RegularArc,  Exceptional.   (9.1)

Empty carries a certified proof that F^{-1}(0) is absent. RegularArc
carries a certificate satisfying Theorem 8. Exceptional carries no
geometric conclusion. Let E be the union of exceptional boxes.

Theorem 9 (Atlas completeness). Every solution of F = 0 in the initial
product domain belongs either to a certified regular arc box or to E. If
E = {}, the regular arc boxes cover the entire surface-surface
intersection.

Proof. By Theorem 4, subdivision cannot discard a solution except through
a sound exclusion predicate. An Empty leaf contains no solution by its
certificate. Thus every surviving solution must belong to a RegularArc or
Exceptional leaf. If no exceptional leaves exist, all solutions belong to
the regular atlas. []

Corollary 9.1 (Closed-loop safety). A closed intersection component cannot
be missed merely because tracing was initiated from unsuitable seed points.

Proof. Completeness comes from exhaustive product-space covering, not from
the tracing seeds. Every point of the closed loop lies in some terminal
product box. By Theorem 9 it must be represented by a regular arc box or an
exceptional box. Hence a loop cannot silently disappear. []

This distinction is important. Curve tracing alone generally requires
special machinery to guard against missed components; exhaustive
subdivision plus certified tracing removes that logical dependence. Modern
topology-guaranteed SSI methods likewise emphasize decomposition into
strongly monotone segments with explicit topology/error control.

## Part VII. Projection into the admission patch

Define pi_p(u,v,s,t) = (u,v). For the complete four-dimensional contact set
Z = F^{-1}(0), define Gamma_p = pi_p(Z). (10.1)

Theorem 10 (Exact preimage characterization). Gamma_p = p^{-1}(dB). (10.2)
More explicitly, (u,v) in Gamma_p  <=>  p(u,v) in dB.

Proof. If (u,v) in Gamma_p, then by definition there exist a patch q in Q
and parameters (s,t) such that p(u,v) = q(s,t). Since every q lies on dB,
p(u,v) in dB. Conversely, if p(u,v) in dB, then because the q's cover dB,
there exist q, s, t with p(u,v) = q(s,t). Therefore (u,v) in Gamma_p. []

## Part VIII. Membership is a region property, not a cell property

Let D_p_deg = D_p \ Gamma_p. Let R be a connected component of D_p_deg.

Theorem 11 (Connected-region membership constancy). The indicator
m_B(p(u,v)) = 1[p(u,v) in B] is constant on R.

Proof. Because R is connected and p is continuous, p(R) is connected. By
Theorem 10, R cap p^{-1}(dB) = {}, hence p(R) cap dB = {}. Therefore
p(R) subset R^3 \ dB. The interior and exterior of a regular closed solid
are unions of connected components of R^3 \ dB. A connected set disjoint
from dB cannot meet both the interior and the exterior, since any
continuous path between them would meet the boundary. Thus all points of
p(R) have the same membership in B. []

Corollary 11.1 (One witness per connected region suffices). A single
certified membership evaluation at any point z in R determines m_B o p on
all of R. Therefore a decomposition containing N clear dyadic cells does
not intrinsically require N ray casts. It requires at most one witness per
connected component of their certified clear union.

Theorem 12 (Safe clear-cell coalescence). Let K_1, ..., K_r be certified
clear parameter cells and suppose K = union K_i is connected. Then
membership is constant on K.

Proof. Every K_i is disjoint from Gamma_p, so K subset D_p_deg. A connected
subset of D_p_deg lies within one connected component R. Apply Theorem 11. []

## Part IX. Orientation propagation across regular contact arcs

Let z = (u,v,s,t) be a regular intersection point and let n_B(z) be the
certified outward normal of dB. Let gamma subset D_p be the projected
contact curve and let w in T_(u,v) D_p be transverse to gamma.

Theorem 13 (Local side classification). Assume n_B(z) . Dp(u,v) w has
certified strict sign. Then for sufficiently small eps > 0, the points
p((u,v) + eps w) and p((u,v) - eps w) lie on opposite sides of dB. With the
standard outward-normal convention, n_B . Dp w < 0 identifies the locally
inward-going side and n_B . Dp w > 0 the locally outward-going side.

Proof. Choose a local defining function g for B such that dB = {g = 0},
grad g = lambda n_B, lambda > 0 on the boundary. Define
h(eps) = g(p((u,v) + eps w)). Then h(0) = 0 and
h'(0) = grad g . Dp w = lambda n_B . Dp w. If this derivative is strictly
nonzero, continuity implies that h has opposite signs for sufficiently
small positive and negative eps. Those signs are precisely the two local
sides of dB. []

Corollary 13.1 (Region-label propagation). If adjacent regions R_i, R_j are
separated by a regular contact arc satisfying Theorem 13, then knowing the
membership of either region determines the membership of the other. Thus
one witness can propagate through an entire connected region-adjacency
graph whose edges possess certified transverse orientation.

## Part X. Exact dimensional reduction of polynomial flux

Let rho: D_p -> R be the oriented flux density whose integral over a
membership region contributes to the Boolean volume. For the usual
divergence-theorem volume functional,

rho(u,v) = (sigma_p / 3) p(u,v) . (p_u(u,v) x p_v(u,v)).   (14.1)

Because p is polynomial, rho is polynomial. Define

H(u,v) = integral_0^u rho(xi, v) dxi.   (14.2)

Let alpha = H(u,v) dv. (14.3)

Theorem 14 (Exact contact-dimensional reduction). For every oriented
parameter region R subset D_p with piecewise C^1 boundary,

integral_R rho(u,v) du dv  =  contour integral_{dR} H(u,v) dv.   (14.4)

Proof. Since alpha = H dv, its exterior derivative is d(alpha) = dH wedge
dv. Now dH = H_u du + H_v dv, so d(alpha) = H_u du wedge dv + H_v dv wedge
dv. The second term vanishes, and from (14.2), H_u = rho. Therefore
d(alpha) = rho du wedge dv. Stokes' theorem gives
integral_R d(alpha) = integral_{dR} alpha, which is exactly (14.4). []

Corollary 14.1 (Contact integration is intrinsically one-dimensional). Once
the topology of Gamma_p and the labelled regions of D_p \ Gamma_p are known,
the exact Boolean flux contribution of p does not require an area
subdivision converging to the contact set. It is determined by line
integrals along: (1) contact arcs; (2) portions of the original
parameter-square boundary. This is an exact identity, not an approximation.

Green/Stokes reductions of integrals over curved parameter regions to
boundary integrals are established numerical-integration techniques; the
advantage here is stronger because the integrand and patch are polynomial.

## Part XI. Exact Bernstein primitive

Suppose rho(u,v) = sum_{i=0}^{n} sum_{j=0}^{r} b_ij B_i^n(u) B_j^r(v). (15.1)
Define coefficients h_ij by h_0j = 0 and
h_{i+1,j} = h_ij + b_ij/(n+1). (15.2)
Let H(u,v) = sum_{i=0}^{n+1} sum_{j=0}^{r} h_ij B_i^{n+1}(u) B_j^r(v). (15.3)

Theorem 15 (Bernstein antiderivative formula). The polynomial H of (15.3)
satisfies dH/du = rho. (15.4)

Proof. The derivative identity for Bernstein polynomials is
d/du sum_{i=0}^{n+1} h_i B_i^{n+1}(u) = (n+1) sum_{i=0}^{n}
(h_{i+1} - h_i) B_i^n(u). By (15.2), (n+1)(h_{i+1,j} - h_ij) = b_ij.
Applying this independently for each j gives
H_u = sum_{i,j} b_ij B_i^n(u) B_j^r(v) = rho. []

Corollary 15.1 (Primitive construction requires no numerical integration).
For fixed polynomial degree, constructing H requires only a cumulative sum
of Bernstein coefficients. Thus the transformation rho |-> H has linear
complexity in the number of coefficients and introduces no approximation
error apart from the chosen exact/outward arithmetic representation.

## Part XII. Certified arc integration

Let a regular atlas segment be represented by Theorem 8 as
z(tau) = (u(tau), v(tau), s(tau), t(tau)), tau in T. Let
gamma(tau) = (u(tau), v(tau)).

Theorem 16 (Contact-arc flux formula). The contribution of an oriented
contact arc gamma to (14.4) is

I_gamma = integral_T H(u(tau), v(tau)) v'(tau) dtau.   (16.1)

Proof. The pullback of alpha = H dv along gamma is
gamma^* alpha = H(u(tau), v(tau)) v'(tau) dtau. Integrating the
pulled-back 1-form gives (16.1). []

Theorem 17 (Implicit derivative formula). Under the hypotheses of
Theorem 8, write x = phi(tau) for the three dependent coordinates. Then

phi'(tau) = -D_xF(phi(tau), tau)^{-1} F_tau(phi(tau), tau).   (17.1)

Proof. Differentiate the identity F(phi(tau), tau) = 0. The chain rule
gives D_xF phi' + F_tau = 0. The matrix D_xF is nonsingular by the
regular-graph certificate, hence phi' = -D_xF^{-1} F_tau. []

Corollary 17.1 (Rigorous line integration needs no explicit trim-curve
fit). A certified enclosure for D_xF^{-1}, together with certified
enclosures of F_tau, H, u, v, gives a certified enclosure of the integrand
in (16.1). Higher derivatives follow recursively from repeated
differentiation of F(phi(tau), tau) = 0. Therefore validated Taylor
quadrature or validated ODE integration can produce an outward interval
for I_gamma without approximating the contact curve by an uncertified
spline. Validated ODE methods have previously been used to produce
continuous certified error bounds for parametric surface-surface
intersection curves.

## Part XIII. Certified tube fallback

Full line integration is not required for the first accelerated
implementation. Let T_i subset D_p be a certified parameter-space enclosure
of a contact arc, and suppose |rho(u,v)| <= M_i for all (u,v) in T_i. (18.1)

Theorem 18 (Tube flux bound). For every measurable subset S_i subset T_i,

| integral_{S_i} rho du dv |  <=  M_i area(T_i).   (18.2)

Proof. By the triangle inequality, |integral_{S_i} rho| <=
integral_{S_i} |rho|. Using (18.1), integral_{S_i} |rho| <=
M_i area(S_i) <= M_i area(T_i). Thus (18.2) follows. []

Corollary 18.1 (Anisotropic contact enclosures preserve current bracket
semantics). The existing square-cell contact envelope can be replaced by
any certified collection of thin arc-aligned boxes, parallelograms, or
tubes. Only the certified covered area enters Theorem 18. Therefore contact
refinement may concentrate normal to the intersection curve rather than
refining isotropically in both parameter directions.

## Part XIV. Fast-path/fallback composition

Let S_old denote the existing admission solver, assumed sound. Let
S_atlas execute the preceding certificates and either: (1) produce a
certified result, or (2) return unresolved subsets E to S_old.

Theorem 19 (Conservative acceleration theorem). If every affirmative
predicate of S_atlas is justified by the preceding theorems and every
uncertified case is delegated unchanged to the sound solver S_old, then the
composed solver is sound whenever S_old is sound.

Proof. Partition the domain into D = C u E, where C is resolved by the
atlas fast path and E is unresolved. All conclusions on C follow from
certified predicates proved above. No geometric assertion is made about E
by the fast path. The old solver supplies its independently sound
conclusions on E. Aggregation combines certified outward contributions over
a partition of the original problem. Therefore no additional unsound
inference is introduced by the acceleration layer. []

Corollary 19.1 (Fast-path failure cannot create a false Boolean). Failure
of: hierarchy separation; minor certification; interval Newton; topology
construction; orientation propagation; validated line integration - may
increase runtime or cause a typed refusal, but cannot alter the set of
certified geometric verdicts.

## Part XV. Work-complexity results

The following results explain where the speedup comes from without
claiming a geometry-independent 100x bound.

Theorem 20 (Persistent-frontier work identity). Let F be the set of
product-hierarchy nodes actually visited by the dual-tree algorithm. If
every product node is created and tested at most once, broad-phase work is
W_dual = Theta(|F|). (20.1) It is not Theta(N_U m) unless the geometry
itself forces |F| = Theta(N_U m).

Proof. Associate one constant-cost hierarchy operation with each visited
product node. Persistence prevents the same node pair from being
reconstructed or retested. Thus total hierarchy work is proportional to
the number of distinct visited pairs. []

Corollary 20.1 (Descendant refinement pays only for surviving candidates).
If a parameter cell U has |C(U)| = k surviving candidates, all descendants
of U begin with at most k candidates, regardless of the global patch count
m. Thus, after localization, work depends on local geometric density rather
than total boundary size.

Theorem 21 (Boundary-dimensional precision complexity). Assume:
(1) the projected contact set on p consists of finitely many regular C^1
arcs of total parameter-space length L; (2) there are no exceptional boxes;
(3) every accepted contact enclosure has transverse width at most eps;
(4) the atlas permits arcwise continuation steps of length bounded below by
h > 0. Then a tube representation requires O(L/h) arc records, while an
isotropic square cover of side eps resolving the same curves generally
requires O(L/eps) contact cells. More importantly, to reduce an area
integration error globally by refining two-dimensional cells throughout a
neighborhood, work can scale with the area-resolution process, whereas
certified boundary integration evaluates only the one-dimensional atlas.

Proof. A regular curve of total length L can be partitioned into at most
O(L/h) segments of length h. Likewise, covering a rectifiable curve by
isotropic cells of diameter O(eps) requires O(L/eps) cells up to
geometry-dependent constants. The boundary integral of Theorem 14 depends
only on the finite arc decomposition and its one-dimensional quadrature
accuracy, not on a two-dimensional contact-cell area decomposition. Thus
the precision-dependent calculation has been reduced from refinement of a
two-dimensional parameter region to validated evaluation along a
one-dimensional set. []

Theorem 22 (High-order continuation advantage). Suppose on a regular atlas
segment the contact graph is C^{r+1}, with certified derivative bounds, and
an order-r validated Taylor approximation is used over steps of width h.
Then the local remainder is O(h^{r+1}), and a corresponding integrated
remainder is O(h^{r+2}). Therefore reducing a target local error eps does
not require linear-in-1/eps spatial subdivision.

Proof. This is Taylor's theorem with an outward bound on the (r+1)-st
derivative. Integration adds one power of h. []

Classical SSI literature already contains high-order intersection-curve
approximation with rapidly decreasing error under refinement, while Bezier
clipping has a proved quadratic local convergence rate at transversal
intersections.

## Part XVI. Main admission theorem

Theorem 23 (Certified Contact-Atlas Admission Theorem). Let p subset dA and
Q subset dB satisfy the polynomial Bernstein assumptions above. Suppose
the accelerated solver constructs: (1) a sound hierarchical product
traversal; (2) an exhaustive terminal decomposition into Empty, RegularArc,
and Exceptional; (3) a certified projected arrangement of all regular arcs;
(4) certified membership labels for every region not delegated to the
exceptional solver; (5) certified outward evaluations of all required
boundary integrals or tube envelopes. Then:

(A) Contact completeness. Every point (u,v) in D_p such that p(u,v) in dB
is represented either by the certified contact atlas or by the exceptional
fallback set.

(B) Clear-region correctness. Every region labelled clear is disjoint from
p^{-1}(dB), and its membership value is constant.

(C) Witness correctness. One certified membership witness per connected
unlabelled region fixes membership over that complete region.

(D) Flux correctness. For every fully resolved region, integral_R rho is
equal to its certified boundary integral from Theorem 14. For every
unresolved tube, Theorem 18 supplies an outward flux envelope.

(E) Aggregation correctness. Canonical summation of resolved interval
contributions and unresolved outward envelopes yields an outward interval
containing the exact contribution of p to the Boolean flux.

(F) Refusal preservation. Any case for which the accelerated hypotheses
cannot be certified may be delegated to the original admission solver or
returned as a typed refusal without making a geometric assertion.

Proof. (A) follows from Theorems 4, 9, and 10. (B) follows from Theorems 10
and 11. (C) follows from Theorem 11 and Corollary 11.1, with optional
propagation by Theorem 13. (D) follows from Theorems 14-18. (E) follows
because every parameter point belongs either to a resolved region, its
certified boundary, or an outward-covered unresolved set; interval addition
preserves enclosure. (F) follows from Theorem 19. Therefore the accelerated
solver is a conservative refinement of the original admission semantics. []

## Part XVII. Consequence for the measured solver

The existing implementation performs approximately W_cover = 9.21e6 node
visits and projects roughly W_integration = 1.12e8 additional node visits.

The theorems above identify three independent sources of eliminable work:

global patch rescanning        ->  persistent local candidate frontier,
one witness per clear cell     ->  one witness per connected region,
2-D contact refinement         ->  1-D certified contact integration.

No theorem can guarantee a 100x speedup for arbitrary spline solids: a
pathological input may consist almost entirely of tangencies,
coincidences, singularities, or densely interacting patches.

But on the regular sparse-contact regime satisfying the fast-path
hypotheses, the source of precision-dependent work changes dimension. The
current algorithm repeatedly approximates a one-dimensional contact set
using a two-dimensional refinement process. The contact-atlas algorithm
proves the one-dimensional set once and thereafter performs one-dimensional
work. That is the rigorous structural basis for expecting improvements far
larger than a constant-factor optimization.

## Design principle

The resulting solver can be summarized by one invariant:

Subdivision establishes topology; it does not establish precision.

Subdivision is continued only until the solver can certify: exclusion, or a
unique regular intersection arc, or an exceptional case. Once an arc is
certified, further accuracy is obtained by contraction, continuation, and
one-dimensional validated integration rather than by shrinking a
two-dimensional contact cover. This preserves the original solver's
one-sided proof semantics while removing the principal source of repeated
work.


---

# Addendum: orchestrator/owner verification pass (2026-09-26)

The open-problem statements (O1-O5) were reviewed and settled as follows.
This addendum is normative where it amends a criterion.

## A.1 O1 refuted as a relative criterion; the absolute budget replaces it

The per-cell relative-width criterion (w/|mid| <= eps) is ill-posed for any
contact cell whose flux can vanish: rho changes sign in the cell, I -> 0, and
no sound enclosure can hold a relative bound on a quantity that can be zero.
The measured general-stage relative width 2.0 is the diagnostic: the enclosure
[~0, sup] has width sup and midpoint sup/2, giving exactly 2.0 - the general
stage is sound and correctly reporting the criterion's failure, not looseness.

**Criterion (replaces the per-cell relative width):** the admission flux
budget is the ABSOLUTE sum sum_i w_i <= eps * |V|, checked against the running
volume enclosure's magnitude (or an a priori bounding-box bound). Contact
cells close through subdivision because their covered area shrinks. The
census implements this budget; the per-cell relative width is retired.

## A.2 O1' proved for the P1 class

For unit-weight patches the volume pulls back per patch as
V = sum_p integral_{R_p} omega_p, omega_p = (1/3) S . (S_u x S_v) du dv,
polynomial. The primitive alpha_p = A(u,v) dv with
A(u,v) = integral_{u0}^{u} omega(s,v) ds is polynomial and exact; by Green's
theorem the region integral is the boundary integral over domain edges
(exact) plus certified arcs. On an arc v = phi(u) the contribution is
integral A(u, phi(u)) phi'(u) du, with phi and phi' enclosed by the Krawczyk
arc certificate (phi' in -(D_xF)^{-1} F_tau). The enclosure width is
approximately (arc length) x sup|omega| x rad(phi) - the boundary-uncertainty
strip, an intrinsic floor at the certificate's granularity. The sign of rho
never enters; no per-cell flux certificate is consumed. Caveat: exactness is
P1-only; non-unit weights make A a rational 1D integral, still enclosable by
nested validated quadrature but not exact.

Consequence: the per-cell flux question is BYPASSED for the volume
functional once A4 stage 2 lands. The P6 tolerance-policy decision is moot
for the volume; it survives only for consumers that need per-cell flux
values.

## A.3 O2 settled: explicit uniform-preconditioner bound, and a counterexample

Sufficient condition, with y = mid Y, r = rad Y, A = D_xF(Y x T),
C = (mid A)^{-1}, Delta = rad A, kappa = ||C||_inf, delta = ||Delta||_inf,
phi = ||mag F(y,T)||_inf, rho = ||r||_inf:

K(Y,T) subset int Y holds if kappa*delta < 1 AND kappa*phi/(1 - kappa*delta) < rho.

Correction to the earlier statement: the contraction condition is
kappa*delta < 1 - the Jacobian variation measured against the inverse
Jacobian, NOT multiplied by diam(Y); diam(Y) enters only through the
residual. Explicit segment bound, with g = ||F_tau||, L_xx = sup||D^2_xF||,
L_xtau = sup||D_xtauF||, w = rad T:

delta <= L_xx*rho + L_xtau*w,  phi <= g*w,  and rho = 2*kappa*g*w satisfies
the residual condition when kappa*delta <= 1/2, giving

w <= 1 / (2*kappa*(2*kappa*g*L_xx + L_xtau)),

checkable before continuation from the landed interval evaluators. Wider
segments split; T17's continuation stitches.

Counterexample (narrowing is necessary in general): F(x,tau) = R_z(tau)x - c
is regular everywhere (det = 1), but over T covering [0, pi] a single C would
need both ||I - C|| < 1 (tau = 0 block) and ||I + C|| < 1 (tau = pi block),
while ||I - C|| + ||I + C|| >= ||2I|| = 2. Impossible. This is the case the
counter `arc_continuation_steps` detects.

## A.4 O3 proved: certified transversality with a quantitative margin

Theorem. If det(d, n_p, n_q) has strict sign over the joint cell, with
n_p = S_u x S_v and n_q = q_s x q_t unnormalized, then p and q are
transversal at every intersection in the cell and both patches are regular
there. Proof: n_p parallel to n_q, or either normal zero, forces
n_p x n_q = 0, hence det = 0 - contradicting strict sign. []

Quantitative margin: sin theta >= min|det| / (||d|| max||n_p|| max||n_q||).
Polynomiality: det(d, n_p, n_q) is polynomial in (u,v,s,t); strict
coefficient-sign in the Bernstein basis certifies the cell; positive
denominators preserve the sign for P2. Completeness under subdivision: on a
transversal pair n_p x n_q is continuous and nonzero, so d = (n_p x n_q)
(cell center) certifies every sufficiently small cell. The converse fails (a
failed test is not tangency) - the sampled margin stays as fallback.

Fixture (between-samples tangency, mandated): p: z = 0; q: z =
(x-1/4)^2 + (y-1/4)^2 on [0,1]^2, sampled on {0, 1/2, 1}^2. The sampler
reports min sin theta = sqrt(1/2)/sqrt(3/2) ~= 0.577 and admits; the
certified test computes e_z x n_q = (2(y-1/4), -2(x-1/4), 0), which vanishes
at (1/4,1/4) inside the cell, so no d certifies - the test correctly refuses,
and after subdivision only the child containing (1/4,1/4) keeps refusing.
Wiring replaces the sampled admission margin as primary; sampler demoted to
fallback.

## A.5 O4 corrected: container order is necessary, not sufficient

Rust HashMap RandomState is per-process seeded (explains cross-process spread
at fixed thread count), but a canonically ordered container is NOT
sufficient: a parallel reduction (rayon par_iter().sum()) has a
thread-count-dependent reduction tree, so bitwise identity across thread
counts fails even with ordered inputs. Fix: exactly-rounded summation
(Shewchuk expansion or superaccumulator) for the volume aggregation -
order-independent by construction, more accurate; or a fixed pairwise tree
with thread-independent shape. TOPO-PAR-1 adopts exactly-rounded summation.
Diagnostic (attribution): across N processes and thread counts {1,2,4,8,16},
record the multiset of (cell_id, contribution.to_bits()); identical multisets
confine the nondeterminism to the sum; differing multisets indicate upstream
nondeterminism (cache/memo order affecting subdivision), which no container
fixes.

## A.6 O5 corrected: sandwich-mesh contract

The original contract (ii)+(i) were inconsistent: an outward enclosure along
Gamma_p necessarily covers neighboring-region points. Consistent contract:
INNER mesh triangulates the region shrunk inward by the arc enclosure
(certifiably inside R); STRIP mesh covers the band between inner and outer
chains (tagged uncertain); guarantee inner subset R subset inner u strip.
Direct generation without refitting: chord deviation <= h(b-a)/4 for
phi' in [a,b] on a chord of length h, so node offset
e_i = rad(phi) + h(b-a)/4 inward (inner) / outward (outer). Arc nodes sampled
in 3D and mapped into both parameter domains (shared seam nodes);
constrained Delaunay with chains as constraints gives no triangle crossing a
chain. Volume: V in integral_inner omega + [-integral_strip |omega|,
+integral_strip |omega|], the inner integral exact by T14; refine arc nodes
until the strip term fits the tolerance share (floor: rad(phi) x arc length,
matching A.2's intrinsic limit). If (iii) means the 3D polyhedral mesh
volume, each triangle adds the chordal term h^2/8 sup||S''|| x area.
