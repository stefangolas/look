# Stage 0 — Pinned Baseline, Authority Boundaries & `LOOK_NO_*` Obligation Ledger

**Date:** 2026-12-02  
**Branch / Worktree:** `session/cover-domain` (`loop/slots/10/wt`)  
**Governing specs:** `docs/CONSTRUCTIVE_CLOSURE_BUILD_SPEC.md` (Rev 1), `loop/STATE.md` §0 (Stage 0 → C0 → C1 → C2)

---

## 1. Pinned Pre-Reconciliation Baselines

| Metric | Pinned Value | Reference Commit / Artifact |
|---|---|---|
| **Enrolled three-corpora release census** | **55/55 PASS**, `0` invalid boundary edges, **`111.4 s`** (~4.24× faster than OCCT `472.85 s`) | `4ba61994` (`target/session/sweep_row_4ba61994.exe`, `scratch/guard_2aq_rows_4ba61994/comparison.csv`) |
| **208-case `known.py` suite** | `167 exact / 17 close / 2 faceted / 18 refused / 4 wrong` (`0` regressions) | `4ba61994` |
| **Tier-1 upstream `text-to-cad` closure** | `branding` 3/3, `dfm` 5/5, `examples` 30/30, `qdd_actuator` 15/15, `motorbike` 21/21, `f14d` 10/10 (**100%**) | `2f0d2d0a`..`6661b089` |
| **Phase A3 visual proof atlases (RTX 5050)** | 6/6 full assemblies rendered (`f1`, `hypercar`, `falcon_heavy`, `f14d`, `motorbike`, `qdd_actuator`) | `4ba61994` + `door.py` moved fix `6661b089` |
| **Mandatory quick regression bar** | `a1_contact_reductions` 11/11, `step3_selection_and_rewrite` 12/12, `truck123d --lib offset2d` 12/12, `sweep_row` 4 pins 4/4 | `4ba61994` / `6661b089` |

*Already retired prior to Stage 0:* four synthetic `1e-6` spike producers (`border_split_spike` `0x5000e0...`, `edge_split_spike` `0x5000f0...`, point-contact spikes `0x5000d0...`, `split_own_faces` spikes `0x5000eb...`) and `LOOK_KEEP_ARC_END_SPIKES` (`d659bb62`, replaced by direct DCEL `ring_splits`).

---

## 2. Single-Authority Write-Boundary Lock

Per `CONSTRUCTIVE_CLOSURE_BUILD_SPEC.md` §I.1 (Architectural Singularity Law), every kernel write belongs to **exactly one** of four authorities. New reconciliation modules (C0–C4) must never introduce parallel authorities, and legacy passes outside their authority are retired as their replacements land:

| # | Authority | Canonical Write Modules | Forbidden Downstream Writes |
|---|---|---|---|
| **A1** | **Intersection & Root Identity** | `float_trace.rs`, `float_march.rs`, `scalar_ssi.rs`, `implicit_arc.rs` (**C1**), `identity_table.rs` | `trace_reconcile.rs`, `arc_postpass.rs`, `nassemble.rs` must not mint new geometric root IDs or re-snap roots outside `identity_table.rs` / `ImplicitArc` |
| **A2** | **Topological Incidence** | `incidence.rs`, `result_table.rs`, `seam_quotient.rs` | `nclassify.rs`, `arrangement_snap.rs`, and feature rewrites must consume canonical `ArcId` / `EndpointUses` and validated `[[e]] ⊆ [[f]]` — never synthesize ad-hoc partner welds |
| **A3** | **Domain Subdivision & Chart Caching** | `proc_geom.rs` (**C0**), `carrier_spline.rs`, `face_arrangement.rs`, `candidate_arrange.rs` (**C4**) | Feature code (`blend_*`, `shell_rewrite`, `float_cover`) must consume `SurfaceDef` / `ChartRegularity` / `ArcChart` instead of ad-hoc pole hacks or raw UV linear midpoints |
| **A4** | **Material-Boundary Selection** | `relative_contact.rs` (**C2**), `contact_witness.rs`, `nclassify.rs`, `cover_term.rs`, `membership.rs`, `distance_oracle.rs` (**C4**) | Geometric contact ($g \equiv 0$, Morse $A_1$, rank-1 ridge) is strictly separated from occupancy ($f(b^-) \ne f(b^+)$); small $|g|$ is never silently promoted to exact incidence |

---

