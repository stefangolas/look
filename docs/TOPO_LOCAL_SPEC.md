# TOPO-LOCAL — Build Spec: Certified Locality, Spatial Retirement, and Singular-Residue Handling

> **Historical — program landed or suspended (2026-10-14 markdown audit).** Every packet this doc booked is now DONE or SUSPENDED in `loop/PACKETS.jsonl` (suspended rows are held behind `docs/CSG_REALIZATION_BUILD_SPEC.md`). It is kept because code, tests or scripts cite it. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

**Status:** BOOKED 2026-09-22 (owner-directed; rev 2 after owner review).
Theory companion: `docs/TOPO_LOCAL_THEORY.md` (Theorems 1.3, 2.3, 3.2, 4.6;
Lemmas 2.1, 4.2–4.5, 4.8–4.10; Definitions 2.5, 4.1; Propositions 5.1, 5.2;
procedures A1–A5 and LEDGER-2; citation-verification flag retained there).
Items from the earlier TOPO-LOCAL proposal that the theory document does not
carry (the FIRST-1 budget tuple, the no-whole-parent-fallback rule, the §10
waste arithmetic, the §13 target list) are restated in this spec rather than
cited. Registry rows `TOPO-LOCAL-A`…`TOPO-LOCAL-F` cite this file.

---

## 0. Program statement

The certified Boolean SSI stack is complete but not cost-reflective. The
measured pathological candidate burns its entire budget on three leaves of a
three-leaf seed cover, because (i) interval evaluations are computed with
whole-net Bernstein basis intervals regardless of box size, (ii) refinement
continues after its information return has collapsed, (iii) certified
subregions are not retired from the complete fallback, and (iv) produced
certificates are observational, never control-bearing. The engineering
objective, verbatim from the theory document:

> **Make each piece of certified geometry pay for itself exactly once.**

Solver invariant after the program:

```
Solve(L) = Certified(T) ∪ Solve(U),   E permanently retired,
Dovetail receives U, never L.
```

---

## 1. Measured basis (as corrected by the codebase survey)

Facts established 2026-09-22 by direct survey; normative for every packet
below.

1. **The pipeline is already pair-local.** The 3-D BVH narrows 2924×1092
   operand patches to candidate pairs; `pair_projection_census_body`
   (bd_bridge.rs:18450) evaluates exactly two patches per candidate
   (`PatchCharPair { p, q }`, bd_bridge.rs:17531). The global sets are touched
   only by broad-phase selection and census.
2. **The non-locality is within a patch.** Every seed-stage interval
   evaluation — `residual_interval`, `jacobian`, `hessian`
   (bd_bridge.rs:17841/17846/17866) → `patch_range` → `bernstein_iv`
   (bd_bridge.rs:10988/10772) — evaluates the **interval Bernstein basis over
   the queried sub-interval against the entire coefficient net of the Bézier
   patch**. There are no knot vectors: a surface is a flat `Vec` of knot-free
   unit-square tensor-Bernstein patches, one per carrier face (`Patch`,
   bd_bridge.rs:10804). Each patch is already single-span.
3. **The defect is enclosure looseness, not op count.** A restricted
   (de Casteljau re-parameterized) net has the same (p+1)(q+1) coefficients as
   the full one; per-eval flop counts are comparable. The current route is the
   classical loose bound (interval basis values ignore their correlation);
   the restricted route gives the tight convex-hull-of-sub-net bound. The gain
   materializes **downstream**: tighter residual/Jacobian/Hessian enclosures →
   more decisive gate verdicts → fewer face-solve B&B nodes → fewer
   contraction steps → earlier exits. The hull path already works the tight
   way (`ranges_separate` over `child_net`/`control_range`,
   bd_bridge.rs:14986/14715); the residual path does not. **Phase A is parity
   for the residual path with the hull path.**
4. **The fallback is a pure function.** `interior_critical_seeds(pair, cell,
   config)` (characteristic.rs:1188) reads no thread-locals and writes nothing
   global; the dovetail is entered from exactly one statement
   (characteristic.rs:1627). Retirement is a caller-side change.
5. **Wall-time record, stated with direction.** 160.6 s is candidate 0's seed
   wall in the **pre-recursion era** (TOPO-1 gate only, no ledger, no
   subdivision — the TOPO1-ACCEPT run). **648.1 s is the CURRENT wall**
   (TOPO-3 + TOPO-5 landed; candidates 3/4: 397.0 s / 239.3 s vs 49.1 s /
   27.3 s pre-recursion). The 4.0×/8.1×/8.8× ratios are therefore a **landed
   regression introduced by TOPO-5's unbounded refinement on
   structurally-indecisive geometry** — not a gain, and not attributable to
   the unbuilt Phases B/C. Removing it merely restores the pre-recursion
   baseline; it is Phase B+C's floor, not their win (see §4).
