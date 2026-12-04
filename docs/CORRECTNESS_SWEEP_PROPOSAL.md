# Correctness sweep proposal: shared authorities for the boolean kernel

Status: proposal, 2026-12-04. Written for an agent or engineer who has not
worked in this codebase before. Line numbers refer to commit `687fa6b4` on
branch `session/cover-domain` and may drift. Find code by the quoted names,
not by line number alone.

Companion document: `docs/KERNEL_CORRECTNESS_AUDIT_2026-12.md`, the itemised
audit with every finding and its status.

---

## 1. Summary

`look` contains a constructive-geometry kernel. It turns a tree of solid
operations (box, cylinder, union, subtract, fillet, ...) into an exact
boundary-representation solid. Three bugs found on one real model, and a
follow-up review of the whole pipeline, show a recurring defect. Several
stages each answer the same geometric question with their own private,
partial rule. When the question becomes more general, only some of those
copies are updated.

Examples of a question becoming more general:
- a curve can lie on several solids at once, not just one;
- faces can have holes or be non-convex;
- copies of one shape can be placed at several positions.

The stale copies fail silently: they truncate, drop, or take the first
candidate. The damage surfaces only at the final assembly stage. There it is
mislabelled as a proven topological defect, far from its cause.

This proposal does four things:

1. Make one owner (an **authority**) answer each such question. Delete the
   private copies.
2. Make every special-case rule that cannot answer say so with a typed
   result. It must not hand off silently to a generic path that is wrong for
   that case.
3. Add **invariance tests**: transformations of an input whose effect on the
   answer is known in advance. Run them on every model that already
   constructs. They search for this class of bug mechanically.
4. Check every remaining audit finding against the code, and fix it inside
   the authority that owns its question.

Ten defects are confirmed (one already fixed). About 35 more are reported and
plausible but unchecked. One reported defect was refuted by measurement. Each
confirmed defect can produce a wrong solid or a mislabelled refusal on valid
input.

---

## 2. Terms

**Solid, B-rep.** A boundary representation describes a solid by its
boundary: faces (pieces of surfaces), edges (pieces of curves where faces
meet) and vertices. A valid closed solid has every edge shared by exactly two
faces ("manifold").

**CSG tree.** Constructive solid geometry: a tree whose leaves are primitive
solids and whose internal nodes are boolean operations (union, intersect,
subtract) or feature operations such as fillets. Models arrive as JSON trees
produced by a Python adapter (`corpus/ttc/door.py`). The adapter mimics the
build123d CAD API, which normally runs on the OpenCASCADE (OCC) kernel.

**Leaf.** One primitive solid in the tree, after placement (translation,
rotation, mirror, scale). Leaves are numbered in the order they occur in the
tree, so later operations get higher leaf indices.

**Boolean function.** A CSG tree is reduced to a Boolean function of its
leaves. For example, `A - B` is `A AND NOT B`. A point is in the result iff
the function is true for that point's inside/outside status with respect to
each leaf.

**Polarity.** Whether a leaf occurs negated in the Boolean function. The
subtracted operand in `A - B` is negated.

**Interning.** Recognising that two leaves are the same solid and making them
one Boolean variable. Two leaves are treated as the same if their **digest**
matches. The digest is a 64-bit content hash, exposed as `LeafSolid::witness()`.

**Pipeline stages.** Every stage reports failure as a typed refusal (see
below) rather than a panic or a silently wrong result.
- **R0, normalize:** simplify the tree (fold mirrors, flatten, intern).
- **R1, leaves:** build each leaf's B-rep.
- **R2, trace:** find where leaf surfaces intersect, as polylines called
  **arcs**. Also detect **contact**: surfaces that touch without crossing
  (tangency) or overlap (coplanar faces).
- **R3, split / cover:** cut every face along the arcs that cross it,
  producing **fragments** (also called cells). Each fragment is a piece of
  one leaf's face. This includes reconciling duplicate or coincident arcs and
  building a 2-D arrangement (a DCEL, doubly connected edge list) per face in
  its parameter (uv) space.
- **R4, classify:** decide for every fragment whether it is inside or outside
  every other leaf. Its **signature** is one bit per leaf. Then evaluate the
  Boolean function to decide which fragments bound the result.
- **R6, assemble:** stitch the kept fragments into closed shells and check
  that they are manifold.
- **R8, tessellate:** triangulate for rendering and measurement.

**1-cell.** An edge of a fragment, identified by the ids of its two end
vertices.
- An **authored** 1-cell lies on an original face boundary.
- A **trace** 1-cell lies on an intersection arc.

