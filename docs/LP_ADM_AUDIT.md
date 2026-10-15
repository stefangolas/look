# LP-ADM AUDIT — how a generic topology-first Boolean engine fits the current codebase (2026-09-16)

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Audit basis: direct code reading of `truck123d/src/bd_bridge.rs` (~19k
lines), `truck123d/src/atlas/*`, `truck123d/src/facade.rs`,
`truck123d/src/binding.rs`, `truck123d/Cargo.toml`, plus the measured
probes of 2026-09-16 (MEM-1/2/3 door probes, the runtime profile in
`docs/HANG_DIAGNOSIS_MEMBERSHIP_PROFILING.md` section 6).

## 0. THE CENTRAL FINDING (changes the problem statement)

**The `spline_loft*spline_loft` pair is already admitted, extracted,
and solved — and the certified funnel FAILS on the geometry, with the
refusal mislabeled as a carrier problem.**

Evidence chain:

- The MONO-8 extraction adapter (bd_bridge.rs ~L6598) handles
  `SolidSpec::Loft` directly: `spline_loft_volume_rows(sections)`
  produces the operand's `VolumeRow` patch set for booleans. Box,
  Member (ruled <=2 stations), lathe (with exact rational cylinder-cap
  patches, L5766-5850), prism quads (`boolean_quad_patch`, L5620), and
  splines all compile there.
- The multi-operand fold evaluator (`boolean_fold_volume`, ~L6100)
  calls `extract_patches(operand)` for every operand and runs the
  certified fold.
- When the funnel fails, `boolean_volume_refusal_to_refusal`
  (bd_bridge.rs:5942) maps the funnel's refusal onto the executor
  vocabulary — and maps SEVEN distinct failure modes onto ONE label:

  ```
  MembershipIndeterminate | BudgetExceeded | ExtremeSlabContaminated
    | MalformedPatch | RationalWeights
    | BooleanProductVolumeUnavailable | RefinementBudgetExceeded
    => Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier)
  ```

  and `MembershipIndeterminate | TransversalityUncertified |
  CoincidentSupportUncertified => ContactReductionDeferred`.

So `f1/monocoque`'s `E_UNSUPPORTED_ENVELOPE / non_canonical_carrier`
is one of those seven funnel failures wearing the wrong name. The
survey's STALE_GATE class, LP-ADM-1's "admission widening" premise,
and my earlier gap map all treated a *diagnostic-vocabulary collapse*
as a *carrier-admission gap*. The admission machinery is not the
blocker; the certified boolean itself is.

**Consequences for the plan:**

