# Contemplex Spec: Curved SSI Acceleration, Cone Apex/Pole Hangs & Cylinder Euler $\chi$ (`#7122` + `#7123`)

**Date:** 2026-12-09  
**Epics:** `#7122` (Curved SSI / Bézier Clipping & Deterministic Rayon) + `#7123` (Coincident Cone Apex/Pole Hangs & Cylinder–Cylinder Euler $\chi$ Mismatches)  
**Author Role:** Session 1 `spec_author` (`L1 declared`, read-only on code)  
**Ceremony Tier:** `deep` (`architectural` + `diagnostic` + `constrained-technical`)  
**Companion Clean-Room Math Blueprint:** [t4-curved-ssi-spec.md](../cleanroom/t4-curved-ssi-spec.md)

---

## Contemplex Facilitation Record (Phases 0–4)

### Phase 0 — Research & Orientation
- **Detected Task Type:** `architectural` + `diagnostic` + `constrained-technical` (Amdahl hot-path parallelization + root-isolation completeness + singular pole continuation + topological Euler invariant repair).
- **Prior Context Anchors:**
  - `AGENTS.md`: `curved --quick` currently stands at `64.7%` (`238/368` pass, `124` fail, `6` `empty_refused`, confirmed by `#355` on `titanix`); coincident cone apexes/poles hang; cylinder–cylinder results show Euler characteristic mismatches ($\chi = 3$ with `2` shells).
  - `#355` (`titanix` post-T2.3 `ProbeRecord`s): `R3.upgrade_contacts` accounts for `8.833s / 19.134s` (`46%`) on `curved_quick_30`, `12.283s / 21.821s` (`56%`) on `adv_30`, `0.427s / 0.660s` (`65%`) on `N256_disjoint_cutters`, and `1.421s / 2.656s` (`53%`) on `drivetrain_m017` — with `R3.cover.trace_total` + `R3.cover.arcs_to_faces` (`float_cover/arrangement_snap.rs:1356-1500`) representing 58%–78% of remaining post-T2.3 wall time.
  - `docs/KERNEL_CORRECTNESS_AUDIT_2026-12.md`: Identifies C7 (`face_arrangement.rs:3397` dropping secondary arc partners), C8 (`trace_reconcile.rs:2595` inward normal centroid bug), C9 (`float_trace.rs:1915` double root skipping remaining simple roots), `interior_seeds` 13 fixed $u$-lines missing small closed loops (`pierce` / `wave`), and `float_trace.rs:6058` singular apex point-touch drops.
- **Exit Triggers:** All diagnostic hypotheses enumerated and ranked, architectural approaches steelmanned, forcing beat + sycophancy break + pre-mortem completed, INVEST gate 6/6 passed.

### Phase 1 — Confirmed Problem Frame
- **Problem Statement:**
  1. Lift `curved --quick` pass rate from `64.7%` (`238/368`) to `> 90%` (`>= 332/368`) across `thin_wall`, `junction`, `roots`, `wave`, and `pierce` families without regressions on `allen`, `cylinders`, `known`, or `features`.
  2. Cut `R3.upgrade_contacts` (`trace_total` + `arcs_to_faces`) wall time substantially via certified Bézier-clipping / adaptive Bernstein subdivision SSI (`Sederberg–Nishita 1990` / `Efremov–Havran–Seidel 2005` / `Mourrain–Pavone 2009`) and deterministic `rayon` parallelism.
  3. Eliminate infinite/stalled marches at coincident cone apexes and spline/sphere poles, and fix cylinder–cylinder Euler characteristic mismatches ($\chi = 3$ with `2` shells, `1` resolved `topo_not_invariant`).
- **Fixed Constraints:**
  1. **N1–N4 Bit-Reproducibility:** Parallel `rayon` loops NEVER use `par.sum()` floating-point reductions, `HashMap`/`HashSet` iteration order, or thread-schedule-dependent ID allocation (`20x` `LOOK_THREADS=1/8` must yield `unique digests == 1`).
  2. **A3 Enumeration Completeness:** Replacing fixed `u`-line sampling with Bézier clipping/subdivision must never silently omit small interior loops (`pierce`), closely spaced edge crossings (`roots`), or undulating spline crossings (`wave`).
  3. Zero wrong-volume answers (`0` new `wrong_volume`); `L1 declared` clean-room compliance (`0` leaks in `scripts/check_cleanroom_leaks.py`).
  4. Never relax `curved.py` tolerances, `exact_at`, or `sub_band` thresholds.
