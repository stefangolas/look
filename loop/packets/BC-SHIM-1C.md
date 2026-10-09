# WORK PACKET BC-SHIM-1C - shim amendment 3: realized-root identity, the certified root cache contract, decision evidence identity, and the coverage frontier (the T-notes S3/S4/S5/S6 infrastructure)

Status: **READY** (authored 2026-10-09; depends on BC-SHIM-1). Class:
contract freeze (additive to the BC-SHIM-1 crate). Source of truth:
`docs/BC_THEORY_NOTES_T1_T9.md` §S3–S6 and T3.1 — the definitions below are
copied from there; this packet freezes them as Rust types. These types are
consumed by BC-030 (ParamTrace carries realization/pair/branch ids), BC-050
(windows cut from realized roots; the coverage frontier), BC-060
(DecisionKey on every decision), and BC-070 (chain invalidation by
dependency).

## Task (all additive in `vendor/truck/truck-epistemics/`)

1. **Realized identity (S3)**:
   `RootKey { provenance_root: String, realization_id: u64, geometry_version: u64 }`
   and `CarrierRef { root: RootKey, lifted_window: Option<(u,v) box>,
   quotient_and_sheet_id: Option<u64> }`. Windows are cut from the realized
   root, never from an earlier approximate window — encode this as a
   constructor that REJECTS a CarrierRef whose root is itself a window
   (provenance chain check).
2. **DecisionKey (S5)**:
   `DecisionKey { realized_root_keys: Vec<RootKey>, semantic_locus_id:
   String, decision_kind: DecisionKind, required_versions: Vec<u64>,
   chart_sheet_data: Option<u64>, policy_family: String }`. The evidence
   ledger keys by DecisionKey: a reuse is valid only while its
   dependencies (versions) match — provide `is_valid_for(&self, current:
   &DecisionKey) -> bool` implementing the S5 dependency rule, and make
   the ledger's reuse path require it (no unconditional first-value-wins;
   a snap creates a NEW realization id and invalidates affected
   descendants — provide `invalidate_descendants`).
3. **Coverage frontier (S6)**: `CoverageFrontier` — a set of regions each
   in state `{ Excluded(certificate_ref), Solved(model_ref), Pending }`;
   `split(region, covering_partition)` replaces a region by its covering
   children (verified partition: the union check is the constructor's
   obligation — represent it as a closure/token the caller supplies).
   Provide `is_complete()` (no Pending leaves) and `pending(): &[Region]`.
   **Theorem S6.1's hypothesis (no pending leaves) is what R2's coverage
   hypothesis consumes** — document that on the type.
4. **ParamTrace payload (T3.1)**: the locus payload struct exactly as the
   T-notes specify (realization_id, pair_key, branch_id, joint_nodes:
   Vec<JointNode> with aligned (u,v,s,t) + node_enclosures,
   lifted_chart_transitions, spans_or_span_references, endpoint_event_ids,
   closure_evidence, coverage_references, unresolved_obligations). No
   geometry dependencies — joint nodes are typed placeholders the
   geometry crates fill.
5. Tests: identity round-trips; the provenance-chain rejection; the S5
   dependency/invalidation rule (a snap invalidates trim-dependent
   descendants, keeps root-only facts); the frontier's complete/pending
   logic; ParamTrace serde round-trip.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the
queue shim). Do not invoke cargo by absolute path; do not unset the shim.
New modules carry `#![deny(clippy::unwrap_used)]` (H-1). Float comparisons
in tests: `// H-3` on the same line. Results at the WORKTREE ROOT as
`RESULT.json`. COMMIT BEFORE writing RESULT.json.

## Done-when

1. fmt green; `cargo check -p truck-epistemics --locked --all-targets`
   green; clippy clean; workspace check composes.
2. `cargo test -p truck-epistemics --locked` green (new + existing).
3. RESULT.json at the WORKTREE ROOT, status "done". COMMIT FIRST.

```yaml
id:          BC-SHIM-1C
contract:    [BC-SHIM-1C]
class:       mechanical
crates:      [truck-epistemics]
needs:       []
depends_on:  [BC-SHIM-1]
write_allow:
  - vendor/truck/truck-epistemics/src/**
  - vendor/truck/truck-epistemics/tests/bc_shim_1c_identity.rs
  - loop/results/BC-SHIM-1C.json
read_allow:
  - docs/BC_THEORY_NOTES_T1_T9.md
  - docs/BOOLEAN_CONSTRUCTION_BUILD_SPEC.md
tests_required: [vendor/truck/truck-epistemics/tests/bc_shim_1c_identity.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'pub struct Policy' vendor/truck/truck-epistemics/src/lib.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'realized_root' docs/BC_THEORY_NOTES_T1_T9.md"}
  - {id: A3, min: 1, cmd: "grep -cE 'pub struct TrimmedFace' vendor/truck/truck-epistemics/src/lib.rs"}
budget:      {turns: 12, ctx_tokens: 70000}
```
