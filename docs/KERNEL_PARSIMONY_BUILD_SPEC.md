# Kernel parsimony build spec — correctness-preserving consolidation of the certified substrate

*Drafted 2026-10-14 at HEAD `1ffd247c`. Status: **PROPOSED; runs after
`docs/CSG_REALIZATION_BUILD_SPEC.md`** (the "CSG spec"), whose Wave 5 moves
the volume engine (`membership` + `truck123d/src/atlas`) to a test-only
oracle crate and whose RZ-26/RZ-42 choose and restructure the production
surface-intersection engine. This spec does not redo either. Owner decisions:
§10.*

*Purpose: shrink and clarify the certified substrate (`truck-certified`,
`truck-evidence` numerics, the atlas oracle) **without changing any accepted
output**. Every proposed change is classified by the strength of its
equivalence proof (§2). Only the classes with proof-level certainty are
scheduled (§6, tranches T0–T4). Everything that merely looks similar is
inventoried, explained, and turned into a theory question (§5) — never
merged on resemblance.*

---

## 1. Context (self-contained)

| Term | Meaning |
|---|---|
| `truck-certified` | Vendored crate (121k lines): certified numerics, STEP formal face recovery (`formal/`), the CC construction layer (`construct/`), the spec-v2 kernel shim (`kernel/`), tangency (`tangency/`), SSI engines (`ssi*.rs`, `construct/bie/`). |
| `truck-evidence` | Vendored crate (40k): evidence-level numerics (`num/`, incl. a generic `krawczyk` over `inari::Interval`) and the contact layer `truck-shapeops` uses for Booleans. |
| atlas | `truck123d/src/atlas/` (41k): the contact atlas feeding the volume engine; a test oracle after the CSG spec. |
| STEP path | `truck-meshalgo` re-exports `truck_certified::{domain, formal, source_evidence}` (`tessellation/mod.rs:667-668`); STEP face recovery (cylinder/cone/torus bands, planar slices) is **production** through this re-export. |
| Krawczyk operator | K(X) = m − Y·f(m) + (I − Y·J(X))(X − m) for box X, point m ∈ X, preconditioner Y, interval Jacobian J(X). If K(X) ⊂ int X, then f has exactly one zero in X, **for any real Y** (Krawczyk; Rump). |
| RN+ulp interval | Round-to-nearest float op, then one ulp outward (`next_down`/`next_up`). Sound (RN error ≤ ½ ulp), at most one ulp wider than optimal per bound. |
| α-equivalent | Identical after consistent renaming of local identifiers and parameters. |

---

## 2. The correctness-preservation doctrine

Every change in this program is placed in exactly one class. The class fixes
the required proof and the evidence a packet must attach. **A change whose
class cannot be established is not scheduled.**

| Class | Definition | Proof required | Effect on outputs |
|---|---|---|---|
| **E0 Move/rename** | Code moves between files/modules or items are renamed; no body changes | Diff contains only moves/renames + `pub use` compatibility shims; `cargo check` | None (by construction) |
| **E1 Exact duplicate** | Bodies α-equivalent **and** every transitively called helper is E1/identical | Normalized-body hash equality recorded by `loop/scripts/alpha_eq.py` (T0) for the function and its helper closure | None (bit-identical) |
| **E2 Exact on a domain** | Bodies compute identical results on a domain D, differ outside D | Proof of equality on D (a written argument + exhaustive/property test on D) **and** an instrument showing no production/oracle call leaves D on the baselines (§7) | None on baselines; outside D the change is a **behavior change** and is filed as a fix, not a refactor |
| **E3 Sound-equivalent** | Both certify only true statements, but acceptance sets or enclosure widths differ (different arithmetic, preconditioner, test strength) | A soundness argument for the target + a differential run over the baselines listing every verdict change | Outputs change; **never in the high-certainty tranches**; gated on a theory question (§5) and owner approval |
| **E4 Different mathematics** | Same name or purpose, different object or contract | — | Not merged. Rename for clarity (E0) where names collide |
| **DEAD** | Unreachable from any production entry point | Compile-out proof: the default build and every baseline pass with the code behind a disabled feature (§6 T3) | None |

**Oracle independence.** After the CSG spec, `membership` and atlas are
*test oracles* whose value is independence from production. E1 merges happen
**within** the oracle crate or **within** production, never across the two.
Sharing a primitive across that line requires owner decision O3.

---

## 3. Baselines — what "nothing broke" means

Captured once in T0 (PZ-02) at the pre-change HEAD, re-run by every packet;
any difference fails the packet unless its class is E3 and the difference
was pre-registered.

1. `cargo fmt --all -- --check`; `cargo check --locked --all-targets`;
   `cargo test --locked --all-targets` (counts recorded per suite).
2. GPU smoke: `cargo test --release --test gpu_smoke -- --ignored --nocapture --test-threads=1`
   (golden images never updated by this program).
3. **STEP corpus regression** (the production consumer of `formal/`):
   the per-face recovery ledger and emitted-mesh hashes over the recorded
   corpus baseline (`benchmarks/corpus_regression_baseline.json`, to be
   committed in PZ-02).
4. CSG census records (`census-run.v3`) for every corpus row: byte-identical
   modulo timing fields, including refused runs; oracle V1 counts unchanged.
5. Oracle crate self-tests (membership/atlas volume certificates on their
   fixtures): certificate intervals bit-identical.

---

## 4. Inventory — every apparent duplicate, classified

Evidence was gathered by reading the bodies (paths below), hashing
whitespace-normalized bodies, and diffing; "α" means equal after renaming.

### 4.1 Selection rule (fragment keep/flip)

| Site | Contract | Class vs production `shapeops::boolean::{extract, fragment_decision}` | Reachability |
|---|---|---|---|
| `truck-shapeops/src/boolean/mod.rs:228,243` | `SideState` (2 bits) → `Keep{flip:¬m⁻}` / `Discard`; ∪ ∩ ∖ △ | — (production; becomes CSG `nary_select` n=2) | production |
| `truck-certified/src/tangency/arrange.rs:666` `extract` + `combine_minus_plus` | same, ∪ ∩ ∖ only | **E1-on-subset**: identical truth table on the 3 shared ops (exhaustive 16×3 check) | DEAD (no consumer) |
| `truck-shapeops/src/boolean/classify.rs:1562` `material_state_keep(MaterialState{u8,u8})` | `None` iff `m⁻ == m⁺` (u8 equality), else `Some(m⁺ == 0)` | **E2** on D = {0,1}²: `Some(b)` ↔ `Keep{flip: ¬b}`. Outside D (e.g. (1,2)) it keeps what the boolean rule discards — see TQ5 | tests only (`shapeops/tests/bc060_decision.rs`) |
| `truck123d/src/bd_bridge.rs:2837` `nary_material_state_keep(u8,u8)` | body identical to `material_state_keep` | **E1** with `material_state_keep` (same body, unpacked arguments) | tests only (`bc070_chain.rs:282-285`); `#[allow(dead_code)]` |
| `bd_bridge.rs:2849` `union_kept_fragments` | keep tool i iff its bbox lies in no other tool's bbox | **E4** (envelope approximation, not the selection rule) | deleted by CSG spec |
| `membership::compound_indicator` (`bd_bridge.rs:26150`) | for a point on ∂Lᵢ: does flipping bit i change f, for f ∈ {∨, ∧, a∧¬(∨b)} | **E4** w.r.t. code; mathematically the \|I(F)\|=1 case of CSG T2 (TQ6) | oracle |

### 4.2 Krawczyk operators (24 functions, 15 files)

All implement the operator in §1 with a strict-inclusion test. They differ on
six axes: arithmetic, preconditioner Y, acceptance extensions, search,
dimension, system shape.

