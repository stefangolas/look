# Problem Statement — When Does a Certified Curve Atlas on a Surface Pair Imply a Certified Arrangement on Each Face?

*A formal problem statement for offline proof development. Audience: a
mathematician or formalization agent with **no** knowledge of any
codebase. Everything needed is defined here. The deliverable is a set of
propositions (A3.1–A3.3 below), each with a statement, a proof, an
explicit list of the data its certificate must carry, and a paragraph
specifying what a mechanical checker would verify.*

---

## 1. The geometric setting

Let

\[
P : D_P \to \mathbb{R}^3, \qquad Q : D_Q \to \mathbb{R}^3
\]

be two compact parametric surface patches — tensor-product rational
Bézier or B-spline patches — with rectangular parameter domains
\(D_P \subset \mathbb{R}^2\) and \(D_Q \subset \mathbb{R}^2\). These are
the smooth curved pieces that bound two solid objects; a Boolean
operation on the objects (union, intersection, difference) requires
knowing exactly where the two boundaries meet.

The meeting locus is the zero set, in the four-dimensional product
domain \(D = D_P \times D_Q\), of

\[
F(u,v,s,t) \;=\; P(u,v) - Q(s,t) \;\in\; \mathbb{R}^3 :
\qquad Z \;=\; \{\, x \in D \;:\; F(x) = 0 \,\}.
\]

Three equations in four unknowns: **generically \(Z\) is a compact
one-dimensional set** — finitely many smooth curve arcs, closed loops,
and arcs that end on the boundary \(\partial D\). Degenerate
possibilities (tangential contact, coincident surface regions, isolated
points) exist; the machinery below treats them honestly by refusing to
classify rather than by guessing (see §2).

Each curve of \(Z\), projected to \(D_P\), cuts face \(P\)'s parameter
domain into regions; the same curve projected to \(D_Q\) cuts face
\(Q\). **The Boolean operation is, at its core, this pair of planar
subdivisions**: every point of \(D_P\) must be classifiable as "off the
cut", "on the cut", or "in a region the machinery explicitly declined
to classify", and the classification of two nearby points separated by
the cut must be *opposite* — that is what lets each fragment be assigned
to one solid or the other.

## 2. The assumed starting point: a certified atlas of \(Z\)

Assume the following has already been achieved for \(D\) (this is the
output of a subdivision-based certification process whose soundness is
not at issue here; the question is what can be built **on top of** it):

The domain \(D\) is covered by finitely many closed cells, and each cell
\(B\) carries exactly one of three certificates, each **machine-
checkable from finite data** (a checker — a small program doing only
arithmetic and comparisons, never search — can verify it):

1. **Exclude(B)**: a rigorous interval-arithmetic evaluation proves
   \(F \neq 0\) on all of \(B\). (For instance: a componentwise
   Bernstein range bound shows one coordinate of \(F\) is strictly
   positive or strictly negative on \(B\), with outward-rounded
   endpoints.) Conclusion: \(B \cap Z = \emptyset\).

2. **Graph(B)**: a rigorous certificate proves that \(B \cap Z\) is
   *exactly* one smooth curve segment — i.e. there is a continuation
   coordinate \(\tau\) on an interval and, for **every** value of
   \(\tau\) in that interval, exactly one solution of \(F=0\) in the
   box, depending smoothly on \(\tau\) (a uniform implicit-function /
   Krawczyk-style existence-and-uniqueness certificate, valid across
   the whole interval at once, not merely at sampled points).
   Conclusion: \(Z \cap B = \Gamma_B\), a single embedded arc.

3. **Unresolved(B)**: a closed box \(B\) is carried forward with no
   structural claim at all except its own enclosure. This is the honest
   failure class: the machinery asserts nothing about
   \(Z \cap B\) except \(Z \cap B \subseteq B\).

Additionally assume **join certificates** between adjacent Graph cells:
where two Graph cells overlap or touch, a certificate proves their arcs
agree on the overlap and compose into one continuous arc, with no
additional branch hidden in the join region. Where an arc of \(Z\)
reaches \(\partial D\), a certificate proves the arc terminates there
transversally and exactly once.