**Partner.** For a trace 1-cell on leaf X's face, the partner is the other
leaf whose surface produced the arc. Crossing that 1-cell on X's face moves
from inside to outside of the partner (or back), so R4 **flips** the
partner's bit when it propagates labels across it.

**Partner set.** When the same curve lies on the surfaces of several other
leaves at once, crossing it flips all of their bits. Example: a bore piercing
a face that two leaves share coplanarly. The code stores the first partner in
`partner: Option<usize>` and the rest in a side channel called `also`.

**Propagation.** R4 labels one **seed** fragment per connected component by a
direct point-membership test. It then spreads labels across the fragment
adjacency graph, flipping partner bits at trace 1-cells. A **vote** pass
labels fragments that propagation could not reach, from their labelled
neighbours.

**Identity.** Deciding that two computed points or curves are the same
entity, so they get one id. The project's rule is **identity by
construction**: decide sameness from why the points exist (same source edge,
same known contact), not from how close they are. Distance tolerances are
used only with a recorded grade.

**Grade.** Every geometric decision records how certain it is:
- `Certified`: proven, for example by interval arithmetic;
- `Snapped { eta <= tau_in }`: within a stated tolerance;
- `FloatDecided`: decided in floating point without proof.

Construction proceeds on the best grade available. Reporting a decision as
more certain than its grade is a defect.

**Refusal and backing.** A typed failure,
`Cause::Local { backing, kind, ... }`, where `backing` is one of:
- `NotBuilt`: the kernel has no construction for this valid case;
- `Inconclusive`: it could not decide;
- `Disproven`: it proved the input or result is defective.

**tau_in.** The kernel's input rounding band: 0.1 mm, absolute.

**Scale-relative tolerance.** A tolerance proportional to coordinate
magnitude, usually `k * (1 + max|coordinate|)`.

**Decision log.** Setting `LOOK_DIAG=<path>` writes one JSON record per
identity, incidence and refusal decision. `scripts/diag.py` queries it
(`refusal`, `id`, `bins`, `time` subcommands).

**Witness events.** Named counters such as `r4.partner_set_cells`, printed in
the `G-WIT` stderr line. Many silent drops are visible only as a witness
count.

**Known-answer set.** About 200 small cases with analytically known volumes.
Each result is binned as exact / close / faceted / refused / wrong. The
harness is `known.py`; see section 8.

**Rows / corpus.** Real models used as regression inputs:
- internal sets (F1 car, hypercar), which grew up alongside the kernel;
- text-to-cad (`stefangolas/text-to-cad`), external models written for OCC.

---

## 3. Motivation: what happened

One external model, the w16 engine block (`models/w16/src/block.py` in
text-to-cad), refused three times in succession. Each fix exposed the next.
All three had been present for weeks, and none was caught by the internal
corpus.

### 3.1 Tangent ruling on a non-convex cap (fixed, 5ec043ec)

**Symptom.** R6 non-manifold. The decision log showed 124 bad edges, all one
line traced twice, about 1.6e-6 apart.

**Cause.** A cylinder's seam line lay tangent along a planar prism cap.

**What should happen.** A special rule detects the tangent contact. It clips
the contact line (a **ruling**) to the cap's boundary polygon (its **trim**)
and records it as a non-crossing contact, so the generic tracer never marches
it.

**What happened.** The clip handled only convex trims. On this cap, which had
reflex corners, it returned `None`. The caller then traced the tangent line
as an ordinary crossing, once from each adjacent face. That produced two
copies of one edge.

**Fix.** Clip to non-convex and holed trims (`clip_segment_to_trim` in
`float_trace.rs`).

### 3.2 Mixed-polarity duplicate leaves (fixed, f68d93bb)

**Symptom.** R3 refusal on `body - machined_skin(body)`, where
`skin = body & slab`. Expanded, the tree contains `body` twice: once
positive and once negated.

**Cause.** Interning deliberately kept mixed-polarity duplicates as separate
Boolean variables. That decision was made earlier to match OCC's
order-sensitive results. R3 then had to classify the faces of two identical,
exactly coincident solids, and it cannot.

**Fix.** Intern by digest regardless of polarity, so `A - (A & B)` evaluates
as `A AND NOT B` by identity. A related fix: an empty result (for example
`A - A`) now refuses `NotBuilt` instead of `Disproven`, because the empty set
is valid but has no representation.

### 3.3 Partner sets truncated at 128 leaves (fixed, 687fa6b4)

