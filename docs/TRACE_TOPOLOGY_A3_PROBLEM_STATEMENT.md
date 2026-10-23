# A3 Problem Statement — From Complete 4D Trace Atlas to Complete 2D Face Arrangement

*Formal problem statement for offline proof development (amendment A3 of
the TT-3 Addendum; blocks TT-6's face-level claims). Audience: an
external formalization agent. Deliverable: half-page propositions
A3.1–A3.3 in the TT-0 style, to be adjudicated into
docs/TRACE_TOPOLOGY_THEORY.md as the A3 Addendum.*

---

## 0. Setting

By the TT-3 machinery, the pair domain \(D = D_P \times D_Q\) carries a
finite closed-cell partition whose leaves are exactly of three kinds
(A2): **Exclude** (certified \(F \neq 0\)), **Graph** (certified
\(Z \cap B = \Gamma_B\): the entire local zero set, a regular embedded
curve segment), and **TypedU** (certified enclosure, no structural
claim). Where no TypedU leaf exists, the 4D zero set
\(Z = \{F = 0\}\) is *completely covered*: every point of \(Z\) lies in
some Graph leaf, and the joins certify that the Graph leaves compose
into whole curve components (T3.2). Call this the **complete 4D trace
atlas**.

The Boolean operation, however, consumes **face arrangements**: for each
face of operand \(P\), its parameter domain \(D_P\) subdivided by the
projection of \(Z\) into cells that classify inside/outside. The bridge
is the projection

\[
\pi_A : D \to \bar{D_P}, \qquad (u,v,s,t) \mapsto (u,v)
\]

(and \(\pi_B\) symmetrically). The question A3 must answer:

\[
\boxed{\text{complete 4D atlas} \;\Rightarrow\; \text{complete 2D face
arrangement under } \pi_A \text{?}}
\]

As the Addendum's A3 records: **not automatically.** Four obstructions,
each a place where the projection introduces structure the 4D atlas
does not see:

1. **Projection crossings** (double points): two distinct 4D points
   \(x_1 \neq x_2\), both on \(Z\), with \(\pi_A(x_1) = \pi_A(x_2)\) —
   the trace crosses *itself in the face domain* without any 4D
   intersection. The 2D arrangement must subdivide there; the 4D atlas
   has no vertex.
2. **Overlapping images**: two distinct curve branches project to the
   same 2D arc (the branches are separated only in the \((s,t)\)
   coordinates). The 2D image is one curve; the classification along it
   is two-valued (each 4D branch carries its own two-sided face
   incidence on the OTHER operand).
3. **Folds**: a regular 4D curve point where \(\pi_A\) is singular
   (\(d\pi_A\) drops rank along the curve) — the projected image has a
   cusp or retracing. F2's narrowing applies: full-projection folds
   signal a SINGULAR chart; scalar folds are certified events.
4. **Boundary tangency**: the projected image tangent to
   \(\partial D_P\) — near-boundary incidence classification (which
   side) degrades exactly where the arrangement is cut.

## 1. The propositions requested

**A3.1 — The projection-crossing certificate.** For each apparent
crossing of projected trace images in \(D_P\): a finite, machine-
checkable certificate that either (a) identifies a single 4D preimage
(the curves genuinely meet ON face A — the 2D vertex is real), or (b)
certifies two distinct 4D preimages (a projection double point — the 2D
vertex is a subdivision vertex with two preimages, and the two incident
image branches carry their separate \((s,t)\) data), or (c) resolves to
TypedU. State the certificate fields (enclosures of both preimages, the
separation witness in the excluded coordinates, recomputation data) and
prove soundness. The checker must distinguish case (a) from (b) from
certified data alone — this is the "genuine incidence vs two separate
4D points with the same face projection" distinction A3 demands.

**A3.2 — Injectivity on segments, folds excepted.** For each projected
image arc between 2D vertices: a certificate that \(\pi_A\) restricted
to the underlying 4D curve segment is injective (the image arc is
embedded), OR a certified scalar fold event per F2 (valence two,
antipodal rays, continuation permutation) at a certified fold point, OR
TypedU. Overlapping-image configurations (obstruction 2) must be
detected and resolved: two 4D segments with identical image arcs are
NOT injective-on-segment — state what certificate distinguishes a
genuine overlap from near-overlap, and what the 2D arrangement records
in the overlap case (two coincident image curves with separate
incidence data — how the cell classification consumes both).

**A3.3 — The completeness transfer theorem.** Under A3.1 + A3.2
certificates on every vertex and arc (and no TypedU residue), prove:
the 2D subdivision of \(D_P\) by the projected, certified arrangement —
vertices at real-meeting points, certified double points, fold
projections, and boundary incidences; arcs as the embedded images — is
a **complete face arrangement**: every point of \(D_P\) is classified
as off-trace, on exactly one image arc, on a certified multiple image,
or in a TypedU region, consistently with the 4D atlas (i.e. the 2D
classification, lifted through the certified preimage data, agrees with
the 4D classification of \(Z\)). State the exact consistency relation
between the 2D cell signatures and the two-sided incidence data the 4D
atlas carries (theory §13), and the Euler-type identity the composed
checker verifies.

## 2. Ground rules

- Same as TT-3: outward rounding everywhere; certificates finite and
  machine-checkable; search lives in the driver; coordinate-dependence
  declared. The 4D atlas data available to the certificates: GraphCell
  enclosures and witnesses, join certificates, the partition cover —
  cite fields from the TT-3 Addendum's certificate tables; do not invent
  data production does not carry.
- TypedU is always an acceptable leaf — A3's job is the sound decision
  procedure and the accounting, not the elimination of TypedU.
- Where an obstruction interacts with the banked theory (§9 vertex
  certification, §10 boundary incidence, §13 two-sided consistency, F2),
  cite and build; do not reprove.

## 3. Deliverable and adjudication

Three propositions (A3.1–A3.3), each with statement, proof, certificate
field list, and the "what the checker verifies" paragraph; adjudicated
into the theory doc as the A3 Addendum. TT-6's face-level claims gate on
A3.1+A3.2 landing; the restricted first theorem's 2D statement (one
certified arc, two fragments, union recovers the face) is restated in
A3.3's terms and must hold on the real mono pair.
