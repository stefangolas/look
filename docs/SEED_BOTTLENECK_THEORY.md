# The Certified-Boolean Admission Pipeline: Formal Theory, Measured Bottleneck, and Fix Program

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

**Surfaces.** Each patch is P : D ⊂ ℝ² → ℝ³, P = N/w, with N a bivariate
tensor-product Bernstein polynomial map and w > 0 a polynomial weight. Two
opposing patches P₁, P₂ induce the **contact map**

  F = P₁(u,v) − P₂(s,t) : D₁ × D₂ ⊂ ℝ⁴ → ℝ³,

and the **cleared polynomial form** G = w₂N₁ − w₁N₂, with G = 0 ⇔ F = 0
wherever both weights are positive — identical zero set, no interval
division (division is the dominant dependency-blowup source under outward
rounding).

**The contact set.** If 0 is a regular value of F, then C = F⁻¹(0) is a
compact C¹ 1-manifold — the contact curve — with tangent field τ*(x) ∈
ker DG(x) ≠ 0, computable as the vector of signed 3×3 minors of the 3×4
Jacobian. Transversality of the intersection is the uniform rank condition
⟦n₁ × n₂⟧ ∋/∌ 0 along C (the two surface normals never parallel).

**Certified inclusion.** For any box X ⊂ ℝ⁴, outward-rounded Bernstein
evaluation gives ⟦G⟧(X) ⊇ G(X), ⟦DG⟧(X), ⟦D²G⟧(X); the convex-hull
property bounds polynomial ranges by coefficient hulls. These are the
*certified inputs*: the pipeline may assume sound enclosures everywhere
below.

**The certification primitive.** For a *square* system S: ℝⁿ → ℝⁿ with
interval enclosures, the Krawczyk operator on a box X with midpoint m and
midpoint-inverse preconditioner Y ≈ (DS(m))⁻¹ is

  K(X) = m − Y·S(m) + (I − Y·⟦DS⟧(X))·(X − m),

and K(X) ⊆ int X certifies: S has *exactly one* root in X, Newton converges
to it from anywhere in X, and the enclosure refines quadratically. The
contraction quality is governed by ω·w(X) with ω the local conditioning of
DS — square-system certification is only available where the box is small
relative to the inverse conditioning. Krawczyk is meaningful **only for
square systems**: on an underdetermined system whose solution set is a
curve, no box meeting the curve can pass the containment test.

**The decomposition requirement.** To transport the Green/Stokes flux over
the boundary arrangement, the pipeline needs a *certified cell
decomposition* of each pair's contact structure: boundary crossings (points
where C enters/exits a box — square 3×3 face systems), turning points
(critical points of coordinate functions along C), and monotone arcs
between them. Boundary + turning seeds make the arc structure
certifiable; without turning points, monotonicity certificates must
substitute (see §6).

## 3. The funnel, with measured costs

1. **Broad phase.** BVH over patch control hulls → 233 candidate pairs.
2. **Cover.** Dyadic subdivision of each kept patch's domain; a sub-box is
   *clear* if per-axis control-range separation certifies its image
   disjoint from every opposing patch; surviving leaves are cover cells.
   Measured: 2,384,069 separation calls; 6,378 cover cells; depth-0 settle
   rate 28%; per-cell candidate fan-out ≤ 13 (broad phase is not the
   bottleneck).
3. **Pair qualification** (per pair, parallel across pairs): hull gate
   (74/233 pairs certified disjoint after ≤ 8 refinement levels), then the
   interior machinery (§5), then tracing/projection.
4. **Verdict.** All-or-nothing; any refusal declines with a typed payload.

Whole-row walls: 105.8 s / 62.2 s (two runs, counters bit-identical).
Pair-stage thread-sums: 430 s over a 105.8 s wall ⇒ ~41% pool utilization
on 10 physical cores. The refusal payload now carries real spend (κ):
29,874 refinement steps against a 1,000,000-cell allowance — **resource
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