**Symptom.** R6 non-manifold with 3,952 bad edges, spread along a bore
through every bulkhead, far from the operation that triggered it.

**Cause.** The front machined-skin slab is leaf about 266 of 267. It lies
exactly on the block's front face, and the main bore pierces that face. The
circle where the bore meets the face is therefore on two leaves' surfaces: a
partner set. Partner sets were `u128` bitmasks, and three sites wrote
`if p < 128 { 1u128 << p } else { 0 }`. So the slab's flip was dropped
silently, and every fragment of the bore beyond that circle got the wrong
inside/outside bit.

**How it was found.** A delta-debugging bisect over the subtracted leaves
showed that refusal depended on leaf count, not on geometry. Every refusing
subset had more than 128 leaves and every passing subset fewer. Moving the
slab to a position where it lies on no face (x = 200) made it construct.

**Fix.** A growable `LeafSet` bitset (`nary.rs`).

### 3.4 Why only this model

All three need an input feature the internal corpus lacks:
- more than 128 leaves in one boolean;
- a shape reused with both polarities;
- exact coplanar finishing cuts placed late in the tree (high leaf indices);
- exact tangencies that come from spec-table dimensions.

The internal corpus was developed together with the kernel. Rows were worked
on until they constructed, so they cover what the kernel already handled.
Refactors and performance passes were verified as "0 diffs across N rows".
That proves behaviour was preserved, latent limits included: the 128-leaf
cap was introduced with partner sets (f413bfe3) and carried unchanged
through a later performance rewrite (8058c84e) that reported 828/828 rows
identical.

### 3.5 The follow-up audit

Six read-only reviews covered:
- the CSG front end;
- R2 trace and contact;
- R3 arc reconciliation;
- R3 per-face arrangement;
- vertex and edge identity;
- R4 classification and R6 assembly.

Each reported finding was then re-read in the code or reproduced by running
it before being counted as confirmed. Results:

| # | Location | Defect | How confirmed |
|---|---|---|---|
| C1 | `truck123d/src/realize/leaf/mod.rs:2192` | Every placed copy of one fillet/shell result gets digest `revision + 1`, so interning merges copies at different positions. | Run: the union of two disjoint filleted boxes has the volume of one (991.416). |
| C2 | `incidence.rs:2113` `CurveGrid::new` | Edges whose bounding box spans more than 4096 grid cells are stored in no cell, so incidence lookups never find them. A sibling grid (`BoxGrid`) handles this with an `always` list. | Read |
| C3 | `incidence.rs:3540` edge-list merge | Same-id and exact-coincidence tests compare only against the first nearby point, so one id can be listed twice on an edge. | Read |
| C4 | `nclassify.rs:731`, `:869` R4 votes | The votes flip only `partner` and ignore `also`; propagation honours both. | Read |
| C5 | `membership.rs:119` `Region::build` | Point-membership face regions use the outer loop only, so a hole counts as solid face in ray parity. | Read |
| C6 | `float_cover/arc_postpass.rs:1600` `drop_duplicate_arcs` | Dropping a duplicate arc transfers its `partner` but loses its `also` entries. | Read |
| C7 | `face_arrangement.rs:3397` | A DCEL edge keeps the first arc that lands on it; a second arc with a different partner is dropped. | Read |
| C8 | `float_cover/trace_reconcile.rs:2595` and 4 copies | The "inward" direction of a face edge is oriented toward the vertex centroid, which is wrong for some edges of a non-convex face. | Read |
| C9 | `float_trace.rs` `common_root` (about 1915-1990) | A cubic section with a double root is accepted as tangent contact without checking for a further simple root in [0,1]. The whole pair is then skipped, so a real crossing is lost. | Read |
| C10 | partner-set masks | The 128-leaf truncation. | Fixed in 687fa6b4 |

One reported defect was refuted. "Filleting all 12 box edges produces a
faceted solid" measures exactly right (99821.074 for a 100x100x10 box with
r = 1), because that case is rewritten exactly in R0.

The roughly 35 unverified reports are listed in the companion audit,
grouped by authority.

---

## 4. Diagnosis: the recurring patterns

Every confirmed defect is one or more of these.

1. **A narrow representation that overflows silently.** A fixed-width mask, a
   single slot where a set is needed, or a size cap. Overflow becomes 0,
   `None` or "first wins", with at most a witness counter.
   (C1, C2, C3, C6, C7, C10)
