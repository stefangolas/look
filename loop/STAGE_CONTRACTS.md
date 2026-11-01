# Stage contracts — what must be true of the geometry for each stage to pass

Written 2026-11-01 (orchestrator, owner request: "what can we prove wherein
if such and such is the case, then this stage will pass?"). Companion to
`loop/POSSIBILITY_ATLAS.md` (the bins) and spec §18–§19 (the theorems).

Each stage Rk has a **pass theorem**: if hypotheses H hold on the data, the
stage passes and its output is correct at the stated grade. Each hypothesis
is bound to a measurement, with its status on f1/monocoque (`skin − cavity`;
leaf 0 = skin, 2920 netted faces; leaf 1 = cavity, 1088):
**HELD** (measured true), **VIOLATED** (measured false), **UNMEASURED**.
The contrapositive matters as much as the theorem: when a stage refuses,
the theorem names which hypotheses could be false, and the measurement
picks one.

## The finding in one paragraph

One invariant shows up under four names in four stages:

**I-SEED: every point where a trace arc meets an authored edge has one
model-space position and one identity, and both faces that share that edge
use them.**

It is T0(b) in R1, the cover's consistency in R3, assumption A1 in R4's
lemma (via the slits), and weld condition W2 in R6. On mono it is violated
twice:
- at the 2 slit ends, where the authored edge is a spline on the surface
  but a chord in the polygon boundary (0.335);
- at 356 cap-incident edges, where the cap is a planar triangle net
  bounded by chords while the band is bounded by the spline (up to 126).

The G-line packets each tested one stage's symptom of it. The edge-curve
design (one edge object carrying its curve, referenced by both faces, as
in OCCT) would make I-SEED true by construction for all four stages at
once. That is the strongest "if X then pass" available. What we cannot yet
prove is that I-SEED is the only cause of the slits (M1 below).

## R1 — leaf (`check_leaf`)

**Pass theorem.** The leaf is a closed, oriented 2-manifold whose faces
meet along shared edges if:
- (R1a) the face graph is closed with Euler characteristic 2;
- (R1b) the orientation is outward;
- (R1c) T0(a), corner gap: `max |S(loop_uv[k]) − v_k| <= tau_in`;
- (R1d) T0(b), side gap: each shared edge, evaluated from both faces'
  surfaces, agrees within tau_in.

| H | measurement | mono |
|---|---|---|
| R1a | GM-1 | HELD (both leaves Euler 2, no duplicates) |
| R1b | signed volume | HELD |
| R1c | G-8 L2 | HELD (<= 6.9e-13 on all 4,008 netted faces, after G-8) |
| R1d | G-8 H4 census | **VIOLATED**: 238 of 5,774 skin edges (max 126.1) and 118 of 2,136 cavity edges (max 29.2), all cap-incident (band–cap ring edges: the cap's triangle net is the chord; cap–cap: the net's diagonal is a quadratic in uv) |

**Consequence (Lemma W, watertightness).** If R1d fails by gap g along
edge e, then ∂L has a hole of width up to g along e. Two downstream
effects:
- ray parity is undefined for rays through the hole;
- the divergence-theorem volume misses the hole's flux. For a planar sliver
  between chord and spline in a cap plane at offset d from the origin,
  |ΔV| = d · area(sliver) / 3.

So R1d is not cosmetic. It bounds how wrong R4's ray tests and R7's volume
can be near the caps. **M6** measures that bound.

## R2 — contact / trace

**Pass theorem (the G-2D trace is the full intersection).** The traced
arcs are exactly ∂L0 ∩ ∂L1 if:
- (R2a) contact is transversal along every arc interior;
- (R2b) there are no coincident 2-cells;
- (R2c) every component of the intersection crosses an authored edge, so
  seed-to-seed tracing reaches it (no closed loops interior to a face
  pair);
- (R2d) points where 3 or more boundaries meet are 0-cells (seeds), never
  interior points of an arc.

| H | measurement | mono |
|---|---|---|
| R2a | GM-1 sampled min angle 80° | HELD, FloatDecided (sampled; no certified lower bound: **M4**) |
| R2b | GM-1 | HELD |
| R2c | none | **UNMEASURED.** A closed intersection loop inside one face pair would be silently missing. **M2** |
| R2d | G-2 trace `degree_hist=[2=154,3=4]` | **UNMEASURED**: 4 seeds of degree 3 are unexplained (triple points? two arcs ending on one seed?) |

## R3 — split (float cover, DCEL, identity lift)

**Pass theorem.** The per-face arrangements lift to one consistent cell
complex of ∂L0 ∪ ∂L1 (every fragment an open disk, every 1-cell shared by
exactly two fragment sides) if:
- (R3a) in every face's uv, each arc ends on the boundary or on another arc
  (no free end);
- (R3b) the arcs are simple and pairwise meet only at 0-cells;
- (R3c) I-SEED: an arc endpoint on authored edge e gets the same identity
  from both faces of e;
- (R3d) the cover's identity assignment (exact bit equality of model
  coordinates) is applied to points that were computed once, not computed
  separately on each side.

