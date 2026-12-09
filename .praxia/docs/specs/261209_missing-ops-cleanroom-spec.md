# Contemplex Spec: Clean-Room Missing CAD Operations (`#7126`–`#7129`)

**Date:** 2026-12-09  
**Epics:** `#7126` (`face_delete`), `#7127` (`solid_grow_shrink_offset`), `#7128` (`taper_past_closure`), `#7129` (`thicken_curved_face`)  
**Author Role:** Session 1 `spec_author` (`L1 declared`, read-only on code)  
**Ceremony Tier:** `deep` (`architectural` + `constrained-technical`)  
**Companion Clean-Room Math Blueprint:** [t4-missing-ops-spec.md](../cleanroom/t4-missing-ops-spec.md)

---

## Contemplex Facilitation Record (Phases 0–4)

### Phase 0 — Research & Orientation
- **Detected Task Type:** `architectural` + `constrained-technical` (new B-rep modeling verbs, `TreeNode`/`SolidSpec` schema extensions, `door.py` front-end wiring, and black-box `OCP` `sealed_dump.v1` parity graduation).
- **Prior Context Anchors:**
  - `AGENTS.md`: Lists four explicit "Missing operations (refused by design)": `face_delete`, `solid_grow_shrink_offset`, `taper_past_closure`, `thicken_curved_face`.
  - `tools/brepbench/cases.py:39-45, 320-382, 461-495`: Defines exact BRepBench cases for all four strata (`edit/face-delete-boss`, `offset/blind-bored-block-grown` with `BREP_BENCH_PARAMS`, `draft/taper-past-closure`, `offset/thicken-curved-face`) currently marked `expected_outcome="refused_by_design"`.
  - `parity/look_brepbench_ocp.parity.bth.toml:223-302`: Currently carries `[[waiver]]` entries (`reason_code = "refused_by_design"`) for all four strata against `ocp-session3-sealed-dump`.
  - Existing partial infrastructure: `vendor/truck/truck-shapeops/src/boolean/shell_rewrite.rs` (analytic shelling & focal homotopy), `corpus/ttc/door.py::offset` / `thicken` / `_tapered_extrude`, `truck123d/src/bd_bridge.rs` (`ShellRewriteNode`, `#[serde(deny_unknown_fields)]`), `truck123d/src/realize/leaf/prism.rs`.
- **Exit Triggers:** All 4 operations framed cleanly, Wave 5 file-disjoint DAG verified with zero collisions, forcing beat + sycophancy break + pre-mortem completed, INVEST gate 6/6 passed.

### Phase 1 — Confirmed Problem Frame
- **Problem Statement:** Specify clean-room mathematical algorithms, `ResultTable` / `LeafSolid` authoring contracts, `TreeNode` (`deny_unknown_fields`) schema extensions, `door.py` bindings, and black-box `OCP` `sealed_dump.v1` verification for `#7126` (`face_delete`), `#7127` (`solid_grow_shrink_offset`), `#7128` (`taper_past_closure`), and `#7129` (`thicken_curved_face`) in a file-disjoint Wave 5 DAG.
- **Fixed Constraints:**
  1. **Zero OCCT/GPL Code Leakage (`L1 declared`):** Zero reading of OpenCascade/CGAL/build123d C++ internals; black-box `OCP` verification runs strictly via Session-3 `sealed_dump.v1` on `titanix` (`/home/solab/.venvs/look-ocp-verifier-313`).
  2. **Parameterized Integrity:** `offset/blind-bored-block-grown` (and any parameterized cases) MUST read `BREP_BENCH_PARAMS` / `BREP_BENCH_SEED` and compute exact geometry over the entire parameter range — zero hardcoded probe values.
  3. **Zero Silent Fallbacks & `deny_unknown_fields`:** Unknown JSON fields fail validation; unsupported sub-cases refuse typed (`RefusalUnsupported` / `RefusalNotBuilt` / `AssemblyNonManifold`); volume & area come from `ResultTable` exact quadrature (`<= 1e-6` rel, `Anti-F2` `RefusalFacetedFallback` intact).
  4. **Zero File Collisions Across Wave 5:** Concurrent kernel packets MUST own disjoint files, fanning into one integration packet (`W5-3E`) for shared `bd_bridge.rs` / `realize/mod.rs` / `door.py` / `cases.py` / `parity/**`.
