# WORK PACKET TT-6 — the vertical slice into R3: the certified planar face arrangement (A3.3 transfer, restricted first theorem)

Status: **READY** (authored 2026-10-25, main session). Governing:
docs/TRACE_TOPOLOGY_THEORY.md — the TT-3 Addendum (GraphCell composition,
join certificates, A1-A5), the A3 Addendum §20 (A3.1 projection-crossing
certificates, A3.2 immersion/injectivity + scalar folds, A3.3 the
five-stage transfer checker — BINDING), GO-5 §19 hazards, the landed
TT-3/TT-4/TT-5 types (CertifiedTraceChain, GraphCell, PartitionWitness,
NonzeroWitness, CompletenessCertificate). Base: current
integration/kernel-bg.

```yaml
id: TT-6
class: design
crates: [truck-shapeops, truck123d]
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/arrangement.rs
  - vendor/truck/truck-shapeops/src/boolean/face_arrangement.rs
  - vendor/truck/truck-shapeops/src/boolean/cert_check.rs
  - vendor/truck/truck-shapeops/src/lib.rs
  - truck123d/src/realize/leaf/loft.rs
links: [R2-contact, R3-split]
target_level: 3
island: true
```

`face_arrangement.rs` is a NEW module; the lib.rs change is its
`pub mod` line only. **H-1 (house rule): the new module carries
`#![deny(clippy::unwrap_used)]` — new vendor modules carry the deny
attributes; this burned GATE-1 round trips in CRATE/FREEZE.** The
loft.rs addition is the real-face test (the
census test's home module). **Vendor edits beyond these five files are
a rejection.**

## Claim (in gap units)

TT-5 measured the frontier: on the smallest real pair the partition is
sound but the planar picture did not exist — the chain-derived
arrangement refused TangentCrossing and no face-level claim was
licensed. The A3 Addendum closed the theory: the transfer theorem
(A3.3) turns a complete-or-excised 4D cover + A3.1/A3.2 certificates
into a complete, correct, mechanically-checkable planar arrangement.
This packet claims: **on ONE real face (the recorded smallest pair's
left face — leaf 0 face 1256), the planar arrangement of the
intersection curves is CONSTRUCTED and ACCEPTED by the five-stage A3.3
checker — complete on the certified sub-domain, with the unresolved
regions carried as certified excised holes (sound, nonvacuous, per
A3-3) — and the arrangement emits the R3-split IntersectionCover seam
values the map already names.** This is the restricted first theorem on
real data: one face, all five stages, holes honestly carried.

## The five stages (A3.3 — each a checked artifact, all five in one accept verdict)

1. **Partition table + bijection**: the face-domain 2D partition
   corresponds 1:1 with the 4D cover's projected cells (every 4D cell
   projects; every 2D cell names its 4D preimages — one for
   regular/Exclude, two for DoublePoint, per A3.1's structural
   dichotomy: distinct-branch 4D meetings are impossible inside Graph
   cells, so every planar crossing of distinct arcs is a DoublePoint
   with two separated preimages).
2. **Disjointness + cyclic order**: arc images are pairwise disjoint
   off certified junction points, and the arcs at each junction carry
   the certified cyclic order (the TT-3 join certificates at chain
   ends; branch_count = certified real incident germs, A4).
3. **DCEL + C4/C5**: the arrangement's DCEL is built; every vertex has
   valence >= 2 with consistent half-edge pairing (C4); every face
   boundary closes (C5).
4. **Sign-flip**: crossing an arc flips the material-side signature
   exactly where the trace is transversal (per-branch parity from
   A3-3's ordered preimage branch list; folds switch coordinates per
   Lemma A3.2.1 — pi_A restricted to Z is an immersion on regular
   patches, so a fold in the projection is a coordinate switch, never
   a chart vanishing).
