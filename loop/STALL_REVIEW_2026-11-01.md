# Stall review — 2026-11-01 (tripwire: 4 landed packets, no row moved a stage)

Written per ORCHESTRATOR "Directive: build first, certify as coverage", rule 3.
**No packet on the mono line is dispatched until the owner answers (d).**

## (a) What is stuck, and since when

f1/monocoque, `skin - cavity`, first unpassed stage **R4 (classify)**,
since 2026-10-31 (G-3C2). The refusal has not changed: a T3 cycle conflict
on fragments 3993/3992 (leaf 1 face 139). Landed since, with `row delta:
none`:

| packet | what it did | the hypothesis it tested |
|---|---|---|
| GM-3 | measured the conflict site and the 158 slits | the slits fit one of S1–S9 — **no (S7)** |
| GM-3B | measured edge/surface images | the slit end is free because of the trim transposition — **ambiguous** |
| TH-1 | test architecture (compile 41→10 min) | infrastructure; no row hypothesis |
| G-8 | fixed the loop-reversal bug (transposition gone everywhere) | the slits are its image — **no (still 158)** |

Three hypotheses about the slit mechanism were falsified in a row. That is
the pattern the tripwire exists to catch.

## What is now known

- **Fixed (G-8):** a real data bug. Reversing a face loop did not permute its
  net's `loop_uv`, so every reversed face was u<->v transposed. It is gone
  on all 4,008 netted faces; certified fragments are unchanged.
- **The slits:** two mirrored arcs on leaf 1 faces 140/153. Each runs from a
  straight (station-to-station) side, which is exact, to a **section spline
  span** side, authored edge 182–183. That edge is stored as a straight
  chord between its vertices, and the chord sags 0.335 from the curved side
  (E2). The slit end on that side is the problem.
- **Unresolved mechanism:** in uv the arc end has degree 3 (attached), yet
  the lifted cell walks the arc out and back (`X → seed → X`), which means
  one DCEL face lies on both sides of it. Those two facts conflict as I
  understand the code. **We do not know the exact mechanism.**
- **Also found (not mono):** the shared-edge surface-to-surface gap exceeds
  tau_in on 356 cap-incident edges (up to 126 units). And a non-deterministic
  WRONG volume (17 vs 16, ~50% of runs) on the atlas fold path, pre-existing
  (`loop/triage/2026-11-01_nondeterministic_volume.md`).

## (b) What OCCT does at this spot

An OCCT edge carries its **curve**: a 3D curve plus a pcurve on each
adjacent face. `BRepLib::SameParameter` forces them to agree within the
edge tolerance. There is no chord representation of a curved edge, so a
seed on edge 182–183 lies on the same curve as the face's side. Our leaf
has the curve: `loft.rs` builds band faces with edge geometry
`[spline span, Line, spline span, Line]`. But the polygon `LeafSolid`
boundary that the float cover lifts identities against is vertex-only, so
it has only the chord.

## (c) Would the graded path move the row, and at what cost

- **Snapping the slit end** to the chord would need eta = 0.335 > tau_in.
  §10d forbids a Snapped grade there; it would be FloatDecided at best, and
  it hides the mechanism. Not recommended.
- **Root fix (likely):** consumers that place seeds or assign boundary
  identities on a curved authored edge use the edge's curve (the face's
  side), never the polygon chord. Then the gap is 0 by construction and
  T0(b) holds. Cost: 1 small measurement packet (GM-3C) + 1 design packet.
- **GM-3C (measurement, ~1 worker hour):** dump face 140's DCEL around the
  slit. List every vertex near end 1 with its incident edges, which DCEL
  face lies on each side of every arc segment, and the lifted cell's vertex
  sequence with identities at the backtrack. This turns "we do not know the
  mechanism" into a named cause before any more design.

## (d) The owner's decisions

1. **Mono line:** authorize GM-3C (measure the mechanism), then the
   edge-curve design packet? Or pause mono?
2. **Breadth first?** GM-2 (all-rows survey against the atlas) is READY to
   un-hold. Running it now would show whether the chord/curve class and the
   cap gaps sit on every row. It might change what the mono fix should be.
3. **The wrong-volume bug** (atlas fold, ~50% wrong) is a correctness defect
   on another path. Fix it before more mono work, in parallel when crates
   allow, or book it?
4. **Budget:** if (1), the proposed budget is the faceted cut within 3 more
   packets (GM-3C, the edge-curve fix, G-3D); if not, another review.

Recommendation: (3) first, because it is a wrong answer and is small. Then
GM-3C. Then GM-2 before the edge-curve design, so that the design covers
every row's instance of the class, not only mono's.
