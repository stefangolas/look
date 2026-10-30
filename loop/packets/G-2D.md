# WORK PACKET G-2D — trace the cut's intersection from its complete start set (V2 §6, §9): edge–face points first, then arcs between them, glued by identity

Status: **READY** (authored 2026-10-30 after G-2C was HELD; owner approved
re-scoping the float line onto the governing theory). Base:
integration/kernel-bg at or after c643ec50. G-2C's branch (`packet/G-2C`,
5f11be38) is NOT merged and is not your base; read it only as a reference.

**Read first:** `docs/CONSTRUCTIVE_GEOMETRY_KERNEL_SPEC_V2.md` §6.1–6.3
(Z = {S_A(u,v) = S_B(s,t)} is a smooth 1-manifold where the tangent planes
differ; points that coincide in model space but differ in product space are
distinct and must not be identified) and §9.1–9.2 (Theorem 9.1 loop-free
test; Theorem 9.2 / Corollary 9.3: boundary seeds plus the zeros of
Ψ_a = a·m are a complete start set on a compact leaf pair). Then
`docs/CSG_REALIZATION_BUILD_SPEC.md` §16.2 (grades: everything here is
`FloatDecided` with a recorded residual).

**This packet is under the re-armed tripwire:** if the cut does not pass R3
after it, the line stops again for the owner.

```yaml
id: G-2D
class: design
crates: [truck-shapeops, truck123d]
needs: [G-2B]
links: [R2-contact, R3-split]
target_level: 3
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/float_trace.rs
  - vendor/truck/truck-shapeops/src/boolean/float_cover.rs
  - vendor/truck/truck-shapeops/src/boolean/float_march.rs
  - vendor/truck/truck-shapeops/src/boolean/face_arrangement.rs
  - vendor/truck/truck-shapeops/src/boolean/mod.rs
  - truck123d/tests/g2_mono_cut_graded_cover.rs
```

House rules: all cargo invocations go through the queue (the `cargo` on PATH
IS the queue shim). `mod.rs` may change by exactly one line
(`pub mod float_trace;`). The new module carries
`#![deny(clippy::unwrap_used)]`. Vendor edits beyond the listed files are a
rejection. Never report a FloatDecided decision as certified; never widen a
threshold or `tau_in` to get green. **Do NOT run the full
`cargo test -p truck123d --lib` suite** (~72 min; it blocks every slot). Test
scope: `cargo test -p truck-shapeops --lib boolean`, the g2 real-cut test
(twice), `cargo check -p truck-shapeops -p truck123d --all-targets`. Commit
your work.

## Why this packet replaces rather than extends (read this)

G-2, G-2B and G-2C built the float cover bottom-up: seeds from MESH
interference (incomplete by construction), pieces joined by MODEL-SPACE
proximity (`tau_in`), then repair passes on whatever dangled (four dangling
classes, marching from ends, cross-pair continuation, dedup). Each packet
patched the previous one's residue: excluded 156 -> 91 -> 90, and G-2C's
continuation produced 158 "closed loops" that return to their own exit
point, splintering faces into 1085 sub-`tau_in²` leaves. The governing theory
already says how to build this correctly; this packet does that.

## The mathematics (binding)

For one face pair (A, B), A on one operand leaf and B on the other, with
exact surfaces S_A on trim domain D_A and S_B on D_B (G-2's conversion,
`face_surface`, and `face_trim`):

1. **Structure.** Z_AB = {(u,v,s,t) ∈ D_A × D_B : S_A(u,v) = S_B(s,t)}.
   Where the tangent planes differ, Z_AB is a smooth 1-manifold (V2
   Cor. 6.3): no branching. Every component is either an **arc with both
   endpoints on ∂(D_A × D_B)**, or a **closed loop interior to both**.
2. **Boundary seeds.** ∂(D_A × D_B) ∩ Z_AB = the points where a trim edge of
   A meets face B, or a trim edge of B meets face A. A trim edge is a uv
   segment of the trim polygon; its model curve is c(τ) = S(seg(τ)). An
   **edge–face point** solves c(τ) = S_other(s,t): 3 equations, 3 unknowns
   (τ, s, t), a plain Newton solve; accept only τ ∈ [0,1] and (s,t) inside
   the other face's trim polygon.