1. LP-ADM-1B's "admission widening" shrinks to (a) preserving the true
   funnel refusal stage through the mapping (one match-arm change —
   the highest diagnostic value per LOC in the entire program), and
   (b) fixing whichever funnel stage actually fails on the corpus
   pairs. Which stage fires is measurable the moment the mapping is
   honest (MEM-3's ordering + stage-named refusals).
2. The topology-first addendum (LP-ADM-2) strengthens from
   "performance path" to "likely the certification route": the
   cellwise funnel fails to converge on these spline pairs (that is
   what the burned budget means); an explicit-SSI topology engine
   classifies by TPC-1 propagation and does not need the failing
   cellwise convergence.

## 1. What is closest to `CertifiedBoundaryCycle`, and what is missing

**Today's carrier:** `crate::python::binding::VolumeRow`
(truck123d/src/binding.rs) — `{numerator: Vec<Vec<[f64;3]>>,
weights: Vec<Vec<f64>>, orientation: f64}`. It is the funnel's patch
representation and multiple producers emit it (section 2 below).

**Missing for it to be the common Boolean input:**

- **Seam/adjacency identity.** `VolumeRow` carries no EdgeId, no
  neighbor references, no provenance. LP-ADM-1A's extractor adds
  provenance as a PARALLEL output struct (judgement 5 keeps
  `VolumeRow` untouched). The adjacency graph `G_A`/`G_B` (addendum
  section 3) does not exist as data; it must be built from
  construction provenance in the extractor.
- **Cap geometry.** Caps exist as scalar flux terms in the volume arms
  and as exact cap patches for cylinders (`cylinder_cap_patch`,
  L5766); the general loft cap row materialization is LP-ADM-1A's
  obligation 3.
- **A boundary-cycle container** (`CertifiedBoundaryCycle` = rows +
  edge incidence + certificate metadata). Today the nearest object is
  the `FluxNode` tree (atlas_retire) — but it is a per-call
  acceleration structure, not a reusable boundary identity.
- **`PatchParent`** (used at 6396/11112/11178/15423/15541, always
  `new(0, None)`) is the stub where subdivision-parent identity
  should live; it is currently unused depth metadata.

## 2. Which carriers already compile to compatible patch boundaries

Already compiling to `VolumeRow` sets (the MONO-8 adapter +
specialists):

- `SolidSpec::Box` (`box_patch_rows`, L6598 arm)
- `SolidSpec::Loft` — spline sections — (`spline_loft_volume_rows`,
  L6602; also L2462 for the single-solid arm)
- `SolidSpec::Member` ruled <=2 stations (L6628; >2 stations refuses
  `ExtractionUnavailable` — the open carrier)
- Lathe/cylinder family incl. exact rational cylinder caps
  (`cylinder_cap_patch` L5766, rows at L5848)
- Prism/planar quads (`boolean_quad_patch` L5620 — exact bicubic
  elevation of planar quads)
- Section lathe/prism caps (`span3_bernstein` fan rows, L6502)

Pair-specific adapters still required: none for these carriers at the
EXTRACTION level. The pair-specific behavior that remains is in the
CERTIFICATION (which funnel stage fails on the extracted patches) —
see section 0.

## 3. Where the Boolean path branches on `CarrierClass`

- `node_carrier_class` / the `CarrierClass` mapping (bd_bridge.rs:4345:
  `Loft | Member => CarrierClass::Swept`).
- `dispatch_swept_carrier_fold(base_class, tool_classes, mode)`
  (called ~L6120 in `boolean_fold_volume`) — the class-level consult.
- `swept_pair_is_admitted` (facade.rs) — the depth-1 pair consult,
  widened by MONO-8 to `base.is_funnel_carrier() || tool.is_funnel_carrier()`.
- `boolean_volume_refusal_to_refusal` (L5942) — the mislabeling site
  (section 0).

Replaceable by `CanCompileCertifiedBoundary(S)` = "extract_patches
succeeds and the boundary-cycle predicates hold": YES for the consults
(the capability predicate is exactly extraction success + BC
predicates). The refusal-mapping site instead needs STAGE
PRESERVATION, not replacement — map each funnel refusal to itself.

## 4. How SSI is represented today

- **Patch-pair inputs:** extracted `VolumeRow` sets per operand; the
  membership classifier subdivides patch boxes directly
  (`isolate_patch_leaves`, patch_range) — there is no explicit
  patch-PAIR SSI stage that emits curve segments. The funnel is
  cell-classification-driven, not intersection-curve-driven.
- **The certified SSI machinery that exists** is the CT-404 contact
  atlas: `atlas/arrangement.rs` — `ProjectedTrace` (a POLYLINE IN THE
  2D PROJECTION PLANE with a certified tube `half_width`),
  `ArrVertex/ArrEdge/ArrFace`, `ChartProjection`, `SeedClass`,
  junction classes; `atlas/contract.rs` `TraceSpanResidual`
  (canonical_id + trace id + refine()) and `FallbackCell` 3D boxes.
- **What is missing for the addendum's `G_Gamma`:** explicit 3D
  intersection-curve segments with endpoint provenance. The atlas
  certifies projected 2D traces + 3D residual boxes — the 3D curve
  lift and cross-patch stitching do not exist yet. This is the
  HIGHEST-RISK missing primitive (section: estimates).
- Endpoint/seam provenance: construction EdgeIds arrive with
  LP-ADM-1A; the atlas's canonical_id/trace ids exist per chart.

## 5. Is adjacency explicit enough to flood-fill after cutting?

NO — not yet. Adjacency is implicit: the extractor knows the station/
span grid structurally (LP-ADM-1A adds EdgeIds), but no adjacency
graph is materialized, and the arrangement's vertices/edges live in
the 2D projection per chart, not linked to 3D patch-boundary edges.
The flood-fill needs: (a) the extractor's EdgeId incidence (1A), (b)
the atlas chart edges lifted to 3D patch-boundary cuts (the new
primitive from section 4).

## 6. Representing a patch cut by transversal intersection curves (no trimmed-BRep)

Per the addendum section 23: a region = whole patches + local cut
subdomains + adjacency. The funnel ALREADY owns the needed primitive:
`isolate_patch_leaves`/`patch_range` subdivide a patch box against the
other solid — cut cells are exactly the cells the classifier already
computes near Gamma. The topology engine needs those cut cells
GROUPED under their patch and region (provenance), not a new BRep.
The mesh arm's section-ring machinery (`prism_section_rings`,
trim_net handling at L2004-2037) is the closest precedent for
planar-section trimming, but the 3D curved case should reuse the
subdivision cells, not build trim loops.

