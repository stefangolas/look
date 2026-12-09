# Contemplex Spec: Closing R6 `AssemblyNonManifold` at Degenerate Limits (`#7121`)

**Date:** 2026-12-09  
**Epic:** `#7121` — R6 `AssemblyNonManifold` at BRepBench Hard-45 Degenerate Limits  
**Author Role:** Session 1 `spec_author` (`L1 declared`, read-only on code)  
**Ceremony Tier:** `deep` (`architectural` + `constrained-technical`)  
**Companion Clean-Room Math Blueprint:** [t4-r6-degenerate-spec.md](../cleanroom/t4-r6-degenerate-spec.md)

---

## Contemplex Facilitation Record (Phases 0–4)

### Phase 0 — Research & Orientation
- **Detected Task Type:** `architectural` + `constrained-technical` (multi-stage B-rep topological healing and epistemics contract across R3/R6 and analytic blend rewrites).
- **Prior Context Anchors:**
  - `AGENTS.md`: R6 `AssemblyNonManifold` at degenerate limits (chamfer running to a point, meeting rounds, fillet consuming an entire face) is the largest refusal cluster on the BRepBench hard-45 working subset; results with `r6.subtolerance_vertex_merged` currently perform an absolute-band repair that can mask wrong volumes or mislabel upstream defects as `Disproven / AssemblyNonManifold` (`P2`).
  - `docs/KERNEL_CORRECTNESS_AUDIT_2026-12.md`: Notes R6 sub-tolerance repair (`nassemble.rs:703-1030`) and `blend_rewrite.rs:1315-1361` (`is_vanishing_face` only handles zero-width planar faces, while `blend_curved.rs:1530-1756` refuses when a fillet consumes a patch corner or meets adjacent blends).
  - `docs/CORRECTNESS_SWEEP_PROPOSAL.md`: Defines **A3** (Enumeration completeness), **A6** (Error & tolerance semantics: bands must separate `ArithmeticBound`, `InputUncertainty`, `IdentityDisplacement`, and never grow with position), **A7** (Refusal subjects: `P1` candidate boundary manifold, `P2` requested solid admissible, `P3` kernel constructed solid).
- **Exit Triggers:** All architectural approaches steelmanned, divergence novelty exhausted across >= 5 probing turns, forcing beat + sycophancy break + pre-mortem completed, INVEST gate 6/6 passed.

### Phase 1 — Confirmed Problem Frame
- **Problem Statement:** Eliminate spurious `R6-assemble: AssemblyNonManifold` refusals and silent topology collapses when B-rep blends/booleans hit exact or near-degenerate geometric limits (chamfer running to a vertex/point, two rounds meeting tangentially or at a shared ridge/corner, a fillet consuming an entire face or collapsing a support strip), while preserving exact `ResultTable` volume/area (`<= 1e-6` rel), N1–N4 bit-reproducibility, and honest A3/A6/A7 epistemic grades (`Certified` / `Snapped { eta <= tau }` / `FloatDecided` / typed `NotBuilt` vs `Disproven`).
- **Fixed Constraints:**
  1. Zero wrong-volume answers (`<= 1e-6` rel against exact/OCP reference); a wrong answer is strictly worse than a refusal.
  2. `L1 declared` clean-room: zero GPL/LGPL C++ identifiers or source inspection; algorithms derived strictly from published computational geometry literature (Halperin–Fogel–Wein 2D/3D arrangement & Nef complexes; Edelsbrunner–Mücke Simulation of Simplicity [SoS] as adapted in `elalish/manifold`; Vida–Martin–Varady blend topologies; Chiyokura solid modeling).
  3. `truck_base::evidence` is frozen; new A7/A6 metadata stays in `truck-epistemics` and `truck-shapeops`.
  4. Never loosen tolerances, `exact_at`, or `r6_grade_honesty` gates to pass tests.
  5. Deterministic across `LOOK_THREADS=1/8` and rigid transforms (`id`, `far`, `rot`, `far_rot`).
