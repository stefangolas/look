# BC theory problems — offline work for an external theory worker

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

*Written 2026-10-09. These are the open theory/design questions across the
boolean-construction packet roadmap
(`docs/BOOLEAN_CONSTRUCTION_BUILD_SPEC.md`,
`docs/BOOLEAN_CONSTRUCTION_PACKET_SET.md`) that can be resolved WITHOUT the
repository or a machine: pure mathematics, case analysis, and contract
design. Each problem is self-contained (needed type signatures are inlined)
and states its deliverable and acceptance criteria. The governing formal
document is `docs/FORMAL_SYSTEM_BREP_GENERATION.md` (FS); where a problem
cites FS sections, those sections are the axioms. NORMATIVE context: the
boolean path uses backward-error semantics — a delivered result carries the
certificate that it is the exact boolean of inputs perturbed by at most
tau_in (FS 0.1); decisions are graded certified / snapped / float-decided;
measurements never gate decisions.*

---

## T1 — Trim-curve representation and fidelity certificates (REP-CRV-001 instantiated)

**Serves:** BC-050 (emitting kept fragments as output faces). Highest
priority.

**Frozen context.** A spline face carrier is
`SplineFaceCarrier { surface: BSplineSurface<Vector4>, periodicity:
{Open, ClosedU, ClosedV, ClosedUV}, tolerance: f64 }` (truck-geometry).
The intersection pipeline produces, per face pair, components that are
**parameter-space polylines on BOTH faces**: a list of `(u,v)` samples per
face, optionally with a certified box per node, plus a `closed` flag. A
kept fragment must become an output face of the truck data model
`Face<Point3, Curve, Surface>`: boundary wires of edges carrying 3D
`Curve`s, with the face's own `Surface` evaluating containment via
`search_parameter` (which exists on `BSplineSurface`).
`BSplineSurface` supports `add_uknot`/`add_vknot` (knot insertion both
directions).

**The questions.**

1. **Representation.** Which representation should a trim edge use:
   (a) a 3D B-spline curve interpolating the traced world-space samples,
   evaluated against the face surface via `search_parameter`; (b) a dual
   representation (3D curve + parameter-space pcurve per coedge);
   (c) something else? State the decision criterion in terms of: fidelity
   to the true intersection curve, evaluation cost during later booleans
   (search_parameter is iterative and uncertified), robustness at seams,
   and the FS 6.3 arrangement-label-preservation requirement.
2. **The sampling theorem (REP-CRV-001).** Given the traced samples and
   the certified per-node boxes, construct the adaptive interpolation:
   how many/which additional samples must be taken so that the
   interpolating B-spline's distance from the true intersection curve is
   bounded by a certified tube? Deliver the bound as a theorem: control-
   polygon (hull) bound over each span in terms of the curve's second
   derivative estimates on that span, the sampling density, and the
   refinement rule when the bound is violated. State what is certifiable
   from interval boxes alone vs what needs a Lipschitz/derivative
   assumption, and how the certificate is discharged per span.
3. **Same-parameter certificate.** FS 6.2 requires (invariant 4) that the
   same-parameter correspondence between the 3D trim curve and the
   surface holds over the WHOLE span, not just at nodes. Give the
   construction: the certificate that `search_parameter` (or its
   replacement) tracks one regular branch of the parameterization, per
   span, with the one-sheet condition (iv-b) discharged on the
   interpolation's own cells.
4. **Windowing vs trimming.** Knot-insertion windowing (box regions) is
   exact and cheap but cannot express non-box trim regions; boundary-wire
   trimming is general but relies on T1.1-T1.3. Deliver the composed
   recipe for an output face: when to window (subdivide to Bezier
   patches first?), when to trim, and how the two compose so that every
   output face satisfies P3 (backward fidelity) with a named certificate.

**Deliverable.** A design note (4-8 pages): the representation decision
with rationale; Theorems T1.2/T1.3 with proofs or explicitly-flagged
assumptions; the composed windowing/trimming recipe; the exact Rust-visible
API of the emitted face (constructor signatures over the frozen types).
**Acceptance.** Every FS 6.2/6.3 obligation maps to a named theorem or a
flagged assumption; the API is implementable against
`BSplineSurface` + `add_uknot`/`add_vknot` + `search_parameter` as
described; at least three worked examples (a loop inside the domain, a
loop crossing a seam, a loop wrapping the full period).

---

## T2 — Seam and periodicity case analysis for closed-section spline faces