5. **Unresolved propagation**: TypedU/unresolved regions appear as
   EXCISED HOLES with their cause labels (the TT-5 ResidueCause
   vocabulary); point classification is sound everywhere off the holes
   and explicitly-unresolved inside them; the relative combinatorial
   identities hold (A3.3's excised accounting — sound and nonvacuous).

## The certificate producers (the new machinery — this is the packet's bulk)

- **A3.1 per projected crossing**: given the landed chains' 4D boxes at
  a planar crossing of two arcs, decide genuine-incidence (one 4D
  branch projected — no crossing) vs DoublePoint (two separated
  preimages, each Krawczyk-unique in its own chain) vs unresolved.
  The landed GraphCell uniqueness witnesses do the deciding; the
  producer only compares projected images and pairs preimages.
- **A3.2 per arc segment**: certified injectivity on the segment
  (Bernstein-range exclusion of derivative degeneracy: the two tangent
  components of the projected curve cannot both vanish on the segment
  — a positive 2D minor of the projected Jacobian) OR a certified
  scalar fold (valence two, antipodal rays, the F2 continuation
  permutation) — never a vanishing chart (A3.2.1).
- **The excised-hole map**: the TypedU leaves project to the face
  domain as rectangles-with-cause; their union is U_2D.

## Causal chain + observables

- **L1** the face's chains + partition exist from the landed R2/TT-5
  path on the real pair: observable: the test prints chain count and
  partition record matching the TT-5 RESULT (6 Graph cells, 3388
  Exclude leaves at budget 8192).
- **L2** every projected crossing carries an A3.1 verdict and every
  arc segment an A3.2 verdict: observable: `a3_1_crossings_decided`,
  `a3_2_segments_decided`, and the unresolved counts, printed.
- **L3** the five-stage checker ACCEPTS the arrangement (with holes):
  observable: `arrangement_accepted=true` + the stage-by-stage table;
  the negative suite (below) proves the checker can refuse.
- **L4** the arrangement emits IntersectionCover seam values consumable
  by nary_split: observable: the cover value constructs (type-level
  seam per ORCHESTRATOR §9 — the emit path takes the final type only).
- **L5** determinism 2x: the arrangement + verdict JSON bitwise
  identical across two runs.

## Negative suite (the checker must be able to fail — watch it fail first)

- a tampered DoublePoint (one preimage deleted) → stage 1 refuses.
- an arc pair made artificially overlapping off junctions → stage 2
  refuses.
- a DCEL with a valence-1 vertex → stage 3 refuses.
- a sign flip suppressed on one arc side → stage 4 refuses.
- a hole silently dropped (unresolved region omitted) → stage 5
  refuses.
Each negative case is a unit test with the refusal named.

## Pre-registered outcome table

| Observation | Meaning | Next move |
|---|---|---|
| The five stages accept on the real face with holes; seam values emit | the restricted first theorem HOLDS on real data; R3-split's consumer seam exists | census V8 at the milestone; then the multi-face generalization packets |
| Stage 1/2 refuse: crossings the dichotomy cannot classify | the A3.1 producer or the chain data is incomplete on real geometry | STOP; report the refused crossings itemized; the discrepancy is the finding |
| Stage 4 refuses: sign flips not certified transversal | tangential segments dominate — the Amendment-5 class is live at face level | this feeds the owner's TT-7 decision with per-segment evidence |
| A3.2 finds a vanishing chart on a regular patch | contradicts Lemma A3.2.1 — a THEORY-LEVEL soundness finding | STOP; this is the most valuable possible outcome; report verbatim |
| The face's TypedU holes cover the whole domain (nothing survives) | the face is inside the near-coincidence wall entirely | report; the RZ-73 read decides the next move, not this packet |
| Wall > 5x cost model | cost model wrong | STOP; report |

## Cost model (stated BEFORE the machinery ships)

One face: ~6 Graph cells, ~3.4k Exclude leaves at the 8192 budget,
projected to 2D. The heavy work is the preimage pairing and the DCEL
on ~10-100 arcs. Predicted wall for the real-face run: **seconds to
~3 minutes**. Wall > 5x → STOP.

## Task

1. `face_arrangement.rs`: the 2D projection of the landed cover
   (chains → arcs; Graph-cell footprint projections per the census's
   own classifier), the A3.1 crossing decider, the A3.2 segment
   certificates, the excised-hole map, and the DCEL.
2. `cert_check.rs`: the five-stage checker (one accept verdict; the
   five refusals named) + the negative suite.
3. The IntersectionCover seam emission (the realize.yaml R3-split
   seam's cover fields: excluded leaves w/ witnesses, regular leaves,
   face-incidence pairs — populated FROM the accepted arrangement; the
   nsplit consumer itself is NOT in this packet's write set — this is
   the producer side, island-declared).
4. The real-face test in loft.rs: the recorded smallest pair, left
   face 1256, the full pipeline R2 → partition (8192) → arrangement →
   five-stage verdict → seam values; determinism 2x.
5. Unit tests: the five negatives + a synthetic fully-complete face
   (no holes) emitting the complete arrangement.

## Done-when

- The real face: arrangement constructed, five-stage verdict printed
  stage-by-stage, holes itemized, seam values emitted, determinism 2x.
- The negative suite: all five refusals fire with named causes.
- fmt/check green; shapeops lib green (the TT-5 tests unchanged —
  acceptance unchanged is binding); truck123d lib green; the census
  test's histograms unchanged.
- RESULT.json at the worktree root; no file outside write_allow
  touched; no golden image or performance claim changed.