The arithmetic `33,480 = 465 leaf boxes × 8 faces × 9 canonical starts`
shows the counter is a *float-Newton start count*, freshly recomputed and
deterministic — not a carried artifact. Three independent defects were
then found and fixed in the *measured* code:

**(a) The dead face float arm.** The face solver's f64 Newton evaluated the
*quotient* form P₁/w₁ − P₂/w₂, whose cancellation floor near a root exceeds
its hardcoded 1e-14 acceptance — so it converged 0/33,480 while the
*cleared* form with a 1e-12 tolerance converges ~100% on the same starts.
Lesson: a proposer's acceptance test must sit above the evaluation's
rounding floor; better, the proposer should never gate the judge.

**(b) The unreachable a-posteriori device.** The derived-radius Krawczyk
ladder landed *behind* the converged-polish gate — dead code on this row.

**(c) The gauge-existence obstruction.** The interior route certifies
points of the square system S_a = (F, ⟨a, τ*⟩). On an *open arc* of C
inside a box, ψ_a = 0 requires the tangent to sweep the hyperplane ⊥a
*within that box* — generically false, and false more often as boxes
shrink. Subdivision starves the strategy; on monotone arcs no interior
seeds exist at all, and the pipeline refused pairs whose decomposition was
already complete.

**(d) The decisive finding.** Instrumented discriminators (thread-independent
atomics at the push site, entry counters, path counters) settled where the
row's time actually goes: on the failing cut, **every candidate pair is
consumed by the recursive certified gate partition** — the per-pair path
counter reads gate_partitions = 1, while the dovetail/ψ_a machinery's
entry counters read 0 on all 233 pairs. **The interior point-certification
machinery — the target of all four prior fix rounds — is never executed on
this row.** The smoking gun: the gate's totality-violation counter reads
exactly 141, the refused-pair count.

**(e) Telemetry gap (parallelism).** The separation predicate's origin
counters increment 18,958 times (= the cover work spent, exactly) on rayon
worker threads, while the coordinator-side fold captures 0: thread-local
telemetry without per-job folds reads zeros under data parallelism. Two
instrument generations were invalidated by this and by fixtures that never
execute release-only code paths.

## 5. The live path: the recursive certified gate

What actually runs per pair (release configuration): hull gate → SCT cone
partition → **recursive certified gate partition**, which classifies each
sub-box into:

- **E** — certified empty: 0 ∉ ⟦G⟧(X) (exclusion by inclusion function);
- **T** — trace-ready: the cleared-minor transversality tests pass (the
  contact structure is certifiably regular and boundary-complete);
- **R** — residual/unfinished: neither certificate closes the box.

Totality requires the partition to be complete — every sub-box in E ∪ T —
possibly after subdivision within budget, with a dodge mechanism
(re-anchoring the partition) for hard boxes. Measured on the failing row,
per pair: gate face solves 464/233 ≈ 2, dodge candidates 1,298, and
**totality violations 141 — exactly the refused-pair count**.

**Formal statement of the bottleneck.** The gate's E and T certificates
are too weak on this geometry class: E is width-limited (the hull of ⟦G⟧
over a wide box contains 0 even at good separation — the anisotropy loss
of per-axis/per-patch hulls on lofted patches), and T's premises fail
wherever the regularity/boundary facts cannot be closed at the available
box scale. The residual class R therefore does not shrink to zero within
the subdivision budget; totality fails; the pair refuses. Everything else
measured — the flat pair-cost distribution (top decile 31%), the absence
of near-degenerate geometry (minimum control-net gap 2.31), the 90% distinct
face-subproblem rate (nothing to memoize), the 41% pool utilization — is
secondary to this.

