# The BC roadmap as a theory proposal — the formal skeleton for offline audit

*Written 2026-10-09. Purpose: state the ENTIRE packet roadmap as a chain of
definitions, axioms, and lemmas ending in the shipping predicate, so that an
external auditor can verify formal correctness offline. The auditor receives
this document, FS (`docs/FORMAL_SYSTEM_BREP_GENERATION.md` — the axiom base),
and the T1–T9 deliverables (`docs/BC_THEORY_PROBLEMS.md`) as they complete.
Every lemma carries a discharge status: PROVEN (discharged by landed,
audited machinery), OPEN-T# (a T-problem in flight), or OPEN-UNBOOKED (a
slot the roadmap needs that no T-problem yet covers — the audit's most
valuable finds). The pipeline stages are maps; the lemmas are their fidelity
obligations; the master theorem composes them.*

---

## 0. The one-paragraph statement of the program

For the two corpus rows, the kernel constructs the boolean result as a
B-rep solid through a staged pipeline (operands → lift → contact → split →
classify → decide/assemble → emission → tessellation), under backward-error
semantics: the shipped object is certified to be the EXACT regularized
boolean of an input perturbed by at most τ_in, up to ambient isotopy and
representation error τ_rep, with every combinatorial decision graded
(certified / snapped / float-decided) and located in a ledger. The roadmap
claims that the pipeline stages compose: the conjunction of stage lemmas
L0–L8 (below) yields the master theorem MT, whose conclusion is the
construction predicate (the outcome test's clauses 1–3), with clauses 4–5
(volume vs OCC, render match) as external oracle checks rather than
derived properties.

## 1. Definitions

- **D1 (carrier).** A spline face carrier is
  `SplineFaceCarrier { surface: BSplineSurface<Vector4>, periodicity:
  {Open, ClosedU, ClosedV, ClosedUV}, tolerance: f64 }`. The carrier's
  `surface` is the EXACT stored construction surface (reboxed, never
  approximated). Canonical carriers (plane/cylinder/cone/sphere/torus)
  are exact by the existing recognition.
- **D2 (true boolean).** For inputs A, B (solids whose faces are carriers
  per D1 or canonical), `op ∈ {∪, ∩, −, △}`, the true result
  `op(A, B)` is the regularized boolean per FS §13 — a point-set object
  defined by material state, independent of any representation.
- **D3 (the pipeline).** The construction is the composition
  `operands → lift → contact → split → classify → decide/assemble →
  emission → tessellation`, each stage a map with the input/output spaces
  of §3. A stage REFUSES (typed, located) or DELIVERS; it never returns an
  unrecorded approximation.
- **D4 (decision grades).** Every combinatorial decision (contact class,
  flip parity, fragment membership, coincident state) carries a grade:
  certified (proof with margin m > 0), snapped (η ≤ τ_in from an exactly-
  decidable configuration, decided symbolically there, η charged), or
  float-decided (unproven; recorded). Decision 2A.4/D7.
- **D5 (the ledger).** The `PropertyLedger`: per-property status and
  magnitude; per-decision grade, location, margin-or-η; τ_in charged;
  per-chain-step margins. A refusal that cannot fill every field is a bug.

## 2. Axioms (the axiom base the auditor takes as given)

- **A1 (FS).** The cited FS sections: §0.1 (master semantics), §1.1
  (B-rep invariants), §5 (clustering/collapse, joint admissibility), §6
  (representation fidelity, isotopy (i)–(iv), arrangement labels §6.3),
  §8 (periodicity), §9.2 (classify-before-solve; never subdivide at a
  decidable degeneracy), §12 (membership by propagation, flip parity,
  CLS-SEED-001, CLS-PROP-001), §13/§13.1 (boolean reconstruction, the
  material-state rule), §18 (composition, conditioning, margins), §19
  (repair, charging τ_in).
- **A2 (frozen contracts).** C1 types (`Policy`, `PropertyLedger`,
  `Delivered<T>`, `LocatedRefusal`, `TrimmedFace`, `P2Grade`), C2
  (`boolean_with_policy`), C3 (the spline×spline seam
  `SplineSplineSsiEntry` + `SplineFaceCarrier`, in truck-geometry after
  BC-SHIM-1B), C4 (census verdicts, incl. `not_built`).
- **A3 (owner decisions).** D1–D7 as taken (build spec §3): the budgets
  τ_in = τ_rep = τ_col = 0.1 mm (subject to the FS lfs gates); required
  P1/P2/P3/P5, reported P4; D7 PROVISIONAL (float-decided permitted,
  ships as `constructed_with_notes`); the outcome test as the five
  clauses.
- **A4 (existing audited machinery).** The certified funnel's trace/stitch
  substrate (the LP program's audits: K1–K7 correspondence, S1/S2, the
  soundness/closure suites); the shapeops pipeline's canonical correctness
  (its landed suites); the splitter's parametric exactness on given
  polylines; meshalgo's canonical tessellation.
- **A5 (oracle).** The OCC reference (`corpus/ttc/reference/*.json`,
  bit-identically reproduced 2026-10-09) is an EXTERNAL oracle: agreement
  with it is evidence, not certificate. It appears only in the outcome
  test's empirical clauses, never in the derivation.

## 3. The stages as maps, with their error semantics

| stage | map | input → output | error semantics |
|---|---|---|---|
| S0 operands | recipe → solid | exact carriers | NONE at carrier level (A4; the "carriers exact" binding choice) |
| S1 lift | stored face → `BoundedStratum::Spline(carrier)` | reboxing | NONE (identity on the surface); the only content is periodicity classification |
| S2 contact | pair of carriers → `ContactEvent` stream | the seam's certified covers | the locus is certified WHERE the tracer certifies; uncovered loci are TYPED (snapped or located) |
| S3 split | events + shells → `FragmentMesh` | parametric-exact on the given polylines | the polylines' own fidelity (T1's business), not the splitter's |
| S4 classify | fragment mesh → per-fragment material state | joint decisions, graded | wrong-but-graded decisions are bounded by T5's lemmas; inconsistencies are contradiction witnesses |
| S5 decide/assemble | classification → kept fragments → shell/solid | combinatorial | P1 gates after assembly (link + Euler); failures refuse located |
| S6 emission | kept fragment → output face | trim representation | τ_rep-bounded by T1's certificates |
| S7 tessellation | output face → mesh | render tolerance | P5, per-face, by T8 |
| S8 chain | op outputs → next op's operands | carriers exact, trims recomputed | per-op τ_in accounting; no τ_rep compounding (binding choice, 2A.7) |

