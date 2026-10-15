# The Certified-Boolean Admission Pipeline: Formal Theory, Measured Bottleneck, and Fix Program

> **Theory of record (2026-10-14 markdown audit).** Code comments cite this document for its definitions, theorems and proofs, and those stay authoritative where they are cited. Its program framing, packet plan and status lines are historical; the active program is `docs/CSG_REALIZATION_BUILD_SPEC.md`. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Authored 2026-09-27 from four instrumented corpus runs. Self-contained: a
reader with graduate-level computational geometry, interval analysis, and
numerical topology needs no codebase context. All numbers are measured on
the f1/monocoque corpus row unless marked otherwise.

---

## 1. The problem

Compute **exact boolean operations** on B-rep solids whose boundaries are
finite unions of trimmed rational tensor-product patches. "Exact" is a
soundness contract: every topological or analytic claim (curve presence,
transversality, region membership, volume enclosure) carries a
machine-checkable certificate built from **outward-rounded interval
arithmetic**. Floating point is used freely as a *proposer*; nothing enters
the certified record without an interval proof.

One boolean operation (e.g. a cut) is **admitted** only if the contact
structure between *every* candidate pair of opposing boundary patches is
certified. Admission is all-or-nothing: any pair failing yields a typed
refusal of the whole operation. The pipeline is therefore a funnel of
increasingly expensive certified tests, and its throughput is governed by
the cheapest test that can decide each pair.

## 2. Mathematical setup

**Surfaces.** Each patch is P : D âŠ‚ â„Â² â†’ â„Â³, P = N/w, with N a bivariate
tensor-product Bernstein polynomial map and w > 0 a polynomial weight. Two
opposing patches Pâ‚, Pâ‚‚ induce the **contact map**

  F = Pâ‚(u,v) âˆ’ Pâ‚‚(s,t) : Dâ‚ Ã— Dâ‚‚ âŠ‚ â„â´ â†’ â„Â³,

and the **cleared polynomial form** G = wâ‚‚Nâ‚ âˆ’ wâ‚Nâ‚‚, with G = 0 â‡” F = 0
wherever both weights are positive â€” identical zero set, no interval
division (division is the dominant dependency-blowup source under outward
rounding).

**The contact set.** If 0 is a regular value of F, then C = Fâ»Â¹(0) is a
compact CÂ¹ 1-manifold â€” the contact curve â€” with tangent field Ï„*(x) âˆˆ
ker DG(x) â‰  0, computable as the vector of signed 3Ã—3 minors of the 3Ã—4
Jacobian. Transversality of the intersection is the uniform rank condition
âŸ¦nâ‚ Ã— nâ‚‚âŸ§ âˆ‹/âˆŒ 0 along C (the two surface normals never parallel).

**Certified inclusion.** For any box X âŠ‚ â„â´, outward-rounded Bernstein
evaluation gives âŸ¦GâŸ§(X) âŠ‡ G(X), âŸ¦DGâŸ§(X), âŸ¦DÂ²GâŸ§(X); the convex-hull
property bounds polynomial ranges by coefficient hulls. These are the
*certified inputs*: the pipeline may assume sound enclosures everywhere
below.

**The certification primitive.** For a *square* system S: â„â¿ â†’ â„â¿ with
interval enclosures, the Krawczyk operator on a box X with midpoint m and
midpoint-inverse preconditioner Y â‰ˆ (DS(m))â»Â¹ is

  K(X) = m âˆ’ YÂ·S(m) + (I âˆ’ YÂ·âŸ¦DSâŸ§(X))Â·(X âˆ’ m),

and K(X) âŠ† int X certifies: S has *exactly one* root in X, Newton converges
to it from anywhere in X, and the enclosure refines quadratically. The
contraction quality is governed by Ï‰Â·w(X) with Ï‰ the local conditioning of
DS â€” square-system certification is only available where the box is small
relative to the inverse conditioning. Krawczyk is meaningful **only for
square systems**: on an underdetermined system whose solution set is a
curve, no box meeting the curve can pass the containment test.

**The decomposition requirement.** To transport the Green/Stokes flux over
the boundary arrangement, the pipeline needs a *certified cell
decomposition* of each pair's contact structure: boundary crossings (points
where C enters/exits a box â€” square 3Ã—3 face systems), turning points
(critical points of coordinate functions along C), and monotone arcs
between them. Boundary + turning seeds make the arc structure
certifiable; without turning points, monotonicity certificates must
substitute (see Â§6).

## 3. The funnel, with measured costs

1. **Broad phase.** BVH over patch control hulls â†’ 233 candidate pairs.
2. **Cover.** Dyadic subdivision of each kept patch's domain; a sub-box is
   *clear* if per-axis control-range separation certifies its image
   disjoint from every opposing patch; surviving leaves are cover cells.
   Measured: 2,384,069 separation calls; 6,378 cover cells; depth-0 settle
   rate 28%; per-cell candidate fan-out â‰¤ 13 (broad phase is not the
   bottleneck).
3. **Pair qualification** (per pair, parallel across pairs): hull gate
   (74/233 pairs certified disjoint after â‰¤ 8 refinement levels), then the
   interior machinery (Â§5), then tracing/projection.
4. **Verdict.** All-or-nothing; any refusal declines with a typed payload.

Whole-row walls: 105.8 s / 62.2 s (two runs, counters bit-identical).
Pair-stage thread-sums: 430 s over a 105.8 s wall â‡’ ~41% pool utilization
on 10 physical cores. The refusal payload now carries real spend (Îº):
29,874 refinement steps against a 1,000,000-cell allowance â€” **resource
budgets are nowhere near binding**.

## 4. The anomaly sequence (why this document exists)

Four prior fix rounds landed against the same measured signature; the
signature never moved:

| Round | Observation | Fix landed |
|---|---|---|
| Sep 19 | 24-direction dovetail + float polish: 0% certification | float-first proposals; leaf-scale (component) seeding |
| Sep 23 | 11,817 float proposals, 0 converged | face-system a-posteriori Krawczyk (derived radius + ladder) |
| Sep 27a | 33,480 face-system attempts, 0 successes | (diagnosis: gauge-existence obstruction) |
| Sep 27b | identical signature, instrumented forensics | **this document** |

The arithmetic `33,480 = 465 leaf boxes Ã— 8 faces Ã— 9 canonical starts`
shows the counter is a *float-Newton start count*, freshly recomputed and
deterministic â€” not a carried artifact. Three independent defects were
then found and fixed in the *measured* code:

**(a) The dead face float arm.** The face solver's f64 Newton evaluated the
*quotient* form Pâ‚/wâ‚ âˆ’ Pâ‚‚/wâ‚‚, whose cancellation floor near a root exceeds
its hardcoded 1e-14 acceptance â€” so it converged 0/33,480 while the
*cleared* form with a 1e-12 tolerance converges ~100% on the same starts.
Lesson: a proposer's acceptance test must sit above the evaluation's
rounding floor; better, the proposer should never gate the judge.

