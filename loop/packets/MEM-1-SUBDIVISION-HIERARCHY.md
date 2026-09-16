# WORK PACKET MEM-1-SUBDIVISION-HIERARCHY — certified control-net subdivision for the membership funnel

The membership classifier hangs on corpus-degree patches: five valid
corpus rows exceed the 120 s ceiling inside `isolate_patch_leaves`
because every visited box pays an interval-basis rebuild
(`bernstein_iv`: 2x O(degree^2) `ipow` chains + allocations) on top of
the O(rows x cols) `numerator_range` products, and the interval
dependency floor prevents the 3D enclosure diameter from ever reaching
`ISOLATION_TOL`. Full diagnosis, profiling method, and formal
machinery: `docs/HANG_DIAGNOSIS_MEMBERSHIP_PROFILING.md` (read it
first). OWNER DIRECTIVE: the five rows are valid parts and must be
BUILT and certified — the refusal vocabulary is a backstop only.

```yaml
id:          MEM-1-SUBDIVISION-HIERARCHY
contract:    [MEM-1-SUBDIVISION-HIERARCHY]
class:       design
crates:      [truck123d]
depends_on:  []
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/membership_subdivision.rs
read_allow:
  - docs/HANG_DIAGNOSIS_MEMBERSHIP_PROFILING.md
  - vendor/truck/truck-certified/src/formal/exact.rs
  - corpus/ttc/door.py
tests_required: [truck123d/tests/membership_subdivision.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE '\\bfn isolate_patch_leaves\\b' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE '\\bfn bernstein_iv\\b' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE '\\bconst MAX_LEAVES\\b' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE '\\bstruct Patch\\b' truck123d/src/bd_bridge.rs"}
budget:      {turns: 55, ctx_tokens: 160000}
```

Anchors measured 2026-09-16 at HEAD against the live tree (all at the
stated minima). Re-measure at dispatch.

## Pre-made judgements (do not relitigate; deviations go in RESULT notes)

1. **The enclosure primitive changes; the vocabulary does not.**
   `isolate_patch_leaves` keeps its signature, its budget constants
   (`MAX_DEPTH`, `MAX_LEAVES`), its refusal variants, and the
   `Leaf`/`CrossingEvidence`/cluster/`finish_cluster` pipeline. What
   changes is how the per-box 3D enclosure is produced and how the
   box set is organized (judgements 2-4). `bernstein_iv`,
   `numerator_range`, `weight_interval`, `patch_range` stay in the
   file (other call sites use them); the subdivision loop stops
   calling them per box.
2. **Certified de Casteljau, interval nets.** Child control nets are
   derived from the parent net by de Casteljau splitting at the box
   midpoint, computed in `Iv` arithmetic (each control point becomes
   an outward-rounded interval; every op uses the existing
   `down`/`up` outward rounding). This makes the child net a certified
   enclosure of the true child net — roundoff is inside the intervals,
   no separate error term needed. Cost per split: O(rows x cols)
   interval ops. A depth-first walk derives each child net once from
   its parent (one split per visited box); nothing re-derives the
   basis per box.
3. **Enclosure = control-net hull.** The 3D enclosure of a box is the
   axis-aligned outward hull of the child net's interval endpoints
   (convex hull property: the surface over the box lies in the hull of
   its control net). Unit-weight patches hull the numerator net
   directly. Rational patches subdivide the homogeneous net (A and W
   together): a positive weight net subdivides into positive child
   nets (hulls of positives are positive — assert per child, refuse
   `MembershipIndeterminate` if a weight hull ever straddles zero),
   and the child enclosure is the outward coordinate-wise quotient of
   the numerator hull by the weight hull (the existing `Iv::div`
   contract: certified positive denominator or universal interval).
4. **Coarse hierarchy once per call; deep isolation ray-guided.** Per
   `bd_facts` boolean call the patch set is fixed: build each patch's
   subdivision hierarchy once, to a COARSE tolerance only — subdivide
   while hull diameter > `COARSE_TOL = 1e-3 * solid_scale(patches)`,
   depth < 10, leaf count < 8192 (refusing the whole call with
   `MembershipIndeterminate` beyond that; a patch that fat cannot be
   certified cheaply). Store AABBs per node; nets are re-derived on
   descent from the parent (never stored per node). Per ray: traverse
   the AABB hierarchy with the existing `ray_slab` test, rejecting
   subtrees conservatively; at coarse leaves the ray touches, run the
   ray-guided subdivision (the existing widest-axis score heuristic)
   with certified child nets down to `ISOLATION_TOL`, exactly as
   today. The deep phase is per-ray but starts from the pruned
   frontier, so it visits the ray's 1-D trace only.
5. **Global work budget backstop.** Add one operation counter per
   `bd_facts` boolean call (count box evaluations across all phases,
   all rays, all patches), cap it at 2^22; on exhaustion return
   `MembershipRefusal::MembershipIndeterminate`. With judgement 2-4
   this must not fire on valid parts; if it does, record the row and
   counter in RESULT notes — that is a bug report against the
   enclosure quality, not an accepted outcome.
6. **Clustering and certification unchanged.** Leaf merging,
   `finish_cluster`, normal-sign certification, parity counting, and
   the volume-bracket path (including the `Expansion` exact
   arithmetic) are untouched. Existing membership tests must pass
   unmodified.

## Soundness obligations (every one needs a test)

1. **Hull superset:** for sampled surface points (dense per-patch
   sampling of the original net at random parameters), each point lies
   within the root hull and within the hull of the depth-k ancestor
   box containing its parameters.
2. **Subdivision identity:** the union of the two child hulls contains
   the parent hull's surface region; child nets partition the parent
   parameter box exactly (endpoints shared).
3. **Rational positivity inheritance:** a positive weight net yields
   positive child weight hulls at every depth (test to depth 12 on a
   rational patch).
4. **Budget backstop:** a pathological input (constructed in-test)
   exhausts the counter and returns `MembershipIndeterminate`, not a
   hang.
5. **Old behavior preserved:** the existing membership tests
   (`truck123d` membership/ray-classify suites) pass unmodified.

## Done-when

1. `cargo check -p truck123d --tests --locked` green.
2. `cargo test -p truck123d --test membership_subdivision --locked`
   green (the new suite: obligations 1-4 above).
3. Existing membership suites green unmodified:
   `cargo test -p truck123d --lib membership --locked` (plus the
   ray-classify test targets the tree already carries).
4. `cargo fmt -p truck123d -- --check` clean; `cargo clippy -p
   truck123d --lib --locked` clean on the diff.
5. **The five corpus rows, through the real door.** From
   `corpus/ttc/`, per row (fresh python, serial, 120 s cap each):
   `python door.py --engine truck <tree> <module> <entry> <args_json>
   <stl_path>` with the manifest entries for `f1/monocoque`,
   `f1/engine_cover`, `f1/cockpit`, `hypercar/lighting`,
   `hypercar/suspension_rear`. Record row -> verdict + wall + solid
   count in `RESULT.json`. Acceptance: each row either CONSTRUCTS
   (ok, STL emitted, facts present) or refuses TYPED — never a
   120 s timeout. This is the packet's headline obligation.
6. `RESULT.json` at the worktree root (it is gitignored; the
   orchestrator files it).

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS
the queue shim). Do not invoke cargo by absolute path; do not unset
the shim. H-3 (no bare absolute float literals): comparisons against
float constants in tests take a same-line `// H-3` opt-out — on the
same line, not the line above. Do not edit
`vendor/truck/**`; `exact.rs` is read_allow for reference only. Do
not edit `corpus/ttc/door.py`; the door runs unmodified.
