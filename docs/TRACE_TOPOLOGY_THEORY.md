# Certified Completeness and Arrangement of Surface Intersection Curves

**Status: governing theory anchor for the trace-segment carrier program
(adjudicated 2026-10-21).** Authored by the owner's external theory agent in
response to the orchestrator's problem statements; adjudicated sound with
five amendments by the main session (marked **[Amendment n]** below). The
obligations it discharges: branch completeness and certified connectivity —
the two proof obligations with no landed emitters (STATE, root-cause report
2026-10-21). Implementation packets on this line cite this document and
carry its typed-unresolved discipline: nothing unproven is ever asserted.

## 1. Objective

Let \(S_i:D_i\to\mathbb R^3\), \(i=1,2\), be rational tensor-product spline patches on compact rectangular domains \(D_i\subset\mathbb R^2\), with positive, bounded-away-from-zero denominators. Define

\[
D=D_1\times D_2,\qquad
F(x)=S_1(u,v)-S_2(s,t),
\]

\[
Z=F^{-1}(0)\cap D,\qquad x=(u,v,s,t).
\]

Assume an existing intersection solver produces certified local enclosures of components of \(Z\), but does not establish their global completeness.

The objective is to construct two independently checkable certificates:

- **A — Completeness:** every zero of \(F\) belongs to a reported component, or to an explicitly unresolved region.
- **B — Arrangement:** the projections of those components onto each face induce a certified planar subdivision, with exact incidence, connectivity, and cell topology.

The design principle is to reduce both tasks to three proof primitives:

\[
\boxed{
\mathsf{Exclude},\qquad
\mathsf{Graph},\qquad
\mathsf{Compose}.
}
\]

All predicates use outward-rounded interval or exact rational arithmetic. Subdivision is adaptive; proof verification does not repeat geometric search.

---

## 2. Primitive I: Certified exclusion

For a continuous map \(H:Q\subset\mathbb R^n\to\mathbb R^m\), define

\[
\mathsf{Exclude}(H,Q)
\]

to be a certificate establishing

\[
\boxed{H^{-1}(0)\cap Q=\varnothing.}
\]

### 2.1 Bernstein exclusion

Write the rational surfaces as \(S_i=N_i/W_i\), with \(W_i>0\). The system \(F=0\) is equivalent to the polynomial system

\[
P=N_1W_2-N_2W_1=0.
\]

**[Amendment 1]** The equivalence holds only while both denominators stay positive on the box: every leaf that uses the polynomial form \(P\) carries a denominator-positivity witness (e.g. the Bernstein minimum of \(W_i\) over the leaf \(>0\)), and the checker of Part C verifies it as part of the leaf's predicate. A leaf that cannot prove positivity is subdivided or typed unresolved.

For a parameter box \(Q\), express each component in Bernstein form:

\[
P_j|_Q=\sum_{\alpha}c_{j,\alpha}B_\alpha.
\]

The convex-hull property gives

\[
P_j(Q)\subseteq
[\min_\alpha c_{j,\alpha},\max_\alpha c_{j,\alpha}].
\]

Hence

\[
\boxed{
\exists j:\quad
0\notin[\min c_{j,\alpha},\max c_{j,\alpha}]
\Longrightarrow
\mathsf{Exclude}(P,Q).
}
\]

More generally, for any fixed \(a\in\mathbb R^3\),

\[
0\notin \operatorname{BernsteinRange}(a^\top P,Q)
\Longrightarrow
\mathsf{Exclude}(P,Q).
\]

Certified spatial separation of the two surface images is an additional coarse exclusion predicate.

### 2.2 Rectangular Krawczyk exclusion

Partition \(x=(y,\lambda)\), \(y\in\mathbb R^3\), \(\lambda\in\mathbb R\), and write \(Q=Y\times\Lambda\).

For \(A\in\mathbb R^{3\times3}\), anchor \(y_0\), and interval Jacobian \(J_y(Q)\supseteq\partial_yF(Q)\), define

\[
K_y(Q)=y_0-AF(y_0,\Lambda)
 +(I-AJ_y(Q))(Y-y_0).
\]

Every zero of \(F\) in \(Q\) satisfies \(y\in K_y(Q)\). Therefore

\[
\boxed{
K_y(Q)\cap Y=\varnothing
\Longrightarrow
\mathsf{Exclude}(F,Q).
}
\]

The exclusion strategy is ordered by increasing cost:

\[
\text{spatial separation}
\to\text{Bernstein}
\to\text{centered interval}
\to\text{Krawczyk}.
\]

The final fallback is subdivision, never an uncertified numerical rejection.

---

## 3. Primitive II: Exhaustive local graph certification

Define

\[
\mathsf{Graph}(H,Q,\lambda)
\]

to certify that the complete zero set in \(Q=Y\times\Lambda\) is exactly one graph:

\[
\boxed{
H^{-1}(0)\cap Q
=
\{(\phi(\lambda),\lambda):\lambda\in\Lambda\}.
}
\]

This requires both existence and uniqueness for every \(\lambda\in\Lambda\), not merely existence of a zero near the box center.

For \(F:\mathbb R^4\to\mathbb R^3\), sufficient conditions include a uniform interval-Newton/Krawczyk inclusion and contraction:

\[
K_y(Q)\subset\operatorname{int}(Y),
\]

\[
\sup_{J\in J_y(Q)}\|I-AJ\|<1.
\]

With \(A\) nonsingular, these establish a unique root in \(Y\) for each fixed \(\lambda\in\Lambda\), and hence a continuous graph.

For \(G:\mathbb R^2\to\mathbb R\), \(Q=U\times V\), an especially inexpensive sufficient condition is

\[
0\notin G_v(Q)
\]

together with uniform opposite signs on the two horizontal boundaries:

\[
G(U,v_-)>0,\qquad G(U,v_+)<0,
\]

or the reverse inequalities.

These imply

\[
G^{-1}(0)\cap Q
=
\{(u,\phi(u)):u\in U\}.
\]

**Consequences.** A graph certificate establishes connectedness, local simplicity, absence of additional branches, and exactly two boundary incidences on the designated parameter sides.

The graph atlas consists of such neighborhoods, preferably with overlapping guards:

\[
\mathcal T=\{(Q_i,\phi_i)\}_{i=1}^M.
\]

**[Amendment 4] Parameterization swap along a branch.** A branch's graph role \(\lambda\) changes variable where the branch tangent turns parallel to the current \(\lambda\) direction. At such a swap the two graph certificates must overlap **transversally** — both certify the complete zero set on the overlap, so \(\mathsf{Compose}\) applies unchanged — and the atlas records the swap as a re-parameterization link. The checker verifies the overlap agreement; it does not assume a single global \(\lambda\) choice per component.

---

## 4. Primitive III: Certified composition

Let \(Q_i,Q_j\) carry graph certificates. Define

\[
\mathsf{Compose}(Q_i,Q_j)
\]

to certify agreement of their zero-set descriptions on the overlap:

\[
Z\cap(Q_i\cap Q_j)
=
\operatorname{graph}(\phi_i)\cap(Q_i\cap Q_j)
=
\operatorname{graph}(\phi_j)\cap(Q_i\cap Q_j).
\]

Agreement follows from certified uniqueness whenever both graphs cover the same nonempty zero-set section.

Composition also applies to disjointness. Two graphs

\[
v=\phi_1(u),\qquad v=\phi_2(u)
\]

are certified distinct by a separating graph \(m\) satisfying

\[
\boxed{
\phi_1(u)<m(u)<\phi_2(u)
\quad\forall u\in U.
}
\]

The inequalities may be established through scalar sign tests and exhaustive root counts, without requiring the stored rectangular enclosures to be disjoint.

Thus join and separation are properties of certified zero sets, not of numerical endpoint distances.

---

# Part A — Global Intersection Completeness

## 5. Certified partition

Construct a finite hierarchical partition \(\mathcal P\) of \(D\) into closed boxes with disjoint interiors. Every leaf \(Q\) is assigned one of:

\[
\operatorname{status}(Q)\in
\{\mathsf E,\mathsf C,\mathsf U\},
\]

where

\[
\begin{aligned}
\mathsf E(Q)&:\quad Z\cap Q=\varnothing,\\
\mathsf C(Q)&:\quad Z\cap Q\subseteq\bigcup_{i\in I_Q}\operatorname{graph}(\phi_i),\\
\mathsf U(Q)&:\quad Z\cap Q\text{ remains unclassified}.
\end{aligned}
\]

An \(\mathsf E\)-leaf references an exclusion certificate. A \(\mathsf C\)-leaf references exhaustive graph witnesses covering all of its zeros. A \(\mathsf U\)-leaf records its exact parameter enclosure and a typed obstruction.

**[Amendment 2] C-leaf mechanism.** The preferred form is **single-graph leaves**: subdivide until every \(\mathsf C\)-leaf carries exactly one graph witness, so the leaf predicate is the graph certificate itself. A multi-graph \(\mathsf C\)-leaf (\(|I_Q|>1\)) is admissible only when the complement of the union of the graph neighborhoods inside \(Q\) is itself covered by \(\mathsf{Exclude}\) certificates per connected component; the checker verifies those complement exclusions. Unverifiable multi-graph claims are not accepted.

Define

\[
U=\bigcup_{\operatorname{status}(Q)=\mathsf U}Q.
\]

Then the global certificate establishes

\[
\boxed{
Z\setminus U
=
\left(
\bigcup_{i=1}^M\operatorname{graph}(\phi_i)
\right)\setminus U,
}
\]

provided each reported graph is itself certified to lie in \(Z\).

The certificate is complete iff \(U=\varnothing\).

Overlapping closed leaves are handled by checking the predicates on the full closed boxes, including shared boundaries.

## 6. Finite termination theorem

**Theorem A.** Let \(F\in C^1(\Omega,\mathbb R^3)\), where \(\Omega\) is an open neighborhood of compact \(D\). Assume:

1. \(F\) has convergent certified interval extensions.
2. \(\operatorname{rank}DF(x)=3\) for all \(x\in Z\).
3. A finite collection of strict, exhaustive graph neighborhoods has interiors covering \(Z\).
4. Every zero-free point possesses a neighborhood eventually rejected by the exclusion predicates.
5. Subdivision is fair, and arithmetic precision suffices to verify the required strict inequalities.