**(b) The unreachable a-posteriori device.** The derived-radius Krawczyk
ladder landed *behind* the converged-polish gate â€” dead code on this row.

**(c) The gauge-existence obstruction.** The interior route certifies
points of the square system S_a = (F, âŸ¨a, Ï„*âŸ©). On an *open arc* of C
inside a box, Ïˆ_a = 0 requires the tangent to sweep the hyperplane âŠ¥a
*within that box* â€” generically false, and false more often as boxes
shrink. Subdivision starves the strategy; on monotone arcs no interior
seeds exist at all, and the pipeline refused pairs whose decomposition was
already complete.

**(d) The decisive finding.** Instrumented discriminators (thread-independent
atomics at the push site, entry counters, path counters) settled where the
row's time actually goes: on the failing cut, **every candidate pair is
consumed by the recursive certified gate partition** â€” the per-pair path
counter reads gate_partitions = 1, while the dovetail/Ïˆ_a machinery's
entry counters read 0 on all 233 pairs. **The interior point-certification
machinery â€” the target of all four prior fix rounds â€” is never executed on
this row.** The smoking gun: the gate's totality-violation counter reads
exactly 141, the refused-pair count.

**(e) Telemetry gap (parallelism).** The separation predicate's origin
counters increment 18,958 times (= the cover work spent, exactly) on rayon
worker threads, while the coordinator-side fold captures 0: thread-local
telemetry without per-job folds reads zeros under data parallelism. Two
instrument generations were invalidated by this and by fixtures that never
execute release-only code paths.

## 5. The live path: the recursive certified gate

What actually runs per pair (release configuration): hull gate â†’ SCT cone
partition â†’ **recursive certified gate partition**, which classifies each
sub-box into:

- **E** â€” certified empty: 0 âˆ‰ âŸ¦GâŸ§(X) (exclusion by inclusion function);
- **T** â€” trace-ready: the cleared-minor transversality tests pass (the
  contact structure is certifiably regular and boundary-complete);
- **R** â€” residual/unfinished: neither certificate closes the box.

Totality requires the partition to be complete â€” every sub-box in E âˆª T â€”
possibly after subdivision within budget, with a dodge mechanism
(re-anchoring the partition) for hard boxes. Measured on the failing row,
per pair: gate face solves 464/233 â‰ˆ 2, dodge candidates 1,298, and
**totality violations 141 â€” exactly the refused-pair count**.

**Formal statement of the bottleneck.** The gate's E and T certificates
are too weak on this geometry class: E is width-limited (the hull of âŸ¦GâŸ§
over a wide box contains 0 even at good separation â€” the anisotropy loss
of per-axis/per-patch hulls on lofted patches), and T's premises fail
wherever the regularity/boundary facts cannot be closed at the available
box scale. The residual class R therefore does not shrink to zero within
the subdivision budget; totality fails; the pair refuses. Everything else
measured â€” the flat pair-cost distribution (top decile 31%), the absence
of near-degenerate geometry (minimum control-net gap 2.31), the 90% distinct
face-subproblem rate (nothing to memoize), the 41% pool utilization â€” is
secondary to this.

