# WORK PACKET REP-1 — mechanical enforcement of the pipeline map and a representation registry

Status: **READY** (GM-4 merged 8ae69acc; owner 2026-11-03: ship REP-1 and REP-2 before more slit work). Authored
2026-11-01; owner: "Ok send it" to the design (conversation 2026-11-01:
the map checks wiring between stages, the registry checks the data's
representations; both must be impossible to let go stale).

```yaml
id: REP-1
class: design
crates: [truck123d, truck-shapeops, truck-epistemics]
needs: [GM-4]
links: [R0-normalize, R1-leaf, R2-contact, R3-split, R4-classify, R5-select, R6-assemble]
target_level: 3
write_allow:
  - tools/repscan/**
  - Cargo.toml
  - Cargo.lock
  - loop/registry/**
  - truck123d/src/realize/mod.rs
  - truck123d/src/realize/leaf/mod.rs
  - truck123d/src/realize/leaf/loft.rs
  - truck123d/src/realize/leaf/prism.rs
  - vendor/truck/truck-shapeops/src/boolean/nary.rs
  - vendor/truck/truck-shapeops/src/boolean/float_cover.rs
  - vendor/truck/truck-shapeops/src/boolean/float_trace.rs
  - vendor/truck/truck-shapeops/src/boolean/face_arrangement.rs
  - vendor/truck/truck-shapeops/src/boolean/nclassify.rs
  - vendor/truck/truck-epistemics/src/realize.rs
  - truck123d/tests/rep1_map_and_registry.rs
budget: {turns: 100, ctx_tokens: 350000}
```

House rules: every cargo invocation goes through the queue;
`CARGO_BUILD_JOBS=2`; quick profile; `// H-3` on float-literal lines in
tests; no bare length literals in comments; rustfmt changed files;
RESULT.json at the worktree root, **not committed**; commit your work.
**Behaviour rule:** apart from step 2's refusal `stage` labels, production
output must not change: the g2 real-cut lines (`G-2 `, `G-3C cover:`,
`G-3C2 `, `G-3B R3:`, `G-8 `) must be byte-identical before and after,
except a `stage=` field, which must change only from `R2` to the stage that
actually refused. `loop/verify.py`, `loop/assembly/**` and `loop/ORCHESTRATOR.md`
are orchestrator-owned: do not edit them. The orchestrator wires your tools
into verify at merge.

## What exists (do not rebuild)

- `truck_epistemics::realize::Stage` (R0..R9) serializes to the map's link
  ids. `truck123d/tests/rz12_skeleton.rs::stages_match_the_realize_map_exactly`
  (G1) pins `STAGES` == `realize.yaml`'s link list.
- `realize::first_not_built_link` computes the frontier.
- `loop/assembly/check.py realize` computes static levels. Its callers were
  re-pointed at 51b1d3fe: all links are level 2, with 0 islands.
- `stage()`/`stage_run()` in `truck123d/src/realize/mod.rs` run one stage
  with its checker.

## Part A — the map, enforced

1. **Static, both directions.** Write
   `loop/registry/map_static.py`, which runs `loop/assembly/check.py realize`
   and exits nonzero if any link is below level 2, or if a map
   caller/callee symbol does not resolve. Add a test in
   `rep1_map_and_registry.rs`: every `Stage::Rk` used in a `stage(` or
   `stage_run(` call in `truck123d/src/realize/mod.rs` is a map link, and
   every map link R0–R8 is used by exactly one such call. Today R3–R6 are
   not (step 2).
