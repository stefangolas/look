# TT-3 Problem Statement — Separator and Join Certificates for Certified Trace Arrangements

*Formal problem statement for offline proof development. Audience: an
external formalization agent with no knowledge of this codebase. The
deliverable is a set of half-page propositions (T3.1–T3.4 below) in the
style of the accepted TT-0 notes, which will be adjudicated into
docs/TRACE_TOPOLOGY_THEORY.md as the TT-3 Addendum.*

---

## 0. Setting (self-contained)

**The geometric problem.** Two compact regular surfaces
\(P, Q \subset \mathbb{R}^3\), each a union of tensor-product rational
Bézier/B-spline patches \(P(u,v)\) (parameters in a rectangular domain
\(D_P\)) and \(Q(s,t)\) (domain \(D_Q\)). The intersection locus is the
zero set in \(D = D_P \times D_Q \subset \mathbb{R}^4\) of

\[
F(u,v,s,t) \;=\; P(u,v) - Q(s,t) \;\in\; \mathbb{R}^3,
\]

three equations in four unknowns: generically a compact 1-dimensional
manifold (finitely many closed curve components and arcs ending on
\(\partial D\)). The Boolean operation on the two solids requires, per
crossed face, a **certified arrangement** of this curve set: the face
domain subdivided into cells whose inside/outside classification is
proved, with the trace curves as certified cell boundaries.

**The certified machinery in place** (all with machine-checkable
certificates, directed outward rounding throughout):

- **Exclusion leaves**: a box \(B \subset D\) on which a Bernstein
  convex-hull range bound or an interval Krawczyk operator proves
  \(F \neq 0\) on \(B\). Sound by construction.
- **Certified trace chains**: finitely many boxes \(B_1, \ldots, B_k\),
  each carrying a Krawczyk uniqueness witness (exactly one solution
  branch point inside, in a stated fixed-parameter slicing), consecutive
  boxes linked by overlapping guard boxes (adjacency in all four
  parameters). Empirically ~10^4 accepted boxes chain into ~10^3 maximal
  chains on a production pair. The chains are *isolated-branch samples*
  — the acceptance test verifies roots; it does not exhaust the domain.
- **Endpoint footprints**: each chain end projects to a sound enclosure
  in the owning face's 2D domain, classified interior / boundary-adjacent.

**The gap.** Nothing yet certifies the *complement*: the open regions of
\(D\) between the chains. Completeness — "no intersection curve is
missed" — requires exactly that every point of \(D\) outside the accepted
chain boxes lies in an exclusion leaf or a separator-certified region.

## 1. The accepted 1D separator (the base you build on)

Proposition F1 (already adjudicated into the theory document) handles the
1D slice case. Restated: for two continuous, individually certified
single-valued trace graphs \(\phi_1, \phi_2 : U \to \mathbb{R}\) over a
compact interval \(U\), with oriented gap
\(\delta = \inf_U (\phi_2 - \phi_1)\), a **GraphSeparator certificate** is
a finite conforming rational partition \(a = u_0 < \cdots < u_n = b\) with
rational ordinates \(m_0, \ldots, m_n\), defining a piecewise-affine
\(m(u)\), such that on every piece \(U_i\) the checker verifies

\[
\operatorname{Bern}_{U_i}(m - \phi_1) > 0, \qquad
\operatorname{Bern}_{U_i}(\phi_2 - m) > 0,
\]

i.e. the outward-rounded lower endpoint of the Bernstein range enclosure
of the difference is strictly positive (with certified positive
denominators for rational graph expressions). F1's soundness theorem: the
checker's acceptance proves \(\phi_1 < m < \phi_2\) on all of \(U\), hence
the two graphs never meet on \(U\). F1's conditional completeness: if
\(\delta > 0\) and the graphs have computable uniform-continuity moduli
with convergent certified enclosures, a fair search terminates with an
accepted separator. For \(\delta = 0\) F1 makes **no** claim.

F1 also names its checker fields: graph IDs and carrier hashes; common
domain; orientation; partition endpoints; rational ordinates;
per-piece denominator-positivity witnesses; Bernstein coefficients or
recomputable subdivision witnesses; directed-rounding metadata; positive
lower bounds; shared-endpoint consistency.

## 2. What TT-3 must add — the four open propositions

The arrangement needs F1's guarantee **between chains of the 4D system**,
composed across the face graph. Four propositions, each a half-page
statement + proof, in F1's style:

