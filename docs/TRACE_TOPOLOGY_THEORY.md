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

## TT-3 Addendum - Separator and Join Certificates (adjudicated 2026-10-22)

Delivered against docs/TRACE_TOPOLOGY_TT3_PROBLEM_STATEMENT.md; adjudicated
ACCEPTED in full, with FIVE BINDING AMENDMENTS (A1-A5) marked below. The
central architectural ruling: **F1 separators certify ordering and
disjointness of certified graphs; they cannot certify root-freeness of a
4D region. Root-free regions require a nonvanishing witness on the
defining system.** TT-3 therefore needs NO general 4D
separator-hypersurface engine: direct multidimensional exclusion cells +
exact Graph cells + join certificates, with F1 demoted to an auxiliary
graph-order certificate. Three logically distinct certificates:

- Exclude(R): Z ∩ R = ∅ (Nonzero(F,C) per cell: componentwise Bernstein
  exclusion, interval exclusion, or Krawczyk exclusion - a checked
  inclusion evaluation establishing 0 ∉ F(C); componentwise Bernstein
  form: ∃ j, σ: the outward-rounded lower Bernstein bound of σN_j > 0,
  with certified positive denominator H_j).
- Graph(B): Z ∩ B = Γ_B (exact local zero-set content of an entire cell).
- Join(B_i, B_j): Γ_i, Γ_j agree on the overlap.

### T3.1 - Finite-cell composition of multidimensional exclusion (ACCEPTED)

If a finite family of rational cells covers the declared region R and
every cell carries an accepted Nonzero(F, C_i), then Z ∩ R = ∅ -
irrespective of cell-boundary dimension, overlap, or continuation
coordinates. Proof: cover identity + per-cell soundness; no foliation,
generic-position, or rank hypothesis. Conditional termination: if the
region's compact closure is disjoint from Z, the exclusion method is
refinement-complete at nonzeros, and subdivision is fair, a finite
strictly excluded subcover exists; closures meeting Z need Graph cells or
stay unresolved. Certificate: ExclusionRegionCertificate (cells, checked
rational coverage witness, predicate kind + component/sign, denominator
witness, range witness, certified lower bound, rounding policy, optional
F1 separator refs for boundary ordering only).

### T3.2 - Exact join of certified trace charts (ACCEPTED, on A1's terms)

Two certified charts with exact Graph certificates agree on a rational
transition box T, and their union is one regular curve segment with no
additional branches in the declared join region J - given: (1) both
charts describe their ENTIRE local zero sets, not isolated sample roots;
(2) T contains a certified root on a common parameter section; (3) both
certificates are valid on T with unique graphs (or a certified common
refinement supplies it); (4) unmatched portions of J carry exclusion or
Graph coverage; (5) orientations and endpoint incidences agree. Boundary
variant: a certified unique transversal boundary incidence plus exclusion
of every unrepresented branch. **An overlap of Krawczyk sample boxes,
even with matching endpoint footprints, is NOT sufficient** - the
contract requires uniform branch coverage over the join. Rank witness: a
certified nonzero 3x3 minor of DF in a suitable chart (finite alternate
charts named where one choice fails). Certificate:
TraceJoinCertificate (chain refs, end charts, transition box, chart
witnesses, common section + unique-root witness, refinement identity,
rank witness, join-region cover, orientation/incidence, optional boundary
witness).

### T3.3 - Noncircular margin acquisition (ACCEPTED)

The acceptance condition min over pieces of the two certified lower
bounds (m - phi_1, phi_2 - m) > 0 is sound and self-contained: the
bounds are recomputed from the defining certified graphs and the
candidate separator; no externally supplied delta is ever a proof input.
Termination under delta > 0 follows F1's argument (midpoint h, uniform
approximation to delta/4, convergent enclosures, fair enumeration).
Implicit-graph case: where phi_i is certified only by Krawczyk, the
checker uses a certified graph-value enclosure or a validated implicit
side predicate - the scalar equation must come from a VALIDATED REDUCTION
of the three-equation system; an arbitrary component of F is
insufficient. No circularity provided the graph identities, the range
evaluator, and its convergence are established independently of the
separator being sought. Certificate: CertifiedMarginCertificate
(graph/carrier identities, chart, partition, rational ordinates,
denominator witnesses, difference witnesses, per-piece lower bounds,
global margin, rounding policy). The driver may prioritize candidates
with approximate floats; approximate values are never proof inputs.