## 4. The lemma chain

**L0 (operand exactness).** Each row's operands (lofts, sweeps, canonical
solids) are exact at the carrier level: the constructed surface IS the
recipe's surface, and placements/mirrors act by isometry.
*Discharge: PROVEN* — the landed constructive machinery (certified lofts,
`facet_sweep_certified`, the placement algebra) + A4. The mirror
orientation flip's bookkeeping is checked by BC-080's tests (residual:
LOW).

**L1 (recognition faithfulness).** `recognize_spline_surface` reboxes the
stored surface without approximation and classifies periodicity correctly
from knot structure; `CanonicalCarrier` and the canonical recognition are
untouched (bit-identical).
*Discharge: BC-020's construction + tests* — PROVEN by construction once
BC-020 lands (the reboxing is identity; periodicity is a knot-structure
computation with its own test per case). Residual: the Nurbs→BSpline
conversion's weight handling — covered by BC-020 test (iv).

**L2 (contact coverage).** Three sub-lemmas:
- **L2a (curve coverage).** For each touching pair, the seam's components
  cover the true intersection curve of the two carrier surfaces within
  the pair's domain: every point of the true curve is within certified
  distance of a traced sample, or the pair is TYPED unresolved. *Discharge:
  the tracer's certified machinery (A4) — PROVEN for the funnel's pairs;
  the seam reuses it unchanged. The I1 probe measures it on real
  geometry.*
- **L2b (event encoding).** The T3 contract's encoding (segmentation,
  endpoint sharing, ordering) preserves L2a: no traced point is lost or
  duplicated between events, and loop closure at the splitter is
  decidable from the emitted stream. *Discharge: OPEN-T3.*
- **L2c (degeneracy typing).** Every pair whose configuration is within
  τ_in of a degeneracy is decided by the snap rule with joint cluster
  admissibility, or refused located; no pair subdivides to budget at a
  decidable degeneracy. *Discharge: OPEN-T5 (lemmas 2, 3) for the
  correctness of the snap; the machinery is BC-060's.*