**What the 141 = 141 match proves — and does not.** It localizes *where*
the refusal happens (the gate's totality check), not *why*. The
discriminating measurement is per residual box at termination: its width,
depth, and stop reason; then a float probe of the box — does it contain a
curve point (a T-closure failure)? Is ‖n₁ × n₂‖ small there (a degeneracy)?
Or is it curve-free (an E-closure failure)? That trichotomy selects the
lever: exclusion strengthening, monotonicity/T-closure, or — if the
contacts are genuinely near-non-transversal — a different certificate
class altogether. This measurement is booked (LP-GATE-DIAG-5) and must
precede the fix.

## 6. The fix program, retargeted at the live path

All of the following preserve the soundness contract (outward-rounded
certificates only; float = proposals). Ranked by expected leverage given
§5, pending the DIAG-5 discriminator:

1. **Monotonicity certificates (ranked first — they let T close boxes
   without interior seeds).** If some component of the tangent-bracket
   enclosure excludes zero on a box (0 ∉ ⟦τ*ⱼ⟧(X), evaluated in centered
   form), then C ∩ X is monotone: no closed component, every component
   meets ∂X. One gap must be closed for full accounting: monotonicity
   gives arcs whose *endpoints* lie on ∂X, but pairing entry and exit
   points when several arcs cross one box needs an additional argument —
   ordering along the monotone coordinate j, or certified tracing.
   Completeness of boundary seeds is not yet connectivity of the curve
   graph; the pairing argument is part of the fix, not an afterthought.
2. **Stronger exclusion (shrinks R directly).** Subdivided Bernstein hull
   exclusion on the cleared difference system G — but stated honestly:
   **without preconditioning it is no stronger than the current
   polynomial hull.** At w ≡ 1, G's 4-variate Bernstein coefficients are
   exactly N₁ᵢ − N₂ⱼ, whose per-axis range is the per-axis hull
   difference; all of the gain comes from the preconditioner, plus
   something from genuinely rational weights. "Midpoint-Jacobian
   preconditioning" requires definition, since DG is 3×4: the meaningful
   object is a 3×3 *left* preconditioner — the inverse of the
   best-conditioned 3×3 minor of DG at the box midpoint, or an
   orthogonal frame from its SVD — applied to G before taking
   coefficient hulls. Done this way the operator is essentially the
   oriented-slab bound: the two fix formulations converge.
3. **A-posteriori certification at float roots — corrected and
   conditional.** Two corrections to the earlier statement. First, "root
   existence holds by construction" is wrong: x* is a float
   approximation; existence is exactly what Krawczyk certifies (the
   section pin makes the determinant d·τ* = |τ*| and the pinned row
   constant — the *conditioning* is by construction, the *existence* is
   the certificate's output). Second, this fix certifies *points*, and
   the measured finding is that point certification is not on the live
   path. It earns its place only by a stated consumer: certified points
   feed E/T box classification (a certified point inside a box proves
   the box is not E, directing it to T-closure; certified points seed
   the continuation of fix 4) — otherwise it is demoted below 1 and 2.
4. **Continuation for tracing.** Certified path tracking with
   parallelotope frames aligned to τ* (step size bounded by
   curvature·width), fusing the tangent bracket and the transversality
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
  (arithmetic identities like `465 × 8 × 9 = 33,480`) are the cheap
  defense.
- Separating "the code never ran" from "the code ran and failed" is the
  first diagnostic of every round; the four-round stall was precisely a
  failure to make this separation early.

## 8. The tangential-arrival defect (formal statement, from the line-level audit)

### 9.1 Definitions

For a leaf box X ⊂ ℝ⁴ and coordinate j, the **face system** at xⱼ = c is
F|_{xⱼ=c}: ℝ³ → ℝ³ with Jacobian (up to column order and sign) the free
minor Δⱼ = the 3×3 minor of DG with column j removed. The face system's
roots are the crossings of C with the hyperplane xⱼ = c. Krawczyk
certification on the face system requires Δⱼ nonsingular on the box — i.e.
|τ*ⱼ| bounded away from zero, since Δⱼ's determinant is ±τ*ⱼ.

A face solve ends in the **tangential event** when (i) no float proposal
certified, and (ii) the tangency evidence persists: every node of a
subdivision tree has its centered minor enclosure containing 0
(⟦τ*ⱼ⟧(X′) ∋ 0 for all refined X′ ⊆ X).

**Geometric meaning.** A tangential event on face xⱼ = c means the
pipeline could not certify that C crosses the hyperplane transversally —
either C *touches* xⱼ = c tangentially (a turning point of the coordinate
function xⱼ|_C: an interior critical point of the Morse decomposition),
or the inclusion is too wide to decide. In the Morse decomposition of C,
turning points are *required nodes*: the arcs of C are bounded by boundary
crossings and turning points, and a box whose curve turns at a face
contributes an arc pair that enters and leaves through the same face.

### 9.2 The implementation defect (three violations of the decomposition contract)

**V1 — evidence discarding.** The leaf-level flow refuses the leaf at the
first tangential event, *before* the loop-free, absence, gate and interior
stages:

  if boundary.nontransverse.is_some() → Err(BoundaryNontransverse)

Discarding: every certified boundary root on the leaf's other faces —
certified entry/exit points of arcs that terminate at the turning point —
is thrown away with the leaf. The decomposition contract requires those
crossings as arc endpoints; the implementation destroys them.

**V2 — verdict mislabeling.** The leaf loop's pair-level refusal label is
a hardcoded default: any leaf failure (tangential refusal, isolation
incompleteness, empty set) is reported to the pair ledger as
`seed_direction_unresolved`. Five rounds of diagnosis — including the
gauge-existence analysis — were aimed at the direction machinery on the
strength of this label, while the measured discriminators
(sdi_calls = 0, gate_partitions < pairs) proved the direction machinery
never executes. The label is not evidence.

**V3 — telemetry invisibility.** The leading refusal class's counter
(`boundary_nontransverse`) folds into the pair census but is not rendered
in the door-level counter output; the float existence probe that answers
the discriminating question (does a contact zero exist in the searched
box? at what conditioning and boundary distance?) landed as LP-DIAG-3 but
was never armed in any census run (gated on `LOOK_NEWTON_PROBE`, unset).

### 9.3 The theorem-backed repair

The turning point is certified, not feared. At a nondegenerate fold of
xⱼ|_C (the Morse premise: ∇(τ*ⱼ|_C) ≠ 0 along C at the point), the square
system

  Sⱼ = (F, τ*ⱼ) : ℝ⁴ → ℝ⁴

has an isolated root at the turning point, nonsingular by construction
(the gauge row is the tangent component itself; the 4×4 Jacobian's
determinant is |τ*| times the fold's nondegeneracy). Krawczyk applies
exactly as for any square system. **The landed machinery already computes
Sⱼ** — the direction-pinned interior system with a = eⱼ is τ*ⱼ — so the
repair is routing, not new mathematics:

1. a leaf with a tangential event on face xⱼ = c is *not* refused; its
   other faces' certified roots are retained;
2. the tangential face is routed to turning-point certification (the
   direction-pinned system with the tangential axis; a-posteriori
   certification at the float probe's roots per §6.3);
3. the arc-pairing across a tangential face follows the
   enter-and-leave-through-the-same-face rule (the Sederberg–Meyers-type
   argument for touches vs crossings), discharging the pairing obligation
   of §6.1;
4. leaf-level refusal codes propagate verbatim to the pair ledger (V2
   repair) and the counter renders (V3 repair).

**Residual empirical risk.** Whether the folds are nondegenerate (Morse —
certifiable by the above) or degenerate cusps (needing the tangency arm's
conditioning machinery, currently never engaged) is an empirical property
of the corpus geometry, decided by the armed probe's conditioning readings
(running).

### 9.4 Expected effect

With V1–V3 repaired, the 141 refusing pairs re-enter the decomposition
with their certified boundary evidence intact and their turning points
certified as first-class decomposition nodes. Pairs whose curves are
genuinely non-transversal will be *identified as such* by the same
machinery (the conditioning readings), which is the correct typed outcome
— distinct from the current blanket refusal.

## 9. Open items

- The E4 proposal counter (9,720) aggregates across the *multiple* funnel
  calls a model build makes (the row is several boolean operations); the
  per-call accounting is not yet separated.
- The projection stage (0-for-20 on certified pairs) is unattributed and
  becomes reachable once seeds flow.
- The integration/arrangement stages have never executed on a real row;
  their cost is extrapolation, not measurement.