### T3.4 - Zero-margin junction or bounded unresolved region (ACCEPTED)

Exactly one of two outcomes, by an effective bounded decision:
CertifiedJunction - only via a CHECKED vertex certificate (unique
junction point; isolation in the candidate-vertex set - NOT necessarily
isolation in Z; certified finite local decomposition of Z ∩ R into
exactly the declared incident germs; no additional components; correct
incidence/orientation/multiplicity) - else TypedU carrying the exact
enclosure R and no structural claim. A small enclosure, a near-zero
Jacobian determinant, or two sampled chains that appear to meet is
insufficient for junction status. An ordinary transverse branch with a
vertical tangent is a regular Graph leaf under re-charting, not a
junction. The driver may emit TypedU without proving no certificate
exists. Downstream: any proof depending on an unresolved leaf refuses.

### The five binding amendments

- **A1 (Graph coverage strengthening).** The landed trace chains certify
  sampled roots + adjacency; joins and composition require the exact
  local identity Z ∩ B = Γ_B. Two certificate types, kept distinct:
  **SampleChain** (certified sampled roots + adjacency, no completeness
  claim) and **GraphCell** (certified exact zero-set content of the
  whole cell, e.g. via a uniform parameterized Krawczyk certificate:
  existence, uniqueness, containment for every tau in the stated
  continuation interval). ONLY GraphCells participate in exhaustive
  arrangement composition. Consequence booked: the RZ-62 chains are
  SampleChains; the GraphCell upgrade is TT-3 implementation scope.
- **A2 (Global partition invariant).** Every leaf of the finite
  closed-cell cover carries exactly one LeafKind in {Exclude, Graph,
  TypedU}; D = ∪ B over the cover; the composition checker reconciles
  Graph representations where cells meet. Closed cells with explicit
  boundary ownership or checked overlap identities - an
  almost-everywhere cover is insufficient (an entire intersection curve
  could lie on a cell boundary).
- **A3 (Projection theorem is a separate obligation).** A complete 4D
  zero-set atlas does not automatically imply a complete embedded 2D face
  arrangement: projections introduce crossings and overlapping images.
  The downstream projection theorem must certify that apparent crossings
  are identified and subdivided, distinguishing genuine incidence from
  distinct 4D points sharing a face projection. Booked as its own proof
  obligation ahead of TT-6's face-arrangement claims.
- **A4 (Junction multiplicity semantics).** branch_count means the number
  of certified real incident germs; algebraic multiplicity is recorded
  separately if needed. No checker may infer branch count from a
  floating-point determinant, a root-multiplicity estimate, or the count
  of approaching sampled chains.
- **A5 (Nonvacuous unresolved ownership).** The global cover checker
  must ensure every point of the domain belongs to at least one
  classified or unresolved cell - local honest refusal becomes global
  completeness of the uncertainty accounting.

### Checker interfaces (the five primitives)

check_exclude(cell, NonzeroWitness, RationalSystem); check_graph(cell,
ParameterizedRootWitness, RationalSystem); check_join(GraphProof,
GraphProof, JoinWitness); check_margin((GraphProof, GraphProof),
SeparatorWitness); check_partition(RationalDomain, [CertifiedLeaf],
[JoinProof]). These are logical interfaces: the existing Bernstein and
interval routines implement the range predicates; new code validates
chart identities, overlap coverage, and finite combinatorial
composition. The search driver may use approximate numerics for
subdivision/chart/candidate choices; only checked results are proof.