**L3 (splitter compositionality).** The splitter's output fragments'
parametric boundaries realize exactly the curve arrangement given by the
events (combinatorial exactness in parameter space), including the
periodic-unwrap semantics; no arrangement feature is created or destroyed
by the splitter.
*Discharge: PROVEN for canonical pairs (A4, the landed suites); the spline
pairs inherit it because the machinery is surface-blind (the 2026-10-09
audit: 4 `Surface::` mentions in split.rs) — the auditor should verify
this inheritance claim against the event contract of L2b (the one place
new surface-type content could enter). Residual: LOW, contingent on T3.*

**L4 (global classification consistency).** The classifier outputs a
material state per fragment that is (i) jointly consistent across the
parity graph, with any cycle disagreement raised as a contradiction
witness localizing the arc; (ii) graded per D4; (iii) for spline shells,
reached via the cell-containment route (BIE-006 pattern) or the ray route
per T4's decision rule.
*Discharge: the propagation machinery is PROVEN (A4: CLS-PROP-001 landed);
the spline route's soundness is OPEN-T4 (route decision) + OPEN-T5
(snap/membership lemmas 1–4).*

**L5 (assembly validity).** The assembled shell satisfies the FS §1.1
invariants (coedge pairing, links, Euler necessary-only, same-parameter
over the whole span, domain–boundary correspondence, nesting, wedge
non-degeneracy) IF AND ONLY IF the classifier's output was consistent
(L4) AND the emitted faces satisfy T1/T2's construction obligations. The
P1 gate detects, never repairs, violations.
*Discharge: the gate machinery is PROVEN (A4, `Solid::try_new` + homology);
the iff's right-hand side is OPEN-T1/T2 (what emission owes).*

**L6 (emission fidelity = P3).** Every emitted output face carries: the
trim curves' certified tube bounds (T1.2), the same-parameter certificate
over the whole span (T1.3), the one-sheet discharge (iv-b), and
arrangement-label preservation (FS 6.3). Together with L3/L5 this yields:
the emitted solid B_out satisfies `d_H(B_out, op(x̃)) ≤ τ_rep` for the
perturbed input x̃ of the master theorem.
*Discharge: OPEN-T1 (the theorems) + OPEN-T2 (the case completeness).*

**L7 (tessellation fidelity = P5).** The tessellation of each output face
is within render tolerance of the face, with the sliver analysis bounding
the pathological case or precluding it splitter-side.
*Discharge: OPEN-T8 (DEFERRED until I2 measures; may dissolve).*

**L8 (chain composition).** A K-op chain consumes τ_in per operation
(snap charges are fresh per op), does not compound τ_rep (carriers exact,
trims recomputed), and the n-ary fuse's fold order does not change the
result solid up to isotopy within budget — or the order-dependence is
detected and recorded. Topological condition ε_i < 𝔪_i checked per step;
failure refuses `CompositionMarginExhausted` naming the step.
*Discharge: OPEN-T6.*

