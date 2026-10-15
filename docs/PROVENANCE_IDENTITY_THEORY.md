# Provenance Identity for the Certified Admission Funnel — Formal Theory Proposal

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Author: orchestrator, 2026-09-26. Status: PROPOSAL for packet LP-PROV-1
(owner review before authoring). Motivation: the cross-patch component-merging
certificate (Theorem 2, second certificate, of
`CONTACT_ATLAS_ADMISSION_THEORY.md`) is unimplementable because the funnel's
patch rows carry no identity. This document states the full solver-pipeline
context, the formal identity requirements, the level structure, and the
theorems a landing must prove.

---

## §1. The solver pipeline, end to end — where identity is created and lost

The certified Boolean pipeline for a tree `T` of boolean ops over operands
(solids) runs:

```
T (boolean tree; leaves = PartSpec/SolidSpec carriers)
  │  fold_operands: T → [Operand]                      (identity EXISTS here,
  │                                                     as tree position)
  ▼
Extraction  Operand → patch rows (control nets)
  │   boxes:       placed_box_patches → boolean_quad_patch rows
  │   spline lofts: SplineLoftBoundary (N-station sections, planar caps,
  │                 shared-breakpoint u-unification of the side loops)
  │   rotational:   rational carriers (cylinder/cone/sphere/revolve)
  ▼
Funnel patch rows:  Vec<VolumeRow>  — bare geometry (control nets),
  │                  NO operand tag, NO face reference, NO edge list
  ▼
Admission funnel (per pair/per patch):
  cover (per-patch, parallel, PAR-1) →
  per-pair gate (parallel, E5): Empty / RegularArc / Exceptional →
  membership witnesses (per patch task, serial) →
  cell flux brackets (per patch task, serial) →
  aggregation (E.2 exact accumulation)
```

**The identity loss.** `fold_operands` knows which tree leaf each operand is;
the extraction knows the internal structure of each operand (a loft knows its
stations, caps, and seam breakpoints; a box knows its six faces). But the
patch rows handed to the funnel are *anonymous geometry*: `Vec<VolumeRow>`
with no back-reference. Two facts follow:

1. The region-witness partition (A2, `clear_region_components`) can only
   merge cells **within one patch row, at the same dyadic depth** — the
   measured `witness_calls_total = 8,678` against a true per-operand region
   count orders of magnitude smaller.
2. Cross-patch merging — Theorem 2's second certificate — is not even
   *expressible*: there is no data from which "patches i and j are two faces
   of the same solid sharing B-rep edge E" could be computed, and without it
   any merge decision would be a guess across the contact set, where
   membership is allowed to flip.

## §2. The formal object: provenance-carrying patch rows

**Definition (provenance record).** A provenance record for a funnel patch
row is

    id = (op: OperandId, f: FaceIndex, E: List<EdgeRef>)

where `op` identifies the source operand (tree leaf), `f` the source face of
that operand's boundary, and `E` the face's boundary edges with their
parameter images. The record is *data* — it is carried, transformed by
affine placement exactly as the geometry is (placement = translate ∘ rotate ∘
mirror is recorded, never re-derived), and it is a pure function of the tree.

**Definition (identity levels).**

- **L1 (operand tag):** `op` only. Partitions the row set into per-operand
  groups. Enables: the soundness screen (merging is *only ever considered
  within* one operand — cross-operand contact is where membership flips);
  per-operand caches and per-operand region union-finds (A2's compound-operand
  scope boundary closes here).
- **L2 (face identity):** `(op, f)`. Enables: per-face dedup and cache keys;
  the merge candidate set restricted to *distinct faces of the same operand*.
- **L3 (edge correspondence):** for two faces i, j of one operand sharing
  boundary edge E, the parameter maps `φ_i: E → D_i`, `φ_j: E → D_j` plus a
  certificate that the two images agree (same 3D curve, compatible
  parameterization — for lofts, the landed shared-breakpoint u-unification is
  exactly this certificate for the side seams; for boxes it is finite
  combinatorics). Enables: the Theorem-2 merge certificate.

**Substrate note (from the 2026-09-26 audit).** L3 does not require threading
global `EntityId`s from `truck-topology`: the extraction layer *already
computes the seam structure per operand* (loft u-unification; box face
patterns). The proposal is therefore **extraction-time identity**: each
extraction emits its rows with `(op, f, E)` filled from its own already-known
structure. Global entity threading remains possible later (L3 records are
forward-compatible with it) but is not required by any current consumer.

## §3. The merge certificate, formally

**Setting.** Operand α is a closed regular solid (standing assumption S1 of
the witness-reduction theory: its boundary ∂B_α is the union of its face
patches, consistently oriented, with interior/exterior well defined). Patch
rows i, j ∈ α with parameter domains D_i, D_j. The funnel has certified,
per-cell: cell K ⊆ D_i clear (p_i(K) ∩ ∂B = ∅), cell K′ ⊆ D_j clear.

