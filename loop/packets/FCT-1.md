# WORK PACKET FCT-1 — a boolean's facts describe its result, not its base operand (bbox, solid_count), with grades where they are bounds

Status: **READY** (FV-1 merged 77d6c3ab; runs in parallel with GM-4, write sets disjoint). Authored
2026-11-01; owner: "Yeah do it" to the recommendation "match OCC".

```yaml
id: FCT-1
class: design
crates: [truck123d]
needs: [FV-1]
links: [facts]
target_level: 3
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/bd_bridge/facts.rs
  - truck123d/tests/fct1_result_facts.rs
  - truck123d/tests/bc075_marshal.rs
budget: {turns: 60, ctx_tokens: 250000}
```

House rules: queue, `CARGO_BUILD_JOBS=2`, quick profile, `// H-3` on float
literal lines in tests (and no bare length literals in comments either:
GATE-2 reads them), rustfmt changed files, RESULT.json at the worktree root (not committed), commit
your work. **Never update a pinned expectation to pass**: list every test
whose expectation encodes the base-operand rule (below) for the
orchestrator, with old and new values and why.

## Step 0 — split the facts code out of `bd_bridge.rs` (owner-approved 2026-11-02)

`bd_bridge.rs` is over its G9 ratchet (limit 10307; 10621 after FV-1, whose
13 lines the owner landed as debt payable here). The ratchet rule is
"never raise it: shrink or split", so FIRST, before any behaviour change and
in its own commit:

- Move the facts walk into a new child module
  `truck123d/src/bd_bridge/facts.rs`, mounted inside `bd_bridge.rs` with
  `#[path = "bd_bridge/facts.rs"] mod facts;` (the existing pattern, see
  `telemetry.rs` / `spline_math.rs`, so every `#[path] mod bd_bridge;` test
  harness still resolves). Move `tree_facts` through `count_union_uncached`
  and the private helpers only they use (at 77d6c3ab, roughly
  `bd_bridge.rs:1759-2146`). Re-export what callers name
  (`pub use facts::tree_facts;` and anything else `cargo check` asks for)
  so no caller outside `bd_bridge.rs` changes.