Then adaptive subdivision terminates in finitely many \(\mathsf E\)- and \(\mathsf C\)-leaves.

**Proof.** Let \(T\) be the union of the interiors of the graph neighborhoods. By assumption \(Z\subset T\). The compact set \(D\setminus T\) contains no zeros, so continuity and convergent interval evaluation give a finite cover by certifiably empty neighborhoods. The strict graph predicates likewise remain valid on sufficiently small boxes in \(T\). Fair subdivision eventually refines every leaf into one of these two classes. ∎

The rank hypothesis guarantees local regular graph structure; it does not automatically establish that an existing finite atlas covers every component.

A configured maximum depth \(d_{\max}\) or enclosure tolerance \(\varepsilon\) does not alter the theorem. Failure to satisfy a proof predicate before a budget is exhausted produces \(\mathsf U\), not an approximate acceptance.

## 7. Singular and exceptional zero sets

A general SSI system may contain components of dimensions \(0,1,\) or \(2\). The graph primitive covers regular one-dimensional components. Other local topologies require specialized witnesses.

For regularly parameterized surfaces, tangency is characterized at a zero by

\[
\operatorname{rank}DF<3,
\]

equivalently by parallel tangent planes. The scalar condition

\[
h=\|n_1\times n_2\|^2=0
\]

locates candidate tangent configurations but does not independently prove an intersection or its topology.

Near a certified common tangent plane, reduce the surfaces locally to height functions and define

\[
q(x,y)=f_1(x,y)-f_2(x,y).
\]

At a critical zero \(p\),

\[
q(p)=0,\qquad\nabla q(p)=0.
\]

If \(\det\nabla^2q(p)\ne0\), the Morse lemma classifies the local zero set:

\[
\begin{array}{c|c}
\text{Hessian signature}&q^{-1}(0)\text{ near }p\\ \hline
(+,+)\text{ or }(-,-)&\text{isolated point}\\
(+,-)&\text{two transverse arcs}
\end{array}
\]

The certificate must isolate \(p\), establish the critical value exactly as zero, verify the Hessian signature, and certify the validity of the local coordinate reduction.

**[Amendment 5] The hardest open piece, named.** Establishing \(q(p)=0\) *exactly* at a degenerate tangential touch is the one obligation for which first-order interval methods are structurally blind (no sign dominance, no contraction): it requires the higher-order certificates listed above (Taylor-sign, subresultant, local root isolation) and may dominate their cost class. The working assumption for early real runs is that \(\mathsf{SingularContact}\) and \(\mathsf{IsolatedZero}\) events may remain typed \(\mathsf U\)-regions; the census of Part D (\(\rho_f\) and the obstruction histogram) measures whether that matters on the production fixtures before any further theory is invested.

Higher-order singularities may use Taylor-sign, subresultant, or local algebraic root-isolation certificates.

Coincident pieces instead require a certified reparameterization \(\psi\) satisfying

\[
S_1(x)=S_2(\psi(x))
\]

on a two-dimensional region, with a verified domain correspondence.

The allowed exceptional classes are

\[
\begin{aligned}
\mathsf{SingularContact},\quad
\mathsf{IsolatedZero},\quad
\mathsf{CoincidentRegion},\\
\mathsf{BoundaryContact},\quad
\mathsf{HigherOrderUnknown}.
\end{aligned}
\]

Any unproved class remains a typed \(\mathsf U\)-region. Singular-candidate detection alone is never a proof of singularity.

**Domain semantics.** All claims concern \(Z=F^{-1}(0)\cap D\). Boundary contacts are classified by restricted zero systems on \(\partial D\). A branch lying on the boundary is distinct from one crossing it; a tangential contact with \(\partial D\) cannot be inferred from proximity alone.

---

# Part B — Certified Face Arrangement

## 8. Trace completeness

For face \(i\), let

\[
\Gamma_i=\pi_i(Z)\subset D_i,
\]

where \(\pi_i\) is the corresponding parameter projection.

The intended arrangement is the planar cell complex induced by

\[
\Gamma_i\cup\partial D_i.
\]

Problem A certifies the four-dimensional source \(Z\). A face-trace certificate must additionally establish that its projected graph pieces are locally regular embedded arcs, or classify any projection singularities.

**[Amendment 3] Projection folds are a first-class event.** The projection \(\pi_i\) is an immersion on a branch exactly when the branch tangent is transverse to the other patch's parameter fibers; where the tangent becomes parallel to a fiber direction, the face trace folds (cusp/turning point) even though the space curve is perfectly regular. Real loft data is expected to contain such points (crossing curves running along the ruling direction). The vocabulary therefore carries an explicit \(\mathsf{TraceFold}\) event class with its own vertex/arc treatment and a census counter \(N_P\) (Part D); the cyclic-order machinery of §9 must not assume the projection is an immersion.