- **Negotiable Constraints:**
  1. Whether degenerate face-consumption healing lives primarily inside `blend_rewrite.rs`/`blend_curved.rs` (analytic rewrite time) vs `nassemble.rs` (post-boolean R6 assembly), or split cleanly across both layers.
  2. Exact tie-break key ordering for SoS symbolic perturbation (vertex `EntityId`/source tuple vs sorted `(leaf, face, vertex)` canonical key).

### Phase 2 — Divergence (Constraint-Satisfaction, Edge-Case Pressure, Lateral Probes)
1. **Idea 1 — Proactive Pre-Assembly Blend Topology Rewrite (`blend_rewrite` / `blend_curved` face-collapse & corner-confluence rewriter):** Detect vanishing faces, edge-run-to-zero chamfers, and confluent round boundaries during `ResultTable` construction; merge/prune collapsed 0-area cells and re-stitch surviving half-edges before R6.
2. **Idea 2 — Post-Boolean 2D/3D Arrangement Healing + SoS Tie-Breaking (`nassemble` / `shell_contact` / `seam_quotient`):** Model non-manifold pinch vertices and zero-width slits at R6 using Nef-complex local star factorization and Edelsbrunner–Mücke SoS half-edge pairing so touching/pinched manifold sheets separate into valid oriented 2-manifold umbrellas (`normalized_euler_characteristic`) instead of failing `closed_ok`.
3. **Idea 3 — Hybrid Two-Layer Architecture (Authoritative Analytic Blend Healing + R6 Arrangement/SoS Gate):**
   - Layer 1 (`W5-1A`, `blend_rewrite.rs` + `blend_curved.rs`): Handle deterministic geometric degenerate limits at authoring time (chamfer-to-point triangle/wedge closure, meeting rounds via shared setback-hub / tangential miter-arc merge, whole-face fillet consumption via support-face replacement and edge-loop re-routing).
   - Layer 2 (`W5-1B`, `nassemble.rs` + `seam_quotient.rs` + `shell_contact.rs` + `result_table.rs`): Handle boolean/R6 degenerate limits where valid solids touch at pinch vertices/edges or sub-band slivers via canonical 2D UV arrangement healing, SoS umbrella splitting, scale-invariant A6 vertex-merge bounds, and strict A7 `P1`/`P2`/`P3` refusal attribution.
4. **Idea 4 — Pure R6 Tolerance Merging (Expand `nassemble.rs` `tau_in` vertex merge):** Rejected by constraint check — violates Proposition 1.1 (no universal proximity threshold can establish identity without silently collapsing thin walls under `far_rot` or scale `1e-3`).
5. **Idea 5 — Mesh-Fallback Boolean Healing:** Rejected — violates `ResultTable` exact quadrature (`Anti-F2` / `RefusalFacetedFallback`).
6. **Idea 6 — Discrete Perturbation in Floating Point (`epsilon`-jitter coordinates):** Rejected — violates N4 bit-reproducibility and shifts exact volumes (`> 1e-6` or transform-dependent).

### Phase 3 — Convergence (Forcing Beat, Critic Lenses, Sycophancy Break, Pre-mortem)
- **Beat 1 — Cognitive Forcing:**
  - *Selected Approach:* **Idea 3 (Hybrid Two-Layer Architecture: Analytic Degenerate Blend Healing + R6 Arrangement/SoS Umbrella Splitting + A3/A6/A7 Guardrails)**.
  - *Primary Risk / Potentially False Assumption:* If Layer 1 (`blend_rewrite`) uses approximate floating-point setback thresholds to declare a face "consumed," a near-limit face (`W/2 - 1e-3` vs `W/2`) could flip between consumed and surviving under `far_rot` rigid transforms, causing topology or volume non-invariance; conversely, if Layer 2 (`nassemble`) splits a pinch vertex via SoS without verifying positive-volume local embedding, a self-intersecting shell could pass `homology_passes`.