2. **A special rule whose fallback is wrong.** A specialised rule declines a
   case it was not written for: non-convex, holed, two spans. The caller then
   runs the generic path, but the special rule exists precisely because the
   generic path is wrong there. (3.1, C5, C8, C9)
3. **One rule, several copies.** A question is answered in several places.
   When the question grows, only one copy is extended. Example: partner sets
   were added to propagation but not to the votes or the census. (C4)
4. **"Cannot decide" read as yes or no.** Helpers inside a stage return
   `Option`, `bool` or a default, which cannot distinguish "the answer is no"
   from "I cannot answer". (Several unverified items.)
5. **Mismatched tolerance scales.** Absolute millimetres sit beside
   scale-relative tolerances, which leaves dead zones where neither pass
   acts. (Unverified items.)
6. **Comments that overclaim.** Comments say "exact", "asserted at build",
   "identity, not distance" or "certified" where the code approximates or
   only counts. These mislead reviewers and later agents.

The common root is that **questions have no owner**. Before identity was
consolidated (the "identity by construction" work), every pass decided
"are these the same point?" by its own distance test, and that produced the
same class of bugs. Identity now has an authority. The questions below do
not.

---

## 5. Proposal

### 5.1 Five authorities

An **authority** is one module that owns one geometric question, with three
properties:
- **A complete answer type.** It can represent every case, including "cannot
  decide" with a grade. No caps or single slots where the domain is a set.
- **One implementation.** Every reader calls it. No private re-derivations
  remain.
- **A written contract.** Inputs, outputs, grade semantics, and what it
  refuses.

#### A1. Crossing set: "which leaves' sides change when you cross this 1-cell?"

| | |
|---|---|
| **Today** | A `partner: Option<usize>` slot plus an `also` side channel, carried separately through R2, R3 passes, the R3 arrangement and R4. Each pass must remember both. Lookups key `also` by segment id pairs that are renamed in between. |
| **Target** | A single `LeafSet` field (already in `nary.rs`) named for what it is, e.g. `crosses`. It appears on arcs, cell segments, fragment edges and R4 graph edges. There is one function, `crossing_flips(edge) -> &LeafSet`, used by propagation, both votes and the census. Merging two arcs unions their sets. A DCEL edge hit by several arcs unions them. |
| **Removes** | C4, C6, C7, and the unverified "also keyed by renamed ids", "one host leaf per edge pair" and "pending chords keep first partner" items. The class that produced C10. |
| **Contract** | The set on a trace 1-cell equals the set of leaves (other than the owner) whose surface contains that 1-cell and changes side across it. Tangent (touching) contacts are not in it; they are recorded separately as contact. |

#### A2. Face region: "is this uv point inside this face, and which side of this edge is the face on?"

| | |
|---|---|
| **Today** | Readers take `face.loop_()` (the outer loop only). Some assume convexity. One orients "inward" toward the vertex centroid. Several assume a [0,1]² parameter domain. |
| **Target** | One `FaceRegion`: outer loop plus holes, the actual uv domain, a signed-area orientation, and robust point-in-region and inward-normal queries with an explicit on-boundary result. Membership, the trim clips, coplanar imprint, seed enumeration, the planar "own edge" rule and the arrangement all read it. |
| **Removes** | C5, C8, the tangent-clip class (3.1), and the unverified items on holes, non-convex hosts and unit-square leftovers. |
| **Contract** | Every query returns `Inside`, `Outside` or `OnBoundary(edge)`, never a bare bool. Holes and non-convex loops are first-class. |

#### A3. Leaf identity: "are these two leaves the same solid?"

| | |
|---|---|
| **Today** | Digests are assembled per leaf kind. Placed rewrites use `revision + 1`, which ignores placement. `has_coincident_leaves` uses bit-exact struct equality. |
| **Target** | One digest computed from the leaf's construction recipe plus its full placement (matrix, mirror, scale). It is used by interning, coincident-leaf detection and caches. On a digest hit, compare the boundaries before merging, so a 64-bit collision cannot silently merge two leaves. |
| **Removes** | C1, the interning class (3.2), and the unverified coincident-leaf item. |
| **Contract** | Equal digest implies the same point set. Placement is always part of the key. |

#### A4. Point identity (exists; finish migrating to it)

The identity table already owns "are these the same vertex", deciding by
reason and recording a grade. The incidence edge lists and grids still decide
locally by distance, with "first match wins" (C2, C3), and two rename paths
can disagree. The target is that every rename or merge goes through the
table. Distance-only merges must record `Snapped` with the measured gap.