2. **One stage per wrapper.** `realize_csg_uncached` runs
   `realize_nary` (R2 through R6) inside ONE `stage(Stage::R2, …)`, so an R4
   refusal is labelled `stage: R2` (measured: the mono R4 refusal reads
   `stage: R2 … residual: "R4-classify"`). Split it: R2, R3, R4, R5 and R6
   each run under their own `stage(Stage::Rk, …)`, calling the existing
   shapeops functions (`nary_contact`, `upgrade_contacts`, `nary_split`,
   `nary_classify`, `nary_select`, `nary_assemble`). Expose any of them that
   are not `pub` with the narrowest visibility that works. Keep
   `realize_nary` / `realize_nary_from_contacts` for their other callers,
   unchanged. The composition must be the same sequence of calls with the
   same arguments, so the realized values are byte-identical.
3. **Dynamic trace.** `stage_run` records, per process, an ordered trace of
   `(stage id, outcome: ok | refused(kind) | checker_disproven, wall_ms)`,
   readable through a `pub fn stage_trace() -> Vec<…>` and reset per
   top-level `realize_tree` call. The test runs the real mono cut (the
   `g2_mono_cut_graded_cover` fixture path) and asserts that:
   - the trace is a prefix of the map's link order;
   - every stage before the last one is `ok`;
   - the last one is the refusal that `first_not_built_link` / the refusal
     names.
   Write the trace to `loop/registry/mono_stage_trace.json`.

## Part B — the registry, enforced

4. **`tools/repscan`:** a small Rust binary (a workspace member,
   `publish = false`, using `syn` with `full` and `visit` features; `syn`
   2.x is already in `Cargo.lock`). No regex parsing of Rust. It scans the
   files in this packet's `write_allow` that are under `src/` and emits JSON:
   every struct field, and every function returning a value, with its type.
   - **Geometric types are computed, not listed:** `f64`, `[f64; N]`,
     `Point*`, `Vector*`, `Matrix*`, NURBS/BSpline types, `RationalNet`,
     `u64` fields or returns whose name contains `id`, `key`, `digest` or
     `identity`, and, by closure, any struct in the scanned files that has a
     geometric field (directly, or through `Option`, `Vec`, arrays, tuples or
     references).
   - **Where tags live (amended 2026-11-02; the G9 size ratchet).** Five
     of these files are already over their G9 line cap (`leaf/mod.rs` 1847,
     `leaf/loft.rs` 3174, `leaf/prism.rs` 1777, `nary.rs` 4140,
     `nclassify.rs` 1882, all over 1500), and G9 charges any growth. So:
     - in a file **over its cap**, tags go ONLY in the sidecar
       `loop/registry/tags.toml`, one entry per item, keyed by its stable
       item path (`<file>::<item>[::<field>]`, e.g.
       `boolean/nary.rs::LeafBoundary::vertices`), never by line number;
     - in every other file, an inline doc tag is preferred, and the sidecar
       is allowed.

     `repscan --check` treats both sources as one registry. It fails on:
     - a geometric item with no tag in either source;
     - a sidecar entry whose item no longer exists;
     - an item tagged in both.

     So the sidecar cannot go stale. **Your diff must not add a line to any
     over-cap file** (`wc -l` each at the end). Step 2's split goes in
     `realize/mod.rs` (841 lines, under its cap).
   - Every geometric field and every geometric-returning `fn` (including
     private ones) must carry a tag (inline doc tag or sidecar entry):
     `@rep(entity=<V|E|F|Seed|Arc|DcelV|DcelE|Fragment|Leaf|Contact|Other>,
     form=<name>, role=<authoritative|derived>[, from=<entity.form>])`, or
     `@rep(none, "<reason>")`.
   - `repscan --check` exits nonzero on:
     - an untagged geometric item;
     - a tag that does not parse;
     - a `derived` tag without `from`;
     - a `from` that names no registered (entity, form);
     - any key or identity built from an address (`as_ptr() as usize`,
       `as *const _ as usize`, `std::ptr::addr_of!` cast to an integer),
       the FV-1 class.