6. **Candidate 0 diagnostics (current build):** 3 leaves, face memo 2 hits /
   22 misses, 3 gate calls (cone_subdivide=3), 3 dovetail entries, 111
   contraction steps, 72 direction proposals / 1 acceptance, 1 ledger parity
   violation (Phase E's acceptance check §2-E determines whether it is the
   false-violation class or a genuine one).

---

## 2. Formal types (contract level)

Types below are the cross-packet contracts. Each packet lands its own types;
signatures here are frozen at spec time and changes require an orchestrator
amendment note. Host-module interval conventions are followed as-is
(`Interval = [f64; 2]` tuples in `atlas/`, the `Iv` struct in `bd_bridge.rs`;
unification is a separate booked cleanup, never a rider).

### Phase A — LOCAL-1

```rust
/// De Casteljau re-parameterization of a patch net onto a sub-box.
/// Reuses TensorNet3::restrict (homogeneous.rs:731) / child_net
/// (bd_bridge.rs:14690). NOT exact in floating point: the returned
/// enclosure is valid only with the outward radius ε of Theorem 1.3.
pub fn restricted_patch_range(patch: &Patch, box2: [Interval; 2]) -> [Interval; 3];
// analogous restricted jacobian / hessian entry points on PatchCharPair.

// CharacteristicPair trait signatures are UNCHANGED — localization lives
// inside the adapter. Instrumentation counters (append-only, serde-default):
pub struct SeedCensus { ...,
    pub g_cascade_nodes: u64,     // face-solve B&B nodes + gate calls (the G metric)
    pub contraction_steps: u64,   // already landed; compared on the same fixtures
    pub net_products: u64,        // CHECK ONLY: restriction must not add flops
    pub restrict_passes: u64,
}
```

**The G mandate.** G is the ratio of `g_cascade_nodes` (with contraction steps
and wall time on the same fixtures) between the current and restricted routes.
It is **not** the `net_products` ratio: a restricted Bézier net has the same
(p+1)(q+1) coefficients as the full one, so a product-count ratio would read
≈1 (or below, once `restrict_passes` are counted) precisely when the change is
working. `net_products` is recorded only as a check that restriction did not
add flops (§1 fact 3).

**Kernel-parametric error bound.** The γ_{6(p+q)}·M form is specific to the
theory document's kernel. The bound used here is the kernel-parametric form

```
ε = ((1 + η)^d − 1) · M,
```

where d is the de Casteljau depth of the restrict kernel's operation sequence
and **η is derived from the actual `TensorNet3::restrict` arithmetic and
recorded in the packet** (FMA contraction policy, the computation of `1 − t`,
homogeneous-coordinate handling). M is the max |coefficient| per coordinate
(after the common-anchor translation of theory Remark 1.5, if adopted).

**Three audits of `TensorNet3::restrict` before reuse binds** — each alone
would make the enclosure unsound or loose:

1. **Split points rounded outward** (theory Definition 1.1): the restrict
   kernel's split parameters must be rounded so the restricted parameter box
   contains the queried box; otherwise the sub-net misses slivers of the box.
2. **Restriction from the root net, never from a parent net cached in the
   atlas.** Chained restriction accumulates ε per depth level, which is fatal
   to the Hessian bound on small boxes (the 1/h² radius of theory Corollary
   1.4). The atlas may cache only per-node results computed directly from the
   root net. (This supersedes the earlier suggestion that the atlas hold
   restricted nets unconditionally.)
3. **Rational patches.** If the operand is rational (weights present), the
   range enclosure requires **positive weights with the check
   w̃ − ε > 0**, and the convex hull is taken over the **projected** control
   points P_i/w_i — the hull property holds in Euclidean space only for
   positive weights; in homogeneous space it holds for the unprojected net.
   The cleared route (`ClearedPair`) sidesteps this by clearing denominators
   first; the audit determines which route each evaluation site takes.

**ε₀ scoping.** Stored patch coefficients are the data (ε₀ = 0). ε₀ is
nonzero only for denominator-cleared nets, where clearing/elevation rounding
is booked in the packet. ULP drift between the global and restricted routes is
expected and legitimate (T1); see §6.3 for what determinism means here.

### Phase B — FIRST-1

