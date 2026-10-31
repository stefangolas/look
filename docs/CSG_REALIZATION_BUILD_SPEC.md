# CSG realization build spec — one path from recorded tree to certified solid

*Amended 2026-10-27: **§16 Graded realization** (owner decision) —
certification is reported as coverage, not a gate on construction.*

*Amended 2026-10-31: **§19 Path to the monocoque render** — the remaining
packets merged, each with its theorem, its measurement gates and its odds;
the many-solid propagation lemma; the curved result-face contract.*

*Amended 2026-10-30: **§18 Plan check against the geometry map** — five
corrections from GM-1's measurements (R4 grading, curved result, T0(b) in
R1, the G-line refresh, the cut reference). §18 supersedes the §16.3/§16.4
rows it names.*

*Amended 2026-10-30: **§17 Survey the geometry first** (owner decision) — every
row and every new stage starts from a constitutive measurement of its input
geometry, independent of the pipeline, before any construction packet.*

*Drafted 2026-10-14 at HEAD `1ffd247c` (integration/kernel-bg). Status:
**PROPOSED — needs the owner decisions in §12 before any packet dispatches.**
Machine-readable map: `loop/assembly/realize.yaml` (all links `planned`).
Governing theory: `docs/CONSTRUCTIVE_GEOMETRY_KERNEL_SPEC_V2.md` (doctrines
D1–D9, evidence algebra §2, refusal taxonomy §17). This spec is the explicit
owner decision ORCHESTRATOR §9 ("Typed pipelines") requires before a program
already under way adopts the typed-pipeline pattern.*

*Audience: packet authors, workers, and an external auditor with the repo but
no session memory. §1 defines every codebase term used afterwards.*

---

## 0. How to use this document

- **First, read §17 and the row's geometry map** (`loop/geomap/<row>.json`).
  No packet is authored against a row or stage whose geometry has not been
  surveyed; the theorem a packet quotes is checked against what the survey
  says the input actually is.
- **Packet authors** copy a packet block from §10 into `loop/packets/<ID>.md`,
  add the five ORCHESTRATOR sections for row-targeted packets, and quote the
  theorem (§4) and checker (§5) the packet implements. A packet that cannot
  name its theorem and its map link is out of scope for this program.
- **Workers** need §2 (philosophy, short), the theorem and checker their
  packet names, the type signatures in §3, and the gates in §7.
- **Auditors** start at §1 (context), §2 (diagnosis evidence in §2.2), §4
  (theorems), §6 (refusal epistemics), §13 (audit questions).

Normative words: **MUST** / **MUST NOT** are enforced by a gate in §7;
**SHOULD** is reviewed at adjudication.

---

## 1. Context and glossary

| Term | Meaning |
|---|---|
| **look** | Native GLB/STL/STEP screenshot executable. The kernel below feeds it. |
| **truck** (fork) | Vendored Rust B-rep kernel under `vendor/truck/` (crates: `truck-geometry`, `-topology`, `-modeling`, `-meshalgo`, `-shapeops` (Booleans, 26k lines), `-certified` (interval/certified numerics and intersection, 121k), `-evidence`, `-epistemics` (the C1 evidence-layer shim; serde-only, bottom of the graph), `-base` (contains the **frozen** `truck_base::evidence`)). |
| **truck123d** | The bridge crate (53k lines): deserializes a recorded tree, drives the kernel, exposes it to Python via pyo3 (`python.rs`, `marshal.rs`). Main file `src/bd_bridge.rs` (33k lines). |
| **door** | `corpus/ttc/door.py`: a Python shim imitating the build123d API. Unmodified corpus scripts run against it; it records operations into a tree and calls truck123d (`bd_facts`, `bd_stl`). |
| **corpus row** | One real CAD script run through the door (e.g. `f1/monocoque`). Rows are the real-data acceptance tests. |
| **recorded tree** | `TreeNode` (`bd_bridge.rs:760`): `Part{PartSpec}` (a `SolidSpec` recipe + placement), `Boolean{BooleanNode{mode,a,b}, placement}`, `Group{children,label,color}`, `Fillet{FilletNode}`, `SkipMarker`. |
| **SolidSpec** | The closed set of leaf recipes (`bd_bridge.rs:287`): Box, Cylinder, Cone, Sphere, Torus, Lathe, SectionLathe, Prism, SectionPrism, TrimPrism, Loft, Member. |
| **facts** | Scalar answers about a node: volume, bbox, face count, validity. Owner rule: volume is **reported, never a gate**. |
| **pipeline map** | `loop/assembly/<name>.yaml`: links (caller→callee symbol pairs) with a `seam` (types) and `post` (observable). `loop/assembly/check.py` computes levels 0 declared, 1 exists, 2 statically called; 3 executes on fixture, 4 does its job on real data, 5 outcome are run-derived. A pipeline's level is its weakest link. |
| **packet / ledger / verify** | The autobuild loop (`loop/ORCHESTRATOR.md`): orchestrator authors packets (scoped work orders with `write_allow`), workers implement, `loop/verify.py` gates, `loop/LEDGER.jsonl` records outcomes. |
| **in-session edits** | Owner-authorized direct kernel editing on a named branch when `loop/IN_SESSION_EDITS` exists (AGENTS.md); used for design-heavy, cross-crate work. |
| **census** | `loop/scripts/census_row_driver.py`: builds the release pyd, runs one row twice under `LOOK_TRACE=1`, archives `loop/results/<ID>.json`. |
| **stitcher** | `truck123d/src/stitch.rs`: builds a closed truck `Solid` from a recipe's extracted patch rows. |
| **membership funnel / atlas** | A second certified engine inside truck123d (`bd_bridge.rs` inline `mod membership`, lines 5853–29694, ~24k; plus `src/atlas/`, ~41k) that computes Boolean *volume* by flux over patch cells. |
| **P1–P5** | `truck_epistemics::PropertyId`: P1 valid solid, P2 decided interaction topology, P3 backward fidelity, P4 measurements (never gating), P5 tessellation. |

Spec doctrines used here: **D1** fail closed; **D2** identity is never
coordinates; **D3** preserve authored knowledge; **D6** provenance is not
proof; **D7** one witness per intersection branch; **D9** no welding/healing
on the constructive path; **§2** one evidence vocabulary, Inconclusive is not
Disproven; **§17** the closed refusal taxonomy.

---

## 2. Philosophy, and the evidence that motivates it

### 2.1 Philosophy (binding)

1. **Denotation first.** Every representation is a mathematical object with
   a stated meaning; code implements the meaning.
2. **One path.** Exactly one function maps a tree to an accepted object or a
   refusal. Alternative derivations exist only as test oracles.
3. **One theorem, one implementation, one independent checker.**
4. **Topology is authored or content-addressed, never measured** (D2, D3).
5. **Refusals are sound statements about evidence** — stage, inputs, kind,
   strength; never erased, relabelled, or client-written.
6. **Observe only what exists.** Facts are functions of realized objects;
   estimates are a different type.
7. **The real row is the test.** Progress = the first stage the real row does
   not pass, moved forward.
8. **Structure by meaning.** A file's purpose is one sentence naming its stage
   or theorem; comments state invariants, not packet history.

### 2.2 Diagnosis (measured at `1ffd247c`; each item re-derivable)

| # | Finding | Re-derive with |
|---|---|---|
| E1 | ~650 packets authored, ~520 landed; mono-construct pipeline at level 1, 5/8 links built-not-called | `python loop/assembly/check.py --all` |
| E2 | Four mono censuses refused at four different sites, all **outside** contact/split/classify: facts-volume funnel (BC-090-RUN2), grouped-fuse volume (BO-SWEEP), door's faked face count (BO-070-RUN1), stitcher with cause erased (FACTS-ROUTE-1-RUN1, `mesh.rs:387` `map_err(\|_\| …)`) | `loop/results/*.json` → `runs[0].stderr_full`, `envelope_refuse` lines |
| E3 | Selection rule implemented 5×: `shapeops/boolean/mod.rs::{extract,fragment_decision}`, `shapeops/boolean/classify.rs::material_state_keep`, `truck-certified/tangency/arrange.rs::extract`, `bd_bridge.rs::nary_material_state_keep` (dead, `u8` ⇒ n≤8), `membership::compound_indicator` | `git grep` the names |
| E4 | 68 distinct `*Refusal*` types, ≥4 evidence vocabularies | `git grep -nE "pub (enum\|struct) [A-Za-z]*Refusal"` |
| E5 | ~70 boolean-handling functions in truck123d; three near-copy mesh walks (`append_node_mesh`, `_cached`, `collect_node_payloads`); a facts walk that calls the emit walk (`materialize_fuse_base`) | `bd_bridge.rs`, `bd_bridge/mesh.rs` |
| E6 | Stitcher interns vertices within τ_col = 0.1 mm (D2/D9 violation) although loft adjacency is authored (D3); never run on real lofts before census (`BO-030.json`: "real tier deferred") | `stitch.rs` `Stitcher::intern`; `loop/results/BO-030.json` |
| E7 | `assemble.rs::boolean` returns `unsupported()` unconditionally on spline traces — the cut that islands L3–L5 | `vendor/truck/truck-shapeops/src/boolean/assemble.rs:98-105` |
| E8 | Scripts query intermediates eagerly (`obox`, `is_valid_shape`, `_n_faces`) — why a facts-without-realization path grew | `corpus/ttc/trees/f1/src/lib/mono_tub.py:515-532, 696-726` |
| E9 | Refusal fields `phase`/`carrier` are client constants (`door.py:163-166, 2752-2753`); census never compares refused runs for determinism (`census_row_driver.py::derive_verdict`) | the cited lines |
| E10 | ~34k test lines exercise routes this spec deletes; ~67k exercise membership/atlas | `git grep -l` over `truck123d/tests` |