| Site | Arithmetic | Y | Acceptance | Search | Dim / shape | Class |
|---|---|---|---|---|---|---|
| `truck-evidence/src/num/krawczyk.rs:86` `krawczyk<N>` | inari (directed rounding) | float inverse of midpoint J | strict inclusion; NoRoot on disjoint | **bisection stack** + `Budget` | const N, square | reference generic |
| `truck-certified/src/construct/bie/ssi4.rs:1886` `one_shot_krawczyk` | — | optional fixed Y ("pinned") | — | one shot | N | **client** of the evidence `krawczyk` (not a copy) |
| `truck-certified/src/kernel/engine.rs:249,1868,2198` `krawczyk_c1{,_n3,_n4}` | CertifiedInterval | float inverse | strict inclusion + Disjoint⇒Disproven **+ ρ ≤ RHO_MAX with certified weights** (spec §8.2 C1) | one shot | 2,3,4, square | **E3** (strictly stronger certificate); DEAD in production |
| `truck-certified/src/ssi.rs:1225` `krawczyk3_certificate` | own | 3×3 slice of a 3×4 system with a continuation axis pinned; refuses `DeterminantSpansZero` | — | one shot | slice | **E4-pending** (TQ2: Krawczyk vs interval-Cramer/Newton) |
| `truck-certified/src/formal/bezier_isect.rs:422` `try_krawczyk` | CertifiedInterval | float inverse | strict inclusion + finiteness | one shot | 2, square | **E3** vs evidence (arithmetic) |
| `atlas/characteristic.rs:9242` `krawczyk4` ≡ `atlas/tangency.rs:658` `krawczyk4` | atlas RN+ulp | `inverse_square::<4>` | strict inclusion (`krawczyk_certifies`) | one shot | 4 | **E1** (body identical; `inverse4` is literally `inverse_square::<4>`, `characteristic.rs:10715`; helper closure identical, §4.3) |
| `atlas/characteristic.rs:9276` `krawczyk_certifies<N>` ≡ `atlas/tangency.rs:692` (N=4) | — | — | `lo ≤ hi ∧ lo > X.lo ∧ hi < X.hi` | — | — | **E1** (tangency's is the N=4 monomorphization) |
| `atlas/characteristic.rs:9208` `krawczyk3`, `chart4.rs:593` `krawczyk_image3`, `chart_inclusion.rs:266` `krawczyk_image` | atlas RN+ulp | computed / supplied | strict inclusion | one shot | 3, 3, 2 | **E1-candidate** as instances of one `krawczyk_image<N>` — PZ-21 must prove α-equivalence of the N-generic form before merging |
| `atlas/{events.rs:432, pair_system.rs:912, coverage4.rs:480,1286, trace_march.rs:696, chart4.rs:385}` | — | — | — | — | slices / wrappers | **clients** of the above (build systems, call an operator) |
| `truck-evidence/src/contact/singular.rs:342` `krawczyk_box` | — | — | builds a box, not an operator | — | — | **E4** (misnamed helper) |
| `tangency/tsystem.rs:229,234`, `bezier_isect.rs:1462` | — | — | — | — | — | tests |

### 4.3 Interval arithmetic and rounding

Three **distinct semantics** exist; they are not duplicates of each other:

| Semantics | Where | add/sub | mul | div | non-finite |
|---|---|---|---|---|---|
| **S-inari** (directed rounding) | `truck-evidence` (`inari::Interval`); `truck-shapeops/src/boolean/ray_cert.rs:96` `CertifiedInterval` (wraps inari) | tightest | tightest | inari | inari rules |
| **S-RN+ulp/certified** | `truck-certified/src/formal/exact.rs:227` `CertifiedInterval` (also `kernel::Interval` alias, `kernel/mod.rs:50`) | RN then ±1 ulp | per-corner RN ±1 ulp; **any non-finite product ⇒ (−∞, +∞)** | `None` if 0 ∈ b or non-finite quotient | explicit |
| **S-RN+ulp/atlas** | private helpers in ~20 atlas files | RN then ±1 ulp | RN corners, `f64::min/max` fold, then ±1 ulp; **`f64::min` drops NaN** (0·∞) | 3 contracts (below) | implicit |

Proven relations:
- **S-atlas ≡ S-certified on finite inputs with finite results (E2).**
  add/sub: identical expressions. mul: `next_down` is monotone, so
  `min_i next_down(pᵢ) = next_down(min_i pᵢ)`; identical. They differ only
  when a corner product is non-finite: certified returns the whole line
  (sound), atlas drops a NaN corner (**unsound**). Converting atlas to the
  certified semantics is therefore a **soundness fix** on that domain (PZ-30),
  a no-op elsewhere.
- **S-inari ⊆ S-RN+ulp** per operation (inari is optimal). Swapping is E3
  (TQ3).

Atlas helper copies (whitespace-normalized body hashes; α = equal after renaming):

| Helper | Copies | Class |
|---|---|---|
| `degenerate(x) = [x,x]` | 8 identical (`characteristic, chart4, chart_inclusion, coverage4, events, homogeneous, pair_system, tangency`) | E1. (`trace_march::degenerate` is an unrelated polygon predicate — E4, rename) |
| `iv_mul` | 7 identical + `arrangement.rs` α | E1 |
| `iv_sub` | 9 identical + `arrangement.rs` α | E1 |
| `iv_add` | 4 identical + `arrangement.rs` α; `events.rs` delegates to `interval_add` (identical in `chart4, contract, retire`) | E1 |
| `iv_neg` | 5 identical | E1 |
| `next_down`/`next_up` (wrappers of `f64::next_down/next_up`) | `bvh, contract, retire` identical + `tangency` α | E1 |
| `box_midpoint`, `midpoint_matrix4`, `inverse_square` | 2 identical each (`characteristic`, `tangency`) | E1 |
| `iv_div` | `arrangement` ≡α `pair_system` (`Option`, `None` iff 0∈b) | E1 for that pair |
| `iv_div` (`flux.rs`) | total: 0∈b ⇒ (−∞,+∞) | **E4** (different contract; both sound) |
| `iv_div` (`bd_bridge.rs` `Iv`, membership) | `None` if 0∈b or non-finite quotient; per-quotient rounding | **E2** vs `CertifiedInterval::div` pending check that `down/up` ≡ `next_down/next_up` (PZ-01 records) |
| `hull` (4 sites) | rational Bernstein hull (`flux`), float coefficient hull (`homogeneous`), interval hull (`trace_deriv`), accessor (`bvh`) | **E4** (different objects); see TQ9 on the float one |

### 4.4 Arrangements (five, not four)

| Site | Input model | Predicates | Output | Class |
|---|---|---|---|---|
| `truck-geometry/src/arrange.rs:181` `arrange` | lines + circles in a plane | exact (`orient2d`), dyadic-lattice preflight | vertices, half-edges, regions with **winding numbers** | production (shapeops, modeling) |
| `truck-geometry/src/arrange.rs:2719` `arrange_chart` | analytic curves + certified **PL chart curves treated as exact segments** | exact on the polyline | as above | production (sweep faces); TQ8 |
| `truck-certified/src/formal/planar_slice.rs` `jordan_arrangement_of` (+ `cylinder_arrangement.rs` reuse) | straight-segment Jordan loops (developed charts) | exact | material regions | production (STEP); TQ7 vs `arrange` |
| `truck123d/src/atlas/arrangement.rs:440` `build` | projected traces as polylines **with certified tubes** | tube separation | faces + Euler check | oracle |
| `truck-certified/src/tangency/arrange.rs:287` `arrange_carrier` | trim domains + tangential curves on a common carrier | interval separation of dyadic boxes | atoms with (σ_A, σ_B) | DEAD; TQ6 (subsumed by CSG T2) |

All five are **E4** today: different input models and certification models.
`arrange.rs` additionally hosts unrelated fillet-offset geometry
(`mitered_stratum`, `concave_trim`, `OffsetSegment`; lines 585–851) — an E0
move candidate.

### 4.5 Pair screens (broadphase)

| Site | Structure | Certificate | Class |
|---|---|---|---|
| `truck-certified/src/bvh.rs` | per-carrier span BVH | exact separation (Theorem-3 sign rows + `Expansion`) | E4 |
| `truck123d/src/atlas/bvh.rs` | binary tree over per-patch bounding hulls | node-pair lower bound (atlas Theorem 8) | E4 (oracle) |
| `truck-shapeops/src/boolean/broadphase.rs` | uniform grid | AABB overlap (replaces an O(n·m) loop) | E4; TQ10 |

### 4.6 Evidence and verdict types

| Type | Meaning | Class |
|---|---|---|
| `truck-certified/src/kernel/evidence.rs:59` `ClaimVerdict<T,E,R>` | spec §2 predicate verdict | canonical (CSG spec RZ-10 home) |
| `truck-epistemics::Outcome<T>` = `Certified \| Delivered` | construction result with property ledger | E4 (construction, not predicate) |
| `truck-certified/src/formal/evidence.rs:824` `Evidence<T>` | authority model (Declared / CertifiedNumerical / …), readable only via `AuthoritativeFact::try_from_evidence` | E4 (provenance axis, D6); TQ11 |
| `truck_base::evidence::Certificate` | frozen | E4 (frozen by house rule) |

### 4.7 Name collisions (E4, E0 rename only)

`CertifiedInterval` (S-certified in `formal/exact.rs` vs S-inari wrapper in
`ray_cert.rs`); `ClosedInterval` (`formal/evidence.rs`: proved-ordered
`FiniteF64` pair vs `formal/xmonotone.rs`: traversal `t0, t1`);
`StitchRefusal` (`stitch.rs` vs `atlas/arrangement.rs`); `TubeRefusal`
(`atlas/curve_flux.rs` vs `atlas/tangent_tube.rs`); `TangencyRefusal`
(`tangency/chart.rs` vs `tangency/mod.rs`); `Refusal` (`truck_base::evidence`,
`contract.rs`, `kernel/evidence.rs` re-exported as `KernelRefusal`);
`degenerate` (§4.3); `hull` (§4.3).

### 4.8 Unreachable code

Static module-level reachability from every production import (truck123d,
meshalgo's re-export of `formal`/`domain`/`source_evidence` resolved through
`formal/mod.rs` `pub use`s), following `crate::`, `super::`, and bare/`self::`
paths into declared child modules: **~92.4k reachable, ~29.1k not reachable
(24%)**. (An earlier pass that ignored bare child-module paths reported
36.8k; corrected 2026-10-14.) This is an estimate — module granularity
over-counts reachability, and runtime registration (e.g.
`ssi_admit::register_ssi_admit_solver`, the `truck-evidence` solver slots of
§12.3) or trait objects can hide reachability — so **DEAD is assigned only
by the T3 compile-out proof**.

| Top module | Candidate-unreachable lines | Largest |
|---|---|---|
| `kernel/` | 9.4k | `canal` 1.7k, `atlas` 1.3k, `tracer` 1.3k, `selfint` 1.0k, `projection` 0.8k, `rational` 0.8k, `contact` 0.6k, `fixtures` 0.6k, `leaf_extract` 0.5k, `sheet` 0.5k |
| `construct/` | 8.0k | `blend_varradius` 2.0k, `blend` 1.8k, `loft_validity` 0.9k, `thickness` 0.7k, `face_consumption` 0.6k, `loft_strips` 0.5k |
| `tangency/` | 3.8k | `a2` 2.2k, `arrange` 1.1k, `gates` 0.5k |
| `formal/` | 2.6k | `bezier_isect` 2.0k |
| top-level | 5.3k | `ssi_trace` 1.8k, `domain` (part) 1.1k, `pair_dispatch` 0.9k, `interval` 0.9k (`interval::bounds` 0.5k), `ssi_gate` 0.6k |

Under the corrected scan `kernel/{claims, promote, assemble}` and
`construct/{contact3, stars, offset_strata, shell, canal}` are **reachable**;
§4.9 rows naming them as candidates are retained only as reuse notes.

Several of these are spec-v2 future work (tracer, self-intersection, canal,
fillets). Quarantine (feature-gate) is the action, not deletion; deletion is
a separate owner decision per module (O2), and is **blocked** until the plan
review of §4.9 gives the module disposition NO-PLAN.

### 4.9 Unreachable is not unwanted — first-pass plan cross-reference

Static unreachability says nothing about intent. A first pass at `1ffd247c`
searched `docs/*.md`, `loop/PACKETS.jsonl` (open = status not
landed/accepted/done/closed/superseded/rejected) and `loop/assembly/*.yaml`
for each candidate:

| Candidate | Open packets | Map links | Named in (selection) | Possible use in the CSG plan |
|---|---|---|---|---|
| `kernel/tracer` | none — BG-KV2-207B-TRACER-REST **landed** `7580294` (row read READY; see correction below) | 0 | `AUDIT_MATH_CODE_CORRESPONDENCE.md` | R2 contact: spec-v2 tracer; a CSG RZ-26 bake-off entrant |
| `tangency/a2` | **RDEF-M4-NUMERIC-TIER (BLOCKED)** | 0 | `CERTIFIED_TANGENCY_BUILD_SPEC.md`, `CTE_BUILD_SPINE.md` | R2 tangential contacts: the J(e) flip sets of CSG T3 |
| `ssi_trace` | none — CFP-007 (`e7378e3`), CFP-003 (`de5d3c9`), FSSI-000 (`f1c547e`) **landed** | 0 | `BREP_EXISTING_RUNTIME_EVIDENCE.md`, … | R2 bake-off entrant |
| `pair_dispatch` | none — FSSI-004-RULED (`09b1ee7`), TOR-A (`3593b75`) **landed** | 0 | `BREP_GAP_REGISTER.md`, … | R2 carrier dispatch (`Carrier` trait) |
| `construct/loft_validity` | 0 | 0 | `CERTIFIED_CONSTRUCTION_BUILD_SPEC.md`, `BREP_GAP_REGISTER.md` | **R1 Loft leaf (CSG RZ-22d)**: T0(c) patch regularity |
| `kernel/claims` | 0 | 0 | `BREP_TRANSITION_AUDIT.md` | R1 checker: authored-topology verification (spec S10) for T0 |
| `construct/blend`, `blend_varradius`, `canal`; `kernel/canal` | 0 | 0 | `CERTIFIED_CONSTRUCTION_BUILD_SPEC.md`, `EXCLUDED_SIX_DEMAND_MAP.md` | R1 `Recipe::Filleted` (CSG RZ-22e) |
| `kernel/selfint` | 0 | 0 | `CERTIFIED_CONSTRUCTION_BUILD_SPEC.md`, `CERTIFIED_INTERACTION_ENGINE_SPEC.md` | leaf self-intersection check (spec S8) inside R1's checker |
| `kernel/assemble`, `kernel/promote` | 0 | 0 | `BOOLEAN_BUILDOUT_*`, `SOLVER_COVERAGE_SPEC.md` | R3/R6 graph assembly and promotion (spec S9) |
| `tangency/arrange` | 0 | 0 | `BIE_BUILD_SPINE.md`, `CERTIFIED_CONSTRUCTION_BUILD_SPEC.md` | subsumed by CSG T2 if TQ6 holds |
| `construct/{contact3, stars, thickness, offset_strata, shell}`, `kernel/{atlas, projection, rational, contact}`, `formal/bezier_isect`, `ssi_gate` | 0 | 0 | named in ≥ 1 build spec or audit each | to be reviewed (PZ-32) |
| `interval` (`truck-certified/src/interval/`) | (search term too generic; 40 packet hits are false positives) | 0 | — | manual review |

**Correction (2026-10-14, markdown audit).** The first pass counted a row as
open by its `status` field. Sixty-nine registry rows read `READY` while their
note carries a `LANDED <sha>` stamp. `dispatch_ready.landed()` treats those
rows as landed, and their status fields are now normalized to `DONE`. Five of
the six packets above are in that class. Their code **landed and was never
wired**: no open packet plans it. Only `tangency/a2` (RDEF-M4, genuinely
BLOCKED) remains PLANNED. `kernel/tracer`, `ssi_trace` and `pair_dispatch`
are **REUSE-CANDIDATE** (R2 bake-off entrants for CSG RZ-26), not PLANNED.
The PZ-32 plan review still decides them before any quarantine.

Consequences: (1) the one module with an open packet (`tangency/a2`) is
**PLANNED** and may not even be gated without retiring or re-pointing that
packet; the three landed-unwired R2 modules are reuse candidates; (2) at least
five modules are **reuse candidates** for CSG stages and should be evaluated
*before* the CSG packets author new code for the same stage (this spec does
not amend the CSG spec; the CSG packet authors are pointed here); (3) no
candidate is NO-PLAN yet.

---

## 5. Theory questions (answering one unlocks a parsimony win)

| ID | Question | Payoff if "yes" | How to settle |
|---|---|---|---|
| **TQ1** | Is every square Krawczyk in §4.2 an instance of one `krawczyk<S, A, P>` parameterized by arithmetic A, preconditioner policy P, and an **acceptance extension** (NoRoot-on-disjoint; ρ-contraction with weights) computed from the same K-image quantities? In particular: is `krawczyk_c1`'s ρ = ‖I − Y·J(X)‖ (weighted) a post-computation on the generic operator's intermediates? | one Krawczyk core (spec D8), ~6 operator implementations → 1 + policies | read `kernel/engine.rs:249-330` against `num/krawczyk.rs`; differential run (E3) |
| **TQ2** | Is `ssi.rs::krawczyk3_certificate` a Krawczyk operator on the pinned 3×3 slice, or an interval-Cramer / Hansen–Sengupta Newton step (it refuses on `DeterminantSpansZero`)? Are the slice operators (`pair_system::krawczyk_slice`, `events::krawczyk_square`) the generic operator on a `Pinned<S>` adapter (as `ssi4` already does)? | slices become an adapter, not operators | read bodies; if Newton-type, classify E4 and document the different acceptance |
| **TQ3** | Acceptance monotonicity: for every decision site consuming intervals, does a tighter enclosure (S-inari ⊆ S-RN+ulp) only **add** certifications (strict inclusion, separation, sign) and never flip a decided verdict? Which sites use interval **width** for control flow (subdivision depth, budgets), making outputs non-monotone? | one interval type workspace-wide with a proof that the swap is non-regressing | enumerate width-consuming sites by grep; proof sketch: inclusion isotonicity + monotone predicates; differential census |
| **TQ4** | D4 permits interval subdivision as a search mechanism at exactly three sites. Is `truck-evidence::krawczyk`'s bisection stack one of them (Tier-2 start-set isolation), or a fourth, undeclared site? | doctrine clarity; one search site | owner/theory ruling |
| **TQ5** | What does the `u8` in `MaterialState` denote — a boolean witness or a count (winding/coverage)? If a count, "keep iff m⁻ ≠ m⁺" is **not** the regularized Boolean rule (union of overlapping solids: counts 1 vs 2 are both interior). | either delete as E1 duplicate of the 2-bit rule, or record a latent bug | FS §13.1 text; callers construct only {0,1} today (tests) |
| **TQ6** | Is the CTE carrier "atom" arrangement (`tangency/arrange.rs`) exactly CSG T2 on a coincident face (\|I(F)\| = 2) restricted to two operands? Is `compound_indicator` exactly T2 with \|I(F)\| = 1 for the three fold shapes? | tangency arrange deletable after CSG; oracle documented as an independent T2 instance | proof on paper; exhaustive truth-table test |
| **TQ7** | Is `formal::planar_slice::jordan_arrangement_of` the restriction of `truck-geometry::arrange` to straight segments — same vertices/edges/regions — with "material" = winding ≠ 0 (nonzero rule) vs odd parity? Do the two rules agree on Jordan (simple, non-overlapping) input? | one exact planar arrangement for STEP and Booleans | differential run on STEP corpus faces; the rules agree on simple loops with consistent orientation |
| **TQ8** | `arrange_chart` arranges certified PL samples **as if exact**. Is the arrangement of the polylines combinatorially equal to the arrangement of the true curves? Sufficient condition: the certified tubes around each true curve are pairwise disjoint except inside certified crossing boxes, and each crossing box contains exactly one polyline crossing. Is that checked? | soundness of a production path; a single arrangement API that takes tube-enclosed curves (atlas model) with analytic curves as zero-width tubes | read `arrange.rs:2340-2760`; add the tube-separation check if missing (a fix, not a refactor) |
| **TQ9** | `atlas/homogeneous.rs` `hull` takes the float min/max of Bernstein coefficients without outward rounding. Is it only applied to exactly representable coefficients? If not, the convex-hull range bound is unsound by up to an ulp. | soundness of an oracle primitive | trace coefficient provenance |
| **TQ10** | Is `shapeops::boolean::broadphase` (uniform grid) output-identical to the O(n·m) AABB loop it replaced (same pair set, same order)? | pins a production invariant; allows a single `PairScreen` trait over the three screens | differential test on fixtures |
| **TQ11** | Can `formal::evidence::Evidence<T>` (authority model) be expressed as `ClaimVerdict` over an `EvidenceRequirement` predicate, or is the authority axis (D6) genuinely separate? | possibly one evidence algebra | theory ruling against spec §2 + D6 |

---

## 6. Packets (high-certainty tranches only)

### 6.0 Compression (2026-10-15, owner-directed — supersedes conflicting tranche structure below)

The RZ-graph compression precedent (11 -> 5 packets, owner-approved
2026-10-14) applies here; it was authored before that pass and never applied.
Merge map:

- **T0 3 -> 1**: PZ-01 + PZ-02 + PZ-03 merge into ONE instruments packet
  (PZ-00): all harness-class, no product change, ~900 lines total, one
  battery. PZ-01's alpha-equivalence tool remains the T2 prerequisite.
- **T1 4 -> 2**: PZ-10 + PZ-11 merge (renames land INSIDE the
  truck-certified layout move - separate packets would collide on the same
  files and pay two batteries); PZ-12 + PZ-13 merge (comment hygiene is
  by definition follow-on to the moved files; the word-diff proof covers
  both). truck-geometry stays a separate packet from truck-certified.
- **T2 10 -> 5**: PZ-20 absorbs PZ-23 (already textually folded) and PZ-41
  (conditional on PZ-01's down/up vs next_down/next_up evidence - the
  merged packet carries both branches pre-registered); PZ-21 stays separate
  (the N-generic Krawczyk merge is the tranche's one real risk); PZ-22
  stands; PZ-32 + PZ-30a + PZ-31 merge into one evidence chain per crate
  (review -> feature-gate -> lint-delete; the review is absorbed, not
  skipped); PZ-30b stands (truck-evidence after its reachability pass);
  PZ-40 is absorbed by PZ-73 (already cross-referenced in 13.x).
- **12.8 5 -> 2-3**: PZ-60..64 consolidate by shared file-set pending the
  detailed read; PZ-30b's reachability pass absorbs the overlapping row.
  The consolidation decision is recorded before any PZ-6x dispatch.

Net ~20 -> ~11 packets; ~8-9 battery cycles saved. Battery policy as the RZ
compression: full battery at tranche exits, Tier-B scoped for
isolated-file packets. Ordering invariants unchanged: PZ-01 before T2;
review before deletion; 5-gated items stay gated. Absorbed IDs are marked
SUPERSEDED here, never dispatched.


Prefix `PZ-`. Each packet names its class, its proof artifact, and runs the
§3 baselines. Vendor edits follow the in-session/packet rules of AGENTS.md.
Line figures include tests.

### T0 — Instruments (no product change; parallel 3)

- **PZ-01 α-equivalence tool.** `loop/scripts/alpha_eq.py`: extracts a Rust
  function body (brace-matched), normalizes whitespace and comments,
  α-renames locals/parameters in order of first occurrence, hashes; computes
  the helper closure (callees resolved within the file/module) and hashes it.
  Emits `loop/results/PZ-01.json`: every §4 E1 claim with both hashes.
  Includes the `down/up` vs `next_down/next_up` check for §4.3. ~400.
- **PZ-02 Baseline capture.** Commits `benchmarks/corpus_regression_baseline.json`
  provenance, records §3 items 1–5 at the base HEAD into
  `loop/baselines/PZ-BASE.json` (hashes, counts, certificate intervals).
  A `loop/scripts/pz_compare.py` diffs any later run against it. ~300.
- **PZ-03 Domain instruments.** Counters (LOOK_TRACE-gated, via the CSG
  `stage_run` record stream or the oracle's own) for: non-finite corner
  products in atlas `iv_mul`/`iv_div` (E2 domain of §4.3); `MaterialState`
  values outside {0,1} (TQ5). Run on all baselines; record zeros. ~200.

### T1 — E0 moves and renames (parallel 4)

- **PZ-10 Name-collision renames** (§4.7): e.g. `ray_cert::CertifiedInterval`
  → `InariInterval`; `xmonotone::ClosedInterval` → `TraversalSpan`;
  `atlas::arrangement::StitchRefusal` → `ArrangementStitchRefusal`;
  `trace_march::degenerate` → `is_degenerate_polygon`; the two
  `TangencyRefusal`s and `TubeRefusal`s by role. Old names kept as
  deprecated `pub use` aliases for one release. Proof: rename-only diff.
- **PZ-11 Theory-layer layout of `truck-certified`** (moves only): `num/`
  (`formal/exact.rs` interval core, `interval/box4.rs`), `patch/`
  (`kernel/patch`, `construct/patches`, `patch_admit`), `solve/`
  (Krawczyk sites, still separate — merging is TQ1), `stepformal/` (the
  `formal/` STEP face recovery, untouched internally), `screen/` (`bvh`),
  `evidence/`. Every old path re-exported. Must not touch files CSG RZ-42
  restructured. Proof: move-only diff + `cargo check`.
- **PZ-12 `arrange.rs` split** (`truck-geometry`): move the fillet-offset
  block (lines 585–851) to `truck-geometry/src/offset_strata.rs`; move
  `ChartCurve`/`arrange_chart` (2340–2760) to `arrange/chart.rs`; re-export.
- **PZ-13 Comment hygiene** in moved files: packet-history narration →
  one-line invariant statements; history preserved in git. Proof: comment-only diff
  (`git diff --word-diff` shows no code tokens).

### T2 — E1 exact merges (parallel by crate)

- **PZ-20 Atlas numeric core (oracle crate).** One `oracle::num` module
  holding the E1 helper set of §4.3 (`degenerate`, `iv_add/sub/mul/neg`,
  `next_down/up`, `interval_add`, `box_midpoint`, `midpoint_matrix4`,
  `inverse_square`, the `Option` `iv_div`); every atlas file imports it; the
  20 private copies are deleted. `flux::iv_div` (total contract) stays,
  renamed `iv_div_total`. Proof: PZ-01 hashes; baselines §3.5 bit-identical.
  Net ≈ −600 lines.
- **PZ-21 Atlas Krawczyk core (oracle crate).** Merge the two `krawczyk4`,
  the two `krawczyk_certifies`, and — only if PZ-01 proves α-equivalence of
  the N-generic form — `krawczyk3`, `krawczyk_image3`, `krawczyk_image` into
  `oracle::num::krawczyk_image<N>` + `krawczyk_certifies<N>`. Proof: hashes +
  bit-identical oracle certificates. Net ≈ −300.
- **PZ-22 Selection-rule test copies.** Delete `nary_material_state_keep`
  (E1 with `material_state_keep`); repoint `bc070_chain.rs:282-285` to the
  shapeops function. After TQ5 is answered "boolean", delete
  `material_state_keep` too and repoint both tests to `fragment_decision`
  via the E2 mapping `Some(b) ↔ Keep{flip:¬b}` (exhaustive over {0,1}²).
  Production-neutral (test-only symbols).
- **PZ-23 `interval_add` triplicate** (`chart4, contract, retire`) folded
  into PZ-20's module (E1).

### T3 — DEAD quarantine (serial per crate)

- **PZ-30a Feature `unwired`** in `truck-certified` (off by default): gate
  each §4.8 candidate module with `#[cfg(feature = "unwired")]`. A module
  stays gated only if the default build compiles and **all §3 baselines are
  bit-identical** (the compile-out proof). A module that breaks the default
  build is reachable: un-gate it and record the reaching path (a correction
  to §4.8). Tests that exercise gated modules move under
  `#[cfg(feature = "unwired")]`; CI runs `--features unwired` once to keep
  them compiling.
- **PZ-30b** same for `truck-evidence` after its reachability pass
  (not measured in this spec; PZ-01's tool extended).
- **PZ-31 `allow(dead_code)` removal**: with gated modules out of the
  default build, delete the 46 `allow(dead_code)` and fix what the lint
  then reports (each finding is DEAD → gate, or a missing wire → note).
- **PZ-32 Plan-usability review (precedes PZ-30a for each module; required
  before any deletion).** For every §4.8 candidate, produce a disposition
  record in `loop/results/PZ-32.json`:

  | Disposition | Criterion | Allowed action |
  |---|---|---|
  | **PLANNED** | an open packet in `loop/PACKETS.jsonl` writes or reads it, or a map link (`planned: true` included) names it, or an approved build spec's packet names it as its implementation | none; not gated until the plan is retired or re-pointed |
  | **REUSE-CANDIDATE** | implements a theorem/stage of an active spec (CSG §4–§5, kernel spec §§) | evaluated against that stage's checker on real fixtures; outcome: adopt (wire it via the stage's packet), or reject with reasons |
  | **REFERENCE-ONLY** | named only in audits/theory notes | gate (PZ-30a) |
  | **NO-PLAN** | none of the above, confirmed by the owner | gate; deletion eligible under O2 |

  The search is mechanical (module path, `crate::` path and file name over
  `docs/`, `loop/PACKETS.jsonl`, `loop/assembly/`, `loop/packets/`) plus a
  reading of each hit, since a mention is not a plan. Deletion of any module
  requires: disposition NO-PLAN, the T3 compile-out proof, and O2 sign-off,
  recorded in one ledger row.

### T4 — E2 conversions with domain proof (serial)

- **PZ-40 Atlas `iv_mul`/`iv_div` NaN semantics** *(tracked as PZ-73, §13.5)* (a **soundness fix**,
  filed as such): adopt S-certified non-finite handling (whole line /
  `None`). On the E2 domain (finite corners) outputs are bit-identical;
  PZ-03 must show zero out-of-domain events on every baseline before
  merge. After PZ-40, atlas helpers and `CertifiedInterval` are E1 on all
  inputs; **whether to then make the oracle use `CertifiedInterval` is O3**
  (independence).
- **PZ-41 Membership `Iv` division** → `CertifiedInterval::div` if PZ-01
  shows `down/up ≡ next_down/next_up` (then E1 on all inputs), else E2 with
  the PZ-03 domain counter.

### Not scheduled here (E3/E4 — gated on §5)

| Candidate | Gate | Status after §13 (external resolution) |
|---|---|---|
| One Krawczyk core across crates | TQ1 + TQ2 + differential census; owner approval of any verdict change | **Theory cleared** (§13.2); remaining gate: PZ-74 audit + differential census |
| One interval type workspace-wide (inari) | TQ3 proof + differential census | **Theory cleared under conditions** (§13.2): non-finite handling first (PZ-73), width-independent control flow |
| One planar arrangement (STEP + Booleans) | TQ7 + TQ8 + STEP corpus differential | **Narrowed**: arrangement + certified postcondition only; TQ8 gate is a prerequisite (PZ-78) |
| One `PairScreen` trait | TQ10 | Cleared under valid indexing (finite, monotone, c > 0; flat fallback otherwise) |
| One evidence algebra | TQ11 | **Representation only**; authority axis and refutation stay distinct — low payoff, deprioritized |
| One exact analytic classifier | TQ14 | Cleared for classification; constructors stay typed (§13.2) |
| Delete gated modules | O2, per module | unchanged |

---

## 7. Gates (prevent regrowth; land with T2)

| Gate | Rule | Mechanism |
|---|---|---|
| Z1 primitive registry | `@primitive interval-rn-ulp`, `@primitive interval-inari`, `@primitive krawczyk-image`, `@primitive inverse-square`, `@primitive planar-arrangement-exact` appear once per crate boundary (production) and once in the oracle | `loop/assembly/check.py --theorems` (CSG RZ-13) extended to primitives |
| Z2 no private interval helpers | no new `fn iv_(add\|sub\|mul\|div\|neg)` / `fn (next_down\|next_up)` wrapper / `type Interval = [f64; 2]` outside `num/` modules | `verify.py` source check |
| Z3 name uniqueness | no two `pub` types with the same name across `truck-certified`, `truck-evidence`, `truck-shapeops`, `truck123d` for the §4.7 list | `verify.py` |
| Z4 default build = production | `unwired` never in default features; a PR adding a module must place it on a map link or behind `unwired` | `verify.py` + map |

---

## 8. Ordering, parallelism, budget

```
T0 (PZ-01, PZ-02, PZ-03 in parallel)
 ├─ T1 (PZ-10..13 parallel; PZ-11 after CSG RZ-42)
 ├─ T2 (PZ-20, 21, 22, 23; PZ-20 before 21)          ── oracle crate exists (CSG RZ-54)
 ├─ T3 (PZ-32 review → PZ-30a per module → PZ-31; PZ-30b independent)
 └─ T4 (PZ-40 after PZ-03 zeros; PZ-41 after PZ-01)
```

| Tranche | Added | Removed / moved | Output change |
|---|---|---|---|
| T0 | ~0.9k (tools) | — | none |
| T1 | ~0.3k (shims) | moves only | none |
| T2 | ~0.3k | −1k (copies) | none (bit-identical) |
| T3 | ~0.1k (cfgs) | ≤ ~29k (truck-certified) + ≤ ~1.0k (truck-evidence, §12.6) out of default build — only modules PZ-32 rules REFERENCE-ONLY or NO-PLAN; nothing deleted without O2 | none |
| T4 | ~0.2k | −0.2k | none on baselines; soundness fixed off-domain |

## 9. Corrections to earlier session claims (recorded for the auditor)

- `truck-certified` production consumers are **not** "mostly the volume
  engine": `formal/` (STEP face recovery) is production via meshalgo's
  re-export. The volume engine is the other major consumer.
- Arrangements number **five**, not four (`formal/planar_slice`).
- Unreachable estimate revised from 41k to ~37k, then to **~29k** after
  following bare child-module paths (the scanner bug is recorded so later
  passes do not repeat it); first revision came from resolving the
  meshalgo re-export.

## 10. Owner decisions

- **O1** Approve the class doctrine (§2) as binding for this program.
- **O2** Per-module deletion policy for `unwired` code. Default: nothing is
  deleted by this program; a module becomes deletion-eligible only with
  PZ-32 disposition NO-PLAN, the compile-out proof, and explicit owner
  sign-off per module. PLANNED and REUSE-CANDIDATE modules are never gated
  while their plan is open.
- **O3** Oracle independence: may oracle and production share primitives
  (e.g. `CertifiedInterval`) once proven E1?
- **O4** Whether PZ-40 (an unsoundness on non-finite inputs in the oracle) is
  fixed in place or the oracle is frozen as-is with the domain counter.
- **O5** Which theory questions to commission first (recommended: TQ8
  (production soundness), TQ5 (latent bug), TQ1+TQ2 (largest parsimony),
  TQ3).

## 11. Questions for an external auditor

1. Is the E0–E4 / DEAD classification sufficient to guarantee "no accepted
   output changes" for the scheduled tranches T0–T4?
2. Is the α-equivalence + helper-closure hash (PZ-01) a sound proof of
   bit-identical behavior in Rust (consider generics, trait dispatch,
   `const` evaluation, float-op fusion by the compiler)?
3. Is the S-atlas ≡ S-certified argument on finite inputs (§4.3, monotone
   `next_down`) complete, including signed zeros and subnormals?
4. Is the compile-out proof (T3) sufficient to call code DEAD given runtime
   registration patterns?
5. Are TQ1–TQ17 correctly posed, and is any listed E4 pair actually E1/E2?
6. (§12) Is the hidden solver-slot wiring the only runtime-registered
   dependency on the Boolean path, and is PZ-60's test sufficient to detect
   an unfilled slot in every production entry point?

---

## 12. `truck-evidence` review (added 2026-10-14)

Same method as §4: production consumers, reachability (with the corrected
child-module scan), exact-vs-similar classification of every apparent
duplicate, plan cross-reference, history.

### 12.1 Shape

40.3k lines. Dependencies: `inari`, `serde`, `truck-base`, `truck-geotrait`,
`truck-geometry`. Modules: `contact/` 10.7k (the Contact Layer: strata
reductions `fe_ee`, `implicit`, `implicit2d`, `gff` branch cover, `singular`,
`overlap`, the `spline_pair` and `solver_entry` seams, `instrument`
counters); `fid/` 8.7k (fidelity/isotopy certification: `rep`, `isotopy`,
`one_sheet`, `lfs`); `analytic/` 6.7k (exactly solvable surface pairs);
`decorators/` 3.7k plus one file per carrier (`line, circle, plane,
cylinder, cone, sphere, torus, bspline, nurbs, enclosure_sweep`)
implementing the enclosure traits; `num/` 3.2k (`krawczyk`, `roots`,
`cluster`, `parallelotope`, `reciprocal`, `sweep_sigma`); `enclosure.rs`
(the `EnclosureCurve` / `EnclosureSurface` / `EnclosureVectorField` /
`EnclosureScalarField2` traits, `Box3`, `Interval = inari::Interval`);
`elementary.rs` (certified `sin`/`cos`); `deviation.rs`. The vocabulary is
the frozen `truck_base::evidence`, re-exported as `outcome`.

**Assessment.** The best-organized of the three substrates: modules are
theory-shaped (one trait per enclosure concept, one impl file per carrier),
one interval semantics (inari), one Krawczyk, ~93% reachable. Its
comprehension costs are specific and listed below.

### 12.2 Production consumers

`truck-shapeops` (`contact::contact`, `BoundedStratum`, `sweep_stratum`,
`solver_entry`, `num::krawczyk`), `truck-modeling` (`cad.rs`),
`truck-topology` (`invariants/same_parameter.rs`), `truck-certified` (14
files), `truck123d` (2 files). The enclosure traits are dispatched in
production by `shapeops/boolean/assemble.rs`, `shapeops/section.rs`,
`modeling/cad.rs` and `topology/invariants/same_parameter.rs`.

### 12.3 Hidden runtime wiring — the principal finding

`truck-evidence` exposes two **set-once, process-global solver slots**. The
production behaviour of the `shapeops` Boolean on spline faces depends on
who fills them:

| Slot | Filled by | Backend |
|---|---|---|
| `contact::spline_pair::set_spline_spline_ssi_entry` | `truck123d/src/spline_ssi.rs:86` (`TracerSplineSsiBackend`; `LOOK_SSI_BACKEND=ssi4` registers nothing) | `bd_bridge::membership::trace_patch_pair`, the membership/atlas pair tracer |
| `contact::solver_entry::set_restricted_solver` | `truck_certified::ssi_admit::register_ssi_admit_solver`, called at `truck123d/src/binding.rs:281` (also `bie/ssi4.rs:2680`) | `construct/bie/ssi4::RestrictedPairSolver` |

Consequences:

1. **Invisible dependency direction**: `shapeops → evidence → (runtime) →
   truck123d → membership/atlas`. No static analysis, map link or crate
   graph shows it. A process that uses `shapeops` without the binding's
   registration answers spline pairs with the typed unresolved baseline —
   the failure class of the census entry-point trap (a probe used an entry
   point that silently lacked the torus route).
2. **Conflict with the CSG spec**: CSG RZ-54 moves membership/atlas to a
   dev-only oracle crate; done as written, it removes the production spline
   SSI backend. (Recorded here; the CSG document is not edited by this spec.)
3. **Oracle independence is already violated for spline pairs**: the
   tracer that CSG V1/V6 would treat as an independent oracle is the
   production contact tracer.

Classification: not a duplicate — a hidden dependency. The high-certainty
action is E0 (PZ-60): make the wiring explicit without changing behaviour.

### 12.4 Apparent duplicates, classified

| Item | Sites | Class | Note |
|---|---|---|---|
| `HULL_PAD = 64·ε` (relative outward hull pad) | `bspline.rs:62`, `nurbs.rs:62`, `contact/implicit2d.rs:76`, `decorators/pcurve.rs:58`, `deviation.rs:62`, `fid/rep.rs:883`, `enclosure.rs:204` (`SPLINE_SURFACE_HULL_PAD`) | **E1** (same value, same role) | one named constant |
| `NEWTON_PAD` (`intersection_curve.rs:129`), `CONE_PAD` (`gff.rs:473`) | same value 64·ε | **E4** | different roles; must stay separate |
| `hull_interval` (padded coordinate range) | `bspline.rs:156`, `nurbs.rs:148`, `decorators/pcurve.rs:160` | **E1** (α-hash `9d1fe020`) | one function |
| `control_point_box` (`deviation.rs:183`) vs `control_net_box` (`enclosure.rs:250`) | — | **E4** | curve net plus endpoints vs surface net; a shared helper would be a refactor with a proof obligation |
| `num::krawczyk` | — | reference generic | `ssi4::one_shot_krawczyk` and others are clients (§4.2) |
| `contact/singular.rs:342` `krawczyk_box` | — | **E4** (misnamed) | builds a start box, not an operator; E0 rename |
| `num::roots::isolate_roots` (inari) vs `atlas/flux.rs:2043` `isolate_roots` (exact rational) | — | **E3** | same name and problem, different arithmetic; `meshalgo/source_edge.rs` has further isolators (TQ17) |
| plane×{plane, sphere, cylinder, cone}, sphere×sphere | `evidence/analytic/*` (production) · `certified/pair_dispatch.rs` (unreachable; TOR-A, FSSI-004-RULED landed unwired) · `certified/tangency/witness.rs` (classification only) | **E3/E4** | same mathematics at three certification strengths: interval case decision with a float-built carrier · exact `Expansion` sign with an interval radius · exact rational class only (TQ14) |
| `Box3` (inari) vs `IBox<N>`, `IntervalBox4` (certified) vs atlas `[Interval; 3]` aliases | — | **E3** | different arithmetic (§4.3) |
| `contact/instrument.rs` counters | — | **E4** | a second telemetry system beside CSG `stage_run` records |
| `sin`/`cos` enclosures | `elementary.rs` only | unique | — |

### 12.5 Theory questions

| ID | Question | Payoff |
|---|---|---|
| **TQ13** | Padded-hull soundness: is the relative pad `64·ε·(1 + max(abs(lo), abs(hi)))` a **proven** bound on the accumulated rounding of the control-net operations it guards (Boehm insertion, de Casteljau subdivision, homogeneous division) for every degree and knot count reached, or a measured allowance (the `bspline.rs` docs cite measured Boehm-insertion rounding)? | if unproven, a soundness gap in production enclosures; fix by a derived bound or directed rounding, then one primitive |
| **TQ14** | `analytic::plane_sphere` (and siblings) decide the case by interval comparison but build the carrier with a float `sqrt` and label it `Method::Exact`. What does `Exact` certify — the case and carrier class, or the numeric values? Can the three analytic families become one exact-predicate classifier (`Expansion`/rational) plus an enclosure-carrying constructor? | one analytic pair solver; exact tangency decided where intervals stay undecided (E3: changes outputs) |
| **TQ15** | Contraction-form audit: `2d3cf667` fixed a Krawczyk whose `I − Y·J(X)` term used the Hadamard (elementwise) product. Does every one of the 11 operator implementations in §4.2 use the matrix product? (atlas `krawczyk4` does.) | cheap, high-value soundness check; prerequisite for TQ1 |
| **TQ16** | Is `EnclosureSurface` (`enclose`, `enclose_der`, `normal_cone`, `immersion_lower_bound`, `as_plane`) the CSG `Carrier` trait minus `invert` and `class`? | CSG RZ-40 extends an existing production trait instead of adding a parallel carrier vocabulary |
| **TQ17** | Root isolation: inari `num::roots` vs exact-rational `atlas::flux::isolate_roots` vs the `meshalgo::source_edge` isolators — does the exact one decide a strict superset? Which should each consumer use? | one isolator per arithmetic class, chosen by proof obligation |

### 12.6 Reachability and plan cross-reference

Corrected scan (crate/super/bare child paths; enclosure-trait impl modules
counted reachable because the traits are dispatched in production):
**~37.5k of 40.3k reachable (93%)**. Candidates:

| Module | Lines | PZ-32 disposition (first pass) |
|---|---|---|
| `analytic/torus_section` | 1.1k | **REUSE-CANDIDATE** — TOR-A landed `3593b75`, unwired (§4.9 correction) |
| `analytic/ruled_pair` | 0.5k | **REUSE-CANDIDATE** — FSSI-004-RULED landed `09b1ee7`, unwired; `FSSI_BUILD_SPEC.md` |
| `num/cluster` | 0.6k | REFERENCE-ONLY (`GENERATION_KERNEL_BUILD_SPEC.md`, `SOLVER_FAMILY_PLAN.md`) |
| `num/roots` | 0.3k | REFERENCE-ONLY; possible reuse per TQ17 |

Gateable at most ~0.9k (`cluster`, `roots`), subject to PZ-32 and the
compile-out proof.

### 12.7 History in this territory

| Commit / packet | Defect |
|---|---|
| `2d3cf667` BG-NUM-003-CONTRACT | Krawczyk contraction used the Hadamard product, not the matrix product |
| `49cfde14` BG-NUM-003-r2 | an unsplittable Krawczyk box burned budget instead of refusing |
| `d1355c79` BG-AUD-FIX-001 | unsound sphere normal cone for wide azimuth; immersion bound not directed |
| `794b4e18` BG-AUD-FIX-002 | right-open endpoint values missing from the route-1 deviation hull |
| `8f6f71ed` BG-AUD-FIX-005 | wrong rounding direction in the wedge-slope lower bound |
| `6534bc87`, `b45fd6dc`, `792c710e`, `89f764d1` (BG-FID-008 r2–r4) | unsound disc membership; a witness on a float bisection edge; an absolute width floor replaced by a relative floor with an ulp-widening retry |
| `1dab417c` | a soundness test sampled outside its own box (test bug; the enclosure was sound) |

Pattern: every fix is in a **numeric primitive** (contraction form,
rounding direction, hull endpoints, cone width, floors). This is the case
for one audited implementation per primitive (Z1), and for TQ13/TQ15 before
any E3 consolidation.

### 12.8 Packets (high-certainty only)

- **PZ-60 Explicit solver wiring (E0).** One documented registration
  function in `truck123d` that fills both slots; a test asserting both slots
  are filled after every production entry point (`bd_facts`, `bd_stl`,
  `bd_realize`); the census record (`census-run.v3`) emits which backend
  filled each slot. Behaviour unchanged. ~200.
- **PZ-61 Pad and hull primitives (E1).** *(Superseded by PZ-75, §13.5: TQ13 showed the pad itself is unsound, so the copies are replaced by interval propagation rather than merged.)* One `enclosure::pad` module
  holding `HULL_PAD` (the 7 identical, role-equal constants) and
  `hull_interval` (3 α-identical copies). `NEWTON_PAD` and `CONE_PAD` stay
  distinct (E4). Proof: PZ-01 hashes; §3 baselines bit-identical. Net ≈ −40.
- **PZ-62 Renames (E0).** `contact/singular::krawczyk_box` →
  `krawczyk_start_box`; the two `isolate_roots` disambiguated by arithmetic
  (`isolate_roots_interval` / `isolate_roots_exact`).
- **PZ-63 Plan review and quarantine** for `num/cluster` and `num/roots`
  only (PZ-32 procedure); `torus_section` and `ruled_pair` are REUSE-CANDIDATE (landed unwired; §4.9 correction).
- **PZ-64 Contraction-form survey (read-only).** TQ15 across the 11
  Krawczyk sites; outcome per site (matrix / Hadamard / other).

### 12.9 Implications for the CSG spec (proposals; the CSG document is not edited)

1. RZ-54 must not demote `trace_patch_pair` while it backs the production
   spline slot: move the tracer into a production crate, or replace the
   backend through RZ-26 before RZ-54.
2. RZ-26 entrants must include the **current slot backend** (the atlas
   tracer via `spline_ssi`), the `solver_entry` backend (`bie/ssi4`), and
   `truck-evidence::contact` itself.
3. RZ-40: build `Carrier` as an extension of `EnclosureSurface` (TQ16).
4. CSG §7 ("`stage_run` is the only emitter") must account for the
   `contact/instrument` counters (migrate or exempt explicitly).
5. CSG V1/V6 oracle independence does not hold for spline pairs until (1)
   is resolved; this belongs in CSG §13.

### 12.10 Owner decisions (this section)

- **O6** Where the spline×spline tracer lives after the CSG program
  (production crate vs oracle), and whether the slots stay
  runtime-registered or become a static dependency.
- **O7** Commission TQ13 (padded-hull soundness) and TQ15 (contraction form)
  before any E3 work: both are cheap, and both target the defect class this
  crate's history shows. *(Done — resolved externally; see §13.)*

---

## 13. External resolution of TQ1–TQ18 (added 2026-10-14)

The questions in `docs/PARSIMONY_THEORY_QUESTIONS.md` were answered by an
external agent working only from that document (no source access). The
answers are mathematical assessments of the stated specifications, not a
code audit. This section records the verdicts, what was independently
re-verified, the corrections, and what changes in this program.

### 13.1 Verdicts

| TQ | Verdict | Consequence for this program |
|---|---|---|
| 1 | Proof under hypotheses: (S) with an interval preconditioner proves a unique zero; preconditioner monotonicity holds; **(S) implies ρ < 1** (ρ_i ≤ 1 − δ_i, δ the normalized inclusion margin), so (R) adds only a quantitative bound when ρ_max < 1; unification is sound but bit-identity needs identical expression trees; IA-N2 cannot back a certified verdict | one validator + policies (E3, needs differential census) |
| 2 | Proof: slices are the TQ1 operator on a pinned map; (P) is logically redundant but a separate interval determinant may still fail; parameterized variant (centre over T) certifies x(t) for all t | slice adapters replace slice operators |
| 3 | Conditional proof: isotonicity and acceptance monotonicity hold for fixed control flow; IA-N2 not an enclosure (0·∞, all-NaN corners); IA-N1 ≡ IA-N2 on finite corners; counterexamples for width-driven bisection, thresholds, first-found return, budgets; sufficient condition: width-independent search, sound arithmetic, monotone predicates, results retained | one interval backend viable after non-finite handling; invariant is **set inclusion of certified results**, not equality of first-found results |
| 4 | W on an arbitrary box is **search**; validation needs a supplied candidate + prior at-most-one certificate | doctrine D4: restrict W's callers or add a carve-out (O8) |
| 5 | Counterexamples: count inequality equals a Boolean boundary rule only for parity under single-bit transitions, and for no f once coincident transitions occur | delete count-based rule; T2 indicator rule is the only rule |
| 6 | Conditional proof: atoms = T2 when signatures are correct; **off-trim `00` is wrong** where the carrier crosses the operand interior; certified replacement = per-atom point membership (00/11), refine or refuse if a boundary crosses an atom | coincident faces reduce to T2 + membership (CSG RZ-23/RZ-30 input) |
| 7 | Counterexamples to unrestricted equivalence (lattice refusal; overlaps); **nested holes** break winding/parity/“inside outer, outside holes” equivalence — the missing hypothesis is pairwise-disjoint hole interiors; J = Arr + incidence postcondition only under representation conditions | arrangement unification narrowed to Arr + certified postcondition |
| 8 | Two-sided Hausdorff proximity does **not** preserve arrangement topology (explicit two-crossing counterexample); sufficient: endpoint/parameter correspondence, single normal graph outside crossing boxes, inter- and intra-curve tube disjointness, one crossing per box with matching branch order, disjoint boxes | **soundness gate required** before treating certified polylines as exact (`arrange_chart`, atlas) |
| 9 | Proof + counterexample; sound hull = [min(b̂−δ), max(b̂+δ)]; de Casteljau bound γ_{4d}M + 4dη; interval de Casteljau preferred | atlas float hull needs padding or interval evaluation |
| 10 | Conditional proof: exactness needs only a total, deterministic, nondecreasing endpoint index; failure cases (c = 0/∞/NaN, non-finite boxes or indices, index overflow) need flat fallback | pin with test; add fallbacks |
| 11 | A tagged injective embedding exists (Declared/Assumed → Inconclusive) but only repackages; requirement monotonicity fails unless requirements are upward-closed; Evidence lacks refutation | keep authority axis; low payoff |
| 12 | Conditional proof of the volume identity (zero-area overlaps, or explicit coincident-face ownership); full Green formula with all four cell-edge terms; explicit example where omitting an edge term flips 1/2 → −1/2 | oracle sound only with complete edge terms and correct face ownership (CSG V6) |
| 13 | **Counterexample** (degree 1); sufficient replacement: interval-propagated Boehm insertion on exact dyadic inputs, interval α, hull of interval control points; NURBS via homogeneous coordinates with certified positive weight; tensor surfaces per direction | **production soundness gap**; replace pad constants with interval propagation |
| 14 | P2 ≡ P3, both total; **P1 counterexample** (decided wrong class); constructor must carry certified centre/radius enclosures (Hausdorff ≤ ‖ĉ−c*‖ + abs(R̂−R*)); classification reduces to fixed-degree polynomial signs with pair-specific degeneracy analysis (plane–sphere predicate degree 4) | one exact predicate engine; typed constructors kept |
| 15 | **Counterexample** to Hadamard form; forms (a)(b)(c) admissible (different widths); (d) weakens, does not unsound; review checklist given | audit all 11 sites against the checklist |
| 16 | Conditional construction of certified inversion (branch-and-bound + Krawczyk on ∇g + global exclusion; refuse boundary minima or add constrained cases); surface operations do **not** suffice for solid membership | CSG `Carrier` may extend `EnclosureSurface` for carrier-level operations; topology/membership stay in the topology layer |
| 17 | Proof (Bernstein–Descartes, unknown-sign coefficients ⇒ unresolved); dominance of exact isolation under compatible budgets; cost O(L d²) vs O(L d² M(B)) | one subdivision structure, selectable coefficient arithmetic, distinct reporting semantics |
| 18 | Proof: UNIQUE ⇒ ∃ X* ⊆ X₀ with exactly one zero; NOT uniqueness in X₀; NO_ROOT sound; exhaustive W* specified with coverage invariant and pairwise-separated output | **contract split required** (local / global / exhaustive); audit consumers |

### 13.2 Independently re-verified (exact arithmetic, 2026-10-14)

| Claim | Check | Result |
|---|---|---|
| TQ13.2 | P₀ = 2⁵³, P₁ = −2⁵⁴, knots [0,0,3,3], t = 1 | computed control point **1.0**, true value **0**, pad 2.84e−14 → padded hull **excludes** the curve. Production pads by the *output* hull magnitude (`HULL_PAD·(1 + max(abs(lo), abs(hi)))`), the same structure |
| TQ14.2 | n = (1, 2⁻²⁶, 0), c = (0,1,0), r = 2⁻²⁶ | interval h² − r² = **0** → "tangent"; exact Q = **−4.93e−32** → circle |
| TQ15.1 | J = [[1,1],[0,1]], b = (−¾, ¾), X = [−1,1]², Y = I | Hadamard form accepts; true root (−3/2, 3/4) ∉ X |
| TQ18.2 | W emulated in exact rationals (LIFO, midpoint bisection) | F = x² − ¼: **REFUSE** (see 13.3); F = x² − 1/9: **UNIQUE on [0.25, 0.5]** with the root −1/3 never examined — claim confirmed |

### 13.3 Corrections

1. **TQ3.1 (answer error).** The claimed IA-N1 overflow defect is not a
   defect: when RN(a + b) overflows to +∞ the exact sum exceeds maxFinite,
   so pred(+∞) = maxFinite is a valid lower bound (symmetric for −∞). The
   real arithmetic defect is IA-N2's NaN dropping (TQ3.3).
2. **TQ18.2 (question and answer error).** With F = x² − ¼ the zeros ±½ are
   dyadic, so midpoint bisection keeps each on a box edge; strict interior
   inclusion is then impossible and W refuses. The answer's sub-box
   [−¾, −¼] is not produced by midpoint bisection. The defect requires
   non-dyadic zeros; fixtures use x² − 1/9. The questions document's
   suggested example is superseded by this note.
3. **TQ16.2 (question scope).** "Membership classification" was read as
   solid membership, which surface operations cannot decide. The usable
   conclusion is carrier-level: inversion, transversality and regular
   tracing need only the enclosure interface plus Krawczyk.
4. **TQ14.4 (answer self-correction).** The plane–sphere predicate has total
   degree 4.

### 13.4 The architectural principle adopted

*Minimize the number of proof mechanisms, not the number of proof
obligations.* Three contracts that today's code conflates become explicit
result types of the single validator and its search policies:

| Contract | Statement | Produced by |
|---|---|---|
| **Local** | ∃! x ∈ B : F(x) = 0 | one-shot Krawczyk (the only certified primitive) |
| **Global** | ∃! x ∈ X₀ : F(x) = 0 | Local + certified exclusion of X₀ ∖ B, or a prior at-most-one certificate |
| **Exhaustive** | Z(F, X₀) = {x₁ … x_k}, each in a separated certified box | W* (complete search with coverage invariant) |

A consumer states which contract it requires; the type system rejects a
Local result where Global or Exhaustive is required. The same separation
applies to geometry: an accurate approximation does not certify topology
(TQ8), a numerical intersection does not certify the Boolean boundary
(TQ6, TQ12), and sampled validity does not certify completeness (TQ18).

### 13.5 New packets (tranche T5 — soundness confirmation and fixes)

Confirmation precedes every fix: each suspect is reproduced against the real
code with a fixture before any production change.

| ID | Kind | Work | Done when |
|---|---|---|---|
| **PZ-70** | fixture (read-only) | TQ13 degree-1 example against `EnclosureCurve::enclose` for `BSplineCurve` (point box and a narrow box around t = 1); same for NURBS and the surface hull | the fixture reproduces the exclusion, or proves production differs from the specification (recorded) |
| **PZ-71** | fixture (read-only) | TQ14.2: determine whether `Plane::normal()` can return ‖n‖² ≠ 1; run `analytic::plane_sphere` (and siblings) on the counterexample family | reproduction or a proof that normals are exactly unit in every constructor |
| **PZ-72** | fixture (read-only) | TQ18: `num::krawczyk` on x² − 1/9; trace each consumer (`contact/gff.rs`, `fid/rep.rs`, `tangency/exclude.rs`, `implicit2d.rs`, `bie/closure.rs`, `tangency/cascade.rs`) and record which contract it assumes | consumer table filled; every Global/Exhaustive assumption on a Local result listed |
| **PZ-73** | fix | atlas/oracle IA-N2 → non-finite-safe semantics (was PZ-40) | as PZ-40 |
| **PZ-74** | audit (read-only) | TQ15 checklist (§13.1 TQ15) over the 11 Krawczyk sites | per-site table: matrix product, centre at m, Jacobian over the box, isotone arithmetic, strict comparison against the original box |
| **PZ-75** | fix (after PZ-70) | interval-propagated Boehm insertion (exact dyadic knots, interval α, interval control points, hull without heuristic pad); NURBS homogeneous form with certified positive weight; tensor surfaces per direction. Replaces the 7 `HULL_PAD` constants and 3 `hull_interval` copies (supersedes PZ-61) | §3 baselines: only refusals added or enclosures widened; no certified result lost (report every changed verdict) |
| **PZ-76** | fix (after PZ-71) | analytic classification by exact predicates (TQ14.1); constructors emit certified centre/radius enclosures (TQ14.3) | STEP + census differential: every changed classification listed and confirmed by the exact predicate |
| **PZ-77** | fix (after PZ-72) | contract split in `num::krawczyk`: `Local(box)` result carrying the certified box; `Exhaustive` via W*; consumers migrated to the contract they require | every consumer compiles only against its required contract; PZ-72 table closed |
| **PZ-78** | fix | TQ8 topology gate for `arrange_chart` (and recorded for the atlas oracle): conditions 1–6 of the TQ8.1 resolution checked, refuse otherwise | sweep-face census: every newly refused face listed |
| **PZ-79** | fix | TQ9: atlas float Bernstein hull padded by its error bound or replaced by interval de Casteljau | oracle self-tests: intervals contain previous values |

The T5 fixes are **soundness changes**, not E0–E2 refactors: they may add
refusals or widen enclosures, and each records every changed verdict
against the §3 baselines. A fix that *removes* a certification on a baseline
input is a regression to investigate, not an expected outcome.

### 13.6 Revised impact

| Area | Earlier estimate | After resolution |
|---|---|---|
| Krawczyk (TQ1/2/15) | −0.6k to −0.9k | **−0.6k to −0.8k** (confirmed; E3) |
| Interval backend (TQ3) | −1.0k to −1.8k | **−1.0k to −1.5k** after PZ-73 (conditions in §13.1) |
| Analytic pairs (TQ14) | −1.5k to −2.0k | **−1.0k to −1.5k** (typed constructors kept) |
| Coincident atoms (TQ6) | −1.1k | **−1.1k**, with a small membership step added in CSG |
| Root isolation (TQ17) | −0.2k to −0.3k | **−0.2k** |
| Arrangements (TQ7) | −0.3k to −0.8k | **−0.2k to −0.5k** (postcondition required) |
| Evidence algebra (TQ11) | −0.5k to −1.0k | **~0** (representation only; deprioritized) |
| CSG carrier code avoided (TQ16) | 1.5k to 2.5k | **~1.5k** (carrier-level scope) |
| Soundness additions (TQ8, 13, 18, 9) | +0.3k to +1.0k | **+0.6k to +1.3k**, partly offset by PZ-75 replacing the pad/hull duplicates |
| **Net** | — | **≈ −3.5k to −5k existing lines, ~1.5k future lines avoided, four suspected production soundness defects confirmed or refuted by fixture** |

Concept counts after the scheduled and resolved work: Krawczyk operators
11 → 1 (with Local/Global/Exhaustive contracts), interval semantics 4 → 1,
analytic classifiers 3 → 1 predicate engine, selection rules → T2 only,
spline enclosure padding constants 7 → 0.

### 13.7 Owner decisions (added)

- **O8** Doctrine D4: add W (search) as a fourth subdivision carve-out, or
  restrict W to callers that supply a candidate and an at-most-one
  certificate (TQ4).
- **O9** Ordering of T5 relative to the CSG program: PZ-70, PZ-71, PZ-72,
  PZ-74 are read-only and can run now; PZ-75 and PZ-77 touch production
  enclosure/solver code used by the CSG R2 path and should land before CSG
  Wave 4.