- The move is **byte-for-byte behaviour-neutral**: no edits inside moved
  bodies except paths (`super::`). Measure: the facts of every row in
  `corpus/ttc/reference/` before and after step 0 are identical (this is
  also FCT-1's L0 table).
- All NEW FCT-1 code goes in `facts.rs`, not `bd_bridge.rs`.
- **Hard limits** (G9, checked by verify): `bd_bridge.rs` at your final
  commit ≤ **10307** lines; `facts.rs` ≤ 1500 lines. If either would be
  exceeded, move more self-contained code into `facts.rs` (still
  behaviour-neutral) and say what in RESULT.json.

## Why

`count_union_uncached` (bd_bridge.rs) measures a boolean row as its base
operand: "a routed boolean row's measured geometry is its base operand".
The row references that judge every row are OCC facts of the actual result
(`corpus/ttc/reference/*.json`):
- `solid_count` with tolerance **exact**;
- `bbox` with tolerance 1e-3 absolute (`bbox_abs`).

`f1/monocoque` is 2 solids. Under the base-operand rule, any row whose
tools extend beyond the base, or whose result has a solid count different
from the base's, fails its row check even with correct geometry. Measured
(FV-1): two disjoint unioned clusters report the first operand's box and
`solid_count = 1`; the truth is both boxes and 2.

## The rule — decided

For a boolean node with operands a, b (folds apply it left to right):

| mode | bbox | grade of bbox | solid_count |
|---|---|---|---|
| union | componentwise union of the operands' bboxes | **exact** (the bbox of A ∪ B is the union of the bboxes) | the number of connected components of the result, from the CT-202 interaction graph refined by the fold's certified overlap |
| difference | the base's bbox | **outer bound** (the true bbox ⊆ it) | from the realized result when the walk realized it; else **bound** [1, count(a)+…] with grade |
| intersection | the componentwise intersection of the bboxes (disjoint: a valid EMPTY result reported with the base box, never a refusal; amended 2026-11-02) | **outer bound** | as for difference |

- The facts record gains `bbox_grade` ∈ {`exact`, `outer_bound`} and
  `solid_count_grade` ∈ {`exact`, `lower_bound`, `bracket`}, the same
  pattern as `volume_bracket`. Never report a bound as exact.
- **solid_count for a union.** Hull-disjoint components are certified
  separate (Theorem 8B's graph). Within one component, operands whose fold
  certified a positive-volume overlap are connected. If the graph has an
  edge whose overlap was not certified (hulls overlap, solids may not), the
  count is a `lower_bound` (the true count >= the component count).
- A placement (BO-063) transforms the result's facts as it does now.
- Group and fillet nodes are unchanged.

## Callers (traced 2026-11-02 at b0e30c98)

- **Link:** `facts` (the row check's bbox and solid_count).
- **Production chain:** `realize::realize_tree`
  (`truck123d/src/realize/mod.rs:153`) → `bd_bridge::tree_facts`
  (`bd_bridge.rs:1764`) → `tree_facts_uncached` (`:1777`) → the counting walk
  → `count_union_uncached` (`:2081`). The boolean arm is at `:2108`/`:2117`,
  where today it reads only `boolean.a`. All of this is in `bd_bridge.rs`,
  which is in this write set, so there is no island. The facts memos
  (`facts_memo`, `count_memo`) are keyed by content, so the new fields are
  cached the same way the old ones are.

## Formal model

- **Lemma (union bbox).** bbox(A ∪ B) = bbox(A) ⊔ bbox(B), componentwise.
  *Proof:* each coordinate's min over A ∪ B is the min of the two mins;
  likewise for the max. ∎
- **Lemma (difference / intersection bound).** bbox(A − B) ⊆ bbox(A) and
  bbox(A ∩ B) ⊆ bbox(A) ⊓ bbox(B). Hence an outer bound, never exact
  without the realized result.
- **Hypotheses, bound to measurements:**
  - H1 (measured at L0: the FV-1 cases and every recorded row's facts vs
    its reference) today's rule disagrees with OCC on every union whose
    tool extends beyond its base;
  - H2 (measured at L2: the same rows after the fix) union rows then agree
    with the reference bbox within `bbox_abs`, and solid_count is exact
    wherever every graph edge's overlap was certified.

## Observables

- **L0:** for every row in `corpus/ttc/reference/`, the facts' bbox and
  solid_count vs the reference, before the change: a table of row, mode,
  reference, current value, and agree?. Plus the FV-1 two-cluster case.
- **L1 (tests in `fct1_result_facts.rs`):**
  - `disjoint_union_reports_both_boxes_and_two_solids`;
  - `nested_union_reports_the_outer_box_and_one_solid`;
  - `overlapping_union_is_one_solid`;
  - `difference_bbox_is_an_outer_bound_graded_as_such`;
  - `intersection_bbox_is_the_box_intersection_graded_as_a_bound`.
  The first must FAIL on the base.
- **L2:** the L0 table after the change.
- **L3:** every existing test whose expectation changes. Known candidates:
  `bc075_marshal.rs:184` ("a boolean row measures its base operand"); grep
  `solid_count` in `truck123d/tests` (28 files). Run them, and list each
  one that fails with old and new values. Do not edit them; the
  orchestrator takes each one to the owner.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| L1 passes, L2 improves agreement, the L3 list is the base-rule tests only | rule landed | orchestrator: owner approves the L3 expectation changes, then merge |
| a reference row disagrees after the fix | the result's geometry differs from OCC (a real defect), or the rule is wrong for that mode | report the row; do not tune |
| a union solid_count is a `lower_bound` on a reference row | an uncertified overlap in the graph | report the edge |
| all hypotheses hold, conclusion fails (L1 green but a union row still disagrees with its reference bbox) | implementation bug | report the failing invariant |
| a value outside every enumerated class | the map is incomplete | STOP; report |

## Anchors (verified 2026-11-01 at 1e1c8191-era integration; count exact, `rg -c`)

| file | pattern | expect |
|---|---|---|
| `truck123d/src/bd_bridge.rs` | `fn count_union_uncached\(` | 1 |
| same | `fn tree_facts_uncached\(` | 1 |
| same | `measured geometry is its base operand` | 2 |

If a count differs, STOP: `ANCHOR_MISMATCH`.

## Done-when

Step 0 is its own commit and behaviour-neutral (L0 table identical before and after it); `bd_bridge.rs` ≤ 10307 and `facts.rs` ≤ 1500 lines; L0–L3 recorded; L1 passes (the first failed on base first); `cargo check -p
truck123d --all-targets` passes; rustfmt clean; RESULT.json with the L3
list; work committed.