#### A5. Tolerance scale: "how close is close for this comparison?"

There should be one source of scale-relative bands, `scale_band(points, kind)`.
Every remaining absolute constant must either justify itself in a comment as
deliberately absolute (with units) or be migrated. This removes the
unverified dead-zone items (T-junction window versus point weld, bridge
versus border snap, absolute R4 fallback bands, the absolute 0.1 mm R6
repair).

### 5.2 Typed "unsupported" from special-case rules

Every specialised rule (contact typing, exact chords, planar fast paths,
coplanar imprint) returns one of three things:

```
Handled(result) | NotApplicable | Unsupported(reason)
```

- `NotApplicable` means the generic path is correct for this input.
- `Unsupported` means the case belongs to this rule but the rule cannot do
  it. The caller must then produce a typed refusal or an `Inconclusive`
  residual, never the generic path.

Auditing each existing `return None` in these rules into one of the two
outcomes is a mechanical task. It is also how C9 and the R2 items get fixed.

### 5.3 Honest labels at R6

R6 currently labels every assembly failure `Disproven / AssemblyNonManifold`.
Most are upstream inconsistencies. R6 should label them by what it can show:
- an inconsistency attributable to an earlier stage is `Inconclusive`, naming
  the stage and ids from the decision log;
- only a defect R6 itself proves is `Disproven`.

The R6 sub-tolerance repair (an absolute 0.1 mm vertex merge) must record a
`Snapped` grade on the result, and should check volume before and after.

### 5.4 Invariance tests

An invariance (metamorphic) test transforms an input in a way whose effect on
the answer is known, then checks the answer. Run each on every row that
currently constructs, plus the known-answer cases.

| Transform | Expected | Authority it checks |
|---|---|---|
| Add 150 tiny disjoint pockets far from everything | Volume drops by exactly the pockets' volume. No other change in face count or validity. | A1 (leaf-count scaling) |
| Rewrite every `A - B` as `A - (A & B)` | Same volume | A3 (interning) |
| Add a 0.3 mm slab exactly on an existing planar face and subtract it | Volume drops by face area x 0.3, within the grade's tolerance | A1, A2 (coplanar contact) |
| Union two copies placed far apart | Twice the volume | A3 (placement in digest) |
| Uniform scale by 1e-3 and by 1e3 | Volume scales by the cube; same construct/refuse outcome | A5 (tolerance scale) |
| Mirror the whole tree | Same volume; result valid | A2 (orientation), mirror paths |
| Permute the order of commutative operands | Same volume | First-match order dependence |

A failure is a bug unless it is a typed refusal that also occurs on the
untransformed input. "Constructs but wrong" is always a bug.

Of the three w16 bugs, the leaf-count and coplanar-slab transforms catch the
128-leaf mask, the `A - (A & B)` rewrite catches the interning bug, and the
placed-copies transform catches C1.

---

## 6. Plan

Each phase ends with the verification bar in section 8, and each commit
message records its evidence.

**Phase 0: instruments (first, short)**
- Repair the known-answer harness in the repository (see 8.2).
- Build the invariance harness (5.4) as a script over captured row trees.
  Record its baseline failures before any fix.
- Add witnesses where the audit found silent drops. Examples: a DCEL edge hit
  by arcs with different partners; `CurveGrid` oversize edges; partial cell
  lift loss. With these, a sweep shows how often each path is reached.

**Phase 1: A1 crossing set.** Replace `partner` + `also` with one `LeafSet`
throughout. Add `crossing_flips` and use it in propagation, both votes and
the census. Fixes C4, C6 and C7, plus the related unverified items.

**Phase 2: A3 leaf identity.** Placement-aware digests for every leaf kind,
including rewrites. Boundary comparison on digest hits. Fixes C1.

**Phase 3: A2 face region.** Holes, non-convex loops, real uv domain, and
three-valued queries. Migrate membership, the clips, imprint, seeding and the
"inward" computations. Fixes C5 and C8.

**Phase 4: A4 and A5.** Move incidence merges onto the identity table (C2,
C3). Consolidate tolerance scales.

**Phase 5: special-rule outcomes and R6 labels (5.2, 5.3).** Fixes C9 and
relabels R6.

**Throughout:** check each unverified audit item against the code when its
authority is worked on. Each is either confirmed (fix it in the authority,
with a test that fails before and passes after) or refuted (record why in
the audit document).

Rough size: each phase is one to three focused sessions. Phase 1 and the
invariance harness have the highest expected value: they close the most
confirmed bugs and find new ones mechanically.