**Root cause.** No executable definition of what a Boolean *means*. Each
tree shape realization could not handle grew a route that answered questions
without realizing; the routes then needed coordination and instrumentation.

---

## 3. Representation (normative types)

Placement: §8. All types below are the seam types of `realize.yaml`. Fields
are private; constructors are visible only to the producing stage (ORCHESTRATOR
§9.1), so a value of a seam type proves its producer ran.

```rust
// ---------- syntax (truck123d::csg) ----------
pub struct NodeId([u8; 32]);            // BLAKE3 of the canonical encoding of the normalized subtree

pub enum Csg {
    Leaf     { id: NodeId, recipe: Recipe, place: Placement },   // placement folded into leaves
    Op       { id: NodeId, f: BoolFn, args: Vec<Csg> },          // n-ary; leaves of f index args' leaves
    Compound { id: NodeId, label: Option<String>, color: Option<String>, members: Vec<Csg> },
}
pub struct Placement { m: Affine3, det_sign: i8 }                // det_sign ∈ {+1,-1}
pub enum Recipe { /* = SolidSpec variants */ ..., Filleted { base: Box<Recipe>, edges: Vec<AuthoredEdgeRef>, r: f64 } }

// ---------- Boolean function and signatures (truck_shapeops::boolean) ----------
pub struct BoolFn(Expr);                 // Expr ::= Var(u32) | Not(Expr) | And(Vec) | Or(Vec)
impl BoolFn { pub fn eval(&self, bits: &Signature) -> bool; pub fn arity(&self) -> usize; }
pub struct Signature(SmallVec<[u64; 1]>);// n bits; replaces SideState (n=2 is the existing two-bit case)

// ---------- semantics: seam types, one producer each ----------
pub struct LeafSolid  { id: NodeId, solid: Solid, provenance: FaceProvenance }      // R1 producer: build_leaf
pub struct Contacts   { traces: Vec<CertifiedTrace>, tier: Exhaustiveness }         // R2: nary_contact
pub struct Fragments  { complex: FragmentComplex }                                   // R3: nary_split
pub struct Signatures { minus: Vec<Signature>, plus: Vec<Signature> }               // R4: nary_classify
pub struct Selected   { kept: Vec<(FragmentId, Orientation)> }                     // R5: nary_select
pub struct Realized   { id: NodeId, solid: Solid, provenance: FaceProvenance, cert: StageCerts } // R6: nary_assemble

// ---------- observation (truck123d::observe) ----------
pub struct Facts { bbox: Interval3, volume: Interval, faces: u32, valid: ClaimVerdict<(), Violation, Reason> }
pub struct Bound { bbox: Interval3, volume: Interval }   // from the tree; MUST NOT convert to Facts
```

**Normalization** `normalize_tree: &TreeNode -> Result<Csg, Refusal>` is total
on well-formed trees and pure:

- N1 flattens a same-mode `Boolean` chain into one `Op` (union ⇒ `Or`,
  intersect ⇒ `And`, subtract `a − b₁ − … − bₖ` ⇒ `a ∧ ¬b₁ ∧ … ∧ ¬bₖ`);
  a mixed-mode nesting composes `Expr`s, so **every** `Op` subtree with only
  `Op`/`Leaf` descendants becomes ONE `Op` over its leaves.
- N2 pushes every `placement`/mirror down to leaves (T1).
- N3 rewrites `Fillet{base: Part}` to `Recipe::Filleted`; `Fillet` of a
  non-leaf is `Refusal{backing: NotBuilt, kind: NotBuilt{link: "R0-normalize"}}`.
- N4 keeps `Group` as `Compound` (decision O1, §12).
- N5 computes `NodeId` bottom-up over the canonical encoding (sorted map
  keys, f64 by bit pattern, leaf order as recorded).
- After N1–N5 **no code inspects nesting depth**; the predicates
  `is_fold_chain`, `fold_operands`, the depth-1 checks and the chain/grouped
  routing have nothing to decide.

---

## 4. Theorems (the grounding; each has exactly one implementation)

Notation: leaves L₁…Lₙ are regular closed sets in ℝ³ (each = closure of its
interior, bounded by a closed orientable 2-manifold). χ(p) = (1_{L₁}(p), …,
1_{Lₙ}(p)) ∈ {0,1}ⁿ. reg S = closure(interior S).

**Definition (denotation).** ⟦Leaf⟧ = the solid its recipe bounds, placed.
⟦Op f (L₁…Lₙ)⟧ = reg{ p : f(χ(p)) = 1 }. ⟦Compound⟧ = the list of member
denotations (not their union; O1).

**T0 — Authored leaf topology.** A recipe determines an abstract cell complex
K (vertices, edges, faces with incidences and orientations) and, per face, a
certified patch map. If (a) every edge of K is incident to exactly two faces
with opposite induced orientation, (b) each shared edge's geometry is
constructed **once** and referenced by both faces (D7 one witness), and (c)
the patch maps are regular on face interiors, then the realized boundary is a
closed oriented 2-manifold with Euler characteristic χ(K). *Proof sketch:*
(a) is the combinatorial closed-manifold condition; (b) makes edge
coincidence an identity, not a tolerance (D2); (c) excludes interior
degeneracy. *Consequence:* leaves are built from K, never by welding (D9).
*Implementation:* `build_leaf` (R1). *Checker:* `check_leaf`.

**T1 — Placement commutes.** For bijective affine A, A(reg op(X,Y)) =
reg op(AX, AY). If det A < 0, face orientations reverse. *Proof:* bijective
continuous maps commute with closure, interior and set operations.
*Implementation:* N2 in `normalize_tree` + orientation flip in `build_leaf`.
*Checker:* signed volume > 0 and Euler characteristic preserved (`check_leaf`).

**T2 — n-ary selection.** Let 𝒜 be the arrangement of ⋃ᵢ ∂Lᵢ and F an open
2-cell of 𝒜. On F the set I(F) = {i : F ⊂ ∂Lᵢ} is constant, and χ is
constant on each side of F near F, with values σ⁻, σ⁺ ∈ {0,1}ⁿ differing
exactly on I(F). Then F ⊂ ∂⟦T⟧ ⇔ f(σ⁻) ≠ f(σ⁺), and the outward normal of
⟦T⟧ on F points to the side where f = 0. *Proof sketch:* for p ∈ F take a
ball B split by F into half-balls B⁻, B⁺ on which χ ≡ σ⁻, σ⁺. If
f(σ⁻) ≠ f(σ⁺), one half is in {f(χ)=1} and the other is not, so p is a
boundary point of the regularized set; if equal, B∖F lies entirely inside or
outside, so after regularization p is interior or exterior. |I(F)| ≥ 2 covers
coincident faces; cells with f(σ⁻) = f(σ⁺) (internal walls, dangling faces)
are removed — regularization needs no separate step. *Consequences:* binary
Booleans are n = 2; chains, folds and the grouped fuse are the same
computation; only leaves are ever made into solids. *Implementation:*
`nary_select` (R5) — the ONLY selection-rule implementation. *Checker:*
exhaustive comparison against brute-force set semantics for n ≤ 4 and all
f (property test), and `check_selected` (every kept fragment satisfies the
inequality; every dropped one violates it).

