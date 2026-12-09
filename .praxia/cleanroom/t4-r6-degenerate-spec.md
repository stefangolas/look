# T4 Clean-Room Spec: R6 `AssemblyNonManifold` at Degenerate Limits (`#7121`)

**Classification:** `L1 declared` (derived strictly from published CAD/computational-geometry literature and permissive design theory; zero copyleft code/identifiers).  
**Companion Process & Acceptance Spec:** [261209_r6-degenerate-limits-spec.md](../docs/specs/261209_r6-degenerate-limits-spec.md)

---

## 1. Literature & Mathematical Foundations (Clean-Room `L1 declared`)

1. **2D/3D Planar & Curved Arrangement Theory & Nef-Complex Local Stars** *(Halperin, Fogel, Wein — Arrangements and Their Applications; Nef polyhedra boundary/local-pyramid characterization; Rossignac–Requicha regularized set membership)*:
   - A valid regularized B-rep solid $M = \overline{\operatorname{int}(M)} \subset \mathbb{R}^3$ has a boundary $\partial M$ partitioned into oriented 2-cells whose local neighborhood around any point $p \in \partial M$ forms a union of solid cones in the local sphere $S_\varepsilon(p)$ (the *local pyramid* / vertex star).
   - When two boundary regions meet at an isolated vertex or pinch point without crossing interiors, the local pyramid splits into $k_v \ge 2$ edge-connected 2-manifold fans (vertex umbrellas), each bounding a distinct topological cone of material. Combinatorially, the global Euler characteristic satisfies $\chi(X) = \chi(\widetilde{X}) - \sum_v (k_v - 1)$, where $\widetilde{X}$ is the unpinched 2-manifold normalization.
2. **Simulation of Simplicity (SoS) Symbolic Perturbation** *(Edelsbrunner & Mücke 1990, "Simulation of Simplicity: A Technique to Cope with Degenerate Cases in Geometric Algorithms"; as applied to manifold mesh/B-rep boolean tie-breaking in permissive `elalish/manifold`)*:
   - Exact degenerate coincidences (two vertex umbrellas meeting at a vertex, a blend setback hitting an exact corner, or two faces touching tangentially at an isolated point) yield zero determinants in orientation/inclusion predicates.
   - Instead of floating-point $\varepsilon$-jitter (which breaks bit-reproducibility and exact volumes), apply deterministic symbolic perturbation $\mathbf{p}_i(\varepsilon) = \mathbf{p}_i + (\varepsilon^{2^{3i}}, \varepsilon^{2^{3i+1}}, \varepsilon^{2^{3i+2}})$ ordered by canonical entity key $\kappa(i) = (\text{leaf}, \text{face}, \text{vertex\_ordinal})$ to break ties unambiguously in the link graph while keeping all geometric coordinates exact ($\varepsilon \to 0^+$).
3. **Parametric Rolling-Ball Blend Topology & Face Consumption** *(Vida, Martin, Varady 1994, "A survey of blending methods that use parametric surfaces"; Chiyokura 1988, *Solid Modelling with DESIGNBASE*; Farouki–Sverrisson canal regularity)*:
   - Let $F_L, F_R$ be support faces meeting along edge $e$ with dihedral turn $\alpha \in (0, \pi)$ and setback $s_i(u)$.
   - **Degenerate Limit 1 — Chamfer Running to a Point:** A chamfer strip between spring curves $q_L(t), q_R(t)$ pinches to a point when $q_L(t_*) = q_R(t_*)$ (e.g., tapered edge or converging adjacent face), degenerating the bevel quad into an exact triangle or collapsing an adjacent terminal edge to length $0$ with strictly positive interior area on surviving faces.
   - **Degenerate Limit 2 — Meeting Rounds:** Two rolling-ball fillets of radii $r_1, r_2$ approaching a shared ridge or vertex satisfy $d_{\text{rim}}(t) \to 0$. At $d_{\text{rim}} = 0$ (tangent/kissing confluence), the surviving support strip vanishes and the two canal/torus boundaries share a canonical $C^0/G^1$ intersection seam curve (or vertex hub) without creating zero-width sliver faces.
   - **Degenerate Limit 3 — Fillet Consuming an Entire Face:** When setback $s_1 + s_2 = W$ across a planar or curved strip of width $W$ (e.g., `W/2` stadium limit), the support face contracts to a 1D curve ($A_{\text{post}} = 0$ with non-inverted boundary order), which is pruned cleanly while stitching left/right blend spring curves directly onto one shared edge. When $s_1 + s_2 > W$, adjacent support edges invert ($\mathbf{t}_{\text{new}} \cdot \mathbf{t}_{\text{old}} < 0$ or $\text{area} < 0$), proving geometric overrun (`Proposition::SolidAdmissible` refusal).