**What the 141 = 141 match proves â€” and does not.** It localizes *where*
the refusal happens (the gate's totality check), not *why*. The
discriminating measurement is per residual box at termination: its width,
depth, and stop reason; then a float probe of the box â€” does it contain a
curve point (a T-closure failure)? Is â€–nâ‚ Ã— nâ‚‚â€– small there (a degeneracy)?
Or is it curve-free (an E-closure failure)? That trichotomy selects the
lever: exclusion strengthening, monotonicity/T-closure, or â€” if the
contacts are genuinely near-non-transversal â€” a different certificate
class altogether. This measurement is booked (LP-GATE-DIAG-5) and must
precede the fix.

## 6. The fix program, retargeted at the live path

All of the following preserve the soundness contract (outward-rounded
certificates only; float = proposals). Ranked by expected leverage given
Â§5, pending the DIAG-5 discriminator:

1. **Monotonicity certificates (ranked first â€” they let T close boxes
   without interior seeds).** If some component of the tangent-bracket
   enclosure excludes zero on a box (0 âˆ‰ âŸ¦Ï„*â±¼âŸ§(X), evaluated in centered
   form), then C âˆ© X is monotone: no closed component, every component
   meets âˆ‚X. One gap must be closed for full accounting: monotonicity
   gives arcs whose *endpoints* lie on âˆ‚X, but pairing entry and exit
   points when several arcs cross one box needs an additional argument â€”
   ordering along the monotone coordinate j, or certified tracing.
   Completeness of boundary seeds is not yet connectivity of the curve
   graph; the pairing argument is part of the fix, not an afterthought.
2. **Stronger exclusion (shrinks R directly).** Subdivided Bernstein hull
   exclusion on the cleared difference system G â€” but stated honestly:
   **without preconditioning it is no stronger than the current
   polynomial hull.** At w â‰¡ 1, G's 4-variate Bernstein coefficients are
   exactly Nâ‚áµ¢ âˆ’ Nâ‚‚â±¼, whose per-axis range is the per-axis hull
   difference; all of the gain comes from the preconditioner, plus
   something from genuinely rational weights. "Midpoint-Jacobian
   preconditioning" requires definition, since DG is 3Ã—4: the meaningful
   object is a 3Ã—3 *left* preconditioner â€” the inverse of the
   best-conditioned 3Ã—3 minor of DG at the box midpoint, or an
   orthogonal frame from its SVD â€” applied to G before taking
   coefficient hulls. Done this way the operator is essentially the
   oriented-slab bound: the two fix formulations converge.
3. **A-posteriori certification at float roots â€” corrected and
   conditional.** Two corrections to the earlier statement. First, "root
   existence holds by construction" is wrong: x* is a float
   approximation; existence is exactly what Krawczyk certifies (the
   section pin makes the determinant dÂ·Ï„* = |Ï„*| and the pinned row
   constant â€” the *conditioning* is by construction, the *existence* is
   the certificate's output). Second, this fix certifies *points*, and
   the measured finding is that point certification is not on the live
   path. It earns its place only by a stated consumer: certified points
   feed E/T box classification (a certified point inside a box proves
   the box is not E, directing it to T-closure; certified points seed
   the continuation of fix 4) â€” otherwise it is demoted below 1 and 2.
4. **Continuation for tracing.** Certified path tracking with
   parallelotope frames aligned to Ï„* (step size bounded by
   curvatureÂ·width), fusing the tangent bracket and the transversality
   margin into the same pass; cost scales with arc length, not 4-volume.
   This is also the machinery that discharges fix 1's pairing gap.
5. **Never gate the judge on the proposer.** Krawczyk runs on the best
   float iterate at stagnation; any acceptance bound is computed from the
   cleared evaluation's rounding bound, never a hardcoded constant.

## 7. Measurement methodology (paid lessons)

- Instruments must be validated on the *configuration they will measure*:
  two instrument generations passed every fixture while reading zeros on
  the production path, because the fixtures cannot execute release-only
  code (`#[cfg]` divergence between test and production routing).
- Thread-local telemetry must be folded per-job under data parallelism;
  coordinator-side drains of worker-thread state read zeros.
- Delta-emission must be read *before* advancing the baseline; an
  ordering bug reads as uniform zeros and mimics "the code never ran".
- Determinism makes stale attribution invisible: bit-identical reruns
  reproduce wrong numbers as faithfully as right ones. provenance checks
  (arithmetic identities like `465 Ã— 8 Ã— 9 = 33,480`) are the cheap
  defense.
- Separating "the code never ran" from "the code ran and failed" is the
  first diagnostic of every round; the four-round stall was precisely a
  failure to make this separation early.

## 8. The tangential-arrival defect (formal statement, from the line-level audit)

### 8.1 Definitions

For a leaf box X âŠ‚ â„â´ and coordinate j, the **face system** at xâ±¼ = c is
F|_{xâ±¼=c}: â„Â³ â†’ â„Â³ with Jacobian (up to column order and sign) the free
minor Î”â±¼ = the 3Ã—3 minor of DG with column j removed. The face system's
roots are the crossings of C with the hyperplane xâ±¼ = c. Krawczyk
certification on the face system requires Î”â±¼ nonsingular on the box â€” i.e.
|Ï„*â±¼| bounded away from zero, since Î”â±¼'s determinant is Â±Ï„*â±¼.

A face solve ends in the **tangential event** when (i) no float proposal
certified, and (ii) the tangency evidence persists to the depth budget:
every node of the subdivision tree *up to depth d* has its centered minor
enclosure containing 0 (âŸ¦Ï„*â±¼âŸ§(Xâ€²) âˆ‹ 0 for all refined Xâ€² down to the
budget). Persistence is *evidence* of a genuine near-tangency or
singularity, not proof â€” with continued refinement near the true roots,
enclosures eventually exclude zero.

**Geometric meaning â€” the case split the implementation is missing.**
Ï„*â±¼ = 0 happens in two distinct regimes:

1. **Fold of xâ±¼|_C at a regular point of C** (Ï„* â‰  0): the tangent is
   parallel to the face; the curve touches xâ±¼ = c and turns. The fold is
   either nondegenerate (Morse: âˆ‡(Ï„*â±¼|_C) â‰  0 along C) or degenerate
   (higher-order/flat contact â€” *not* a "cusp": where Ï„* â‰  0, C is
   smooth, so a degenerate critical point of xâ±¼|_C is flat tangency).
2. **Singular point of C** (Ï„* = 0 entirely: DF drops rank â€” a
   self-intersection or cusp of C). Here Sâ±¼ is singular too (its
   determinant scales with |Ï„*|), so no fold certificate applies; these
   need their own typed outcome.

A tangential event is evidence for either regime (or of width-limited
enclosures). The decomposition needs regime 1's folds as first-class
nodes; regime 2's singular points are outside the transversal contract
entirely.

### 8.2 The implementation defect (three violations of the decomposition contract)

**V1 â€” evidence discarding.** The leaf-level flow refuses the leaf at the
first tangential event, *before* the loop-free, absence, gate and interior
stages:

  if boundary.nontransverse.is_some() â†’ Err(BoundaryNontransverse)

Discarding: every certified boundary root on the leaf's other faces â€”
certified entry/exit points of arcs that terminate at the turning point â€”
is thrown away with the leaf. The decomposition contract requires those
crossings as arc endpoints; the implementation destroys them.

**V2 â€” verdict mislabeling.** The leaf loop's pair-level refusal label is
a hardcoded default: any leaf failure (tangential refusal, isolation
incompleteness, empty set) is reported to the pair ledger as
`seed_direction_unresolved`. Five rounds of diagnosis â€” including the
gauge-existence analysis â€” were aimed at the direction machinery on the
strength of this label, while the measured discriminators
(sdi_calls = 0, gate_partitions < pairs) proved the direction machinery
never executes. The label is not evidence.

**V3 â€” telemetry invisibility.** The leading refusal class's counter
(`boundary_nontransverse`) folds into the pair census but is not rendered
in the door-level counter output; the float existence probe that answers
the discriminating question (does a contact zero exist in the searched
box? at what conditioning and boundary distance?) landed as LP-DIAG-3 but
was never armed in any census run (gated on `LOOK_NEWTON_PROBE`, unset).

### 8.3 The theorem-backed repair (split at the fold, not certify-and-keep)

**Why certifying the fold in 4D is insufficient:** generically the critical
point sits *strictly inside* the leaf, near the face â€” not on it. The face
then exhibits two close crossings (or none), and that proximity is exactly
what defeats face Krawczyk (the two roots are not separated at the box
scale). Certifying Sâ±¼'s root does not by itself resolve the face
certifications.

**The clean repair:**

1. **Certify the fold.** Sâ±¼ = (F, Ï„*â±¼) is nonsingular iff the fold is
   nondegenerate AND C is regular there (the determinant scales with
   |Ï„*| and the Morse derivative). Krawczyk on the Îµ-inflated box at the
   float root yields the fold's certified xâ±¼-enclosure.
2. **Split the leaf at the fold's certified xâ±¼-interval** (equivalently,
   move the face plane off the critical value). On each piece xâ±¼|_C is
   monotone â€” the ordinary face certification then goes through on both
   pieces (the two close crossings separate onto different pieces, or
   certify as absent). The non-generic case of a fold exactly on the
   face is handled by the same move.
3. **Pairing, stated correctly.** Both branches leave the fold heading in
   the *same* xâ±¼-direction, and each may exit through *other* faces â€”
   "enter and leave through the same face" was wrong. A valid pairing
   needs: the fold is the UNIQUE critical point of xâ±¼|_C in the piece,
   plus loop-freeness of the piece; pairing then follows from
   monotonicity on either side of the split. As originally written the
   rule does not discharge the Â§6.1 pairing obligation.
4. **Typed outcomes for the non-generic regimes.** Degenerate folds
   (higher-order contact) and singular points of C (Ï„* = 0) do not
   re-enter the transversal route; they carry their own typed outcome
   (the tangency arm's conditioning machinery, or an explicit
   singular-point refusal) â€” never a silent fold into the transversal
   path.
5. **V2 â€” verdict propagation** and **V3 â€” telemetry** as before: leaf
   codes reach the pair ledger verbatim; the leading counter renders;
   the existence probe arms.

### 8.4 Expected effect (scoped)

Only pairs whose tangential events are **nondegenerate folds at regular
points** re-enter the decomposition via this route. Degenerate folds and
singular points of C carry their own typed outcomes and remain explicit
refusals until their own certificate class lands. With the route in
place, the 141 refusing pairs split measurably: pairs whose residual
boxes hold folds certify after the split; pairs whose residual boxes are
curve-free close as E; pairs at singularities carry the singular-point
typed outcome. The probe census (conditioning + residual readings)
supplies the split before the fix lands.

## 9. Open items

- The E4 proposal counter (9,720) aggregates across the *multiple* funnel
  calls a model build makes (the row is several boolean operations); the
  per-call accounting is not yet separated.
- The projection stage (0-for-20 on certified pairs) is unattributed and
  becomes reachable once seeds flow.
- The integration/arrangement stages have never executed on a real row;
  their cost is extrapolation, not measurement.

## 10. The subdivision-consultation machinery (formal statement of the seed-stage cost)

*Added 2026-10-02, after LP-TIER1-WAVE-CENSUS / LP-TRACE-EXIT-CENSUS. This
section states the algorithm whose execution accounts for the untimed
~91% of seed-stage wall (the "unnamed block" of the timing breakdown),
with the measured constants of the f1/monocoque row.*

### 10.1 Objects

- A **patch** P is a tensor-product B-spline surface with control net
  N âˆˆ â„^(rÃ—cÃ—3), r rows, c columns.
- A **cell** C = [uâ‚€,uâ‚] Ã— [vâ‚€,vâ‚] âŠ‚ D is a parameter sub-box
  (`ParamCell`).
- The **restriction operator** `sub(N, C) â†’ N|C` is the de Casteljau
  subdivision of N at the two knots (uâ‚âˆ’uâ‚€)/(1) in u and (vâ‚âˆ’vâ‚€) in v,
  selecting the sub-net over C. `blossom(N, Î¸â‚..Î¸_{r+c})` is the exact
  polar-form evaluation of one sub-net control point. Both are exact
  rearrangements: the restricted patch P|C is *the same function*
  restricted, with bit-identical coefficient arithmetic by construction
  (`sub_net_into_scratch`, bd_bridge).
- The **certified query** `Char(P, C)` is the outward-rounded interval
  evaluation of the cleared contact form G (and Jacobians as needed)
  over C from N|C: âŸ¦GâŸ§(C) âŠ‡ G(C), per Â§2. This is the *only* way the
  pipeline observes a patch.

### 10.2 The consultation loop

For each candidate pair (p, q) of the row's pair census, the recursive
certified gate (Â§5) executes, per contact leaf â„“ and per route step:

1. **Key.** k = (id(p) or id(q), C).
2. **Memo probe.** If k âˆˆ M (the per-run net memo), return M[k] in O(1).
3. **Miss path.** N|C := sub(N_p, C) (cost T_sub), then
   âŸ¦GâŸ§ := Eval(N|C) (cost T_eval), then the gate decision
   (exclusion-certified / accepted / subdivided), then M[k] := N|C.
4. **Recurse.** An accepted leaf spawns route work (slab tracing,
   Krawczyk certification, exit bisection â€” each step issuing further
   consultations per step 2).

Every Krawczyk step, Newton step, slab reach, and face solve issues
consultations; none of the named sub-timers (face/dovetail/krawczyk/
newton, Â§3) covers steps 2â€“3.

### 10.3 Cost model

- T_sub = Î˜(rÂ·cÂ·(r+c)) floating de Casteljau work per miss
  (two knot insertions over the full net) â€” memory traffic bound.
- T_eval = Î˜(rÂ·c) outward-rounded interval arithmetic per miss.
- T_hit = O(1) hash probe.
- Total: T_seed â‰ˆ (N_consult âˆ’ H) Â· (T_sub + T_eval) + H Â· O(1)
  + T_route, where H = memo hits, N_consult = total consultations,
  T_route = the *named* route work (the 9% that has timers).

### 10.4 Measured constants (f1/monocoque)

| quantity | value |
|---|---|
| candidate pairs | 233 |
| contact cells / cover leaves | 42,092 / 702 |
| memo consultations (pre-MEMO-1 census) | ~1.2 M misses, 16.9:1 hit |
| seed_us / wall (2nd census, run 2) | 3,549 s / 394.5 s (â‰ˆ 9Ã— parallel) |
| named route work | â‰ˆ 330 s (9%) |
| untimed block (misses + evaluators + glue) | â‰ˆ 3,219 s (91%) |

### 10.5 The levers, in cost-model terms

1. **Memo** (landed, MEMO-1/2): raises H; removed the allocator term of
   T_sub (per-thread scratch, bit-identical arithmetic).
2. **Consult-count reduction** (landed, ARM-2): shrinks N_consult â€”
   joint cover-cell-scale consults, predicted refine count
   28k â†’ 1â€“5k (up to ~5Ã— fewer subdivision chains).
3. **Incremental restriction** (partially landed, TANGENT-ROUTE-3
   "children re-seeded"): subdivide from the parent's restricted net
   instead of the full patch â€” turns a child miss from T_sub into
   Î˜(local refinement), the deepest cut available.
4. **Make the work productive** (in flight, TRACE-EXIT-3): today the
   block feeds a stage that ends in typed refusal; sealed exits convert
   the same certified machinery into stitched output.

*Statement of the obvious corollary, for the record: at 16.9:1 hit
rate, misses still dominate because each miss is real arithmetic over
the full net â€” memo optimization alone cannot reduce the first-ask
cost. Only levers 2 and 3 shrink N_consult and T_sub themselves.*

## 11. The lever program, owner-ordered (2026-10-02 review of Â§10)

*The owner's review of Â§10, recorded verbatim in substance; it corrects
Â§10.5 and sets the measurement before the design.*

The algorithm read: broad phase â†’ dyadic cover with separation tests â†
per-pair recursive gate classifying 4D boxes as empty / trace-ready /
residual â†’ route work (slab tracing, face solves, Krawczyk) on accepted
leaves â†’ all-or-nothing verdict. Every stage sees a patch only through a
net restricted to a cell, memoized by (patch, cell); the untimed 91% is
the miss path of that lookup.

The levers, in the order to try them:

1. **Make a miss local instead of full-net.** 3,219 thread-seconds over
   â‰¤1.2M misses is milliseconds per miss, which implies LARGE nets. If
   the patches are low-degree B-splines with many spans, extract BÃ©zier
   spans once per patch and align the top of the cover to knot lines;
   every miss then touches (p+1)(q+1) points instead of rÂ·c â€” for
   bicubic, three or more orders of magnitude on the dominant term. IF
   they are single high-degree BÃ©zier patches this does not apply, and
   parent-to-child subdivision is a CONSTANT factor (â‰ˆ5Ã—), not Î˜(local).
   **This is an empirical question first: measure the net shapes.**
2. **Carry the parent net down the recursion.** One de Casteljau pass
   yields both children versus four passes from the root for an
   arbitrary cell; the memo then serves only cross-pair reuse.
3. **Don't subdivide for point-like queries.** Float Newton steps need
   an f64 point evaluation, not a restricted net; Krawczyk boxes at
   float roots are non-dyadic, so each is a guaranteed miss. Mean-value
   form instead: midpoint point-evaluation + a second-derivative bound
   cached on the enclosing dyadic cell â€” equally rigorous, no
   subdivision.
4. **Tighter exclusion, so fewer cells exist.** Axis-aligned hulls
   shrink linearly with cell width; oriented slabs shrink quadratically
   â€” regions away from the curve clear much shallower. Cuts both the
   2.4M separation calls and the 42k contact cells.
5. **Float-trace first, certify a tube.** Cost scales with arc length
   rather than 4-volume. The largest structural win and the most work.
6. **Fail fast outside census runs.** Admission is all-or-nothing; the
   first definitive refusal can cancel the other 232 pairs.

*Amendment to Â§10.5: lever 3 there (incremental restriction) is the
constant-factor case of lever 2 here, not Î˜(local); the Î˜(local) claim
belongs to knot-aligned span extraction in lever 1. Booked: measure
before designing (LP-NETSHAPE-1).*

## 12. The branch-completeness theorem (owner proof review, 2026-10-03) — the formal target of the facade + die-hard chains

*The owner reviewed the orchestrator's Lemma A/B formulation and returned
the corrected statement. Recorded verbatim in substance; this is the
formal target that the LOFT-MATCH chain (facade) and the TRACE-EXIT
chain (die-hards) jointly converge on.*

**Notation.** x = (u,v,s,t); A_i = DF with column i deleted; M_i = det A_i.
Cert_i(Y x T) (pivot i): parametric Krawczyk — Y a 3-box in x_{-i}, T an
interval in x_i, with y-hat in Y and preconditioner P such that the
Krawczyk image maps into int Y. Three facts: F1 (Cert_i => A_i nonsingular,
a unique arc y(tau) graphed over x_i); F2 (inclusion isotonicity in T —
shrinking T is free, shrinking Y is not); F3 (ker DF is spanned by the
signed minors (M1,-M2,M3,-M4); crossing face {x_a = c} transversally
<=> M_a != 0).

**The correction to the orchestrator's crux.** The face-crossing condition
is the NONVANISHING OF ONE SPECIFIC MINOR M_a, not rank DF = 3: a fully
regular point can have M_a = 0 (the arc grazes the face). The three
tangential-arrival kinds: (1) rank 3, isolated M_a zero — a graze, an
artifact of where the split plane sits; (2) rank 3, M_a identically zero
along an arc (an isoparametric intersection in the face hyperplane); (3)
rank < 3 — the surfaces are TANGENT. Only kind 3 is the intrinsic
die-hard. Kinds 1-2 surface as die-hards today because slabs are CLIPPED
to leaves; unclipped slabs (F1/F2 never mention leaves) dissolve them.

**Verification against the landed code (orchestrator, 2026-10-03):**
- (S) TRUE: `certify_slab_inner` (tangent_tube.rs ~686) is parametric
  Krawczyk with pivot = the tangent direction: q = householder_complement
  (tau), m = J.q, r_inv = inverse(m), y_n = r_inv.(-F(predictor)),
  verify_c_tube certifies the curve enclosure {predictor + q.y : y in
  enclosure} parametric over the step interval (F2 holds: the enclosure
  is computed on the parent box; sub-intervals reuse it).
- (V) TRUE structurally: the pair's residual/Jacobian enclosures come
  from nets restricted to the QUERIED box (exact de Casteljau
  rearrangement — the restricted patch IS the same function), so
  enclosures are valid on the whole box. The leaf clipping is a CALLER
  choice: `continue_trace_leaf`'s `domain` parameter, not an enclosure
  limitation.
- The gap to Lemma A's normal form: the landed seal
  (`bisect_exit_in` -> TraceExitSeed{face, point, domain: [Interval;4],
  order}) bisects in the ARC PARAMETER and states a 4D enclosure; Lemma A
  wants the seal STATED pivot-a parametric: Cert_a(B_phi x T_B) with
  pivot = the face axis. The re-statement is a small change to the
  bisection (bisect on x_a over the face-adjacent interval) — machinery
  landed, statement change owed.
- The third leaf class (t) "contained in a single slab" is NEW: the
  cover's stopping classes become (s) separation-certified or (t)
  slab-contained, and the combined theorem gives
  N_leaves = O(#slabs + level-k frontier) — arc length over slab scale,
  NO vol4(D)/h^4 term. The 5-10x structural prediction, formalized.

**Conditionals owed:** c_0 and rho for the landed
ranges_separate_ranged margins and slab acceptance radius (hold under
uniform transversality, unverified for the landed code); rank-deficient
sites stay residual (the theorem covers D minus those boxes).

**The requested structs (for restating A/A' in landed fields):**
- `TraceExitSeed { face: usize (axis*2+side), point: Point4,
  domain: [Interval;4], order: usize }` — the exit enclosure is the
  `domain` box; to state Lemma A's normal form it must become
  Cert_a(B_phi x T_B) with pivot a = face/2.
- `continue_trace_leaf(pair, seed: Point4, domain: &[Interval;4],
  config) -> LeafTraceOutcome` — precondition: `seed` is a Krawczyk-
  certified interior point (`critical_seed_from_certificate`), `domain`
  is the leaf box (the clipping to remove per this review). The outcome
  carries exits, unresolved, reason/site/sub-tag (EXIT-2/3/4 telemetry),
  seed_eval_distance.

## 13. The compensated cofactor certification: the soundness lemma
(owed since LP-COFACOTOR-DD-1, landed `4e62a42d`; written 2026-10-06)

### 13.1 The claim

**Lemma (compensated mean-value determinant enclosure).** Let
`X = [lo, hi]` be an interval `3 x 3` entry box, `m` its entrywise
midpoint, and `M*` any real matrix with entries in `X`. Define

- `c = det3_dd(m)`, the double-double determinant,
- `eps_res = det3_dd_residual(m) = 1024 * eps^2 * S(m)`, where
  `eps = 2^-52` (f64::EPSILON, the machine epsilon; an earlier draft
  said 2^-53 - the unit roundoff - while the code uses the larger
  f64::EPSILON, which is the MORE conservative bound; corrected per
  LP-AUDIT-DDLEMMA-1 D3.C) and `S(m)` is the sum of the absolute
  triple products,
- `R = sum_ij hw_ij * sup_{Y in X} |cofactor_ij(Y)|`, where
  `hw_ij` is the half-width of entry `(i, j)` and `cofactor_ij` is the
  signed `2 x 2` minor of the deleted row/column,

all accumulated with outward rounding (`next_up`/`next_down`, the
landed discipline). Then the interval

    [c - eps_res - R, c + eps_res + R]   (each endpoint outward-rounded)

contains `det(M*)` for every `M* in X`. This is
`compensated_det3_interval` (tangent_tube.rs); its
`compensated_cofactor_tangent` lifts it to the signed cofactor vector,
and `compensated_certified_tangent_over` is the certification entry.

### 13.2 Proof

The enclosure decomposes into three independent bounds; the lemma is
the sum of their soundness arguments.

**(a) The mean-value bound is exact, not truncated.** Let
`g(t) = det(m + t(M* - m))`, `t in [0, 1]`. Then
`g(1) - g(0) = integral_0^1 g'(t) dt`, and by the chain rule and the
multilinearity of the determinant (degree one in each entry, so the
partial derivative in entry `(i, j)` is exactly `cofactor_ij`,
independent of that entry),

    g'(t) = sum_ij (M*_ij - m_ij) * cofactor_ij(m + t(M* - m)).

No second-order terms are discarded: the identity is exact for every
`t`, and the only inequality used is `|integral g'| <= integral |g'|`.
The segment `m + t(M* - m)` lies in `X` (box convexity), so
`sup over the segment <= sup over X`, which the code bounds by the
interval `2 x 2` minor `cofactor2_interval` - a valid over-enclosure
because the cofactor is a degree-2 polynomial in the remaining entries
and outward-rounded interval arithmetic over-encloses every polynomial
of its interval inputs. This yields the `R` term.

**(b) The double-double center is exact up to one bounded rounding.**
`two_sum` (Knuth) is an error-free transformation: for finite
non-overflowing operands, `sum + err = a + b` exactly. `two_prod` is
exact via one fused multiply-add residual (one `fma`, no
double-rounding; per LP-AUDIT-DDLEMMA-1 D5.GAP: the tree's
RESTRICT_ETA constant is a geometric margin, NOT an fma discipline -
an earlier citation here propagated that unchecked). The six
triple products are accumulated through `DoubleDouble::add`/`mul`,
each carrying one low-word rounding of relative scale `eps^2` against
the running magnitude (per D2.C: `mul` discards three eps^2-scale
terms, all sound-side against the residual bound), so

    |c - det(m)| <= 1024 * eps^2 * S(m) = eps_res,

with `S(m)` itself evaluated in float over absolute values (an upper
bound by the triangle inequality) and the final scalar rounding of the
`(hi, lo)` pair into one float captured explicitly (the code's
`two_sum(center.hi, center.lo)` residual is added into the radius).
The constant 1024 dominates the handful of low-word roundings the
Bailey `dd_real` chains perform; it is conservative, not tight.
Overflow makes `det3_dd_residual` return `INFINITY`, in which case the
enclosure covers the whole line - trivially sound.

**(c) Outward rounding.** Every accumulation step is `next_up`ped and
the endpoints are `next_down`/`next_up`ped, so no step can shrink the
interval. Any unsoundness would have to enter through (a) or (b), both
excluded above. (a) + (b) + (c) prove the lemma. QED.

### 13.3 What the lemma does and does not claim

It claims ONLY that the enclosure is sound and that its floor is set
by `eps^2`-scale double-double rounding plus the honest first-order
width `R`, NOT by the interval-amplification floor (`eps * entry
magnitude`) of the naive interval determinant. It does NOT claim
`rank DF = 3` on the box - that regularity is the certificate's own
content (CERT-FIXTURE-1: strict Krawczyk containment implies
`S'(X)` regular, Neumaier/Rump). The composition is: the certificate
guarantees some exact minor is nonzero on the box; the lemma
guarantees the compensated enclosure is tight enough to SEE its sign
wherever the true minor exceeds the `eps^2`-scale floor plus `R`.
Sign-definiteness of one component then certifies a nonvanishing
tangent direction on the enclosure (`certified_interval_direction`).

### 13.4 The floor, operationally

On the CERT-FIXTURE-1 affine pair (exact minors ~5.5e-17): the
interval route's enclosure straddles at half-width ~2.7e-15 (the
amplification floor sits ABOVE the true minors); the compensated
route converts at width ~6e-28 (FALSIFIER PASSED, ledger
LP-COFACOTOR-DD-1). The 107 `certified_root_cofactor_zero`
collapses were the FLOAT cofactor cancelling ~1e-17-scale minors at
certified-regular rank-3 points - a float-representation defect, not
tangency (session 70, discovery 1). The certification floor is now
`~1e-30`: below it, a pair still refusing is a genuine
rank-deficient (kind-3) typed residual, not an arithmetic artifact.

## 14. The certified curve-flux theorem, AS LANDED (2026-10-06; amendment LP-FLUX-SOUNDNESS-1, evidence LP-FLUX-THEOREM-AUDIT-1)

*This section is the theory home of the landed curve-flux core
(`truck123d/src/atlas/curve_flux.rs`) and its eligibility bridge
(`truck123d/src/bd_bridge.rs`). It states what the landed code actually
certifies, and names the open cells that block the fold from re-opening.
The audit (LP-FLUX-THEOREM-AUDIT-1, 22 verdicts) is the evidence; this
section is the anchor for the packets that close the open cells.*

### 14.1 The Green reduction

Green's theorem in patch parameter space gives

```text
iint_Omega g du dv = oint_{dOmega} G dv,   G(u, v) = int_0^u g(s, v) ds,
```

because `d(G dv) = g du dv`. The derivation is line-by-line correct and
the base point of `G` is immaterial on a CLOSED boundary (changing it
adds `oint phi(v) dv = 0`). The landed `line_integral` builds the
antiderivative `c/(a+1) u^{a+1} v^b`, composes
`G(u(lambda), v(lambda)) v'(lambda)`, and integrates monomials via
`(b^p - a^p)/p`: exactly `oint G dv`.

### 14.2 Eligibility is CLOSED-ONLY

`dOmega` is the contact arcs PLUS the patch domain-edge segments. `G dv`
vanishes on the horizontal edges (`dv = 0`) and on `u = 0`
(`G(0, v) = 0`), but NOT on a vertical edge at `u != 0` - in particular
`u = 1`, whose term `int_0^1 G(1, v) dv` is integrated nowhere. The
landed eligibility rule therefore admits ONLY certified-CLOSED
components (the `boundary_closed_or_edge_terminal` field narrowed to mean
certified-closed; an edge-terminal component refuses typed
`CurveFluxIneligibility::OpenBoundary`). The concrete counterexample from
the audit: `g = 1`, `G = u`, `Omega = [0,1] x [0, 1/2]` with the contact
the horizontal top edge; the contact integral is `0` but the true value
`1/2` lives entirely on the dropped `u = 1` edge.

### 14.3 The strip bound and the degree guard

The curve-to-panel swap is bounded by Stokes on the strip,

```text
| oint_c G dv - oint_c~ G dv | <= sup|g| * strip_area(c, c~),
```

with `strip_area` majorized by `sum_i (2 L_i rho_i + pi rho_i^2)` and
`swap_bound = next_up(sup_g * strip_area)`; the bracket is outward. The
landed `arc_length_upper` samples the derivative at Chebyshev nodes and
multiplies a hard-coded Lebesgue constant asserted safe only up to degree
`PANEL_FIT_MAX_DEGREE` = 8; a panel request above that degree refuses
typed `TubeRefusal::PanelFit` rather than applying an unguarded constant.
`PanelConfig::default()` is degree 3, so production is unaffected.

### 14.4 The orientation contract

Each component carries a certified `oriented_area` sign (`+1` / `-1` /
`0.0` degenerate). The consumer requires BOTH that the sign be nonzero
AND that the panel line integral's circulation sign match it; a
zero-orientation component refuses typed
`CurveFluxIneligibility::ZeroOrientation`, and a sign disagreement
refuses typed `CurveFluxIneligibility::OrientationMismatch`. Single
coverage (a point covered exactly once) is the K6 open cell below; until
it lands, a candidate pair carrying 2+ components refuses typed
`CurveFluxIneligibility::MultiComponent`.

### 14.5 The NAMED OPEN CELLS and the three re-opening prerequisites

The landed fold is sound-by-construction: on real rows it refuses (typed
and counted) rather than folding a wrong number. The fold re-opens ONLY
when all THREE of the following land as their own booked packets; it is
never re-opened by loosening the refusals above.

1. **The domain-edge term (K2).** Integrate `oint G dv` over the
   vertical patch-domain edges (notably `u = 1`), so edge-terminal
   boundaries become certified and the closed-only restriction lifts.
2. **The multi-seed overlap / dedup analysis (K6).** Prove single
   coverage of the contact curve before a pair may sum 2+ components;
   the current over-refusal of genuinely disjoint multi-piece boundaries
   is the honest price.
3. **A certified `sup|g|` AND a certified length bound (A4 / K3-L,
   LP-AUDIT-ATOMS-1).** The landed `integrand_upper` is a monomial
   majorant over the NOMINAL panel box, not a rho-inflated whole-strip
   bound rounded once, and the Stokes swap consumes it, so bracket widths
   can be UNDER-reported even on closed components; the landed
   `arc_length_upper` is a float estimate (unrounded samples, hard-coded
   constant). Both must become certified before the fold may re-open.

### 14.6 The honesty contract (K5)

The line integral is NOT an exact-real computation. The double-double
accumulation is exact to its low-word rounding, and the reported error
bounds only that accumulation; the panel-node composition (`G`, `v'`,
the closed-form monomial differences) is plain `f64` and is NOT in the
error term. The module doc of `curve_flux.rs` states this as a
declared-approximation contract (the SWEEP-RESAMPLE-1 pattern), replacing
the earlier "EXACT polynomial integration" claim.

## 15. The trim-integral core (LP-FLUX-TRIM-1): the oriented integrand, the `u = 1` edge term, certified width, and covered-once

*This section is the theory home of the LP-FLUX-TRIM-1 amendment to the
landed curve-flux core. It states the region-choice lemma (the packet's one
new proof), the `u = 1` edge term, the certified width bounds, and the
conservative covered-once rule. Evidence: the audit wave
(LP-FLUX-THEOREM-AUDIT-1 K1-K7, LP-AUDIT-ATOMS-1 A1-A5, LP-AUDIT-DOOR-1
O1-O5, LP-AUDIT-LIFT-1 L1-L6, LP-FLUX-INSTALL-AUDIT-1 S1/S2).*

### 15.1 The oriented-density integrand (P1; cites DOOR-1 O1)

The scheduler accumulates the ORIENTED volume flux: a clear cell contributes
`certify_patch_form(sub, patch.orientation)` and a contact cell brackets
`density_interval(p, cell).scale(p.orientation)`, where the density is

```text
g(u, v) = (1/3) P . (P_u x P_v),
```

the volume-flux density of the patch map `P(u, v)`. The leaf, by contrast,
integrated `Integrand::constant(1.0)`, i.e. the signed parameter-plane area
`iint_Omega 1 du dv` - a different quantity, and a sign read from the panel
traversal rather than `patch.orientation`. Green's identity is per-density:
`iint_Omega g du dv = oint_dOmega G dv` with `G(u, v) = int_0^u g(s, v) ds`.
The producer must therefore pass the PAIR'S density polynomial as the
integrand (the homogeneous form restricted to the pair's sub-system); the
orientation sign is applied exactly ONCE, at the record level. `Integrand`
already represents a general polynomial (monomial terms
`coeff * u^a * v^b`), and `line_integral`'s antiderivative composition is
monomial-wise, so `Integrand::constant(1.0)` was a choice, not a limitation.

LP-FLUX-WIRE-2 wired this. The census body
(`pair_projection_census_body`) has the parsed patch (`a_parsed`/`b_parsed`);
the blocker was the closure boundary of `project_pair_tubes_staged`, which
received only the `CharacteristicPair` adapter. The body now builds the
density with `density_integrand_from_net` from the patch's own control net
and threads `Integrand { terms }` (plus the patch orientation) through that
boundary; `curve_flux_integral` receives the density, and the orientation
sign is applied once when the boundary bracket is recorded.

### 15.2 The `u = 1` edge term (P2; cites THEOREM-AUDIT K2)

For an edge-terminal component the trim boundary is (contact segment) +
(domain-edge path closing it). `G dv` vanishes on every horizontal edge
(`dv = 0`) and on the left edge `u = 0` (`G(0, v) = int_0^0 = 0`), but NOT on
the vertical `u = 1` edge:

```text
G(1, v) = sum_m (c_m / (a + 1)) v^b,      int G(1, v) dv
        = sum_m c_m / ((a + 1)(b + 1)) (v1^{b+1} - v0^{b+1}).
```

The edge term is accumulated in double-double over the edge's certified
`v`-range and added to the component's bracket with the walk's orientation.
`edge_term_integral` and `u1_edge_v_range` in `curve_flux.rs` are the sites;
`u1_edge_v_range` reads the terminal nodes' certified `domain` boxes, so the
range is certified (outward-rounded), never a midpoint heuristic.
LP-FLUX-WIRE-2 folded the edge term into the producer's `PairFluxComponent`
bracket; condition 3 is re-expanded to
`certified-closed OR (edge-terminal AND certified region side)`.

### 15.3 The region-choice lemma (the packet's one new proof)

**Statement.** Let `c` be an open certified curve in the unit square
`[0, 1]^2` whose two endpoints lie on the domain edge, and suppose `c` meets
the edge set only at its endpoints. Then `c`, together with a side `E` of the
domain boundary, bounds a region `Omega`; `c` splits the square into exactly
two candidate regions, and `Omega` is the one whose boundary walk is
`c + E`.

**Proof.** The unit square is simply connected and `c` is a simple (certified
non-self-intersecting) arc with endpoints on `d([0,1]^2)`. The Jordan curve
theorem applied to the closed walk `c + E` (which is a simple closed curve,
since `c` meets `E` only at its endpoints and `E` is an edge path) exhibits
two complementary components; one is bounded (`Omega`) and one is unbounded.
The arc `c` is common to both closures, so there are exactly two candidate
regions and the correspondence `Omega <-> E` is a bijection: choosing a side
`E` determines `Omega`. It remains only to CERTIFY which side is interior to
`Omega`. A single membership evaluation of a probe point `q` decides it: take
`q` to be the curve's certified midpoint translated by `delta` along the
certified inward normal, with the translation sign fixed by the component's
orientation sign (`oriented_area`). The landed membership predicate is the
ray-crossing parity test of `q` against the CLOSED WALK (certified contact
anchor polyline plus the last-to-first closing domain edge): if the predicate
certifies `q` inside and `q` stays in the unit square, then `Omega` is the
region containing `q` and `E` is the edge path on that side; otherwise the
probe fails and the task refuses typed (never guessed). This is the packet's
region-choice lemma: an open certified curve plus ONE certified membership
evaluation at a constructed probe certifies the region, using the landed
membership predicate as the certificate.

LP-FLUX-WIRE-2 implements the predicate as `bd_bridge::membership::
region_side_probe` / `point_in_closed_walk` (the certificate is the certified
anchor polyline; a point on an edge counts as inside, conservatively) and
carries its `Option` result on `PairFluxComponent.region_side`.

### 15.4 Certified width (P3; cites ATOMS A4 + K3-L)

`integrand_upper` is a rigorous whole-strip bound: the monomial convex-hull
coefficient majorant `sum_m |c_m| max|u|^a max|v|^b` evaluated over the
rho-INFLATED panel box (`max|u| <= u_bound + rho`, `rho = panel.tube.radius`),
every operation outward-rounded. The certified LENGTH bound is deferred
(P3b, LP-FLUX-WIRE-2): LP-FLUX-TRIM-1 implemented the interval derivative-norm
sup `(b - a) * (sum_k k |c_{k,1}| scale^{k-1} + sum_k k |c_{k,2}| scale^{k-1})`
but its monomial L1 form widens the crossing fixture's leaf bracket past the
volume budget, so `arc_length_upper` remains the landed Chebyshev float
estimate (unrounded samples plus the hard-coded Lebesgue constant), and the
`PANEL_FIT_MAX_DEGREE` = 8 cap remains load-bearing for that estimate. A
tighter certified length (a Bernstein-basis derivative-norm bound) is its own
future packet; the degree-8 guard stays until then.

### 15.5 Covered-once (P5; cites K6/L5)

Before summing, every pair of components across a task's whole candidate set is
checked with the conservative overlap predicate: overlapping `(u, v)` bounding
boxes of the nodes AND overlapping `lambda` ranges within
`CURVE_FLUX_OVERLAP_TOLERANCE` imply overlap, and any overlap refuses the task
typed `CurveFluxIneligibility::OverlappingComponents` (counted, never guessed).
This is the conservative rule; real dedup is NOT in scope. LP-FLUX-WIRE-2 wired
it into the producer: each `PairFluxComponent` carries its `ComponentFootprint`,
and the install site runs `install_curve_flux_task_overlap` over the task's
whole candidate set before the bracket concat.

### 15.6 The wiring audit's two confirmed fixes (S1/S2)

* **S1.** The edge-terminal classification uses the CERTIFIED-BOX test: a
  component is edge-terminal iff a terminal node's certified `domain` box
  reaches the domain edge (`interval[0] <= 0` or `interval[1] >= 1`). The
  1e-12 point test is retained only as a fast pre-filter that can only
  over-include (never under-include).
* **S2.** The armed producer must NOT re-run `pair_projection_census(a, b)` at
  the install site; the census the funnel already ran is threaded to the
  install site (the re-run is the measured +12.7 s mono / +137 s EC armed
  overhead). LP-FLUX-WIRE-2 landed this: the trace block captures the armed
  census's `flux_records` and the install site reuses them (running the census
  once only when the trace block did not).
## 16. The certified closure lemma (LP-FLUX-CLOSURE-1, 2026-10-08) — closure as a certificate, not a float margin

*This section is the theory home of the tracer-side closure certificate.
It is a corollary of the landed section-12 branch-chaining (Lemma A/A'),
not new math, and it writes down what the landed `TraceOutcome.closed`
heuristic is NOT. The evidence for the amendment is the LP-AUDIT-LIFT-1
L6 MISMATCH: `TraceOutcome.closed` is the margin-expanded containment of
a float Newton anchor in a certified reach box (`domain_margin` 0.05), a
heuristic that flowed verbatim into `CertifiedComponent.closed` and so
into SOUNDNESS-1's closed-only eligibility as if certified.*

### 16.1 The claim

The slab chain certifies the branch uniquely from node to node: section
12's parametric Krawczyk tube `Cert_a(B_phi x T_B)` covers the
continuation, so a single branch is carried across the walk's slabs. Let
`K(X_end)` be the certified box of the final slab and `K(X_0)` the
certified box of the first slab (both are the landed `Slab.certified`
C-TUBE enclosures, `K(X) = K(Y)`-verified and hence the same certificate
object the exit seal starts from). If `K(X_end) cap K(X_0)` is non-empty
under outward rounding, then the branch returns to its start
neighborhood, and the curve closes through the glued certificate chain.
This is the closure lemma.

The lemma carries one proviso: the walk's covered arcs must be unique
(the covered-once rule). That proviso is NOT proved here; it is the
component-level overlap predicate booked to LP-FLUX-TRIM-1 (section 15 /
the K6 dedup analysis). The certificate therefore asserts the geometric
return to the start neighborhood, not single coverage; a component that
also passes TRIM-1's overlap predicate is a fully certified closed trim
boundary.

### 16.2 The landed statement

The landed implementation keeps `TraceOutcome.closed` as the heuristic
(a SCHEDULING fact for the projection, stitched-fragment and census
consumers) and adds the certificate as ADDITIVE telemetry, so the disarmed
path is byte-identical and every existing consumer is unchanged:

- `TraceOutcome::closure_certificate() -> ClosureCertificate` is
  `ClosedCertified` exactly when `closed` holds, the chain is unambiguous
  (`!ambiguous` and `slabs.len() >= 2`), and
  `certified_boxes_meet(first.certified, last.certified)`; otherwise the
  heuristic `closed` is `ClosedHeuristic`, and `!closed` is `Open`.
- `certified_boxes_meet(a, b)` is the outward-rounded non-empty
  intersection: `next_down(max lo) <= next_up(min hi)` on every axis, so
  an honest gap survives as disjoint (the near-miss is not certified).
- `TraceOutcome::eligible_closed()` is the eligibility mapping: the
  heuristic folds to `false` (`ClosedHeuristic` may exist as a component;
  it just cannot close a trim boundary). The same certificate and mapping
  are surfaced on `CertifiedComponent`
  (`closure_certificate` / `eligible_closed`, derived from
  `nodes[i].domain`, the lift's copy of `Slab.certified`).

The certificate is cheap and computed on demand rather than stored, so no
`TraceOutcome` / `CertifiedComponent` literal changes and the frozen
suites (`lp_bridge1`, `lp_bridge2`, `lp_flux_soundness1`,
`lp_curveflux1`, `lp_curveflux_wire1`) are untouched.

### 16.3 What the lemma does and does not claim

It claims ONLY that the certified intersection of the first and final
slab boxes is a sufficient certificate of the return to the start
neighborhood, given the section-12 chain and the covered-once proviso. It
does NOT claim single coverage (TRIM-1 owns that), and it does NOT
tighten or loosen any tube certificate. The census counters that split
`ClosedCertified` from `ClosedHeuristic` on real rows are the
orchestrator's post-merge measurement (with TRIM-1), and are the first
honest measurement of how much of a real model's trim boundary is
certifiably closed; that split feeds the construct-probability estimate
directly.