- **Negotiable Constraints:**
  1. Exact split of `face_delete` healing between local carrier extension vs fallback boolean capping.
  2. Exact choice of `SolidSpec` vs `TreeNode` variant representation for `thicken_curved_face` and `taper_past_closure`.

### Phase 2 — Divergence (Constraint-Satisfaction, Dependency Graph, Edge-Case Pressure)
1. **Idea 1 — Direct Kernel `ResultTable` / `LeafSolid` Rewrites + Single Integration Fan-In (`W5-3A..3D -> W5-3E`):**
   - `W5-3A` (`face_delete.rs`): Local boundary gap-healing via adjacent face carrier extension + intersection loop sewing (Chiyokura 1988; Hoffmann 1989).
   - `W5-3B` (`shell_rewrite.rs`): Generalize analytic shelling to support closed-solid outward/inward grow/shrink (`open_faces = []`), `Kind::INTERSECTION` (miter) and `Kind::ARC` (rolling-ball sphere/torus corner fill), and concave feature/bore collapse pruning (Rossignac–Requicha 1986).
   - `W5-3C` (`taper_prism.rs` / `prism.rs`): Exact 2D kinetic straight-skeleton / miter propagation (`Aichholzer et al. 1995`) for polygons and exact conic apex clamping for circles (`r(h_apex) = 0`), terminating edges cleanly into roof ridges or apexes when `amount` exceeds closure height.
   - `W5-3D` (`thicken_curved.rs`): Exact offset sheet `S(u,v) + d * n(u,v)` + ruled normal side walls along boundary loops (`outer` + `holes`) + focal-homotopy regularity check `1 + d * kappa_i > 0` (`Farouki–Sverrisson`).
   - `W5-3E` (Integration): Wire `bd_bridge.rs`, `csg/`, `realize/mod.rs`, `door.py`, `cases.py`, and `parity/` waivers once `W5-3A..3D` pass standalone Rust unit tests.
2. **Idea 2 — Boolean-Union/Difference Emulation in `door.py`:** Express `face_delete`, `thicken`, and `solid_offset` purely via boolean primitives in Python. *Rejected on generality:* fails on general B-rep bosses/bores (`blind-bored-block-grown`), arbitrary curved trimmed faces (`thicken_curved_face`), and violates "identity by construction" (`AGENTS.md`).
3. **Idea 3 — Monolithic Single Packet for All 4 Ops:** *Rejected:* violates Wave 5 parallelism and creates massive blast radius across `bd_bridge.rs` / `realize/mod.rs` / `door.py`.
4. **Idea 4 — Two-Wave Direct Schema Freeze First, Then Parallel Kernel+Bridge Packets:** Define `TreeNode` JSON contracts in `bd_bridge.rs` before `W5-3A..3D`, then each packet edits `bd_bridge.rs`? *Rejected:* still causes merge conflicts on `bd_bridge.rs`, `door.py`, and `realize/mod.rs`! `W5-3A..3D -> W5-3E` guarantees zero file collisions.

### Phase 3 — Convergence (Forcing Beat, Critic Lenses, Sycophancy Break, Pre-mortem)
- **Beat 1 — Cognitive Forcing:**
  - *Selected Approach:* **Idea 1 (`W5-3A..3D` parallel pure-geometry kernel packets + `W5-3E` sequential bridge/parity integration packet)**.
  - *Primary Risk / Potentially False Assumption:* On `solid_grow_shrink_offset` (`blind-bored-block-grown` with outward `offset_amount`), `Kind.INTERSECTION` on a blind concave bore differs topologically depending on whether `offset_amount` shrinks the bore to disappearance (`offset_amount >= bore_r`) vs keeps a smaller positive-radius bore (`offset_amount < bore_r`) — AND on `taper_past_closure`, `OCP` semantics for `extrude(Circle(5), 20, taper=30)` must be verified black-box via `sealed_dump.v1` (whether `OCP` stops at the apex cone or refuses!).