- **Negotiable Constraints:**
  1. Granularity of `rayon` task dispatch (`per-face-pair` in `trace_operands_inner` and `per-face` in `trace_face_arcs` vs inner subdivision box work-stealing).
  2. Choice of polar blow-up coordinates vs Bernstein factor division `(1 - v)^k` at cone apexes/poles.

### Phase 2 — Divergence (Hypothesis Trees, Elimination Ladder, Constraint Framing)
1. **Idea 1 — Sederberg–Nishita Bézier Clipping + Mourrain–Pavone Subdivision in `scalar_ssi.rs` / `carrier_ssi.rs` (`W5-2A`):** Replace uniform binary box subdivision and 13-line $u$-sampling with fat-line / convex-hull Bézier clipping on `ScalarBernsteinSpan` (`G(u,v) = 0`, `G_u = 0`, `G_v = 0`) plus Kantorovich/Miranda box-uniqueness test (`Mourrain–Pavone 2009`) to prune empty spans in O(1) convex-hull tests and isolate all interior critical zeros and small closed loops (`pierce`, `wave`, `roots`).
2. **Idea 2 — Deterministic `rayon` Parallelization of `trace_operands_inner` & `trace_face_arcs` (`W5-2B`):** Map independent face-pair SSI traces and independent per-face `trace_face_arcs` DCEL arrangements onto `rayon::par_iter()` over canonically sorted `Vec<(FaceKey, FaceKey)>` / `Vec<FaceKey>`, collecting into pre-indexed vectors and reducing in deterministic canonical order (`BTreeMap`) so `LOOK_THREADS=1` and `8` are bit-identical.
3. **Idea 3 — Cone Apex / Pole Chart Blow-Up + `(1-v)^k` Factor Division (`W5-2B`):** At cone apexes and rational poles where `||S_u x S_v|| -> 0`, divide out exact Bernstein boundary zero factors `(1 - v)^k` (`CONSTRUCTIVE_FEATURES_BUILD_SPEC.md §I.4`), lift marching into cylindrical/polar blow-up coordinates $(r, \theta)$ with finite non-zero directional Jacobian, and enforce a strict monotone arclength + step-contraction termination bound so coincident apexes never hang.
4. **Idea 4 — Cylinder–Cylinder Euler $\chi$ & Partner Preservation (`W5-2C` + `W5-1B`):**
   - Root cause A (`nassemble.rs::result_survey` / `TopologySummary`): Verify whether $\chi = 3$ with `2` shells stems from counting a merged seam vertex or mis-counting shell-local holes (`total_holes`) vs pinch vertices, or from an unpaired seam half-edge / dropped partner (`C7` in `face_arrangement.rs:3397`) leaving an open/pinched seam.
   - Root cause B (`face_arrangement.rs` + `identity_table.rs` + `nclassify.rs`): Preserve multi-partner `LeafSet` (`C4`/`C6`/`C7`) on DCEL half-edges, unify cylinder seam `uv` classes in `IdentityTable`, and project `nclassify` fallback seeds onto exact cylinder carriers (`KERNEL_CORRECTNESS_AUDIT_2026-12.md:97`).
5. **Idea 5 — Combined Three-Packet Architecture (`W5-2A` + `W5-2B` + `W5-2C`):** Execute `W5-2A` (Bézier clipping + Krawczyk/Miranda pruning), `W5-2B` (deterministic `rayon` trace/cover + cone apex blow-up), and `W5-2C` (DCEL `LeafSet` + seam `IdentityTable` + `nclassify` projection + Euler audit) cleanly in parallel with `W5-1B` owning `nassemble.rs::result_survey`.
6. **Idea 6 — GPU Compute Offload for SSI:** Rejected — adds WGPU dependency to pure CPU geometry kernel (`look` renderer keeps GPU separate; `truck123d` must run headless deterministic on CPU).
7. **Idea 7 — Coarse Tessellation Pre-SSI:** Rejected — fails `thin_wall` (`eps = 1e-6`), `roots`, and `pierce` (`r = 0.01`) sub-tessellation loops, violating A3 completeness.

