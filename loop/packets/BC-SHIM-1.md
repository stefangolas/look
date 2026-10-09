# WORK PACKET BC-SHIM-1 - the epistemics contract shim: freeze the C1 types, the C2 entry signature, the TrimmedFace representation, and the synthetic fixture kit (NO solver bodies)

Status: **READY** (authored 2026-10-09 at HEAD 6bc36567). Class: contract
freeze (the wave-mode shim pattern: frozen types + refusing constructors +
fixtures with machine-checked ground truths; no solver bodies). Governing
spec: `docs/BOOLEAN_CONSTRUCTION_BUILD_SPEC.md` - read §2A (NORMATIVE
epistemics), §3 (owner decisions D1-D5, D7), §5 (contracts C1/C2/C3) and
§8 (the corrected stage table) BEFORE writing anything. This packet
pre-makes every design judgement below; do not relitigate them. The one
named judgement you own is listed under "Decisions already made".

## Why this packet exists

`docs/BOOLEAN_CONSTRUCTION_PACKET_SET.md` wave 1-3 packets type against
these contracts. Nothing in waves 1-3 dispatches until this crate lands.
`truck_base::evidence` is FROZEN (house rule): all new vocabulary lives in
this new evidence-layer crate.

## The crate

New workspace member: `vendor/truck/truck-epistemics/` (lib only, edition
2024, `publish = false`). Add exactly one `members` line to the root
`Cargo.toml` (the members table currently has 2 matches for "members" -
edit the `[workspace] members = [...]` list, not anything else). Run
`cargo check --locked` once to regenerate `Cargo.lock` (the lockfile
change is part of the commit).

## Part A - the C1 types (spec §5; every field name below is BINDING)

```rust
pub enum P2Grade { Certified, Snapped { eta: f64 }, FloatDecided }
```
- `Certified` carries its margin implicitly in the ledger entry; `Snapped`
  carries the charged eta (must be > 0.0 and finite - refusing constructor);
  `FloatDecided` carries nothing (its honesty IS the record).

```rust
pub struct Policy {
    pub tau_in: f64,       // backward budget decisions/snaps charge (2A.3)
    pub tau_rep: f64,      // representation budget (2A.3)
    pub tau_col: f64,      // clustering/collapse budget (2A.3)
    pub required: PerProperty,   // which of P1..P5 are required vs reported
    pub required_p2_grade: P2GradeRequirement, // D7: CertifiedMinimum | SnappedAllowed
}
```
- `PerProperty` = a plain struct with five fields `p1..p5`, each
  `Required` or `Reported` (small enum). Constructing a `Policy` with
  any of tau_in/tau_rep/tau_col <= 0.0 or non-finite REFUSES
  (`PolicyBudgetInvalid`), per the refusing-constructor pattern.
- Provide `Policy::default_construction()`: tau_in = tau_rep = tau_col =
  0.1 (model units; the corpus is mm — **D4, taken by the owner
  2026-10-09: 0.1 mm absolute**, subject at use sites to the FS local
  gates), p1/p2/p3/p5 Required, p4 Reported, `required_p2_grade =
  SnappedAllowed`. Mark the fn `#[doc = "D4/D5/D7 as taken 2026-10-09; D7 is PROVISIONAL (FloatDecided permitted, owner revisits at I2) - see build spec s3"]`.

```rust
pub struct PropertyLedger { /* per spec s5: per-property status+magnitude;
  per-P2-decision grade+location+margin-or-eta; total tau_in charged;
  per-chain-step margins */ }
```
- Fields: `properties: [PropertyRecord; 5]` keyed P1..P5 (enum
  `PropertyId`), `decisions: Vec<DecisionRecord>`, `tau_in_charged: f64`,
  `chain_steps: Vec<ChainStepRecord>`. `DecisionRecord { location:
  DecisionLocation, grade: P2Grade }` where `DecisionLocation` names
  operand side + face/patch ids + a (u,v) or world box (use `String`
  placeholders ONLY for the box payload if the geometry types are not yet
  available in this crate - the crate must NOT depend on truck-geometry;
  it is the BOTTOM of the dependency graph, depending only on
  serde/serde_json).

```rust
pub enum Outcome<T> { Certified(T), Delivered(Delivered<T>) }
pub struct Delivered<T> { pub value: T, pub ledger: PropertyLedger }
```
(The FS 0.1 certificate tuple rides in the ledger fields.)