```rust
pub struct FirstOrderBudget {
    pub max_depth: u32,
    pub max_nodes: usize,
    pub min_width: f64,
    pub margin_factor: f64,   // required improvement of μ per round
    pub stall_rounds: u32,
}
pub enum FirstOrderOutcome {
    NoCurve,
    TraceReady { boundary_roots: usize },
    /// A budget statement, NOT a geometric verdict (stagnation does not
    /// imply tangency).
    FirstOrderUnresolved,
}
/// μ = Krawczyk contraction ratio max_i rad K_i / rad X_i for root boxes,
/// or exclusion gap (distance of 0 from the enclosure / its width).
```

Determinism rule (Proposition 5.1): the budget is applied per-refinement-chain;
**no shared counters, no wall clock, no thread-count-dependent reductions in
any verdict path**.

### Phase C — RETIRE-1

```rust
pub enum LeafDisposition { Empty, Topology, Unresolved }
/// Retirement keys are nodes of the canonical subdivision tree (H2):
/// key = (depth, Morton index) over the recursion; the SSI leaf cover
/// leaves are roots of their own trees.
pub type NodeKey = (u32, u64);
/// Instrumentation proving the no-whole-parent-fallback rule:
pub struct SeedCensus { ..., pub dovetail_domain_leaves: u64, pub dovetail_domain_retired: u64 }
// invariant asserted in the suite: the dovetail receives only U-leaves.
```