### Adjudication register

| Proposition | Disposition | Essential condition |
|---|---|---|
| T3.1 | Accepted with amendment | F1 ordering never substitutes for direct exclusion of F=0 |
| T3.2 | Accepted with amendment | Joins require uniform exact Graph cells, not overlapping root samples |
| T3.3 | Accepted | Margins recomputed from validated range predicates; implicit side test only from a validated system reduction |
| T3.4 | Accepted | Only checked vertex certificates get junction status; everything else stays enclosed and unresolved |
| A1-A5 | Binding as stated | Recorded above |

Citation note (non-blocking): the delivery's A1 paragraph cites
"recent work on certified Krawczyk approximations" with an unresolved
arXiv placeholder; the parameterized-Krawczyk contract is self-contained
and the propositions do not depend on the citation. It must resolve
before any packet quotes it.

---

# GO-5 Addendum — the certificate stack's one arithmetic (adjudicated 2026-10-23)

*GO-5 (survey; TQ3-scoped). The full evidence table — every family and
every width-consuming site with `file:line` — is the `RESULT.json` at the
worktree root. This addendum summarizes that enumeration and is normative
for the certificate stack's arithmetic. It is additive: no earlier section
is rewritten.*

## 19. GO-5 Declaration — normative (TQ3-scoped)

### 19.1 The declared arithmetic

**The certificate families are declared in certified RN+ulp.** Every
interval operation on the exclusion, graph, and partition certificate paths
is evaluated in IEEE-754 round-to-nearest and both result endpoints are then
widened outward by one representable step (`f64::next_down` /
`f64::next_up`). The families are:

| Family | Evidence | Semantics |
|---|---|---|
| carrier exclusion/graph producer (`iv_*`, `krawczyk_defect`, `contraction_norm`) | `vendor/truck/truck-shapeops/src/boolean/carrier_bspline.rs:46-114, 414-451, 934-988, 1074-1377` | RN+ulp |
| n-ary enclosures and witness acceptance | `.../nary.rs:260-281, 473-494, 593-642, 932-996, 1002, 1054-1157` | RN+ulp inputs; exact f64 validity/sign predicates |
| checker recomputes | `.../cert_check.rs:1355-1501, 1405-1413, 1529-1645, 1653-1716` | RN+ulp recompute; two raw-f64 scalars (H-3); exact dyadic partition coverage at `1814-1980` |
| adopted arrangement | `.../arrangement.rs:43-52, 1303-1343, 1359-1413, 1787-1837, 1896-1952, 2061-2123, 2163-2410` | RN+ulp with the PZ-73 whole-interval guard; raw-f64 vertex geometry (H-5) |

`inari` is not imported by any of these modules, and no exact-rational
(non-dyadic) arithmetic appears on these paths. The certificate stack
therefore has ONE arithmetic — RN+ulp — not a mixture of RN+ulp and inari.

**Soundness for the directed-outward requirement.** The theory's predicates
(§1: every predicate uses outward-rounded interval or exact rational
arithmetic) are stated in directed outward rounding. Certified RN+ulp is a
sound implementation of that semantics: for each of `+,-,*,/` the
round-to-nearest `f64` result is within half a representable step of the
exact result, so stepping the lower endpoint down and the upper endpoint up
encloses the exact result; composition of outward inclusions stays outward.
The predicates that accept — `0 notin [lo, hi]`, strict interval inclusion,
strictly one-signed determinants, `q < 1` — are monotone in the enclosure
order, so a tighter enclosure can only add acceptance for these predicates.

**Non-finite values.** The declared handling is the PZ-73 rule where an
interval value must be returned: the adopted arrangement's `iv_add`,
`iv_sub`, and `iv_mul` widen a non-finite result to `[-inf, +inf]`
(`arrangement.rs:1307-1333`), so no sign or inclusion can be read from it.
Where a producer or checker cannot return a meaningful interval it returns a
typed refusal instead (`carrier_bspline.rs:97-99, 1160, 1361`;
`nary.rs:1117-1143`; `cert_check.rs:1380-1395`). Refusal is the conservative
equivalent of the whole interval for every predicate these families consume:
a non-finite input can only remove a certification, never create one. Both
behaviours are sound; neither asserts a bound it has not proved.

