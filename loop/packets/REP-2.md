# WORK PACKET REP-2 — data-flow representation rules: cross-derivation equality, recovered identities, information loss, claim strengthening

Status: **REWORK** (orchestrator review of 318da5fc, 2026-11-04; see "Review 1" at the end). Was: **READY** (REP-1 merged 7a824651, 2026-11-04; it supplies the `@rep`
tags, `contracts.toml` and `tools/repscan`).

**Wall-clock budget: <= 2 h of compute, a hard stop** (the orchestrator stops
the worker at the budget). `repscan` is a source scanner: run it and the
`rep2_dataflow_rules` test only, never the full suite. If a step would exceed
the budget, stop and report it. Authored 2026-11-02; owner approved the lint plan
("yeah sounds good keep it moving"). Plan of record:
`loop/LINT_PLAN.md`.

```yaml
id: REP-2
class: design
crates: [truck-shapeops, truck123d]
needs: [REP-1]
links: [R2-contact, R3-split, R4-classify, R6-assemble]
target_level: 3
write_allow:
  - tools/repscan/**
  - loop/registry/**
  - truck123d/tests/rep2_dataflow_rules.rs
budget: {turns: 90, ctx_tokens: 320000}
```

House rules: every cargo invocation goes through the queue;
`CARGO_BUILD_JOBS=2`; run every test with `--profile quick`; `// H-3` on float-literal lines in
tests (same line, not the line above); rustfmt changed files; RESULT.json at
the worktree root, **not committed**; commit your work. **No production
code changes**: REP-2 adds rules to `repscan` and their tests. It does not fix
the sites it finds (the hardening packet and EC-1 do). `loop/verify.py`,
`loop/assembly/**` and `loop/ORCHESTRATOR.md` are orchestrator-owned: do not
edit them.

## Why (one line per rule, from the documented failures)

The most expensive failure class in this program (about 7 packets on the
monocoque R3/R4 line: G-3B, G-3C, G-3C2, G-8, GM-3, GM-3B, the current R4
conflict) is **one entity derived twice and then compared as if it were one
value**. Line-level lints cannot see it; the registry can, once forms are
tagged. The other rules each target a documented incident.

## Decisions already made (do not relitigate)

- All rules run in **audit mode with a ratchet**, like REP-1's step 7:
  - the count at L0 is written to `loop/registry/<rule>.count`;
  - `repscan --check` fails only when a count exceeds its file;
  - a site passes with a same-line `// @rep-ok(<rule>, "<reason>")`, and
    those tags are counted in the same file.
- **Intra-procedural only.** Propagate tags through `let` bindings, field
  access, method returns of tagged `fn`s, and tuple destructuring, within one
  function body. Do not attempt cross-function data flow. Where a rule needs
  it, say so in RESULT.json.
- **No regex parsing of Rust**: `syn` with the `full` and `visit` features,
  as in REP-1.
- **Each rule must fail on its historical bug before it may gate** (the
  regression corpus, step 7). A rule that cannot reproduce its incident is
  reported, not shipped as a gate.
- **Domain vocabulary lives in a profile, not in the rules (owner question
  2026-11-03: could this become a general linter, e.g. for numerical
  solvers?).** Read everything kernel-specific from
  `loop/registry/profile.toml`: entity names, "geometric" type patterns,
  certified-sink names (`P2Grade::Certified`, `certified_*`), tolerance-name
  patterns (`*_TOL`, `tau_in`), identity-name patterns, and the
  boolean-pipeline file globs. The rules themselves name no kernel type. A
  test runs one rule on a fixture with a second, toy profile (a two-entity
  'grid / boundary' vocabulary) to prove the separation is real. Do NOT
  package the tool as a plugin: that waits for a real second user.
- Scope: the files REP-1 scans, plus
  `vendor/truck/truck-shapeops/src/boolean/float_trace.rs` if REP-1 did not
  include it.

## Rules

**R2-a cross-derivation equality (gate).** Flag every comparison or matching
operation whose two operands carry `@rep` forms of the **same entity** from
**different producers**, when `contracts.toml` has no `identical` or
`bounded` entry for that pair. Matching operations:
- `==` / `!=`;
- `to_bits()` comparisons, `bits3(..)` keys used in a map lookup;
- a distance compared with a tolerance (`<=` / `<` against a `*_TOL`,
  `tau_in` or `tol` name);
