# LOOK Kernel — Systematic Correctness Audit (HEAD `a43a6c62`)

**Revision:** `a43a6c62cce3357c439c9668ffae6255714e2138` (`session/cover-domain` = `origin/main`, 2026-12-07)
**Method:** Static source-code audit across all five core subsystems (Incidence/Identity, R2 Tracing/Contact/Carriers/Enclosure, R3 Cover/Subdivision/Arrangement, R4 Membership/Classification, R6 Assembly/Validation/Front-End) against the 10 investigative signatures and 11 fundamental invariants (I1–I11), calibrated to LOOK's *build first, certify as coverage* directive (`docs/CSG_REALIZATION_BUILD_SPEC.md` §16) and the eight-authority program (`docs/CORRECTNESS_SWEEP_PROPOSAL.md` A1–A8).
**Companion docs:** `docs/KERNEL_CORRECTNESS_AUDIT_2026-12.md` (earlier baseline), `docs/CORRECTNESS_SWEEP_PROPOSAL.md` (A1–A8 architecture), `loop/STATE.md` (live status).

---

## 0. Delta Against `KERNEL_CORRECTNESS_AUDIT_2026-12.md`

Before cataloging live findings, the table below records what has **already landed** by `a43a6c62` vs. what remains live or partially fixed, so the sweep does not re-audit solved issues.

| Prior Item | Status at `a43a6c62` | Verification |
|---|---|---|
| **C1** (fillet/shell rewrite interning collision) | **FIXED** | `truck123d/src/realize/leaf/mod.rs:2287-2322` (`placed_revision` hashes matrix + `det_sign`); `mod.rs:1601-1625` confirms `LeafSolid` equality. |
| **C2** (`CurveGrid` drops edges >4096 cells) | **FIXED** (`6b26ef4b`) | `incidence.rs:2029, 2056-2058` adds `always` overflow list. *(Twin still live in `coincidence.rs:227`; `CurveGrid` still indexes sampled `bounds()`.)* |
| **C3** (`EdgeLists::build` merges only vs first in-band point) | **FIXED** (`31b089aa`) | `incidence.rs:1980-1994` (`band_match`). *(Greedy non-transitive merge remains.)* |
| **C4** (R4 neighbour votes ignore `also_flips`) | **FIXED** (`ce2c52bf`) | `nclassify.rs:718-726, 862-870` call `crosses(..., &also_flips)`. *(Majority voting on contradictions and Tier-2 dummy-placeholder bug remain; see F3.)* |
| **C5** (`membership.rs` ignores face holes) | **PARTIAL — LIVE** (`31b089aa`) | `UvTrim` & `Shape::Polygon` carry holes, but `Shape::Surface` clears `holes` when `hole_uvs.len() != holes.len()` (`membership.rs:191-197`; see F6). |
| **C6** (`drop_duplicate_arcs` loses `also`) | **FIXED** (`ce2c52bf`) | `arc_postpass.rs:1625-1627`. *(Sibling bug still live in `drop_coincident_runs_with:318-337`; see F8.)* |
| **C7** (DCEL edge keeps only first arc) | **FIXED** (`96d2d9ff`) | `face_arrangement.rs:3431-3444, 1229-1234` populates `also_arcs`. |
| **C8** (centroid-based inward normal) | **FIXED** (`dfb6a0ac`) | All 5 sites in `trace_reconcile.rs:2594-2615+` use `loop_uv_ccw`. |
| **C9** (`common_root` double root skips 3rd simple root) | **FIXED** | `float_trace.rs:1882-1890, 2034` (`cubic_crosses_beyond_double_root`). *(Near-inflection `1e-6` cutoff remains.)* |
| **C10** (`u128` partner mask drops leaves >=128) | **FIXED** (`687fa6b4`) | `nary.rs:2995` (`LeafSet`). |
| R6 labels all assembly errors `Disproven`; `shell_contact` skips holes; mirror scale/edge-carrier; `surface_tol` & `LOOK_*` memo keys | **FIXED** | `nassemble.rs:674-692, 1515-1527`; `mod.rs:208-226, 1774-1822`; `solid_set.rs:298-306`; `leaf/mod.rs:2228-2300`. |
| `weld_coincident_arc_points` non-transitivity; `coplanar_imprint` non-convex hosts; planar `on_own_edge` | **PARTIAL** | Union-find added (but absolute `1e-6` + unbounded chain + stale `also` live); non-convex host fixed (holes still skipped/ignored); `on_own_edge` fixed except `None` defaults to `true`. |

---

## 1. Deliverable 1 — Ranked List of Concrete Findings

Findings are ranked by **systemic blast radius and risk of silent wrong results or false certification** (distinguishing silent wrong results from honest refusals).

### F1 — Soundness bugs inside certified interval primitives (`interval.rs::krawczyk` & `isolate_roots`)
- **Location:** `vendor/truck/truck-shapeops/src/boolean/interval.rs:248-296` (`krawczyk`), `:109-222` (`isolate_roots`, `split_bernstein`).
- **Violated invariants:** I4 (soundness & completeness), I5 (evidence monotonicity).
- **Implementation:**
  ```rust
  // interval.rs:255-294
  while let Some(q) = stack.pop() {
      ...
      if strict {
          return Ok(Certified::new(KrawczykProof::Unique, certificate(budget)));
      }
      if k.iter().zip(q.iter()).any(|(kv, qv)| kv.intersection(*qv).is_empty()) { continue; }
      push_children(&q, &mut stack, &initial, budget)?;
  }
  ```
  And in `split_bernstein` (`interval.rs:214`), de Casteljau midpointing uses plain `f64` (`0.5 * *a + 0.5 * *b`), while `sign_changes` (`:190`) tests exact `c == 0.0`.
- **Implicit assumption:** Finding one Krawczyk-contracting sub-box implies no root exists in any remaining unpopped box on `stack`; plain `f64` Bernstein subdivision preserves root-count enclosure.
- **Missing justification:** `stack` still holds unverified sibling sub-boxes of `start`; `f64` rounding can eliminate a sign change near a double root.
- **Counterexample:** `f(x) = x^2 - 1` on `[-2, 2]` with `budget.subdiv >= 4`: `krawczyk` bisects to `[0.5, 1.5]`, proves contraction around `x = +1`, and returns `Certified(KrawczykProof::Unique)` without ever popping `[-2, 0]` (which holds `x = -1`). For `isolate_roots`, `p(t) = (t - 1/3)^2 - 1e-16` can round all split coefficients strictly positive, returning `Certified` zero roots.
- **Reachability:** `isolate_roots` is live in `trace_census.rs:95`. `krawczyk` is currently called with `Budget::new(0, 0, 0)` in `carrier_ssi.rs:648` (working around this bug), so **conditional** on any caller passing `subdiv > 0` — critical because `interval.rs` is the intended mathematical TCB.
- **Consequence:** **False certification** (`Certified` uniqueness / absence of roots when multiple roots exist).
- **Blast radius:** Every future consumer of `interval.rs`, `carrier_ssi.rs`, `scalar_ssi.rs`, `trace_census.rs`.
- **Correction:** In `krawczyk`, track `found: Option<[Interval; N]>` and continue draining `stack` until all remaining boxes are excluded (returning `Multiple` / `Refusal::Ambiguous` if a second contracting box is found). In `isolate_roots`, perform Bernstein subdivision in `inari::Interval` and treat zero-containing coefficients as indeterminate sign.
- **Verification:** Unit tests on `x^2 - 1` over `[-2, 2]` with `subdiv = 16`, and `(t - 1/3)^2 - 1e-16` in `interval.rs`.
- **Confidence:** **Demonstrated defect** (direct code inspection).

### F2 — Pervasive sampled predicates used to prove continuous domain propositions (R2 trace, R3 incidence, R4 membership)
- **Location:**
  - `float_trace.rs:1344-1386` (`loop_free_in_domains`: 5×5 normal grid), `:1410-1491` (`interior_seeds`: 13 `u`-lines, 3 `v`-hints), `:1273-1325` (`span_on_other`: 3 probes + `±0.25/33`), `:2469-2543` (`face_on_one_side_near`: 2×32 rings), `:3377-3412` (9-sample edge AABB), `:4553-4578` (15-sample chord interior);
  - `carrier.rs:177-206, 530-565` (9-point cylinder / 5×5 sphere recognition used to drop pairs & prune whole leaves);
  - `incidence.rs:243-261, 498-507` (`EdgeCurve::bounds` 9-sample box; `is_chord` 5-probe check poisoning `certified_box()`), `:6027-6065` (`edge_lies_on_partner`: 17 pointwise certificates feeding `drop_border_arcs`);
  - `membership.rs:464-498, 617-732` (`build_chart`: 17×17 corner/midpoint sag; `surface_ray_hits`: 1 Newton/cell, silent skip on non-convergence/singularity).
- **Violated invariants:** I4 (completeness), I5 (evidence monotonicity), I3 (stratification).
- **Implicit assumption:** Agreement or non-discovery on a fixed finite sample set implies a universal property (no closed loops, edge coincident everywhere, conservative bounding box, straightness, exact ray hit count).
- **Missing justification:** No Lipschitz/curvature/Bernstein-hull bound links the finite samples to the continuous domain.
- **Counterexamples (parameterized families):**
  - *Closed loop:* Plane `z = 0` vs NURBS patch with dome of UV radius `r < 0.08` at `(0.2, 0.2)` — misses 5×5 grid (`loop_free_in_domains == true`) and 13 `u`-lines (`interior_seeds == []`).
  - *Edge-on-partner:* `C(t) = (t, 0, 0)` vs `S(u, v) = (u, v, a * prod_{k=0..16}(u - k/16))`, or an edge crossing a face hole narrower than `1/16` — all 17 probes pass; `drop_border_arcs` deletes a real cut.
  - *Edge AABB:* 180° circular arc of radius `R = 100 mm`: 9-point sagitta is `1.92 mm >> tau_in = 0.1 mm`, permanently pruning faces that intersect the peak (`float_trace.rs:3499`).
  - *Ray parity:* Odd-symmetric wave `z(u) = A sin(2π(u - u_i)/h)` across a 1/16 chart cell has zero corner and midpoint deviation (`sag = 1e-9*scale`), culling the cell from `surface_ray_hits` and flipping parity.