```rust
pub struct LocatedRefusal {
    pub property: PropertyId,
    pub where_: RefusalLocation,   // operand + face ids, patch pair, box
    pub magnitude: Option<f64>,    // the uncertainty, in output units
    pub required: Option<f64>,     // the budget it was judged against
    pub cause: String,             // internal stage - diagnostic, never the headline
    pub resolution: String,        // what would settle it
}
```
- Enforce at construction: `cause` and `resolution` non-empty (refuse
  otherwise) - "a refusal that cannot fill every field is a bug" (spec s5).

```rust
pub enum RefusalKind {
    InputOutsideBackwardBudget,        // exists in truck_base::evidence; re-exported meaning
    CompositionMarginExhausted,        // 2A.7
    ForwardToleranceExceeded,          // opt-in policies only
    SnapExceedsBackwardBudget { eta: f64 },      // FS-named; new
    SnapClusterInadmissible,                     // FS-named; new
    NumericallyUnresolved { witness: NumericalWitness }, // must carry location via LocatedRefusal
    Contradictory { witness: String },           // classification cycle; localizes the arc
    ReachLowerBoundTooSmall, MultiSheetInTube, SheetCountUnresolved,
    FidelityBudgetExhausted,                     // P3 family (2A.6)
    InvalidSolid { invariant: String },          // P1: names the failed FS 1.1 invariant
    DeviationUncertified,                        // P5 ONLY - its original meaning (BG-CE-002)
}
```
- Doc-comment on `DeviationUncertified`: "P5 tessellation deviation ONLY.
  On the boolean path this label NEVER gates volume - volume is P4,
  reported, never gating (build spec 2A.8: retired as a volume label)."

## Part B - the C2 entry signature (frozen; NO implementation)

```rust
pub trait BooleanWithPolicy<Op, T> {
    fn boolean_with_policy(&self, a: &T, op: Op, b: &T, policy: &Policy)
        -> Result<Outcome<T>, LocatedRefusal>;
}
```
- Trait + a blanket-compatible free-fn signature doc; zero bodies beyond
  `unimplemented!()`-free stubs is NOT wanted either: ship the TRAIT only.
  Consumers (BC-040) implement it. Document the C2 contract on the trait:
  old APIs wrap it; no existing site changes.

## Part C - the TrimmedFace representation (the wave-2 shared type)

Per build spec s5 item 3 and FS s6/s8 (read FS sections 6 and 8 first):
- `TrimmedFace<C, S>` generic over curve/surface carriers with:
  - `carrier: S` (the exact B-spline surface handle - generic, so the
    crate stays dependency-free),
  - `boundary: Vec<TrimLoop<C>>`, each loop a cycle of `TrimEdge<C>`
    where `TrimEdge` = { pcurve: C, world: C, twin: Option<EdgeId> },
    coedge-level pcurve/world pairs (FS s1),
  - `seam_edges: Vec<SeamPair>` - a seam edge appears TWICE on one face
    (FS s8 periodicity contract); a `SeamPair` names the two coedge
    indices,
  - fidelity fields: `tube_bound: Option<f64>` (REP-CRV-001),
    `same_parameter_cert: Option<SpanCert>` (invariant 4 over the whole
    span), `one_sheet_discharged: bool` (FS 6.2 (iv-b)),
    `arrangement_labels_preserved: Option<bool>` (FS 6.3).
- REFUSING constructors: a `TrimmedFace` whose boundary has no loops
  refuses; a loop that is not closed (first != last vertex id) refuses;
  `one_sheet_discharged == false` combined with a set `tube_bound`
  refuses (fidelity ordering per FS 6); a face with seam edges whose
  loops do not traverse them twice refuses. Enumerate each refusing
  constructor as a `pub fn try_new_...` returning `Result<_, LocatedRefusal>`
  with property = P3.

## Part D - the synthetic fixture kit (JSON, loaded by plain cargo test)

Directory: `vendor/truck/truck-epistemics/fixtures/`. Schema
`bc_fixture.v1` (plain serde_json; the crate owns the schema struct):

- `crossing_pair` - two cubic Bezier patches intersecting transversally;
  expected: decisions all `Certified`, outcome `Delivered` once the
  pipeline exists (the fixture asserts TYPES, not the pipeline: assert the
  fixture parses, the Policy validates, and the expected ledger skeleton
  round-trips).
- `tangential_pair_within_budget` - two patches with a tangential contact,
  gap eta = 1e-6 (< tau_in = 0.1); expected grade: `Snapped { eta }`.