**T3 — Signature propagation.** Let G be the graph whose nodes are 2-cells of
𝒜 and whose edges are 1-cells of 𝒜 shared by two 2-cells of the same ∂Lᵢ.
Crossing a 1-cell e lying on ∂Lⱼ for j ∈ J(e) (J(e) supplied by the contact
certificate; |J(e)| = 1 when transversal) flips exactly the bits J(e) of both
σ⁻ and σ⁺. Hence on each connected component of G, one certified seed
(σ⁻, σ⁺ at one point) determines all signatures. *Proof sketch:* membership
in Lⱼ changes only across ∂Lⱼ; along a path on ∂Lᵢ the only boundaries
crossed are those containing e. *Consequence:* classification needs one
certified point-membership test per component, each a **single-leaf** query
(no Boolean). *Implementation:* `nary_classify` (R4). *Checker:*
`check_signatures`: every cycle in G has zero net flip per bit (parity), every
seed is certified, and σ⁻, σ⁺ differ exactly on I(F) (T2's hypothesis).

**T4 — Oracle soundness.** At any p where each leaf's membership is
certified, p ∈ ⟦T⟧ ⇔ f(χ(p)) = 1. *Proof:* definition, p off the measure-zero
boundary. *Consequence:* `inside(realize(T), p) == eval(T, p)` is a complete
pointwise test independent of realization. *Implementation:* `csg::eval`.
*Use:* V1 (§9).

**T5 — Strategy equivalence.** ⟦Op f⟧ is invariant under any rewriting of
f that preserves its truth table; in particular an n-ary union equals any
binary fold of it. *Use:* incremental (binary-fold) evaluation MAY be used for
cost; it MUST produce a `Realized` whose oracle answers equal the one-shot
evaluation's (V2). No separate route may exist for it.

**T6 — Facts.** For `Realized` R with oriented closed boundary,
vol(R) = ⅓ ∮ x·n dA (divergence theorem) evaluated with interval enclosures
of the face integrals; bbox = hull of certified face enclosures; faces =
|faces(R)|; valid = conjunction of the R6 postconditions. *Implementation:*
`facts_of_realized` (R7). Facts take `&Realized` only.

---

## 5. Stages: contracts and checkers

Each stage has signature `fn(&In) -> Result<Out, Cause>` — **stages return
`Cause`, not `Refusal`**; only the combinator `stage_run` (§6) builds a
`Refusal`, filling `stage` and `node`. Each stage has an independently
written `check_*: fn(&Out, &In) -> ClaimVerdict<(), Violation, Reason>` run by
`stage_run` under `LOOK_TRACE` and always in tests.

| Link | Stage fn | In → Out | Theorem | Checker postcondition | Property |
|---|---|---|---|---|---|
| R0-normalize | `normalize_tree` | `TreeNode → Csg` | N1–N5, T1 | round-trip: `eval(normalize(t), p) == eval_tree(t, p)` on sampled p (tree-level evaluator over leaves) | — |
| R1-leaf | `build_leaf` | `(Recipe, Placement) → LeafSolid` | T0, T1 | closed, oriented, Euler char = χ(K), signed volume > 0, membership agrees with `membership::classify_point` on the recipe's patches at N points | P1 |
| R2-contact | `nary_contact` | `[LeafSolid] → Contacts` | spec S0–S5, §9 | every broadphase-overlapping face pair has a certified trace set with stated exhaustiveness tier; traces carry J(e) | P2 |
| R3-split | `nary_split` | `([LeafSolid], Contacts) → Fragments` | spec S9 | fragments partition each face; every 1-cell used exactly twice with opposite orientation within each ∂Lᵢ | P2 |
| R4-classify | `nary_classify` | `(Fragments, [LeafSolid]) → Signatures` | T3 | cycle parity zero; seeds certified; σ⁻ ⊕ σ⁺ = 1_{I(F)} | P2 |
| R5-select | `nary_select` | `(BoolFn, Fragments, Signatures) → Selected` | T2 | inequality holds on kept, fails on dropped | P2 |
| R6-assemble | `nary_assemble` | `(Fragments, Selected) → Realized` | spec S10 | closed, manifold, oriented; homology gate (`shapeops/src/gates/homology.rs`) | P1 |
| R7-observe | `facts_of_realized` | `&Realized → Facts` | T6 | volume interval ⊂ [0, Σ leaf volume upper]; bbox ⊂ hull of leaf bboxes for union, ⊂ base bbox for difference | P4 |
| R8-tessellate | `tessellate_realized` | `&Realized → Mesh` | — | every face meshed or refusal `ConstructRefused`; watertight edge sharing (spec §4.5) | P5 |
| R9-marshal | `bd_realize` | `Result<_, Refusal> → Python` | §6 R5 | unknown keys survive round-trip; `kernel.*` never written by Python | — |

**Carrier dispatch is local.** Surface-kind differences (analytic, B-spline,
rational, swept/spine-frame) appear **only** inside R2 and inside the leaf
point-membership query, behind one trait:

```rust
pub trait Carrier {
    fn eval(&self, u: f64, v: f64) -> Point3;
    fn jet(&self, u: f64, v: f64, order: u8) -> Jet;
    fn enclose(&self, uv: IBox2) -> IBox3;          // certified range enclosure
    fn invert(&self, p: Point3, hint: Option<(f64,f64)>) -> ClaimVerdict<(f64,f64), (), Reason>;
    fn class(&self) -> CarrierClass;                // for R2's residual-family dispatch only
}
```

R3–R6 MUST NOT match on surface kind. (Today `assemble.rs` branches on
`SpineFrameSurface` and returns `unsupported()` on spline traces — E7.)

---

## 6. Refusal epistemics

```rust
// truck_epistemics::realize  (new module; truck_base::evidence stays frozen)
pub struct Refusal {
    stage:    Stage,                     // = map link id (R0..R9); set by stage_run only
    node:     NodeId,
    leaves:   SmallVec<[LeafRef; 2]>,    // (NodeId, Option<AuthoredFaceId>)
    backing:  Backing,
    kind:     RefusalKind,               // spec §17 + the §6.3 amendments; closed
    property: PropertyId,                // = property_of(stage); P4 refusals never gate
    evidence: Evidence,                  // residual, IBox, failed predicate, causes: Vec<Cause>
    partial:  Option<PartialResult>,
}
pub enum Backing { Disproven, Inconclusive, NotBuilt }
pub fn stage_run<I, O>(stage: Stage, node: &NodeId, input: &I,
                       f: impl FnOnce(&I) -> Result<O, Cause>,
                       check: impl FnOnce(&O, &I) -> ClaimVerdict<(), Violation, Reason>)
    -> Result<O, Refusal>;
```

### 6.1 Rules (each gated in §7)

- **E-R1 Three backings, never unified.** `Disproven`: the property provably
  fails, witness attached. `Inconclusive`: a certificate failed; budget,
  reframe or escalation may succeed (spec §2 rule 3). `NotBuilt`: no theorem
  or code covers this input class (ORCHESTRATOR §9.4's `NotBuilt{link}`) —
  it says **nothing** about the geometry. Today's `NonCanonicalCarrier` on a
  stitch failure and `unsupported()` on spline traces are `NotBuilt`
  misreported as geometry.
- **E-R2 Causes chain, never replace.** A stage wraps an inner error as
  `Cause::Inner(Box<dyn CauseInfo>)` with its `Debug` rendering; `map_err(|_|`
  is forbidden in scope.
- **E-R3 Kind is closed.** A failure fitting no kind is a spec gap: amend
  §17 (via §6.3) or use `NotBuilt`. Never map to the nearest existing kind.
- **E-R4 Only `stage_run` constructs `Refusal`.** Stages return `Cause`.
  `Refusal` has no public constructor outside `truck_epistemics::realize`.
- **E-R5 Two namespaces at the Python boundary.** The payload is
  `{"kernel": <Refusal>, "client": {"verb", "call_site", "label"}, "extensions": {…}}`.
  Python writes only `client`. Round-trip with an unknown key is tested at
  every marshal site.
- **E-R6 Determinism.** `Refusal` is memoized by `NodeId` with the result;
  a repeated query returns the identical refusal.
- **E-R7 Exhaustive matches.** No wildcard arm when matching `RefusalKind`,
  `Backing`, `Cause` or `Stage` (ORCHESTRATOR §9.7).
- **E-R8 Recoverability is a property of the backing, not of the caller.**
  Only `Inconclusive` may be retried; `Disproven` and `NotBuilt` are final for
  the input.

### 6.2 Legacy vocabularies

The 68 existing refusal types become stage-local `Cause` variants
(conversion packets RZ-53x). `truck_base::evidence::Refusal` (frozen) and
`truck_epistemics::LocatedRefusal` get total `From` conversions into `Cause`,
each tested on every variant.

### 6.3 Required §17 amendments (owner decision O4)

| Kind | Backing | Raised by | Meaning |
|---|---|---|---|
| `NotBuilt { link }` | NotBuilt | any stub | stage or input class unimplemented |
| `LeafComplexInvalid` | Disproven | R1 | recipe's cell complex fails T0(a) |
| `LeafPatchIrregular` | Inconclusive | R1 | T0(c) regularity not certified |
| `ClassificationParity` | Inconclusive | R4 | T3 cycle parity nonzero ⇒ a contact trace is missing (R2 incompleteness surfaced) |
| `SeedUncertified` | Inconclusive | R4 | no certified seed on a component |
| `AssemblyNonManifold` | Disproven | R6 | kept fragments do not close |

---

## 7. Gates (enforceable; each is code, not review)

| Gate | Enforces | Mechanism | Lands in |
|---|---|---|---|
| G1 stage list | map ⇔ code | test: `realize::STAGES` equals `realize.yaml` link ids in order | RZ-12 |
| G2 theorem registry | one theorem, one impl, one checker | each implementation carries exactly one `// @theorem Tk` and each checker one `// @check Tk` in production code; `loop/assembly/check.py --theorems` (new) fails on count ≠ 1 per theorem or a map `theorem:` without a matching tag | RZ-13 |
| G3 seam types | path composed | seam types have private fields + producer-only constructors; `Facts` constructible only from `&Realized`; no `From<Bound> for Facts` | RZ-11/12 |
| G4 no erasure | E-R2 | `verify.py` source check: no `map_err(\|_\|` / `.ok()?` on a `Result<_, Cause\|Refusal>` in scope paths | RZ-13 |
| G5 refusal construction | E-R4 | `Refusal` fields private, constructor `pub(in crate::realize)` | RZ-10 |
| G6 exhaustive matches | E-R7 | `#![deny(clippy::wildcard_enum_match_arm)]` in `realize/`, `csg/`, `shapeops::boolean::nary*`; source-check fallback if the lint misses nested `Result` arms | RZ-13 |
| G7 no test forks | I6 | `verify.py`: no `#[cfg(test)]`/`#[cfg(not(test))]` on items in `realize/`, `csg/`, `observe/` | RZ-13 |
| G8 dead code | islands | `#![deny(dead_code)]` + stage fns `pub(crate)` in owning modules (ORCHESTRATOR §9.6) | RZ-12 |
| G9 file ratchet | size | `loop/file_ratchet.json` baseline; no tracked file grows; new files ≤ 1,500 lines | RZ-13 |
| G10 oracle | correctness | census: any `constructed` row runs V1; a mismatch sets verdict `oracle_mismatch` | RZ-32 |
| G11 determinism | E-R6 | census compares both runs' full records minus timing, **including refused runs** | RZ-32 |
| G12 progress | the readout | census records `first_unpassed_stage`; a packet on this program records before/after in its ledger row and is labelled `infrastructure` if unchanged | RZ-32 |
| G13 namespaces | E-R5 | round-trip tests at every marshal site; door test that `kernel.*` keys are never assigned in Python | RZ-21 |

---

## 8. Code organization

```
vendor/truck/truck-epistemics/src/realize.rs        Stage, Backing, Refusal, Cause, stage_run, property_of   (≤ 800)
vendor/truck/truck-shapeops/src/boolean/
    boolfn.rs        BoolFn, Expr, Signature (generalizes BoolOp/SideState)                                  (≤ 400)
    nary.rs          realize_nary: R2→R6 composition only                                                      (≤ 300)
    contact.rs       nary_contact (R2) + Carrier trait use                                                     (≤ 1,500)
    nsplit.rs        nary_split (R3)                                                                           (≤ 1,500)
    nclassify.rs     nary_classify (R4, T3)                                                                    (≤ 1,200)
    select.rs        nary_select (R5, T2) — THE selection rule                                                 (≤ 300)
    nassemble.rs     nary_assemble (R6)                                                                        (≤ 1,200)
    checks.rs        check_* for R2–R6 (written independently of the stages)                                  (≤ 1,200)
truck123d/src/csg/      ir.rs, normalize.rs (R0), id.rs, eval.rs (T4)                                         (≤ 1,500 total)
truck123d/src/realize/  mod.rs (realize_csg, memo, STAGES), leaf/{mod,analytic,lathe,prism,loft,member,fillet}.rs (R1)
truck123d/src/observe/  facts.rs (R7, T6), mesh.rs (R8), bound.rs
truck123d/src/python.rs bd_realize (R9)
```

The existing binary `boolean()` (`assemble.rs:73`) stays until RZ-50 and is
then expressed as `realize_nary` with n = 2 (T5).

### 8.1 File dispositions

| Disposition | Files (lines) |
|---|---|
| **Deleted** (RZ-51x) | facts walk + estimators + fuse/chain routing in `bd_bridge.rs` (`facts_boolean_bracket`, `tree_boolean_bracket`, `*_budget_bracket`, `boolean_fold_volume`, `fuse_nary`, `boolean_chain`, `materialize_fuse_base`, `resolve_fuse_base`, `dispatch_boolean`, …); duplicate walks in `bd_bridge/mesh.rs` (2.5k); `probe_tub.rs` (2.5k); `stitch.rs` (0.4k, replaced by R1); `*_diag` emitters superseded by `stage_run` records; 4 of 5 selection-rule copies |
| **Moved whole, then DELETED** | `mod membership` (24k) → `truck123d/src/oracle/membership.rs` (RZ-01); `src/atlas/*` (41k) likewise — both DELETED by RZ-54 after the V6 validation window (owner D3 2026-10-15: no dev-only volume oracle; golden volumes of existing parts banked during the window) |
| **Restructured by stage** | `shapeops/boolean/{split,classify,assemble}.rs` (11k) → §8 files as the n-ary path replaces them; the winning SSI engine's files (RZ-42) |
| **Split** | `door.py` (5.7k) → `door/api.py` (build123d look-alike), `door/record.py` (op recording), `door/kernel.py` (kernel calls, refusal namespace) (RZ-55) |
| **Untouched** (ratchet only) | `meshalgo/tessellation/triangulation.rs` (17k), STEP import, `truck-certified/formal/*`, `truck-evidence/fid/*`, renderer |

---

## 9. Verification

| ID | Check | Where |
|---|---|---|
| V1 | Oracle (T4): sample N points uniform in `Bound` + points within δ of each ∂Lᵢ; assert `inside(realized, p) == eval(T, p)` where both sides are certified; uncertified samples are counted, not asserted | `truck123d/tests/realize_oracle.rs`; census G10 |
| V2 | Laws: commutativity, idempotence (A∪A, A∩A), A∖A = ∅, De Morgan, n-ary = binary fold (T5), T1 under mirrors, inclusion–exclusion on certified volume intervals (intervals must intersect) | `truck123d/tests/realize_laws.rs` (proptest on analytic leaves) |
| V3 | Stage checkers on every real-row execution under `LOOK_TRACE`; map level 4 := checker passes on the real row | `stage_run` |
| V4 | Refusal ⇒ fixture: `stage_run` with `LOOK_FIXTURE_DUMP=<dir>` serializes the failing stage's input to `<dir>/<stage>/<NodeId>.json`; a generated test loads it and asserts the stage passes | RZ-12 |
| V5 | Census determinism incl. refused runs (G11) | RZ-32 |
| V6 | Cross-engine volume: the membership funnel's certified volume interval MUST intersect `Facts.volume` on every constructed row — runs only while the funnel exists (RZ-50 → RZ-54; owner D3 2026-10-15 resolves the endgame as deletion, golden volumes banked during the window) | RZ-50 |

---

## 10. Packets

Conventions: ID prefix `RZ-`. `class: design` ⇒ in-session (owner scope in
`loop/IN_SESSION_EDITS`); `class: mechanical` ⇒ packet loop. Every packet
quotes its `links`, `theorem`, `checks`, and records `first_unpassed_stage`
before/after on the mono row (G12). Row-targeted packets add the five
ORCHESTRATOR sections. Line budgets include tests.

### Wave 0 — unblock (parallel: 2)

**RZ-00 — Recover the stitcher's cause; dump real leaf fixtures.** class:
mechanical. write_allow: `truck123d/src/stitch.rs`, `truck123d/src/bd_bridge/mesh.rs`,
`truck123d/tests/rz00_stitch_cause.rs`. links: R1 (precondition). Task: carry
`StitchRefusal` (`{:?}`) and the extractor's error (`stitch.rs:381`) into the
`envelope_refuse!` detail; under `LOOK_FIXTURE_DUMP` write each refused
operand's `SolidSpec` JSON. Done-when: mono census stderr names a
`StitchRefusal` variant and the skin/cavity loft fixtures exist under
`loop/fixtures/realize/leaf/`. Outcome table: (a) `Solid`/`Shell` ⇒ topology
(T0(a)/(b)) — RZ-22d's design holds; (b) `Patch(i)`/`Face(i)` ⇒ geometry
(T0(c)) — RZ-22d starts from patch regularity; (c) `Extraction` ⇒ recipe
extraction — inspect `boundary.rs::extract_local_patches`. ≤ 300 lines.

**RZ-01 — Move `mod membership` out of `bd_bridge.rs`.** class: mechanical.
write_allow: `truck123d/src/bd_bridge.rs`, `truck123d/src/oracle/membership.rs` (new),
`truck123d/src/oracle/mod.rs` (new), `truck123d/src/lib.rs`, files with
`membership::` paths (enumerate by grep at authoring). Pure move; `super::` →
explicit paths; no behavior change (battery suites byte-identical). Retargets
the booked M6. Done-when: `bd_bridge.rs` ≤ 9.5k lines; battery green. Net 0.

### Wave 1 — interface freeze (serial; class: design; in-session)

**RZ-10 — Evidence module.** `truck-epistemics/src/realize.rs`: §6 types,
`stage_run`, `property_of`, §6.3 kinds, serde, unit tests for construction
privacy and serialization. links: R9 (types). ~800.

**RZ-11 — CSG and seam types.** `truck123d/src/csg/{mod,ir,id}.rs`,
`truck-shapeops/src/boolean/boolfn.rs`: §3 types with private fields;
`normalize_tree` and `eval` as `NotBuilt` stubs. ~700.

**RZ-12 — Walking skeleton.** `truck123d/src/realize/mod.rs` (`realize_csg`,
memo by `NodeId`, `STAGES`), `realize/leaf/mod.rs` (`build_leaf` dispatch to
`NotBuilt`), `shapeops/boolean/nary.rs` + stage stubs, `observe/` stubs,
`python.rs::bd_realize`, door flag `LOOK_REALIZE=1` routing `facts`/`mesh`
queries to `bd_realize`, `LOOK_FIXTURE_DUMP`, G1, G3, G8. Pre-declares every
module in §8 so Wave 2 lanes write only their own files. Done-when: the mono
row under `LOOK_REALIZE=1` ends in `NotBuilt{link: "R0-normalize"}` with a
full `kernel` refusal; `check.py realize` prints level 1 for every link
whose stub exists. ~1,000.

**RZ-13 — Gates.** G2 (`check.py --theorems`), G4, G6, G7, G9 in
`loop/verify.py` + `loop/assembly/check.py`; `loop/file_ratchet.json`
baseline. ~400.

### Wave 2 — fan-out (parallel: ~10; mostly mechanical)

| ID | Work | Theorem / check | Files (new unless noted) | ~Lines |
|---|---|---|---|---|
| RZ-20 | `normalize_tree`, `NodeId`, `eval` | N1–N5, T1, T4 / R0 checker | `csg/normalize.rs`, `csg/eval.rs` | 1,200 |
| RZ-21 | Marshal namespaces + round-trip | E-R5 / G13 | `python.rs`, `marshal.rs` (edit), `door.py` `_augment_refusal` (edit) | 600 |
| RZ-22a | Leaves: Box, Cylinder, Cone, Sphere, Torus | T0, T1 / `check_leaf` | `realize/leaf/analytic.rs` | 600 |
| RZ-22b | Leaves: Lathe, SectionLathe | T0, T1 | `realize/leaf/lathe.rs` | 600 |
| RZ-22c | Leaves: Prism, SectionPrism, TrimPrism | T0, T1 | `realize/leaf/prism.rs` | 800 |
| **RZ-22d** | **Leaves: Loft** (critical path; design; uses `boundary.rs`/`spline_math.rs` patch rows; edges built once from station curves) | T0, T1 | `realize/leaf/loft.rs` | 1,200 |
| RZ-22e | Leaves: Member, Filleted | T0, T1 | `realize/leaf/{member,fillet}.rs` | 800 |
| RZ-23 | `nary_select` + `Signature`; n=2 equivalence to `fragment_decision` | T2 / exhaustive n ≤ 4 | `boolean/select.rs` | 500 |
| RZ-24 | Oracle + laws harness | T4, T5 / V1, V2 | `tests/realize_oracle.rs`, `tests/realize_laws.rs` | 1,000 |
| RZ-25 | `facts_of_realized`, `tessellate_realized`, `bound` | T6 / R7, R8 checkers | `observe/{facts,mesh,bound}.rs` | 1,200 |
| RZ-26 | SSI bake-off (survey class): truck-certified SSI vs atlas tracer on RZ-00 fixture face pairs — certified components, exhaustiveness tier, wall time | — | `loop/results/RZ-26.json` | 300 |

Leaf packets (RZ-22x) are row-independent and each runs its recipe family's
real corpus fixtures through `check_leaf` + V1 at leaf level.

### Wave 3 — the n-ary path on analytic leaves (parallel: 3–5)

**RZ-30 — `nary_contact` + `nary_split` (analytic carriers).** class: design.
Generalizes `sweep_contact_events`/`split_fragments` from 2 shells to n via
the existing broadphase (`boolean/broadphase.rs`). Traces carry J(e). ~2,000.

**RZ-31 — `nary_classify` + `nary_assemble`.** class: design. T3 seeding from
single-leaf membership; parity checker; homology gate. ~1,800.

**RZ-32 — Census record v3.** class: mechanical (harness). `schema:
"census-run.v3"`, `realize` block `{first_unpassed_stage, refusal: {kernel,
client}, stage_records[], oracle: {samples, certified, mismatches},
determinism: {compared, equal}}`, G10–G12. `loop/scripts/census_row_driver.py`. ~500.

**RZ-33 — Rewrite tests for analytic-only rows against `realize_csg`.**
mechanical, parallel by file. Each removed assertion gets a recorded
equivalent or a recorded reason (house rule: never loosen a gate).

Exit: V1 + V2 green on analytic-only corpus rows under `LOOK_REALIZE=1`; T5
equivalence on fixtures.

### Wave 4 — carrier-generic (core serial; impls parallel: 3)

**RZ-40 — `Carrier` trait; R2 generic; remove the surface-kind branches in
R3–R6.** class: design. Builds on RZ-26's winner. ~2,500 added, 2,000 removed.
**RZ-41a/b/c — `Carrier` impls:** analytic / B-spline+rational / spine-frame
sweep. mechanical. ~800 each.
**RZ-42 — Restructure the winning SSI engine's files by theorem** (they become
the R2 reading path). mechanical.

Exit (mono milestone): `cut(skin, cavity)` realizes and passes V1, **or**
refuses at R2 with a named leaf pair, a §17 kind and a fixture.
*(Superseded 2026-10-27 by §16.3: the cut realizes with graded decisions,
passes P1, renders, and reports its grade counts.)*

### Wave 5 — consolidation (parallel: 10+)

| ID | Work |
|---|---|
| RZ-50 | `LOOK_REALIZE` default on; V6 cross-engine check; old `boolean()` re-expressed as n = 2 |
| RZ-51x | Deletions per §8.1, one region per packet |
| RZ-52x | Remaining test rewrites, per file |
| RZ-53x | Legacy refusal types → `Cause` conversions, per crate |
| RZ-54 | `oracle/` → dev-dependency crate |
| RZ-55 | `door.py` split (§8.1) |

Exit: selection-rule implementations = 1 (G2); tree→facts paths = 1; public
refusal types = 1; truck123d production ≤ 8k lines; battery suites green.

### 10.1 Dependency graph and critical path

```
RZ-00 ─┐                      ┌ RZ-20 ─┐
RZ-01 ─┼─ RZ-10 → RZ-11 → RZ-12 → RZ-13 ┼ RZ-21  │
       │                      ├ RZ-22a,b,c,e     ├─ RZ-30 → RZ-31 → RZ-40 → RZ-50 → RZ-51x…
       │                      ├ RZ-22d (Loft) ───┤        RZ-32, RZ-33        RZ-41a,b,c
       │                      ├ RZ-23, RZ-24, RZ-25            RZ-42
       └──────────────────────┴ RZ-26 (bake-off) ─────────────────┘
critical path: RZ-00 → RZ-12 → RZ-22d → RZ-30 → RZ-31 → RZ-40 → mono cut
```

Practical width is bounded by compile throughput (cargoq, `-j 2`): keep
`truck-epistemics` and `csg/` free of heavy dependencies so Wave 2 lanes
compile in seconds.

---

## 11. Budget

| Phase | Added | Modified | Deleted | Moved |
|---|---|---|---|---|
| Wave 0 | 0.3k | — | — | 24k (membership) |
| Wave 1 | 2.9k | 0.3k | — | — |
| Wave 2 | 8–9k | 1k | 0.4k | — |
| Wave 3 | 4–5k | 1–2k | — | — |
| Wave 4 | 5–6k | 2–4k | 2k | — |
| Wave 5 | 0.5k | 1k | 10–15k prod + 15–30k tests | 41k atlas + ~60k tests |

Risk is concentrated in RZ-22d (if RZ-00 shows geometric, not topological,
failure) and RZ-40 (if certified spline×spline contact is incomplete on the
mono surfaces — new mathematics, not budgetable in lines).

---

## 12. Owner decisions required before dispatch

- **O1** Compound semantics inside a Boolean: does build123d treat a compound **RESOLVED 2026-10-15 (D1): union of members** - groups rewrite transparently into operand lists; normalization total (docs/CSG_REALIZATION_OWNER_DECISIONS.md, D1; RZ-20's GroupDenotation hook fixes to the union constant on adjudication). Original question:
  operand as the union of its members? Default proposed: yes, `normalize`
  rewrites `Op` over a `Compound` to `Op` over its members with `Or`.
- **O2** Approve the in-session scope for Wave 1, RZ-22d, RZ-30, RZ-31, RZ-40
  (paths in §8).
- **O3** Volume engine endgame: **RESOLVED by the owner 2026-10-15 (D3): deletion after the V6 validation window; no dev-only oracle.** Golden volumes of existing parts are banked during the window (docs/CSG_REALIZATION_OWNER_DECISIONS.md, D3).
- **O4** Approve the §17 amendments in §6.3 and the `NotBuilt` backing.
- **O5** Supersede the booked queue items this replaces: RDR-MONO-1 (→ RZ-00,
  RZ-21, RZ-12 records), M4-VOCAB / M5-TREE (→ RZ-10 / RZ-11), M6 (→ RZ-01),
  the remaining `docs/BD_BRIDGE_SPLIT_PLAN.md` modules (superseded by §8),
  and review EVID-1…4 / R1-FIX against §6.
- **O6** Add `blake3` (already in `Cargo.lock`) as a truck123d dependency for
  `NodeId`.

## 13. Open technical risks (verify early)

1. T1 orientation: confirm `truck_modeling::builder::transformed` reverses
   orientation for det < 0 (RZ-20 test).
2. The real stitcher cause (RZ-00) — the τ_col diagnosis (E6) is doctrinal,
   not yet observed.
3. Whether either SSI engine certifies the mono skin×tool contacts (RZ-26).
4. One-shot arrangement cost on 15-leaf rows; mitigation is broadphase and
   T5 incremental evaluation.

## 14. Questions for an external auditor

1. Is T2 correct and complete, including coincident faces (|I(F)| ≥ 2),
   non-manifold contact, and regularization? Is "I(F) constant on a 2-cell"
   guaranteed by the arrangement construction as specified in R2/R3?
2. Does T3 hold at tangential contacts given J(e) from the contact certificate,
   and is cycle parity a sufficient detector of a missing trace?
3. Is the three-way `Backing` sound and complete? Should budget exhaustion be
   distinguished from conditioning failure within `Inconclusive`?
4. Can any value reach `Facts` without passing through `Realized` (G3)?
5. Is T0's (a)+(b)+(c) sufficient for a closed oriented manifold for every
   `Recipe`, including degenerate caps (apex cones, lathe axis contact)?
6. Does each exit criterion reduce to a test or a run-record field, with no
   prose judgement?

---

## 15. Validation record (2026-10-14, orchestrator adjudication)

Every load-bearing claim re-derived by command at HEAD `591778e7` before
dispatch. Result: **VALID — proceed.** Wave 0 dispatches; Wave 1+ gates on
O2/O4.

| Claim | Re-derivation | Result |
|---|---|---|
| E1 levels | `check.py --all`: mono/spline pipelines level 1, built-not-called islands confirmed | **held** |
| E2 four refusal sites | BO-SWEEP-f1__monocoque / BO-070-RUN1 / FACTS-ROUTE-1-RUN1 confirmed; the BC-090 record lives at `loop/results/BC-090-SPEC_GAP-attempt1.json` (citation path amended) | **held** (1 citation fixed) |
| E3 selection-rule copies | `fragment_decision` in shapeops {assemble, classify, mod}; `material_state_keep` classify.rs; `nary_material_state_keep` bd_bridge.rs:2837 (`u8` confirmed); `compound_indicator` bd_bridge.rs | **held** |
| E4 refusal types | grep counts **139** `pub (enum\|struct) *Refusal` — the fragmentation is WORSE than the spec's 68 | **held, understated** |
| E6 τ_col intern | `stitch.rs`: `TAU_COL: f64 = 0.1`, `intern_vertex` distance intern confirmed | **held** |
| E7 spline `unsupported()` | `assemble.rs` spline-sweep `Traces(_)\|Mixed{..} => return Err(unsupported())` confirmed (anchor ~:98, spec said 98–105) | **held** |
| E9 refusal fields client-side / refused determinism | door.py constants + `derive_verdict` confirmed | **held** |
| O6 blake3 | in Cargo.lock | **held** |
| realize.yaml | exists | **held** |
| membership span | inline `mod membership` starts bd_bridge.rs:5853 as claimed | **held** |
| E8/E10 | not re-derived (low-stakes; corpus/test line counts) | unverified |

**Theorem adjudication (orchestrator, not a proof):** T2 is the classical
arrangement-cell selection criterion (σ⁻/σ⁺ differing exactly on I(F)),
correct for regularized semantics including coincident faces; T3 is the
standard signature-propagation argument and parity is a sound missing-trace
detector given certified J(e); T0/T1/T4/T5 are standard and correctly
constrained. T2/T3 correctness on real tangential mono surfaces remains the
gated risk (RZ-26/RZ-40) — the spec's own §13 register is honest about this.

**Amendments taken into the plan:**

1. **G9 scoped**: the file ratchet baselines the §8 realize/csg/observe/shapeops
   paths, not the whole repo (a global "no tracked file grows" gate would
   fight legitimate moves elsewhere).
2. **RZ-21 write set widened**: `RefusedPayload`/`UnresolvedPayload` are
   defined in `truck123d/src/marshal.rs` (not python.rs) and a full-struct
   literal exists in `truck123d/src/binding.rs` — both MUST be in RZ-21's
   write_allow. Discovered by the RDR-MONO-1 worker's mechanical
   path-coverage check (below).
3. **RZ-00 cause channel is `{:?}`**: `StitchRefusal` (stitch.rs:55) derives
   Debug only — no `Display`. The spec's RZ-00 already specifies Debug; the
   worker's stop confirmed it independently.
4. **RZ-01 uses the re-export facade** (the SPLIT-M3 pattern):
   `pub use crate::oracle::membership;` at the bd_bridge root keeps every
   `bd_bridge::membership::` path resolving — the 148 in-file sites, the 6
   external src referrers (atlas/characteristic, atlas/refusal, telemetry,
   lib, probe_tub, spline_ssi) and ~dozens of test files stay untouched.
   Internal `super::` sites inside the moved module rewrite to
   `crate::bd_bridge::…`.

**RDR-MONO-1 adjudication:** the heartbeat dispatched it; the worker STOPPED
with zero work — correctly — because its write_allow did not cover
mesh.rs (the stitch site), marshal.rs, or binding.rs, and `StitchRefusal`
lacks Display (both stop conditions FIRED, mechanically evidenced). The
packet's remit is absorbed by this spec: R1 attribution → RZ-00; the marshal
extension slot → RZ-21; the gate/skip records → RZ-12 records + RZ-32 census
v3. Registry row → SUPERSEDED; the worker's stop is recorded as the loop
working (an unsatisfiable packet caught before a single ref moved).

**Queue disposition (O5):** M4-VOCAB / M5-TREE were never registered — the
hold is a STATE note (do not author while this program is active). M6's
membership whole-move is retargeted as RZ-01. EVID-1…4 and R1-FIX-CERTIFIED-ROUTE
stay READY but behind this program's queue; review against §6 before any
dispatch.

---

## 16. Amendment 2026-10-27 — Graded realization (owner decision)

*Owner-approved 2026-10-27. Binding; wins over any earlier section of this
spec, `docs/TRACE_TOPOLOGY_BUILD_SPEC.md` §3, and STATE guidance where they
conflict. Governing theory unchanged: the backward-error semantics of
`docs/FORMAL_SYSTEM_BREP_GENERATION.md` §0.1 and TAN-SNAP-001 (§9.2.3)
already define the snapped tier; the float-decided tier is the grade
`docs/BOOLEAN_CONSTRUCTION_BUILD_SPEC.md` §2A.4 defined (historical doc,
cited for provenance) and `truck_epistemics::P2Grade` already encodes.*

### 16.1 Why

Certification was the gate on construction: a Boolean returned a certified
solid or refused. On real spline rows each certified layer exposed the next
uncertified one (volume bracket → trace-crossed faces → the exclusion
predicate → the edge band → general arrangements), and the row scoreboard
did not move while the per-pair ledger did. From 2026-10-14 to 2026-10-27
(~80 packets, all ACCEPTED) no row realized; the mono cut's covers reached 1
of ~154 chain-carrying pairs (TT-6B ran `candidates[0]` only,
`truck123d/src/realize/leaf/loft.rs:2645-2664`).

### 16.2 The rule

1. **Realize constructs whenever it can.** Every P2 decision (contact
   existence and class, arc flip parity, fragment membership, coincident
   material state, and — new — sub-cell completeness of a crossed face)
   carries a grade, tried in this order:
   - **`Certified`** — decided with a certified margin (the TT line's
     certificates, unchanged);
   - **`Snapped { eta }`** — TAN-SNAP-001: within `eta <= tau_in` of an
     exact degeneracy (tangency, coincidence, coaxiality, boundary
     incidence), decided symbolically there, `eta` charged to `tau_in`;
     joint clusters only, never partial snaps;
   - **`FloatDecided`** — decided in floating point from the same traced
     chains and arrangement the certified path uses; uncertified and
     recorded as such.
2. **A refusal means construction failed,** not that certification did not
   finish: the float construction itself produced no valid object (P1
   fails: open shell, non-manifold assembly, classification contradiction
   the float path cannot resolve). `Inconclusive` certification is no longer
   a refusal on the realize path; it is a grade.
3. **D1 restated for the realize path:** fail closed on *claims*. No object,
   fact, census line or STATE entry calls anything certified unless every
   decision under it is `Certified` (or `Snapped`, which is certified
   backward error). A `FloatDecided` decision is never reported, counted or
   rounded as certified. Uncertainty stays represented (as grades); it is
   never converted into a certified claim. This is D1's wording ("as if it
   were accepted" ⇒ "as if it were certified").
4. **D4 is relaxed on the realize path only:** float proposes; intervals
   dispose *when they finish*; when they do not, the float decision stands
   with its grade.
5. **D9 is unaffected:** it governs the constructive leaf fast path
   (`CONSTRUCTIVE_GEOMETRY_KERNEL_SPEC_V2.md` §0.3), not Booleans. Snapping
   under TAN-SNAP-001 is a bounded backward perturbation, not healing.
6. **Coverage is the certification metric.** Every realize report, census
   record and STATE headline gives, per row: the first stage not passed,
   then the grade counts (crossed faces, and P2 decisions) as
   `certified / snapped / float-decided`, and the uncertified measure where
   one is computable. Certified coverage is expected to rise over time; it
   no longer gates a row.

### 16.3 What changes in the program

- **The mono milestone** (§10 Wave 4 exit) becomes: `cut(skin, cavity)`
  realizes, passes P1 (closed, valid solid), renders against the row
  reference, and reports its grade counts. Then the 16-body fuse and the
  hoop, same bar. The other rows (engine_cover, track_rod, hypercar) are
  parked until mono's cut renders.
- **Withdrawn** (superseded by grading): the R3 excised-semantics packet
  (H-10's falsifier — absorbed into G-1), H-11's 65536 leg, H-12's R2
  search-budget sweep.
- **Packets (G line):**

  | ID | Work | Depends |
  |---|---|---|
  | G-0 | probe: truck's tolerance Boolean (`truck_shapeops::and(skin, cavity.not(), tol)`) on the real mono leaves at several `tol`; closed?, volume vs reference, render. Test-only. | — |
  | G-1 | grade plumbing: `P2Grade` on IntersectionCover leaves and excised cells; R3 accepts a non-Complete cover whose gaps are graded (replaces the `incomplete_cover` refusal); realize report + census record carry grade counts | this amendment |
  | G-2 | float arrangement on every crossed face whose ladder does not finish: DCEL from the traced chains in float, lifted to `FloatDecided` regular leaves; run on all chain-carrying pairs of skin − cavity (doubles as the sizing run) | G-1, G-0 |
  | G-3 | R4–R6 on the real fragments → the skin − cavity solid; P1, render vs reference, grade counts | G-2 |
  | G-4 | probe: the downstream Booleans (`skin + blister`, `skin + boss`, `hoop + stays`) through realize on real operands; first failing stage each. Measurement only. | — |
  | G-5 | port `joint_snap_cluster` (`truck-shapeops/src/boolean/classify.rs:1513`) to the n-ary path; edge-incidence near-degeneracies move FloatDecided → Snapped | G-3 |

- **Packet budget:** mono's cut renders within 4 packets (G-1..G-3 plus one
  amendment). If it does not, stop and re-plan in STATE.
- **The TT line continues** as the coverage program: its certificates move
  decisions from `FloatDecided` to `Certified`. Its soundness rules are
  unchanged for what it certifies.

### 16.4 Reuse map for the G line (audited 2026-10-28; binding input for G-2..G-6 authors)

PZ-74 (`loop/results/PZ-74-SURVEY.json`, 77 findings) audited the
*certified* construction tail. This map adds the *float* side the graded path
needs. Build on these; a G packet that writes a parallel version of a listed
capability is out of scope unless its packet says why the listed one fails.

| Need | Reuse (location) | State | Note |
|---|---|---|---|
| Certified curve pieces on a crossed pair | `CertifiedTraceChain` from `certify_intersection` (`truck-shapeops/src/boolean/carrier_bspline.rs:1655`) | landed | **Not a tracer:** a fixed 4x5x27 Newton seed grid, keeping only isolated *verified* roots + upgraded Graph cells. "no transverse contact could be certified within the search budget" (engine_cover's 10,348, C-21) is this grid finding no verifiable seed. |
| Float curve on a crossed pair (the G-2 primary) | `transversal::intersection_curve::intersection_curves` (`truck-shapeops/src/transversal/intersection_curve/mod.rs:165`) | landed upstream code, unused by realize | mesh-mesh interference -> polylines -> per-point refinement onto BOTH surfaces (`IntersectionCurveWithParameters`, carries parameters on each side). Same crate: no manifest edge, but the module is private (`transversal/mod.rs:4` `mod intersection_curve;`) - G-2's write set needs the one-line `pub(crate)` change. Needs an exact `RationalPatch` -> truck NURBS surface conversion (missing, small, exact from the recorded net - D9-safe). Output is `FloatDecided`; certified chain pieces override where they exist. |
| Unverified Newton candidates | `newton_seed` / `verify_root` (`carrier_bspline.rs:1473`, same file) | landed | a candidate that converges but fails `verify_root` is a `FloatDecided` point today discarded - usable as seeds/anchors for the float curve. |
| Float predictor-corrector march | `kernel::tracer::float_trace` (`truck-certified/src/kernel/tracer.rs:228`) | DARK (only its own test calls it) | keeps every step, `certified: None` where C2 failed - a per-step grade. truck-shapeops has NO dependency edge to truck-certified; using it from R2 needs a recorded manifest-edge amendment (owner). Fallback only if `intersection_curves` fails on real pairs. |
| Arrangement of curves in a face's (u,v) domain | TT-6 `face_arrangement.rs` DCEL + five-stage checker; TT-6B DCEL-face -> trim loop -> `RegularLeaf` lift | landed | the G-2 lift target; float edges carry the `FloatDecided` grade into the leaf. Planar engines also in `truck-geometry/src/arrange.rs`. |
| R3 materialize -> R4 classify -> R5 select -> R6 assemble | `nsplit`, `nclassify`, `nary_select`, `nary_assemble`; `realize_nary` chains R2-R6 | landed (PZ-74: as-is, independent checkers) | G-3 is adaptation on these bodies, never a rewrite. |
| Snapping (G-5) | `joint_snap_cluster` + `P2Grade` in `truck-shapeops/src/boolean/classify.rs:1513, 2050-2079` | landed on the legacy two-shell path | port, do not re-derive. |
| Exact loft face nets (G-6) | `segment_nets` / `spline_spans` / `band_net` (`truck123d/src/realize/leaf/loft.rs`) | landed | the fix is an exact span split inside these. |

**Do not revive** (PZ-74 E4 traps and owner rulings): `truck123d/src/atlas/*`
and `truck123d/src/oracle/*` are oracle-line (owner ruling O3) - witnesses
only, never production; the legacy two-shell `boolean/split.rs` +
`assemble.rs` spline arm (`unsupported()` on spline traces, §2.2 E7) is not
the n-ary path; consult PZ-74's 16 E4-trap rows before reviving any dark
module. The tolerance stitcher (`stitch_solid_spec`) cannot build the real
mono lofts (G-0).

## 17. Amendment 2026-10-30 — Survey the geometry first (owner decision)

### 17.1 Why

Review of the packets 2026-10-16..10-30
(`loop/REVIEW_2026-10-30_SIGNATURE_CENSUS.md`, `loop/GEOMETRY_PATTERNS.md`):
the theorems in §4 and in the V2 theory held throughout. The program lost
time because it learned what the input geometry was one packet at a time,
and because its instruments read the geometry through the pipeline's own
representation (refusal labels, certificate charts), so they inherited the
pipeline's assumptions and its bugs. Examples: RZ-56 read the certificate's
8–579 chart segments per crossed face as curve complexity, while the cut is
about two edge-to-edge arcs per face, loop-free and transversal (G-2D);
trims transposed against their surfaces (edge-side gap ~1e2) sat under
three packets; face representations (triangles, n-gons, netless and
periodic nets, trimmed compositions) were met serially over eight packets.

### 17.2 The rule

1. **Constitutive survey before construction.** For each production row,
   before any construction packet on it, a measurement-only packet (GM-n)
   surveys the input geometry directly from its definition — the recorded
   surfaces, trims, edges and tree — using code that does not go through the
   stage being built. Output: `loop/geomap/<row>.json`, with every field in
   `loop/GEOMETRY_PATTERNS.md`.
2. **Signatures over populations.** The survey classifies every face,
   shared edge, operand pair and (once R3 runs) fragment by a symbolic
   signature (face: representation | trim | net | orientation; crossed face:
   arcs and their endpoint edges | loops; pair: contact type; fragment:
   bounding cells authored-edge / arc), histogrammed over the whole
   population across all production rows. Never one exemplar pair.
3. **Coverage matrix.** STATE keeps signature cell x stage -> status. Each
   stage's design in this spec names the cells it handles; a populated cell
   no stage handles is a named gap, not a surprise.
4. **Theorem hypotheses are checked against the survey.** Each theorem in
   §4 / V2 used by a packet lists its hypotheses; each is bound to a survey
   field (ORCHESTRATOR, "measure the possibility space first", rule 2).
5. **Stored as tidy tables** (`loop/geomap/SCHEMA.md`, geomap-1): one CSV
   per entity kind under `loop/geomap/<row>/`, read with
   `loop/geomap/geomap.py` (report / SQL query / diff between maps) - never
   by grepping logs.
6. **The survey is re-run at each stage boundary** the row crosses, adding
   that stage's output population (e.g. R3 fragments before R4 work).

### 17.3 What to measure: derived, not guessed

The survey's field list is derived from three sources, in this order. A
field that none of them asks for is optional; a requirement of any of them
with no field is a gap in the survey.

1. **The hypotheses of every theorem the stage relies on.** Each
   hypothesis is a measurable property of the input (V2 Cor. 6.3 needs
   transversality -> the angle between normals along every curve; Thm 9.1
   needs a normal-cone separation -> the loop-free test per pair; the
   ray-parity membership of R4 needs seeds away from boundaries -> seed
   distances).
2. **The invariants the representation assumes** (§3): what the data
   structures take for granted (trims lie on their surfaces, a shared edge
   is one curve, loops are oriented outward, nets are well-formed).
3. **The acceptance predicate of the next stage** (§5): run on the current
   real output (R3 cover completeness, R4 parity, R6 closure and manifold).

Applied to this program, the core list, in priority order (each item
names the failure it predicts):

| # | property | why it decides things | stalled us in |
|---|---|---|---|
| 1 | **representation consistency**: trim vs surface corner gap; each shared edge evaluated from both faces (side gap); parameter normal vs outward orientation; net well-formedness (periodic closure, degree/knots) | every later stage reads the faces through these; an inconsistency corrupts every instrument built on top | G-2..G-2C (transposed trims), RZ-48 |
| 2 | **scale ratios against the tolerance**: smallest edge, smallest face, thinnest wall, and smallest gap between NON-touching surfaces, each divided by `tau_in` | graded float decisions are only safe when features and near-misses are well separated from `tau_in`; a near-miss gap below a few `tau_in` is where snapping merges things that are apart | not yet measured (latent) |
| 3 | **transversality margin**: angle between surface normals along every intersection curve; near-coincident area | separates the generic regime (trace) from the tangent/coincident regime (TAN-SNAP, G-5) | G-2 (shallow-angle SSI breaks), RZ-60/72 |
| 4 | **degenerate incidences**: curve endpoints at vertices, edge-on-face, edge-edge crossings (seed degree != 2), curves hugging a trim edge | the non-generic cases every arrangement and classifier must special-case | RZ-75, G-2D's 4 degree-3 seeds |
| 5 | **representation classes**: face kind histogram (plane quad, triangle, n-gon, net, netless spline, periodic, trimmed composite) per row | names every carrier the stages must serve | RZ-67..70, G-4/C-25 |
| 6 | **operand validity**: closed, manifold, Euler characteristic, signed volume, duplicate leaves in the tree | the Boolean's precondition; duplicates are a coincident-whole-leaf case | RZ-59/61/74 |
| 7 | **enclosure soundness**: bounding box vs control-net hull | broadphase completeness | RZ-63/66 |
| 8 | **an independent reference for the outcome**: the result's expected volume and Euler characteristic from a pipeline-independent method (e.g. a mesh-level Boolean or voxel volume of the same tree) | the only check that the WHOLE pipeline's answer is right, not just each stage's invariant | not yet measured |
| 9 | **per stage boundary**: the output population's signatures (crossed-face arcs and endpoint edges; fragment bounding cells authored-edge vs arc; piece area and aspect ratio) | the next stage's population | RZ-56 (read through charts), G-2D -> R4 |

Other build specs derive their own list the same way (a tessellation spec:
trim-loop edge signatures, periodic seams, poles; the parsimony spec:
behaviour baselines rather than geometry).

### 17.4 Status

GM-1 (the f1/monocoque cut, including the R4 hand-off) dispatched
2026-10-30. GM-2 (all production rows, first coverage matrix) booked.

## 18. Amendment 2026-10-30 — Plan check against the geometry map

GM-1 (`loop/geomap/f1__monocoque/`) measured the cut's input and the R4
hand-off. The theorems hold on this row: both leaves closed (Euler 2), no
duplicates, contact transversal (min angle 80.0 deg), no coincident faces —
the generic case T2/T3 are written for. The R4 refusal was the code
departing from T3 (adjacency ignored J(e) flips), not the spec. Five places
where the plan does not match the data:

### 18.1 R4 membership is certified against a proxy (D1)

`nclassify.rs` decides membership by ray parity against triangle fans of
each authored face loop's VERTICES. That is certified for the polyhedron of
loop vertices, not for the leaf: the spline faces bulge up to 14.7 model
units outside their corner hull (geomap `bbox_vs_net_hull`). A seed may be
inside the leaf and outside the proxy. **Rule:** a membership decision is
`Certified` only if the seed's distance to every face of the queried leaf
exceeds that face's proxy deviation (the max distance between the face's
surface and its fan, measured per face: pattern P10); otherwise it is
`FloatDecided` (exact float ray–surface parity) or re-seeded. R1's checker
already requires membership against the patches; R4 now meets the same
bar. Until P10 is measured, no R4 seed is reported certified.

### 18.2 The result keeps its curved faces (R6/R8; new packet G-7)

R6 mints every result face with `CarrierClass::Line`
(`nary::assembled_carriers`): the realized solid is the polyhedron through
the loop vertices; the face surfaces and the traced arcs are dropped, and
R8 fans the polygons (wrong on non-convex arc-bounded pieces). Under the
row reference's 1e-4 relative volume tolerance, a topologically correct
faceted cut will likely fail on volume. **Rule:** a result face carries its
provenance carrier (the source leaf face's surface) and its trim (the
fragment sub-loop, arcs included, in that surface's parameters); R7 and R8
evaluate the carrier, never the polygon. Packet **G-7** after G-3. The
faceted render from G-3 is a skeleton milestone (§17 skeleton-first), not
the row's render.

### 18.3 T0(b) is violated in the input; R1's checker must see it

T0 requires each shared edge to be constructed once and referenced by both
faces. GM-1: trims transposed against their surfaces on netted faces (raw
side gap median 71.2), and after G-2D's corner matching, outliers of
123-126 remain (leaf 1 face 869; leaf 0 around vertex 2855). G-2D corrected
the order locally in `float_trace.rs`; every other consumer of `loop_uv`
still sees the transposed order. **Rule:** the fix belongs in the leaf
builder (R1, `truck123d/src/realize/leaf/loft.rs`), and `check_leaf` gains
the shared-edge side gap (each shared edge evaluated from both faces,
<= tau_in) and the trim-vs-surface corner gap. Packet **G-8**.

### 18.4 The G line, refreshed (supersedes §16.3's table and §16.4's float-curve row)

| ID | status / change |
|---|---|
| G-2 (+G-2B, G-2C) | superseded by **G-2D**: edge–face seeds + seed-to-seed trace (V2 §9), `float_trace.rs`; the mesh SSI (`intersection_curves`) is no longer on the production path |
| GM-1 | DONE: the cut's geometry map |
| G-3 | R4 (T3-exact: flips across arc 1-cells), per-fragment seeds, cross-operand arc weld, R5/R6, faceted render |
| G-7 | NEW: curved result faces (18.2) |
| G-8 | NEW: leaf-builder trim order + `check_leaf` T0(b) (18.3) |
| G-5 | TAN-SNAP: **not needed for the cut** (min contact angle 80 deg, no coincidence). Gated on GM-2: the downstream bodies are grown from the skin and may sit flush against it (coincident / tangent contact) |
| GM-2 | the corpus-wide signature census (§17), incl. P9 scale/near-miss, P10 proxy deviation, C6 references, the downstream contact classes |
| G-6 | the 13 netless downstream bodies; gains a Formal model first |

**Budget, honestly:** §16.3's "mono's cut renders within 4 packets" was
exceeded (G-1, G-2 x3, G-2B, G-2C held, G-2D, GM-1, G-3 = 9 dispatches).
The row moved R3 -> R4 at G-2D. New budget: the faceted render in G-3 + 1
amendment; the curved render (G-7) + 1.

### 18.5 A reference for the cut itself

`corpus/ttc/reference/monocoque.json` is the whole row (2 solids, volume
6.348e8, including the downstream bodies), so "render vs the row reference"
cannot judge the cut alone. A cut reference is required: OCC volume, bbox
and STL of `skin - cavity` (`lib.mono_tub._tub_solid`). The door run of
that entry fails today ("Null TopoDS_Shape object", 2026-10-30), so
recording it is its own item (REF-1); GM-2 owns C6 references generally.

### 18.6 R4 on the graded cover: propagation, not per-fragment membership

Every fragment beside an intersection arc lies, by construction, close to the
other leaf's surface, so a per-fragment membership test there is unreliable
under any proxy (measured: R4's 3847/3853 refusal, two thin strips whose seeds
are 1.3–1.8 from the cavity's fan against a fan deviation of up to 14.7).
R4 therefore classifies by T3 propagation: one seed per connected component of
each leaf's fragment graph, taken on a fragment whose face enclosure is
disjoint from the other leaf's enclosure (bit 0, Certified by RZ-66), then
copied across authored 1-cells and flipped across trace 1-cells, with a cycle
check. The soundness lemma (assumptions A1 complete cover, A2 transversal
trace cells, A3 authored cells off the other boundary, A4 certified
enclosures) and its proof are in `loop/packets/G-3A.md`, Formal model. Grade:
seed bits Certified; propagated bits FloatDecided, because A1 and A2 rest on
float evidence (G-2D's completeness; the sampled 80-degree contact angle). A
cycle conflict falsifies one of A1–A3 and is reported, never repaired.

## 19. Amendment 2026-10-31 — Path to the monocoque render

### 19.1 What the row is (measured)

`corpus/ttc/reference/monocoque.json` (OCC, 2 solids, volume 6.348e8) is
`lib.mono_tub.build_tub_bodies()`: **member 1, survival_cell** =
`(skin − cavity) ∪ 14 grown bodies` (blister, rim_bead, headrest_shoulder x2,
4 wishbone bosses x2, rack x2) in one multi-argument fuse; **member 2,
roll_structure** = `hoop ∪ stay ∪ mirror(stay)`. The source requires every
grown body to break the skin (`_fuse_proud`: a buried body is a build error),
which is evidence for transversal, not flush, skin contacts (GM-2 measures it).

**REF-1 (done 2026-10-31, `loop/references/f1_monocoque_cut.json`):** the cut
alone is 1 solid, volume 608993432.7 (skin 741069958.8, cavity 160527853.0,
skin ∩ cavity 132076526.1), bbox and an OCC STL
(`loop/references/f1_monocoque_cut_occ.stl`).

### 19.2 The packets (merged), gates and odds

| # | packet | gives | gated on (measurement / result) | design | first-try odds |
|---|---|---|---|---|---|
| 1 | **G-3A** (running) | R4 on the cut by T3 propagation (§18.6) | — | fixed, proved | ~75% |
| 2 | **G-3B** | R6 assembles the cut (the cross-operand weld, already in WIP); faceted STL | G-3A's R6 verdict; L0: every arc vertex shared across operands, every seed vertex on both faces of its edge | from R6's verdict | ~45% |
| 3 | **GM-2** | layered geometry maps for every recorded row, full tables, P9/P10, contact classes | — (one code packet at a time) | fixed | ~80% |
| 4 | **R1 leaf fixes** (G-8 + G-6) | trim order fixed at the leaf builder; mixed line/spline faces get exact nets; `check_leaf` gains T0(b) | GM-2 input layer (how widespread P1 and netless faces are); the 3832 certified faces unchanged (the certified path never reads `loop_uv` order: measured, 5 readers) | §18.3 + G-6 WIP | ~60% |
| 5 | **G-7** | the curved result: each result face = source surface + trim, built as a truck `Shell` and tessellated by the existing `robust_triangulation` (used in production at `truck123d/src/bd_bridge/mesh.rs`); volume and render vs REF-1 | G-3B closed; REF-1 | §19.4 contract | ~45% |
| 6 | **Many-solid R4 + the survival_cell fuse** | the n-ary fuse of 16 leaves through R2–R6; then the roll_structure member; render vs the row reference | GM-2 contact classes (skin x 14 bodies, bodies x bodies, hoop group); G-5 only if GM-2 finds tangent/coincident contacts | §19.3 lemma | ~25% |

Milestones: the faceted cut (after 2); the curved cut vs REF-1 (after 5); the
row vs `monocoque.json` (after 6).

### 19.3 Lemma (T3 propagation for n leaves)

Generalizes the G-3A lemma (`loop/packets/G-3A.md`). Assume for leaves
L_1..L_n:
(A1) every fragment F of leaf i is a connected open 2-cell of ∂L_i disjoint
from ∂L_j for all j ≠ i;
(A2') every trace 1-cell e of leaf i lies in ∂L_i ∩ ∂L_j for exactly one
j = J(e), **recorded on the cell at R2/R3** (the partner of the face pair that
traced it), with ∂L_i, ∂L_j transversal along e's interior; points where three
or more boundaries meet are 0-cells, never interior points of a 1-cell;
(A3) the interior of every authored 1-cell is disjoint from every ∂L_j,
j ≠ i;
(A4') a seed for (component C, bit j) is a fragment F of C whose face
enclosure E, swept to infinity along some coordinate axis direction, meets
no face enclosure of L_j.
Then for every j ≠ i: χ_j is constant on each fragment; across an authored
1-cell it is unchanged; across a trace 1-cell e it flips iff j = J(e); and on
a seed for bit j it is 0. Propagating each bit j separately from its seed
gives the true χ_j on the whole component, and any cycle conflict falsifies
one of A1, A2', A3 in the data.
*Proof.* Per bit j exactly as in G-3A, with one addition: for k ≠ J(e), the
interior of e lies off ∂L_k (A2': not a triple point; A1 for the incident
fragments), so χ_k is locally constant across e. For A4': a point inside a
bounded solid L_j has every ray leaving it hit ∂L_j ⊂ ∪ face enclosures; the
swept box contains such a ray from every point of E, and meets no
enclosure, so no point of E is in L_j. ∎
Grades: A4' is Certified (RZ-66 enclosures); A1/A2' rest on float evidence,
so propagated bits are FloatDecided. **Implementation obligation:** R2/R3
record J(e) on every trace 1-cell; G-3A's n > 2 refusal is replaced by
reading it. A4' strictly contains G-3A's bbox rule (sweep along ±axis to
infinity vs the whole bbox), which matters for small bodies near the
cavity.

### 19.4 Contract: the curved result face (G-7)

A result face R carries: (i) its source `(leaf, face)` and that face's exact
NURBS surface (G-2's `face_surface`, already checked against the face-local
patch to 1e-12); (ii) its trim, a closed loop of result edges in that
surface's parameters; (iii) each result edge is ONE object shared by the two
result faces that use it, carrying one model-space polyline: for an authored
edge, the authored edge sampled on its source face; for an intersection arc,
the traced polyline (G-2D, residual <= 9.05e-11 on both surfaces) evaluated
once. R6 assembles these as a `truck_topology::Shell` (the homology gate
already builds shared-edge shells); R8 tessellates it with
`RobustMeshableShape::robust_triangulation`; R7's volume is the divergence
integral over the tessellation with a stated chordal error bound, compared
to REF-1 within the reference tolerance plus that bound. Grades: a face
whose trim contains an arc is FloatDecided; a whole authored face keeps its
grade.

### 19.5 Theory still open (named, not hidden)

- **Coincident / tangent contacts in the fuse** (T2 covers coincident 2-cells
  with |I(F)| >= 2; no implementation on this path). Needed only if GM-2
  finds them; then G-5 (TAN-SNAP) is designed from the measured pairs.
- **Two-member SolidSet assembly** (RZ-76 exists; inter-member evidence is
  `unresolved`, TT-8): the row's two members are realized independently;
  whether they touch is measured by GM-2 (hoop group vs survival_cell).