3. **Interior loops.** Theorem 9.1: if some direction d has
   d·(n_A × n_B) ≠ 0 over both faces' normal ranges, the pair has **no**
   closed components; boundary seeds are complete. Otherwise (Theorem 9.2)
   every closed component contains a zero of Ψ_a = a·m on Z_AB for a fixed
   a ∈ R⁴; find those by subdivision + Newton on (F = 0, a·m = 0) (4
   equations, 4 unknowns).
4. **Gluing across pairs (the global invariant).** A trim edge e of A is
   shared with exactly one other face A' of the same leaf
   (`LeafBoundary::faces()` vertex loops; each undirected vertex edge is used
   by exactly two faces). So an edge–face point (e, B, root) is a boundary
   point of BOTH pairs (A, B) and (A', B). Its identity is the key
   **(leaf, undirected edge, other face, root index along e)** — never a
   model-space distance. Both operands are closed surfaces, so in the generic
   case the whole cut is a set of closed curves, and **every edge–face point
   has degree exactly 2**: one arc on each of its two pairs.
5. **Tracing.** From each edge–face point, trace into the pair's product
   domain with the existing corrector (`float_march`'s Newton on F = 0 plus
   the step plane). Choose the direction at the seed as **the one that enters
   both trim domains** (test a small step both ways). Do not use the sign of
   n_A × n_B from raw parameter derivatives: the faces' parameterizations
   carry no consistent orientation (`float_march.rs` and `float_cover.rs`
   never read one), which is the leading hypothesis for G-2C's loop-backs.
   The trace ends when it leaves either trim domain; the exit edge is then
   known (A's edge or B's edge), and the exit is matched to **an edge–face
   point already found on that edge for this pair**, by τ along that edge.
   If none is within `tau_in` (model space) of the exit, the arc is a typed
   failure `UnmatchedExit` — never joined to something else.
6. **Edges of the two sides.** The model curve of edge e evaluated from A
   and from A' may differ (two surfaces' boundaries). Compute each edge–face
   point once, from one canonical side (lower face index), then project it
   onto the other side's uv and record the gap as a residual
   (`EdgeSideGap`, model units). It is a FloatDecided residual, never a
   failure, unless above `tau_in`.

## What you build

- **`float_trace.rs` (new):**
  - `edge_face_points`: for every trim edge of every crossed face of one
    operand, against every face of the other operand whose bounding box
    meets the edge's (not only broadphase pairs: count the seeds that land on
    a pair missing from the broadphase, `broadphase_misses`). Bracket roots
    by sampling τ (state the count) then Newton; deduplicate roots on the
    same edge in τ, not in model space.
  - `loop_free(A, B)`: Theorem 9.1 in float. Sample normals on a grid (state
    it) and solve the small LP (or try d = the mean of n_A × n_B and check the
    sign). Report as FloatDecided: a sampled test is not a certificate.
  - `interior_seeds(A, B)` for pairs that fail `loop_free`: Theorem 9.2 with
    a stated a; subdivision + Newton.
  - `trace_pair(A, B, seeds)`: arcs from seed to seed (5).
  - `assemble`: the global seed graph (4): degree per seed, closed curves,
    every crossed face's arcs in its own uv.
- **`float_cover.rs`:** route the production path through `float_trace`
  for the float faces. Remove from the production path: mesh SSI seeding,
  `clip_and_join`, the dangling classification, chaining, marching from
  ends, and (if present) continuation/dedup. Keep certified arcs from the
  certified path where they exist, but check each certified arc's endpoints
  against the edge–face points (report agreement; a disagreement is a
  finding, not something to repair).
- **`face_arrangement.rs`:** per face, arcs whose ends are edge–face points
  on the trim, inserted as trim vertices; build the DCEL. Only touch it if
  the existing input format cannot express this.
