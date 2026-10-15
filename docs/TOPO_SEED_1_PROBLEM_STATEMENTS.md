# TOPO-SEED-1 — FORMAL PROBLEM STATEMENTS FOR THE HARD PACKETS

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Companion to the theorem spec and the integration map (2026-09-21). Purpose:
each hard packet's problem is stated formally enough that the algorithm can be
worked out offline, then implemented against the named landed machinery.
Notation follows the theorem: `F: X ⊂ R^4 -> R^3`, `Z_X = F^{-1}(0)`, `k_X` the
component count, the certified cone `C_X` and NLT witness `a` with
`|a·t| >= delta > 0` on the unit tangents of `Z_X`.

---

## P-TRACER — certified component tracing (NEW PREREQUISITE for Case C)

**Problem.** Given a leaf `X` and a certified SeedSet with exactly two
transverse boundary roots `p, q` (the gate's `k=1`/TraceReady verdict),
produce a certified description of the arc `gamma ⊂ Z_X` joining them:
an ordered sequence of certified points `x_0 = p, x_1, ..., x_n = q` with
`F(x_i) = 0` certified (each `x_i` enclosed by a Krawczyk-certified box on the
augmented square system `S_{a,c}` or the landed `certify_square4` machinery),
together with the EXIT EVENT: the hyperface of `dX` through which the arc
leaves and the exit point on it (bitwise-identical to the entry point of the
adjacent leaf across that hyperface).

**Soundness obligations.** (1) No step may leave `Z_X` (every certified box
intersects `Z_X`; the step chain is connected by certified overlap). (2) No
component branching may be silently dropped — the gate's `k=1` premise
guarantees a single strand, so a certified tracer is a linear walk, never a
search. (3) Termination: the walk ends at a certified boundary root; a step
budget exceeding the leaf's remaining budget is a typed UNFINISHED event, not
a guess.

**Deliverable.** `trace_arc(pair, X, p, q, budget) -> ArcEvent` where
`ArcEvent = { exit_face, exit_point_box, steps, certified }`. The machinery is
the landed Krawczyk predictor-corrector (the float Newton proposes along the
tangent; the interval step certifies; RADIUS-SELECT sizes the step).

**Open questions.** The predictor on near-tangential arcs (proposals=0 in the
trace means the float proposer fails — the certified interval arc-walker may
need direction from the NLT witness `a`, projecting the step onto
`{a.x = c}` slices, which makes each step a Case-F square solve).

---

## P-LEDGER — TOPO-3 (Case C): component accounting across leaves

**Problem.** The seed stage pays per LEAF; the theorem's section 8 demands per
COMPONENT. Formally: let `G = (V, E)` be the leaf adjacency graph of one
candidate pair (`V` = broad-phase leaves, `E` = pairs of leaves sharing a
hyperface — bitwise, the FACE-MEMO `FaceKey` discipline at leaf scale). Each
`v in V` carries content `Z_v` with the gate's component count `k_v`. A
component of `Z` crossing a chain of adjacent leaves is currently paid once
per leaf. Define the LEDGER: a per-pair event log `L` mapping hyperfaces to
certified arc events (the tracer's `ArcEvent`s). When leaf `v'` is seeded:

- if an event `(h, x_exit)` with `h` a hyperface of `v'` exists in `L`, AND the
  gate certifies `k_{v'} <= 1`, AND the incoming arc's parity reconciles with
  `v'`'s boundary count (`boundary_roots(v') == 2` with one already consumed by
  the incoming event), then `v'` is ACCOUNTED: its content is exhausted by the
  continued component; no independent seed search runs.

**Soundness obligations.** (1) Lemma 2 of the theorem: `k <= 1` plus one
already-known strand exhausts the leaf. (2) COMPLETENESS: every leaf with
`k >= 1` either receives an event or is independently seeded — the ledger must
never swallow an uncontinued component (the parity invariant of Lemma 4 is the
check: odd boundary roots are a loud refusal, never a skip). (3) CYCLES: a
component re-entering a leaf it already visited (closed contact spanning
several leaves) requires the ledger to close the cycle at the global
(component-graph) level, not per-leaf — the per-pair accounting must extract
components from the event graph, not from individual leaves.

**Deliverable.** A per-pair ledger object (the FACE-MEMO thread-local RAII
pattern is the scoping precedent), `register_event` / `query_event` keyed by
hyperface identity, an ACCOUNTED exit channel on `SeedCensus` (`ledger_accounted`
counter + trace), and the component-graph extraction for the pair verdict.

**Open questions.** Whether leaf adjacency should be computed eagerly (a
box-touching relation over the broad-phase leaves) or lazily (an event lookup
at seed time — exit points are bitwise-stable across the shared hyperface, so
a hash lookup suffices); whether ACCOUNTED leaves must still run the cheap
exclusion arm as a cross-check (recommendation: yes, one interval residual
evaluation, since `k <= 1` + incoming event should also imply the residual
accounting reconciles — a cheap invariant check that would catch ledger bugs).

---

## P-DEGREE — TOPO-4 (Case G): mod-2 degree existence

**Problem.** Given the augmented square system `S_{a,c} = (F, a.x - c)` on `X`
with the cone certifying at most one admissible root (the theorem's Case G
premise), decide `#S^{-1}(0) in {0, 1}` WITHOUT isolating the root.

**Formal requirements.** (1) Certify `0 not-in S(dX)`: interval evaluation of
the augmented 4x4 map over the eight hyperfaces of `X` — the landed face-solve
machinery applied to the augmented map (each face is a 4-dimensional box of
codimension 1; the interval enclosure of `S` there must exclude zero
componentwise). (2) Compute `deg_2(S, X, 0)`: the parity of the number of
certified sign-flip crossings of a scalar reduction, or an outer box
decomposition of `dX` fine enough that `det DS` has a certified constant sign
on each cell and the cell-adjacency sign graph's parity is decided. (3) Output
`deg_2 in {0, 1}` mapping to absence / exactly-one-root.

**Soundness obligations.** The degree is homotopy-invariant only while
`0 not-in S(dX)` holds along the homotopy — the certificate must be over the
boundary of the SAME box on which the count is claimed. The at-most-one
premise must be SCT-certified, not assumed.

**Deliverable.** `degree2(pair, S, X, budget) -> Option<u8>` (`None` =
uncertified). Machinery reuse: the face-solve enumeration for the boundary
evaluation; `krawczyk4` for `DS` nonsingularity per cell if the sign-graph
route is chosen.

**Open questions.** The certified boundary decomposition: a product-grid
decomposition of `dX` (refine until `det DS` is sign-stable per cell) is
straightforward but its cell count drives cost — the derived-radius/`64b`
calibration suggests each cell is cheap; measure. Whether the degree is ever
NEEDED given Case F: a certified directed slice already yields the root — the
degree only pays when root ISOLATION is expensive but existence is all the
seed contract requires. Decide after the routing counters show how often
Case F's Krawczyk certification fails while the cone still certifies at-most-
one.

---

## P-SUBDIV — TOPO-5 (Case H): the subdivision decision

**Problem.** Leaf-scale `Subdivide` verdicts currently fall through to the
dovetail. Two designs:

(a) **Bounded seed-local subdivision**: recurse the gate on the children of
the leaf (canonical widest-axis split, the landed `split_pair_box` rule) up to
`d_max` levels; a child resolving to `k=0`/`k=1` terminates; a child still
unresolved at `d_max` routes to the dovetail. Completeness: children cover the
parent (Lemma 7). The certified set can only grow (children either resolve
absence or feed the dovetail on the same geometry the dovetail would see).

(b) **Outer-loop routing**: the `Subdivide` signal escapes the seed stage and
the OUTER B&B moves the floor for that leaf. This changes the resolution-floor
semantics globally — the outer loop already subdivided to its floor; moving it
re-opens the floor discipline.

**The decision input** is the TOPO-1 routing counters: if leaves resolve after
1-3 subdivisions (near-tangential), (a) is cheap and wins; if a residue
persists at every depth (true tangency), (a) burns its budget and Case I is
the only exit — the counters measure exactly this.

**Soundness obligations for (a).** The atlas inheritance makes child premises
cheap (facts over ancestors are decisive for descendants); the recursion must
be budgeted (a child count ceiling, not an unbounded census — the
`multi_contour_sections` disease is the named anti-pattern); every unresolved
child at the ceiling feeds the dovetail (completeness unchanged).

---

## P-TANGENCY — TOPO-6 (Case I): second-order tangency admission

**Problem.** True tangency (osculating contact: the two surfaces meet with
equal first-order data) is invisible to first-order enclosures at EVERY
subdivision depth — the cone stays non-strictly-one-sided, `proposals=0` is
structural, and the dovetail burns maximum budget forever. Near-tangential
contact separates under subdivision (Case H resolves it); true tangency never
does. The packet must classify tangential contact by second-order data.

**Formal setting.** Near a tangential contact `x*`, both surfaces are graphs
over the common tangent plane. Construct, on a box `U` in the shared 2-D
parameter domain, the scalar difference

```
q(x, y) = f(x, y) - g(x, y),
```

where `f, g` are the two surfaces' graph representatives. The contact set is
`q^{-1}(0)`. The packet's devices:

1. **The graph-frame certificate**: the projection onto the common tangent
   2-plane is a diffeomorphism on the contact set over `U` — certified by the
   normals staying within a cone of the mean normal (a `NormalCone`-style
   fact; the atlas's decisive-ancestor inheritance applies).
2. **Certified Hessian enclosures** `D^2 q(U)` — a NEW interval device:
   second derivative bounds of the composed patches (the Bernstein patch
   machinery's second-order coefficient bounds; `FactKind` gains a `D2`
   kind).
3. **The convexity certificate**: `D^2 q >= mI > 0` (or `<= -mI`) over `U`
   — interval spectral bounds on the symmetric Hessian (Gershgorin; the
   landed `sign_definite_hull` margin pattern in 2-D).
4. **The stationary point**: interval Newton on `Dq = 0` (a 2x2 square
   system — `krawczyk` applies directly) encloses the unique stationary
   point `x*` (unique by strong convexity).
5. **The classification**: `q(x*) > 0` (outward-rounded positive) implies
   `q > 0` on `U` — ABSENT. `q(x*) < 0` with `q > 0` certified on `dU`
   implies exactly one closed contact component (an oval) in `U`. Any
   hypothesis that fails to certify returns UNRESOLVED — never a false
   first-order certificate.

**Soundness obligations.** The graph reduction must be certified (a bad frame
silently changes the contact set — this is the packet's central risk); the
oval's downstream consumption needs a typed terminal (a closed contact
component is a NEW outcome class for the seed vocabulary — the tracer cannot
trace a loop; the boolean stage consumes ovals differently from arcs).

**Open questions.** The graph-frame construction where the two normals are
near-parallel to each OTHER (the tangential case by definition) — the frame
must come from the cone's certified one-sidedness or from the patch tangent
planes individually; whether `q > 0` on `dU` is certifiable with the landed
face-solve machinery (it is a 2-D analogue: four edge evaluations of `q` —
new but small); whether the corpus's tangential contacts are isolated points
(Case I applies) or 1-D tangential curves (the contact set degenerates —
neither first- nor second-order devices terminate it; a typed refusal is the
honest terminal and the dovetail's budget is the cost of knowing that).

---

## Dependency and decision summary

```
TOPO-1 (gate + counters)  --measures-->  P-SUBDIV decision (H vs I)
TOPO-2 (Case F slice)     --needs-->     P-TRACER? no: leaf-local
TOPO-3 (ledger)           --needs-->     P-TRACER (events) + gate k<=1
TOPO-6 (tangency)         --needed iff--> counters show depth-persistent
                                          NoLoopUncertified residue
```

The counters from TOPO-1 are the decision instrument for P-SUBDIV and
P-TANGENCY; P-TRACER gates P-LEDGER. Nothing here blocks TOPO-2 (Case F is
leaf-local and its machinery is landed).