**L9 (the instrument claims — meta).** The census instruments observe what
they claim: `not_built` detects result==operand; the dry-trace enumerates
ops at the authoring layer; `constructed_with_notes` carries every
float-decided decision. An instrument that reads degenerate has FAILED
(ORCHESTRATOR rule). *Discharge: PROVEN for the landed shims (BC-SHIM-2's
tests, BC-010's verified blindness finding and its fix in flight);
residual: the dry-trace's completeness is BC-SHIM-2A's smoke test.*

## 5. The master theorem

**MT.** Given A1–A5 and lemmas L0–L9, for each row: either the pipeline
REFUSES with a `LocatedRefusal` naming a property, location, magnitude,
budget, and resolution; or it DELIVERS a solid B_out together with the
ledger, such that there exists an input x̃ with d(x̃, x) ≤ τ_in (the
charged snaps and decisions, accounted per L8) for which:

1. B_out = rep(op(x̃)) — the representation of the exact boolean of the
   perturbed input (L2, L3, L4, L6);
2. d_H(B_out, op(x̃)) ≤ τ_rep (L6, with T1's certificates);
3. B_out ≃ op(x̃) by ambient isotopy satisfying FS 6.2 (i)–(iv) (L5, L6);
4. every combinatorial decision is graded and located in the ledger, with
   τ_in consumption accounted (L2c, L4, L8);
5. the solid passes the P1 gates (L5).

*Derivation obligation (what the auditor checks):* the composition
S0∘…∘S8 applied to exact carriers yields (1)–(5) as a direct induction
over the stage maps, where each stage's error semantics (§3 table) is
exactly its lemma's conclusion. The induction has NO gaps if and only if
every "error semantics" cell in the §3 table is discharged by a lemma —
the auditor's first task is to try to break the induction by finding an
unconstrained error channel between two stages.

**Corollaries (the outcome test's clauses).**
- Clause 1 (no refusal): MT's deliver branch.
- Clause 2 (not-an-operand): a combinatorial check OUTSIDE the theory —
  it guards the EMITTER (the verified base-operand emission defect), not
  the mathematics. The auditor should treat it as the harness axiom.
- Clause 3 (P1 + P3 + graded P2): MT's (5), (2), (4).
- Clause 4 (volume within ~1% of OCC): EMPIRICAL (A5). The theory makes
  no forward claim against the TRUE input (only against x̃); agreement
  with OCC is the external cross-check that the perturbation was not
  exercised. The certified bracket, when computed, is the internal
  cross-check (does the float volume land inside it?).
- Clause 5 (render matches): P5 (L7) + the empirical check.

## 6. What the auditor must try to break (the audit checklist)

1. **Induction completeness** (§5): find any error channel between stages
   not covered by a lemma — e.g., a stage that mutates shared state, an
   implicit re-parameterization, a tolerance used in two stages with
   different meanings (INSERTION_TOL = 1e-2 in shapeops vs the Policy's
   τ_in — reconcile these two constants explicitly; this is a REAL
   candidate finding).
2. **L2a's transfer**: the tracer was audited inside the funnel's
   contract (per-pair certified boxes). The seam exposes curves for
   SPLITTING — a different consumer. Verify the audit's obligations
   transfer (what the funnel proved about brackets may not prove what
   trimming needs about curve position).
3. **L4's route soundness**: the cell-containment route for splines seeds
   bits from region representatives — verify the representative's
   containment decision is itself graded (a float containment test is a
   float-decided P2 decision and must be ledgered as such, not silently
   upgraded by the cell machinery).
4. **The accounting**: τ_in charged per op — but a snapped decision at op
   i perturbs the input to op i+1. Verify the per-op-fresh accounting
   against L8's lemma: the perturbation BUDGET is per-op but its EFFECTS
   flow through the chain as a different input; the topological condition
   ε_i < 𝔪_i is what guards this, and the auditor should confirm the
   ledger records enough to evaluate it post hoc.
5. **D7's basis**: T5's lemma 5 is load-bearing for the provisional D7.
   If no runtime-checkable condition exists, `constructed_with_notes`
   shipping is a POLICY risk transfer to the owner, not a theorem — say
   so in the ledger's wording.
6. **The constant reconciliation** (from 1): INSERTION_TOL (0.01 mm,
   shapeops) vs τ_in (0.1 mm, Policy) vs τ_rep (0.1 mm) vs the corpus
   render deflection (0.58 mm) vs the corpus repair max tolerance
   (0.01 mm). State the intended ordering and which proofs use which.
7. **Exhaustiveness of T2's case table** and **T1's assumption flags**:
   every flagged assumption is a hole in MT until discharged.

## 7. Status summary (the honest scorecard)

| lemma | status | discharged by |
|---|---|---|
| L0 operands | PROVEN | landed constructive machinery |
| L1 recognition | PROVEN-on-landing | BC-020 + tests |
| L2a curve coverage | PROVEN (funnel contract) / transfer under audit | tracer + I1 |
| L2b event encoding | OPEN-T3 | T3 |
| L2c degeneracy typing | OPEN-T5 (machinery: BC-060) | T5 + BC-060 |
| L3 splitter compositionality | PROVEN for canonical; spline inheritance contingent on T3 | audit item 2 |
| L4 classification consistency | PARTIAL (propagation proven; spline route OPEN-T4; grades OPEN-T5) | T4, T5, BC-060 |
| L5 assembly validity | gate PROVEN; right-hand side OPEN-T1/T2 | T1, T2 |
| L6 emission fidelity | OPEN-T1 (the program's core) | T1, T2 |
| L7 tessellation | OPEN-T8 (deferred) | T8, BC-090 |
| L8 chain composition | OPEN-T6 | T6, BC-070 |
| L9 instruments | PROVEN for landed shims | BC-SHIM-2/2A |

The roadmap's correctness is therefore: **the frame is complete (every
stage has a named obligation), the axioms are fixed, five lemmas are
proven or proven-on-landing, and six are open with booked discharges
(T1–T6).** The offline audit's job is to verify the frame has no missing
lemma (checklist 1 is the sharpest test) and to grade each discharge as
it lands.