**Definition (edge-adjacency of cells).** Cells K, K′ are *edge-adjacent*
iff there exists a B-rep edge E of operand α shared by faces i, j, with
certified correspondence (L3), such that K contains a boundary segment
τ ⊆ D_i with φ_i(τ) of positive length, K′ contains τ′ ⊆ D_j with
φ_j(τ′) ∩ φ_i(τ) ≠ ∅ — and the shared segment is certified disjoint from the
contact set Γ (it is an *interior seam* of ∂B_α, not a place where another
operand's surface crosses).

**Theorem A (merge soundness).** If K and K′ are clear and edge-adjacent,
then membership `m_B ∘ p` is constant on K ∪ K′.

*Proof sketch (to be completed in the landing).* The union K ∪ K′ is
connected (the seam segment connects them — this is why corner-touches do not
qualify: a shared *corner* does not connect). The seam segment lies in
∂B_α ∩ ∂B_α — the boundary of the SAME operand meeting itself along a
certified edge — but K ∪ K′ must avoid ∂B of the FULL solid B, i.e. the seam
must not lie on any other operand's surface: hence the disjoint-from-Γ
requirement, which is where cross-operand contact is excluded. On
K ∪ K′ ∖ (seam) the map is continuous into ℝ³ ∖ ∂B (S1), which is the
disjoint union of interior/exterior (S1); the seam segment is removable
because crossing ∂B_α along an interior seam enters the same side (consistent
orientation S2: the two faces' normals oppose across the seam, so the local
side — in the sense of Theorem 13's signed crossing — is preserved). Hence
the membership value on K equals that on K′ via the same connectedness
argument as Theorem 11. ∎ (full proof in-packet)

**Theorem B (corner soundness).** Corner-only touches (shared vertex, or
boundary contact of zero length) are NOT edge-adjacency, and merging under
them is unsound: a contact curve may pass through the corner, flipping
membership between the two cells while both remain individually clear.
Fixture-mandated (the A2 packet's soundness fixture generalizes).

**Theorem C (partition completeness, per operand).** Under (H1) no
exceptional boxes on α's pairs, (H2) transversal contacts only, the partition
of α's clear cells generated by {same-patch dyadic adjacency} ∪ {edge
adjacency (Theorem A)} equals the true per-operand region partition
Π*_α = components of (∪D_i) ∖ Γ_α restricted to the clear set. *Proof
strategy:* the certificate set is complete iff every boundary shared between
two clear regions of α is a certified edge with correspondence — true for
manifold extractions where every face-pair seam is an extraction-computed
edge (loft: side seams + cap junctions; box: the 12 edges). What must be
assumed or proved per carrier: the extraction emits ALL seams (completeness
of the edge list) — stated as an extraction contract, fixture-tested per
carrier.

**Theorem D (cost).** Computing edge-adjacency for all cell pairs across one
seam costs O(#cells on the seam) with the correspondence precomputed once per
edge (L3 data, extraction-time). Total certificate cost = O(total seam cells)
= O(boundary cells) — asymptotically negligible against the witness count it
removes (each merge saves one Θ(m) witness).

**Theorem E (determinism).** Merging is a union-find over cells in canonical
order ((patch index, dyadic address), Lemma 2.2/4.3 discipline); the
provenance records are pure functions of the tree; edge lists are emitted in
a canonical (extraction-documented) order. Bit-identity across runs and
thread counts follows unchanged.

## §4. What each level buys — the design choice

| Level | Enables | Packet | Cost |
|---|---|---|---|
| L1 operand tag | soundness screen; per-operand caches; A2's compound-operand boundary closes | LP-PROV-1 (part 1) | small — one field through extraction |
| L2 face identity | per-face cache keys; merge candidate restriction | LP-PROV-1 (part 2) | small — extraction emits its own face index |
| L3 edge correspondence | the merge certificate itself | LP-PROV-1 for boxes+lofts (structure already computed at extraction); per-carrier thereafter | the real content — but extraction-time, not topology-threading |

**Recommendation:** L1+L2+L3-for-box-and-loft in LP-PROV-1 (they share the
same plumbing; the box and loft extractions already hold the data), rotational
carriers as they are touched. This makes COMPOSE-2 (cross-patch merging)
implementable immediately for the corpus's dominant carrier classes.

## §5. Soundness invariants (normative for the landing)

1. **Cross-operand never merges.** Enforced by L1 at the data level — the
   merge candidate predicate requires `op_i = op_j` before any geometry is
   consulted. (Coincident-support operands — same surface, opposite roles —
   are the documented exception class; they route to the coincident-support
   machinery, NOT to merging.)
2. **The seam must be certified contact-free.** An edge-adjacency merge whose
   shared segment is not certified disjoint from Γ is refused (falls back to
   two components). Degraded-but-sound, same posture as A2's cross-depth
   non-matching.
3. **Placement equivariance.** Identity records transform with the placement;
   merging decisions are invariant under translate/rotate/mirror (mirror
   flips orientation signs, never adjacency).
4. **No hidden decisions.** All merge predicates are certified (edge list
   membership = exact data; seam contact-freedom = certified exclusion;
   positive-length = dyadic exactness). The no-hidden-decision lemma's
   branch vocabulary applies unchanged.

## §6. Fixtures (mandated, per carrier)

1. Box: three faces around one corner — the two sharing an edge merge; the
   corner-touch pair does not (Theorem B).
2. Loft with caps: side-seam merging across the u-unified seam; cap-to-side
   junction merging; a split seam (breakpoint) does not falsely merge.
3. Two operands touching along a face — no merge (invariant 1), even when
   geometrically coincident.
4. Witness-count identity: the merged partition's witness count equals the
   component count of the theoretical Π*_α on the synthetic fixture.
5. Determinism: 3 runs bitwise (Theorem E).

## §7. Falsifiers

- `witness_calls_total` on the synthetic multi-face fixtures drops to the
  theoretical component count.
- The merge-certificate cost (Theorem D) is O(boundary cells) — measured.
- No landed golden changes: the funnel's certified outputs are identical
  wherever both the merged and unmerged paths complete (Theorem 19 posture).

## §8. Open questions for owner review

1. **Level scope:** agree L1+L2+L3(box, loft) in LP-PROV-1, rotational
   carriers deferred?
2. **Extraction-time vs topology-threaded identity:** the proposal is
   extraction-time (records are forward-compatible with later EntityId
   threading). Objection would be duplicated truth — the edge list exists in
   both the topology layer and the extraction; the mitigation is that the
   extraction IS the certified per-carrier authority (topology edges are
   un-parameterized there).
3. **Coincident-support operands:** confirmed out of scope for merging
   (routed to the coincident-support machinery) — confirm.
4. **Cap edges of open shells:** lofts with `caps: None` have boundary edges
   that are NOT interior seams — merging across them would be unsound (they
   are true boundary of the operand). The extraction contract must mark
   shell-openness; confirm the S1 standing assumption (closed regular solid)
   is enforced at admission before any merge path is reachable.

---

# Addendum: owner rulings (2026-09-27, normative — these resolve §8)

## R1. Level scope — agreed, with an L3 schema requirement

L1+L2+L3 for box and loft now; rotational carriers deferred. BUT the L3
edge record must be defined NOW so it can express a **self-seam**: a face
adjacent to itself across a periodic parameter line, with BOTH parameter
images on the same face. Record shape: `(op, f, E, φ_a, φ_b)` where φ_a and
φ_b may live in the SAME face's domain — the `(i, j)` two-distinct-faces
shape is a special case. Full revolves emit no caps, and their witness
fragmentation comes from exactly that periodic seam. If the record cannot
represent it, deferring rotational becomes a schema migration later instead
of an extraction-only addition.

## R2. Extraction-time identity — agreed, with two obligations

The duplicated-seam-truth objection is answered by CONSTRUCTION: the
provenance record is a *projection of the seam output the extraction already
computes* — one computation, two consumers, never a second derivation.
Forward compatibility is a checkable consistency obligation: when topology
identity is threaded, each L3 edge must map to exactly ONE topological edge;
a mismatch is a HARD FAULT, not a reconciliation.

Vocabulary obligation: the importer already carries
`SourceEntityId`/`SourceFaceId`/`SourceEdgeId`/`CurveOccurrenceProvenance`
(truck-base/src/evidence.rs; consumed by the SSI trace machinery and
face_consumption.rs). LP-PROV-1 must either EXTEND that vocabulary or state
explicitly why construction provenance is a separate type. Two unrelated
provenance vocabularies in one kernel is the duplication to avoid.

## R3. Coincident support — confirmed out of merge scope, two clarifications

1. A result face formed by coincident-support union is legitimately ONE face,
   but it comes out of that machinery already whole. The merge path never
   produces it. The spec says so explicitly, so "cross-operand never merges"
   is not misread as contradicting it.
2. **Coincident support WITHIN one operand (same L1 tag) is NOT excluded by
   L1.** It has to be excluded — or certified — by the contact-free seam
   certificate. Theorem A's proof covers this case explicitly: the seam's
   contact-freedom certificate is what distinguishes an interior self-seam
   from a degenerate coincident region; L1 alone never does.

## R4. Open shells — confirmed, enforced TWICE

1. **Admission (structural):** S1 becomes a type-level invariant — the merge
   entry point accepts only an admitted closed-regular-solid type, so an
   open shell cannot reach the merge path at all (the stack's Rust-type
   convention for invariants).
2. **Certificate (local):** two-sided incidence precondition — a seam must
   have exactly two incident patches of the same L2 face (a self-seam counts
   its face twice). An open-shell boundary edge has one, so it fails
   locally even if admission were bypassed.

## R5. §3 completeness addition — the corpus fragmentation check

The "extraction emits all seams" contract is the likeliest thing to rot
silently. Paired obligation: a corpus check counts per-operand witness
fragments before and after merging, and FLAGS any operand whose post-merge
count exceeds its face count. Contract violations become visible
fragmentation instead of quiet under-merging.

With R1–R5, LP-PROV-1 is authorized to author.
