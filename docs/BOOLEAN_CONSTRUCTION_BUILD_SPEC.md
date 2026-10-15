# Boolean construction build spec — ship f1/monocoque and f1/engine_cover

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

*Drafted 2026-10-09 from the owner-directed course correction. Status: BOOKED
as the program spine. Dispatch plan: `docs/BOOLEAN_CONSTRUCTION_PACKET_SET.md`
(wave decomposition, contract shims, write-set pre-matrix). Supersedes the
phase sequencing in
`docs/BOOLEAN_REFUSAL_EPISTEMICS_PLAN.md` (its diagnosis and §9 risks remain
in force; its Part A/Part B phases are absorbed into S0–S9 here). Runs under
the in-session kernel-edit exception (`loop/IN_SESSION_EDITS`, owner-authorized
2026-10-09, branch `session/boolean-construction`) until the owner action in
the packet set's §0 retires or narrows it for wave dispatch.*

*Amended 2026-10-09 (boolean epistemics). §2A is NORMATIVE and adopts the
backward-error foundation of `docs/FORMAL_SYSTEM_BREP_GENERATION.md`
(henceforth **FS**). That foundation was written on 2026-08-16 and was almost
entirely unimplemented on the boolean path. Changes:*
- *P3 is restated in backward form;*
- *D4 is split into three budgets;*
- *P2 gains decision grades, with new owner decision D7;*
- *joint snap clustering, chain composition and representation fidelity are
  added to C1/S3–S6;*
- *refusals map onto the existing backward-error vocabulary;*
- *the §8 stage table is corrected.*

*Where this spec and FS disagree, FS governs unless the owner rules
otherwise.*

---

## 1. The goal

**Ship `f1/monocoque` and `f1/engine_cover`: the kernel constructs the actual
boolean result geometry — a closed, consistently oriented solid — tessellates
it, renders it, and answers the corpus probes from the constructed object.**

The rows ship when the outcome test of §4 passes on real geometry. Nothing
else is the goal. In particular:

- **Certified volume precision is NOT a goal or a gate** (owner ruling
  2026-10-09). The certified volume bracket is demoted to a diagnostic. No
  packet or step is dispatched at shrinking it.
- **Refusal honesty serves the goal; it is not the goal.** The refusal
  refactor is scoped to exactly what unblocks construction (S0, S2, S5) plus
  an off-path remainder (S9).
- The GAAP for progress reporting is the **construction gap ledger** (§8):
  ops unblocked per row, not counters.

## 2. The verified diagnosis (all command-verified 2026-10-09, HEAD `6bc36567`)

Why the rows do not ship today, and what the substrate reach actually is:

1. **The kernel constructs no boolean result anywhere.** `admit_swept_pair`
   returns only a volume certificate (bd_bridge.rs:11160);
   `dispatch_boolean` only classifies the carrier pair (bd_bridge.rs:7696);
   `append_node_mesh` / `append_node_mesh_cached` / `collect_node_payloads`
   emit the BASE OPERAND's mesh for any Boolean node (bd_bridge.rs:11514,
   11545, 12979); `truck123d` has no shapeops dependency. A "green"
   monocoque would render as the uncut skin.
2. **Demonstrated by render.** OCC reproduces the monocoque reference
   bit-identically (volume 634,804,090.918, 6,971 triangles). The kernel
   constructs the skin operand alone (volume 738.8e6 vs OCC 736.2e6, 0.37%,
   365,568 triangles) and renders it: a smooth closed skin — no cockpit
   opening, no rim, no bosses. The kernel's would-be boolean output is that
   skin. Artifacts: `probe_out/2026-10-09_construction/`.
3. **The gate that refuses the row is a volume-certificate verdict, not a
   geometry verdict.** The census at HEAD refuses `deviation_uncertified`
   (`kernel unresolved`) after 56.7 s in the funnel: bracket
   1.26456470207929611e6 vs target 4.01382308343058248e4 (31.5x), Δ = 0
   across every packet since 2026-10-05.
4. **`deviation_uncertified` is a borrowed label** (a curve/tessellation
   deviation witness, `truck-base/src/evidence.rs:120`, BG-CE-002) that
   collapses `BudgetExceeded` / `RefinementBudgetExceeded` /
   `RationalFluxInconclusive` (bd_bridge.rs:9470-9478). It carries effort
   counters, not location or magnitude.
5. **Intersection-curve substrate reach on monocoque (corrected).** The
   decisive-2 "mono dump" was POLLUTED: `census_decisive2.ps1` pointed both
   rows' dumps (×2 runs each) at one append-mode file. True mono numbers at
   HEAD (one run, `LOOK_CURVE_FLUX=1`, fresh pyd): 233 candidate pairs →
   159 transversal pairs reaching the flux producer (= 123 seed-certified +
   36 seed-refused) → **0 closed components, 0 edge-terminal (the S1
   artifact — the production producer still uses the 1e-12 point test, the
   certified-box test lives only in the uncalled
   `curve_flux_component_facts`), 302 interior-open components, 41 pairs
   refused by the panel ladder (`krawczyk_open`)**. The old "918 pairs /
   closed=150" figures were mono+engine-cover mixed; EC's true unique-pair
   count is 759.