Call the resulting structure the **complete atlas** when **no
Unresolved cell remains**: then every point of \(Z\) lies in some Graph
cell, the Graph cells compose into whole curve components, and — this
is the part already proved and not in question here — *no component of
\(Z\) has been missed*, in the sense that any point of \(D\) where
\(F = 0\) is accounted for by the atlas.

## 3. The question: projection

The atlas lives in \(D \subset \mathbb{R}^4\). The face subdivision
lives in \(D_P \subset \mathbb{R}^2\), via the projection

\[
\pi_A : D \to \bar{D_P}, \qquad (u,v,s,t) \mapsto (u,v)
\]

(\(\pi_B\) is symmetric, projecting to \(D_Q\)). Project each certified
arc \(\Gamma_B\) through \(\pi_A\): the images are curved segments in
the plane. Taking all of them together suggests a planar arrangement of
\(D_P\): vertices where image arcs meet or end, edges along the images,
cells in between.

**The naive inference is false.** A complete atlas of \(Z\) in 4D does
**not** automatically give a correct, complete planar arrangement of
\(\pi_A(Z)\) in 2D, because the projection can create structure the 4D
atlas cannot see. Concretely, four failure modes:

- **(O1) Projection double points.** Two *distinct* points
  \(x_1 \neq x_2\), both on \(Z\), may project to the same planar
  point: \(\pi_A(x_1) = \pi_A(x_2)\). In the face domain the curve
  crosses *itself* — a genuine vertex of the 2D arrangement — yet in 4D
  nothing meets there. The atlas has no record of this vertex; it
  exists only in the projection. Conversely, an apparent crossing in
  the projection may be two curves passing at different "depths"
  (different \(s,t\)), which must **not** be treated as a meeting.

- **(O2) Overlapping images.** Two distinct 4D arcs may project onto
  the *same* planar arc (they differ only in their \(Q\)-side
  coordinates). The 2D image is a single curve, but a point of it
  corresponds to two different points of \(Z\) — and the two
  preimages carry different incidence information on face \(Q\).
  Classification along the image is then two-valued.

- **(O3) Folds.** At a point of a 4D arc, the differential of
  \(\pi_A\) restricted to the arc may drop rank: the projected image
  has a cusp or reverses direction even though the 4D curve is
  perfectly smooth. Near such a point the projection is not locally
  one-to-one, and the "arc between two vertices" picture breaks down.

- **(O4) Boundary tangency.** The projected image may touch
  \(\partial D_P\) tangentially, making the classification of points
  just inside versus just outside the face ambiguous in the projection
  even though the 4D data is perfectly regular.

The problem: **turn the complete atlas into a complete, correct planar
arrangement of \(\pi_A(Z)\) on \(D_P\), with certificates for every
structural decision the projection introduces.**

## 4. The propositions requested

Each proposition below asks for: a precise statement, a proof, the
**finite list of data fields its certificate carries** (you specify
them — the only requirement is that a checker can verify them by
arithmetic and comparisons alone, with outward-rounded or exact
rational evaluation, no search), and the failure mode that resolves to
the Unresolved class.

### A3.1 — The projection-crossing certificate

For each apparent crossing of projected image arcs in \(D_P\) (two
image arcs whose planar enclosures intersect), a certificate that
resolves it into exactly one of:

  (a) **a genuine meeting on face A**: there is a *single* 4D point
  \(x \in Z\) with \(\pi_A(x)\) equal to the crossing point, lying on
  both arcs — the curves truly intersect on this face, and the 2D
  vertex is a real vertex of \(Z\)'s projection;

  (b) **a projection double point**: there are two *distinct* certified
  4D points \(x_1 \neq x_2\), both on \(Z\), both projecting to the
  crossing point, on the two arcs respectively — the 2D vertex is a
  subdivision vertex of the *image*, the two incident image edges keep
  their separate preimage data, and the underlying 4D curves do not
  meet;

  (c) **Unresolved**: the crossing point's neighborhood is carried as
  an unresolved planar region with a certified enclosure.