---

## 2. Algorithmic Design & A3 / A6 / A7 Rules

### 2.1 Layer 1: Analytic Blend Degenerate Healing (`W5-1A`)

1. **Chamfer Running to a Point (`blend_rewrite.rs::solve_degenerate_chamfer_point`):**
   - In `rewrite_planar_network`, detect when a chamfer setback vector on a degree-1 terminal face or degree-2 miter hits an adjacent vertex within `IdentityDisplacement` (`<= ArithmeticBound(coord) + tau_edge`) or pinches a bevel edge length to $0$:
     - Merge the coincident spring vertices at the canonical vertex id (recording `P2Grade::Snapped` if `gap > 0`, `Certified` if exact).
     - Emit a 3-vertex triangular `FacePatchSpec` (`FaceCarrier::Plane`) instead of failing on a degenerate 4-gon with duplicate vertex, and omit the zero-length edge from adjacent face loops.
   - Check orientation invariant: `dot(newell_normal(face), carrier_normal) > 0` for all non-vanishing faces.

2. **Meeting Rounds (`blend_rewrite.rs::resolve_meeting_round_star`, `blend_curved.rs::CurvedTripleCorner`):**
   - When two selected fillets on opposite sides of a narrow strip or adjacent edges meet so their setback curves touch (`gap <= band`) or cross inside a face:
     - **Single-point or edge confluence without inversion:** Partition the support face's trimmed UV domain via a deterministic 2D planar/UV line-arc arrangement (`Halperin–Fogel–Wein` sweep with rational/exact segment keys); drop zero-area 1D corridor cells (`is_vanishing_face`); stitch the two fillets' spring arcs directly at the canonical shared `VertexId` / seam edge.
     - **Degree >= 3 confluence with unequal or curved rounds:** Construct the `CurvedTripleCorner` / setback hub patch with identical boundary `RationalNet` control points on incident edges (identity by construction, zero gap).
   - **A3 Enumeration Completeness:** Never drop a meeting round pair silently when a setback ray misses a planar terminal face (`project_onto_plane` returning `None`); return a structured residual or attempt adjacent-face propagation before emitting typed `NotBuilt`.

3. **Fillet Consuming an Entire Face (`blend_rewrite.rs::trim_consumed_planar_face`, `blend_curved.rs::trim_consumed_curved_strip`):**
   - Replace the simple `new_outer.len() < 3` immediate error (`blend_rewrite.rs:1316`) and corner-consumption refusal (`blend_curved.rs:1618, 1705`) with a two-way discriminator:
     - **Case A — Exact / Tangential Consumption (Valid):** If every vertex of the support face lies on the union of incident blend spring curves (so the remaining loop collapses to a 2-gon or chord of zero signed area **without** any surviving loop edge reversing direction against its unblended support boundary), prune the vanished face (`ResultTable::replace_faces` / `is_vanishing_face`) and unify the two opposing spring edges into one shared logical edge (`EdgeId`) linking the two adjacent faces directly (e.g., `degenerate/fillet-half-width-exact` stadium).
     - **Case B — Overrun Inversion (Invalid Solid):** If trimming causes an opposing edge or face normal to invert ($\mathbf{e}_{\text{new}} \cdot \mathbf{e}_{\text{old}} < 0$ or signed area $< -\varepsilon_{\text{arith}}$), refuse atomically with `Proposition::SolidAdmissible` (`P2`) and `RefusalKind::AssemblyNonManifold` (e.g., `degenerate/fillet-over-limit-r6`).