**T3.1 — From 1D separators to 4D excluded regions (the composition
theorem).** The excluded regions of \(D\) are not slabs between two
graphs over a common interval; they are 2- and 3-dimensional open sets
bounded by chain tubular neighborhoods and domain faces. Prove a
composition scheme by which 1D F1 separators certify such regions. Two
candidate shapes (argue for one, or a third):

  (a) **Foliation**: cover the excluded region by a finite family of
  slices (e.g. along one parameter axis), each slice a 1D graph-separation
  situation to which F1 applies, with a *slice-cover certificate* proving
  every point of the region lies on a slice and every slice's certificate
  hypotheses (single-valuedness of the bounding graphs on that slice,
  common domain, orientation) hold. The proof must handle slice-boundary
  measurability and the rank structure of \(F\) (3 equations, 4 unknowns —
  where the implicit-function hypotheses break down, e.g. near
  vertical tangency of a bounding graph, the slice must be re-oriented or
  the region re-foliated; say how the certificate encodes the foliation's
  finite case split).

  (b) **Direct multi-D separator**: a piecewise-affine (per-simplex or
  per-box) separator hypersurface in \(D\) with per-piece Bernstein
  positivity of a scalar witness \(w\) such that \(F\) cannot vanish
  where \(w > 0\) — state the exact relation between \(w\) and \(F\)
  (e.g. \(w\) bounds a component of \(F\) away from zero on the piece)
  and prove soundness under directed rounding.

In both cases: state the certificate's finite field list (what the
machine checker consumes, per piece: vertices, ordinates/coefficients,
denominator witnesses, rounding metadata) and prove that the listed
checks imply root-freeness of the certified region.

**T3.2 — Join certificates (chain ends compose).** Two adjacent chains
(a common end region: chain \(A\)'s last box and chain \(B\)'s first box
overlap, or a chain ends at \(\partial D\)) must be certified to join
*exactly* — the union of the two chains and the join region contains no
additional branch, and the combined object is a single curve component
(or an arc terminating on \(\partial D\)). Formalize the join certificate
over the overlap region: what finite data (the two end boxes, the guard
overlaps, an F1-type separator for the "beyond the join" direction, and a
multiplicity/branch-count witness) prove that the local solution set in
the join region is a single arc connecting the two chains (or terminating
at the boundary), with no bifurcation. The theory's §9 (vertex
certification) and §13 (two-sided SSI consistency) are the banked context
to build on; cite rather than reprove what they already establish.

**T3.3 — Certified margin acquisition (no circularity).** F1's
termination is conditional on \(\delta > 0\); its checker consumes
"positive lower bounds". Who computes the bound, and what certifies it?
Prove that the margin lower bound can itself be a certified enclosure —
e.g. a Bernstein range bound of \(\phi_2 - \phi_1\) over each piece,
outward-rounded — so the search's acceptance test never trusts an
uncertified floating-point margin, and show the resulting search (fair
enumeration over dyadic partitions + rational ordinates) retains F1's
conditional termination. If a genuine circularity exists (the margin
witness requires the very separation it certifies), state it and give the
weakest additional hypothesis that breaks it.

**T3.4 — The zero-margin boundary (decision, not limbo).** When
\(\delta = 0\) — or the search fails to terminate within its budget — the
region must resolve to either (i) a certified **junction**: an isolated
branch point/vertex with its own certificate (state its fields: enclosure,
multiplicity witness, link to the incident chains), or (ii) a **typed
unresolved region** with a certified enclosure that downstream stages
treat as an honest refusal. Formalize the decision procedure: the exact
testable criterion separating (i) from (ii), and prove both branches
sound (a junction certificate is never accepted for a non-isolated point;
an unresolved region's enclosure always contains whatever it declined to
classify).

## 3. Ground rules

- Every bound is outward-rounded; name the rounding at each step. No
  step may trust an uncertified floating-point comparison.
- Certificates are finite and machine-checkable: the checker does
  arithmetic and comparisons, never search. Search lives in the driver,
  whose termination may be conditional (and must say on what).
- Coordinate-dependence is acceptable if declared (F1's margin is
  coordinate-dependent and says so); silently basis-dependent claims are
  not.
- Rational arithmetic is available (exact rational Bernstein evaluation
  exists in the codebase's theory context); where you use it, state which
  quantities are rational and which are interval.
- For \(\delta = 0\) and non-transversal contact, the answer may be
  "typed unresolved" — the theory's §7 assigns exceptional zero sets to a
  separate tranche. T3.4 only needs the sound decision procedure, not the
  exceptional-case certificates.

## 4. Deliverable and adjudication

Four propositions (T3.1–T3.4), each: statement, proof, certificate field
list, and an explicit "what the checker verifies" paragraph. They will be
adjudicated against the banked theory (its §5 partition identity, §8 trace
completeness, §9 vertex certification, §11 arrangement theorem) and, if
accepted, applied to docs/TRACE_TOPOLOGY_THEORY.md as the TT-3 Addendum
with any binding amendments marked. TT-3's implementation packet then
implements exactly the accepted checker fields — the propositions gate
the code, not the reverse.