### 19.2 The crossing points

The families are not mixed between inari and RN+ulp, so there is no
arithmetic-semantics crossing. The same-semantics seams are:

- **producer → n-ary.** The n-ary witnesses store the interval fields the
  B-spline producer computed (`nary.rs:1054-1157`); no re-arithmetic occurs,
  and the acceptance predicates are the producer's own outward predicates.
- **n-ary → checker.** `check_graph_witness` recomputes the defect,
  contraction, image, and determinant from the stored intervals with the same
  RN+ulp operation order (`cert_check.rs:1357-1501, 1592-1645`). Within one
  semantics the recompute is bit-identical; `approx_eq` is a tolerance belt,
  not a semantics bridge (H-3).
- **n-ary → adopted arrangement.** `project_chain` reads the chart's stored
  `f64` endpoint boxes and forms the tube half-width outward
  (`arrangement.rs:2061-2123`); the arrangement then uses its own RN+ulp
  primitives. Same semantics; only the non-finite convention differs, and it
  is outward-safe as above.
- **exact dyadic partition → RN+ulp leaf predicates.** The A2 cover is built
  by endpoint `min`/`max` only (`arrangement.rs:2269-2296`) and checked by
  coordinate-compressed exact comparison (`cert_check.rs:1921-1980`); it
  performs no interval arithmetic. Leaf predicates are the independently
  checked RN+ulp certificates. The two are orthogonal, hence no unsafe seam.

No crossing in the stack reaches a certificate verdict through a different
arithmetic without an outward-safe argument. The raw scalar sites in §19.3
are not family crossings; they are named hazards inside the RN+ulp family.

### 19.3 Width-consuming control-flow sites

These are the sites where an interval (or geometric) **width**, not merely an
inclusion, drives a decision. Full `file:line` evidence is in `RESULT.json`.
Labels: **AM** = acceptance-monotone (tighter only adds certifications);
**NM** = potentially non-monotone (tighter could flip a verdict).

| # | Site | Width drives | Class |
|---|---|---|---|
| W1 | `carrier_bspline.rs:44, 717-755` | weight-sign subdivision depth / coefficient margin | AM |
| W2 | `carrier_bspline.rs:1082, 1128-1162, 1388-1398` | Krawczyk seed/continuation box width → contraction and inclusion | AM (existence); selected width may change |
| W3 | `nary.rs:611-616, 1117-1143` | contraction, radius, strict inclusion → uniqueness/graph acceptance | AM |
| W4 | `nary.rs:1002, 1022-1028`; `cert_check.rs:66, 656-673` | fixed 1e-5 adjacency guard | **NM** (H-2) |
| W5 | `cert_check.rs:1405-1407, 1562, 1621` | 1e-9 recompute tolerance | **NM** under a semantics swap (H-3) |
| W6 | `cert_check.rs:1555-1559` | denominator lower bound → exclusion margin | AM for sign; magnitude **NM** (H-3) |
| W7 | `arrangement.rs:91, 1031-1050` | 4096 seed budget, 1e-12 min width | **NM** (H-4) |
| W8 | `arrangement.rs:97, 464, 711-739, 1289-1291` | 1e-9 vertex merge tolerance | **NM** (H-1) |
| W9 | `arrangement.rs:1092-1119, 1395-1413` | tube half-width / vertex radius → seed class | AM for interior certification; seed may change |
| W10 | `arrangement.rs:1787-1821, 1941-1952` | span width → tube-flux bound and budget refusal | AM |
| W11 | `arrangement.rs:2061-2123` | chart-box width → projected half-width; 1e-9 closure | half-width AM; closure **NM** (H-1) |
| W12 | `arrangement.rs:2234, 2381` | 65,536-piece partition budget | **NM** (H-4) |
| W13 | `arrangement.rs:2489` | 1e-9 area-recovery tolerance | **NM** (H-1) |
| W14 | `arrangement.rs:649-674, 677-705` | Gershgorin rank margin; raw-f64 intersection thresholds | margin AM; raw geometry **NM** (H-5) |