## 3. Complete `LOOK_NO_*` Obligation Ledger (78 Unique Guards / 88 File-Guard Pairs)

Every `LOOK_NO_*` guard present in `vendor/truck/truck-shapeops/src/boolean/` at `6661b089` is accounted for below, mapped to its authority (**A1–A4**), the obligation it currently discharges, and its target retirement gate (**C0**, **C1**, **C2**, **C4**, **C5**, or **Keep-OptOut** for explicit performance/diagnostic feature switches).

### 3.1 `float_cover/trace_reconcile.rs` (28 guards — primary C1 retirement target)

| Guard | Authority | Current Obligation | Target |
|---|---|---|---|
| `LOOK_NO_CHORD_SIDE_COMPLETE` | A1/A2 | Completes chord-side trace segments across planar boundaries | Retire **C1** (`ImplicitArc` pullback) |
| `LOOK_NO_CHORD_VERTEX_ENDS` | A2 | Snaps chord arc endpoints to authored face vertices | Retire **C1** (`EndpointUses`) |
| `LOOK_NO_COPLANAR_EDGE_DROP` | A2/A4 | Drops duplicate coplanar border arcs | Retire **C1/C2** |
| `LOOK_NO_COPLANAR_IMPRINT` | A2/A3 | Imprints coplanar neighbor edges into UV domain | Retire **C1/C4** |
| `LOOK_NO_COPLANAR_TAGS` | A2 | Tags coplanar edges for shared-ID reconciliation | Retire **C1/C2** |
| `LOOK_NO_COPLANAR_TJ` | A2 | Splits T-junctions on coplanar imprints | Retire **C1** (`ring_splits` + `EndpointUses`) |
| `LOOK_NO_CORNER_ON_EDGE` | A2 | Detects authored corners lying on foreign edges | Retire **C1** |
| `LOOK_NO_CURVED_CHORD` | A1 | Handles curved-face chord arcs in trace reconciliation | Retire **C1** (`ImplicitArc`) |
| `LOOK_NO_CURVED_EDGE_PARAM` | A1/A3 | Projects curved edge midpoints via parameter curve instead of linear chord | Retire **C1** (structural `ArcChart` parameterization) |
| `LOOK_NO_CURVED_OWN_EDGE` | A2 | Prevents own-face curved edge arcs from dropping | Retire **C1** |
| `LOOK_NO_EDGE_SEED_INSERT` | A1/A2 | Inserts missing edge seeds into UV split lists | Retire **C1** |
| `LOOK_NO_END_UV_SYNC` | A1/A2 | Re-synchronizes mismatched left/right arc endpoint UVs post-hoc | Retire **C1** (structural 4-D root projection) |
| `LOOK_NO_FOREIGN_RUNS` | A2 | Replaces foreign overlapping edge runs across faces | Retire **C1** |
| `LOOK_NO_INCIDENCE_CHORD` | A2 | Synthesizes incidence chords from table points | Retire **C1** |
| `LOOK_NO_LATE_TJ` | A2 | Late T-junction repair pass before DCEL assembly | Retire **C1** |
| `LOOK_NO_ORDERED_UNION` | A2 | Enforces deterministic ordering when merging trace arcs | Retire **C1** |
| `LOOK_NO_PARTNER_AGREE` | A1/A2 | Forces partner face endpoints to agree post-trace | Retire **C1** (shared `ArcId`) |
| `LOOK_NO_PLACEMENT_UNIFY` | A2 | Unifies vertex placements across adjacent face domains | Retire **C1** |
| `LOOK_NO_POINT_UNIFY` | A1/A2 | Merges coincident shared points by tolerance band | Retire **C1** |
| `LOOK_NO_RETRACE_EITHER` | A1 | Retraces one-sided dangling arcs from opposite face | Retire **C1** (`ImplicitArc` paired march) |
| `LOOK_NO_SEED_EXACT` | A1 | Refines seed coordinates onto exact edge-surface root | Retire **C1** (CSI 3×3 / `ImplicitArc`) |
| `LOOK_NO_SHARED_EDGE_FLIP` | A2 | Fixes reversed orientation on shared trace edges | Retire **C1** |
| `LOOK_NO_SPIKE_INVERSION_CHECK` | A3 | Guards legacy spike removal against UV inversion | Retire **C1** (post-`d659bb62` cleanup) |
| `LOOK_NO_SPIKE_ON_FACE_CHECK` | A3 | Guards legacy spike placement on face interior | Retire **C1** (post-`d659bb62` cleanup) |
| `LOOK_NO_TABLE_POINT_RULES` | A2 | Applies Rules A/B/C point-to-edge placement | Retire **C1** |
| `LOOK_NO_TRUNCATE_BY_ID` | A1/A2 | Truncates unmatched arcs at shared vertex IDs | Retire **C1** |
| `LOOK_NO_W2` | A2 | Shared identity table W2 reconciliation wave | Retire **C1/C5** |
| `LOOK_NO_W5` | A2 | Shared identity table W5 run-completion wave | Retire **C1/C5** |

