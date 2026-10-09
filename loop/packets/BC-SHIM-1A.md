# WORK PACKET BC-SHIM-1A - shim amendment: freeze the spline x spline SSI seam and the SplineFaceCarrier (parallel carrier path; ZERO CanonicalCarrier ripple)

Status: **READY** (authored 2026-10-09 at the post-BC-SHIM-1 HEAD). Class:
contract freeze (amendment to BC-SHIM-1). Governing spec:
`docs/BOOLEAN_CONSTRUCTION_BUILD_SPEC.md` s5 (C3) + s8 (gap 1: "B-spline
admission to the shapeops pipeline"); wave plan s4. This amendment exists
because BC-020 and BC-030 correctly stopped SPEC_GAP: the only landed seam
(`SplineSsiEntry`, truck-evidence `contact/mod.rs:679`) is **spline x
analytic** (CL-001), and extending `CanonicalCarrier` would ripple to 254
sites across 12+ files - a design decision, pre-made here instead.

## The decision being frozen (do not relitigate)

1. **A PARALLEL spline carrier path, not an enum extension.**
   `CanonicalCarrier` is untouched. Spline faces enter the boolean world
   through a new self-contained carrier + seam pair in truck-evidence,
   beside the existing spline x analytic seam (same crate, same patterns,
   zero ripple to the 254 matcher sites).
2. **shapeops admission of spline faces moves to BC-050/BC-060** (the
   stages that actually gain spline arms). Until then, every shapeops
   stage that cannot handle a spline face refuses typed - that typed
   refusal chain IS the capability probe's expected instrument.
3. The carrier's surface form is the corpus loft's own: clamped
   homogeneous `BSplineSurface<Vector4>` (the form `extract_patches` and
   the existing evidence seam already speak).

## Task (new module `vendor/truck/truck-evidence/src/contact/spline_pair.rs`, wired into `contact/mod.rs`)

1. **`SplineFaceCarrier`**: `{ surface: BSplineSurface<Vector4>,
   periodicity: Periodicity, tolerance: f64 }` where `Periodicity` is
   `{ Open, ClosedU, ClosedV, ClosedUV }`. Refusing constructor:
   non-finite control points or non-positive tolerance refuse (typed,
   naming the defect). `Clone` + `Debug`.
2. **`SplineSplineSsiEntry`** trait (the spline x spline sibling of the
   landed `SplineSsiEntry`):
   - `fn intersect_pair(&self, a: &SplineFaceCarrier, b:
     &SplineFaceCarrier, budget: &mut Budget) -> SplinePairOutcome` -
     the FULL intersection curve set: one or more components, each a
     parameter-space polyline on BOTH faces (pairs of (u,v) points),
     with an optional certified box per node (Option - the tracer has
     them; a float backend may not), a `closed` flag per component, and
     per-component terminal classification input (the node coordinates
     the edge test consumes).
   - `SplinePairOutcome`: `Curves(Vec<SplinePairComponent>)` |
     `Unresolved { witness: String, location: String }` |
     `Refused(Refusal)` - never a panic.
3. **Set-once registry** exactly like the sibling
   (`SPLINE_SPLINE_SSI: Mutex<Option<Box<dyn SplineSplineSsiEntry>>>`,
   `set_spline_spline_ssi_entry` + `take_spline_spline_ssi_entry` +
   `spline_spline_ssi_entry()` accessor returning Option).
4. Doc-comments carry the contract: the impl lives OUTSIDE
   truck-evidence (the door crate owns the tracer; BC-030 implements);
   shapeops consumes only the trait; an empty slot is a typed
   `Unresolved`, never a panic.
5. Tests (`vendor/truck/truck-evidence/tests/bc_shim_1a_spline_pair.rs`):
   (i) the carrier's refusing constructors; (ii) registry set-once
   semantics (second set refuses; take-then-set works); (iii) an empty
   slot reads None; (iv) a fixture round-trip: a `SplinePairComponent`
   with two nodes and certified boxes serializes (serde) and
   deserializes equal (`// H-3` on float lines).

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the
queue shim). Do not invoke cargo by absolute path; do not unset the shim.
New modules carry `#![deny(clippy::unwrap_used)]` (H-1). Float
comparisons: `// H-3` same line. Results at the WORKTREE ROOT as
`RESULT.json`. COMMIT BEFORE writing RESULT.json.

## Done-when

1. fmt green; `cargo check -p truck-evidence --locked --all-targets`
   green; clippy clean on the diff; `cargo check --locked --all-targets`
   green (workspace composes).
2. `cargo test -p truck-evidence --locked` green (new tests + existing
   evidence suites unchanged).
3. RESULT.json at the WORKTREE ROOT, status "done". COMMIT FIRST.

```yaml
id:          BC-SHIM-1A
contract:    [BC-SHIM-1A]
class:       mechanical
crates:      [truck-evidence]
needs:       []
depends_on:  [BC-SHIM-1]
write_allow:
  - vendor/truck/truck-evidence/src/contact/spline_pair.rs
  - vendor/truck/truck-evidence/src/contact/mod.rs
  - vendor/truck/truck-evidence/src/lib.rs
  - vendor/truck/truck-evidence/tests/bc_shim_1a_spline_pair.rs
  - loop/results/BC-SHIM-1A.json
read_allow:
  - docs/BOOLEAN_CONSTRUCTION_BUILD_SPEC.md
  - docs/BOOLEAN_CONSTRUCTION_PACKET_SET.md
  - vendor/truck/truck-epistemics/src/lib.rs
tests_required: [vendor/truck/truck-evidence/tests/bc_shim_1a_spline_pair.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'pub trait SplineSsiEntry' vendor/truck/truck-evidence/src/contact/mod.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'pub struct Policy' vendor/truck/truck-epistemics/src/lib.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'BSplineSurface' vendor/truck/truck-evidence/src/contact/mod.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'pub struct TrimmedFace' vendor/truck/truck-epistemics/src/lib.rs"}
budget:      {turns: 14, ctx_tokens: 80000}
```