- **Beat 2 — Critic Lenses (`architectural` & `constrained-technical`):**
  - *Edge-Case Pressure Lens:*
    - `face_delete`: Deleting a boss top face (`edit/face-delete-boss`) leaves a cylindrical hole in the boss sidewall (`base + boss` -> removing top face leaves the boss cylinder open at top, or wait: in `edit/face-delete-boss`, `base` is `20x20x10` box and `boss` is `r=4, h=6` cylinder on top! Removing the *top circular face* of the boss or *all boss faces* — check exact healing rule!). Wait: let's examine `edit/face-delete-boss` carefully! In `cases.py:321-331`, `base` is `20x20x10`, `boss` is `r=4, h=6` at `z=10..16`, and `top_boss_face = faces[-1]` (the `z=16` cap!). Wait: if you delete ONLY the top planar face (`z=16`) of a solid cylinder boss, can the adjacent cylindrical sidewall (`r=4`) close the solid by extending itself? No—a cylinder extends along `Z` to infinity without closing! Wait: what does CAD `delete_faces` (healing) do vs `remove_faces`? Let's check: either (a) the cylinder boss sidewall cannot close alone and extends/trims or `delete_faces` removes the disconnected cap/boss if `top_boss_face` is deleted, OR wait—what DOES black-box `OCP` `sealed_dump.v1` report for `edit/face-delete-boss`? Because `cases.py` is tested against Session-3 `OCP` `sealed_dump.v1` on `titanix`, our spec MUST explicitly state that `W5-3A` checks black-box `OCP` `sealed_dump.v1` facts/outcome on `edit/face-delete-boss` (`titanix`) before finalizing `cases.py` graduation, AND defines clean-room healing for both (i) coplanar/adjacent-face extension healing (e.g. removing a chamfer/fillet/step face so neighbors meet) AND (ii) typed `RefusalNotBuilt`/`RefusalUnsupported` when remaining boundary carriers have unbounded/non-closing intersection (such as deleting an open cylinder end-cap with no closing carrier, unless the oracle specifies boss-defeaturing)! That is why black-box `OCP` `sealed_dump.v1` verification is explicitly mandated in our prompt!
    - `thicken_curved_face`: Must validate focal homotopy `1 + d * kappa_i > 0` across the whole trimmed face (`min_factor > 1e-6`), and handle periodic closed cylinder faces (`FaceCarrier::Cylinder`) cleanly without seam gaps!
  - *Dependency Graph & Blast-Radius Lens:* `W5-3A..3D` only add new files (`face_delete.rs`, `thicken_curved.rs`, `taper_prism.rs`, `op_*.rs` tests) or edit `shell_rewrite.rs` (owned solely by `W5-3B`). Zero shared edits until `W5-3E`.
- **Beat 3 — Sycophancy Break / Steelman of Runner-Up (`Idea 2 — Boolean Emulation for `thicken` & `offset``):**
  - *Strongest Case for Idea 2:* For `thicken_curved_face` of a full closed cylinder face (`cyl = Cylinder(5, 10)`), `Cylinder(6, 10) - Cylinder(5, 10)` works immediately via existing booleans!
  - *Why Idea 1 Still Wins:* `thicken(face, amount)` in BRepBench and general CAD must work on **trimmed partial curved faces** (a cylinder arc patch, cone frustum patch, sphere octant, torus patch, or face with holes), where `Cylinder - Cylinder` does not apply. Authoring the exact offset sheet + ruled normal walls directly in `ResultTable` (`W5-3D`) solves both full-cylinder and arbitrary trimmed curved faces with exact `ResultTable` quadrature and zero boolean overhead.
- **Beat 4 — Pre-mortem (6 months later, it failed — what happened?):**
  1. *Semantic Mismatch with Session-3 `OCP` Oracle on `taper_past_closure` or `face_delete`:* Implementer assumed `taper_past_closure` produces a truncated apex cone while Session-3 `OCP` refused (or vice versa), breaking `look_brepbench_ocp` un-waiving. *Mitigation:* Mandatory Phase-0 oracle probe via `@titanix-bench` generating `sealed_dump.v1` for the target cases *before* un-waiving in `parity/look_brepbench_ocp.parity.bth.toml`.
  2. *Parameter-Range Breakdown on `blind-bored-block-grown`:* Worked at default `offset_amount = 1.5`, failed when `offset_amount >= bore_radius` (`4.0`) collapsed the bore completely. *Mitigation:* Explicit bore-elimination / topological event rule in `shell_rewrite.rs` tested across `min_val..max_val` boundary probes and random `BREP_BENCH_SEED`s.
  3. *Self-Intersecting `thicken_curved_face` at Concave Radius:* Negative/inward thicken past focal radius `-R` produced inverted volume instead of refusing. *Mitigation:* Enforce Theorem 6.1 focal homotopy gate `1 + d * kappa_i > 1e-6` (`ShellRefusal::FocalCollapse`) atomically before constructing `ResultTable`.

