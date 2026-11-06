# WORK PACKET V6HOIST-1 — stop re-scanning the whole solid on every membership ray

Status: **READY** (2026-11-05). Owner: "Lets do this" (the two high-confidence
fixes from the monocoque hot-path profile, recorded in loop/STATE.md TRAPS).

Measured (RIP sampler, quick build with line tables, monocoque cut, 297 samples):
- V6's membership funnel had 31% of samples.
- 45.7% of the funnel's samples were in `solid_bounds` / `Patch::unit_weight`.
- The single hottest line is `truck123d/src/oracle/membership.rs:276`
  (`unit_weight`, 9.4% of all samples).

Two pieces of repeated, identical work:
1. **`cast_ray_with`** (`membership.rs:3083`) calls `solid_bounds(patches)`
   at :3093 and again through `solid_scale(patches)` at :3119, **on every
   ray**. `patches` does not change between rays.
2. **`solid_bounds`** (`membership.rs:2776`) calls `patch.unit_weight()` for
   **every control point** of every patch. `unit_weight` re-scans all of that
   patch's weights (`membership.rs:276`), and the answer is fixed per patch.

**Behaviour-neutral speed change.** Every value computed must be bit-identical.

**Compute budget: ≤ 1 h, a hard stop.**

```yaml
id: V6HOIST-1
class: mechanical
crates: [truck123d]
needs: []
links: [R6-assemble]
target_level: 1
write_allow:
  - truck123d/src/oracle/membership.rs
  - truck123d/tests/v6hoist1_bounds_once.rs
  - loop/registry/**
budget: {turns: 50, ctx_tokens: 200000}
```

House rules:
- Every cargo invocation goes through the queue. `CARGO_BUILD_JOBS=2`. Run
  tests with `--profile quick`. Never run the full suite.
- **G9: `membership.rs` is 22,923 lines, over its size cap. It must not
  grow.** Make the change line-neutral or shrinking: reuse the bounds
  already computed rather than adding helpers. If a helper is unavoidable,
  remove at least as many lines nearby (for example, `solid_scale` can become
  a two-line wrapper over a scale-from-bounds computation).
- No change to any computed value: bounds, scales, tolerances, crossings,
  grades and refusals must be bit-identical.
- `// H-3` on the same line as any float literal in a test.
- **Registry:** after your last code change, run `cargo build --profile quick
  -p repscan`, then `repscan --check`. Review each new site in RESULT.json;
  then `--write-counts`, `--emit-dataflow`, `--emit-boolean-census`,
  `--emit loop/registry/registry.json`; commit `loop/registry/`. If only line
  numbers moved fail-open tags, rebuild those files' `failopen.toml` entries
  from `--suggest-failopen` and show the total is unchanged.
- RESULT.json at the worktree root, **not committed**. Commit your work.

## The change

1. **`solid_bounds`:** evaluate `patch.unit_weight()` **once per patch**, before
   the control-point loop, and branch on that value inside it.
2. **`cast_ray_with`:** compute the bounds once (as it does at :3093) and
   derive the isolation scale **from those same bounds**, instead of calling
   `solid_scale(patches)`, which re-runs `solid_bounds`. The scale formula
   must stay exactly the one `solid_scale` uses, so the value is identical.
3. Leave the other callers (`build_hierarchies` :3017, the per-patch uses at
   :2646, the test uses) as they are unless they are inside a per-ray loop.
   Report any you find that are.

## Tests (`truck123d/tests/v6hoist1_bounds_once.rs`)

- **Identity:** on a small rational and a small polynomial solid (reuse an
  existing fixture builder in `membership.rs`'s tests or the analytic box
  rows), `certified_volume_bracket` returns bit-identical results before and
  after. Compare against literal values computed at base, recorded in the
  test with `// H-3`.
- **The existing V6 unit test** (`realize::tests::the_composed_analytic_row_constructs_and_v6_agrees`)
  still passes.
- **The number:** time `v6_volume_check` on the monocoque cut, once at base
  and once after (`#[ignore = "measurement tier"]`), on an otherwise idle
  machine. Record both in RESULT.json.

## Formal model

- **H1 (measured at L1: the identity test's bit comparison):** every value
  is bit-identical.
- **H2 (measured at L2: the monocoque `v6_volume_check` wall seconds, base
  vs after):** the funnel's time drops by roughly the re-scan share,
  about 35–55%.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| H1 holds; V6 on the monocoque is 35–55% faster | the re-scan was the cost, as profiled | merge |
| H1 holds; < 20% faster | the profile over-weighted the re-scan (thin samples) | report; merge only if a measurable saving remains |
| any value differs | the change was not neutral | STOP |
| `membership.rs` grew | G9 | restructure; do not merge growth |
| all hypotheses hold, conclusion fails | an implementation bug | report |
| a value outside every enumerated class | the map is incomplete | STOP; report |

## Callers (traced 2026-11-05 at 58d8341c)

- **Link:** R6-assemble (post-construction V6). `v6_volume_check`
  (`truck123d/src/realize/mod.rs:142`) calls `bd_bridge::certified_volume_bracket`,
  which reaches `cast_ray_with` (`truck123d/src/oracle/membership.rs:3083`, called
  at :3252, :3322, :6409), and that calls `solid_bounds` (:2776) and
  `solid_scale` (:2802). `build_hierarchies` (:3017) calls `solid_scale` once
  per solid.

## Done-when

- Both hoists are in place, and `membership.rs` did not grow.
- The identity test and the V6 unit test pass.
- Base and after timings are recorded.
- The registry is regenerated; RESULT.json written; ≤ 1 h.
