# WORK PACKET TT-6B — TT-6.1: multi-pair Complete covers + RegularLeaf clipped geometry (the R3 unblock)

Status: **READY** (authored 2026-10-26 against the PZ-74 reuse map —
read loop/results/PZ-74-SURVEY.json's TT6-01..TT6-11 rows first; they
are this packet's inventory). Governing: docs/TRACE_TOPOLOGY_THEORY.md
A3 Addendum (excised-unresolved accounting, A3.3), the landed
face_arrangement.rs machinery (PZ-74: as-is), nary.rs's
IntersectionCover (the connected seam, PZ-74 headline). Base: current
integration/kernel-bg.

```yaml
id: TT-6B
class: design
crates: [truck-shapeops, truck123d]
needs: [TT-6, RZ-75, PZ-74]
links: [R2-contact, R3-split]
target_level: 3
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/face_arrangement.rs
  - vendor/truck/truck-shapeops/src/boolean/nary.rs
  - vendor/truck/truck-shapeops/src/boolean/cert_check.rs
  - truck123d/src/realize/leaf/loft.rs
```

H-1 (house rule): new modules carry `#![deny(clippy::unwrap_used)]`;
this packet edits landed modules only. Vendor edits beyond the four
files are a rejection.

## Claim (in gap units)

PZ-74 located the ONE real blocker: `nary_contact` excludes every
trace-crossed face (no clipped geometry exists), TT-6's producer emits
zero regular leaves, and R3's `incomplete_cover` refusal fires on the
real mono pair — while `realize_nary` already chains R2-R6 behind it.
This packet claims: **the recorded mono two-leaf tree's certified pair
set carries a merged global IntersectionCover with REGULAR leaves
(clipped face geometry from certified DCEL faces), `realize_nary`
proceeds past `nary_split` on the real pair (Fragments produced), and
every pair that does not complete is excised with its cause and
measure — the incomplete_cover refusal either stops firing or
itemizes per-pair the honest remaining excision.**

## The four stages (PZ-74's map, verbatim reuse where marked)

- **A. The per-pair budget ladder** (TT6-10/TT6-11, the missing
  driver): for each certified pair of the recorded tree, escalate
  census_real_pair through 256 -> 1024 -> 4096 -> 8192 until the cover
  is Complete or the residue is excised-acceptable; dense pairs (the
  30 skipped at the V8 sweep) stay typed with their cause. The ladder
  is per-pair adaptive — no global budget pin.
- **B. The multi-pair merge**: per-pair FaceArrangementCertificates
  merge into ONE global IntersectionCover for the tree — excluded
  leaves from every pair's holes and excised arcs (cause labels
  preserved), face-incidence pairs per pair, regular leaves from
  stage C. The merge is checker-visible: `check_face_arrangement`
  gains the merged-cover acceptance path (a merged cover re-runs the
  five stages per pair; the global verdict is the meet).
- **C. RegularLeaf clipped geometry** (the missing producer, TT6-08's
  adapter): each certified planar face of a pair's DCEL maps to
  clipped surface geometry on the owning patch — the face's boundary
  loop (half-edges) lifted to the (u,v) domain as a certified trim
  loop; the RegularLeaf carries the loop + provenance. Fabricating
  geometry the DCEL does not certify is a soundness violation — the
  producer only lifts what `assemble` certified.
- **D. The E2E feed**: the merged cover flows through the landed
  `realize_nary` chain on the real pair. `nary_split` consumes it
  (the seam is already connected — PZ-74 headline). The packet's
  observable is R3's verdict on the real pair.

## Causal chain + observables

- **L1** every certified pair carries a ladder-resolved census:
  observable: per-pair budget used + verdict, printed; the V8 sweep's
  30 dense skips stay typed.
- **L2** the merged global cover exists and re-checks: observable:
  the merged five-stage verdict (the meet) accepted; per-pair
  sub-verdicts all accept-or-excised.
- **L3** regular leaves exist with certified provenance: observable:
  `cover.regular().len() > 0`; every regular leaf's trim loop traces
  to DCEL half-edges of a checker-accepted arrangement (the positive
  control: a fabricated loop must fail the provenance check).