---

## 7. Rules that apply to this work

Repository rules (see `AGENTS.md`); the important ones here:

- Kernel edits in `vendor/truck/**` and `truck123d/**` are allowed directly
  only under the in-session exception: the file `loop/IN_SESSION_EDITS`
  names the branch and the paths in scope. Otherwise they go through the
  packet loop in `loop/ORCHESTRATOR.md`. Work on the named branch, never on
  `main`.
- **Never loosen a gate to get green.** Never update golden images or
  performance claims to pass.
- **Build first, certify as coverage.** Construction may proceed on any
  grade. Reporting a grade higher than earned is forbidden.
- `truck_base::evidence` is frozen; add new vocabulary in an evidence-layer
  crate.
- Comments in code: no document paths, model names, build tags or histories
  of past failures. State what the code does and why.
- Decision sites log through `boolean::dlog::record(..)`, not `eprintln!`.
- Before deleting any directory under `target/`, run `git worktree list`.
  Some worktrees live there.
- Recorded performance numbers come only from `target/release/`.

---

## 8. Verification

### 8.1 Per change

- Build with the fast profile:
  `cargo test --profile quick --locked -p <crate> --lib <filter>`.
  Use a separate `CARGO_TARGET_DIR` if another build is running.
- Every fix gets a test that fails before and passes after. Prefer
  real-geometry fixtures: a captured tree in `truck123d/tests/fixtures/`
  loaded by a plain `cargo test`. Use synthetic unit tests when a solid
  cannot reach the path cheaply, and say so in the commit.
- Restore `truck123d/tests/realize_laws.proptest-regressions` after test
  runs. Proptest appends seeds to it.

### 8.2 Per phase (merge bar)

- `cargo fmt --all -- --check` and `cargo check --locked --all-targets`.
- **Library tests, compared A/B against the parent commit, not absolutely.**
  The suites carry pre-existing failures (at the time of writing:
  truck-shapeops lib has 8; truck123d `--tests --no-fail-fast` has 101).
  Report new failures and newly passing tests by name.
- **Known-answer set, A/B.** Build the `sweep_row` test binary for both
  commits:
  `cargo test --profile quick -p truck123d --test sweep_row --no-run`.
  Run `known.py EXE OUT.json [BASELINE.json]` and diff bins per case.
  - Baseline at 687fa6b4: 202 cases; 165 exact, 17 close, 18 refused, 2 wrong.
    The 2 wrong cases predate this work.
  - The repository copy of the harness is broken. `mem.py` and `known.py`
    point at a deleted worktree path, the grid scripts live in
    `.cache/known_assets`, and `cmp3.py` was never committed. Phase 0 fixes
    this.
- **Invariance harness:** no new failures; list newly passing cases.
- **Real rows:** the text-to-cad parts that construct must still construct
  with the same volume. Record the census in `loop/STATE.md`.

### 8.3 Diagnosing a failure

Start from the decision log, not ad hoc prints:

```
LOOK_DIAG=out.jsonl <run>
python scripts/diag.py refusal out.jsonl      # each refusal cell with its ids' history
python scripts/diag.py id out.jsonl 0x1b9     # one id across every stage
```

For refusals that depend on the input as a whole (as 3.3 did), use a delta
bisect over the leaves of the captured tree. Keep the leaves under suspicion
and drop the others, preserving tree structure. Treat `blend_rewrite` nodes
as opaque, because their handles name faces of their base.

---

## 9. Risks and open questions

- **Behaviour changes on the internal corpus.** The authorities will change
  results on rows that currently construct by accident. A/B every phase.
  Treat a row that moves from "constructs" to "refuses" as a finding to
  explain, not a regression to hide.
- **Performance.** `LeafSet` replacing a `Copy` u128 adds allocation on the
  rare non-empty case only. A region with holes costs more per query than an
  outer-loop polygon. Measure with release builds before and after (see
  `AGENTS.md`, "Performance work").
- **OCC semantic parity.** The adapter's `intersect(*tools)` may differ from
  OCC's grouped Common. Checking that needs an OCC run. Ask before running
  chained OCC booleans on large models: they have crashed the development
  machine.
- **Unverified items may be refuted.** One of the ten reports checked so far
  was wrong. Budget for checking before building on any unverified item.
- **Owner decisions needed:**
  - Should A3's digest change invalidate on-disk caches?
  - Should R6 relabelling (Disproven to Inconclusive) change how the loop
    tooling counts refusals?