4b. **Fail-open checks** (added 2026-11-02; owner-reviewed external
   proposal, each check tied to a documented past failure). `repscan
   --check` also flags, in the scanned files:
   - **semantic defaults:** `unwrap_or` / `unwrap_or_else` / `unwrap_or_default`
     whose argument is an enum variant or a `bool` literal, on an
     `Option` of a provenance, identity, segment-kind or grade type
     (C-5's fallback label; `remap_float_cell`'s `FaceBoundary` / `false`);
   - **silent loss:** a `let … else { continue }`, bare `return`, or
     `if let Some(..) = lookup { insert }` with no else, where the lookup
     produces an identity or a DCEL/vertex index (`canonical_vertices`; the
     259 G-3C slit drops);
   - **defaulted trait methods** returning an empty collection or `None`
     (PROJ-001: `search_parameter_seeds`);
   - **literal verdicts:** a string or numeric literal assigned to a field
     or format argument named `*relation*`, `*verdict*`, `*conflicts*` or
     `*cause*` (the ARR `pair_relation` literal; `conflicts=0`).
   A flagged site passes with `// @failopen(ok, "<reason>")` on the same
   line (a trailing comment adds no line, so it is allowed in over-cap
   files; or a sidecar entry in `loop/registry/failopen.toml`), and those tags are counted in `loop/registry/failopen.count`, the
   same ratchet as step 7. **Audit mode:** the count written at L0 is the
   ceiling; only new sites fail. Report the L0 list by file:line. Add a
   known-answer control for each of the four patterns to
   `repscan_controls_fail_as_expected`.
5. **Annotate** every geometric item the scan finds in those files. Expected
   at minimum, from the type audit (`loop/POSSIBILITY_ATLAS.md` §10e):
   - `LeafBoundary.vertices`: V.stored;
   - `LeafFace.loop_`, `carriers`, `net`: per-side carrier labels, F.net;
   - `RationalNet` points/weights/knots/`loop_uv`: F.surface, F.trim;
   - the chord: every function that interpolates between two loop vertices
     to produce an edge point is `E.chord`;
   - the side of a face net (`E.side_on_face`);
   - seeds (positions from each face, identity);
   - arcs (polyline, uv images);
   - DCEL vertices (uv, lift, identity);
   - `FragmentGeometry` vertices/ids/seed;
   - `canonical_cell_identity` and every identity/key function.

   **Report the chord sites by file:line**: they are the input to the
   edge-curve design.
6. **Contracts.** `loop/registry/contracts.toml`: for every pair of forms
   of the same entity, one entry. The relation is one of:
   - `identical` (same computation);
   - `bounded` (with the bound expression and its grade);
   - `derived` (with the function);
   - `not_comparable` (with a reason).

   `repscan --check` also fails when a pair lacks an entry, or an entry
   names a form that no longer exists. Write the contracts you can justify
   from the code. Where the code shows no reason the pair must agree, write
   `not_comparable` with `reason = "UNDECIDED: …"`. **Do not invent
   bounds.** The orchestrator adjudicates the UNDECIDED list.
7. **Opt-out ratchet.** `loop/registry/optouts.count` holds the number of
   `@rep(none, …)` tags. `repscan --check` fails if the actual count
   exceeds the file.
8. **Generated artifact.** `repscan --emit loop/registry/registry.json`
   writes the full registry (entities × forms × sites × contracts),
   deterministic. The test asserts that the committed `registry.json`
   equals a fresh emit (staleness = test failure).

## Callers (traced 2026-11-02 at b0e30c98)

- **Link:** completes no new link. It makes R2-contact through R6-assemble
  individually observable (one `stage(Stage::Rk, …)` each).
- **Production chain:** `python.rs:225` → `realize::realize_tree`
  (`truck123d/src/realize/mod.rs:93`) → `realize_csg` (`mod.rs:299`) →
  `realize_csg_uncached` (`mod.rs:309`), which today wraps
  `realize_nary_from_contacts` in a single `stage(Stage::R2, …)`. The step-2
  split happens inside `realize_csg_uncached`, which is in this write set, so
  there is no island.