### 2.2 Layer 2: R6 Arrangement Healing, SoS Tie-Breaking & Grade Rules (`W5-1B`)

1. **Holed-Face & Pinch-Vertex Separation via Deterministic SoS (`nassemble.rs::sos_tie_break_umbrella`, `shell_contact.rs::separate_faces`):**
   - Remove the restriction skipping `shell_contact::separate_faces` when faces have holes (`nassemble.rs:684-700`). Partition each face's outer + hole rings independently into local planar/UV sectors, then decompose non-manifold pinch vertices (`k_v >= 2` cycles in the vertex link graph) into manifold umbrella copies.
   - **SoS Tie-Break Rule (N3/N4 Deterministic):** When two boundary sheets touch at a pinch vertex or tangent edge with ambiguous half-edge pairing in the vertex link graph, sort all incident half-edges around the edge/vertex by canonical key `(source_leaf, source_face, loop_ordinal, edge_ordinal)` and apply Edelsbrunner–Mücke symbolic perturbation sign $\operatorname{sos\_orient}(\mathbf{a}, \mathbf{b}, \mathbf{c}, \mathbf{d})$ so the pairing produces strictly disjoint, nested local cones (never crossing sheets).
   - **Postcondition:** Every unpinched vertex link is a disjoint union of oriented simple cycles (`irregular_vertex_links == 0`), and `normalized_euler_characteristic` (`chi(X_tilde)`) is even per closed shell.

2. **A6 Scale-Invariant Sub-Tolerance Repair (`nassemble.rs::subtolerance_repair_guarded`):**
   - Currently `nassemble.rs:710` compares gap against `tau_in` globally, and `nassemble.rs:949-950` uses hardcoded `1e-12`/`1e-15` area-to-perimeter ratios.
   - Replace with explicit **A6** typed quantities:
     - `ArithmeticBound = 64.0 * f64::EPSILON * coord_max` (only for floating-point coordinate rounding under `far` / `far_rot`).
     - `IdentityDisplacement = (1.0e-3 * min_incident_edge_len).min(tau_in)` (local feature-scaled, invariant under rigid translation/rotation!).
     - Only merge an authored vertex onto a shared vertex if `gap <= IdentityDisplacement + ArithmeticBound` AND the resulting collapsed sliver volume change $|\Delta V|$ satisfies $|\Delta V| \le 1.0\text{e-}9 \cdot V_{\text{ref}}$ and no non-sliver face flips normal (`dot(n_post, n_pre) > 0`).

3. **A7 Refusal Subject & Grade Attribution (`nassemble.rs`, `blend_rewrite.rs`, `result_table.rs`):**
   - **Grade Rule:** Any R6 result that triggers `r6.subtolerance_vertex_merged`, `r6.t_junction_split`, or SoS umbrella repair MUST join `P2Grade::Snapped { eta: repair_max_eta }` into `ConstructionGrade` (never `Certified`) and emit `@witness(r6.subtolerance_vertex_merged)` / `@witness(r6.sos_umbrella_split)`.
   - **Subject Rule (A7):**
     - `Proposition::BoundaryManifold` (`P1`): candidate stitching failed (`unpaired_before_repair` with gap > `IdentityDisplacement`, or non-manifold edge with `uses != 2`), while solid admissibility is not disproven.
     - `Proposition::SolidAdmissible` (`P2`): proved overrun inversion (`fillet-over-limit-r6`), zero-wall thickness (`shell-zero-wall-r6`), or negative/collapsed net face area after valid trimming.
     - `Backing::NotBuilt` (`P3`): unsupported blend star or non-analytic boundary outside current builder envelope (`blend_refusal`).