### Phase 3 — Convergence (Forcing Beat, Critic Lenses, Sycophancy Break, Pre-mortem)
- **Beat 1 — Cognitive Forcing:**
  - *Selected Approach:* **Idea 5 (Combined `W5-2A` + `W5-2B` + `W5-2C`)**.
  - *Primary Risk / Potentially False Assumption:* Parallelizing `trace_operands_inner` and `trace_face_arcs` with `rayon` could introduce subtle non-determinism if any thread-local `dlog`, `witness` counter, or `SeedId` / `ArcId` generator assigns sequential IDs in completion order rather than canonical index order — OR if `ScalarBernsteinSpan` Bézier clipping misses a saddle/grazing root when fat-line width collapses too aggressively without `ArithmeticBound` outward rounding.
- **Beat 2 — Critic Lenses (`architectural`, `diagnostic`, `constrained-technical`):**
  - *N1–N4 Determinism Lens:* Every `SeedId`, `TraceArc` index, and `FaceArc` ID MUST be derived strictly from deterministic canonical keys `(left_face, right_face, canonical_order_index)` assigned *after* parallel `par_iter().map().collect()` returns to the sequential reducer. No `AtomicUsize::fetch_add` ID minting inside parallel closures!
  - *A3 Completeness Lens:* Bézier clipping (`Sederberg–Nishita 1990`) contracts `[0, 1]` only using outward-rounded convex-hull envelopes (`Efremov–Havran–Seidel 2005` `ArithmeticBound` padding). If contraction ratio $< 0.2$ (multiple close roots or tangent grazing, e.g., `roots` family), immediately bisect (`Mourrain–Pavone 2009`) so close double roots are never dropped (`C9`).
  - *Diagnostic Isolation Lens (Euler $\chi = 3$):* On a closed orientable 2-manifold of $S$ disjoint spherical shells ($g=0$), $\chi = 2S$ must be **even** ($\chi = 4$ for $S=2$); $\chi = 3$ with $2$ shells implies either (a) $1$ pinch vertex joining the 2 shells ($\chi = 4 - 1 = 3$, valid if `normalized_euler_characteristic == 4` and `components == 1`!), OR (b) an irregular seam/boundary edge or a `result_survey` hole/component miscount (`pinch_vertices` not normalized). Both `nassemble.rs::result_survey` (`W5-1B`) and `identity_table.rs`/`face_arrangement.rs` (`W5-2C`) are audited together.
- **Beat 3 — Sycophancy Break / Steelman of Runner-Up (`Sequential Optimized Bézier Clipping Only — Idea 1 without Rayon`):**
  - *Strongest Case for Idea 1 alone:* Avoiding `rayon` inside `boolean/` guarantees zero multi-threaded ID-order hazards and zero thread-pool contention when `truck123d` already runs candidate pairs in parallel at `bd_bridge`.
  - *Why Idea 5 Still Wins:* Single-tree complex parts (`drivetrain_m017` `48` atoms, `T700_701D` `33` ops, `N256_disjoint_cutters` `257` atoms, `curved_quick_30`) invoke one large `R3.upgrade_contacts` call per boolean node, where `trace_total` + `arcs_to_faces` eats 53%–65% of total wall time (`#355`). With deterministic map-then-canonical-reduce `rayon` (zero shared mutable state, index-stable `Vec` slots), `N3`/`N4` bit-reproducibility is proved structurally AND single-part `R3` scales across cores. (Also guard nested `rayon` overhead using chunking or checking active rayon thread context.)
- **Beat 4 — Pre-mortem (6 months later, it failed — what happened?):**
  1. *Non-Deterministic `20x` Digest Failure:* Inside `trace_face_arcs`, a shared `SeedConformity` or `IdentityTable` mutation leaked parallel execution order into `TraceArc` numbering. *Mitigation:* Parallel phase is purely read-only over `leaves` + `surfaces` + `trace`, returning per-key `Vec`s in sorted `BTreeMap` order before sequentially mutating `IdentityTable` / `SeedConformity`.
  2. *Cone Apex Infinite Loop Moved Rather Than Solved:* Polar blow-up stalled when two coincident cones had identical apex AND tangent generatrix (degenerate $0/0$ normal). *Mitigation:* Explicit rank-0 Jacobian + identical-apex tangency discriminator (`scalar_ssi` + `float_trace`) emits a closed-form analytic generatrix / point-touch witness or bounded-depth typed `Singular` residual (`max_steps` hard cap).
  3. *Bézier Clipping Missed a `roots` Double Root:* Aggressive convex-hull clipping dropped an interval where `|G| <= ArithmeticBound` due to missing outward rounding. *Mitigation:* Pad convex hull bounds by exact `Bernstein` condition-number error `2 * (d_u + d_v) * eps * max|c_ij|` (`N1` outward rounding) and enforce bisection fallback whenever `width_reduction < 0.8`.