6. **Splines are refused by design on the B-rep path**
   (`truck-geometry/src/recognize.rs:155`, "Phase-0 scope: splines are
   `Unrecognized`"), while the certified funnel's trace/stitch/panel
   substrate (in the door crate) already produces real intersection curves.
   Construction needs those curves feeding a trim, not a certificate.

## 2A. Epistemic foundation for booleans (NORMATIVE)

### 2A.1 Why booleans need a different footing

The constructive operations (extrude, revolve, sweep, loft, tessellate) are
*continuous* maps from a recipe to a B-rep. For them, forward enclosure is
both the right semantics and the right algorithm: more subdivision buys more
certainty.

A boolean is a *decision* problem on a map that is discontinuous across the
discriminant Δ (tangency, coincidence, edge-on-face). The combinatorial type
of the output changes when Δ is crossed. Near Δ, no subdivision depth decides
the answer. FS §9.2 names the failure exactly: a solver that assumes isolated
contact "subdivides to budget on every box along the locus and reports
`NumericallyUnresolved` for a configuration that is exactly decidable." That
is how the volume funnel froze.

The boolean path therefore uses **backward-error semantics for decisions**
and keeps **forward bounds for measurements only**.

| | Constructive regime | Boolean regime (this spec) |
|---|---|---|
| Correctness statement | forward: d_H(out, op(x)) ≤ ε | backward (FS §0.1), see 2A.2 |
| Certification primitive | enclosure (shrinks under subdivision) | predicate decision (sign, root existence or exclusion) |
| Hardness near Δ | does not arise | decide by backward promotion (snap) or refuse located; **never** spend budget at Δ |
| Locality | per face/patch | decisions must be **jointly** realizable by one perturbed input |
| Validity check | per entity | global, after assembly (FS §1.1, §13) |
| Chains | errors add | nested recurrence gated by stability margins (FS §18) |
| Measurements (volume, area) | primary output | derived; forward bounds valid only inside the stability cell (FS §18, M3); **never gate decisions** |

### 2A.2 Master semantics (FS §0.1)

A delivered boolean result B_out carries a certificate that there exists
x̃ with d_H(x̃, x) ≤ τ_in such that:

- B_out = rep(op(x̃)), where op is the exact regularized boolean (FS §13);
- d_H(B_out, op(x̃)) ≤ τ_rep;
- B_out ≃ op(x̃) by ambient isotopy (FS §6.2, including the one-sheet
  condition (iv)).

**Forward accuracy against the true input x is never claimed
unconditionally.** It is derived only where a certified modulus ω exists
(FS §18).

### 2A.3 Three budgets, never one τ (FS §0.1, §5)

| Budget | What it bounds | Gate | FS |
|---|---|---|---|
| **τ_in** | the input perturbation that every decision, snap and repair charges | Σ η charged ≤ τ_in per operation; per chain, see 2A.7 | §0.1, §9.2.3, §19 |
| **τ_rep** | representation error of emitted trims, edges and faces | ε < min(ρ̲/2, σ_cl/3, τ_rep) (cells REP-CRV-001 / REP-SRF-001) | §6.1–§6.3 |
| **τ_col** | clustering and collapse of near-coincident entities | R_C ≤ min(τ_col, θ·lfs̲_σ), θ < ½ | §5 |

The proposed defaults are in D4.

### 2A.4 The property catalogue, restated

- **P1 — valid solid.** The output satisfies the FS §1.1 invariants. Most
  important are:
  - coedge pairing (1);
  - vertex and edge links (2);
  - Euler–Poincaré as a *necessary-only* check (3);
  - **same-parameter / same-range over the whole span (4)**;
  - domain–boundary correspondence (5);
  - nesting (8);
  - wedge non-degeneracy (9).

  These are checked after assembly with link **and** Euler tests (FS §13
  procedure). The existing `Solid::try_new` and homology gates are the
  substrate. A P1 failure names *which* invariant failed and where.
- **P2 — decided interaction topology.** Every combinatorial decision, made
  jointly for one x̃ within τ_in. The decisions are:
  - contact existence and class, on both FS §9.2 axes (dimension of the
    tangency locus, and contact order);
  - arc flip parity (FS §12: crossing flips membership iff the contact
    order is odd, so a tangential arc never flips);
  - fragment membership (FS §12);
  - coincident material state (FS §13.1).

  Every decision carries a **grade**:

  | Grade | Meaning | Certificate |
  |---|---|---|
  | **certified** | decided with a certified margin m > 0 (exclusion, Krawczyk existence/uniqueness, interval sign) | the margin |
  | **snapped** | certified within η ≤ τ_in of an exact degeneracy and decided symbolically there (TAN-SNAP-001, FS §9.2.3); η charged to τ_in | η and its cluster |
  | **float-decided** | decided in floating point, uncertified | none: recorded in the ledger as such |

- **P3 — backward fidelity** (replaces the earlier forward "within δ").
  2A.2 holds:
  - representation within τ_rep;
  - isotopy via FS §6.2 (i)–(iv), discharged per cell by (iv-b);
  - arrangement label preservation, FS §6.3 (emitted arcs satisfy (iv)
    with ε < σ_cl/3).

  Substrate: `truck-evidence/src/fid/isotopy.rs`.
- **P4 — measurements** (volume, area, bbox). Float always; certified
  forward bracket when cheap. Valid only inside the stability cell.
  **Reported, never gating.**
- **P5 — tessellation** within render tolerance (truck-meshalgo deviation).

`DeviationUncertified` keeps its *original* meaning (BG-CE-002): a
deviation bound between **an approximation and its own exact object**
could not be certified within budget. Its legitimate producers are:
- curve deviation, `truck-evidence/src/deviation.rs`;
- representation fidelity, P3 (`truck-evidence/src/fid/rep.rs`);
- same-parameter, P1 invariant 4
  (`truck-topology/src/invariants/same_parameter.rs`);
- tessellation, P5.

It is **never** a boolean decision outcome and **never** a volume outcome.

### 2A.5 Decision discipline

1. **Classify before solving at a degeneracy.** Before subdividing near a
   contact, determine the dimension of the tangency locus (point, curve,
   region; FS §9.2). Route it to the matching cell:
   - point → SS-TAN-BLOW-001;
   - curve → SS-TAN-CRV-001, with modulus √(2ε/|λ|);
   - region → SS-COIN-001 / §13.1.

   A budget-exhaustion refusal at a configuration FS calls exactly
   decidable is a **bug**, not a result.
2. **Backward promotion (TAN-SNAP-001).** A pair certified within η ≤ τ_in
   of exact tangency, coincidence or coaxiality is replaced by the exactly
   degenerate pair and decided symbolically, with η recorded.
3. **Joint consistency (FS §9.2.3).** Snaps are decided as **one certified
   cluster over the whole constraint set** (FS §5 admissibility applied to
   the cluster), never as a sequence of pairwise snaps. If the joint gate
   fails, refuse `SnapClusterInadmissible` and fall back to the numeric
   path. Never snap partially.
4. **Classification (FS §12).**
   - One certified seed per face (Theorem).
   - Flip parity by contact order.
   - Ray admissibility certified by interval separation (CLS-SEED-001);
     `NoAdmissibleRay` routes to the certified winding number.
   - Spanning-tree propagation with every non-tree edge verified
     (CLS-PROP-001). A cycle disagreement is a **contradiction witness that
     localizes the offending arc**.

   The shapeops classifier already has the seed-and-propagate structure and
   does not depend on surface type.
5. **Selection (FS §13, §13.1).** Use the material-state rule as the
   primitive: keep a fragment iff m_R⁻ ≠ m_R⁺, and orient it toward m_R = 0.
   This is needed after trimming, for n-ary fuses (monocoque's ~16-tool
   fuse), and for coincidence.

### 2A.6 Representation discipline (P3)

Traced intersection curves become trims through REP-CRV-001 (3D edges) and
REP-SRF-001 (trimmed patches), FS §6.3:

- adaptive interpolation with control-polygon tube bounds;
- refine while §6.2 (i)–(ii) are violated;
- discharge (iv) by (iv-b) on the interpolation's own cells;
- certify invariant 4 (same-parameter) over the whole span.

Refusals: `ReachLowerBoundTooSmall`, which means the bound could not be
certified, **not** that the feature is small (FS §6.1); `MultiSheetInTube`;
`SheetCountUnresolved`; `FidelityBudgetExhausted`.

### 2A.7 Chains (FS §18)

Booleans chain:
- monocoque: cut → 16-tool fuse → group;
- engine cover: at least six successive cuts.

The rules:

- **Two conditions, propagated separately.**
  - Topological: ε_i < 𝔪_i at **every step**, where 𝔪_i is the minimum
    of the margins and separations used to decide step i.
  - Metric: ε_{i+1} ≤ ω_i(ε_i) + τ_rep,i.

  A topological failure is `CompositionMarginExhausted`, evaluated
  stepwise, so the failing step is named. The metric recurrence matters only
  when a policy requires a forward bound (then failure is
  `ForwardToleranceExceeded`).
- **Design choice (binding): carriers stay exact across the chain; only
  trims are approximated, and they are recomputed from the exact carriers at
  every operation.** τ_rep therefore does not compound through the chain.
  τ_in consumption is recorded per step in the ledger.
- Order matters. A Hölder-½ (tangential) step amplifies everything upstream
  of it (FS §18), so the ledger records the composition order.

### 2A.8 Refusal vocabulary: re-adopt before inventing

`LocatedRefusal.property` maps onto existing or FS-named refusals. New arms
go in the evidence-layer crate (frozen `truck_base::evidence`), only where
nothing below fits.

| Situation | Refusal | Status |
|---|---|---|
| Input invalid or unrepairable within τ_in (FS §19) | `InputOutsideBackwardBudget` | exists in `truck_base::evidence`, ~3 uses |
| Chain step leaves its stability cell | `CompositionMarginExhausted` | exists, ~3 uses |
| Required forward bound exceeded (opt-in policies only) | `ForwardToleranceExceeded` | exists |
| Snap gap η > τ_in | `SnapExceedsBackwardBudget` | FS-named; new arm |
| Joint snap gate fails | `SnapClusterInadmissible` | FS-named; new arm |
| Decision unresolved after classify-then-solve (located, with magnitude) | `NumericallyUnresolved { RootNotIsolated / KrawczykIndeterminate }` | exists; must carry location |
| Classification cycle disagreement | `Contradictory` (witness localizes the arc) | exists |
| P3 representation | `ReachLowerBoundTooSmall`, `MultiSheetInTube`, `SheetCountUnresolved`, `FidelityBudgetExhausted` | first in `truck-evidence/src/fid/isotopy.rs`; others FS-named |
| P1 validity | `LocatedRefusal{P1, invariant, where}` | new, wraps the gates |
| Approximation-vs-exact deviation not certified within budget (P1 same-parameter, P3 representation, P5 tessellation) | `NumericallyUnresolved { DeviationUncertified }` | exists: its *original* meaning; must carry location |

**Retired on the boolean path:** `DeviationUncertified` as a label for volume
budget exhaustion. The borrowing sites are:
- `bd_bridge.rs` `boolean_volume_refusal_to_refusal_spent`, which collapses
  `BudgetExceeded` / `RefinementBudgetExceeded` /
  `RationalFluxInconclusive`;
- `bd_bridge.rs` `SweptAdmissionRefusal::BudgetExhausted`.

Under the default policy those become **P4 ledger entries**: bracket width,
target, cause, spent. They are not refusals. Under the certified-facts
opt-in they become `ForwardToleranceExceeded { bound: bracket width,
allowed: target }`.

String consumers must follow:
- `marshal.rs` witness strings;
- the `bd_bridge.rs` witness-string match;
- `loop/scripts/corpus_sweep.py`'s refusal classifier.

### 2A.9 Closure target (FS §0.2)

- **Shipping target:** *constructive* closure over the two rows' actual
  inputs. Every input meeting the quantitative preconditions yields a
  realization; this is what the §4 outcome test checks.
- **Epistemic closure** (a sound, typed, *located* outcome for every input,
  with no silent wrong answer) remains mandatory on every path the spec
  touches.

## 3. Owner decisions

Taken:

- **D1 (2026-10-09):** the goal is to CONSTRUCT the corpus rows; produce the
  actual result geometry. Certified volume precision is not a goal or a
  gate; the certified bracket is a diagnostic. (This spec operationalizes
  D1.)
- **D2 (2026-10-09):** construction runs under the in-session kernel-edit
  exception on `session/boolean-construction` (scope in
  `loop/IN_SESSION_EDITS`), not as packets, with per-step commits, the merge
  bar of §7, and STATE entries per session.
- **D3 (2026-10-09):** construction goes through the **B-rep route**
  (`truck-shapeops` `boolean_op`, lifted to splines), not a mesh-level trim
  path. Rationale: monocoque is cut → multi-tool fuse (~16 proud bodies) →
  group; the fuse needs the cut result as a composable B-rep operand. A
  mesh-level result cannot feed `_fuse_proud`. Recorded here so the fork
  stays closed by argument.

Blocking S2 (owner to take before S2 lands):

- **D4 — the three budgets (2A.3), replacing the single δ.**
  **TAKEN by the owner 2026-10-09: 0.1 mm absolute** (model units; the
  corpus is mm). τ_in = τ_rep = τ_col = 0.1 mm, subject to the FS local
  gates (R_C ≤ θ·lfs̲, θ < ½; τ_rep < min(ρ̲/2, σ_cl/3)). On mono's
  2.92e3 mm diagonal this is 3.4e-5 relative — deliberately looser than
  the earlier 1e-6-relative proposal; the owner owns the risk appetite.
  All three remain Policy dials; S4 measures the η distribution of the
  36 seed-refused pairs against this budget before final sign-off.
- **D5 — default policy. TAKEN by the owner 2026-10-09 ("pick whatever
  makes sense and is likely to work"):** the proposed default stands —
  **required:** P1 (FS §1.1 invariants), P2 (jointly decided interaction
  topology), P3 (backward fidelity, 2A.2), P5 (tessellation within render
  tolerance); **reported:** P4 (volume and integral facts). Float always;
  certified bracket when cheap; never gating. A "certified facts" opt-in
  preserves the volume machinery without letting it gate construction.
  Under that opt-in, a P4 failure is `ForwardToleranceExceeded`, never
  `DeviationUncertified`.
- **D7 — the required P2 grade (2A.4).** Owner is undecided ("I really
  don't know — why would we need this?"). **What it is:** every
  combinatorial decision (does this curve cross, which side is inside)
  carries a grade — *certified* (proven with a margin), *snapped*
  (provably within τ_in of an exactly-decidable configuration, decided
  there), or *float-decided* (decided in plain floating point, no proof).
  D7 asks whether a float-decided decision may SHIP. **Why it matters:**
  with D4 = 0.1 mm most near-tangent pairs snap (fine), but a pair that
  is neither certifiable-within-budget nor within 0.1 mm of an exact
  degeneracy must either refuse (row does not ship) or ship with the
  decision recorded as float. **Provisional ruling (this session, owner
  to revisit at I2 with evidence): FloatDecided is PERMITTED** — the row
  then reports `constructed_with_notes` with every float decision listed
  and located; the safety net is the outcome test itself (OCC volume
  within ~1%, render match, closed-solid checks), which independently
  verifies the shipped artifact. If I2 shows float-decided decisions on
  load-bearing geometry, the owner revisits with that count in hand.
- **D6 — the outcome-test wording. TAKEN by the owner 2026-10-09:**
  "monocoque ships = all the operations succeed according to their
  mathematical definition within the tolerances of §3 (D4/D5) and the
  B-rep is constructed." Operationally that is §4's five-clause test: no
  refusal; result ≠ operand; P1 closed solid + P3 fidelity + graded P2;
  float volume within ~1% of OCC; render matches the reference. The
  owner's phrasing is the definition; the five clauses are its check.

## 4. The construction predicate (the outcome test)

A row **ships** when, on the real row script through the door:

1. **No refusal** on the construction path;
2. **Not-an-operand:** the result mesh differs from every operand's mesh
   (S0's census check; today it would fire — the emitted mesh IS the skin);
3. **Valid solid** (P1: the FS §1.1 invariants, checked after assembly
   with link and Euler tests, including same-parameter over the whole span);
   **backward fidelity** (P3, 2A.2); **every P2 decision graded**, with the
   grade mix acceptable under D7;
4. **Volume diagnostic:** float volume of the constructed result within
   ~1% of the OCC reference (`corpus/ttc/reference/*.json`). Reported, not
   certified. (For mono: 634,804,090.918; engine cover per its reference.)
5. **Render matches the OCC reference:** side-by-side views (front + iso
   atlas at 512x512, `look`), facts within the row's recorded tolerances.

The certified bracket, when available, is reported next to the float
volume as a cross-check (does the constructed volume land inside it?).

## 5. Contracts to freeze (before consumers type against them)

- **C1 — evidence-layer types** (S2, additive, in a new evidence-layer
  crate per the frozen-`truck_base::evidence` rule):
  - **`Policy`**: τ_in / τ_rep / τ_col; per-property required or reported;
    the required P2 grade (D7).
  - **`PropertyLedger`**:
    - per property: status, plus magnitude against its budget;
    - per P2 decision: grade, location, and margin or η;
    - total τ_in charged;
    - per chain step: 𝔪_i and τ_in consumed (2A.7).
  - **`Delivered<T>`**, carrying the FS §0.1 certificate tuple (τ_in
    consumed, τ_rep achieved, isotopy discharged).
  - **`LocatedRefusal { property, where, magnitude, required, cause,
    resolution }`**, whose `property` maps onto the 2A.8 vocabulary.

  A refusal that cannot fill every field is a bug.
- **C2 — the entry point** (S2): `boolean_with_policy(a, op, b, policy) ->
  Result<Certified<T> | Delivered<T>, LocatedRefusal>`. Old APIs wrap it;
  no existing site changes. The property catalogue is P1–P5 (§2 of the
  epistemics plan; restated in D5).
- **C3 — the B-spline lift seam** (S3): `SplineSplineSsiEntry` in truck-evidence
  implemented over the atlas tracer (the door crate owns the tracer; the
  trait seam lets shapeops call it). Follows the `sweep_lift.rs` pattern.
  **Amended 2026-10-09 (BC-030 SPEC_GAP):** the implementing crate reaches
  the seam through a SECOND sanctioned manifest edge,
  `truck123d -> truck-evidence`, mirroring the recorded C2
  `truck123d -> truck-certified` edge precedent (added once, one line,
  never extended without a spec amendment). The alternative — re-export
  through truck-certified, which already depends on truck-evidence — was
  rejected: nameability-by-reexport hides the real dependency.
  **Amended 2026-10-09 (BC-030 SPEC_GAP attempt 2, orchestrator
  adjudication):** the tracer backend is reached through a
  carrier-addressed PUBLIC pair-trace entry added in truck123d —
  `pub fn` over two `SplineFaceCarrier`/`BSplineSurface<Vector4>` —
  wrapping the LANDED `PatchCharPair` machinery (`patch_from_nets` is
  the public carrier→`Patch` constructor; the `CharacteristicPair` impl
  is reused verbatim; NO residual/Jacobian/Hessian re-derivation). The
  `ssi4` comparison arm is DESCOPED per the T9 gate (RestrictedChart
  admits only plane/sphere/cylinder/circular-sweep, never a general
  spline carrier): the packet records the restriction, it does not
  implement the arm. Real-row dump observables (LOOK_FLUX_DUMP
  comparisons) are ORCHESTRATOR adjudication work, not worker
  done-when (workers cannot stage the release pyd — the
  LP-ADM-2N3 precedent).
- **C4 — the census verdict vocabulary** (S0, harness): `constructed` /
  `constructed-with-notes` (ledger notes: snapped decisions with η,
  float-decided P2 decisions located, per D7) /
  `not_built` (boolean output equals an operand or no result emitted) /
  `refused(property, where)` / `ceiling` / `nondeterministic` (existing).

Boundary discipline: the epistemics refactor touches **every site that
produces, transforms, or consumes a boolean `Outcome`, wherever it lives**
(kernel, bridge, binding marshaling, door mapping, census verdict) — and no
other refusal site. Otherwise honest `LocatedRefusal`s get re-collapsed at
the boundary and the borrowed-label failure recurs one layer out.
**Amended 2026-10-09 (BC-060 SPEC_GAP):** the ONE additive manifest edge
`truck-shapeops -> truck-epistemics` is sanctioned (the C2/C3 precedent;
acyclic — truck-epistemics names no geometry type). The classifier
*consumes* the C1 vocabulary (grades, DecisionRecord, PropertyLedger,
Policy.tau_in, RefusalKind); the boundary discipline forbids re-collapsing
that consumption at a crate seam. Added once, one line, never extended
without a spec amendment.

## 6. The critical path

```text
S0 ─► S3 ─► S4 ─► S5 ─► S6 ─► S7 ─► S8
      S1, S2 in parallel with S3; S2 lands before S5
      S9 off the critical path
```

Every step ends in something observable on real geometry. Sizes are
estimates from code size and the loop's velocity, not measurements; S3
recalibrates all of them.

### S0 — Setup and an honest scoreboard (~½ day)

- Cut `session/boolean-construction` from `integration/kernel-bg`.
- Dump real-geometry fixtures: mono skin and cavity sections; EC outer skin
  and cavity. `cargo test`-loadable (ORCHESTRATOR rule 7); the widest
  mirror-pair patches first (tasks 1261/1548, 29.7k width each).
- Census check (C4): a boolean whose output mesh equals an operand's is
  `not_built`.
- Exit: the census reports monocoque `not_built` — not
  `deviation_uncertified`.

### S1 — Requirements census (½–1 day, parallel)

- Run both rows through the door in a never-refuse trace mode; record every
  operation, operand type, chain depth, probe, and what the script does
  with each answer.
- Exit: the two-row construction checklist — the end-state definition every
  later step ticks items off. This is the construction gap ledger's input.

### S2 — Refusal core (2–3 days, parallel; needs D4/D5/D7)

- C1 types + C2 entry point.
- In the door, volume becomes P4 (reported, never gating).
- Refusals on the B-rep path carry property, location, magnitude and the
  required budget, mapped per 2A.8.
- The two FS-named snap refusals are added as new evidence-layer arms.
- Exit: **the door can return geometry while volume is uncertified**; every
  refusal on the new path names a property and a location.

### S3 — Capability probe (1–2 days)

- Build skin and cavity as B-rep solids (loft_sections + caps); add the
  B-spline lift arm (C3); call `boolean_op` on the fixture.
- Exit: either a solid, or the first refusing stage named with a location.
- This step recalibrates every estimate after it. Known first hazards:
  recognition (`recognize.rs:155`), B-spline×B-spline intersection,
  closed-section loft seams.

### S4 — Make the cut work (3–10 days; the widest range on the path)

- Fix whatever S3 exposes. Likely candidates:
  - B-spline×B-spline intersection, through `ssi4` or an adapter over the
    atlas tracer — **folding in the S1 fix**: wire the certified-box
    edge test into the production producer (replacing the 1e-12 point
    test) so trim-curve fitness is measurable (§2 item 5: 0 closed / 302
    open is uninterpretable until this lands);
  - trimmed B-spline output faces, through REP-CRV-001 / REP-SRF-001
    (2A.6). Certify same-parameter over the whole span and the one-sheet
    condition (iv-b). Arrangement label preservation (FS §6.3) is the
    correctness condition for the trim arrangement on each face.
  - seams on the closed-section lofts: the periodicity contract, FS §8,
    with coedge-level pcurves per FS §1 (a seam edge appears twice on one
    face).
  - near-tangent pairs, handled per 2A.5:
    - classify the tangency-locus dimension first;
    - snap under TAN-SNAP-001 with **joint** cluster admissibility, η
      charged to τ_in;
    - otherwise refuse located: `SnapExceedsBackwardBudget` with η, or
      `SnapClusterInadmissible`;
    - **never** subdivide to budget at a decidable degeneracy.

    The 36 seed-refused pairs (ATTRIB-36) are the first population. Measure
    their η distribution and record it against D4.
  - classification per FS §12: seeds, flip parity by contact order,
    certified admissible rays, cycle verification.
- Exit: **skin minus cavity is a valid solid (P1) with backward fidelity
  (P3)**. Every P2 decision is graded in the ledger, with τ_in consumption
  recorded. Float volume is within ~1% of OCC. It tessellates and renders.

### S5 — Connect the door (2–4 days; needs S2 landed)

- The door builds B-rep operands and calls `boolean_with_policy`.
- It chains booleans (more than one level) under 2A.7:
  - carriers exact, trims recomputed from exact carriers at every step;
  - stepwise ε_i < 𝔪_i, else `CompositionMarginExhausted` naming the step;
  - per-step τ_in consumption in the ledger.
- Multi-tool `fuse(*tools)` / `shell - [list]` uses the FS §13.1
  material-state rule (n-ary state).
- It answers probes from the real B-rep: validity (P1), face count, volume
  (P4 float), bounds, repair/clean. Repair is FS §19's repair atlas, which
  charges τ_in. `InputOutsideBackwardBudget` is raised if it cannot.
- Exit: `mono_tub._tub_solid` passes its `is_valid_shape` check, and
  `_fuse_proud`'s face-count tripwire sees real counts. The corpus's own
  guards are the acceptance tests.

### S6 — Monocoque's other operands (2–5 days)

- Rim bead, roll hoop, stays, bosses, rack as sweeps (`spine_sweep` /
  `facet_sweep`); blister and shoulders reuse the S3 lofts; `mirror_y`
  with its orientation flip.
- Exit: every fuse tool built as B-rep; the 16-body fuse and the hoop
  group construct.

### S7 — Monocoque end to end (1–3 days; D6 taken 2026-10-09)

- The full row runs; harden tessellation as needed (the known
  `ConstraintInsertionIncomplete` risk on long thin trimmed faces).
- Exit: the §4 outcome test passes on `f1/monocoque`.

### S8 — Engine cover (2–6 days)

- Whatever S1's checklist shows beyond monocoque: the many-slot louvre
  arrangement on one panel; the cavity → sill → airbox-envelope → louvres
  → throat chain; the liner (outer − inner) − sill; fastener discs; the
  fin. Note EC's scale (181,885 cells vs mono's 29,874) — expect the
  intersection and trimming work, not the epistemics, to dominate.
- Exit: the §4 outcome test passes on `f1/engine_cover`.

### S9 — Finish the refusal refactor (off the critical path)

- Re-express the remaining shapeops refusal sites as located property
  failures (the validity gate reports which check failed: open edges,
  orientation, Euler characteristic).
- For every decision class the two rows actually hit, record which FS cell
  discharged it and its modulus ω (FS §18 table). For any class *not* in
  FS, write the backward-promotion argument (half a page) and certify (M4)
  before splitting its error contribution out.
- Implement the full joint-snap gate if S4 used only the singleton-cluster
  case (FS marks the joint gate "[PROVISIONAL SUFFICIENT GATE]").
- Property ledger in the census for all rows.
- Mechanical ports (repeating patterns across many sites) go back to
  packets under the normal loop.

### Totals

About 3–6 weeks of focused in-session work; S4 sets most of the spread and
S3 tells within days which end. S8 may run over independently of S7.

## 7. Verification and merge bar (per AGENTS.md, in-session exception)

Per working step: commit (what/why/test evidence in the message); narrow
tests on the `quick` profile. Before any merge into
`integration/kernel-bg`:

- `cargo fmt --all -- --check`
- `cargo check --locked --all-targets`
- the affected crates' tests
- a real-row census at each milestone (cut constructed; chaining; fuses)
  with the result recorded in `loop/STATE.md`
- the GPU smoke test when rendering paths change
- house rules: never loosen a gate; never update golden images or
  performance claims to pass; `truck_base::evidence` stays frozen (new
  vocabulary goes in an evidence-layer crate); `target/release/` only for
  recorded numbers.

## 8. Measurement: the construction gap ledger

Lead every report and STATE entry with it:

| row | ops total (from S1) | ops unblocked | blocked by |
|---|---|---|---|
| f1/monocoque | (S1 fills) | 0 today | every boolean/composition op: the result is never constructed |
| f1/engine_cover | (S1 fills) | 0 today | same |

Stages per op, and what exists today. *(Corrected 2026-10-09: the earlier
version listed shapeops-resident stages as MISSING.)*

| Stage | Status |
|---|---|
| Intersection curves | Certified trace/stitch exist in the door crate (reach in §2.5); BIE's `ssi4` exists in the kernel |
| Face splitting along curves | **Exists in truck-shapeops** for canonical and sweep faces (`split.rs`, BIE-005 chart arrangement); B-spline faces refused at the lift (`recognize.rs:155`) |
| Keep/discard classification | **Exists in truck-shapeops** (seed-and-propagate, independent of surface type; `sweep_lift.rs` adapters) |
| Shell assembly and validity gates | **Exist in truck-shapeops** (`assemble.rs`, `Solid::try_new`, homology gates) |
| Result mesh emission | **Missing in the door** (it emits the base operand) |

The true gaps are:
1. B-spline admission to the shapeops pipeline (C3/S3);
2. the door never calling it (S5). The gap is the list of
missing stages, each tagged with the ops it blocks. Activity counters
(seeds certified, components classified, panels fit) are diagnostics,
never progress.

## 9. Risks and known hazards

- **S4 scope** (spline trimming/sewing in a splitter built around canonical
  surfaces) — the largest and most uncertain phase; S3 is its scout.
- **Near-tangency above τ_in** may need a dedicated tangency resolver.
  First check whether FS's tangency cells (SS-TAN-CRV-001, SS-TAN-BLOW-001)
  already decide it.
- **Forward-semantics regression.** The failure mode this spec exists to
  prevent. Watch for:
  - any gate phrased as "output within ε of the true result";
  - any budget-exhaustion refusal at a degeneracy;
  - any measurement (volume, bracket width) gating a decision.

  Each is a 2A violation. Stop and re-read §2A before amending.
- **Trimmed-face tessellation quality** on long, thin spline faces
  (`ConstraintInsertionIncomplete`).
- **The corpus's OCC-era guards** (`is_valid_shape` via `BRepCheck`,
  `_fuse_proud`'s face-count tripwire, `obox` probes) must be answered
  from the real B-rep, not spoofed — S5's exit depends on them being real.
- **Determinism**: fixture-based tests are exact; row runs stay serial,
  fresh-process, with the census's determinism bar.
- **A step whose outcome lands outside its expected shape stops the line**
  (ORCHESTRATOR §4): the next move is observation, never an unplanned
  amendment.

## 10. Operational notes (each paid for, 2026-10-09)

- **pyd staging:** session door runs MUST put the freshly built
  `truck123d.pyd` on `PYTHONPATH` (as `census_row_driver.py` does). The
  interpreter's stdlib dir holds a stale Sep-16 pyd that silently wins
  over `PATH` prepends — a `PATH`-staged run answers with old-kernel
  refusals.
- **Flux/trace armament:** the flux producer and `LOOK_FLUX_DUMP` are
  gated behind `LOOK_CURVE_FLUX=1` in addition to `LOOK_TRACE=1`
  (bd_bridge.rs:22415).
- **cargoq** owns every cargo invocation (`loop\cargoq` on PATH); the
  janitor is the first response to disk pressure
  (`python loop/janitor.py ensure --need N`); `loop/target-shared` is the
  documented whale.
- **look.exe** builds to `loop\target-shared\quick\look.exe` under
  `CARGO_TARGET_DIR` (`cargo qbuild`, ~33 min cold).

## 11. Manifest (filled as steps land)

| step | branch commit(s) | exit evidence | STATE entry |
|---|---|---|---|
| S0 | — | — | — |
| S1 | — | — | — |
| S2 | — | — | — |
| S3 | — | — | — |
| S4 | — | — | — |
| S5 | — | — | — |
| S6 | — | — | — |
| S7 | — | — | — |
| S8 | — | — | — |

## 12. Bookkeeping owed at S0

- Correct the decisive-2 dump attribution in `loop/STATE.md` (§2 item 5):
  mono is 159 pairs / 0 closed / 302 open / 41 refused; the 918/150 figures
  were mono+EC mixed.
- The gauge-rotation probe and covered-once dedup packets (owner-review
  items 1–2 of the old program) are SUSPENDED: they served the certified
  bracket, which is now a diagnostic. Their fixtures (`ATTRIB-36`) carry
  over to S4's near-tangent work if S3/S4 expose the same pairs.
- The dispatcher holds every packet whose write set overlaps the
  `IN_SESSION_EDITS` scope while the exception stands.