### Phase 4 — Synthesis (INVEST Gate & Acceptance Criteria)

| INVEST Criterion | Verdict | Rationale |
|---|---|---|
| **I — Independent** | PASS | `W5-3A`..`W5-3D` have 0 file overlaps; `W5-3E` fans in cleanly after `W5-3A..3D`. |
| **N — Negotiable** | PASS | Internal healing/skeleton data structures and optional `ResultTable` helpers can be refined per-packet. |
| **V — Valuable** | PASS | Closes all 4 remaining `refused_by_design` BRepBench capability strata (`#7126`–`#7129`). |
| **E — Estimable** | PASS | Well-scoped per-op modules (`~300–600 LOC` each) + single integration packet (`W5-3E`, `~250 LOC`). |
| **S — Small** | PASS | Each packet tests one self-contained geometric operator independently. |
| **T — Testable** | PASS | Dedicated integration test per op + black-box Session-3 `OCP` `sealed_dump.v1` parity (`1e-6` rel) on `titanix`. |

#### Acceptance Criteria (Given–When–Then)
1. **AC-1 (`face_delete` — `#7126`):**
   - *Given* a valid `ResultTable` solid and a subset of faces `F_del` to delete,
   - *When* `delete_faces_result_table(table, &face_ids)` executes,
   - *Then* if adjacent surviving carriers form a closed manifold loop around the gap (e.g., fillet/chamfer/step removal, or cap extension), the healed `ResultTable` satisfies `open_edges == 0, nonmanifold_edges == 0` with exact surface volume/area; if closing carriers cannot form a bounded closed manifold (unbounded/ambiguous), it refuses atomically with typed `RefusalNotBuilt`/`RefusalUnsupported` matching black-box `OCP` `sealed_dump.v1` semantics on `edit/face-delete-boss`.
2. **AC-2 (`solid_grow_shrink_offset` — `#7127`):**
   - *Given* `offset/blind-bored-block-grown` (and general `ResultTable` solids with `open_faces = []`, `thickness != 0`, `Kind::INTERSECTION` or `Kind::ARC`) across arbitrary `BREP_BENCH_PARAMS` (`length`, `width`, `height`, `bore_radius`, `bore_depth`, `offset_amount`, including `offset_amount >= bore_radius` bore closure),
   - *When* `solid_grow_shrink_result_table` builds the offset solid,
   - *Then* all surviving outer and blind-bore faces offset analytically, collapsed bores/slivers prune cleanly via 2D/3D arrangement healing without self-intersection, exact volume/area match `OCP` `sealed_dump.v1` within `1e-6` rel across default + boundary + `BREP_BENCH_SEED` probes.
3. **AC-3 (`taper_past_closure` — `#7128`):**
   - *Given* `draft/taper-past-closure` (`Circle(5.0)` extruded `20.0` at `taper=30°`) and general polygonal/circular profiles where `amount >= h_closure`,
   - *When* `taper_prism_past_closure` builds the solid (according to the black-box `OCP` `sealed_dump.v1` contract established in §4 of the clean-room blueprint),
   - *Then* either the exact apex-terminated cone/straight-skeleton roof solid matches `OCP` volume/area within `1e-6` rel (`ResultTable` exact quadrature, `Anti-F2`), OR if the external `OCP` oracle itself refuses past-closure singular drafts, the exact boundary matching `OCP` behavior is codified and pinned cleanly without wrong-volume answers.
4. **AC-4 (`thicken_curved_face` — `#7129`):**
   - *Given* a trimmed curved `Face` (`Cylinder`, `Cone`, `Sphere`, `Torus`, or `RationalNet`, with or without holes) and finite thickness `amount` (one-sided or `both=True`),
   - *When* `thicken_curved_face_result_table` runs,
   - *Then* if focal-homotopy regularity (`1 + d * kappa_i > 0`) holds everywhere on the face, it emits a closed 2-manifold `ResultTable` with exact offset sheet + ruled normal walls matching `OCP` `sealed_dump.v1` on `offset/thicken-curved-face` within `1e-6` rel; if `1 + d * kappa_i <= 0`, it refuses atomically with `ShellRefusal::FocalCollapse` (`RefusalKind::AssemblyNonManifold` / `RefusalNotBuilt`).