- **Beat 2 — Critic Lenses (`architectural` & `constrained-technical`):**
  - *Edge-Case Pressure Lens:* `degenerate/fillet-half-width-exact` (`W/2`) must continue producing an exact stadium (`analytic_only` surpassing OCP), whereas `degenerate/fillet-over-limit-r6` (`> W/2`) must STILL refuse typed (`expected_outcome="refused_r6"`). Whole-face consumption must distinguish *exact boundary tangency (valid zero-width face elimination)* from *overrun inversion (negative signed area / flipped normal -> `P2` `NotBuilt`/`Disproven`)*.
  - *Constraint Satisfaction Lens (A6 Scale Invariance):* `nassemble.rs:710` currently uses `Policy::default_construction().tau_in`, and `nassemble.rs:949-950` uses `1.0e-12 * pre_perim^2` vs `1.0e-15 * post_perim^2`. Any new vertex-collapse or edge-split band must scale with local feature length (`IdentityDisplacement`) and `ArithmeticBound = eps * coord_mag`, never growing geometry tolerances with world offset.
  - *Blast-Radius Lens:* Splitting into `W5-1A` (blend files) and `W5-1B` (R6 assembly files) isolates blast radius and avoids merge conflicts with `W5-2*` and `W5-3*`.
- **Beat 3 — Sycophancy Break / Steelman of Runner-Up (`Idea 2 — Pure R6 Arrangement + SoS`):**
  - *Strongest Case for Idea 2:* Putting all healing in `nassemble.rs` / `shell_contact.rs` treats booleans and blends uniformly through one Nef-star local arrangement engine, avoiding duplicated logic in `blend_rewrite.rs`.
  - *Why Idea 3 Still Wins:* `blend_rewrite` and `blend_curved` operate directly on `ResultTable` **without** invoking the boolean pipeline (`blend_rewrite.rs:26`: *"No boolean is ever invoked to rediscover authored contacts"*). When a chamfer runs to a point or two rounds meet at a corner, `blend_rewrite` must author the exact rational `FacePatchSpec`s and `FaceCarrier`s in the first place; R6 cannot invent missing blend surfaces out of thin air. Thus both layers are essential and complementary.
- **Beat 4 — Pre-mortem (6 months later, it failed — what happened?):**
  1. *Silent Volume Corruption under Sub-Tolerance Merge:* An unguarded vertex merge in R6 (`subtolerance_vertex_merged`) collapsed a thin fillet sliver, silently dropping `0.5%` volume while returning `Ok(Solid)` with `Certified` grade (caught only by `r6_grade_honesty`). *Mitigation:* Enforce exact `P2Grade::Snapped { eta }` propagation, surface-area/volume preservation check (`|dV_collapse| <= tau_vol`), and `probe_repair_grade_and_collapse_honesty` on every repaired assembly.
  2. *Non-Deterministic SoS Tie-Break:* Using pointer addresses or `HashMap` iteration order to break umbrella ties caused `LOOK_THREADS=1` vs `8` divergence (failing N3/N4). *Mitigation:* SoS permutation order is strictly keyed by canonical `(source_leaf, source_face, local_vertex_ordinal)` sorted ascending (`BTreeMap`/`BTreeSet` only).
  3. *Over-Eager Healing Turning `refused_r6` Into Wrong Solid:* `degenerate/fillet-over-limit-r6` got "healed" by deleting the inverted face instead of refusing. *Mitigation:* Inverted/negative-orientation trimmed loops NEVER heal; they emit typed `RefusalKind::AssemblyNonManifold` with `Proposition::SolidAdmissible` (`P2`) when geometric overrun is proved, or `Proposition::BoundaryManifold` (`P1`) when only candidate stitching failed.

### Phase 4 — Synthesis (INVEST Gate & Acceptance Criteria)