- **Every crossed face lands in exactly one bucket:** split /
  restored-no-curve / excluded-with-a-typed-cause. Report the sum; it must
  equal 176 (G-2C lost 18 faces silently — that is a rejection here).

## Observables

- **L0 baseline** on your base, before any change: the g2 test's excluded,
  split, restored, leaf counts. (G-2B recorded 8232 leaves; G-2C measured
  833–1164 on the same tree. Record what the base actually prints.)
- **L1 unit tests** (also the controls):
  - plane through a box: 2 edge–face points per crossed box face, every seed
    degree 2, one closed curve, exact points within 1e-9;
  - cylinder through two adjacent planar faces of one leaf: the curve passes
    the shared edge at ONE seed with degree 2, no proximity join;
  - a sphere cap cut by a plane strictly inside the cap's trim: `loop_free`
    fails, `interior_seeds` finds the loop, it closes;
  - **negative:** two faces whose curve leaves through an edge whose
    neighbour does not meet the other operand (an open sheet): the seed has
    degree 1 and is reported as such, nothing fabricated;
  - **negative:** no leaf from this path reports `Certified`.
- **L2 seeds:** edge–face points total; per-seed degree histogram (degree 2
  expected; itemize every other); `broadphase_misses`; `EdgeSideGap` max;
  seeds landing on a NON-crossed face (contradicts the certified path:
  itemize; expected 0).
- **L3 loops:** pairs tested; `loop_free` pass/fail; interior seeds found;
  closed curves assembled; open curves (itemized).
- **L4 traces:** arcs; `UnmatchedExit` count (itemized); max residual eta;
  near-tangent stops (`Singular`, itemized by face pair — these are G-5's).
- **L5 cover:** split / restored / excluded (sum = 176); leaf count and the
  leaf-size report (min / median / max area; leaves below `tau_in²`);
  certified 3832 unchanged; snapped 0.
- **L6 R3:** Fragments or the itemized refusal; if Fragments, R4–R6 verdict
  verbatim (G-3's input).
- **L7** determinism 2x; **L8** wall.

## Expected counter ranges (binding; K1)

- The 3832 whole-face Certified leaves are bit-identical; `certified` stays
  3832; `snapped == 0`; every traced leaf FloatDecided.
- Split + restored + excluded = 176 exactly.
- If the theory holds on this cut: every seed has degree 2 except at
  itemized near-tangent places; `UnmatchedExit` is small and itemized;
  slivers fall sharply (no lassos and no proximity joins exist to make
  them).

## Cost model (stated BEFORE the run)

Edge–face roots: a few hundred trim edges × the faces their boxes meet, a
3×3 Newton each; tracing ~ G-2B's 16k steps or fewer. **Under 3 minutes** per
fresh run at the quick profile. Wall > 5x -> STOP, report the time split.

## Pre-registered outcome table

| Observation | Meaning | Next move |
|---|---|---|
| excluded 0; every seed degree 2 (or itemized tangent); R3 Fragments | **the row moves R3 -> R4** | G-3 (R4–R6 -> solid, P1, render) |
| excluded falls; residual dominated by near-tangent pairs (`Singular`, degree ≠ 2 at tangent places) | the cut has authored tangency | stop for the owner; G-5 (TAN-SNAP) moves ahead of G-3 |
| residual dominated by `UnmatchedExit` or `EdgeSideGap > tau_in` | the leaves' edges do not agree between faces (input watertightness) | stop for the owner; report the worst edges |
| seeds on non-crossed faces | the certified trace and the float seeds disagree | STOP; itemize; do not repair |
| face buckets do not sum to 176 / any Certified leaf changes | leak | STOP |
| wall > 5x | cost model wrong | STOP; time split |

## Done-when

- The outcome table has a row filled from real data, quoting L0–L8.
- Controls green; `cargo test -p truck-shapeops --lib boolean` green;
  `cargo fmt` clean on changed files (rustfmt on those files only; do not
  reformat others); scoped `cargo check`.
- RESULT.json AT THE WORKTREE ROOT: L0–L8, observations separated from
  hypotheses, unexplained items listed. Committed. No file outside
  write_allow touched.