- **L4** R3's verdict on the real pair changes: observable:
  `nary_split` on the real pair produces Fragments (or refuses with
  the per-pair itemized excision — the honest residual row).
- **L5** determinism 2x: the whole ladder + merge + split bitwise
  identical.

## Cost model (stated BEFORE the machinery ships)

The V8 sweep at 256: 121s for 124 pairs. The ladder escalates only
incomplete pairs; the smallest pair's 8192 checked census is the
known worst case (1626s checked). Predicted total wall for the full
tree at completing budgets: **under 90 minutes**. Wall > 5x → STOP
and report; do not silently narrow the ladder.

## Pre-registered outcome table

| Observation | Meaning | Next move |
|---|---|---|
| The merged cover carries regular leaves; `nary_split` produces Fragments on the real pair | R3 flows — the pipeline reaches the never-run R4-R6 stages on real data | the R4-R6 bring-up packets, census confirming |
| Some pairs refuse at ladder max; the refusal itemizes per-pair | the honest excised residual (measure + cause per pair) | report; the residual's measure decides whether a follow-up exists |
| The five-stage checker refuses a MERGED cover whose pairs all passed | the merge breaks a stage invariant (most likely disjointness across pairs) | fix the merge in scope; the checker is the authority |
| Regular-leaf provenance fails the positive control | the lift fabricates uncertified geometry — a soundness finding | STOP; fix the producer |
| `nary_split` refuses for a NEW reason after the cover | the downstream contract differs from the seam's assumption | report; the refusal text is the finding |
| Acceptance changes anywhere (a previously-certified pair loses certification) | soundness regression | STOP |
| Wall > 5x the cost model | the ladder strategy was wrong | STOP; report; no silent narrowing |

## Task

1. **The ladder** (face_arrangement.rs): per-pair budget escalation
   with the landed `census_real_pair`; the dense-skip typed path
   preserved.
2. **The merge** (face_arrangement.rs + nary.rs): the global cover
   constructor; per-pair certificates stay inspectable inside it.
3. **The regular-leaf producer** (face_arrangement.rs + nary.rs): the
   DCEL-face -> trim-loop -> RegularLeaf lift, provenance-checked.
4. **The checker** (cert_check.rs): the merged-cover acceptance path
   (the meet of per-pair verdicts + cross-pair invariants).
5. **The real test** (loft.rs): the recorded two-leaf tree, the full
   ladder + merge + `realize_nary`, determinism 2x, the anchors
   (TT-3/RZ-56 histograms, the B-2 anchor values) unchanged.

## Done-when

- The real pair: the global cover merged, regular leaves present with
  provenance, and `realize_nary` past `nary_split` (or the itemized
  excised residual — that row's verdict is a valid close).
- Determinism 2x; fmt/check green; shapeops + truck123d lib green;
  the census anchors unchanged.
- RESULT.json at the worktree root quoting the ladder per-pair
  summary, the merged verdict, and R3's verdict; no file outside
  write_allow touched.

## Adjudication addendum (2026-10-27, orchestrator � the K1 claims discipline applied to grading; the worker's contract is unchanged)

- **Expected counter ranges (binding):** exclude_accepts ==
  exclude_cells_generated and exclude_rejects == 0 over every census
  run (0 rejects is the soundness invariant, not a surprise);
  bernstein_exclusions > 0 on rank-definite residue cells at ladder
  budgets; a counter outside its range over >1k evaluations is
  *instrument suspect* � a pre-registered STOP, never a geometric
  reading (rule K1.3).
- **Positive control (binding):** the RegularLeaf producer's
  provenance check must DECIDE � it accepts the checker-accepted
  DCEL faces and REFUSES a fabricated loop (watch it fail first).
  Sound-but-useless fails the packet.
- **RESULT form:** observations vs hypotheses separated; observations
  enter the register as C-claims (M/R certificates), hypotheses as
  H-claims with falsifiers; worker prose is never copied as fact
  (rule K1.5).
- **Claim metric:** per-pair rho_f and the merged cover's tier,
  instrument-relative ("at B=<budget> under P=sub-net-hull"), never
  bare leaf share (rule K1.4).