| H | measurement | mono |
|---|---|---|
| R3a | GM-3B L3, boundary-inclusive | HELD (all 316 uv-side arc ends have DCEL degree 3) |
| R3b | GM-3 (no duplicate arcs, not periodic) | HELD |
| R3c | GM-3B: 132 of 316 arc ends are E2 (gap to the authored polyline > tau_in; 36 of them 6.4–25.6 units) | **VIOLATED at the 2 slit ends; unknown why not at the other 130** |
| R3d | code reading (`canonical_cell_identity`) | **VIOLATED by design**: identities are bit-equal model coordinates, so two computations of "the same" seed that differ by 1 ulp are two identities |

**Open: why only 2 of 132 E2 ends slit.** That fact discriminates between
mechanisms, and nothing has used it yet. **M1** does.

## R4 — classify (T3 propagation, spec §19.3)

**Pass theorem (Lemma T3, n leaves).** If:
- (A1) fragments are open 2-cells off the other boundaries;
- (A2') each trace cell lies on exactly one J(e), transversally, with
  triple points as 0-cells;
- (A3) authored 1-cell interiors are off the other boundaries;
- (A4') each component has a seed whose swept enclosure misses the other
  leaf;

then propagation has no cycle conflict and every label is the true χ.

| H | measurement | mono |
|---|---|---|
| A1 | slits_dropped = 158; GM-3 C1: the conflict cycle crosses slit face 140 and the conflict fragments share identities with the slit chains | **VIOLATED** (at the slits) |
| A2' | R2a + R2d | FloatDecided / R2d unmeasured |
| A3 | GM-1 no coincidence; no arc runs along an authored edge | HELD (FloatDecided) |
| A4' | RZ-66 enclosures | HELD, Certified |

**Prediction.** slits = 0 ∧ A2' ∧ A3 ⇒ no T3 conflict ⇒ R4 passes.

**The gap the theorem does not close.** The cycle check is a necessary
condition only. It checks the cycle space of the fragment graph, but a
wrong flip on a spanning-tree edge (one that lies on no cycle) propagates
silently. "R4 passes" is therefore not evidence that the labels are
right. GM-3 L5 sized the stakes:
- the at-risk component has 1,196 fragments and 22.5% of the cut's
  surface area;
- the 3-axis point labels are 723 true and 473 false.

A wrong tie-break there misclassifies up to a quarter of the cut. **M3**
is the independent check that turns "passes" into "correct, with
evidence".

## R5/R6 — assemble

**Pass theorem.** The kept fragments assemble into a closed, oriented
shell if:
- (W1) every arc vertex is shared across the two operands;
- (W2) every seed vertex lies on both faces of its edge (this is I-SEED
  again);
- (W3) each result edge is used by exactly two kept fragment sides with
  opposite orientation.

| H | measurement | mono |
|---|---|---|
| W1, W2 | none | **UNMEASURED.** They are properties of R2/R3 output, so they can be measured now, without R4 passing (**M5**) |
| W3 | follows from W1, W2, A1 and correct labels | — |

Known elsewhere: the G-3B certified-path regression (`foreign_ids=3884`)
is a W1-class failure on another row.

## R7 — volume vs REF-1 (608,993,432.7)

**Faceted (G-3 skeleton) result.** R6 mints Line carriers (§18.2). The
volume error is bounded by the proxy deviation: Σ over result faces of
|V(surface patch) − V(fan)|. GM-1 measured fan deviation up to 14.7. At
REF-1's relative tolerance 1e-4, that is 6.1e4 units. Whether the faceted
cut can pass at all is computable from the leaves alone, before any
boolean (**M6**). My expectation is that it cannot, which supports §18.2:
judge the faceted cut on topology, and judge volume only after G-7.

## Missing measurements, ranked

| # | measurement | closes | cost |
|---|---|---|---|
| **M1** | **The slit discriminator.** For all 132 E2 arc ends: the end's authored edge, the two faces sharing it (band/cap, which partner leaf face), whether each face computes the seed on the curve or the chord, the identity each side assigns, DCEL degree, and whether a slit chain uses it. Bins: Q1 the two faces compute the seed differently (curve vs chord); Q2 cap-incident edge; Q3 seed within tau_in of a vertex (snapped to the vertex on one side only); Q4 a degree-3 seed (R2d); Q-OUT. The variable that separates the 2 slit ends from the 130 non-slit ends is the mechanism. This is GM-3C, sharpened: it uses the population, not one face. | R3c, the stall | ~1 worker hour |
| M2 | **Trace completeness.** Count edge–face crossings both ways and compare with seeds; check each arc's ends; flag face pairs whose enclosures overlap with no arc (a candidate closed loop). | R2c | small |
| M3 | **Independent label oracle.** For every fragment: propagated label vs 3-axis point-in-solid vs the OCC reference STL. Run it whenever R4 passes, and make it a standing gate. | R4's silent-error gap | small (GM-3 L5 already has the code for one component) |
| M4 | Certified transversality per arc (interval normal cones) | promotes A2' from FloatDecided | medium |
| M5 | W1/W2 on the current cover | R6, before R4 passes | small |
| M6 | The leaves' facet-volume defect, and the cap-sliver flux (Lemma W) | R7 feasibility; the cost of R1d | small |
| M7 | **Run-to-run determinism** of the realize pipeline and the fold path (two fresh processes, byte-identical) as a standing check | implementation hypothesis I-ISO (below) | small |

M1, M3 and M5 can be one measurement packet; they read the same structures
GM-3/GM-3B built (`slit_census`, `r4_conflict_site`, the gm3b triples).

## Implementation hypotheses (what the fold bug taught)

The fold bug (FV-1) shows a gap in all of our theorems. Theorem 8B (union of
disjoint components = sum of their unions) is correct. The code also
assumed, without stating it, that each component's sub-fold depends only on
its own operands (**I-ISO**). That was false: state left by one sub-fold
was read by the next, and a hash order made it happen in about half of
processes. No test ran the same input twice.

Every pass theorem above has implicit implementation hypotheses of the
same kind:
- **determinism:** the same input gives the same output in any process;
- **isolation:** a sub-computation reads only its inputs;
- **key completeness:** a memo key encodes everything its value depends on.

They belong in the atlas as a standing layer, checked by M7, and every
packet's done-when should include a two-process run.

## Recurring entities (mono)

| entity | where it recurs | what we know |
|---|---|---|
| cavity (leaf 1) faces **140 / 153** | GM-3 slit chains, GM-3B L1/L2, G-8 H3 | A mirror pair across y = 0 (residual 8e-12); one slit chain each, 79 segments, row S7. Partners: skin faces 1323/1324 (1256 at the other end). End 0 is on a straight station-to-station side (exact). End 1 is on the section spline span, authored edge **182–183**, chord sagitta 0.335. Not caused by the transposition (G-8). |
| cavity face **139** | the R4 conflict since G-3C2 | Fragments **3993** (a 2.2-unit² sliver, uv area 0.0019) and **3992** (1,312 units²), separated by trace cell (…983, …825). Both propagation paths start at fragment 2866 and arrive through faces 13 → 55 → 97 → 139 (left) and 56 → 98 → 140 → 139 (right). Face and vertex ids step by 42: the cavity is a lofted band of 42 vertices per station, and 139/140 are in band 3. |
| cavity grid vertices **140, 182** | both conflict paths cross authored sub-cells [140, seed] and [182, seed] | the two ends of the slit geometry |
| skin cap-incident edges (238) and cavity cap-incident edges (118) | GM-1 (outliers 123–126: cavity face 869, skin around vertex 2855), then G-8 H4 (max 126) | Seen before G-8 and still there after it, so not the transposition. Cause: the cap is a triangle net of chords. **Unknown: whether any trace arc touches them** (M1, Q2). If none does, they do not block R3/R4 on this cut, but they do bound R7 (Lemma W). |
| **132 E2 arc ends** on 88 faces (64 "free" under the arc-edge reading) | GM-3B L3 | The same geometric class as the slit ends, but only 2 of them slit. M1 asks why. |

Minor: the R4 refusal is labelled `stage: R2` while its evidence says
`residual: "R4-classify"`. That is a labelling inconsistency in the
refusal; fix it in passing in the next R4 packet.
