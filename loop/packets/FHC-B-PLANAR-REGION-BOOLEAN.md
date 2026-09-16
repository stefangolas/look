# WORK PACKET FHC-B-PLANAR-REGION-BOOLEAN — route non-nested planar profile booleans through the certified funnel

Measured 2026-09-16 (fresh release pyd at HEAD, serial door runs, installed
pyd untouched):

- `hypercar/lighting` refuses `E_NESTING_INVALID` at carrier `face_boolean`,
  phase admission, via `_profile_boolean` (bounded wall). NOTE: the long-
  standing "lighting HANGS" record is STALE — the row answers typed fast
  since the MEM-1/MEM-2 cost fixes.
- `hypercar/suspension_front` refuses the same code at the same site (0.1 s).
- The refusal site is DOOR-side data validation (`corpus/ttc/door.py:1656`
  `_profile_boolean`): the recorded planar profile boolean admits ONLY the
  strictly-nested two-contour annular section (single outer ring, single
  inner ring, outer encloses inner). Its own docstring states the scope
  boundary: "There is no 2D boolean machinery: a genuine boolean is a
  different carrier."
- The kernel's landed multi-contour support (`prism_section_rings`,
  `bd_bridge.rs:7656`) already serves outer+holes for the SECTION-PRISM
  carrier — but the section-prism boolean cell refuses at admission today
  (measured: `hypercar/brakes` refuses `section_prism*section_prism` at
  phase admission), so section prisms are not currently funnel carriers.

The corpus rows need planar profile booleans whose contours are NOT
strictly nested: crossing rings (a cut that splits the outer region) and
rings outside the outer boundary. The pre-made decision below routes them
through the certified funnel as prism booleans — every piece is landed
machinery; no new theory, no approximate 2D clipping.

```yaml
id:          FHC-B-PLANAR-REGION-BOOLEAN
contract:    [FHC-B-PLANAR-REGION-BOOLEAN]
class:       design
crates:      [truck123d]
depends_on:  []
write_allow:
  - corpus/ttc/door.py
  - truck123d/src/bd_bridge.rs
  - truck123d/src/facade.rs
  - truck123d/tests/planar_region_boolean.rs
read_allow:
  - docs/F1_HYPERCAR_GAP_REGISTER.md
  - docs/MONO8_THEORY_STATEMENT.md
tests_required: [truck123d/tests/planar_region_boolean.rs]
anchors:
  - {id: A1, min: 3, cmd: "grep -cE 'E_NESTING_INVALID' corpus/ttc/door.py"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn prism_section_rings' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 3, cmd: "grep -cE 'is_funnel_carrier' truck123d/src/facade.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

Anchors measured 2026-09-16 at HEAD `237851bd` (A1=5, A2=1, A3=5).
Re-measure EVERY anchor at dispatch.

## Pre-made judgements (do not relitigate; deviations go in RESULT notes)

1. **The certified-funnel route, not 2D clipping.** A planar profile
   boolean whose contours are not strictly nested is recorded and certified
   as the corresponding BOOLEAN OF PRISMS: for a straight (z-axis) extrusion
   the prism over `region(A op B)` is exactly the prism boolean
   `prism(A) op prism(B)` (extrusion commutes with the planar boolean for
   straight prisms — the recorded-solid identity, not an approximation).
   The door records the row as the prism BooleanOp; the kernel certifies it
   through the landed funnel exactly like any other admitted pair. NO 2D
   polygon-clipping machinery is introduced anywhere.
2. **The carrier widening is the kernel change.** The extruded-section
   prism carrier joins the funnel-carrier set (`is_funnel_carrier`,
   `facade.rs:131`) so `section_prism x section_prism` (and the face-
   boolean-recorded form) routes into the fixed gate order instead of
   refusing `NonCanonicalCarrier` at the class consult. Fine-grained
   verdicts (certified bracket or typed stage refusal) are then decided at
   the geometry granularity, per the MONO-8 discipline recorded at
   `facade.rs:205-218`.
3. **The nested fast path is untouched.** A strictly-nested two-contour
   section takes the EXISTING `_profile_boolean` path with bit-identical
   recorded rows (regression-pinned). The widened route engages only where
   the door today refuses `E_NESTING_INVALID`.
4. **Ambiguity still refuses typed.** Non-coplanar contours, ambiguous
   correspondences, or a form the recording arm cannot express refuse
   `E_NESTING_INVALID` (or the landed typed vocabulary) exactly as today —
   the widening admits crossing/outside rings, it does not admit guessing.
5. **No verdict changes elsewhere.** Rows that construct today construct
   with bit-identical facts; the doors' other recording arms are untouched
   beyond `_profile_boolean`'s widened branch.
6. **Depth-1 discipline.** The recorded prism boolean follows the landed
   depth-1 composition rule (a boolean of a boolean result still refuses
   `BooleanResultOperand`). No new solver, no new refusal vocabulary beyond
   the funnel's existing typed stages.

## Done-when

1. `cargo check -p truck123d --tests --locked` green; `cargo fmt --all --
   --check` clean.
2. New suite `truck123d/tests/planar_region_boolean.rs` green (NEW FILE: no
   `unwrap`/`expect` in helpers without a same-line justification):
   (a) a crossing-rings planar cut (the recorded lighting/
   suspension_front shape, simplified) routes through the funnel and its
   facts match an independent volume derivation;
   (b) a strictly-nested annular section takes the existing path with
   bit-identical facts (regression pin);
   (c) an outside-ring boolean certifies;
   (d) an ambiguous form still refuses typed.
3. Existing suites green unmodified: `trim_prism_extrude_admission`,
   `planarity_router`, `facts_cache`.
4. Door probe re-run (fresh python per row, serial, staged release pyd),
   recorded in RESULT: `hypercar/lighting` AND `hypercar/suspension_front`
   — the `E_NESTING_INVALID` refusal must be GONE: each row either
   CONSTRUCTS or refuses typed from a LATER stage, wall recorded.
   `hypercar/brakes` (`section_prism*section_prism`) is the sentinel for
   judgement 2: its cell consult must now ROUTE (record its verdict,
   whatever it is).
5. `RESULT.json` at the worktree root. **COMMIT the work BEFORE writing
   RESULT.json.**

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the
queue shim). Do not invoke cargo by absolute path. H-3: float comparisons
in tests take a same-line `// H-3` opt-out. Door runs are serial, never
concurrent. `corpus/ttc/door.py` is IN this packet's write set (harness
widening, the DOOR-ENVELOPE-GATE-WIDEN precedent) — edit ONLY the
`_profile_boolean` branch and its immediate helpers; any other door edit is
out of scope.