Prove the certificate sound: (a) and (b) are mutually exclusive when
accepted, (a) implies the two arcs share the preimage point, (b)
implies they do not, and in both cases the incident image edges are
correctly attributed to their preimages. Pay attention to the
separation data: case (b) must prove the two preimages are distinct —
state what makes that proof rigorous (e.g. disjoint enclosures in the
\((s,t)\) coordinates, or a certified lower bound on their distance)
and what happens when that proof is unavailable.

### A3.2 — Embeddedness of image arcs, folds excepted

For each projected image arc: a certificate that the projection
\(\pi_A\), restricted to the underlying 4D arc segment, is **injective**
(so the image is a simple arc, and the planar arrangement along it is
faithful), **or** a certificate that the segment contains a *fold* — a
point where the projection degenerates — with the fold's local
structure certified (state what must be certified: e.g. that the fold
is an ordinary cusp of the image, that the arc retraces with a
valence-two structure, and how the image is subdivided at the fold), or
**Unresolved** for the segment.

The overlapping-image mode (O2) interacts here: two distinct 4D
segments whose images coincide are *not* injective-on-segment in any
pointwise sense, yet neither is a fold. State what certificate
distinguishes "two arcs genuinely mapping to the same image arc" from
"two arcs whose images merely come close", and what the planar
arrangement records in the genuine-overlap case (two coincident image
curves with separate preimage data — and what the classification of a
2D cell adjacent to the overlap consumes).

### A3.3 — The completeness transfer theorem

Assume every vertex carries an A3.1 certificate and every arc carries
an A3.2 certificate, and there are no Unresolved cells anywhere in the
atlas. Define the **projected arrangement** of \(D_P\): the planar
subdivision whose vertices are the certified meeting points (case a),
certified double points (case b), fold images, and the images of arc
endpoints on \(\partial D_P\); whose edges are the embedded image arcs
between them; whose faces are the connected components of the
complement.

Prove: this projected arrangement is **complete and correct** —
meaning, minimally:

  (i) every point of \(D_P\) is either off the image of \(Z\), on
  exactly one image arc, on a certified multiple image (with its
  preimage multiplicity recorded), or in a region declared Unresolved;

  (ii) the classification is *consistent with the atlas*: two nearby
  points in \(D_P\) separated by an image arc have preimages on
  opposite sides of the corresponding 4D curve — so that any
  inside/outside labeling inherited through the atlas flips exactly
  across the arc, and nowhere else;

  (iii) a combinatorial identity holds that a mechanical checker can
  verify on the finite data (state it: an Euler-type relation over the
  projected arrangement's vertices, edges, and faces, together with the
  atlas's arc composition, that closes if and only if the projected
  arrangement accounts for every arc of the atlas exactly once).

Also state precisely what breaks when an Unresolved cell *is* present:
which parts of (i)–(iii) survive, and what the honest accounting is
(every point of \(D_P\) is still either classified or inside a declared
unresolved planar region — the refusal propagates, nothing is guessed).

## 5. Ground rules

- Every bound is outward-rounded (interval endpoints rounded away from
  the region being enclosed) or exact rational; name the rounding at
  each step. A "certificate" whose verification relies on an
  unrounded floating-point comparison is not acceptable.
- Certificates are finite and machine-checkable: verification is
  arithmetic and comparisons only. Search may be used to *find* a
  certificate; it never appears in the verification.
- Certificates may be **conditional**: if termination of the search
  that finds them requires a hypothesis (e.g. a positive separation
  margin), state the hypothesis and prove termination under it.
- The honest unresolved class is always available and always sound;
  the propositions' job is the sound decision procedure and the
  accounting, not the elimination of failures.
- Do not assume any data beyond what §2 defines. If a proposition
  needs an additional field in the atlas's certificates, say so
  explicitly and prove the atlas can carry it (i.e. the field is
  computable from the same interval machinery).

## 6. Deliverable

Propositions A3.1, A3.2, A3.3 — each with statement, proof, certificate
field list, and the checker specification — sufficient for an
implementation to verify, on finite data, that a projected face
arrangement is a complete and correct image of a complete 4D atlas.