**Declared hazards for the TT-5 driver.** These are the non-monotone classes;
TT-5's outcome table carries them by identifier.

- **H-1 Tolerance snapping.** `POINT_TOL = 1e-9` (`arrangement.rs:97`) merges
  projected vertices, the closed-trace test uses `1e-9` (`:2114`), and
  `build_face` uses a `1e-9` area-recovery tolerance (`:2489`). These are
  fixed absolute thresholds on structural decisions: an ulp-scale change can
  merge or split a vertex, open a closed trace, or flip the area check. They
  must not be cited as certified incidence (cf. §10: there is no
  tolerance-based snapping).
- **H-2 Fixed adjacency guard.** `TRACE_ADJACENCY_GUARD = 1e-5`
  (`nary.rs:1002`, mirrored at `cert_check.rs:66`) accepts an adjacency when
  the guard-widened boxes overlap. A tighter enclosure shrinks the boxes and
  can turn an accepted adjacency into a rejection. Adjacency is a guard
  contract, not a monotone consequence of tighter arithmetic.
- **H-3 Recompute tolerance and uncertified margin magnitude.** `approx_eq`
  (`cert_check.rs:1405-1407`) is the only place a producer/checker semantics
  swap would be visible. `check_exclude` computes
  `margin / denominator_lower` (`:1556`): because `denominator_lower` is a
  **lower** bound of the denominator, the quotient is not a proven lower
  bound of `N/W`; positivity of the quotient is still a sound sign proof, but
  the reported margin is not certified. No consumer may use it as a
  certified magnitude.
- **H-4 Search and partition budgets.** `SEED_SEARCH_BUDGET = 4096`
  (`arrangement.rs:91`), the 1e-12 minimum search width (`:94`), and
  `MAX_PIECES = 65_536` (`:2234`, checked `:2381`) refuse on exhaustion.
  Tighter arithmetic changes which candidates are resolved and can change
  budget consumption and piece counts, so the accepted verdict is not
  monotone in tightness; exhaustion is always a typed refusal, never an
  acceptance.
- **H-5 Raw-f64 arrangement geometry.** `intersect` (`arrangement.rs:677-705`),
  `canonical_points`/`vertex_index` (`:711-739`), and the closure test compute
  vertex coordinates in round-to-nearest f64, not in outward intervals. The
  resulting Euler/face count is a structural self-check of the sampled
  projected arrangement, not a certificate of exact planar incidence. TT-5
  must not cite it as a certified embedding (A3 remains a separate
  obligation).

The **core sign/inclusion predicates** of the exclusion and graph leaf
certificates are AM: they accept only through strict interval sign/inclusion
and `q < 1`. H-3's recompute-equality (`approx_eq`) and margin magnitude do
sit on the leaf checkers' acceptance path; within the declared single
semantics the recompute is bit-identical, so H-3 is a hazard exactly under the
tighter-enclosure swap TQ3 asks about, and it is the site that would flip
there. H-2 sits on the checker's adjacency acceptance path; H-1, H-4, and H-5
sit on the arrangement/partition driver's structural acceptance and refusal
paths. That is the exact frontier TT-5 inherits.

### 19.4 Consequence for TT-5

TT-5's certificate stack may be stated in certified RN+ulp with the PZ-73
non-finite rule; no arithmetic-crossing repair is required before TT-5. The
driver must, however, treat H-1…H-5 as declared hazards: it must not promote a
tolerance-merged vertex, a budget-limited seed, a guard-widened adjacency, a
recompute-tolerance equality, or an uncertified exclusion magnitude to a
certified fact. The one-arithmetic declaration is now operational for the
certificate stack; the hazards are carried into TT-5's outcome table rather
than silently assumed monotone.

