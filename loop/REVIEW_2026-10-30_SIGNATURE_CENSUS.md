# Review — what a signature census would have accounted for in advance (packets 2026-10-16..10-30)

Owner question (2026-10-30): the tessellation work moved fast once it named
the symbolic, combinatorial space of features at each stage (every lost face
classified to one primary obstruction by a loop signature such as
`1[Ci1];1[Ci1]`, then one packet per populated signature class). Would the
same have helped the kernel packets? Scope: the ~40 ledger rows from RZ-47
(10-21) to G-2D (10-30).

## Finding 1 — our censuses counted the pipeline's verdicts, not the geometry's features

The tessellation census keyed each item by **what the input is** (edge kinds
and loop structure). Nearly every kernel census keyed items by **what the code
said**: refusal kinds (`carrier-refused`, `trace-crossed`), chart segments,
leaf share, TypedU cells. A refusal label is a place where code gave up; it
conflates geometric classes and its population changes when the code
changes.

- RZ-56 (10-22) asked the right question, "are the crossed faces simple
  arcs?", but asked it of the pipeline's chart data. It read 10,538 chart
  segments, 8–579 per face, and `undecidable: 21212`, concluded
  "multi-segment dominates", and booked the certification substrate.
  G-2D (10-30) measured the geometry directly: 158 edge–face seeds, 160 arcs
  (about two per crossed face, every one edge to edge), the loop-free test
  passing on 192/192 pairs, 0 tangency. **The cut was the simplest
  possible class all along; the 8–579 "segments" were the certificate's
  granularity, not the curve's.** A direct edge–face Newton census, a few
  hundred lines, would have answered RZ-56 on 10-22.
- RZ-57: the V6 `NonCanonicalCarrier` was a string collision between a door
  literal and a kernel label (the third correction of that reading). A
  label census cannot tell those apart; a geometry census does not contain
  labels.
- `trace-crossed=176` (G-1) said nothing about the 176 faces. Three float
  packets (G-2 x3 attempts, G-2B, G-2C) then discovered their properties by
  repairing residue. The decisive one, trims transposed against their
  surface (edge-side gap ~1e2), is a per-face geometric signature field.

## Finding 2 — exemplars instead of populations

The certification line worked on one pair or one face at a time: TT-4 on
"the smallest real crossed pair", TT-6 on one face ("the whole left face is
one hole"), TT-6B's "multi-pair merged cover" on one pair (C-23). Exemplar
results do not tell you the population's class mix, so each packet met the
next class in sequence. The tessellation census ran over 20 models and
26,817 faces before choosing a packet.

## Finding 3 — classes discovered serially that one census would have listed at once

| class space | packets that each found one cell | one census would have shown |
|---|---|---|
| face representation (net / quad / triangle / ngon / netless spline / periodic / trimmed composite) | RZ-48, RZ-49, RZ-67, RZ-68, RZ-69, RZ-70, G-4 (C-25), G-6 — 8 | every populated face class per row, with counts, on day 1; one design covering all populated cells |
| tree shape (duplicate subexpressions, polarity) | RZ-59 (misread), RZ-61 (correction), RZ-74 — 3 | `duplicate_leaf_digests` per row |
| crossed-face geometry (curves per face, endpoints on which edges, loops, trim-vs-surface agreement) | RZ-56, G-1, G-2 (3 attempts), G-2B, G-2C — 7 | the crossed population is ~2 edge-to-edge arcs per face, loop-free, transversal; trims transposed on netted faces |
| enclosure / broadphase soundness | RZ-63, RZ-66 — 2 | `bbox_vs_net_hull` excess per face |
| pair contact type (engine_cover) | RZ-77 — 1, still unclassified | contact-type histogram over the 10,679 pairs |

## Finding 4 — where we did classify the whole population, it was decisive

- RZ-73 classified all 82 residue cells to one cause (81 regular but
  unexcluded): it killed the tolerance-semantics question and the
  tangency tranche in one packet.
- G-4 classified 17/17 downstream bodies into two mechanisms.
- G-2D's degree histogram (154 x 2, 4 x 3) settles completeness at a
  glance.

The method works; we applied it late, after a wall, and to pipeline
residue rather than input.

## Rough counterfactual (hypothesis, not a measurement)

Of ~40 packets, the serial discoveries above are ~20. A day-1 signature
census per row would plausibly have folded the face-class work into 2–3
packets, the duplicate-leaf work into 1, and pointed the cut at a float
edge–face trace (G-2D's design) around 10-22 instead of 10-30. Much of the
certification line was doctrine (certify-first, reversed by the owner on
10-28) rather than missing information. The census would have shown its
cost against a population that needed none of it to construct; it would
not by itself have overridden the doctrine.

## What changes (the scaffold)

1. **Signature census per stage, keyed by input features, independent of
   the pipeline.** Each production row gets symbolic signatures computed
   straight from geometry:
   - face: `rep | trim(nverts, simple) | net(periodic?) | orientation`;
   - crossed face: `#arcs | arc endpoints as (edge i -> edge j) | #loops |
     trim-surface gap class`;
   - pair: contact type (disjoint / transversal-open / transversal-loop /
     tangent-point / tangent-curve / coincident-area / edge-on-face /
     vertex) x face kinds;
   - fragment: `owner | bounding cells as E (authored edge) / A (arc) |
     seed status`;
   - tree: operation shape, duplicate leaves, polarity.
   Histogram the signatures over the whole population, across ALL
   production rows, not one exemplar.
2. **Coverage matrix: signature cell x stage -> status** in STATE. A packet
   declares the cells it handles; its outcome table has one row per
   populated cell it touches; empty cells are explicitly out of scope; a
   populated cell no stage handles is a named gap. This is the
   tessellation's "one packet per signature class" discipline.
3. **Answer questions by direct measurement, never through the pipeline's
   own evidence.** If the question is "is this face crossed by one simple
   arc?", measure the geometry (edge–face Newton), not the certificate's
   charts.
4. **Census before the line opens, not after the wall.** A new line of
   attack starts with the signature histogram of its population.

GM-1 (dispatched 2026-10-30) produces most of the per-face, per-edge, per-pair
and per-fragment fields for the cut. GM-2 (booked) is the corpus-wide
version: the same signatures over every production row (mono cut, the 17
downstream bodies, engine_cover, track_rod_left, hypercar/body), with the
coverage matrix.