- `BTreeMap`/`HashMap` `get`/`entry` keyed by a coordinate form.

Expected hits at minimum (verify each and report its file:line):
- `canonical_cell_identity`;
- `canonical_vertices` / `find_dcel_vertex`;
- `cell_vertex_key`;
- `seed_identities` (the model-distance gate);
- `nassemble::same_point`;
- `remap_float_cell`'s `endpoints_on_boundary` lookup;
- **`face_arrangement::canonical_points` / `close_points` / `vertex_index`**:
  the per-arc uv images of ONE seed merged by a fixed 1e-12 uv tolerance.
  This is the **measured monocoque slit mechanism** (audit
  `loop/audits/2026-11-03_slit_evidence.md` §9: seed 4/6 split into two
  DCEL vertices at a uv gap of 1.08e-12).

**R2-b recovered-identity census (ratchet; the EC-1 metric).** Count every
function whose return type is (or contains) an identity- or index-tagged form
and whose body derives it from a coordinate:
- a map keyed by `to_bits`;
- a nearest-search loop (min over distances);
- a tolerance match.

Write the list to `loop/registry/recovered_identities.json` (file:line,
function, entity, mechanism). This count is what EC-1 drives to 0 for seeds
and edges.

**R2-c information-loss boundaries (gate).**
- a `BTreeSet` / `HashSet` whose element type is an incidence, edge, role or
  identity form (a multiset must stay a multiset);
- `dedup_by` / `dedup_by_key` comparing fewer fields than the element has
  (`edge_face_roots`: deduplication by τ only);
- `& 0x…` masking or `as uN` narrowing applied to an identity form;
- `try_from(..).unwrap_or(..)` / `.unwrap_or(T::MAX)` on an id or index.

**R2-d strengthening sites (gate).** A function that constructs
`P2Grade::Certified`, calls a `certified_*` constructor, or builds a
`Certified` variant, **and** whose body also contains any of:
- a tolerance comparison;
- a nearest search;
- `clamp`;
- a snap (an assignment of a literal bound to a coordinate);
- `unwrap_or*`;
- a fallback `match` arm returning its input.

The grade must come from a checker, so the site is flagged.

**R2-e first-wins canonicalization (gate).** `entry(..).or_insert*`, `dedup`
or an index-ordered tie-break **inside a function that produces identities**,
with no comparison of the existing value against the new one.

**R2-f unchecked transformation (warn only, never gates).** An assignment from
`clamp`, a snap, `round` or a projection to a variable that holds a solved
quantity (a root, uv or model point), with no later re-evaluation of a
residual (`surface_point`, `distance`, `ders`) in the same function.

**R2-g reasonless allow (ratchet).** `#[allow(..)]` without `reason = ".."` in
the scanned files.