**Serves:** BC-050 (mono's skin and cavity lofts are closed sections).

**Frozen context.** As T1, plus: the splitter's parametric machinery
already unwraps periodic parameters with the convention "unwrap onto the
branch of the previous value" (a monotone-continuation unwrap), and the FS
8 periodicity contract requires that a seam edge appears TWICE on one face
(coedge-level doubling).

**The questions.**

1. Enumerate the complete case table for a trim loop on a closed-u (and
   closed-v) B-spline face: loop entirely inside the opened domain; loop
   crossing the seam once; crossing twice; the loop IS the full period
   band; nested loops; a loop touching the seam tangentially. For each
   case: the wire construction (which vertices split/duplicate at the
   seam), the coedge pairing (which edge instances pair across the seam
   vs across the trim), and the orientation bookkeeping.
2. The unwrap interaction: the traced (u,v) polyline arrives in raw
   parameter space (values may jump by the period between consecutive
   nodes). Specify the canonical unwrap rule for trim loops (anchor +
   monotone continuation + explicit closure test), its failure cases
   (aliasing: two true crossings within one sample interval), and the
   detection rule for each failure.
3. The emitted solid's validity: for each case, what must the coedge
   structure satisfy so the FS 1.1 link invariants and Euler check pass
   after assembly (i.e., what does the case table owe the P1 gate)?

**Deliverable.** The case table (exhaustive, with a diagram-class
description per case), the unwrap rule with its aliasing analysis, and a
pre-registered test-fixture list (per case: the input loop, the expected
wire/coedge structure, the expected P1 outcome).
**Acceptance.** The case set is provably exhaustive over {closed-u,
closed-v, closed-UV} x {loop topologies}; every case names its P1
obligations; the fixture list is concrete enough to implement directly.

---

## T3 — The spline contact-event contract for the shapeops splitter

**Serves:** BC-050 (the lift/contact arms).

**Frozen context.** The pipeline entry is
`split_fragments(shell_a, shell_b, events: &[ContactEvent], tol) ->
FragmentMesh`, where

```rust
struct ContactEvent { record: ContactRecord, lhs: StratumRef, rhs: StratumRef }
enum ContactLocus { Coincident, Analytic(..), Point(Point3),
    BoundedCurve { curve: ExactCurve, t_range: (f64,f64) },
    ValidatedBranchCover(BranchCover) }   // BranchCover { points: Vec<Point3>,
                                          //   singular_boxes: Vec<Box3>,
                                          //   unresolved_boxes: Vec<Box3> }
enum StratumRef { Face { solid, index }, Edge { solid, face, edge } }
```

The splitter's internal machinery is parametric (2-D polyline loops,
clipping, periodic unwrapping, containment screens) and is to be consumed
UNCHANGED. The spline x spline seam (implemented separately) returns
per-pair components: parameter-space polylines on both faces + optional
certified boxes + closed flags.

**The questions.**