**Γ_old is defined by structural budgets, not the harness cap.** The
equal-or-grown comparison set is what the pre-TOPO-LOCAL solver certifies
under its own per-leaf structural budgets (direction budgets
`direction_base_budget << index`, `CONTRACTION_MAX_STEPS`, the TOPO-5
ceilings) — a fixed, machine-independent set. The 600 s harness cap is a
measurement convenience only and never enters the correctness comparison
(otherwise T3's Γ_old depends on the machine).

The dovetail's work-item order ≺ (depth-major over direction × cell) is
defined in this phase; the landed early-exit-on-first-seed rule
(characteristic.rs:1250-1254) is reconciled with the Dovetail(B) model here —
this is Phase C's design core (theory §3.1, Remark 3.7).

### Phase D — REUSE-1

```rust
/// C4 change: certify_square4 additionally stores R = K(X) ∩ X (outward)
/// AND the certified domain X (Theorem 2.3 requires child ⊆ X, and
/// cross-region certificate dedup is impossible without X).
pub struct RootCertificate {
    pub root: Point4,          // midpoint of the Krawczyk image (unchanged)
    pub enclosure: Box4,       // R = K(X) ∩ X  (NEW — the inheritance currency)
    pub domain: Box4,          // X  (NEW — the certificate's validity region)
}
/// Comparisons only (8 floats per child). ParentOwned means: this child
/// neither contains nor excludes R — the STRADDLE case.
pub fn inherit(cert: &RootCertificate, child: &Box4) -> RootInheritance;
/// The ≤ 2 Krawczyk refinement steps of Definition 2.5 happen HERE — a
/// separate function, never inside inherit(). Returns the ownership verdict
/// (Unique child / Absent children / ParentOwned) after at most k_max steps.
pub fn resolve_straddle(cert: &RootCertificate, children: &[Box4], k_max: usize) -> Ownership;
/// Root identity: certificates c1, c2 are the SAME root only if
/// c1.enclosure ⊆ c2.domain or c2.enclosure ⊆ c1.domain.
```

Conditions C1–C5 of the theory §2.4 are a line-level audit of
`krawczyk4`/`certify_square4` (CHAR:3939/3520) — C4 (+ domain storage) is the
only expected code change; C5 holds by `DERIVED_RADIUS_FLOOR` (CHAR:3984).

**Seeded contraction (A3) must not clamp.** The inflated box X₀ = R +
[−δ,δ]·w(R) (δ = 0.1, then 1.0, then enumeration fallback) is evaluated as
given — it must **not** be intersected with the child box: roots on interfaces
would then never certify (the intersection can degenerate to a zero-width
sliver). The child context constrains *where the result is consumed*, not the
contraction domain.

**FACE-MEMO audit rides with this phase.** Candidate 0 measured 2 hits /
22 misses across subdivision children. Working hypothesis: sibling boxes
compute their shared face coordinate by different float expressions, so the
bitwise `FaceKey` differs and the memo misses on faces it should hit. The
audit determines whether the fix is key canonicalization or expression
alignment; it gates the §6.3 determinism claims for child solves.

### Phase E — LEDGER-2

```rust
pub enum ComponentState { Complete, Tentative, Violation }
// ComponentLedger gains: unresolved_incidents per component (U(c)),
// routed from the leaf outcomes in seed_pair_over_leaves_configured.
// Violation iff I(c) > Q(c), or U(c) = 0 ∧ parity fails.
// Complete iff I(c) = Q(c) ∧ parity holds ∧ U(c) = 0. Only Complete retires.
```

**The candidate-0 reclassification is an acceptance check, not a fact.** The
observed `parity_violations=1` reclassifies to `Tentative` under LEDGER-2
**only if U(c) > 0 at the moment it fired**. The packet's suite must verify
that on the candidate-0 fixture; if U(c) = 0 at that moment, the violation is
genuine and NOT the class LEDGER-2 removes — the invariant itself then needs
adjudication before this phase lands.

### Phase M — membership stage (post-census addendum, 2026-09-22)

The TOPOLOCAL-ACCEPT census found the post-TOPO-LOCAL wall: the monocoque ran
**328.7 s to a typed refusal** (no cap hit, vs 600+ s DNFs) with
**307.4 s in the membership stage, 0 cells certified**, 11,817 Newton
proposals / 0 converged, and the tub cut refusing
`Unresolved: uncertified_containment` — a REGISTERED gap
(docs/F1_HYPERCAR_GAP_REGISTER.md §1). The seed stage is fixed; the disease
migrated to membership, where Phase A's restricted route was explicitly not
wired (recorded known-limitation).

**M0 finding (the substrate is landed).** `atlas/flux_rational.rs`
(CT-405B-RESOLVED-FLUX-RATIONAL, "Build-spec Wave 4, flux tranche, last core
obligation") is a complete rational resolved-region integrator over the
FHC-G1/Theorem-D reciprocal-power kernel: certified weight hull
(0 < w_lo ≤ W ≤ w_hi), positivity admission (`RationalPoleInsideFace`),
exact-affine and certified-truncation channels with tail ‖N‖∞·ε_r. Meanwhile
`cell_flux_exact` (bd_bridge.rs:13021) restricts via `sub_net` and then
**overwrites the weight net with 1.0** — the membership unit-weight wall is a
one-line discard, and `flux_rational` is never called by membership.

**Phase M1 (the mechanical fix — restricted evaluation in membership):**
wire the LANDED Phase A helpers (`restricted_patch_range`,
`restricted_patch_derivative_u/v`, `restricted_patch_hessian`) into the
membership/classify evaluation sites; carry the counters and the three
audits; differential suite (set-inclusion). ~250–350 LOC, guard 350,
mechanical class. Note: it does NOT fix rational cells (M2's job) — it makes
every unit-weight-cell attempt restricted and tight.

**Phase M2 (the formal problem statement — rational-cell membership
certification):**

> Given a cover cell c with box X_c and candidate patches P_i, some rational
> (w not identically const), certify the flux/sign of the characteristic form
> over each face of X_c — for ALL cells, rational included — so the cell
> classification and the boolean's containment certificate complete.
>
> Certified inputs: X_c (SSI cover), the patch numerator and weight nets
> (exact data), the certified weight hull 0 < w_lo ≤ W ≤ w_hi over the
> restriction (Theorem D's Bernstein hull), the positivity admission
> (w_lo ≤ 0 ⇒ the typed refusal `RationalPoleInsideFace` — never a principal
> value).
>
> The device: per face f of X_c, restrict numerator AND weight net onto f
> (de Casteljau; soundness = Theorem 1.3), form the rational flux integrand
> N(t)·W(t)^(−k) with k = d+2 (flux_rational's reduction), integrate via the
> landed FHC-G1 channel (exact-affine or certified truncation with tail
> ‖N‖∞·ε_r), and compose the face fluxes into the cell's containment
> certificate in the MONO-5 shape so the admission gate consumes it
> unchanged.
>
> Soundness obligation: the composite enclosure — the numerator's outward
> restriction enclosure (Theorem 1.3) × the reciprocal-power certificate's
> certified tail — contains the true integrand range; and the certificate
> type composes with `FluxCertificate` so no admission-gate change is needed.
> Refusal mapping: `RationalPoleInsideFace` into the membership refusal
> vocabulary.
>
> Acceptance: a manufactured cylinder-plane cell certifies (the addendum's
> parabolic fixture); the monocoque tub cut's admission flips from
> `uncertified_containment` to certified-or-named-refusal.

Estimated: M1 250–350 LOC; M2 200–400 LOC — **M2 is wiring two landed
modules** (the proof obligation is CT-405B's landed theory; the packet
verifies the composition rather than re-deriving it). Sequencing: M1
dispatchable immediately; M2 after M1 (same file region). The census re-run
(TOPOLOCAL-ACCEPT-2) fires after both.

**M2 REVISION (2026-09-22, overnight booking):** the soundness obligation is
now PROVEN — docs/TOPO_LOCAL_THEORY_M2.md (Theorem M2, Rational Face Flux
Completion, plus the decision cascade, the coarse/sign/constant/affine fast
stages, the lazy-refinement and cache-soundness theorems, and the MONO-5
composition). Binding implementation notes: (1) T1's outward ε composes into
the restricted hulls (w_lo/w_hi, a_−/a_+ via the landed η = 4u machinery);
(2) the landed `RationalPoleInsideFace` slug is aliased
`RationalWeightPositivityUncertified` (9 sites; the evidence supports
non-exclusion, not existence). M1 and M2 are COMBINED into TOPO-LOCAL-M12
(one worker run — the serial lane makes separate dispatches pure overhead;
same rationale as DE), with the census executed in-packet on the packet's
own branch HEAD (census_row_driver, 600 s cap, serial, both rows); the
official TOPOLOCAL-ACCEPT-2 re-run at the MERGED HEAD happens at morning
adjudication.

### Phase F — TOPO-6 (+ Addendum A: the T5 directional-convexity sweep)

```rust
pub struct Frame { pub n: [f64; 3], pub e1: [f64; 3], pub e2: [f64; 3] }
pub type Box2 = [Interval; 2];
pub type BoundaryZeroId = usize; // the ledger's existing boundary-root identity
/// Condition W (theory Definition 4.1): parametric Krawczyk on z ↦ Φ(z, w),
/// K_par(Q) ⊆ int Q, Σ = K_par(Q) ∩ Q — tested on B⁺ (Addendum A.6.2).
/// krawczyk2 by the landed fixed-size pattern; the 1D Krawczyk tests (edge
/// zeros, valley, μ) are the same pattern at n = 1.
/// Provenance (theory A5 step 8) rides on EVERY verdict:
pub struct SweepProvenance {
    pub e: [f64; 2],
    pub m: f64,                  // certified lower bound of eᵀD²q e on B⁺
    pub events: Vec<EventCert>,  // enclosure, slot (L/R/fold), side
    pub n_boundary_nodes: u32,
    pub n_fold_nodes: u32,
}
pub enum TangencyVerdict {
    Absent(SweepProvenance),
    CertifiedOval(SweepProvenance),
    /// A5 fast path (full convexity); endpoint pairing of Theorem 4.6 (C3).
    CertifiedBranch { pairing: Vec<(BoundaryZeroId, BoundaryZeroId)>,
                      provenance: SweepProvenance },
    /// A6 (T5 directional sweep): arcs with their boundary-zero pairing,
    /// plus closed ovals. Covers elliptic, saddle AND parabolic contact.
    Swept { arcs: Vec<(BoundaryZeroId, BoundaryZeroId)>, ovals: u32,
            provenance: SweepProvenance },
    Unsupported(UnsupportedRefusal),
}
pub enum UnsupportedRefusal {
    FrameDegenerate, VertexZero, BoundaryTangency, DegenerateMinimum,
    // A6 additions (Addendum A.6.4):
    NoConvexDirection, FoldOnBoundary, FoldSearchExhausted,
    DegenerateFold, EventOrder, Inconsistent,
}
```

**Device structure.** A5 (full-convexity fast path) runs first; a leaf failing
the convexity check for both q and −q passes to **A6** (the T5 sweep), which
reuses W (tested on B⁺ from the start), the Hessian hull, and the vertex
values, and adds two 1D searches: edge zeros (S2) and the fold search along
the valley (S3) — **no search box ever covers the zero curve itself**, so the
cost is independent of the intersection angle θ and the contact length ℓ
(Proposition A.13). `IndefiniteHessian` and `NotConvex` are no longer
terminal: A6 decides the saddle and parabolic classes. Remaining refusals:
NoConvexDirection (near-coincident surfaces), DegenerateFold (exact tangency),
plus the procedure refusals. The alternation check (A.4.4) is free and never
disabled — a violation is an implementation defect (`Inconsistent`), not
geometry.

**Why T5 matters for T3 (not just coverage).** Phase B's bounded exit means
some leaves end `FirstOrderUnresolved` that the old grinding solver would
eventually have certified. The dovetail on U keeps those reachable (T3 holds
structurally), but T5 converts the expensive class — extended shallow contact,
where the old first-order device needs ≈ 2ℓκ/θ boxes — from grind-or-refuse
into O(1)-evaluation certification. Without A6, every parabolic-class leaf is
a permanent `Unsupported`; with it, Γ grows over the old solver on exactly the
geometry that dominated the wall clock.

**Pre-F probe requirement.** Whether the monocoque residue is actually
parabolic-class is UNMEASURED. Before F dispatches, the Phase A/D counters
must record per-leaf: sign of det D²q, the ratio |λ_min|/|λ_max| of the
relative curvature, and the length of near-tangent contact (Addendum A.5,
"Consequence for the geometry probe"). The Hessian enclosures for this exist
(`patch_hessian`, `HomogeneousPair::second_partial`); this is a diag line, not
a packet. If the residue is point-contact elliptic/saddle instead, T5's
speedup case weakens to coverage-only and F's priority drops.

Convexity certification reuses `positive_definite(a, b, c)` /
`definiteness` (tangency/hessian.rs:419/469) — Lemma 4.5's closed form is the
same formula; **re-implementing it is a duplication violation**. The reuse
mandate binds only after a one-line audit confirms the existing device
evaluates at **(a_lo, c_lo, mag b) with downward rounding** (Lemma 4.5's
minimizing point); if it rounds differently, the audit records the discrepancy
and the packet either amends the call site or wraps it — the formula is not
re-derived. Hessian enclosures come from `patch_hessian`
(bd_bridge.rs:17799) and `HomogeneousPair::second_partial`
(homogeneous.rs:876). D²q needs no D²σ (Lemma 4.4(5), the ν-trick).
**Lemma A.9 is a new function, deliberately NOT a reuse item**: it bounds a
quadratic form in one direction, not the smallest eigenvalue — substituting
`positive_definite` for it (or vice versa) is unsound. Gluing sub-boxes when
the direction search splits (A.6.3): internal edge zeros computed once,
shared canonically; a zero at an internal vertex is `VertexZero`.

---

## 3. Reuse mandates (normative; duplication is a packet fault)

| Need | Implement by calling | Never |
|---|---|---|
| T1 extraction | `TensorNet3::restrict` (homogeneous.rs:731), `child_net`/`sub_net`/`control_range` (bd_bridge.rs:14690/12962/14715) — **after the three audits of §2-A bind** | a new de Casteljau |
| 2×2 eigenvalue/convexity | `positive_definite` / `definiteness` (tangency/hessian.rs:419/469), after the rounding audit | a second closed-form bound |
| 2×2 Krawczyk | new `krawczyk2` by the landed fixed-size pattern (CHAR:3905) | vendor generic worklist |
| surface Hessians | `patch_hessian` (bd_bridge.rs:17799), `HomogeneousPair::second_partial` | new second-difference code |
| frame completion | `householder_complement` (tangent_tube.rs:255), `normal_interval` (bd_bridge.rs:11257) | new orthonormalization |
| contraction seeding | `contract_square4` ladder seam (CHAR:3008), `derived_radius` precedent (CHAR:3991) — **no child-box clamping** | a parallel contraction device |
| typed refusals | `SeedRefusal::code` (CHAR:286), `AtlasRefusal` (refusal.rs:19), marshal slugs | a catch-all variant |
| ordered parallel commit | the `run_pair_census` Flusher pattern (BDB:17453/17467), verified against ≺ | unstructured work-stealing in verdict paths |

Known dead structures this program consumes: `SctCensus` (tangent_cone.rs:574,
never consumed), the unconsumed `SeedSubdivOutcome::Resolved{boundaries}`
payload (CHAR:1608-1617), the unwired `FactKind::Hull` (patch_atlas.rs:55).
Doc drift to fix in passing: `TOPO_SEED_1_INTEGRATION_MAP.md` still records
`DerivativeBounds` as unwired; it is wired in production
(characteristic.rs:1425-1458).

---

## 4. Estimated runtime improvement (rev 2 — rebased)

**Baseline discipline.** Two walls exist and must not be conflated:

- **Pre-recursion baseline (160.6 s**, candidates 3/4/5/7: 49.1 / 27.3 /
  158.1 / 23.4 s): TOPO-1-era seed walls, before the ledger and the
  subdivision recursion landed. This is the reference for multiplicative
  claims.
- **Current wall (648.1 s**, candidates 3/4: 397.0 / 239.3 s): with TOPO-3 +
  TOPO-5 landed.

| term | value | status |
|---|---|---|
| **TOPO-5 landed regression** (measured 4.0× / 8.1× / 8.8×) | removal restores the pre-recursion baseline class | **landed regression**, not a gain; its removal is Phase B+C's **floor**, not their win |
| **B+C excess** (retirement beyond restoration) | unmeasured — own row; hypothesis 1.5–2× on the restored baseline | Phase C deliverable |
| **G cascade** (Phase A) | unmeasured by construction — measured as the `g_cascade_nodes` ratio (+ contraction steps, + wall) on the same fixtures; `net_products` is a flop check only, expected ≈1 | Phase A deliverable |
| **R_redisc** (D + E) | hypothesis 1.5–5× on the fallback fraction (72 directions / 111 contraction steps / 1 acceptance are search, not certification) | Phase D/E deliverable |

**Targets (ordered, each gated on the previous):**

1. **Restore:** candidate 0 seed ≤ 160.6 s class (B+C remove the landed
   regression). This bar is nearly certain — it removes measured overhead.
2. **Interim:** candidate 0 seed < 10 s (≈ 65× from the current 648.1 s;
   ≈ 16× from the restored baseline). Requires the G cascade to be real.
3. **>100× against the pre-recursion baseline:** candidate 0 seed < 1.6 s.
   Requires G plus at least one of the retirement terms to be near its
   hypothesis.
4. **Monocoque row: DNF-at-600 s → completes.** The certified record for the
   row exists for the first time. This outcome is nearly independent of G's
   exact value and is the program's primary deliverable.

A miss at any bar must be decomposed into `T_local_first, T_TOPO6,
T_contraction, T_ledger, T_fixed` with per-stage counters.

### LOC and per-packet overhead (measured where marked)

| Packet | Prod LOC | Test LOC | Risk concentration |
|---|---|---|---|
| A: LOCAL-1 | 300–450 | 200–300 | the three restrict audits; ε plumbing |
| B: FIRST-1 | 120–200 | 150–250 | μ definitions; budget determinism |
| C: RETIRE-1 | 200–300 | 200–300 | ≺ reconciliation with the early-exit rule — the design core |
| D: REUSE-1 | 250–350 | 250–350 | C4/domain change to `certify_square4`; memo audit |
| E: LEDGER-2 | 150–250 | 150–250 | U(c) plumbing |
| F: TOPO-6 + T5 sweep | 900–1,400 | 600–1,000 | frame + q-reduction + A6's two 1D searches (the addendum roughly doubles F) |
| **Total** | **~1,900–2,950** | **~1,550–2,450** | **~3,450–5,400 total** |

Add ~15% contingency for the audits and counter plumbing. LOC is a poor risk
predictor here — the risk is concentrated in C's ordering semantics and F's
classification glue, cheap in lines and expensive in correctness.

**Per-packet overhead, measured 2026-09-22** (independent of LOC): slot warm
0–3 min (warm targets carry across sequential packets), merged-HEAD checks
~5–8 min (fmt 48 s + clippy ~72 s + suite 0.5–6 min, all through cargoq),
bookkeeping 2–3 min — **~10–15 min per packet, ~1–1.5 h across the program**.
cargoq is the serialization mechanism, not per-packet overhead; it converts
what used to be RAM catastrophes into minutes of queueing.

---

## 5. Packet decomposition and sequencing

| Row | Theorem/algorithm core | Kernel touch | Depends on |
|---|---|---|---|
| `TOPO-LOCAL-A` | T1 + Corollary 1.4 via the restrict idiom (after the §2-A audits); G-cascade counters | bd_bridge.rs:17841-17904; CHAR counters | — (dispatchable) |
| `TOPO-LOCAL-B` | A2 deterministic budget; `FirstOrderUnresolved` exit | CHAR recursion, tangent_cone.rs:558 | A (shares characteristic.rs) |
| `TOPO-LOCAL-C` | T3 E/T/U partition; Dovetail(U); ≺ definition; Γ_old by structural budgets | CHAR:1627 seam; bd_bridge census | B |
| `TOPO-LOCAL-D` | T2 + C1–C5 audit (+C4 + domain); `resolve_straddle`; root-identity rule; A3 unclamped ε-inflation; FACE-MEMO audit | CHAR:3520/3939/3008; ledger | C |
| `TOPO-LOCAL-E` | A4 three-state ledger; candidate-0 U(c) acceptance check | CHAR:2141 + leaf loop | C (D for seeds) |
| `TOPO-LOCAL-F` | T4 + A5 device; pairing-carrying verdicts + provenance; typed refusals; `positive_definite` rounding audit | new atlas module | E + **owner sign-off** (invalidated TOPO-6 row; its re-booking condition — a measured live tangential failure class — is met and recorded here) |

All six are kernel packets (`truck123d` via the normal loop); design class;
anchors measured on the landed substrate at authoring time (H-8 doctrine);
`gen_packet --check` + `packet_lint` before every dispatch.

---

## 6. Correctness and acceptance doctrine

1. **Equal-or-grown, structurally defined.** `Γ_new ⊇ Γ_old-certified` on
   every acceptance row, where **Γ_old is the pre-TOPO-LOCAL solver's output
   under its own structural budgets** (direction budgets,
   `CONTRACTION_MAX_STEPS`, TOPO-5 ceilings) — never the 600 s harness cap
   (§2-C). Typed refusal (Phase F) is additive: it fires only where the old
   solver DNF'd or where premises are proven absent (theory Theorem 3.2,
   part 3).
2. **No bitwise expectations across routes.** T1 makes ULP drift between the
   global and restricted evaluation routes legitimate and bounded (ε). The
   landed differential suites that assert bitwise certified-set equality move
   to **set-inclusion + facts-within-recorded-tolerance in the same landing**;
   recorded-constant drift follows the LP-W4-BASELINE-REANCHOR doctrine.
   Any ε₀ booked for cleared nets is recorded in the packet.
3. **Determinism is bitwise, run to run, on a fixed route.** Within one
   evaluation route (global or restricted), reruns must be bitwise identical —
   per-chain budgets only (H4), ≺-ordered commit (H3), no shared counters or
   wall clock in verdict paths. Only the **cross-route comparison**
   (global vs restricted) relaxes to set inclusion. T3 part 4's determinism
   claim is scoped to seed-stage outputs; the certified-volume 2-ULP
   nondeterminism (LP-W4-BASELINE-REANCHOR defect) is explicitly out of scope.
4. **Acceptance runs go AFTER landing** (owner directive). The BEFORE record
   for the monocoque is the TOPO1-ACCEPT-era per-candidate stderr walls
   (160.6/49.1/27.3/158.1/23.4 s) captured 2026-09-22 plus the current-build
   stderr (648.1/397.0/239.3 s); the AFTER bar is the §4 target ladder.
5. **Machine facts.** Door runs are python fan-outs (4-8 wide, quiet machine
   for OCC determinism); cargo invocations through the cargoq shim; native
   attribution uses the RIP-sampler + llvm-mingw `addr2line` recipe
   (gnullvm DWARF; py-spy/dbghelp cannot resolve — and the unmerged
   LP-DIAG-2-STACK-SAMPLER's dbghelp design is structurally blind on this
   toolchain; its re-derivation is separately bookable, not part of this
   program).

## 7. Bibliography note

The theory document's references (Higham 2002; Krawczyk 1969; Moore 1977;
Neumaier 1990; Rump 1983; Milnor 1965; Farin 2002) were written from memory
and are flagged for verification before external citation. The theorems' proofs
do not depend on the citations beyond naming standard tools (γ_k calculus,
Krawczyk operator, ε-inflation, 1-manifold classification, Bernstein form).

## 8. Wave manifest and write-set pre-matrix (spine)

Base SHA: `1f90515c` (integration/kernel-bg). Contract freeze: **§2 of this
spec is the frozen contract** — every packet implements exactly those types
and signatures; a deviation is a SPEC_GAP (fix the spec, then redispatch),
never a worker-side redesign. The theory document is committed alongside and
is in every packet's `read_allow`.

### Write-set pre-matrix

| Pair | Disjoint? | Reason |
|---|---|---|
| A × B | **yes** | A: bd_bridge.rs + tests; B: characteristic.rs + tangent_cone.rs + tests |
| A × C | no | C's diag counters touch bd_bridge.rs |
| B × C, B × D, B × E | no | all touch characteristic.rs |
| C × D, C × E | no | characteristic.rs |
| D × E | no | characteristic.rs |
| F × anything | yes | new module + refusal enums — but owner-gated |

**Fan-out is limited by the characteristic.rs monolith (4,318 lines):** wave 1
is A ∥ B (2-way, dispatch-ready); C, D, E roll through the single
characteristic.rs lane as slots free (rolling dispatch doctrine — slots never
idle behind authoring). Splitting the monolith into per-phase submodules would
unlock 4-way fan-out but breaks every landed LP suite's `#[path]` include at
once — booked as an optional future spine packet, explicitly NOT part of this
wave. Do not widen write sets to fake more parallelism.

### Integration order

A and B in either order → C → D and E (either order) → F. Fast gate between
merges: `cargo fmt --all -- --check`, `cargo check --locked -p truck123d
--all-targets`, `cargo clippy --locked -p truck123d --lib`, plus the landing
packet's own suite. Known designed textual conflicts (resolve as unions):
`SeedCensus` append-only fields (B: `first_order_*`; C: `dovetail_domain_*`;
E: none — E extends `ComponentLedger`); everything else is region-disjoint.

### Budget ledger

Turns/ctx and prod-LOC stop guards are per-packet (in the YAML). Cumulative
program estimate: 1,600–2,450 prod LOC / 3,000–4,500 total (spec §4 of the
original booking; risk concentrated in C's ordering semantics and F's
classification glue, not volume).