### GO-5 Adjudication register

| Item | Disposition | Essential condition |
|---|---|---|
| One-arithmetic declaration | Accepted (normative) | Certificate stack is stated in certified RN+ulp; PZ-73 whole interval where an interval is returned, typed refusal elsewhere; both sound |
| Crossings | Accepted (no unsound crossing) | Producer/n-ary/checker share the RN+ulp operation order; n-ary→arrangement is outward-safe; partition coverage is exact dyadic |
| Width-consuming sites | Accepted with declared hazards H-1…H-5 | TT-5's outcome table carries them; none is promoted to certified monotone |
| Outcome row | Row 3 (non-monotone sites on acceptance paths) | Enumerated above; TT-5 gates open under the declared hazards |

## 20. A3 Addendum - The Projection Completeness Transfer (adjudicated 2026-10-23)

Delivered against docs/TRACE_TOPOLOGY_A3_PROBLEM_STATEMENT.md (the
self-contained rewrite); the full deliverable (preliminaries, the three
propositions with proofs, certificate field lists, and five-stage
checker specifications) is preserved verbatim in
docs/TRACE_TOPOLOGY_A3_DELIVERABLE.md. **Adjudicated: ALL THREE
PROPOSITIONS ACCEPTED AS SOUND, with FOUR BINDING AMENDMENTS.**

The theorem: a complete 4D atlas (Exclude/Graph/Unresolved closed-cell
cover of D = D_P x D_Q with join and boundary certificates, no
Unresolved cells) transfers to a complete and correct planar
arrangement of pi_A(Z) on D_P, provided every projected crossing
carries an A3.1 certificate and every projected arc carries an A3.2
certificate. Where Unresolved cells exist, the excised arrangement
(unresolved planar regions U_2D as certified holes) preserves: point
classification off-cut/on-cut/explicitly-unresolved on
D_P \ U_2D, sign constancy on safe faces with sign transfer lost only
across the unresolved boundary, and the relative combinatorial
identities.

### The propositions (see the deliverable for proofs and fields)

- **A3.1 Projection-Crossing Certificate**: four mutually exclusive
  classes - NoCross (box bloat, discharged by an Exclude certificate on
  the overlap), GenuineMeet (a 4D join transition of ONE curve
  component), DoublePoint (two strictly separated 4D preimages, proven
  via the 6D paired-preimage system H = (P - Q_1, P - Q_2) under a 6D
  Krawczyk contraction, with sep_coord disjointness and the Exhaustion
  Condition), UnresolvedCross. Lemma A3.1.1: det DH != 0 iff both arcs
  are pi_A-immersed and the projected tangents are transverse.
- **A3.2 Arc Certificates**: EmbeddedArc (strict monotonicity of one
  planar coordinate over the sub-arc - a graph, hence embedded),
  CuspFold and RetraceFold (Q-singular contacts only - see
  Amendment A3-2), CoincidentOverlap (EXACT rational cofactor identity
  g = sum a_ik F_k over Q[u,v,s,t] - see Amendment A3-3), UnresolvedArc
  / UnresolvedOverlap. Includes the Boundary-Incidence certificate
  (failure mode O4): an arc transversal to dD projects transversally to
  dD_P; tangential/corner contacts resolve to U_2D.
- **A3.3 Completeness Transfer**: (i) exhaustive point classification
  (off-cut / cut edge with certified multiplicity / cut vertex with
  certified preimage set / explicitly unresolved); (ii) the
  sign-flip theorem via the tubular-neighborhood signed distance
  (phi = d_Q o P vanishes exactly on the image arc; transversality
  gives the strict constant sign of the normal derivative; the MVT
  gives the flip; face-connectedness gives constancy); (iii) the
  mechanical identities C1-C3 (lifted arc-multiplicity conservation +
  per-vertex lifted degree law with k_int/k_bdy) and C4-C5 (planar
  Euler-Poincare + DCEL cycle count), with the
  atomic-segment-to-(edge, slot) BIJECTION as the primary completeness
  witness.

