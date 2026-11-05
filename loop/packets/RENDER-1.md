# WORK PACKET RENDER-1 — the first render of the monocoque cut: assembled boundary -> faceted GLB -> look

Status: **READY** (2026-11-05). Owner: "Yeah do all that" (render the
monocoque now that EC-1 builds it). Build first, certify as coverage: this
render is **FloatDecided** and is labelled as such. It is a picture of what
the kernel built, not a claim that it is right. CORR-1 owns correctness.

**Compute budget: ≤ 45 min, a hard stop.** One real monocoque realize run
(about 5 min) is the whole real-geometry spend.

```yaml
id: RENDER-1
class: measurement
crates: [truck123d]
needs: [EC-1]
links: [R6-assemble]
target_level: 1
write_allow:
  - truck123d/tests/render1_mono_glb.rs
  - loop/geomap/f1__monocoque/render1.json
budget: {turns: 40, ctx_tokens: 160000}
```

House rules:
- Every cargo invocation goes through the queue. `CARGO_BUILD_JOBS=2`. Run
  the test with `--profile quick`.
- **Test-only.** No production code changes. The new file follows H-1:
  nothing unwraps, expects or panics in helpers; return `Result<_, String>`
  and propagate with `?`, like `pb_glb_emit.rs`.
- `// H-3` on the same line as any float literal.
- The GLB goes to `loop/geomap/cache/f1__monocoque/render1.glb`
  (git-ignored), never committed.
- RESULT.json at the worktree root, **not committed**. Commit your work.

## What to build

One test, `#[ignore = "measurement tier: RENDER-1 real monocoque cut"]`, in
`truck123d/tests/render1_mono_glb.rs`:
1. Build the cut tree exactly as `rep1_map_and_registry.rs`'s `mono_cut()`
   does: `mono_skin.json` minus `mono_cavity.json`, from
   `corpus/ttc/trees/f1/fixtures/`.
2. `realize_tree(&tree)`. If it refuses, record the refusal in render1.json
   and stop (that is an outcome, not a failure of this packet).
3. `SolidSet::assembled()` gives the welded `LeafBoundary`. For every face,
   map `face.loop_()` through `boundary.vertices()` and triangulate with
   `truck_shapeops::boolean::nassemble::triangulate_loop`. Emit one mesh
   (positions as `f32` in model units, `u32` indices) through
   `truck123d::emit_glb`, as a single root node named `monocoque` with one
   neutral color.
4. Write the GLB. Write `render1.json` with:
   - the face count, vertex count and triangle count;
   - the bounding box;
   - the number of faces whose loop triangulated to zero triangles (degenerate), or skipped;
   - the wall time;
   - the grade note ("FloatDecided; faceted from the assembled cell loops,
     no surface refinement").

The faceting is from the assembled cell loops only, with no surface
refinement, so curved faces render as their polygon loops. That is enough to
see gross errors (missing regions, inverted shells, holes).

## Formal model

- **H1:** the cut constructs, and the assembled boundary triangulates with
  zero or few degenerate faces.
- **H2:** the GLB is valid: `emit_glb` accepts it, and `look inspect` reads it.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| GLB written, `look inspect` reads it | the first picture exists | orchestrator renders it and reviews it against OCC's reference |
| many faces triangulate to nothing | the assembled loops are degenerate or non-planar enough to defeat the fan triangulator | report the count and 10 examples; a better triangulator is a follow-up |
| `realize_tree` refuses | a regression since EC-1 | STOP; report the refusal |
| all hypotheses hold, conclusion fails (a valid GLB, but `look` shows an obviously wrong shape) | the kernel built a wrong solid, or the faceting is wrong | report; CORR-1 decides which |
| a value outside every enumerated class | the map is incomplete | STOP; report |

## Callers (traced 2026-11-05 at 36b60a31)

- **Link:** R6-assemble. Test-only. It reads `realize_tree`'s output
  (`truck123d/src/realize/mod.rs:93`) through `SolidSet::assembled`
  (`truck123d/src/realize/solid_set.rs:105`), and calls
  `nassemble::triangulate_loop`
  (`vendor/truck/truck-shapeops/src/boolean/nassemble.rs:697`) and
  `emit_glb` (`truck123d/src/glb_emit.rs:154`). No production caller; an
  island by design.

## Done-when

- The test is committed, has run once on the real cut, and the GLB is written.
- `render1.json` is committed.
- `cargo check --profile quick -p truck123d --tests` passes.
- rustfmt clean; RESULT.json with the outcome row; ≤ 45 min.