**[Adjudicated narrowing, TT-0/F2, 2026-10-22 — supersedes the broad reading above.]** A regular spatial curve lying on a face whose parameterization is a certified regular chart (rank \(DS_i = 2\), the §12 cell-obligation) has a **nonvanishing** projected derivative: \(p'(t) = dS_i^{-1}\,C'(t)\) and \(dS_i^{-1}\) is nonsingular on the face. A vanishing projected derivative therefore signals a **singular chart**, not a fold — and the existing cover machinery already routes singular-chart faces to excluded/singular cells. The \(\mathsf{TraceFold}\) class is thereby narrowed to the **scalar coordinate fold** (one parameter derivative vanishing with the other and the second derivative nonvanishing — the TT-0/F2 certificate, valence two, antipodal tangent rays, continuation permutation); full-projection cusps and retraced images require a chart-singularity event and are certified only through that route. The census counter \(N_P\) counts certified scalar folds, with the root-to-event bijection the TT-0 addendum specifies. See the TT-0 Addendum, F2.

When an appropriate scalar representation \(G:D_i\to\mathbb R\) exists,

\[
\Gamma_i=G^{-1}(0)
\]

may be certified directly using the two-dimensional exclusion and graph primitives.

Otherwise, trace certification is performed through projections of the four-dimensional graph atlas.

A scalar \(G\) must not be assumed globally available for arbitrary rational surface pairs.

## 9. Vertex certification

Each arrangement vertex \(p\) has an isolating neighborhood \(Q_p\) and a certified local topology.

For an ordinary continuation, two incident arcs must agree under \(\mathsf{Compose}\).

For distinct arcs, a separation witness proves disjointness away from certified junctions.

For a transverse intersection of two scalar traces \(G_1,G_2\), certify a unique root of

\[
H=(G_1,G_2)=0
\]

with

\[
0\notin\det DH(Q_p).
\]

The local cyclic order of the four half-arcs is established from interval-certified oriented tangent determinants.

For a singular zero of one scalar curve, where \(\nabla G=0\), an ordinary transverse two-equation certificate does not suffice. A local topological certificate must determine the number and cyclic order of incident zero-set half-branches.

Higher-order contacts are resolved through certified local expansions or retained as typed unresolved vertices.

An interior endpoint is legal only if a local certificate proves its complete zero-set topology. Ordinary regular analytic arcs cannot terminate freely in the interior.

## 10. Boundary incidence

An apparent endpoint near a face edge is accepted as a boundary vertex only when the restricted boundary system has an isolated root and a graph-continuation certificate connects the interior arc to that root.

For example, on \(u=0\),

\[
g(v)=G(0,v)
\]

must have a uniquely isolated zero \(v_*\) in the claimed endpoint interval.

Thus the endpoint may have interval coordinates while possessing exact combinatorial incidence:

\[
p=(0,v_*).
\]

If isolation fails, the endpoint remains unresolved. There is no tolerance-based snapping.

A trace coincident with a positive-length boundary interval is represented by a distinct `BoundaryCoincidence` certificate.

## 11. Arrangement theorem

Let \(\mathcal A_i\) be a finite collection of certified trace arcs on \(D_i\), and let \(V_i\) be a finite set of certified vertices.

Assume:

1. Every trace zero is covered by the arcs and certified exceptional vertices.
2. Every regular arc is simple.
3. All intersections between distinct arcs are represented in \(V_i\).
4. All arc endpoints have certified incidence.
5. Each vertex has a certified cyclic order of incident half-edges.
6. No unclassified zero-set component remains.

**Theorem B.** These data determine a unique planar embedding of the associated abstract graph, up to ambient isotopy respecting the certified arc embeddings and boundary. Its complementary connected components are exactly the 2-cells of

\[
D_i\setminus\Gamma_i.
\]

A doubly connected edge list (DCEL), augmented with containment information for disconnected boundary cycles, represents these cells, including multiply connected cells.

**Proof.** The local graph certificates establish the embeddings and exclude unreported intersections. The endpoint and vertex certificates establish all incidences and rotation orders. Consequently the certified arcs form an embedded planar graph. The complementary components and their oriented boundary walks follow from its rotation system, together with containment of disconnected cycles. ∎

**Corollary — no missing cut.** Since A certifies the completeness of \(Z\), and the trace atlas certifies the completeness of its face projection, no unreported trace branch can subdivide a reported 2-cell.

This replaces a separate pairwise "no third branch" test by global coverage of the face domain.

## 12. Cell regularity

For each face cell \(C\subset D_i\), require

\[
\operatorname{rank}DS_i=2
\quad\text{on }\overline C,
\]

and, when the consumer requires a globally embedded chart,

\[
S_i|_{\overline C}\text{ is injective}.
\]

A sufficient immersion certificate is

\[
\exists n_0\in\mathbb R^3:
\quad
\inf_{x\in Q} n_0\cdot
(S_u(x)\times S_v(x))>0
\]

for a region \(Q\supseteq\overline C\).

Injectivity requires a separate argument. A convenient sufficient condition on a convex parameter region is the existence of a fixed planar projection \(\pi\) and fixed coordinate transformation such that

\[
\operatorname{sym}D(\pi\circ S_i)(x)\succ0
\]

uniformly on the region.

Then \(\pi\circ S_i\), and therefore \(S_i\), is injective.

More general patches may use a subdivision-based chart atlas with verified global compatibility.

Regularity and injectivity certificates are preferably computed per Bézier span and inherited by every contained cell.

## 13. Two-sided SSI consistency

Every regular intersection component receives one canonical identifier \(C_k\), represented by a graph in the original four-dimensional parameter domain:

\[
x_k(\lambda)=
(u(\lambda),v(\lambda),s(\lambda),t(\lambda)).
\]

The two face traces reference projections of the same graph:

\[
\gamma_{1,k}=\pi_1x_k,\qquad
\gamma_{2,k}=\pi_2x_k.
\]

Their spatial identity follows from

\[
F(x_k(\lambda))=0.
\]

For a transverse component, choose an oriented spatial tangent

\[
\tau_k\parallel n_1\times n_2.
\]

The certificate records compatible parameter orientations and the signs of the opposite surface's local defining function on the adjacent sides.

The paired incidence record is

\[
\mathcal I_k=
(C_k,\gamma_{1,k},\gamma_{2,k},
\operatorname{orientation}_k,
\operatorname{sideSigns}_k).
\]

These references establish that the face arrangements describe the same spatial intersection curve and expose the correct two-sided incidence to the Boolean classifier.

Tangencies and coincidences require separate incidence types.

---

# Part C — Proof Representation and Verification

## 14. Certificate algebra

The certificate is a DAG with three reusable proof constructors:

\[
\begin{aligned}
\mathsf{Exclude}(H,Q,w_E),\\
\mathsf{Graph}(H,Q,\lambda,w_G),\\
\mathsf{Compose}(Q_i,Q_j,w_C).
\end{aligned}
\]

Their witness payloads contain only data necessary to check the asserted inequalities and coverage relations.

The principal structures are

\[
\begin{aligned}
\mathcal C_A
&=(\text{geometry},\mathcal P,\mathcal T,
  \text{connections},\mathcal U),\\
\mathcal C_B
&=(\mathcal C_A,\text{vertices},\text{halfedges},
  \text{cycles},\text{cells},\text{incidence}).
\end{aligned}
\]

Boxes use exact dyadic endpoints. Split nodes carry the subdivision axis and split coordinate, allowing exact partition reconstruction.

Shared Bernstein coefficient data, graph witnesses, surface regularity certificates, and SSI curve identities are interned and referenced.

The checker verifies:

\[
\begin{aligned}
&\bigcup_{Q\in\mathcal P}Q=D,\\
&\forall Q\in\mathsf E:\quad Z\cap Q=\varnothing,\\
&\forall Q\in\mathsf C:\quad
Z\cap Q\subseteq\bigcup\mathcal T,\\
&\text{all graph joins, separations, and vertices},\\
&\text{all half-edge incidence and cyclic orders},\\
&\text{all cycle containment and cell regularity claims},\\
&\text{all paired spatial-curve identities}.
\end{aligned}
\]

**[Amendment 1, applied]** For every leaf whose predicate uses the cleared polynomial form \(P=N_1W_2-N_2W_1\), the checker additionally verifies the leaf's denominator-positivity witness (§2.1). The checker performs no branch search, coordinate-selection search, adaptive refinement, or curve-matching search.

## 15. Verification complexity

Let

- \(N\): number of exclusion partition nodes;
- \(M\): number of graph witnesses;
- \(E\): number of arrangement half-edges;
- \(V\): number of certified vertices.

A target verification bound is

\[
\boxed{
T_{\mathrm{check}}
=
O(Nc_E+Mc_G+Vc_V+E),
}
\]

where \(c_E,c_G,c_V\) denote bounded local predicate-verification costs for the selected witness types.

The producer performs these successful checks plus failed predicates, numerical iterations, adaptive subdivision, local chart selection, and topology discovery.

Verification is therefore search-free and proof-size bounded. A universal strict time inequality between producer and checker is not mathematically guaranteed; it is an empirical performance target to measure on the real fixtures.

---

# Part D — Minimal Implementation and Acceptance Criteria

## 16. Execution plan

**Stage A1 — Retrospective completeness.** Reuse existing SSI branch witnesses; add certified spatial/Bernstein exclusion, rectangular interval-Newton exclusion, graph coverage, and a complete partition checker.

**Stage A2 — Face census.** Project unresolved regions onto face domains and classify existing branch endpoints as certified boundary, continuation, singular event, or unresolved.

**Stage B1 — Regular arrangements.** Implement certified monotone arcs, boundary intersection isolation, root ordering, and a DCEL. Support single arcs, multiple disjoint arcs, same-edge endpoints, and interior loops.

**Stage B2 — Exceptional topology.** Add local singularity certificates only for unresolved regions observed in real fixtures.

**Stage B3 — Paired incidence.** Intern canonical SSI component identities and verify both face arrangements against their shared four-dimensional graphs.

## 17. Mandatory census

For each crossed face \(f\), record

\[
\begin{aligned}
N_{\rm seg}(f)&=\text{certified trace segments},\\
N_\partial(f)&=\text{proven boundary endpoints},\\
N_J(f)&=\text{proven joins/junctions},\\
N_T(f)&=\text{proven tangential events},\\
N_P(f)&=\text{proven projection folds \textbf{[Amendment 3]}},\\
N_U(f)&=\text{unresolved events}.
\end{aligned}
\]

Let \(\mathcal U_f\) be the projected unresolved region, enclosed by a certified rectangle union \(\widehat{\mathcal U}_f\). Report

\[
\boxed{
\rho_f=
\frac{\operatorname{area}(\widehat{\mathcal U}_f)}
{\operatorname{area}(D_f)}.
}
\]