### 3.2 `float_trace.rs` (17 guards — C0/C1/C2 retirement & diagnostic opt-outs)

| Guard | Authority | Current Obligation | Target |
|---|---|---|---|
| `LOOK_NO_BORDER_RUN_DROP` | A1 | Drops degenerate trace runs riding a face border | Retire **C1** |
| `LOOK_NO_FAST_ROOTS` | A1 | Fast analytic/Bernstein root finder for edge-surface seeds | **Keep-OptOut** (perf switch) |
| `LOOK_NO_FREE_SEED_DEDUP` | A1 | Deduplicates interior free seeds by tau band | Retire **C1/C2** |
| `LOOK_NO_PAIR_TANGENCY` | A4 | Analytic pair-tangency classifier in trace | Unify in **C2** (`relative_contact.rs`) |
| `LOOK_NO_PLANAR_PATH` | A1 | Analytic plane-plane intersection fast path | **Keep-OptOut** (analytic fast path) |
| `LOOK_NO_PLANAR_RATIONAL_CHORD` | A1 | Plane-vs-rational straight chord fast path | Unify in **C1** (`scalar_ssi` + `ImplicitArc`) |
| `LOOK_NO_POINT_TOUCH_DROP` | A4 | Drops isolated point touches (`A_1` definite) | Unify in **C2** (`relative_contact.rs`) |
| `LOOK_NO_ROOT_ONTO_SIDE` | A1 | Snaps near-boundary roots onto exact side parameter | Retire **C1** (`ChartRegularity` + 4×4 critical root) |
| `LOOK_NO_RULED_TANGENCY` | A4 | Plane-on-ruling tangency rule | Unify in **C2** (`relative_contact.rs` ridge) |
| `LOOK_NO_RUN_END_REFINE` | A1 | Refines coincident run endpoints onto exact intersections | Retire **C1** |
| `LOOK_NO_RUN_UV_SNAP` | A1 | Snaps coincident run UVs to border | Retire **C1** |
| `LOOK_NO_SCALAR_SSI` | A1 | M3 homogenized Bernstein parametric-implicit SSI fast path | **Keep-OptOut** (M3 fast path) |
| `LOOK_NO_SINGULAR_DEFER` | A1/A4 | Defers singular trace points for contact handling | Unify in **C2** (`relative_contact.rs`) |
| `LOOK_NO_SPHERE_CYL_TANGENCY` | A4 | Coaxial inscribed sphere-in-cylinder tangency skip (also in `roi.rs`) | Unify in **C2** (`contact_witness` + `relative_contact`) |
| `LOOK_NO_TANGENT_TOUCH_DROP` | A4 | Drops one-sided tangent touch curves | Unify in **C2** (`relative_contact.rs`) |
| `LOOK_NO_UV_SNAP` | A1 | Snaps trace seeds near UV boundary (`ROOT_UV_SNAP`) | Retire **C1** |
| `LOOK_NO_W1` | A1/A2 | Identity W1 seeding wave (also in `incidence.rs`, `trim_domain.rs`) | Retire **C1/C5** |

### 3.3 `incidence.rs` (15 guards — C1/C5 retirement target)

| Guard | Authority | Current Obligation | Target |
|---|---|---|---|
| `LOOK_NO_DISAGREE_KEEP` | A2 | Keeps disagreeing edge nets during transition | Retire **C1** (structural `ImplicitArc` agreement) |
| `LOOK_NO_PROVENANCE_LISTS` | A2 | Tracks provenance point lists per authored edge | Retire **C1** (`EndpointUses`) |
| `LOOK_NO_RESTORE_REFUSED` | A2 | Restores faces refused by dangling-arc exclusion | Retire **C1** |
| `LOOK_NO_RULE_C` | A2 | Rule C corner-to-edge incidence propagation | Retire **C1** |
| `LOOK_NO_RUN_HINTS` | A2 | Propagates coincident-run split hints | Retire **C1** |
| `LOOK_NO_SAMPLE_END_GUARD` | A2 | Guards sampled run ends against over-splitting | Retire **C1** |
| `LOOK_NO_W` | A2 | Master incidence-wave opt-out | Retire **C5** |
| `LOOK_NO_W1`..`LOOK_NO_W6`, `LOOK_NO_W8`, `LOOK_NO_W10` | A2 | Phased incidence-unification waves (W1–W6, W8, W10 `is_chord_net`) | Retire incrementally across **C1** / **C5** |