## 7. MEM-1 as one-witness-per-region classifier

YES — natively. MEM-1's classifier is a POINT classifier (ray
classification at a witness point, `isolate_patch_leaves` under the
hood); the global cellwise behavior comes from the retirement visit
calling the oracle per node (bd_bridge.rs:12721), not from MEM-1's
API. One witness per region = one point query + TPC-1 propagation.
The `HierarchyOracle::membership` call sites are where the witness
queries replace cell sweeps. MEM-3's ordering + budget make each
witness bounded.

## 8. Where hierarchical flux sums / retirement attach

The `FluxNode` tree (`flux_tree`, bd_bridge.rs:12681) already carries
per-leaf flux brackets and internal hulls, and
`atlas_retire::visit::<HierarchyOracle>` walks it. The O(1) subtree
retirement (addendum section 22) attaches at exactly this site: a node
whose hull misses Gamma and whose region is classified contributes its
cached interval without descent. The node cache the MEM-2 packet added
(hierarchy_stats, per-node content keys) is the storage location.

## 9. Parallelism

`rayon = "1.11"` is ALREADY a dependency (Cargo.toml:43) and the
kernel is otherwise single-threaded with thread-local counters. Patch
-pair SSI jobs, interaction components, and region flux reductions map
naturally onto rayon `par_iter` with the addendum's stable-ID
deterministic reduction (section 13). No scheduler exists — work
-stealing comes free with rayon; the determinism policy is the only
new machinery.

## 10. Smallest implementation plan (generic transversal regular-regime engine first)

Stage 0 (LP-ADM-1A, already authored): neutral extractor + provenance
+ cap rows; single-solid bracket bit-identical.

Stage 1 (amendment to LP-ADM-1B — the stage-honest mapping): change
`boolean_volume_refusal_to_refusal` to preserve the funnel refusal
kind (a new typed refusal carrying stage + kind); run the corpus rows;
RECORD which stage fails on monocoque/engine_cover/power_unit. This
is ~50 LOC and converts all further work from guesswork to signal.

Stage 2 (fix the measured failing stage): if `ExtremeSlabContaminated`
or `MembershipIndeterminate` — the MEM-1 convergence fix on spline
patches (tighter enclosures / the topology route below); if
`RationalWeights` — the rational membership adapter; if
`BudgetExceeded` — budget/enclosure work. One stage, one fix.

Stage 3 (LP-ADM-2 topology-first, census-gated): the addendum's A-H
order; the cellwise funnel stays the fallback. SSI stitching is the
new primitive (section 4).

Tangency/coincidence: unchanged — `TransversalityUncertified` /
`CoincidentSupportUncertified` keep their typed refusals; T1 gives
finite depth only under tau > 0.

## Estimates

| Subsystem | Production LOC | Test LOC |
|---|---|---|
| Stage-1 refusal mapping | ~50 | ~80 |
| Stage-2 (stage-dependent) | 100-600 | 150-300 |
| LP-ADM-1A extractor (authored) | ~400 | ~350 |
| LP-ADM-1B admission + probes (authored, shrunk per section 0) | ~150-300 | ~250 |
| LP-ADM-2 topology engine: census + parallel SSI + stitching + cut graph + flood fill + witnesses + region flux + retirement + determinism | 1200-2000 | 800-1200 |
| Total to topology-first | **~2100-3300** | **~1600-2100** |

Files touched: `truck123d/src/bd_bridge.rs` (all stages),
`truck123d/src/atlas/arrangement.rs` + `atlas/contract.rs` (3D lift +
stitching), `truck123d/src/facade.rs` (consult), new test files
`lpadm_*`. `binding.rs` read-only.

**Highest-risk missing primitive:** the 3D intersection-curve lift and
cross-patch stitching (today only 2D projected traces with certified
tubes exist). Everything else in the topology route is adaptation of
landed machinery.

**Refactor or new engine?** New engine BEHIND the existing
`AdmittedBoundaryPair`/extraction interface, with the cellwise funnel
as the mandatory hybrid fallback (addendum section 25). It is not a
refactor of the cellwise funnel — the control flow differs
(classification-driven vs topology-driven) — but it must share the
extractor, the per-cell flux, the membership primitive, and the
outward-rounded reduction, all of which are already separate
functions.