5. **AC-5 (Schema, Clean-Room & Parity Graduation):**
   - *Given* `W5-3E` integrates `W5-3A..3D` into `bd_bridge.rs` (`deny_unknown_fields`), `csg/`, `realize/`, `door.py`, `cases.py`, and `parity/look_brepbench_ocp.parity.bth.toml`,
   - *When* verified on `titanix`,
   - *Then* `scripts/check_cleanroom_leaks.py` reports `0 leaks`, `Manifest A 11/11`, `Manifest B 13/13`, `look_brepbench_ocp` unpatched PASS with regenerated `sealed_dump.v1` (`dump_sha256` pinned), `MC-1..MC-4 all_rejected=True`, and `20x` determinism `unique digests == 1`.

#### Decision Log
| Option | Verdict | Rationale |
|---|---|---|
| Idea 1: 4 File-Disjoint Kernel Packets (`W5-3A..3D`) -> Integration (`W5-3E`) | **accept** | Zero Wave 5 file collisions, exact `ResultTable` quadrature (`Anti-F2`), and clean black-box `OCP` `sealed_dump.v1` verification gate. |
| Idea 2: Pure Python boolean emulation in `door.py` | **reject** | Fails trimmed curved faces, blind-bore intersections, and topological event healing. |
| Idea 3: Monolithic single packet | **reject** | Excessive blast radius across shared bridge/front-end files. |
| Idea 4: Pre-freeze `bd_bridge.rs` + concurrent bridge edits | **reject** | Causes merge conflicts on `bd_bridge.rs`, `realize/mod.rs`, `door.py`. |

#### Assumptions & TBDs
| ID | Assumption / TBD | Status | Resolution / Mitigation |
|---|---|---|---|
| **ASM-1** | `shell_rewrite.rs` already implements `check_analytic_focal_homotopy` and `offset_analytic_carrier` for `Plane`, `Cylinder`, `Sphere`, `Cone`, `Torus`. | Probed | Confirmed in `shell_rewrite.rs:111-470`; `W5-3B` and `W5-3D` reuse these exact helpers. |
| **ASM-2** | `thicken` and `offset` in `door.py` already have signatures compatible with `build123d`. | Probed | Confirmed in `door.py:4003, 4245`. |
| **TBD-1** | Exact black-box Session-3 `OCP` `sealed_dump.v1` outputs (`ok` volume/area vs `refused`) for `edit/face-delete-boss` and `draft/taper-past-closure`. | Open | `W5-3E` (or pre-wave `titanix-bench` probe) inspects the black-box `sealed_dump.v1` JSON generated in `/home/solab/.venvs/look-ocp-verifier-313` before removing waivers in `look_brepbench_ocp.parity.bth.toml`. |

#### Pre-mortem Record
- **Failure Mode 1 (Bore-Elimination Topological Crash):** In `offset/blind-bored-block-grown`, when `offset_amount >= bore_radius` (in outward grow) or `height - bore_depth <= offset_amount` (in inward shrink), `solve_offset_vertex` fails because the bore collapses. **Guard:** Pre-compute bore critical thresholds (`offset_amount >= bore_r` closes bore; `bore_depth_eff <= 0` closes bore) and prune vanished bore faces before vertex solving.
- **Failure Mode 2 (Curved Thicken Self-Intersection at Concave Curvature):** Thickening a concave cylinder or torus inward past radius of curvature creates an inverted inner sheet with negative Jacobian. **Guard:** `check_analytic_focal_homotopy` runs first; any `min_factor <= 1e-6` refuses atomically.
- **Failure Mode 3 (`check_cleanroom_leaks.py` Violation During Implementation):** Implementer references OCCT classes or `build123d` internals while matching BRepBench cases. **Guard:** Strict `L1 declared` black-box rule — only `sealed_dump.v1` numerical outputs (`facts_scalar`, `facts_bbox`, `status`) from `titanix` are ever inspected.