Also record the partition leaf count, refusal-type histogram, producer runtime, checker runtime, and fraction of faces whose complete topology is one transverse open arc.

The central empirical question is

\[
\Pr\big(
\text{one simple transverse arc}
\mid\text{crossed face}
\big).
\]

This determines whether the predominantly regular workload can be completed before implementing general singular arrangements.

## 18. Final correctness contract

A complete successful run must establish

\[
\boxed{
\begin{gathered}
Z=\bigcup_k C_k,\\[2pt]
\Gamma_i=\pi_i(Z),\\[2pt]
D_i\setminus\Gamma_i=\bigsqcup_j\operatorname{int}(C_{ij}),\\[2pt]
\partial C_{ij}\text{ has certified incidence},\\[2pt]
S_i|_{C_{ij}}\text{ satisfies its chart obligations},\\[2pt]
\text{paired traces have certified spatial identity}.
\end{gathered}
}
\]

If any obligation fails, the system returns a typed unresolved region with a certified enclosure and does not assert completeness for the affected portion.

**The essential construction is therefore a finite cover of the zero set by exhaustive graph neighborhoods, a certified exclusion of their complement, and a verified composition of their planar projections.**

This closes the gap between locally certified intersection curves and globally certified subdivision boundaries without requiring general-purpose algebraic decomposition in the regular case.

---

# TT-0 Addendum — F1–F3 (external theory agent, 2026-10-22; adjudicated and applied)

*Submitted against the assignment in `docs/TRACE_TOPOLOGY_FORMALIZATION_NOTES.md`.
Adjudicated by the main session, 2026-10-22: F1 and F3 accepted as
extensions; F2 accepted as an extension **and** an amendment (the
§8/Amendment-3 narrowing above). One cross-reference added at adjudication:
F3's hypothesis 1 (broadphase exclusion certificates) is the same
obligation RZ-63 audits — the omitted-pair exclusion certificate is the
certified-box disjointness, valid only if `face_bbox` is a certified
enclosure. The text below is the agent's deliverable, normative as
numbered.*

## TT-0/F1 — Constructible separator certificate

Gates TT-3.

Proposition F1 (finite piecewise-affine separation).

Let \(U=[a,b]\) be a compact certified interval, and let \(\phi_1,\phi_2:U\to\mathbb R\) be continuous, individually certified single-valued trace graphs. Define their oriented gap by
\[
\delta=\inf_{u\in U}\bigl(\phi_2(u)-\phi_1(u)\bigr).
\]

A GraphSeparator certificate consists of a finite conforming rational partition
\[
a=u_0<u_1<\cdots<u_n=b
\]

and rational ordinates \(m_0,\ldots,m_n\), defining the continuous piecewise-affine function
\[
m(u)=
\frac{u_{i+1}-u}{u_{i+1}-u_i}m_i+
\frac{u-u_i}{u_{i+1}-u_i}m_{i+1}
\quad (u\in U_i).
\]

For every \(U_i=[u_i,u_{i+1}]\), the checker verifies strict positivity of both differences:
\[
\boxed{
\operatorname{Bern}_{U_i}(m-\phi_1)>0,\qquad
\operatorname{Bern}_{U_i}(\phi_2-m)>0.
}
\tag{F1.1}
\]

Here positivity means that the outward-rounded lower endpoint of the corresponding Bernstein range enclosure is strictly positive. Rational graph expressions must have certified positive denominators before polynomial Bernstein bounds are applied.

Soundness. If the checker accepts (F1.1) for every piece, then
\[
\phi_1(u)<m(u)<\phi_2(u)
\quad\forall u\in U.
\]

Consequently their zero-set graphs are disjoint throughout \(U\).

Proof. The Bernstein convex-hull property, together with denominator positivity, proves both strict inequalities on each closed partition element. The elements cover \(U\), including their endpoints. Thus equality of the two graphs is impossible anywhere on \(U\). \(\square\)

Conditional completeness. Suppose \(\delta>0\), both graphs have computable uniform continuity moduli, and their rational/Bernstein enclosures converge under subdivision. Then a fair search over dyadic partitions and rational vertex ordinates terminates with an accepted separator.

Proof. The continuous midpoint graph
\[
h=(\phi_1+\phi_2)/2
\]

has distance at least \(\delta/2\) from each graph. By uniform continuity, a sufficiently fine piecewise-affine rational approximation \(m\) satisfies
\[
\|m-h\|_\infty<\delta/4.
\]

Both resulting gaps exceed \(\delta/4\). Convergence of the certified difference enclosures ensures that sufficiently fine Bernstein refinements also prove strict positivity. Fair enumeration eventually reaches such a candidate and refinement. \(\square\)

The margin is the minimum vertical gap in the certified graph coordinate, not Euclidean curve distance. It is coordinate-dependent and meaningful only over a common graph domain with a fixed ordering.

Checker fields: graph IDs and carrier hashes; common domain \(U\); chart and ordering orientation; partition endpoints; rational separator ordinates; per-piece denominator-positivity witnesses; Bernstein coefficients or recomputable subdivision witnesses for both differences; directed-rounding metadata; positive lower bounds; shared-endpoint consistency.

