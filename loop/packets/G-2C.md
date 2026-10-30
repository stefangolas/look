# WORK PACKET G-2C — continue each march across the partner's trim edge onto the neighbouring face (close the cut's R3 gap)

Status: **READY** (authored 2026-10-30 from G-2B, C-31/C-32/H-16, and the
owner's answer to `loop/STALL_REVIEW_2026-10-30.md`: option A). Base:
integration/kernel-bg at or after 0e252d3e. Read
`docs/CSG_REALIZATION_BUILD_SPEC.md` §16.2 first (the grade contract).

**This packet is under a re-armed tripwire:** if the cut does not pass R3
after it, the line stops again for the owner.

```yaml
id: G-2C
class: design
crates: [truck-shapeops, truck123d]
needs: [G-2B]
links: [R2-contact, R3-split]
target_level: 3
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/float_march.rs
  - vendor/truck/truck-shapeops/src/boolean/float_cover.rs
  - vendor/truck/truck-shapeops/src/boolean/face_arrangement.rs
  - truck123d/tests/g2_mono_cut_graded_cover.rs
```

House rules: all cargo invocations go through the queue (the `cargo` on PATH
IS the queue shim). Vendor edits beyond the listed files are a rejection.
Never report a FloatDecided decision as certified; never widen a test
threshold or `tau_in` to get green. **Do NOT run the full
`cargo test -p truck123d --lib` suite** (~72 min; it blocks every slot). Test
scope: `cargo test -p truck-shapeops --lib boolean`, the g2 real-cut test
(twice), `cargo check -p truck-shapeops -p truck123d --all-targets`. Commit
your work.

## Context (measured, G-2B — C-31, C-32)

- `float_march.rs` marches the exact intersection of two NURBS faces (A on
  one leaf, B on the other) from a dangling arc end. On the real cut all 1021
  marches converged (LeftDomain 427, MetArc 379, **PartnerDomain 215**,
  Singular 0; max residual 8.8e-11).
- After marching and re-chaining: **179 dangling ends remain** (63 interior,
  116 near the face's own trim), **91 crossed faces stay excluded**, 67 are
  split. R3 refuses on the 91.
- **H-16:** a march that stops `PartnerDomain` has left face B through one
  of B's trim edges. The true intersection continues on face A against
  **B's neighbour B'** across that edge (on the same leaf as B). No arc
  exists there when the pair (A, B') had no SSI curve, so the end dangles.
- Topology for B': `LeafBoundary::faces()` gives each face as a vertex loop;
  every undirected edge `(v_i, v_j)` is used by exactly two faces
  (`nary.rs` LeafBoundary, the incidence audit). The face across B's exit
  edge is the other face using that edge.
- **Unexplained (must report):** the 67 split faces produced 8232 leaves
  (~123 per face). If they are slivers from overlapping or near-duplicate
  arc pieces, R4–R6 will fail on them.

## What OCCT does here (directive rule 6)

OCCT's walking line, on leaving one face's domain, continues on the adjacent
face through the shared edge (the `IntPatch` restriction / `BOPAlgo`
face–face interference is per face pair, then edges are glued across pairs
at shared vertices and edges within tolerance). Same idea here: continue the
march onto the neighbour pair from the exact exit point.

## Claim (in gap units)

On the real cut through the production path: **dangling ends 179 -> 0 (or
an itemized residual by cause), excluded crossed faces 91 -> 0, and R3
produces Fragments for the whole cut**, with R4–R6's verdict reported
verbatim (G-3's input). And: the leaf count per split face is explained, and
sliver leaves are not produced by duplicate arcs.

## The design

- **A. Cross-pair continuation.** When a march on (A, B) stops
  `PartnerDomain`, find B's exit edge (the trim edge of B the clipped exit
  point lies on, within `tau_in` in model space), find B' (the other face on
  that edge), and continue the march on (A, B') from the exit point, seeding
  B''s parameters by projecting the exit point onto B' (the uv on B' must
  land within `tau_in` in model space of the exit point, or it is a typed
  residual `NeighbourProjection`). Repeat across successive neighbours until
  the march stops `LeftDomain`, `MetArc` or `ClosedLoop`, or a hop limit
  (state it; e.g. 64) is reached. Record each hop. The pair (A, B') may
  never have been a broadphase pair; that is expected. Count those.
- **B. The same for ends near A's own trim** (class c, 116): if an end
  lies within `tau_in` of A's trim edge shared with A' (A's neighbour on the
  same leaf), the arc continues on (A', B); that face is a different crossed
  face and will be marched from its own side — just make sure the joined
  vertex is shared (the same model point, within `tau_in`) so both faces'
  arrangements agree. Report how many class-c ends are this case versus
  genuinely short arcs.
- **C. Arc dedup before the arrangement.** Arcs from the SSI, from marches
  and from certified chains can trace the SAME curve twice (overlapping
  pieces). Before the DCEL, merge arc pieces on a face that coincide within
  `tau_in` along their length into one arc (keep the better grade; Certified
  only if the kept piece is a certified chain piece by G-2's basis). Report
  arcs before/after dedup.
- **D. Leaf-size report.** Per split face: leaf count and min / median /
  max leaf area (model units²); the total leaf count; the number of leaves
  below `tau_in²` area (slivers). A sliver that remains after dedup is
  itemized with its face.

## Causal chain + observables

- **L1** unit tests: a curve crossing two adjacent faces of one leaf (e.g. a
  plane cut through a box edge, or a cylinder crossing two adjacent planar
  faces) is marched across the edge and the two arcs share the exit point
  within 1e-9.
- **L2** real cut: per-end continuation outcome (hops, final stop), count of
  never-broadphased neighbour pairs used, `NeighbourProjection` residuals.
- **L3** dangling ends by class before/after (baseline: c=116, d=63; total
  179).
- **L4** arcs before/after dedup; leaf-size report (D); faces split /
  excluded; cover census and grades.
- **L5** R3: Fragments or the itemized refusal; if Fragments, R4–R6 verdict
  verbatim.
- **L6** determinism 2x. **L7** wall.

## Expected counter ranges (binding; K1)

- The 3832 whole-face Certified leaves are bit-identical; `certified` stays
  3832 plus at most the certified chain pieces already counted; `snapped ==
  0`; every marched or continued arc FloatDecided.
- The 18 restored no-curve faces are unchanged.
- Leaf count after dedup should fall well below 8232 if the hypothesis about
  duplicates holds; if it does not fall, say what the leaves are.

## Controls (binding)

- **Positive:** the two-face crossing of L1.
- **Negative 1:** a march leaving B through an edge whose neighbour B' does
  not meet A (the intersection really ends on B's edge, e.g. B's edge is a
  free boundary of the cut region) stops with a typed stop, no fabricated
  continuation.
- **Negative 2:** two arcs offset by more than `tau_in` are not merged by
  dedup.
- **Negative 3:** no continued or merged leaf reports `Certified` unless it
  is a certified chain piece by G-2's basis.

## Cost model (stated BEFORE the run)

G-2B's real cut: ~63 s per fresh run (dev profile), 16225 march steps. The
continuation adds at most a few hops per end: **under 3 minutes** per run.
Wall > 5x -> STOP, report the per-end hop distribution.

## Pre-registered outcome table

| Observation | Meaning | Next move |
|---|---|---|
| excluded 0; R3 Fragments for the whole cut | **the row moves R3 -> R4** | G-3 (R4–R6 -> solid, P1, render) |
| excluded falls; a residual with one dominant cause | partial | report the cause; tripwire: stop for the owner |
| leaf count does not fall and leaves are slivers | the arrangement makes slivers | report the leaf report; this becomes G-3's first item |
| any Certified leaf changes | leak | STOP |
| wall > 5x | hop cost is wrong | STOP; hop distribution |

## Task

1. A + B in `float_march.rs` / `float_cover.rs`, with the L1 unit tests and
   the controls.
2. C (dedup) in `float_cover.rs` (or `face_arrangement.rs` if it belongs at
   the DCEL input), D (leaf report).
3. Extend the g2 real-cut test to print L2–L7; run it twice.

## Done-when

- The outcome table has a row filled from real data, quoting L1–L7.
- Controls green; `cargo test -p truck-shapeops --lib boolean` green;
  `cargo fmt` clean on changed files; scoped `cargo check`.
- RESULT.json AT THE WORKTREE ROOT: continuation outcomes, dangling classes
  before/after, dedup counts, the leaf-size report, the cover census, grades,
  R3 (and R4–R6 if reached), determinism, wall; observations separated from
  hypotheses. Committed. No file outside write_allow touched.