1. Which `ContactLocus` form(s) must the spline arm emit so the splitter
   reconstructs trim loops from them? `ValidatedBranchCover` carries
   WORLD points only — is that sufficient for the splitter's parametric
   loop building, or is a new arm carrying the (u,v) polylines required?
   Decide, and specify the exact mapping (which fields carry which
   tracer output; how the two faces' polylines co-reference).
2. The event segmentation: one traced component crossing several face
   pairs must be SPLIT into per-pair events with consistent endpoints so
   the splitter's loop closure works. Specify the segmentation rule and
   the endpoint-sharing convention (down to which entity owns the shared
   sample).
3. Determinism and ordering: the existing pipeline's canonical order is
   `(index_a, index_b)` ascending per screen. Specify the spline events'
   ordering so it composes with that (the tracer works per pair; the
   splitter must see a deterministic stream).
4. FE/EF/EE classes: which of these survive for spline operands (edge
   curves are interpolated 3D splines; vertices are points) and what does
   each emit?

**Deliverable.** A contract note: the locus decision with rationale, the
segmentation and endpoint-sharing rules, the ordering specification, and
the per-class emission table. **Acceptance.** A reader could implement the
arm without reading the tracer; every splitter consumption path for the
new events is named; determinism is argued, not asserted.

---

## T4 — Certified ray crossing and the ImplicitField view for spline patches

**Serves:** BC-060 (the classification route decision and its fallback).

**Frozen context.** Classification seeds fragment bits by (i) arrangement-
cell containment (the primary route; no ray oracle needed), or (ii) the
canonical seed-and-propagate path, which requires
`surface_ray_crossings(surface, p, d)` — per-type certified ray crossings —
and a 14-direction admissible-ray set (CLS-SEED-001: certified interval
separation). Separately, the evidence layer's `cover_branch(f1, f2: &impl
ImplicitField, domain: &Box3, tau, budget) -> BranchCover` consumes any
pair of implicit fields.

**The questions.**

1. **The ray oracle.** Given a ray (p, d) and a tensor-product B-spline
   patch (clamped, degree (p_u, p_v), control points with homogeneous
   weights), give a certified algorithm for all crossings of the ray with
   the patch within a domain box: the interval-arithmetic formulation
   (subdivision on which variables, the exclusion test, the existence
   test), its termination argument, and the failure mode that maps to the
   typed `NumericallyUnresolved` witness. State the cost model
   (interval evaluations per crossing as a function of degree and depth).
2. **The ImplicitField view.** Is there a natural implicit field for a
   trimmed spline face that `cover_branch` could consume — e.g. the
   signed "side" function of the face's carrier extended to the ambient
   box — and what are its regularity properties along the discriminant?
   If the field is only piecewise-definable or non-regular at the seam,
   state the exact limitation and whether `cover_branch`'s subdivision
   handles it (FS 9.2's classify-before-solve discipline).
3. **The route decision rule.** Given the two, deliver the decision
   procedure BC-060 should implement: under what conditions the cell-
   containment route suffices (no ray oracle), and the precise fallback
   trigger.

**Deliverable.** The certified crossing algorithm with termination and
cost, the ImplicitField analysis, and the route decision rule.
**Acceptance.** The crossing algorithm handles the homogeneous (rational)
case (the corpus lofts carry Vector4 weights); the failure modes are
typed, never silent.

---

## T5 — Materiality lemmas for the boolean decision classes

**Serves:** BC-060/S9 (the decision discipline's proofs), and the D7 rule.

**Frozen context.** Backward semantics (FS 0.1): result = exact boolean of
input perturbed by <= tau_in. Decisions: crossing-vs-tangent (contact
order parity, FS 12: a tangential arc never flips membership), fragment
membership, coincident material state. D7: a decision made in float
without proof is permitted if the ledger records it (the row ships as
`constructed_with_notes`).

**The questions.** For each decision class below, prove the
backward-promotion lemma: "deciding the class for an input within eta of
the exact configuration yields an output within tau_in of the true
boolean, provided [conditions]", or show the conditions fail and name the
residual risk:

1. crossing-vs-tangent for a transversal pair with certified margin m >
   0 (the easy case — state the margin-to-perturbation inequality);
2. the snap case: an input within eta <= tau_in of exact tangency,
   replaced by the exactly-degenerate pair and decided symbolically
   (TAN-SNAP-001) — the lemma that the symbolic decision's output is
   within tau_in of the true boolean of the ORIGINAL input;
3. membership of a fragment whose witness pair sits within eta of the
   boundary (the `lo = -w, hi = 0` cell class: counts fully or not at
   all);
4. coincident material state for two faces within eta of coincidence
   (FS 13.1's m_R^- != m_R^+ rule under perturbation);
5. the float-decided case: what (if any) conditions make an UNPROVEN
   float decision's output the exact boolean of SOME input within
   tau_in — i.e., when is float deciding a legitimate backward step
   rather than a coin flip? This is D7's theoretical basis and its most
   important answer: it tells the owner when `constructed_with_notes`
   is epistemically safe.

**Deliverable.** Five lemmas with proofs (or precise impossibility
statements), each with the conditions under which it holds and the ledger
fields it obliges.
**Acceptance.** Lemma 5 gives a decidable (checkable-at-runtime) condition
or an explicit statement that none exists; every lemma names its
tau_in/eta relationship.

---

## T6 — Chain composition for n-ary fuse under backward budgets

**Serves:** BC-070 (mono's cut -> 16-tool fuse -> group; EC's >= 6 chained
cuts).

**Frozen context.** Binding design choice: carriers stay exact across the
chain; only trims are approximated, and they are RECOMPUTED from the exact
carriers at every operation — so tau_rep does not compound. Two conditions
propagate separately: topological (eps_i < m_i at every step, m_i the
minimum margin used to decide step i) and metric (eps_{i+1} <=
omega_i(eps_i) + tau_rep,i, only consulted when a policy demands a forward
bound). The n-ary material-state rule (FS 13.1) uses the four-witness
algebra (MaterialState4 = two 2-bit side signatures; meet/join/difference
are coordinatewise bitwise).

**The questions.**

1. **Fold-order invariance.** For the n-ary fuse implemented as a fold of
   binary booleans (FUSE(a, t1) then FUSE(., t2) ...), does the
   material-state algebra guarantee the same RESULT SOLID (up to
   isotopy, FS 6.2) for every fold order, within budget? If yes, prove
   it from the 5.4/5.5 algebra; if no, characterize the orders that
   differ and the bookkeeping that detects it.
2. **The n-ary alternative.** Under what conditions is a true n-ary
   evaluation (all 16 tools against one arrangement) cheaper or safer
   than the fold? The corpus's tools are spatially local (each boss
   touches the tub locally, pairs are few) — does locality make the fold
   order-independent in practice, and can that be stated as a theorem
   with a locality hypothesis?
3. **The stability cell across a chain.** Instantiate FS 18's two
   conditions for the concrete mono chain: which margins (m_i) exist at
   the cut step and each fuse step, what epsilon the cut's output carries
   into the fuse, and where the topological condition can fail first.
   The deliverable is the ledger schema's chain fields made concrete:
   per step, which quantity is recorded and what the failure named
   `CompositionMarginExhausted` looks like.
4. **tau_in accounting.** Confirm or refute: with carriers exact and
   trims recomputed, the chain charges tau_in PER OPERATION (each op's
   snaps charge fresh), so a K-op chain consumes at most K * tau_in total
   input perturbation but never compounds representation error. If
   refuted, give the correct accounting.

**Deliverable.** The invariance/locality theorems, the concrete chain
instantiation, and the accounting statement. **Acceptance.** The mono
chain (cut -> 16 fuse -> group) is worked end to end as an example.

---

## T7 — Spine continuity for facet_sweep adapters (rim bead, hoop)

**Serves:** BC-080. Small.

**Frozen context.** `facet_sweep<S: SpineCurve>` and
`facet_sweep_certified` exist; `SpineCurve` implementors include
`PolylineSpine { vertices: Vec<Point3> }` (segment i joins vertex i to
i+1), `LineSpine`, `Spine`, and two PH/RMF curve types. The rim bead path
is a 41-station polyline around the cockpit opening with rounded plate
sections per station; the roll hoop is an arch polyline with a chord
profile.

**The questions.** What regularity does `SpineCurve`'s contract require
(tangent continuity? a well-defined frame at vertices?), do the polyline
spines satisfy it (or does the sweep tolerate corner frames — the corpus
wants sharp corners at the bead's tail), and what is the certified
variant's additional obligation? Deliver: the adapter specification for
the two paths (which implementor to use, what frame convention at
corners, the section-plane rule), and any obstruction that would force a
resampled/arc-blended spine instead.

**Deliverable.** A short note (1-2 pages) + the adapter signatures.
**Acceptance.** The adapter spec is implementable against `PolylineSpine`
as-is or names the exact gap.

---

## T8 — Deviation-bounded tessellation of trimmed spline faces (DEFERRED until I2 measures)

**Serves:** BC-090/BC-100; the `ConstraintInsertionIncomplete` risk and the
EC ceiling.

**The questions.** For a face whose surface is a B-spline patch and whose
boundary wires are interpolated trim curves (T1's representation): (1) the
deviation bound of a boundary-following triangulation vs the true trimmed
region — how the surface deviation bound and the trim-curve tube bound
compose; (2) the sliver rule: a bounded-aspect-ratio guarantee for the
triangulation of thin trimmed regions, or an explicit statement that
slivers are unbounded and the mitigation (pre-splitting thin regions at
the splitter, i.e., a splitter-side fix); (3) whether tessellation can be
certified to render tolerance (P5) per-face, and the per-face cost model.

**Deliverable.** The composition theorem + the sliver analysis.
**Acceptance.** Gives BC-090 either a certified tessellation recipe or a
named splitter-side preprocessing requirement. Do not start before I2's
measurements exist (the problem may dissolve).

---

## T9 — The ssi4 form question (BC-030's A/B arm; low priority)

**The questions.** The tracer backend answers with parameter polylines +
certified boxes. The alternative backend is truck-certified's
`ssi4::certify_restricted_pair` over `FForm`/`Ssi4Parameters`. What is
the conversion from a `BSplineSurface<Vector4>` face carrier (clamped,
homogeneous) to ssi4's expected form, what are the conversion's error
bounds, and is the restricted-pair entry expressible for two full faces
or only per chart box? Deliver the conversion theorem + the per-chart
decomposition, or the precise statement that the backend cannot serve
full faces without new machinery.

**Deliverable.** A short note. **Acceptance.** Decides whether the ssi4
A/B arm is implementable within BC-030's budget or should be descoped to
a follow-up.

---

## Suggested engagement order

T1 and T2 first (BC-050 is the critical path and both are pure design).
T3 second (unblocks the BC-050 packet text). T5 is the most
owner-relevant (it grounds the D7 ruling). T4/T6 next; T7 anytime; T9
only if the tracer backend disappoints at I1; T8 waits for I2's numbers.

Every deliverable should be written against the frozen type signatures
reproduced above, so the notes land as packet-ready judgements rather
than essays.