Boundary of the claim. For \(\delta=0\), this proposition makes no termination claim. Possible contact is assigned to §9 junction isolation or a typed unresolved region. A failed search never constitutes evidence of separation or intersection.

## TT-0/F2 — Projection-fold certificate

Gates the TraceFold vertex class.

Proposition F2 (ordinary fold isolation and continuation).

Let \(C:I\to\mathbb R^3\) be a certified regular spatial curve, with \(C'(t)\ne0\), and let \(p\) denote its certified projection into the relevant face coordinates.

For an ordinary scalar projection fold, choose a regular face-plane trace parameterization
\[
p(t)=(u(t),v(t))
\]

and assume that at a unique \(t_*\in I_*\),
\[
u'(t_*)=0,\qquad
u''(t_*)\ne0,\qquad
v'(t_*)\ne0.
\tag{F2.1}
\]

The certificate isolates the zero of \(u'\) using interval Newton/Krawczyk or certified exhaustive root counting, verifies no other zeros of \(u'\) in the fold neighborhood, and certifies constant nonzero signs for \(u''\) and \(v'\).

Local topology. Taylor expansion gives
\[
u(t)=u_*+\tfrac12u''_*s^2+O(s^3),
\qquad
v(t)=v_*+v'_*s+O(s^2),
\quad s=t-t_*.
\]

There are two local trace half-arcs meeting at the fold, and they form one continuous embedded curve. On the admitted side of the scalar projection \(u=u_*+\varepsilon\), there are two roots of \(u(t)=u_*+\varepsilon\); on the opposite side, none.

The vertex has valence two. Its cyclic half-edge order is certified by the nonzero oriented tangent vectors
\[
p'_-= -\operatorname{sgn}(v'_*)\,e_v,
\qquad
p'_+= \operatorname{sgn}(v'_*)\,e_v
\]

for the two rays directed outward from the vertex. Thus the two half-edges are antipodal locally and are linked by a continuation permutation, not terminated.

Proof. Nonvanishing \(u''\) makes \(u'\) strictly monotone near its unique zero; hence \(u\) has a strict local extremum. Nonvanishing \(v'\) makes \(v\) a valid local parameter and proves that the planar trace remains regular. The asserted root counts, incident arcs, and order follow from Taylor's theorem and monotonicity. \(\square\)

Distinction for full face-projection singularities. If instead \(p'(t_*)=0\), condition (F2.1) fails. The projected trace may have a semicubical cusp,
\[
p(t)=(t^2,t^3),
\]

or a locally retraced image,
\[
p(t)=(t^2,0).
\]

Both have vanishing projected derivative, but different geometric and incidence behavior.

For an implicit plane-curve equation \(G(u,v)=0\), the relevant local classification is:

| Certified local data | Local real branches | Classification |
|---|---|---|
| \(\nabla G\ne0\) | One smooth branch, two half-edges | Regular turning point possible |
| \(\nabla G=0,\ \det H_G<0\) | Two transverse branches, four half-edges | Morse saddle/node |
| \(\nabla G=0,\ H_G\) definite | No punctured local real branch | Morse extremum/isolated zero |
| \(\nabla G=0,\ \operatorname{rank}H_G=1\), certified cusp normal form | One cuspidal image branch, two half-edges | Ordinary cusp |
| Any other degenerate signature | Not determined | Typed unresolved singularity |

The cusp case requires higher-order information: after certified local coordinates, a normal form with nonzero quadratic transverse and cubic tangent terms, plus isolation of the singular point. Hessian signature alone cannot distinguish it from retracing or higher degeneracy.

For a genuine cusp, half-edge cyclic order must be certified from one-sided tangent jets and the leading nonzero oriented separation term. Both half-edges continue as incidences of the same lifted branch, even though their limiting tangent rays coincide. Coincident geometric images additionally require multiplicity and overlap handling.

Checker fields: source pair and lifted branch ID; face chart/projection map; isolation box and uniqueness witness; spatial regularity witness; projection derivative/jet enclosures; event classification; Hessian and higher-jet witnesses when applicable; incident arc IDs; oriented one-sided jets; cyclic order; branch-continuation permutation; overlap/multiplicity status; exclusion certificates for other events inside the neighborhood.

Census obligation. Define
\[
N_P=
\#\{\text{distinct certified projection-fold events
in the accepted face arrangement}\}.
\]

The checker must establish a bijection between the set of fold roots proved by exhaustive isolation and the canonical TraceFold event IDs. Every root is represented once, every event ID has a root witness, and every incident half-edge is consumed exactly once by the continuation relation. Counting emitted records is insufficient.

Required amendment to §8 / Amendment 3. The theory must explicitly distinguish scalar coordinate folds, full-projection cusps, and retraced/overlap images. A regular spatial curve need not have a regular two-dimensional projection. An ordinary Morse classification of \(G=0\) does not, by itself, certify the latter cases.

In particular, if the projection into the face is an inverse regular surface chart applied to a spatial curve lying on that face, its derivative cannot vanish while the spatial curve is regular. A claimed full-projection fold in that setting signals a singular chart, a non-injective projection from another space, or a different geometric event. This distinction must be adjudicated before enabling that vertex class.