- `tangential_pair_above_budget` - same with gap 0.5 (> tau_in = 0.1);
  expected: `LocatedRefusal { SnapExceedsBackwardBudget, magnitude = gap }`.
- `coincident_pair` - two patches sharing a coincident support region
  (FS 13.1); expected: parsed + `coincident` decision class recorded.
- `closed_section_seam` - one closed-section surface's trim loop that
  traverses its seam edge twice; expected: `TrimmedFace` constructor
  ACCEPTS it (seam pair consumed), and a variant missing the second
  traversal REFUSES.

Each fixture: exact float values written at 17 significant digits; the
test asserts round-trip equality (H-3: put the `// H-3` opt-out on the
same line as any float-equality assertion).

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the
queue shim). Do not invoke cargo by absolute path; do not unset the shim.
New modules carry `#![deny(clippy::unwrap_used)]` (H-1). Float comparisons
in tests: mark the line with `// H-3` (same line, not above). Results go
at the WORKTREE ROOT as `RESULT.json`, status "done", notes listing (a)
the public API surface you shipped, (b) any judgement you exercised.
COMMIT BEFORE writing RESULT.json.

## Decisions already made (do not relitigate)

1. New crate, not an extension of truck-evidence (frozen-`evidence` rule).
2. The crate depends only on serde/serde_json - NO truck-geometry,
   NO truck-certified dependency. Geometry types enter later packets
   behind generics.
3. Field and variant names above are the contract (spec s5); renaming
   them is a spec change, not a worker choice.
4. `Outcome` is a new three-valued enum, NOT a replacement of the
   existing `Outcome` in the certified crates (that one stays; BC-040
   wraps).
5. THE ONE JUDGEMENT YOU OWN (record reasoning in RESULT notes): the
   internal representation of `RefusalLocation`/`DecisionLocation` boxes -
   typed struct vs tagged strings. Constraint: the crate cannot name
   geometry types, and BC-050/BC-060 must be able to fill every field.

## Done-when

1. fmt green; `cargo check -p truck-epistemics --locked --all-targets`
   green; clippy clean on the new crate; root `cargo check --locked
   --all-targets` green (the member line composes).
2. `cargo test -p truck-epistemics --locked` green: fixture kit parses
   and asserts; every refusing constructor demonstrated by a test; the
   doc-comment contract on `DeviationUncertified` asserted by a test
   that reads the doc? NO - assert it by a compile-time type-level
   marker or a unit test on the enum's documented intent; simplest: a
   test named `deviation_uncertified_is_p5_only` that constructs a
   LocatedRefusal with property P5 + that kind and one with P4 asserting
   the pair is what the pipeline must refuse to produce (document-level
   pin).
3. RESULT.json at the WORKTREE ROOT, status "done". COMMIT FIRST.

```yaml
id:          BC-SHIM-1
contract:    [BC-SHIM-1]
class:       mechanical
crates:      [truck-epistemics]
needs:       []
depends_on:  []
write_allow:
  - vendor/truck/truck-epistemics/**
  - vendor/truck/truck-epistemics/tests/shim_contract.rs
  - Cargo.toml
  - Cargo.lock
  - loop/results/BC-SHIM-1.json
read_allow:
  - docs/BOOLEAN_CONSTRUCTION_BUILD_SPEC.md
  - docs/BOOLEAN_CONSTRUCTION_PACKET_SET.md
  - docs/FORMAL_SYSTEM_BREP_GENERATION.md
  - vendor/truck/truck-base/src/evidence.rs
  - vendor/truck/truck-evidence/src/contact/mod.rs
tests_required: [vendor/truck/truck-epistemics/tests/shim_contract.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'DeviationUncertified' vendor/truck/truck-base/src/evidence.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'pub trait SplineSsiEntry' vendor/truck/truck-evidence/src/contact/mod.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'Periodicity contract' docs/FORMAL_SYSTEM_BREP_GENERATION.md"}
  - {id: A4, min: 1, cmd: "grep -cE 'members' Cargo.toml"}
  - {id: A5, min: 1, cmd: "grep -cE 'deviation_uncertified' truck123d/src/bd_bridge.rs"}
  - {id: A6, min: 1, cmd: "grep -cE 'boolean_with_policy' docs/BOOLEAN_CONSTRUCTION_PACKET_SET.md"}
budget:      {turns: 20, ctx_tokens: 100000}
```