| INVEST Criterion | Verdict | Rationale |
|---|---|---|
| **I — Independent** | PASS | `W5-1A` (`blend_rewrite.rs`, `blend_curved.rs`) and `W5-1B` (`nassemble.rs`, `seam_quotient.rs`, `shell_contact.rs`, `result_table.rs`) are file-disjoint from all Track 2/3/4 and Wave 5 packets (`W5-2*`, `W5-3*`). |
| **N — Negotiable** | PASS | Exact internal helper boundaries inside `blend_rewrite.rs` and `nassemble.rs` remain flexible within the `ResultTable` / `LeafBoundary` contracts. |
| **V — Valuable** | PASS | Directly targets the #1 refusal cluster (`AssemblyNonManifold` at degenerate limits) across the BRepBench hard-45 subset. |
| **E — Estimable** | PASS | Concrete symbol list across 6 Rust files + 1 new integration test file (`r6_degenerate_limits.rs`). |
| **S — Small** | PASS | Split into 2 independent packets (`W5-1A` ~400-600 LOC, `W5-1B` ~450-650 LOC) runnable in parallel. |
| **T — Testable** | PASS | Verified by `r6_grade_honesty`, new `r6_degenerate_limits.rs`, `features.py`, BRepBench hard-45 degenerate strata, and 20x determinism. |

#### Acceptance Criteria (Given–When–Then)
1. **AC-1 (Chamfer Running to a Point):**
   - *Given* a solid where a chamfer setback on one or more edges converges to an existing vertex or pinches a triangular/wedge edge to zero length (with strictly non-inverted adjacent face orientations),
   - *When* `rewrite_blend` constructs the `ResultTable`,
   - *Then* the pinched zero-length edge is collapsed into a canonical shared vertex (`VertexId`), the resulting triangular/wedge bevel face has positive oriented area and exact `FaceCarrier::Plane`, `ResultTable` passes closed 2-manifold & homology checks (`open_edges == 0, nonmanifold_edges == 0`), and volume/area match exact analytic reference within `1e-6` relative.
2. **AC-2 (Meeting Rounds / Confluent Fillets):**
   - *Given* two or more fillet/round bands meeting at a shared edge, ridge, or degree >= 2 vertex (including equal-radius, unequal-radius tangent, or opposing fillets reducing an intervening strip to zero width),
   - *When* `rewrite_planar_network` / `rewrite_curved_edge` solves the junction star,
   - *Then* the shared interface curve or setback hub is constructed from unified contact/offset roots with shared rational boundary control points (`Identity by construction`), zero unpaired boundary half-edges occur at R6, and `r6_grade_honesty` records honest `Certified` or `Snapped { eta }` grades.
3. **AC-3 (Fillet Consuming an Entire Face):**
   - *Given* a fillet whose radius equals the exact half-width of an adjacent planar or curved strip (e.g. `W/2` stadium limit, or a curved fillet strip whose spring curve coincides with the opposite face edge without inverting past it),
   - *When* `blend_rewrite` / `blend_curved` trims the support faces,
   - *Then* the zero-width face is cleanly pruned via `ResultTable::replace_faces` (`is_vanishing_face`), adjacent surviving faces share the exact seam/apex edge directly, exact volume/area match within `1e-6` rel, AND when radius strictly exceeds `W/2` (overrun inversion), the kernel refuses deterministically with `RefusalKind::AssemblyNonManifold` (`P2`) rather than producing a self-intersecting or wrong-volume solid.
4. **AC-4 (R6 SoS Pinch-Vertex Umbrella Separation & A6 Scale Invariance):**
   - *Given* a valid boolean or blend result whose boundary touches itself at isolated pinch vertices or non-manifold 1-point contacts (`k_v >= 2` vertex cycles in the link graph),
   - *When* `nary_assemble_with_leaves` and `shell_contact::separate_faces` run (including on faces with holes and under rigid transforms `id`, `far`, `rot`, `far_rot`),
   - *Then* deterministic SoS tie-breaking (ordered by canonical `(source_leaf, source_face, local_vertex)` key, N3/N4 compliant) separates the cyclic umbrellas into valid oriented 2-manifold fans, `TopologySummary::normalized_euler_characteristic` satisfies `chi(X) = chi(X_tilde) - pinch_vertices` with even `chi(X_tilde)`, and transform-invariance holds identically across `id`/`far`/`rot`/`far_rot`.