### Phase 4 — Synthesis (INVEST Gate & Acceptance Criteria)

| INVEST Criterion | Verdict | Rationale |
|---|---|---|
| **I — Independent** | PASS | `W5-2A` (`scalar_ssi.rs`, `carrier_ssi.rs`, `carrier_bspline.rs`), `W5-2B` (`float_trace.rs`, `float_march.rs`, `seed_float.rs`, `arrangement_snap.rs`, `trim_domain.rs`), and `W5-2C` (`face_arrangement.rs`, `identity_table.rs`, `nclassify.rs`, `curved_ssi_apex_regression.rs`) are file-disjoint. |
| **N — Negotiable** | PASS | Internal clipping degree/threshold heuristics and rayon chunk sizes can be tuned based on `titanix` profiling. |
| **V — Valuable** | PASS | Lifts `curved --quick` from `64.7% -> >90%`, cuts the #1 remaining Amdahl bottleneck (`R3.upgrade_contacts` 58%–78%), and closes cone apex hangs + cylinder Euler mismatches. |
| **E — Estimable** | PASS | Clear symbol boundaries across 3 focused packets. |
| **S — Small** | PASS | Each packet targets 3–5 files (~350–600 LOC per packet). |
| **T — Testable** | PASS | Measured directly by `curved --quick`, `cylinders --quick`, `N=5` `ProbeRecord`s (`LOOK_STAGE_TIMING=1`), and `20x` `LOOK_THREADS=1/8` determinism. |

#### Acceptance Criteria (Given–When–Then)
1. **AC-1 (`curved --quick` > 90% Pass Rate):**
   - *Given* the full `truck123d/tools/adversarial/curved.py --quick` suite (`368` cases across `thin_wall`, `junction`, `roots`, `wave`, `pierce`),
   - *When* executed against `--release` `truck123d.so` on `titanix`,
   - *Then* pass rate rises from `64.7%` (`238/368`) to **`> 90%` (`>= 332/368`)** with `0` wrong-volume answers and transform invariance across `id`, `far`, `rot`, `far_rot`.
2. **AC-2 (`R3.upgrade_contacts` Acceleration & Deterministic Rayon):**
   - *Given* the 5 paired benchmark scopes (`curved_quick_30`, `cylinders_quick_30`, `adv_30`, `N256_disjoint_cutters`, `drivetrain_m017`),
   - *When* measured with `N=5` `--release` `ProbeRecord`s (`LOOK_NO_REALIZE_CACHE=1`, `LOOK_STAGE_TIMING=1`),
   - *Then* `R3.upgrade_contacts` (`trace_total` + `arcs_to_faces`) wall time improves by **`>= 2.0x`** on `curved_quick_30` and `adv_30` (and **`>= 1.5x`** on `drivetrain_m017`) with `vol_diff == 0.00e+00`, AND `20x` `LOOK_THREADS=1/8` runs produce `unique digests == 1` (N1–N4 bit-identical).
3. **AC-3 (Coincident Cone Apex & Pole Termination):**
   - *Given* intersecting/touching cone–cone pairs sharing an apex, cone–plane pairs through an apex, and rational spline/sphere poles along intersection curves,
   - *When* `trace_operands` and `scalar_ssi` process them,
   - *Then* `100%` of cases terminate within bounded step/subdivision budget (zero hangs/timeouts), exact shared-apex intersections produce valid curves or `singular_point_touch_dropped` (not false hangs), and `curved_ssi_apex_regression.rs` passes 100%.