**[Adjudicated 2026-10-22: the distinction is adopted; see the §8 narrowing above. In this program's setting the consequence is a simplification — full-projection degeneracies route to the existing chart-singularity handling, and \(\mathsf{TraceFold}\) certifies scalar folds only.]**

## TT-0/F3 — Multi-pair composition and face coverage

Gates TT-2 coverage audit.

Lemma F3 (conservative multi-pair trace composition).

Fix a face \(f\), with parameter domain \(D_f\), and let \(J\) be the finite set of all geometrically possible pairs between \(f\) and faces of other leaves. For pair \(j\), let \(Z_j\) be its exact product-space intersection and
\[
\Gamma_j=\pi_j(Z_j)\subseteq D_f,
\qquad
\Gamma=\bigcup_{j\in J}\Gamma_j.
\]

Suppose:
1. Every pair omitted by broadphase has a checked conservative exclusion certificate proving \(\Gamma_j=\varnothing\).
2. Every admitted pair satisfies Part A's exhaustive partition certificate: each cell is excluded, covered by a complete certified trace atlas, or marked as a typed unresolved \(U_j\) region.
3. All projected atlases use certified compatible face-chart coordinates, including chart-transition and boundary identifications.

Then
\[
\boxed{
\Gamma\subseteq
\bigcup_{j\in J_{\rm adm}}
\left(A_j\cup U_j\right),
}
\tag{F3.1}
\]

where \(A_j\) is the geometric support of the pair's complete certified atlas and \(U_j\) its typed-unresolved support.

Proof. Take \(x\in\Gamma\). By definition \(x\in\Gamma_j\) for some \(j\in J\). Conservative broadphase cannot exclude that pair. Its exhaustive Part A partition places every preimage of \(x\) either in a certified trace cell or a typed-unresolved cell; an excluded cell cannot contain it. Projection puts \(x\) in \(A_j\cup U_j\). Taking the finite union proves (F3.1). \(\square\)

Arrangement composition. Suppose additionally that every pair of distinct local trace arcs, including arcs contributed by different source pairs, is resolved into one of: certified disjointness, a unique isolated regular crossing, a certified junction/tangency, a certified overlap, or a typed unresolved event. All crossings must be exhaustively enumerated and isolated, with no unregistered triple incidences or intersections on artificial cell boundaries.

For local scalar definitions
\[
g_i(u,v)=0,\qquad g_j(u,v)=0,
\]

an ordinary cross-pair crossing requires the additional certified hypothesis
\[
\boxed{
0\notin
\det\!\begin{pmatrix}
\partial_u g_i&\partial_v g_i\\
\partial_u g_j&\partial_v g_j
\end{pmatrix}(B).
}
\tag{F3.2}
\]

The scalars originate from distinct other-patch carriers, and their certified chart/domain validity must be established independently. The cross-pair intersection is isolated by an exhaustive two-equation root certificate, not inferred from either pair's one-dimensional completeness certificate.

Under these hypotheses, and after subdivision at every event and certified deduplication of shared geometric arcs, the union atlas satisfies Theorem B's finite arrangement hypotheses on the resolved region
\[
D_f^{\rm resolved}
=
D_f\setminus\bigcup_j U_j.
\]

Proof. Per-pair completeness supplies every constituent arc. Exhaustive cross-pair event isolation supplies every additional vertex needed to subdivide the union into nonintersecting open edges. Condition (F3.2) makes regular crossings isolated and locally four-valent; the §9 junction and overlap certificates handle the other admitted incidences. Canonical subdivision, edge identity, and certified cyclic ordering therefore give a finite embedded face graph. Theorem B applies to that graph on the resolved domain. \(\square\)

A nonempty unresolved region prevents claiming a complete certified arrangement for the whole face, even when (F3.1) proves that no pairwise trace has escaped the coverage audit.

Per-face checker obligations: exhaustive source-pair inventory; source-face and leaf hashes; broadphase rejection witnesses; Part A certificate references for every admitted pair; complete parameter-cell coverage; atlas and typed-\(U\) supports; chart-transition witnesses; exhaustive cross-pair candidate enumeration; root isolation and transversality witnesses; junction/overlap dispositions; canonical shared-arc identity; incident-edge and cyclic-order checks; and final face-domain coverage with no unclassified remainder.

The TT-2 coverage audit may cite Lemma F3 (conservative multi-pair trace composition) only after all these obligations are satisfied. Set coverage (F3.1) alone does not license Theorem B's arrangement conclusion.

## TT-0 Adjudication register

| Section | Disposition | Required action |
|---|---|---|
| F1 | Extension (accepted) | Add the GraphSeparator certificate and conditional termination proposition |
| F2, scalar projection fold | Extension (accepted) | Add fold-isolation and valence-two continuation certificate |
| F2, full-projection singularity | Amendment (accepted, applied in §8) | Reconcile §8 and Amendment 3 with cusp, retracing, and regular face-chart geometry — done: the narrowing block |
| F2, census | Extension (accepted) | Make \(N_P\) a checked root-to-event bijection |
| F3 | Extension (accepted; cross-referenced to RZ-63 at adjudication) | Add Lemma F3 with explicit cross-pair event exhaustiveness and transversality |
| F3, unresolved regions | Existing theory reconciliation (accepted) | Theorem B is invoked only on the fully resolved arrangement domain |