5. **AC-5 (A3/A7 Epistemic Grade & Subject Honesty):**
   - *Given* any R6 refusal or sub-tolerance repair across all test suites,
   - *When* `nary_assemble_with_leaves` emits a `Result` or `Cause`,
   - *Then* any repaired assembly downgrades `ConstructionGrade` monotonically to `P2Grade::Snapped { eta }` (never `Certified`) and verifies zero collapsed non-sliver faces and volume delta within `tau_vol`; any refusal distinguishes `Proposition::BoundaryManifold` (`P1` candidate stitching failure), `Proposition::SolidAdmissible` (`P2` geometric overrun/non-manifold solid), and `Backing::NotBuilt` (`P3` unsupported limit), passing `r6_grade_honesty` 100% and `refusal_metadata` 100%.

#### Decision Log
| Option | Verdict | Rationale |
|---|---|---|
| Idea 3: Hybrid Analytic Blend Healing + R6 Arrangement/SoS | **accept** | Blends bypass boolean R2–R5 (`blend_rewrite` -> `ResultTable`), so degenerate blend geometry must be authored cleanly in `W5-1A`, while boolean/shell pinch healing and A6/A7 guards belong in `W5-1B`. |
| Idea 1: Blend-only healing | **merge** | Merged as Layer 1 (`W5-1A`) of Idea 3; insufficient alone for boolean pinch/holed-face R6 limits. |
| Idea 2: R6-only arrangement/SoS healing | **merge** | Merged as Layer 2 (`W5-1B`) of Idea 3; insufficient alone when `blend_rewrite` fails before R6 is reached. |
| Idea 4: Expand `tau_in` proximity vertex merge | **reject** | Violates Proposition 1.1 & A6; breaks thin features and transform invariance. |
| Idea 5: Mesh fallback for degenerate blends | **reject** | Violates `ResultTable` exact quadrature (`MC-2` / `RefusalFacetedFallback`). |
| Idea 6: Coordinate epsilon jitter | **reject** | Violates N4 bit-reproducibility and `1e-6` rel accuracy. |

#### Assumptions & TBDs
| ID | Assumption / TBD | Status | Resolution / Mitigation |
|---|---|---|---|
| **ASM-1** | `BRepBench` hard-45 degenerate cases are partitioned cleanly into exact-constructible limits (`W/2` stadium, chamfer-to-point, tangent meeting rounds) vs genuinely invalid overruns (`> W/2`, zero-wall shell). | Probed | `tools/brepbench/cases.py:451-459` already distinguishes `brepbench_degenerate_exact` / `brepbench_analytic_surpass` from `brepbench_degenerate_r6_refusal`. |
| **ASM-2** | `shell_contact::separate_faces` can be extended to faces with holes without changing `LeafBoundary` invariants. | Probed | Currently skipped when any face has holes (`nassemble.rs:684-700`, `KERNEL_CORRECTNESS_AUDIT_2026-12.md:108`); `W5-1B` adds per-ring local star partitioning. |
| **TBD-1** | Exact list of remaining BRepBench hard-45 cases in external `brep-bench` checkout failing with `R6 AssemblyNonManifold`. | Open | `W5-1A`/`W5-1B` implementers test against both local `cases.py` + `features.py` + full hard-45 list on `titanix` via `@coordinator [ready-for-titanix]`. |

#### Pre-mortem Record
- **Failure Mode 1 (False-Positive Healing of Overrun):** A fillet exceeding `W/2` gets healed by dropping an inverted face, emitting a wrong-volume solid. **Guard:** Signed area & normal dot-product sign audit (`dot(n_new, n_orig) > 0`) strictly rejects inverted loops as `P2` `NotBuilt`/`Disproven` before face pruning.
- **Failure Mode 2 (SoS Order Nondeterminism):** Hash-based vertex/umbrella ordering flips between `LOOK_THREADS=1` and `8`. **Guard:** Canonical `BTreeMap`/`BTreeSet` keyed by `(source_leaf, source_face, local_vertex)` and verified with `20x` determinism test (`unique digests == 1`).
- **Failure Mode 3 (Sub-Tolerance Repair Masking `tau_in` Gap):** `subtolerance_vertex_merged` repairs a gap > `IdentityDisplacement`, introducing `1e-4` volume error. **Guard:** Scale repair gate by local feature edge length `min(tau_in, 1e-3 * min_incident_edge_len)` and assert `probe_repair_grade_and_collapse_honesty`.