- **Reachability:** **Confirmed live** across every curved Boolean in production.
- **Consequence:** **Silent wrong answer** (missing loops/cuts, inverted inside/outside, pruned leaves) with zero residual recorded.
- **Blast radius:** Entire curved Boolean pipeline (R2, R3, R4).
- **Correction:** Replace sampled boxes with `SpanIndex::enclose_subbox` / `EdgeCurve::certified_box` (after removing the `is_chord` bypass); wire existing `carrier_ssi::certify_monotone_no_loop` + `scalar_ssi::find_span_interior_seeds` + `ray_cert` into production; require interval/Bernstein range enclosure for `edge_lies_on_partner` and `span_on_other`; treat non-converged/singular Newton in `surface_ray_hits` as `None` (inconclusive ray, try another direction / escalate) rather than 0 hits.
- **Verification:** Parameterized `pierce` / `wave` families in `curved.py` (with fixed interpolant references) + unit tests for 180° arc AABB pruning, 17-sample polynomial `edge_lies_on_partner`, and odd-wave `surface_ray_hits`.
- **Confidence:** **Demonstrated defect**.

### F3 — R4 classification corruption: majority voting on contradictions, Tier-2 reading coincident dummy placeholders, and `sliver_coincident_inherited` omitting `coincident_all`
- **Location:** `vendor/truck/truck-shapeops/src/boolean/nclassify.rs:700-747` (Tier-1 vote), `:748-787` (`fill_coincident_bits`, `sliver_coincident_inherited`), `:845-890` (Tier-2 vote), `:1027-1052` (coincident siding).
- **Violated invariants:** I7 (material classification consistency), I5 (evidence monotonicity), I8 (regularized semantics).
- **Implementation:**
  1. Both vote passes assign `yes > no` whenever `yes != no`, silently resolving coboundary contradictions (`yes > 0 && no > 0`) by neighbour count.
  2. Line `752` (`fill_coincident_bits`) and line `780` (`sliver_coincident_inherited`) write dummy placeholder `Some(false)` into `labels[frag][bit]`. If `undecided > 0`, Tier-2 voting (`845-890`) reads `labels[neighbor][bit]` at line `859` **without skipping `coincident_of[neighbor]`**, injecting fake `false` votes into non-coincident neighbours.
  3. `sliver_coincident_inherited` (`758-787`) sets `labels[frag][bit] = Some(false)` but never inserts `(bit, same)` into `coincident_all[frag]` (immutable `let` at `:395`), so `:1027` takes the non-coincident branch and sets `bit = false` on both sides, failing to drop `owner > bit` duplicates or assign `below = same, above = !same`.
  4. After `direct_fallback`, 1-cell parity (`σ_j = σ_i ⊕ δ_ij`) is never re-checked, and `cross_checks` (`939-957`) only checks seeds against themselves (tautological when fallback doesn't run).
- **Counterexamples:**
  - *Majority vote:* Subdividing one neighbour of a conflicting fragment flips a `1 vs 1` tie into `2 vs 1`, changing solid classification purely by mesh refinement (violates I9).
  - *Tier-2 placeholder:* Coincident fragment `F_c` (true interior of leaf `B` is adjacent via non-crossing edge) gets dummy `labels[F_c][B] = Some(false)` at L752; undecided thin groove fragment `F_g` beside `F_c` inherits `false` at L859 during Tier-2 voting.
  - *Sliver:* Sample-less sliver on leaf 0 between two leaf-1-coplanar back-to-back fragments in `A | B`: `coincident_all` is empty, `minus=(1,0)->1, plus=(0,0)->0` keeps an internal wall sliver; on `owner > bit`, both copies survive -> non-manifold R6 refusal.
- **Reachability:** **Confirmed live** in `nary_classify` whenever `direct_fallback` or Tier-2 executes.
- **Consequence:** **Silent wrong answer** (wrong kept/dropped faces, inverted bits) or delayed R6 refusal.
- **Blast radius:** All multi-leaf Booleans with thin regions, slivers, or coincident faces.
- **Correction:** (a) Replace dummy `Some(false)` with an explicit `BitLabel::{Decided(bool), CoincidentPlaceholder}` enum so votes/propagation can never read placeholders; (b) update `coincident_all` (with inherited orientation `same`) in `sliver_coincident_inherited`; (c) permit neighbour fill ONLY when decided neighbours are **unanimous** (`yes == 0 || no == 0`); treat `yes > 0 && no > 0` as a typed coboundary fault/refusal; (d) run an independent second-point check per component + post-fallback coboundary verification.
- **Verification:** Focused unit tests in `nclassify.rs` constructing (1) a Tier-2 fragment adjacent to a coincident fragment, (2) a sample-less sliver surrounded by coincident neighbours in Union and Intersection, (3) a conflicting `3 vs 1` neighbourhood.
- **Confidence:** **Demonstrated defect**.

### F4 — Origin-distance-dependent tolerances (`scale_of`, `exact_at`, `band_at`, `same_point`) and fragmented contact/identity bands
- **Location:** `incidence.rs:32-84` (`scale_of = 1.0 + max|coord|`, `SAME_POINT = 1e-6`, `exact_at = 1e-9 * scale_of`); duplicated in `coincidence.rs:19` (absolute), `plane_overlay.rs:25, 266-286` (fixed `1e-3` bucket), `plane_consume.rs:36` (`SEED_JOIN = 1e-2`), `float_trace.rs:167` (`COINCIDENT_EDGE_GAP = 1e-6` absolute), `carrier_bspline.rs:2089` (zero pad) vs `:1895` (`tau_in = 0.1`), `carrier_spline.rs:1240, 1594` (zero pad), `trace_reconcile.rs:212-297` (absolute `1e-2`/`1e-3`/`1e-6`), `nclassify.rs:625, 648, 817` (absolute `0.1`/`1.0`/`1e-5` mm).
- **Violated invariants:** I9 (representation/rigid-motion/scale invariance), I10 (tolerance coherence), I1 (identity coherence).
- **Implicit assumption:** `1 + ||p||_∞` equals both floating-point rounding and geometric feature scale; independent absolute and scaled tolerances at adjacent stages agree on whether two entities touch or separate.
- **Counterexamples:**
  - *Translation:* A 10 mm Allen box pair with a `1e-6` mm gap translated to `|x| ≈ 3500`: `exact_at = 3.5e-6 > 1e-6` collapses distinct faces into coincident (explains the live `far`/`far_rot` ±1e-6 Allen failures in `STATE.md`).
  - *Scale:* Uniformly scaling a unit model by `1e-3` puts `1e-3` mm features inside `tau_in = 0.1 mm`, `SEED_JOIN = 1e-2 mm`, `PARTNER_REALIZATION_BOUND = 1e-2 mm`, and `TIER1 = 1.0 mm`.
  - *Zero-pad vs `exact_at`:* `carrier_bspline.rs:2089` rejects patches `1e-10 mm` apart (zero pad) as `Refuted`, while `contact.rs:137` pads by `exact_at`.
- **Reachability:** **Confirmed live** (directly observed in Allen `far`/`far_rot` failures and `curved.py` `thin_wall` rotation variance).
- **Consequence:** **Silent wrong answer** (feature collapse / volume drift) and **R3/R6 non-manifold refusals** from cross-stage band splits.
- **Blast radius:** Entire R2–R6 pipeline (~110 sites across `boolean/`).
- **Correction:** Implement A6 typed tolerances separating `ArithmeticBound` (scales with `ulp * ||p||_∞`), `ModelScaleBand` (scales with bounding-box **extent**, translation-invariant), `InputUncertainty` (`tau_in`), and `BroadPhasePad`. Migrate all ~45 `same_point` + 34 `SAME_POINT` + 16 `exact_at` sites in one classified batch, plus unify contact decisions under one R2 authority.
- **Verification:** Rigid-motion (`translate(+1e4, -2e4, 5e3)` + random rotation) and uniform-scale (`1e-3`, `1e3`) invariance suite over Allen and `curved.py`.
- **Confidence:** **Demonstrated defect**.

### F5 — Complete erasure of construction grades & error budgets across R3/R4 → R6 → R7/R8 (`AccuracyReport`) + unchecked R6 repairs
- **Location:** `nassemble.rs:694-916` (`subtolerance_vertex_merged` at `tau_in = 0.1 mm`, `t_junction_split` at `CURVED_TJ_SAG = 0.05 * L`, silent `<3`-vertex face/hole drop, missing spike removal); `nary.rs:4365-4377` (`Realized` has no grade field); `select.rs:212` (`Signatures` has no grade); `truck123d/src/realize/query.rs:554-567, 581, 646` (`max_construction_error = 0.0`, `"exact_planar"`).
- **Violated invariants:** I5 (evidence monotonicity), I1 (identity coherence), I3 (dimensional preservation), I11 (compositional closure).
- **Implementation:** R6's recovery path merges authored vertices up to `0.1 mm`, splices detour paths up to **5% of edge length** (5 mm on a 100 mm edge), and silently deletes collapsed outer/hole loops with no post-repair volume/orientation/self-intersection check — and neither R4 `FloatDecided` seeds nor R6 merges propagate into `Realized` or `AccuracyReport`, which hardcodes `max_construction_error = 0.0` and reports `"exact_planar"`.
- **Counterexample:** Any planar Boolean with an unpaired 0.08 mm step (or R4 `FloatDecided` classification): R6 collapses the step face, emits a closed shell missing the step, and `AccuracyReport` reports `grade = "exact_planar"`, `max_construction_error = 0.0`, `within_budget = true`.
- **Reachability:** **Confirmed live** (fires on `hypercar__body`, `glazing`, and 111 generator cases per `STATE.md`).
- **Consequence:** **False certification / silent wrong geometry** when R6 repairs fire or R4 falls back to `FloatDecided`. *(Note: per `STATE.md` shadow study, R6 repair is currently needed for 2 authored-near-miss rows and 47 generator cases; the immediate fix is **honest grading + post-repair sanity gates + shrinking `CURVED_TJ_SAG`**, not blind deletion before upstream snapped identity exists.)*
- **Blast radius:** Every realized solid and every accuracy/certification report exposed to callers.
- **Correction:** Add `ConstructionGrade { worst: P2Grade, max_eta: f64, residuals: Vec<Residual> }` to `Signatures` and `Realized`; propagate R3/R4 `FloatDecided` and R6 `Snapped { eta }` into `AccuracyReport`; gate R6 repair with spike cleanup, bounded sag (not 5% of arbitrary chord), and post-repair orientation/volume checks.
- **Verification:** Regression test asserting that any R4 `FloatDecided` seed or R6 `subtolerance_vertex_merged` produces `grade != "exact_planar"` and `max_construction_error >= eta`.
- **Confidence:** **Demonstrated defect**.

### F6 — Authored face holes silently discarded across R2, R3 arrangement, plane overlay, R4 membership, and `shell_rewrite`
- **Location:**
  - **R2:** `float_trace.rs:1627, 3003, 3032, 3247, 3276, 4511-4527`; `contact.rs:651, 845`; `coincidence.rs:151, 192`; `carrier_analytic.rs:1292` (all read `loop_()` only).
  - **R3:** `float_cover/arrangement_snap.rs:1662-1666, 162, 330, 1895`; `face_arrangement.rs:1919-1941` (discards `FaceTrim.holes`); `plane_overlay.rs` & `plane_consume.rs` (zero `hole_loops()` calls); `arc_postpass.rs:2346, 2362` (`coplanar_imprint` ignores guest holes, skips holed hosts).
  - **R4:** `membership.rs:191-197` (`Shape::Surface` clears `holes` when `hole_uvs.len() != holes.len()`, affecting every 4-vertex quad face with `hole_uvs: []`, which `leaf/mod.rs:2276` & `nassemble.rs:667, 1108` emit!).
  - **Shell rewrite:** `shell_rewrite.rs:873-907` (emits `holes: Vec::new()`).
- **Violated invariants:** I2 (incidence commutativity), I4 (completeness), I6 (boundary consistency), I8 (set semantics).
- **Counterexample:** A rectangular plate (4-vertex outer loop) with a square through-hole cut by a cylinder piercing the hole rim, or unioned with a coplanar plate, or re-entered from `realized_to_leaf_solid` (which sets `hole_uvs = []`). R2 misses hole-rim seeds, R3 fills the hole with solid DCEL faces, and R4 classifies interior points of the hole as `Inside`.
- **Reachability:** **Confirmed live** on any Boolean or shell rewrite involving a solid whose authored faces already have holes (e.g., materialized subtrees, extruded profiles with holes, `ResultTable` re-entry).
- **Consequence:** **Silent wrong answer** (holes filled in or unsplit) or R3/R6 non-manifold refusal.
- **Blast radius:** All multi-stage Booleans, materialized subtrees, and holed extrusions.
- **Correction:** Complete A4 (`FaceRegion` owning outer + nested holes in both 3D and UV) and migrate R2 seed enumeration, `FaceTrim` → `assemble_float_for_cover`, `plane_overlay`, `coplanar_imprint`, `membership.rs` (compute `hole_uvs` on demand or return `Inconclusive`, never `holes.clear()`), and `shell_rewrite`.
- **Verification:** Adversarial family: plate with 1 and 2 through-holes (4-vertex outer loop) cut across the hole rim, coplanarly overlaid, and re-entered as a materialized leaf.
- **Confidence:** **Demonstrated defect**.

### F7 — `solid_set::transform_realized` fails to transform `face.span_uv_domain()`, silently corrupting `PlanarFrame` carriers (and degrading `from_result_table`)
- **Location:** `truck123d/src/realize/solid_set.rs:616-628, 640-695, 732-741`; `result_table.rs:3411-3427`; `nary.rs:4422-4433`.
- **Violated invariants:** I9 (rigid-motion invariance), I2 (incidence commutativity), J (silent carrier corruption).
- **Implementation:** `transform_realized` transforms `hints[i].proj` (`solid_set.rs:643`), but copies `span_uv_domain: face.span_uv_domain()` verbatim (`:677, 693`). Downstream `classify_face_carrier` (`result_table.rs:3411`) reads `face.span_uv_domain().or(src_proj)`, so the **untransformed** `PlanarFrame { origin, e1, e2 }` overrides the transformed hint! Additionally, `from_result_table` loses netless analytic carriers (`Faceted` fallback), drops `ContactWitness`es, and misaligns `provenance` indices when `provenance: None` faces are filtered out.
- **Counterexample:** Translate by `[500, 0, 0]` or mirror across `x = 0` a `ResultTable`-backed solid containing an oblique planar face (`origin = [0,0,0], normal = (1,1,0)/√2`) via `realize_mirrored` / `realize_in_local_frame` / `find_symmetry_clones`. The rebuilt `ResultTable` attaches the old unmirrored origin/normal to the moved face, corrupting dihedral/convexity queries and downstream fillets/shells.
- **Reachability:** **Confirmed live** in `realize_mirrored`, `realize_in_local_frame`, and symmetry cloning.
- **Consequence:** **Silent wrong answer** (corrupted analytic plane carriers and downstream rewrites).
- **Blast radius:** Mirrored/symmetric members, local-frame realization, post-Boolean fillets/shells.
- **Correction:** Transform `face.span_uv_domain()` using `transform_projection` (respecting improper mirror orientation), preserve analytic carriers without requiring `rational_net()`, retain `witnesses`, and store `Option<Provenance>` indexed 1-to-1 with faces.
- **Verification:** Mirror/translate a blended solid through `transform_realized` and assert every `FaceCarrier::Plane` normal & point-plane residual equals `0` on the transformed vertices.
- **Confidence:** **Demonstrated defect**.

### F8 — Crossing-set (`also`) information loss across R3 quotients, DCEL splits, `pending_chords`, `edge_pairs`, and 2-point shared edges
- **Location:**
  - `float_cover/arrangement_snap.rs:1005-1016, 1654-1660` (`also_by_pair` keyed by pre-DCEL `(id, to_id)`, silently misses after any DCEL split, corner override, or vertex weld);
  - `float_cover/arc_postpass.rs:318-337` (`drop_coincident_runs_with` transfers only `b.partner`, drops `b.also`);
  - `float_cover/trace_reconcile.rs:4599-4633, 4755-4885` (`pending_chords` keys without partner leaf, pools offsets of different leaves into one side test, keeps first partner only; empty/noise `sides` defaults to `touching = false` crossing);
  - `float_cover/trace_reconcile.rs:4909-4915, 5711-5716` (`edge_pairs`/`edge_traces` keep single host leaf);
  - `float_cover/trace_reconcile.rs:4312-4338` (`shared_edge_stations` skipped for 2-point straight edges `canonical.len() == 2` or `span <= 1e-6`).
- **Violated invariants:** I7 (crossing transitions), I1 (identity), I9 (operand-order invariance), I11 (compositional closure).
- **Counterexamples:**
  - Three coplanar leaves 1, 2, 3 cutting host leaf 0: `drop_coincident_runs_with` merges 2 into 3 then 3 into 1, dropping leaf 2 from `also`.
  - A third arc crossing a merged coplanar segment `(A, B)` splits it into `(A, X)` and `(X, B)` in the DCEL; `also_by_pair.get` misses both -> R4 drops the second leaf's bit flip.
  - Leaves B (above) and C (below) both touch host face A along the same edge without crossing: `pending_chords` pools `[+d, -d]` -> falsely emits a crossing chord for B.
- **Reachability:** **Confirmed live** in default R3 hot path.
- **Consequence:** **Silent wrong answer** (missing/bogus bit flips in R4) or R4 parity / R6 non-manifold refusal.
- **Blast radius:** All 3+-leaf Booleans with coplanar overlaps, shared edges, or multi-surface intersections.
- **Correction:** Complete A1 — replace `partner: Option<usize>` + `also` side channel with a single `LeafSet` carried structurally on every arc segment, DCEL half-edge (inheriting on every split!), `edge_pairs`, and `pending_chords` (keyed per partner leaf, with explicit noise floor and `Inconclusive` on `<2` sides).
- **Verification:** 3-coplanar-slab cut with an orthogonal cross-cut splitting the shared arc; two touching opposite-side wedges sharing an edge on a host face; 2-point straight shared-edge cube pair.
- **Confidence:** **Demonstrated defect**.

### F9 — `membership::coincident` ignores `interact::leaves_interact`, dropping faces in `realize_members_shared`
- **Location:** `vendor/truck/truck-shapeops/src/boolean/membership.rs:1440-1443, 1507-1510`; `nclassify.rs:238, 395-405, 1044-1047`; `truck123d/src/realize/mod.rs:1389-1460`.
- **Violated invariants:** I7 (classification consistency), I8 (set semantics), I11 (compositional closure).
- **Implementation:** In `realize_members_shared`, non-interacting leaves (separate assembly members) are excluded from R2/R3 and pre-labeled `Some(false)` at `nclassify.rs:238`. Yet `membership::coincident` and `co_surface_coincident` do NOT guard on `leaves_interact(owner, other)` (unlike `on_other_surface` at `membership.rs:1176`), so a coplanar face of member B (`leaf 1`) gets marked coincident with member A (`leaf 0`), and `0 < 1` at `nclassify.rs:1044` drops leaf 1's face from member B!
- **Counterexample:** Member A = box `[0,10]^3` (`leaf 0`), Member B = box `[2,4]×[2,4]×[0,5]` (`leaf 1`), realized together in `realize_members_shared`. Leaf 1's `z = 0` face is dropped (open shell -> refusal / slow standalone fallback, or silent wrong footprint).
- **Reachability:** **Confirmed live** in multi-member assemblies with coplanar mating faces.
- **Consequence:** **Open-shell refusal** or **silent wrong geometry**.
- **Correction:** Pass/check `interact::leaves_interact(owner, other)` inside `membership::coincident` and `co_surface_coincident` (matching `on_other_surface`).
- **Verification:** Two-member `realize_members_shared` test with coplanar touching faces of different sizes (`leaf 1` smaller than `leaf 0`).
- **Confidence:** **Demonstrated defect**.

### F10 — `shell_rewrite::shell_result_table` degrades curved analytic faces to planar polygons, drops holes, and leaves `StarNotEmbedded` dead code
- **Location:** `vendor/truck/truck-shapeops/src/boolean/shell_rewrite.rs:80-84, 560-586, 614-724, 873-915`.
- **Violated invariants:** J (representation degradation), I6 (boundary/homology consistency), I5 (evidence monotonicity).
- **Implementation:** Computes exact analytic offset carriers (`Cylinder`/`Sphere`/`Cone`/`Torus`, `:583-584`), then throws them away at `:873-907` and emits `build_planar_net` + `CarrierClass::Line` + `holes: Vec::new()`. `ShellRefusal::StarNotEmbedded` (`:81`) is never returned anywhere (`find_star_projection` only increments a counter on source normals, `:614-621`), non-local collision tests only outer-loop triangle fans at face centroids (`:669-724`), and `homology_passes` is never called (`:911-915`).
- **Reachability:** **Confirmed live** via `TreeNode::ShellRewrite` (`Local` / `Auto`).
- **Consequence:** **Silent wrong answer** (faceted shells on curved solids, missing holes, unrejected self-intersecting offsets).
- **Correction:** Preserve offset `RationalNet`s & analytic carriers (or honestly refuse `NotBuilt` on curved faces until offset nets are emitted), carry hole loops, wire `StarNotEmbedded` on offset stars, and call `homology_passes`.
- **Verification:** Shell a cylinder and a holed box; assert curved carriers survive (or honest `NotBuilt`) and holes are preserved; shell a thin box past half-thickness and assert refusal.
- **Confidence:** **Demonstrated defect**.

### F11 — Multiple competing rename/identity authorities with cross-authority desync, unguarded chain drift, and broken seam placement
- **Location:**
  - `incidence.rs:3625-3631` (`EdgeLists::add_renames` uses `.or_insert` — first wins over `seed_vertex_renames` AFTER `at_vertex` already dropped the seed from edge lists — and omits `self.origins`, bypassing the transitive drift bound at `:3589`);
  - `identity_table.rs:451-493` (`seed_vertex_renames`: `_ => true` treats BOTH `Decision::Unresolved` and `None` as "on", discards `in_trim`, and logs `"certified: true"`);
  - `incidence.rs:5027-5110` (Table Rule A: ungraded full-`band` rename to corner using leaf's member coordinate instead of vertex-class coordinate);
  - `incidence.rs:5294-5399` (Table Rule C: applies fresh IDs by `(ordinal, last)`, corrupting split arc pieces and reversed partner copies, and ignores `lists.add_point` returning `false`);
  - `incidence.rs:1243-1288, 360-365` (`place_uv` calls `EdgeCurve::uv_on` which always returns the first `Side` — teleporting points across periodic seams — snaps within full `band` to corner UV, and aborts on first corner side without checking adjacent side);
  - `incidence.rs:9-11, 184, 228, 1137-1147` (`EdgeCurve::agreement()` has zero callers; E1-disagreeing edges still emit `Evidence::Certified`).
- **Violated invariants:** I1 (identity coherence), I2 (incidence commutativity), I5 (evidence monotonicity).
- **Reachability:** **Confirmed live** in `IdentityTable::build` and `trace_reconcile.rs:6272-6362`.
- **Consequence:** **Silent feature collapse / chart-spanning corrupt arcs / false certification** and **R3/R6 refusals** (directly implicated in `curved.py` `junction` and `thin_wall` failures).
- **Correction:** Consolidate into a single monotonic identity table (A5): resolve `seed_vertex_renames` before `EdgeLists::build` (never `.or_insert` silently), always record `origins`, treat `Unresolved`/`None` as non-certifying, pass class coordinates to Rule A (or delete Rule A in favor of A5), key Rule C by arc-endpoint identity rather than `(ordinal, last)`, index `uv_on` by `(face, side_index)`, and enforce E1 `agreement` inside `certified_on`.
- **Verification:** Periodic cylinder seam placement test; split-arc Rule C test; `Unresolved` budget-0 `seed_vertex_renames` test; multi-hop `add_renames` drift test.
- **Confidence:** **Demonstrated defect**.

### F12 — Subtle algorithmic bugs in R3 subdivision, DCEL vertex lookup, `plane_overlay` bucketing, and `insert_named_on_edge`
- **Locations & concrete defects:**
  1. `float_cover/arc_postpass.rs:599, 648-669` (`insert_named_on_edge`): `let n = models.len()` is frozen before inserting points, so `(1..n).find(...)` silently drops tail named seeds whenever `>= 2` seeds land on one curved chord.
  2. `float_cover/subdivision.rs:57, 99, 170-178` (`subdivision::close`): obligations are sorted by `t` descending, and line `171` only re-enqueues `later > current`, missing chained obligations whose child has `t_child > t_parent`; `replaces` branch caps search at window 8 and ignores `obligation.t`.
  3. `float_cover/arc_postpass.rs:1853-1868` (`insert_arc_t_junctions_with`): discards `hit.origin` and emits `Obligation { curve: None, .. }`, subdividing unrelated curves sharing the same endpoints `(from, to)`.
  4. `face_arrangement.rs:3753, 4344` vs `3702, 3884`: `canonical_points` deduplicates in **L∞** (`|dx|, |dy| <= 1e-12`), while `VertexGrid2D::find` searches in **Euclidean** `d^2 <= 1e-24` — points at `(0.9e-12, 0.9e-12)` are dropped then return `None`, short-circuiting DCEL segments.
  5. `plane_overlay.rs:264-295` (`collect_plane_groups`): buckets planes by `(offset * 1e3).round()` without checking adjacent buckets — coplanar faces at `z = 0.00049999999` and `z = 0.00050000001` never group!
  6. `face_arrangement.rs:3559-3564`: promotes tiny clockwise holes (`area < 0, |area| <= 1e-12 * domain_area`) to `bounded = true` instead of attaching them as holes.
- **Violated invariants:** I1, I2, I6, I9.
- **Reachability:** **Confirmed live** on default paths.
- **Consequence:** **Silent topology corruption** (items 3, 4, 6) and **spurious R3/R6 refusals** (items 1, 2, 5).
- **Correction:** Use `edge_uv.len()` in `insert_named_on_edge`; use a proper worklist in `subdivision::close` and pass `curve: hit.origin`; align `VertexGrid2D::find` to the same norm as `canonical_points`; check `±1` neighbour buckets (or sort-and-sweep) in `collect_plane_groups`; never promote negative-area cycles to `bounded = true`.
- **Verification:** Dedicated 15-line unit tests for each of the 6 defects (each has a trivial closed-form reproducer).
- **Confidence:** **Demonstrated defect**.

### F13 — 4-surface concurrency & proximity welding in R3 (`weld_triple_points_with`, `weld_coincident_arc_points`, `seed_identities_with`)
- **Location:** `float_cover/arc_postpass.rs:3146-3322` (`weld_coincident_arc_points`: absolute `1e-6`, unbounded transitive chain, stale `also`), `:3372-3709` (`weld_triple_points_with`: requires `group.len() == 3`, unprojected chord-mean fallback up to `tau_in = 0.1 mm`, assumes identical arc index direction); `float_cover/trace_reconcile.rs:1140-1246` (`seed_identities_with`: `tau_in = 0.1 mm` edge/face merges, `LOOK_CANNOT_LINK` off by default).
- **Violated invariants:** I1 (identity equivalence & bounded diameter), I9 (permutation invariance), I (regular-case assumption of <=3 surfaces at a junction).
- **Counterexample:** Four planes/cylinders meeting at one point (`curved.py` `junction/k3.union.split0/d0/rev` — already failing in `STATE.md`!): the 4 triples `{A,B,C}, {A,B,D}, {A,C,D}, {B,C,D}` mint 4 distinct `TRIPLE_POINT_BASE` ids, inserting 2 ids at ~P into each of the 6 shared arcs in order-dependent sequence.
- **Reachability:** **Confirmed live** (`curved.py` `junction` reproduces it today).
- **Consequence:** Order-dependent **R6 non-manifold refusal** or micro-sliver distortion.
- **Correction:** Generalize triple-point clustering to k-surface concurrency (k >= 3) solved jointly or unified via diameter-bounded A5 classes before subdivision; enable `cannot`-link by default; replace `ARC_POINT_WELD_GAP = 1e-6` with diameter-bounded A6 scale band and update `also` on renames.
- **Verification:** `curved.py` `junction` family across tree permutations.
- **Confidence:** **Demonstrated defect**.

### F14 — Aggressive heuristic suppression of branches, edges, and short features (Signature D)
- **Location:**
  - `incidence.rs:5986-6016` (`run_is_edge`: `SAMPLE_SAG = 1e-3` mm absolute allows 2-point crescent cuts to be dropped as border arcs);
  - `float_cover/arc_postpass.rs:41, 281-291, 2728, 2745` (`COPLANAR_RUN_RATIO = 5e-2` applied to entire run chord — up to 5 mm on a 100 mm chord!);
  - `float_cover/trace_reconcile.rs:1585-1634, 2054-2070, 3809-3969` (`interior_retrace` uses `left.min(right) <= 5e-2` — one chart agreeing drops the arc; `truncate_unmatched_at_seeds` snaps within 5% of segment);
  - `float_cover/trace_reconcile.rs:1942-1978, 6003-6031` (`collapse_stub_marches` collapses `<= 1e-6` UV marches to point contacts);
  - `float_trace.rs:4983-4999` (`on_border` treats `u == v` as chart border on all charts), `:5092-5095, 5453-5484` (`deferred_starts` pardons failed starts within `tau_in` of *any* arc endpoint on either face), `:5107-5118` (`border_graze_dropped`);
  - `sliver_cell.rs:24-32, 117-123` (`RETRACE_TAIL_SPAN = 1e-2` UV = 30 mm on a 3 m face, plus raw `SeedId` vs `class_of` mismatch).
- **Violated invariants:** I3 (dimensional preservation), I4 (completeness), I10 (tolerance coherence).
- **Reachability:** **Confirmed live** across R2 and R3.
- **Consequence:** **Silent wrong answer** (real narrow cuts/branches dropped as retraces/point-contacts/border-runs) or R6 refusal.
- **Correction:** Remove `u == v` from `on_border`; scope `deferred_starts` to same-pair arcs within `exact_at`; require *both* charts (`left.max(right)`) and scale-relative/exact tolerances for retrace & coplanar run merge; fix `sliver_cell` class comparison and model-space scaling.
- **Verification:** Thin-wall & narrow-crescent adversarial family + interior `u == v` saddle test.
- **Confidence:** **Demonstrated defect**.

### F15 — Unchecked `face_bbox` corner hull treated as certified enclosure + unprojected curved R4 samples
- **Location:** `nary.rs:1396-1442, 558-575` (`face_bbox` corner hull for netless curved faces; `control_net_enclosure` does not check `w > 0`; `enclosure_notes()` has 0 production callers); `nclassify.rs:291-298, 1535-1554` (mints `certified = true` from `face_bbox`); `roi.rs:91-269` (prunes via `face_bbox`); `nclassify.rs:536-542, 612-664, 804-836` & `seed_float.rs:116-119, 179` (unprojected polygon samples on curved fragments).
- **Violated invariants:** I4, I5, I7.
- **Reachability:** **Confirmed live** for netless curved faces and all R4 reseed/fallback paths on curved fragments.
- **Consequence:** **Silent wrong answer** (wrongly pruned leaves, false "certified" outside seed, chord-sag point classifying on wrong side of a curved shell).
- **Correction:** Check `enclosure_notes()` (never certify or prune when enclosure is uncertified) and check `w > 0` in `control_net_enclosure`; route all R4 curved-fragment queries (reseed, Tier-1, Tier-2, `on_boundary_seed`) through `on_surface_sample` and treat `None` as `Inconclusive` rather than falling back to unprojected chords.
- **Verification:** Curved shell wall thinner than chord sag forced through Tier-1/Tier-2 fallback; 180° netless arc face tested against `choose_seed` and `roi::compute`.
- **Confidence:** **Demonstrated defect**.

### F16 — Silent evidence escalation on failures across R2, R3, R4, and R6 (`Option`/`bool` swallowing errors)
- **Locations:**
  - `float_trace.rs:3026, 3344, 3870, 4174, 4477`: surface build failure increments a counter and skips pair without marking `bad_faces` -> `upgrade_contacts` (`contact.rs:471-493`) restores the face as uncut `RegularLeaf`!
  - `carrier_analytic.rs:1314-1458` (`planar_faces_miss`): skips `line_near_polygon` whenever `crossed` is non-empty, silently refuting L-shaped faces that cross in one span and run collinearly along a second span.
  - `carrier_bspline.rs:474-509, 727-779` & `carrier_spline.rs:1239-1282`: `RationalPatch::enclose` drops `w <= 0` weights with 1-ULP pad; `overlapping_uv_domain` skips `all_weights_positive()` -> false `loop_free_pass`.
  - `face_arrangement.rs:1160-1340` & `arrangement_snap.rs:2011`: partial DCEL cell lift failures record no residual; `r3_conserve::uncovered_faces` checks face presence, not partition completeness; rejected rebuild (`arrangement_snap.rs:1085`) returns raw cell with provisional DCEL ids.
  - `membership.rs:512-539, 913, 1007`: `nearest_uv_lazy` falls back to coarse 1/16 grid corner; `on_surface`/`on_leaf` treat `None` faces as absent.
  - `result_table.rs:5262-5273` (`table_refusal`) & `mod.rs:1131, 1198`: escalate lookup/infrastructure failures to `Backing::Disproven, AssemblyNonManifold`.
- **Violated invariants:** I5 (evidence monotonicity), I4 (completeness), I11.
- **Reachability:** **Confirmed live**.
- **Consequence:** **Silent wrong answers** (uncut faces, missing cells, false `Refuted`) and **misleading `Disproven` refusals**.
- **Correction:** Every failure above must either emit a typed `Residual` / mark `bad_faces` / return `Inconclusive`, never silently drop or escalate to `Disproven`.
- **Confidence:** **Demonstrated defect**.

### F17 — Pervasive `[0, 1]^2` parameter-domain hardcoding on multi-span / non-unit NURBS
- **Locations:** 20+ live sites across `float_trace.rs` (`640, 675, 1090, 4594, 4983, 5313, 6462`), `float_march.rs` (`840, 1176`), `scalar_ssi.rs` (`1237`), `contact.rs` (`729-792`), `carrier.rs` (`538-558`), `carrier_bspline.rs` (`1213` — `seam_span_patches` is `#[allow(dead_code)]`), `trace_reconcile.rs` (`1113, 1494, 5685, 5946, 6038, 6080`), `arc_postpass.rs` (`2312`), `arrangement_snap.rs` (`1665, 1771`), `membership.rs` (`405, 472, 492, 522, 669`), `nassemble.rs` (`1043, 1093`).
- **Violated invariants:** I9 (reparameterization invariance), I2 (incidence commutativity).
- **Counterexample:** Reparameterize any NURBS face from `[0, 1]^2` to `[0, 2]^2` or `[-1, 1]^2` (permitted by `RationalNet::valid_knots`). Interior curves near `u = 1` snap falsely to boundary; `build_chart` samples only `[0, 1]^2` (missing 75% of the face); `degenerate_chart_nudge` pushes `u = 0` outside `[-1, 0]`.
- **Reachability:** **Confirmed** for any non-unit knot domain (e.g., STEP-imported or multi-span NURBS).
- **Consequence:** **Silent wrong answer** or R3 refusal.
- **Correction:** Thread `UvDomain` (`surface.domain()`) through every single site and add a debug assert / test that linearly reparameterizing any face's knots by `[a, b]` produces identical results.
- **Confidence:** **Demonstrated defect**.

### F18 — `ResultTable::replace_faces` (`collapse_vanishing_faces`) asymmetric weld & unclipped-net fallback in `classify_face_carrier`
- **Location:** `result_table.rs:866-890, 5024-5141` (`collapse_vanishing_faces` welds `new_faces` only, never updating surviving `self.faces`, drops secondary `<3`-vertex faces silently, stores no `Snapped` grade); `result_table.rs:3482-3486` (on `recover_face_net == None`, stores unclipped source `net.clone()`, which `exact_volume_and_area:1224-1231` silently integrates over the whole untrimmed source face if vertex counts match).
- **Violated invariants:** I1, I6, I5, I8.
- **Reachability:** **Confirmed live** in `blend_rewrite.rs`, `blend_curved.rs`, and trimmed curved `ResultTable` builds.
- **Consequence:** **Refusal** (surviving face vertex desync) or **silent wrong volume/geometry**.
- **Correction:** Apply the weld map across ALL `assembled_specs` (with spike cleanup + grade recording); never fall back to an unclipped source net when `recover_face_net` fails (degrade honestly to un-netted / `Inconclusive` exact volume).
- **Confidence:** **Demonstrated defect**.

### F19 — Production pipeline bypasses all R1–R8 stage postcondition checkers (`checks.rs`, `cert_check.rs`, R7/R8)
- **Location:** `truck123d/src/realize/mod.rs:1644-1646` (`stage()` hardcodes `ClaimVerdict::Proven(())`), `:1372-1378` (R7/R8 outputs discarded); `checks.rs:341-423, 569-608` (bitrotted — `check_signatures` rejects valid intersecting faces; `realized_homology_passes` runs whole-shell instead of per-component); `cert_check.rs:431` (0 production callers); `observe/facts.rs:312-368` (polyhedron flux packaged as zero-width "certified interval"); `observe/mesh.rs:89-110` (counts `n - 2` without triangulating, claims `watertight = true`).
- **Violated invariants:** I11 (compositional closure), I5 (evidence monotonicity).
- **Consequence:** Stage contracts are nominal only; defects introduced in R2/R3/R4 propagate undetected to R6.
- **Correction:** Fix `checks::check_signatures` (use `crosses` coboundary check) and `realized_homology_passes` (per-component); wire cheap O(N) postconditions into debug builds and invariance tests immediately, and replace the no-op `Proven(())` label with actual verification state.
- **Confidence:** **Demonstrated defect**.

### F20 — `leaf/fillet.rs::rounded_box` silent faceting & `build` vs `contains` contradiction
- **Location:** `truck123d/src/csg/normalize.rs:418, 497-517`; `truck123d/src/realize/leaf/fillet.rs:54-83, 100-155`.
- **Violated invariants:** J (silent faceting), I11 (`build` vs `contains` inconsistency).
- **Implementation:** `TreeNode::Fillet` on a `Box` with 12 edges (including 12 duplicate entries, because `recipe_of_part` discards edge coordinates) falls through to `rounded_box`, emitting a 32×16 faceted UV-sphere polyhedron. Worse, when `edges.is_empty()` on a `Box`, `build` returns the **unfilleted box** while `contains` returns **`rounded_contains`** (the rounded box).
- **Reachability:** **Confirmed live**.
- **Consequence:** **Silent wrong answer** (wrong edges/faceted volume, `eval` vs `build` disagreement).
- **Correction:** Deduplicate/validate edges in `recipe_of_part`, align `fillet::contains` with `fillet::build` on empty edges, and route 12-edge box fillets through exact `BlendRewrite` or refuse `NotBuilt` instead of emitting a faceted UV-sphere silently.
- **Confidence:** **Demonstrated defect**.

### F21 — Unbracketed Newton root finding & `ROOT_TAU_TOL` parameter-space dedup in R2 (`float_trace.rs`, `float_march.rs`)
- **Location:** `float_trace.rs:837-888, 979-1083, 1255-1262` (33-sample scan, unbracketed Newton accepted at `<= tau_in = 0.1 mm`, `ROOT_TAU_TOL = 1e-7` parameter dedup); `float_march.rs:962-993, 1572-1575` (Newton accepted at `<= tau_in`, no branch separation check); `float_trace.rs:5627-5758` (`match_exit_seed` snaps within `tau_in`).
- **Violated invariants:** I4 (soundness & completeness), I1 (root identity), I10.
- **Counterexample:** On a 1000 mm edge, `ROOT_TAU_TOL = 1e-7` is `1e-4 mm`, collapsing both crossings of a `5e-5 mm` thin wall (`curved.py` `thin_wall`!) into one root and breaking face boundary parity.
- **Reachability:** **Confirmed live**.
- **Consequence:** **Silent wrong answer** or R3/R6 parity refusal.
- **Correction:** Deduplicate roots by model-space distance against translation-invariant `exact_at` (with sign-change/bracket check so opposite-crossing pairs never merge); treat `residual <= tau_in` as a candidate requiring `exact_at` / interval verification rather than an accepted root.
- **Confidence:** **Demonstrated defect**.

### F22 — Periodic seam & pole defects across R2, R3, R4, and R6 re-entry
- **Locations:** `float_trace.rs:991, 1042` (raw periodic midpoint `(uv0+uv1)/2`); `float_march.rs:1095-1100` (`clip_step` linear lerp without `unwrap_delta`); `scalar_ssi.rs:1075-1395` (no periodic wrap); `carrier_analytic.rs:1038-1063` (`RevFace` wraps `> π` spans backward); `incidence.rs:360-365` (`uv_on` ignores seam side); `seam_quotient.rs:263-302, 736-760` (`needs_uv_attach` skips CDT + `1e-4*scale` 3D lookup); `nassemble.rs:1016-1043` (`realized_to_leaf_solid` `1e-4*scale` UV lookup + `[0,1]` clamp).
- **Violated invariants:** I2 (incidence commutativity), I9 (chart/seam invariance).
- **Consequence:** **Silent UV teleportation / corrupt triangulation** or R6 refusal on revolved/cylindrical/spherical faces crossing seams.
- **Confidence:** **Demonstrated defect**.

---

## 2. Deliverable 2 — Cross-File Inventory of Recurring Flawed Assumptions

| Priority Signature | Live Site Count (Verified at `a43a6c62`) | Representative Sites | Dominant Consequence |
|---|---:|---|---|
| **1. Proximity → Identity** | **~110 band sites** (`same_point`: 45 code, `SAME_POINT`: 34, `exact_at`: 16, `band_at`: 3, `band_between`: 6, `same_point_cell`: 6) + 8 ad-hoc constants | `incidence.rs:32-84, 5049`; `arc_postpass.rs:3146`; `trace_reconcile.rs:212-297, 1140-1246`; `plane_consume.rs:36`; `nassemble.rs:701, 797`; `seam_quotient.rs:742` | Origin-dependent feature collapse, non-transitive chains, cross-stage band splits |
| **2. Sampling → Continuous Assertion** | **14 distinct detectors** | `float_trace.rs:1273, 1344, 1410, 2469, 3377, 4553, 5264`; `incidence.rs:243, 498, 856, 1124, 1549, 2853, 6027`; `membership.rs:464, 617`; `carrier.rs:177, 530`; `carrier_spline.rs:2037`; `nclassify.rs:1067` | Missed closed loops, deleted cuts, false leaf pruning, flipped ray parity |
| **3. Heuristic / Failure → Certified Decision** | **16 escalation sites** | `interval.rs:284, 214`; `identity_table.rs:451`; `incidence.rs:228, 3270, 5798`; `float_trace.rs:4477`; `membership.rs:195, 522, 697`; `nclassify.rs:291, 734, 859`; `query.rs:581, 646`; `result_table.rs:5262` | False `Certified`/`"exact_planar"` claims, silent drops, wrong `Disproven` refusals |
| **4. Small Extent → Lower Dimension** | **11 suppression sites** | `incidence.rs:5986, 4723, 5236`; `arc_postpass.rs:41, 281, 2728`; `trace_reconcile.rs:1612, 1942, 2054, 4327, 6003`; `float_trace.rs:4983, 5107, 5453`; `sliver_cell.rs:24-32`; `nassemble.rs:889` | Thin walls/slivers collapsed to borders or deleted |
| **5. Independent Geometric Authorities** | **9 duplicated domains** (see §3) | 6 rename authorities, 6 UV placement authorities, 3 `SAME_POINT` defs + 2 local `same_point` fns, 3 membership oracles, 2 coincident tie-breaks, split `partner`+`also` | Stage A and Stage B contradict while both continue |
| **6. Local Validity → Global Completeness** | **12 structural gaps** | `interval.rs:284`; `face_arrangement.rs:1274, 3559`; `r3_conserve.rs:17`; `nclassify.rs:265, 939, 1499`; `arc_postpass.rs:3419`; `subdivision.rs:171`; `plane_overlay.rs:266`; `shell_rewrite.rs:614, 911` | Partial cell drops, 4-surface splitting, unverified single anchors, bucket splits |
| **7. Regular-Case Leftovers (`[0,1]^2` & outer-loop-only holes)** | **20+ `[0,1]^2` sites**, **15+ hole-blind sites** | `float_trace.rs`, `float_march.rs`, `scalar_ssi.rs`, `arrangement_snap.rs`, `plane_overlay.rs`, `membership.rs`, `shell_rewrite.rs` | Breaks non-unit NURBS & holed authored faces |

---

## 3. Deliverable 3 — Map of Geometric & Topological Decision Authorities

| Decision Question | Intended Single Owner | Current Competing Authorities at `a43a6c62` | Observed Contradictions |
|---|---|---|---|
| **Point / vertex identity & renaming** | **A5** (`IdentityTable`) | 1. `authored_vertex_classes_with` (`identity_table.rs:597`)<br>2. `seed_vertex_renames` (`identity_table.rs:418`)<br>3. `EdgeLists::build` (`incidence.rs:3527`)<br>4. Table Rule A (`incidence.rs:5027`) & Rule C (`:5294`)<br>5. `join_arc_ends_to_lists` (`incidence.rs:5410`)<br>6. `weld_triple_points_with` / `weld_coincident_arc_points` / `unify_coincident_shared_points` (`arc_postpass.rs`, `trace_reconcile.rs`)<br>7. `plane_consume::SEED_JOIN` (`plane_consume.rs:394`)<br>8. R6 `subtolerance_vertex_merged` (`nassemble.rs:721`)<br>9. `collapse_vanishing_faces` (`result_table.rs:5066`) | Authority 3 silently overrides 2 via `.or_insert` after 2 already dropped seeds from edges; Rule A uses member coords vs class coords; R6 merges at `0.1 mm` ungraded; `collapse_vanishing_faces` welds new faces without updating surviving faces. |
| **Surface / face contact & coincidence** | **R2 Contact + A4** | 1. `contact.rs` broadphase (`exact_at`)<br>2. `carrier_analytic.rs::planar_faces_miss` (`exact_at` + `1e-9*size`)<br>3. `carrier_bspline.rs:2089` (zero pad) vs `:1895` (`tau_in`)<br>4. `carrier_spline.rs:1240,1594` (zero pad)<br>5. `carrier.rs` (`1e-9*ext` cyl vs `1e-5*ext` sphere)<br>6. `plane_overlay.rs:266` (`1e-3` fixed bucket)<br>7. `membership::coincident` (`1e-6*ext`, ignores `leaves_interact`)<br>8. `seed_float::on_boundary_inside` (opposite tie-break!) | Zero-pad refutes faces `1e-10` apart; `plane_overlay` splits across `0.0005` mm; `membership::coincident` drops faces in `realize_members_shared`; `on_boundary_inside` keeps highest leaf while `nclassify` keeps lowest. |
| **Crossing transition `δ(e) ∈ F₂ⁿ`** | **A1** (`LeafSet`) | 1. `partner: Option<usize>` + `also: Vec` on arcs/segments<br>2. `also_by_pair` keyed by pre-DCEL ids (`arrangement_snap.rs:1005`)<br>3. `edge_pairs` / `edge_traces` single host leaf (`trace_reconcile.rs:4909, 5711`)<br>4. `pending_chords` (`trace_reconcile.rs:4599`)<br>5. `nclassify.rs:437` (inline) vs `crosses()` (`:1358`) vs `classify_census` (`:2230`) | `also` lost on DCEL split, corner override, and `drop_coincident_runs_with`; `edge_pairs` drops 2nd host leaf; `pending_chords` mixes partner leaves; `classify_census` ignores flips. |
| **Face trimmed domain & holes** | **A4** (`FaceRegion`) | 1. `FaceTrim` (`trim_domain.rs:888`, has holes)<br>2. `arrangement_snap.rs:1662` (drops holes)<br>3. `float_trace.rs` / `contact.rs` / `carrier_analytic.rs` (`loop_()` only)<br>4. `plane_overlay.rs` / `plane_consume.rs` (no holes)<br>5. `membership.rs::UvTrim` (drops holes if `hole_uvs` missing) | Same face treated as holed in one stage and solid in the next. |
| **UV chart placement** | **A4/A5** (chart-lifted) | 1. `place_uv` (`incidence.rs:1243`, wrong seam side via `uv_on`)<br>2. `place_on_edge` (`incidence.rs:6126`)<br>3. `seed_uv::owned_uv_table` (`seed_uv.rs:103`, first-wins)<br>4. `unify_face_placements` (`trace_reconcile.rs:6389`)<br>5. `seam_quotient::recover_group_uvs` (`1e-4*scale`)<br>6. `realized_to_leaf_solid` (`nassemble.rs:1016`, `1e-4*scale`, `[0,1]` clamp) | Seam teleportation, `[0,1]` clamping on non-unit nets, first-wins silent conflict drops. |
| **Point-in-solid membership** | **R4 Membership** (backed by `ray_cert` + `SpanIndex`) | 1. `membership::point_in_leaf` (`build_chart` + `surface_ray_hits`)<br>2. `nclassify::leaf_membership` (`:1686`, legacy outer-loop fan, used by `classify_census`)<br>3. `leaf::contains` (`fillet.rs:83` contradicts `build`!)<br>4. `ray_cert.rs` (certified, **0 production callers**) | Production, census oracle, and leaf `contains` disagree on curved/holed/filleted solids. |
| **Shared-curve subdivision** | **A8** (`subdivision.rs`) | 1. `subdivision::close` (misses `t_child > t_parent`, `curve: None`)<br>2. `EdgeLists::build` + `split_own_faces`<br>3. `insert_named_on_edge` (stale `n`)<br>4. R6 `t_junction_split` (`5%` chord DFS) | Independent splitters diverge across copies of one curve, pushing splits down to R6. |
| **Tolerance / scale band** | **A6** (typed bands) | 3 copies of `SAME_POINT`, 2 local `same_point` fns, `exact_at` (origin-dependent), `tau_in` (`0.1` mm abs), `COINCIDENT_EDGE_GAP` (`1e-6` abs), `SEED_JOIN` (`1e-2` abs), `SAMPLE_SAG` (`1e-3` abs), `TIER2` (`1e-5` floor) | Scale- and translation-dependent dead zones between stages. |
| **Validity & grade reporting** | **A7 + `Realized`** | `checks.rs` (0 prod callers, bitrotted), `cert_check.rs` (0 prod callers), `stage()` (hardcoded `Proven`), `AccuracyReport` (`max_construction_error = 0.0`), `dlog`/`witness` (observational only) | `FloatDecided` and `Snapped` constructions reported as `"exact_planar"` / `Proven`. |

---

## 4. Deliverable 4 — Missing or Unenforced Stage Invariants (Compositional Closure $P_i \implies P_{i+1}$)

| Stage Boundary $R_i : X_i \to X_{i+1}$ | Postcondition $P_{i+1}$ Required by Consumer | Why It Is Currently Violated at `a43a6c62` |
|---|---|---|
| **R0 → R1** (normalize → leaves) | `leaf::build` and `leaf::contains` denote the same point set; `LeafIdentity` preserves placement/mirror/scale; `ResultTable` transform preserves analytic carriers. | `fillet.rs` `build` vs `contains` disagree on empty edges (F20); `transform_realized` fails to transform `span_uv_domain` and drops netless carriers/witnesses (F7). |
| **R1 → R2** (leaves → trace/contact) | `face_bbox` is a conservative enclosure of every face; every face builds a surface or records a residual; all hole edges are in seed enumeration. | `face_bbox` uses corner hulls on netless curved faces (F15); surface build failure silently drops starts (F16); holes ignored in seed enumeration (F6); 9-sample edge AABB misses curved arcs (F2). |
| **R2 → R3** (trace → cover/arrangement) | Every intersection component (including interior loops and tangencies) is represented or accounted for as a `Residual`; contact band matches R3 identity band. | `loop_free_in_domains` / `interior_seeds` miss small loops with 0 residual (F2); multi-span / staggered tangencies fall back to singular march; `deferred_starts` & `on_border(u==v)` drop failures silently (F14). |
| **R3 → R4** (arrangement → classify) | Fragments tile each face's **trimmed** domain $D$ (outer minus holes) with disjoint interiors; every 1-cell carries its complete `LeafSet` $\delta(e)$ preserved through DCEL splits; vertex identity is an equivalence relation with bounded diameter and unique canonical coords; $\partial \delta = 0$ on cycles. | Holes dropped in `arrangement_snap`/`plane_overlay` (F6); partial cell lift failures record no residual (F16); `also` lost on DCEL split & `drop_coincident_runs_with` (F8); `insert_named_on_edge` stale `n` & `subdivision::close` drop vertices (F12); `canonical_points` L∞ vs Euclidean lookup drops vertices (F12). |
| **R4 → R6** (classify → assemble) | Two-sided signatures satisfy $\sigma_j = \sigma_i \oplus \delta_{ij}$ across all shared 1-cells; every component anchor is verified; coincident faces agree symmetrically on tie-break; `Realized` carries worst grade and `max_eta`. | Majority voting masks contradictions; Tier-2 reads coincident `Some(false)` placeholders; `sliver_coincident_inherited` omits `coincident_all` (F3); `coincident` ignores `leaves_interact` (F9); `on_boundary_inside` contradicts `nclassify` tie-break; `Signatures` drops grades (F5). |
| **R6 → R7/R8 / R1 re-entry** | Assembled boundary is closed, oriented, per-component homologically valid, accurately graded, and re-enters R1 without losing UV domains, holes, or analytic carriers. | R6 repairs ungraded/unchecked & reported as `0.0` error / `"exact_planar"` (F5); R7/R8 stages on composed pipeline are hollow no-ops (F19); `realized_to_leaf_solid` clamps UVs to `[0,1]^2` via `1e-4*scale` lookup and drops `hole_uvs` (F6, F22); `shell_rewrite` degrades curved carriers and skips homology (F10). |

---

## 5. Deliverable 5 — Systemic Corrections & Mathematical TCB Consolidation Matrix

A major discovery of this audit is that **LOOK already contains most of the certified mathematical machinery needed to eliminate Signatures 1, 2, 3, and 6** (`interval.rs`, `enclosure.rs`, `carrier_spline.rs::SpanIndex::enclose_subbox`, `carrier_ssi.rs`, `scalar_ssi.rs`, `ray_cert.rs`) — **but almost none of it is wired into production**, and `interval.rs` has two small soundness bugs blocking TCB trust.

| Rank | Consolidation / Systemic Fix | Findings Resolved | Code Sites Affected | Independent Assumptions Eliminated | Est. Prod LOC Delta | Correctness Impact | Perf Impact | Migration Effort |
|---:|---|---|---:|---:|---:|---|---|---|
| **1** | **Targeted Bugfix Wave (zero architectural risk):** Fix `interval.rs` (`krawczyk` drain stack, `isolate_roots` interval split), `nclassify.rs` (`BitLabel` enum + `sliver_coincident_inherited` + unanimous-only vote), `membership::coincident` (`leaves_interact`), `solid_set.rs` (`transform_realized` `span_uv_domain`), `arc_postpass.rs` (`insert_named_on_edge` `n`), `subdivision.rs` (worklist + `curve: hit.origin`), `face_arrangement.rs` (L∞/L2 norm match + tiny-hole guard), `plane_overlay.rs` (±1 bucket check), `float_trace.rs` (remove `u==v` from `on_border`). | F1, F3, F7, F9, F12, part of F14 | ~18 sites | 12 | ~+120 / -60 (+60) | **Critical** (eliminates confirmed silent wrong answers & TCB bugs) | Negligible | **Low** (1–2 days) |
| **2** | **A6 Typed, Translation-Invariant Tolerance & Contact Authority:** Replace `scale_of = 1 + max|x|` with `ModelScale(extent)` + `ArithmeticBound(ulp * max|x|)`; classify and migrate the ~95 `same_point`/`SAME_POINT`/`exact_at` sites; unify R2 contact band (`contact.rs`, `carrier_bspline.rs:2089`, `carrier_spline.rs:1240`, `float_trace.rs:167`, `plane_overlay.rs`, `trace_reconcile.rs:212`). | F4, part of F13, F21 | ~110 sites | 9 | ~+200 / -350 (-150) | **Critical** (fixes Allen `far`/`far_rot`, scale invariance, cross-stage contact splits) | Neutral / slightly faster (fewer retries) | **Medium** (3–4 days) |
| **3** | **A1 Structural `LeafSet` Crossing Transitions:** Replace `partner: Option<usize>` + `also` side channel + `also_by_pair` + single-leaf `edge_pairs`/`pending_chords` with one `LeafSet` carried through DCEL splits; add noise floor & per-partner keying to `pending_chords`. | F8 | ~35 sites | 6 | ~+180 / -320 (-140) | **Critical** (eliminates silent R4 bit loss on 3+-leaf & coplanar cuts) | Neutral | **Medium** (2–3 days) |
| **4** | **Continuous-Domain Enclosure TCB (Wire Existing Certified Machinery):** Fix `EdgeCurve::is_chord` + `agreement`, replace sampled `EdgeCurve::bounds` & 9-sample `EdgeGeom.bbox` with `certified_box` / `SpanIndex::enclose_subbox`; wire `carrier_ssi::certify_monotone_no_loop`, `scalar_ssi::find_span_interior_seeds`, and `ray_cert` into `float_trace.rs` and `membership.rs`; treat non-convergent Newton in `surface_ray_hits` as `None`. | F2, F15, F21 | ~22 sites | 11 | ~+350 / -650 (-300) | **Critical** (eliminates sampled loop/cut/ray misses; shrinks TCB) | Faster on analytic/disjoint pairs; benchmark curved hot paths | **Medium–High** (4–6 days) |
| **5** | **Grade Monotonicity & Executable Stage Postconditions (A7 + I11):** Add `ConstructionGrade` (`worst`, `max_eta`, `residuals`) to `Signatures` and `Realized`; propagate R3/R4 `FloatDecided` and R6 `Snapped { eta }` into `AccuracyReport`; tighten R6 `CURVED_TJ_SAG` + post-repair sanity checks; fix `checks::check_signatures` & `realized_homology_passes`; fix `table_refusal` `Disproven` escalation; mark `bad_faces` on surface-build failure. | F5, F16, F19 | ~28 sites | 8 | ~+220 / -140 (+80) | **Very High** (eliminates false `"exact_planar"` / `Proven` / `Disproven` claims) | Negligible | **Medium** (2–3 days) |
| **6** | **A5 Single Identity & k-Surface Concurrency Authority:** Run `seed_vertex_renames` before `EdgeLists::build` (fixing `Unresolved`/`None` -> `false`, recording `origins`); eliminate Rule A's member-coord ungraded snap; key Rule C by endpoint identity; fix `place_uv` seam side index; generalize `weld_triple_points_with` to k >= 3 concurrent surfaces; enable `cannot`-link; fix `collapse_vanishing_faces` to weld surviving faces. | F11, F13, F18, part of F22 | ~25 sites | 8 | ~+250 / -400 (-150) | **Very High** (targets `curved.py` `junction`, `thin_wall`, periodic seams) | Neutral | **Medium–High** (4–5 days) |
| **7** | **A4 Trimmed Face Domain (`FaceRegion`) + `UvDomain` Everywhere:** Preserve `FaceTrim.holes` through `arrangement_snap`, `float_trace`, `plane_overlay`, `coplanar_imprint`, `membership.rs` (compute missing `hole_uvs` on demand), and `shell_rewrite`; purge the 20+ `[0,1]^2` hardcoded sites; fix `shell_rewrite` curved offsets & `leaf/fillet.rs` `rounded_box`/`contains`. | F6, F10, F17, F20, part of F22 | ~45 sites | 7 | ~+400 / -280 (+120) | **High** (closes holed-face, multi-span NURBS, shell, and fillet soundness gaps) | Negligible | **High** (5–7 days) |

**Net TCB effect:** Consolidations 1–6 together are projected to be **net negative production LOC (~−500 LOC)** while eliminating ~54 independent mathematical assumptions and retiring redundant sampled detectors and ad-hoc identity passes.

---

## 6. Deliverable 6 — Minimal Adversarial Regression Test Suite

Each family below is parameterized (so moving a fixed threshold merely relocates the failure) and targets an entire defect class.

| # | Adversarial Family | Parameters | Defect Classes Tested | Expected Mathematical Oracle |
|---|---|---|---|---|
| **T1** | **Rigid-motion & uniform-scale invariance** (over Allen + `curved.py`) | `T ∈ {id, translate(1e4, -2e4, 5e3), far_rot}`, `s ∈ {1e-3, 1, 1e3}` | F4 (`exact_at` origin dependence, `tau_in` / `SEED_JOIN` / `TIER1` absolute bands), F7 (`transform_realized` `span_uv_domain`) | Volume scales by $s^3$, face/edge counts invariant, `FaceCarrier::Plane` residual $= 0$ on transformed vertices. |
| **T2** | **Localized feature / closed interior loop (`pierce` & `wave`, fixed refs)** | Dome/wave UV width $w \in \{0.04, 0.08, 0.15\}$ placed at off-grid centers `(0.2, 0.2)` and `(0.125, 0.5)`; odd-symmetric wave inside 1/16 chart cell | F2 (`loop_free_in_domains`, `interior_seeds`, `build_chart` / `surface_ray_hits`, 9-sample edge AABB on 180° arc, 17-sample `edge_lies_on_partner`) | Exact interpolant volume / signed loop count; never silently returns uncut solid. |
| **T3** | **Thin wall & shallow crescent (`thin_wall` + sliver)** | Thickness $\varepsilon \in \{10^{-2}, 10^{-4}, 10^{-6}\} \cdot L$, chord sag $h \in \{10^{-4}, 5\cdot 10^{-4}\} \cdot L$ | F14 (`run_is_edge` `SAMPLE_SAG`, `COPLANAR_RUN_RATIO = 5e-2`, `collapse_stub_marches`), F21 (`ROOT_TAU_TOL`), F3 (`sliver_coincident_inherited`), F5 (R6 grade monotonicity) | Exact thin-wall volume or honest `Snapped { eta >= eps }` / `Inconclusive` refusal; never `"exact_planar"` with collapsed wall. |
| **T4** | **k-surface concurrency & 3-way coplanar split (`junction` + triple-slab)** | $k \in \{3, 4, 5\}$ surfaces meeting at $P$, tree permutations + operand reversals; 3 coplanar slabs cut by a 4th orthogonal slab + shared-member coplanar touch | F13 (`weld_triple_points_with` $k=4$), F8 (`also` across DCEL split & `drop_coincident_runs_with`, `pending_chords`, `edge_pairs`), F9 (`realize_members_shared` `leaves_interact`), F3 (Tier-2 coincident placeholder vote) | Identical solid and volume across all permutations; zero coboundary conflicts. |
| **T5** | **Holed authored face & non-unit NURBS reparameterization** | 4-vertex plate with 1 & 2 holes (with and without `hole_uvs`), cut through hole rim, coplanarly overlaid, re-entered via `realized_to_leaf_solid`; NURBS knots remapped `[0,1] -> [-1, 3]` | F6 (hole drops across R2/R3/R4/`shell_rewrite`), F17 (`[0,1]^2` leftovers), F22 (periodic cylinder seam crossings) | Exact holed volume; knot remapping produces bit-identical / tol-identical solid. |
| **T6** | **TCB primitive & micro-algorithmic adversarial unit tests** | (a) `krawczyk` on $x^2 - 1$ over `[-2, 2]`, `subdiv=16`; (b) `isolate_roots` on $(t - 1/3)^2 - 10^{-16}$; (c) `insert_named_on_edge` with 3 seeds; (d) `subdivision::close` with $t_{\text{child}} > t_{\text{parent}}$; (e) `canonical_points` at `(0.9e-12, 0.9e-12)`; (f) `plane_overlay` at $z = 0.0005 \pm 10^{-11}$; (g) `fillet::build` vs `contains` on empty edges. | F1, F12, F20 | Exact pass on each isolated primitive. |

---

## 7. Deliverable 7 — Invariants Enforceable by Types, Assertions, Runtime Certificates & Formal Proofs

| Mechanism | Concrete Invariants to Enforce | Where / Why It Eliminates Whole Defect Classes |
|---|---|---|
| **Rust Type System (compile-time, zero cost)** | 1. **Typed tolerances (A6):** `struct ArithmeticBound(f64)`, `struct ModelBand(f64)`, `struct InputTol(f64)`, `struct BroadPhasePad(f64)` with explicit checked conversions.<br>2. **Single `LeafSet` crossing field (A1):** delete `partner: Option<usize>` + `also` side channel.<br>3. **`BitLabel::{Decided(bool), CoincidentPlaceholder}`** in `nclassify.rs` (makes Tier-2 reading placeholders unrepresentable).<br>4. **`GradeLedger` on `Signatures` and `Realized`:** constructors for `FloatDecided` / `Snapped` require passing a grade record; `AccuracyReport` reads `realized.grade()` instead of `0.0`.<br>5. **`SideRef { face, side_idx }` on `EdgeCurve::uv_on`** (makes periodic-seam wrong-side lookup impossible).<br>6. **3-valued `Outcome` on special-case rules** (`Resolved`, `Partial { resolved, residual }`, `Unsupported`) instead of `Option` falling back to unsafe generic paths. | Eliminates F3 (placeholder leak), F4 (tolerance unit mixing), F5 (grade erasure), F8 (`also` drops), F11 (seam side ambiguity), F16 (`Option` swallowing). |
| **Cheap Runtime Assertions & Stage Postconditions (`debug_assert!` + `dlog` `check.*`)** | 1. **A1 Coboundary check:** spanning-forest XOR verification $\bigoplus_{e \in C} \delta(e) = 0$ on every R4 cycle; `yes > 0 && no > 0` in neighbour fill is a hard fault.<br>2. **A5 Bounded-diameter & origin check:** every `renames` key MUST have an `origins` entry; `dist(origin, rep) <= band`; vertex class diameter `<= band`.<br>3. **A8 Restriction consistency:** `check.arc_copies_disagree == 0` after `subdivision::close`.<br>4. **A4 R3 coverage:** sum of lifted fragment areas (minus holes) equals face trim area within tol; partial DCEL lift failure emits a `FloatResidual`.<br>5. **R6 Repair post-check:** after `subtolerance_vertex_merged` / `t_junction_split`, verify no spikes, `eta <= max_eta`, positive signed volume, and per-component `homology_passes`.<br>6. **`transform_realized` carrier check:** every `PlanarFrame` origin/normal satisfies $|n \cdot (v - o)| \le \text{exact}$ on transformed vertices. | Catches F3, F5, F7, F11, F12, F16, F19 immediately at the stage that breaks them instead of letting corruption reach R6 or emit silent wrong output. |
| **Runtime Certificates (`Certified<T>` / `inari` / Bernstein)** | 1. **Domain exclusion & loop-freedom (`carrier_ssi` + `SpanIndex::enclose_subbox`):** replace 5×5 normal grids & 9-sample edge AABBs with outward-rounded interval/normal-cone proofs; record `Residual` when budget exhausts.<br>2. **Root isolation & uniqueness (`interval::krawczyk` + interval `isolate_roots`):** certify simple roots & branch separation.<br>3. **Ray-surface crossing (`ray_cert`):** certify ray intersections on Plane/Cylinder/Sphere/Cone; return `Inconclusive` on grazing/unconverged NURBS solves.<br>4. **Seam quotient CDT + Euler + homology (`seam_quotient.rs`):** extend the existing certified transaction to `needs_uv_attach` too. | Replaces heuristic sampling (F1, F2, F15) while remaining compatible with *build first, certify as coverage* (uncertified sub-domains proceed graded `FloatDecided` with recorded residuals rather than silently claiming `Certified`). |
| **Formal / Mechanized Proof Obligations (small TCB core)** | Restrict formal proof effort strictly to the tiny TCB kernel (~500–800 LOC):<br>1. `interval::krawczyk` full-stack uniqueness theorem & interval de Casteljau root-count invariance.<br>2. `boolfn.rs` regularization & `select.rs` transition law $f(\sigma^-) \neq f(\sigma^+)$ with coincident face tie-breaking symmetry.<br>3. `LeafSet` coboundary invariance under DCEL edge subdivision and quotient merges.<br>4. A6 tolerance composition laws (`ArithmeticBound` + `ModelBand` invariance under rigid transforms). | Maximizes correctness-per-proof-hour by proving the tiny mathematical TCB rather than thousands of lines of procedural B-rep plumbing. |