**Boolean-pipeline census: tag-free rules over the whole boolean pipeline
(added 2026-11-02; scope set by the owner: "Boolean is way more important
than anything else also half the codebase isnt stuff that we wrote").**

REP-1's tag scope is about 23k lines. The boolean pipeline we wrote is about
156k lines:
- `vendor/truck/truck-shapeops/src/boolean/**`: all 26 files, about 56k
  lines; none existed at the upstream import da72cd53;
- `truck123d/src/{realize,csg,observe,oracle,atlas}/**`,
  `truck123d/src/bd_bridge.rs` and `truck123d/src/bd_bridge/**`: about
  98k lines. FV-1's address key lived in `oracle/membership.rs` and its
  grade inflation in `bd_bridge.rs`;
- `vendor/truck/truck-epistemics/src/**` (grades and stages, about 2.6k).

**Excluded:**
- upstream truck crates (geometry, topology, base, modeling, polymesh,
  geotrait, derivers, assembly, stepio, meshalgo);
- non-boolean code (the `look` renderer, truck-certified/evidence, the
  Python bindings);
- tests, examples and benches.

R2-a and the exact form of R2-b need `@rep` tags, so they stay tag-scoped.
Every other rule gets a **tag-free variant** run over the boolean pipeline:
- **address keys** (REP-1's rule);
- **semantic defaults:** `unwrap_or*` whose argument is an enum variant or a
  `bool` literal (noisier without types: a census, not a gate, until the
  controls pass);
- **silent loss:** a `let … else { continue | return }` or an insert-only-on-hit
  whose lookup is keyed by `to_bits`, or whose callee name matches
  `find_*|nearest*|lookup*|*_index`;
- **defaulted trait methods** returning an empty collection or `None`;
- **literal verdicts** (REP-1 4b);
- **R2-b proxy:** `to_bits` in a map-key position, or a nearest-search loop
  returning an index or id;
- **R2-c by type name:** a `BTreeSet` / `HashSet` whose element type name
  contains `Role|Edge|Incidence|Id|Key|Segment`; `dedup_by` on fewer fields;
  masking of a value whose name contains `id|identity|key`;
- **R2-e** in functions whose return type name contains `Id|Identity|Key`;
- **R2-g** reasonless `#[allow]`.

Output `loop/registry/boolean_census.json`: per file, per rule, the count and
the file:line list, deterministic. Each file gets its own ratchet in
`loop/registry/boolean/<file-slug>.<rule>.count`, so only increases fail; no
existing site blocks anything. The regression corpus applies to the tag-free
variants too: `roles_set.rs` must trip R2-c by type name, and an
address-keyed cache fixture must trip the address rule. Report the census
totals and the 10 densest files per rule: they set the order in which the tag
scope expands (all within the boolean pipeline). Expected first:
`oracle/membership.rs`, `bd_bridge.rs` + `bd_bridge/facts.rs`, then the
`boolean/` files outside REP-1's scope (`contact.rs`, `nsplit.rs`,
`select.rs`, `nassemble.rs`, `checks.rs`, the arrangement/carrier files).

**Clippy baseline (step 6).**
- Measure at L0 whether `clippy::correctness` and `clippy::suspicious` are
  clean on `-p truck-shapeops -p truck123d`.
- If they are, record the command for the orchestrator to wire into verify.
- If they are not, list the findings. Do **not** edit production code to
  clean them.

## Steps

0. **Sharpen the form names first (added 2026-11-03 from REP-1's result).**
   REP-1 tagged all 549 geometric items, but many forms got generic names:
   `stored` / `value` appear on Arc, Contact, F, Fragment, Leaf, Other and
   Seed. R2-a can only tell representations apart if their forms differ.
   - Rename every `stored` / `value` form to the specific representation it
     is (e.g. `Seed.uv_per_arc` vs `Seed.uv_on_partner_face`,
     `Arc.end_uv_partner`, `F.fan_proxy`), in `tags.toml` and the inline
     tags.
   - A form may stay generic only with an `@rep-ok(generic_form, "<why>")`
     on the item.
   - Re-emit `registry.json`; the 46 UNDECIDED contracts are re-keyed to
     the new names (still UNDECIDED; the orchestrator adjudicates).
   - Count generic forms before/after, and report it.
1. Read REP-1's `tools/repscan`, `contracts.toml` and `registry.json`. Extend
   the scanner with an intra-procedural tag environment (local → form).
2. Implement R2-a to R2-g as above, each a separate `--rule` you can run alone
   (`repscan --check --rule R2-a`).
3. L0: run every rule on the tree at your base, and write the counts and the
   lists (file:line, function, the two forms or the mechanism).
4. Write the counts as ratchet files; `repscan --check` passes on the tree.
5. Emit `loop/registry/dataflow.json`: all findings, deterministic order. The
   test asserts the committed file equals a fresh emit.
6. Clippy baseline measurement (above).
7. **Regression corpus** in `tools/repscan/fixtures/` (each a minimal `.rs`,
   not compiled into any crate). Each must make its rule fail:

   | fixture | rule | historical incident |
   |---|---|---|
   | `roles_set.rs` | R2-c | WAVE-4A `ConstraintRoles::roles` set (126 faces) |
   | `tau_only_dedup.rs` | R2-c | `edge_face_roots` `dedup_by` on τ |
   | `two_face_bits_match.rs` | R2-a | `canonical_cell_identity` bits match across derivations |
   | `uv_search_identity.rs` | R2-a + R2-b | `canonical_vertices` / `find_dcel_vertex` |
   | `fallback_certified.rs` | R2-d | FV-1 coarse bracket graded `Certified` |
   | `rebuild_fallback_certified.rs` | R2-d | `remap_float_cell` → `certified_with_cell` / `cell.clone()` |
   | `or_insert_identity.rs` | R2-e | `canonical_vertices` `or_insert` |
   | `mask_identity.rs` | R2-c | `local_vertex_identity(.., 0x0f_ffff & position)` |
   | `clamp_no_recheck.rs` | R2-f (warn) | `edge_face_roots` τ clamp |
   | `uv_tol_split_vertex.rs` | R2-a + R2-b | `build_dcel` `canonical_points`: two per-arc uv images of one seed identity compared by `POINT_TOL` (the monocoque slit) |

   Each must also **stay quiet** on two known-good controls:
   - `checked_weld.rs`: `nary_assemble`'s weld, a coordinate check before
     sharing an identity;
   - `ignored_face_ref.rs`: `corrected_loop_uv`'s `FaceRef::new(0, face)`,
     whose leaf `face_trim` never reads.

## Callers (traced 2026-11-02 at e72543d5)

- **Link:** none completed. REP-2 is a harness rule set over
  R2-contact..R6-assemble source; it changes no production code.
- **Production caller:** none, by design. `repscan` is called by
  `truck123d/tests/rep2_dataflow_rules.rs` (in this write set) and by
  `loop/verify.py` once the orchestrator wires it in at merge. The scanned
  sites it reports include `float_cover.rs:1777` (`find_dcel_vertex`),
  `float_cover.rs:2307` (`canonical_cell_identity`), `nassemble.rs:265`
  (`same_point`) and `float_trace.rs:297` (`edge_face_roots`).

## Formal model

- **Rule soundness (relative).** For R2-a: if every compared operand in a
  scanned function body has its form known through the tag environment, then
  every cross-producer comparison of one entity without a contract is
  reported. The miss set is exactly the comparisons whose operands' forms the
  intra-procedural environment cannot resolve. **Count those
  (`unresolved_operands`) and report them.** A rule that resolves too little
  is weak, and the number says how weak.
- **Ratchet monotonicity.** Each `.count` file can only decrease once
  committed: verify (orchestrator) refuses an increase.
- **Hypotheses, bound to measurements:**
  - H1 (measured at L2: the fixtures) each rule fails on its historical bug
    and passes both controls;
  - H2 (measured at L0) R2-a finds at least the six expected sites listed
    under the rule;
  - H3 (measured at L0) R2-b's list contains every coordinate→identity site
    GM-4's identity audit exercises (cross-check against
    `loop/geomap/f1__monocoque/gm4_dump.json.gz`'s `identity_audit`, if
    GM-4 has landed);
  - H4 (measured at L0) `unresolved_operands` ≤ 20% of the comparisons
    R2-a inspects.

## Observables

- **L0:**
  - per-rule counts and lists on the base;
  - `unresolved_operands`;
  - the clippy baseline result.
- **L1 (tests in `rep2_dataflow_rules.rs`):**
  - `every_fixture_fails_its_rule`;
  - `controls_stay_quiet`;
  - `dataflow_json_is_fresh`;
  - `ratchets_hold_on_the_tree`;
  - `boolean_census_is_fresh`.
- **L0 also:** the boolean census totals per file and rule, plus the 10
  densest files per rule.
- **L2:** the fixture table filled with pass/fail per rule; the R2-b list;
  the H3 cross-check.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| all fixtures fail their rules, controls quiet, H2 holds | rules live | orchestrator wires `repscan --check` (all REP-2 rules) into verify; R2-b becomes EC-1's metric |
| a fixture does not fail its rule | the rule cannot see its own incident | do not gate that rule; report what the tag environment missed |
| a control trips a rule | false positive on known-good code | narrow the rule; report the pattern |
| H4 fails (unresolved > 20%) | intra-procedural tags are too weak here | report which constructs lose the tag; candidate for a Flowistry-backed diagnostic (not a gate) |
| R2-a finds a cross-derivation site NOT in the expected list | a new instance of the slit class | report it by file:line; it joins EC-1's scope |
| all hypotheses hold, conclusion fails (rules pass the corpus but a known-bad edit to a scanned file passes `--check`) | implementation bug (a hole in a rule) | report the edit and the rule |
| a tag-free rule has >10x the hits of its tag-scoped form on the same files | the name/syntax proxy is too loose | keep it census-only (no gate); report the noisiest pattern |
| a value outside every enumerated class | the map is incomplete | STOP; report |

## Anchors (verified 2026-11-02 at e72543d5; count exact, `rg -c`)

| file | pattern | expect |
|---|---|---|
| `vendor/truck/truck-shapeops/src/boolean/float_cover.rs` | `fn find_dcel_vertex\(` | 1 |
| same | `fn canonical_cell_identity\(` | 1 |
| same | `fn remap_float_cell\(` | 1 |
| `vendor/truck/truck-shapeops/src/boolean/nassemble.rs` | `fn same_point\(` | 1 |
| `vendor/truck/truck-shapeops/src/boolean/float_trace.rs` | `pub fn edge_face_roots<` | 1 |
| `vendor/truck/truck-shapeops/src/boolean/nclassify.rs` | `fn fragment_graph\(` | 1 |

If a count differs, STOP: `ANCHOR_MISMATCH`.

## External audit findings (added 2026-11-03)

An external auditor, given about 500 lines of sample code, found many bad
representations. If the owner supplies that list
(`loop/audits/external_findings.md`), each finding becomes a fixture: either
a rule must flag it, or RESULT.json says why no syntactic rule can (then it
goes to EC-1's type work).

## Done-when

L0–L2 recorded; the L1 tests pass; every fixture fails its rule and both
controls stay quiet (or the outcome table row for an exception is filled);
`repscan --check` exits 0 on the tree; ratchet files committed;
`dataflow.json` fresh; `cargo check --locked --all-targets` passes; rustfmt
clean; RESULT.json with the per-rule lists, `unresolved_operands`, the
clippy baseline and the outcome row; work committed.

## Review 1 (orchestrator, 2026-11-04, work commit 318da5fc)

**Verdict: REWORK. Not merged.** Measured with the worker's own
`repscan.exe` and a copy of `profile.toml` that has the `[[r2a_anchor]]`
entries removed:

| scan | R2-a with anchors | without anchors |
|---|---|---|
| `face_arrangement.rs` | 3 (`canonical_points`, `vertex_index`, `close_points`) | **0** |
| `float_cover.rs` | 53 (incl. `find_dcel_vertex`) | 47 (`find_dcel_vertex` gone) |
| `nassemble.rs` | 9 | 9 |
| fixture `uv_tol_split_vertex.rs` | 1 (`canonical_points`) | **0** |

The anchor list names the expected functions, and an anchor "always
contributes an R2-a finding" with synthetic forms `V.anchor,V.anchor`. So:
- **H2 is circular.** The slit sites (`canonical_points` :2259, `close_points`
  :2482) are found by name, not by data flow.
- **H1 is circular for the slit fixture.** It passes only because the fixture
  function is called `canonical_points`.
- The ~53 bits-key and tolerance hits elsewhere are real structural matches;
  only their precision is still unknown.

Rework (the same packet, a fresh worker, a 1 h hard budget):
1. Delete `[[r2a_anchor]]` and the anchor code path. A rule may not take
   function names as input. The data-flow rule must find the sites.
2. Rename the fixture's functions so they don't contain any kernel name
   (e.g. `merge_pts`), and keep its shape: two per-arc uv images of one seed,
   compared against a `*_TOL`. Every fixture must still fail after the rename.
3. If `canonical_points`/`close_points` then go quiet, find out why. Most
   likely the uv operands come from an untagged producer, or from a local
   variable the environment cannot name. Fix this by adding `@rep` tags or
   by extending the environment. Report the before/after `unresolved_operands`.
   The current 0 of 223 is suspect, because the anchors hid exactly these
   misses.
4. Restore the REP-1 obligation that the worker dropped: contract
   completeness over the pairs that R2-a actually inspects. Every inspected
   cross-producer pair either has a contract or is reported. Do not narrow
   this to "representative pairs".
5. Pre-registered: if, after steps 1–3, the slit sites are still not found,
   that result stands (R2-a cannot see the slit). Report it; do not add
   names back.