### The four binding amendments

- **A3-1 (the structural dichotomy)**: two distinct branches of Z can
  never meet in 4D inside a Graph cell (rank DF = 3 makes Z a 1-manifold
  there). Case (a) is restricted to join transitions of a single
  component (valence-2 continuation vertices); EVERY planar crossing of
  distinct arcs is a DoublePoint (case b) with two separated preimages.
  This corrects the original problem statement's framing of case (a)
  and is a genuine sharpening delivered by the agent.
- **A3-2 (O3 narrows - the major simplification)**: Lemma A3.2.1 - at a
  regular point of Z (rank DF = 3, ker DF one-dimensional), a
  projection fold ((u',v') = 0 with tau in {s,t}) forces
  DQ(s',t') = 0 with (s',t') != 0, i.e. rank DQ < 2; conversely a
  Q-singular contact with rank DF = 3 lies in the one-dimensional kernel
  and is a fold. **For regular immersed patches, pi_A restricted to Z
  is an IMMERSION everywhere**: coordinate turning points (u' = 0,
  v' != 0) are EmbeddedArcs under a coordinate switch; CuspFold
  (ordinary A_2 cusp, certified via u''v''' - u'''v'' != 0) and
  RetraceFold (certified rational involution sigma with
  Q o sigma = Q) exist ONLY at Q-singular contacts. TT-6's fold
  machinery shrinks accordingly.
- **A3-3 (exact coincidence requires exact arithmetic)**:
  CoincidentOverlap is certified ONLY by an exact rational cofactor
  identity (g(u,v) = sum_k a_ik F_k in Q[u,v,s,t], after clearing
  denominators) - interval data of positive width cannot distinguish
  exact coincidence from near-coincidence (|c_1 - c_2| < 1e-100).
  UnresolvedOverlap is the sound fallback. In the coincident case the
  planar edge carries the ordered preimage branch list with per-branch
  transversality parity (the classification jump across the edge is
  sum epsilon_k).
- **A3-4 (editorial)**: the deliverable's embedded self-corrections are
  folded into clean lemma statements in the normative record; no
  mathematical content is lost.

### Consequences booked

- **TT-6's contract**: the projected-arrangement checker consumes the
  A3.1 four-case certificates, the A3.2 arc certificates, and the A3.3
  five-stage verification (atlas partition table + bijection, geometric
  disjointness + cyclic vertex order, DCEL permutations + C4/C5,
  sign-flip consistency, unresolved propagation). The restricted first
  theorem's 2D statement (one certified arc, two fragments, union
  recovers the face) is now stated in A3.3's terms and must hold on the
  real mono pair.
- **The hazard mapping**: A3.3's structural verification (vertices,
  corridors, Euler) is exactly GO-5's H-1/H-5 class - structural only,
  never promoted to certified incidence; the certified content rides
  the leaf-level Exclude/Graph/Join certificates.
- **The theoretical pipeline is now CLOSED for the critical path**: no
  further external propositions are required before construction -
  TT-5 (running) -> TT-6 (consumes this Addendum) -> construct.

### A3 Adjudication register

| Proposition | Disposition | Essential condition |
|---|---|---|
| A3.1 | Accepted (4-case refinement accepted) | the structural dichotomy: distinct-branch 4D meetings are impossible in Graph cells; DoublePoint via the 6D Krawczyk system |
| A3.2 | Accepted (Lemma A3.2.1 adopted) | immersion of pi_A on Z for regular patches; folds only at Q-singularities; exact-rational coincidence gate |
| A3.3 | Accepted | transfer holds under A3.1+A3.2 coverage; excised-unresolved accounting is sound and nonvacuous |
| Amendments A3-1..A3-4 | Binding as stated | recorded above |