- `repscan` and `map_static.py` are harness tools. Their caller is the
  `rep1_map_and_registry.rs` test (in this write set), and `verify.py` once the
  orchestrator wires them in at merge.

## Formal model

- **Map soundness (static).** If every map link resolves and is called, and
  every `stage(Stage::Rk)` call is a link (G1 + step 1), then the map's
  link set equals the code's stage set: the map cannot describe a pipeline
  the code does not contain, or the reverse.
- **Map soundness (dynamic).** The trace is an observation of the stages
  that ran on a real row. The prefix property makes "the row reached stage
  k" a computed fact, not a STATE sentence.
- **Registry completeness (relative).** If every geometric item in the
  scanned files is tagged (the closure is computed from the types), then the
  registry's form set ⊇ the representations stored or returned in those
  files. Representations computed inline without a function boundary are
  not seen: say how many inline chord computations you found that are
  not in a function, and wrap each one in a tagged fn.
- **Hypotheses, bound to measurements:**
  - H1 (measured at L0: the g2 lines before and after) the step-2 split
    leaves the realized values byte-identical, and the stage label of the
    mono refusal becomes `R4`.
  - H2 (measured at L0: the `repscan` count on the base) the base has
    untagged geometric items (count them); after step 5, 0.
  - H3 (measured at L2: `repscan --check` on a deliberately broken copy)
    the four failure classes in step 4 and the ratchet each fail the check
    (known-answer controls, instrument rule I1).

## Observables

- **L0:** the g2 lines on the base; `repscan` on the base (the count of
  geometric items, all untagged); `check.py realize` levels.
- **L1:** `rep1_map_and_registry.rs`:
  - `every_stage_call_is_a_map_link_and_back`;
  - `the_mono_cut_trace_is_a_prefix_of_the_map`;
  - `registry_json_is_fresh`;
  - `repscan_controls_fail_as_expected` (H3: tagless field, bad tag,
    dangling `from`, address key, ratchet exceeded; each must make
    `--check` fail).
- **L2:** the g2 lines after (identical except `stage=R4`); `repscan
  --check` exit 0; the counts of forms per entity; the UNDECIDED contract
  list; the chord sites (file:line).

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| L1 green, g2 identical except stage=R4, 0 untagged | enforcement live | orchestrator wires `map_static.py` + `repscan --check` + the L1 test into verify (both paths) |
| the split changes a realized value | the composition differed from `realize_nary_from_contacts` | STOP; report the diff |
| an entity has a form with no possible contract | a representation nobody can relate | report it: candidate for deletion in the edge-curve design |
| more than ~10 chord sites | the chord is pervasive | report the list; it sizes the edge-curve design |
| all hypotheses hold, conclusion fails (checks green but a known-bad edit passes) | implementation bug (a hole in the lint) | report the edit and the failing invariant |
| a value outside every enumerated class | the map is incomplete | STOP; report |

## Anchors (verified 2026-11-01 at 55b9fa3b; count exact, `rg -c`)

| file | pattern | expect |
|---|---|---|
| `truck123d/src/realize/mod.rs` | `fn stage<O>\(` | 1 |
| same | `fn realize_csg_uncached\(` | 1 |
| `vendor/truck/truck-shapeops/src/boolean/nary.rs` | `pub fn realize_nary_from_contacts\(` | 1 |
| `vendor/truck/truck-epistemics/src/realize.rs` | `pub fn stage_run<` | 1 |
| `truck123d/tests/rz12_skeleton.rs` | `fn stages_match_the_realize_map_exactly\(` | 1 |

If a count differs, STOP: `ANCHOR_MISMATCH`.

## Done-when

L0–L2 recorded; the L1 tests pass; the g2 identity holds (except stage=R4);
`repscan --check` exits 0 on the tree and nonzero on each control; `cargo
check --locked --all-targets` passes; rustfmt clean; RESULT.json with the
chord sites, the UNDECIDED list and the outcome row; work committed.