### 3.4 Remaining Modules (28 file-guard entries across 11 files)

| File | Guard(s) | Authority | Obligation & Target |
|---|---|---|---|
| `float_cover/arc_postpass.rs` | `LOOK_NO_CHART_BOW`, `LOOK_NO_IMPRINT_AFFINE_END`, `LOOK_NO_SPLIT_SEGMENT_TJ`, `LOOK_NO_TRIPLE_SOLVE`, `LOOK_NO_W2` | A1/A2 | Post-trace arc curvature, affine imprint, segment T-junction, 3-surface triple solve → unify/retire in **C1/C2** (`ImplicitArc` + 6×6/3-surface solver) |
| `nclassify.rs` | `LOOK_NO_COINCIDENT_FREE`, `LOOK_NO_FALLBACK_INTERIOR`, `LOOK_NO_PARTNER_DISAGREE_SET`, `LOOK_NO_PARTNER_SET_CHECK`, `LOOK_NO_SLIVER_COINCIDENT` | A4 | Coincident-face bit freeing, fallback interior point, partner-set parity checks, sliver coincidence → audit 4 tolerance categories & unify in **C2** (2-tier clearance escalation + certified parity propagation) |
| `plane_consume.rs` | `LOOK_NO_CURVED_EXACT`, `LOOK_NO_CURVED_SUPPORT`, `LOOK_NO_DEFAULT_CURVE_SUPPORT`, `LOOK_NO_OVERLAY_SEED_JOIN`, `LOOK_NO_W2` | A3 | Plane overlay curve support & overlay seed joining → unify in **C1/C4** (`candidate_arrange.rs`) |
| `cover_term.rs` | `LOOK_NO_EXACT_TOUCH`, `LOOK_NO_ONE_SIDED_TOUCH`, `LOOK_NO_ZERO_MEASURE_CONTACT` | A4 | Whole-face termination on one-sided/zero-measure contact → unify in **C2** (`relative_contact.rs`) |
| `float_march.rs` | `LOOK_NO_ADAPTIVE_MARCH`, `LOOK_NO_MONOTONE_MARCH` | A1 | Adaptive step control & M8 Theorem 4.6 cofactor predictor / 3×3 monotone corrector → **Keep-OptOut** (algorithmic switches) |
| `nassemble.rs` / `seam_quotient.rs` | `LOOK_NO_SEAM_QUOTIENT`, `LOOK_NO_W6` | A2 | Seam quotient merging on periodic/rational boundaries → unify in **C1/C5** |
| `float_cover/trim_domain.rs` | `LOOK_NO_W1` | A2 | W1 domain guard → retire **C1** |
| `identity_table.rs` | `LOOK_NO_W2` | A1 | W2 table guard → retire **C1/C5** |
| `membership.rs` | `LOOK_NO_P5` | A4 | P5 membership ray-cast refinement → audit in **C2** |
| `roi.rs` | `LOOK_NO_SPHERE_CYL_TANGENCY` | A4 | Absorbed inscribed-sphere leaf pruning (`4ba61994`) → **Keep-OptOut** / unify in **C2** |
| `seed_float.rs` | `LOOK_NO_SAMPLE_ON_SURFACE` | A4 | Float seed sample projection onto rational surface → audit in **C2** (clearance escalation) |

---

## 4. Stage 0 Exit Checklist
- [x] Pinned baseline metrics and artifacts recorded (`4ba61994` / `6661b089`).
- [x] Single-authority write-boundary contract locked (A1–A4).
- [x] All 78 unique `LOOK_NO_*` guards (88 file-guard pairs) inventoried and mapped to target gates.
- [ ] Advance to **C0** (`boolean/proc_geom.rs`: interned `SurfaceDef` DAG, exact local rewrites, demand-driven derivatives + auxiliary normal, `ChartRegularity` Bernstein pole deflation, chart cache).