---

## 3. Wave 5 `file:symbol` Write-Ownership Plan (Zero Collisions)

| Packet | Exclusive Owned Files & Target Symbols | Upstream Depends On |
|---|---|---|
| **W5-1A** (`r6-blend-degenerate`) | `vendor/truck/truck-shapeops/src/boolean/blend_rewrite.rs` (`rewrite_planar_network`, `solve_degenerate_chamfer_point`, `resolve_meeting_round_star`, `trim_consumed_planar_face`, `rewrite_circular_rim`, `blend_refusal`)<br>`vendor/truck/truck-shapeops/src/boolean/blend_curved.rs` (`rewrite_curved_edge`, `trim_consumed_curved_strip`, `CurvedTripleCorner`)<br>`truck123d/tests/r6_degenerate_limits.rs` (new fixture-first test) | None (branches from Epic 1 spec) |
| **W5-1B** (`r6-arrangement-sos`) | `vendor/truck/truck-shapeops/src/boolean/nassemble.rs` (`nary_assemble_with_leaves`, `sos_tie_break_umbrella`, `subtolerance_repair_guarded`, `probe_repair_grade_and_collapse_honesty`)<br>`vendor/truck/truck-shapeops/src/boolean/seam_quotient.rs` (`apply_seam_quotient`)<br>`vendor/truck/truck-shapeops/src/boolean/shell_contact.rs` (`separate_faces`)<br>`vendor/truck/truck-shapeops/src/boolean/result_table.rs` (`replace_faces`, `is_vanishing_face`, `TopologySummary`) | None (parallel with W5-1A; shares only existing `ResultTable`/`LeafBoundary` types) |

*Collision Check:* Zero files overlap between `W5-1A`, `W5-1B`, `W5-2A/B/C`, and `W5-3A/B/C/D/E`.

---

## 4. Verification & Hard-45 Acceptance Criteria

1. **Fixture-First Regression (`cargo test --profile quick -p truck123d`):**
   - `r6_degenerate_limits`: chamfer-to-point (pyramid/wedge vertex), two equal/unequal meeting rounds, fillet consuming entire planar & curved strip (`W/2`), pinch-vertex union/cut with holes, and rigid-transform invariance (`id`, `far`, `rot`, `far_rot`).
   - `r6_grade_honesty` (`5/0`), `refusal_metadata` (`5/0`), `exact_area` (`12/0`), `truck-shapeops --lib -- --test-threads=1` (`<= 8` baseline failures), `truck123d --lib` (`<= 14` baseline failures).
2. **BRepBench Hard-45 & Adversarial Sweeps (`--release` on `titanix`):**
   - `brepbench_degenerate_exact` (`tangent-plane-cut`, `fillet-near-limit`, `chamfer-near-limit`, `loft-to-cylinder-limit`) + `brepbench_analytic_surpass` (`fillet-half-width-exact`): 100% pass, volume/area `<= 1e-6` rel.
   - `brepbench_degenerate_r6_refusal` (`fillet-over-limit-r6`, `shell-zero-wall-r6`, `empty-self-cut-r6`): 100% typed `RefusalKind::AssemblyNonManifold` / `R6-assemble` refusal with accurate `P1`/`P2` subject.
   - Reduction of R6 `AssemblyNonManifold` refusals on the BRepBench hard-45 degenerate cases (`features.py >= 385/404`, `0` wrong-volume regressions).
   - `20x` `LOOK_THREADS=1/8` determinism (`unique digests == 1`).
   - `scripts/check_cleanroom_leaks.py`: `0 leaks`, `0 license violations`.
