# Trace-topology formalization notes — three assignments for the external theory agent

*Issued 2026-10-22 per `docs/TRACE_TOPOLOGY_BUILD_SPEC.md` TT-0. Each is a
half-page proposition over the adjudicated theory
(`docs/TRACE_TOPOLOGY_THEORY.md`); none is open research. Each names the
tranche it gates.*

---

## F1 — The separator certificate's constructible family (gates TT-3)

Theory §4 certifies two trace graphs `φ₁, φ₂` over `U` as **distinct** by a
separating graph `m` with `φ₁(u) < m(u) < φ₂(u)` for all `u ∈ U`, "via
scalar sign tests and exhaustive root counts." The theory does not fix the
family from which `m` is drawn, and a single affine `m` need not exist
between curved graphs.

**Deliver.** A concrete certificate schema: (i) the constructible family
(expected: piecewise-affine over a certified refinement of `U`, with each
piece's two sign inequalities certified by Bernstein range enclosure of
the difference over the piece); (ii) the soundness proposition — if the
checker accepts, the two zero sets are disjoint on `U`; (iii) the
completeness proposition — whenever the two graphs are separated by a
positive margin (stated precisely: what margin, measured how), the search
for `m` terminates; (iv) the checker's field list. State the margin
condition honestly: separation certification is only claimed for branches
with a certified positive gap; the touching case routes to the junction
certificates (§9), never to a failed separator search presented as
distinctness.

## F2 — The projection-fold (`TraceFold`) certificate (gates the fold vertex class; theory §8, Amendment 3)

Theory §8 names the projection fold a first-class event; §9's singular-
zero machinery (the ∇G = 0 case) covers its mathematics; the concrete
certificate is not instantiated.

**Deliver.** For a face trace given as the projection of a certified 3D
curve branch (regular in space, its tangent turning parallel to a
parameter fiber): (i) the isolation certificate for the fold point in the
face's parameter domain (a 2D singular zero of the projection's defining
equation — the §7 Morse-type analysis with the Hessian signature table
adapted to the fold: cusp vs turning point); (ii) the local branch count
and cyclic half-edge order on each side (the two incoming/outgoing arcs
continue through the fold — the arrangement must not treat the fold as an
endpoint); (iii) the checker's fields; (iv) the census counter semantics
(`N_P`) as a proof obligation, not a counter.

## F3 — The multi-pair composition lemma (gates TT-2's coverage audit)

The theory is stated per pair; a face's trace set is the union over the
pairs (face × every other leaf's faces) that the conservative broadphase
admits, and arcs from *different* pairs cross each other on the face.

**Deliver.** The explicit lemma: (i) per-pair completeness (Part A) +
the broadphase's conservative admissibility ⇒ every point of the face's
full trace `Γ = ∪_j π_j(Z_j)` is covered by the union of the per-pair
certified atlases and typed-U regions; (ii) the arrangement hypotheses of
Theorem B hold for the union atlas (the §9 vertex machinery covers
cross-pair arc intersections — state what the cross-pair case requires
beyond the same-pair case: the two defining scalars come from different
other-patches, and their transversality at the crossing is an additional
hypothesis to carry); (iii) what the checker must verify per face to cite
the lemma. Half a page; the coverage audit cites it by name.

---

**Submission format.** Each note as a self-contained proposition with
proof, in the theory doc's notation, as a numbered section to append
(TT-0/F1, F2, F3). Flag anything where the theory doc's existing text must
be amended rather than extended — amendments route back through the
adjudication, never in silently.