4. **AC-4 (Cylinder–Cylinder Euler $\chi$ & `LeafSet` Consistency):**
   - *Given* multi-shell and intersecting/tangent cylinder–cylinder booleans (including cases previously exhibiting $\chi = 3$ with `2` shells or `topo_not_invariant`),
   - *When* assembled by `face_arrangement` / `identity_table` / `nclassify` / `nassemble`,
   - *Then* every closed manifold shell has even `normalized_euler_characteristic` (`chi(X_tilde)`), `chi(X) == chi(X_tilde) - pinch_vertices` holds identically across rigid transforms, and `cylinders.py --quick` `topo_invalid` / `topo_not_invariant` failures drop to `0`.

#### Decision Log
| Option | Verdict | Rationale |
|---|---|---|
| Idea 5: Bézier-Clipping + Deterministic Rayon + Blow-up Apex + `LeafSet` Euler | **accept** | Addresses algorithmic completeness (`curved >90%`), Amdahl runtime (`R3.upgrade_contacts`), apex termination, and Euler invariants in 3 file-disjoint packets. |
| Idea 1: Bézier-Clipping alone (sequential) | **merge** | Merged as `W5-2A`; single-threaded `R3` leaves multi-core speedup on the table for complex assemblies. |
| Idea 2: Rayon alone without Bézier clipping | **merge** | Merged as `W5-2B`; parallelism alone does not fix `roots`/`wave`/`pierce` algorithmic failures (`64.7%`). |
| Idea 6: GPU compute SSI | **reject** | Violates CPU deterministic kernel architecture and adds WGPU dependency to `truck-shapeops`. |
| Idea 7: Tessellation pre-SSI | **reject** | Fails `thin_wall` `1e-6` and `pierce` `0.01` loops (violates A3). |

#### Assumptions & TBDs
| ID | Assumption / TBD | Status | Resolution / Mitigation |
|---|---|---|---|
| **ASM-1** | `R3.upgrade_contacts` (`trace_total` + `arcs_to_faces`) accounts for 53%–65% of remaining post-T2.3 wall time on multi-atom benchmarks. | Probed | Directly observed in `#355` `ProbeRecord`s (`8.833s/19.134s` on `curved_quick_30`, `12.283s/21.821s` on `adv_30`, `1.421s/2.656s` on `drivetrain_m017`). |
| **ASM-2** | `rayon = "1.11"` / `"1.12.0"` is already in workspace `Cargo.lock` (`truck-assembly`, `truck-meshalgo`, `truck123d`). | Probed | Confirmed via `Cargo.lock`; adding `rayon.workspace = true` to `truck-shapeops/Cargo.toml` introduces zero new dependencies or copyleft crates. *(Note: `W5-2B` checks `truck-shapeops/Cargo.toml` vs `Cargo.lock` — coordinate with `@coordinator` if `truck-shapeops/Cargo.toml` needs `rayon` added.)* |
| **TBD-1** | Exact breakdown of the `124` failing cases in `curved --quick` (`238/368` pass). | Open | `W5-2A`/`W5-2B` run `curved.py --quick` per-family baseline on `titanix` to verify `thin_wall`/`junction`/`roots`/`wave`/`pierce` targets before/after each packet. |

#### Pre-mortem Record
- **Failure Mode 1 (Rayon Nested Contention):** `bd_bridge` runs candidate evaluation in parallel while `trace_operands` also calls `par_iter()`, causing thread oversubscription. **Guard:** Rayon's work-stealing pool handles nested `par_iter` gracefully without spawning extra threads, and `LOOK_THREADS=1` provides deterministic single-thread fallback; benchmark both single-part (`drivetrain_m017`) and batch (`curved_quick_30`) on `titanix`.
- **Failure Mode 2 (Silent Root Omission by Convex-Hull Clipping):** Numerical under-padding of Bernstein convex hull drops a grazing root in `roots` or `wave`. **Guard:** Strict `N1` outward-rounded interval Bernstein arithmetic (`iv_add`/`iv_sub`/`iv_mul`) + condition-number epsilon pad + bisection fallback on slow contraction.
- **Failure Mode 3 (Rayon-Induced Non-Determinism in `dlog` / `witness`):** Parallel threads emit `dlog` records or mint `SeedId`s out of order. **Guard:** Zero shared mutable state inside `par_iter`; return sorted `(key, local_results)` and assign IDs / emit witnesses strictly in the sequential `BTreeMap` reduction pass.
