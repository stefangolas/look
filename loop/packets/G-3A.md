# WORK PACKET G-3A — R4 by T3 propagation: one far seed per component, flip across arc 1-cells

You are implementing one item from a formal kernel specification. Everything you
need is in this document. Do not redesign it: every judgement below has been
made and measured by the orchestrator. If something you need is genuinely
missing, that is a SPEC_GAP: stop and report it in RESULT.json, do not research
it.

```yaml
id: G-3A
class: design
crates: [truck-shapeops, truck123d]
needs: [G-2D, GM-1]
links: [R4-classify]
target_level: 3
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/nclassify.rs
  - vendor/truck/truck-shapeops/src/boolean/float_cover.rs
  - vendor/truck/truck-shapeops/src/boolean/nary.rs
  - vendor/truck/truck-shapeops/src/boolean/nassemble.rs
  - vendor/truck/truck-shapeops/src/boolean/nsplit.rs
tests_required:
  - r4_propagates_one_far_seed_across_a_notch_cut
  - r4_flips_the_partner_bit_across_an_arc_cell
  - r4_refuses_an_inconsistent_cycle_naming_the_cell
  - r4_refuses_trace_cells_when_more_than_two_leaves
budget: {turns: 60, ctx_tokens: 250000}
```

**Your first action (before reading code):**
`git cherry-pick 6a22c52b..bce62784`. Those two commits are G-3's earlier work
(trace 1-cell tags on fragments, `FragmentGeometry::edge_sources()`, the
cross-operand arc weld in `nassemble.rs`, the trim-corner matching in
`float_cover.rs`). They are your base. The extra write-set entries exist only
so the cherry-picked files are in scope; **this packet edits only
`nclassify.rs`.** Do NOT cherry-pick `6c96e74d` (a stopped session's
diagnostics). If the cherry-pick conflicts, stop and report.

House rules: every cargo invocation goes through the queue (the `cargo` on PATH
IS the queue shim). Build with `CARGO_BUILD_JOBS=1` (16 GB host). Do NOT run
`cargo test -p truck123d --lib`. Never report a FloatDecided decision as
Certified. Float comparisons in tests: put `// H-3` on the SAME line as the
literal. rustfmt on `nclassify.rs` only. RESULT.json goes at the worktree root.
Commit your work.

## Problem (measured — do not re-diagnose)

R4 (`nary_classify`) tests each fragment's side by ray parity against the OTHER
leaf's triangle fan of loop VERTICES. On the real cut it refuses:
`fragments 3847 and 3853: adjacent fragments classify different sides across
authored 1-cell (1459, 4611686018427387913)`. The orchestrator measured why:
both are thin strips beside an intersection arc; their seeds are 1.34 and 1.79
from the cavity's fan, while the spline faces bulge up to 14.7 beyond their fan
(`loop/geomap/f1__monocoque/`, `bbox_vs_net_hull`). Every fragment next to an
arc is near the other leaf's surface by construction, so per-fragment
membership near the cut is the wrong method, not a bug to tune.

## The design — T3 (build spec §4), decided

**T3:** within one leaf's fragment graph, crossing an authored 1-cell keeps the
side signature; crossing a 1-cell on another leaf's boundary flips exactly that
leaf's bit. So one reliable seed per connected component determines every
signature. Implement exactly this in `nclassify.rs`:

1. **Graph.** For each owning leaf `i`, nodes = fragments with provenance leaf
   `i`; edges = undirected 1-cells `(owner, min(id), max(id))` used by exactly
   two fragments of leaf `i`, tagged by `edge_sources()`:
   `FaceBoundary` = authored (no flip), `Trace` = arc (flip). A 1-cell used by
   1 or >2 fragments is not an edge; count it (`unpaired_cells`).
2. **Partner leaf of a Trace edge.** If `leaves.len() == 2`, the partner of
   leaf `i` is `1 - i`. If `leaves.len() > 2` and any Trace edge exists, refuse
   typed: `seed_uncertified(.., "T3 propagation for n>2 needs the partner leaf on
   trace 1-cells (booked)")`. (n>2 without Trace edges proceeds normally.)
3. **Components.** Connected components of each leaf's graph (BFS over both edge
   kinds), in ascending fragment order (deterministic).
4. **Seed per (component, other leaf j) — certified, no point evaluation.**
   Let `B_j` = the union (componentwise min/max) of
   `leaves[j].boundary().face_bbox(k)` over all faces `k` of leaf `j` (a
   certified enclosure of every face image, RZ-66). For each fragment of the
   component in ascending order, take its OWN face's enclosure
   `E = leaves[i].boundary().face_bbox(provenance.face())`. Pick the FIRST
   fragment with `E` and `B_j` disjoint (strictly separated on at least one
   axis: `E.max[a] < B_j.min[a]` or `E.min[a] > B_j.max[a]`). Every point of
   that fragment is then outside `L_j`: its bit for `j` is `false`, grade
   **Certified**. If no fragment of the component qualifies, refuse
   `seed_uncertified(.., "no fragment of leaf <i> component <c> has a face
   enclosure disjoint from leaf <j>'s enclosure")`. **There is no fan or ray
   fallback** (the fan proxy is unsound near curved faces, spec §18.1). The own
   bit (`j == i`) is `true` (unchanged).
5. **Propagate.** BFS from the seed fragment. Across an authored edge copy
   `σ⁻`. Across a Trace edge copy `σ⁻` with the partner bit flipped. `σ⁺ =
   σ⁻ △ I(F)` (unchanged `xor_signature` with `incident_signature`).
6. **Cycle check (T3's checker).** When BFS reaches an already-labelled
   fragment, the label it would get must equal the existing one; otherwise
   refuse with the existing `parity(left, right, ..)` cause and the detail
   `"T3 cycle conflict across <authored|trace> 1-cell (<a>, <b>)"`.
7. **Certified cross-check.** After propagation, for every fragment whose own
   first seed is outside `leaf_bbox(j)`, its propagated bit for `j` must be
   `false`; a mismatch refuses with `parity(f, f, "propagated bit disagrees
   with a certified seed")`. (No fan tests in the cross-check.)
8. **Keep** the incident-indicator check and the returned `Signatures` type
   unchanged (R5 consumes it as is). **Delete** every `eprintln!` containing
   `G-2 debug` in this file. Leave `classify_census` compiling and unchanged in
   behaviour (GM-1 uses it; it is a measurement).
9. **One summary line** to stderr at the end of `nary_classify`, exactly:
   `G-3A R4: leaves=<n> components=<c> seeds_certified=<a> seeds_float=<b>
   authored_edges=<e> trace_edges=<t> unpaired_cells=<u> conflicts=0
   cross_checks=<k>`. No other output.

## Anchors — verified 2026-10-31 on `bce62784` (after your cherry-pick); count is exact

Locate with `rg`, never by line number. If a count differs, STOP and report
`ANCHOR_MISMATCH`.

| file | `rg` pattern | expect |
|---|---|---|
| `vendor/truck/truck-shapeops/src/boolean/nclassify.rs` | `pub fn nary_classify\(` | 1 |
| same | `fn adjacency_pairs\(` | 1 |
| same | `fn seed_signature\(` | 1 |
| same | `fn seed_candidates\(` | 1 |
| same | `G-2 debug` | 2 |
| same | `pub fn classify_census\(` | 1 |
| `vendor/truck/truck-shapeops/src/boolean/nary.rs` | `pub fn face_bbox\(&self, index: usize\)` | 1 |
| same | `pub fn edge_sources\(&self\)` | 1 |
| same | `pub\(crate\) fn eval_fragment_face\(` | 1 |

## Callers

Link R4-classify. Production caller: `realize_nary_from_contacts` in
`vendor/truck/truck-shapeops/src/boolean/nary.rs` (`rg "let signatures =
nary_classify\(&fragments, leaves\)\?"`, count 1), reached from
`truck123d::realize::realize_tree` via `realize_csg`. The caller is unchanged;
the signature of `nary_classify` is unchanged. The existing unit tests in
`nary.rs` that call `nary_classify` (tetra, box: `rg "nary_classify\(&fragments"`
in nary.rs) must keep passing.

## Formal model

- **Lemma (T3 propagation on the graded cover).** Assume
  (A1) each fragment F of leaf i is a connected open 2-cell of ∂L_i with
  F ∩ ∂L_j = ∅ for every j ≠ i (the cover is complete);
  (A2) every Trace 1-cell e of leaf i lies in ∂L_i ∩ ∂L_j for its partner j,
  and ∂L_i, ∂L_j are transversal along e's interior;
  (A3) the interior of every authored 1-cell (sub-edges included) is
  disjoint from ∂L_j, j ≠ i;
  (A4) L_j ⊂ B_j (B_j the union of certified face enclosures).
  Then for each j ≠ i the membership χ_j is constant on every fragment, equal
  across every authored 1-cell, flips across every Trace 1-cell with partner
  j, and is 0 on any fragment whose face enclosure is disjoint from B_j. So the
  propagated labels equal the true χ on every fragment reachable from a seed,
  and a cycle conflict implies some Ak is false in the data.
  *Proof.* L_j is a regular closed set bounded by a closed 2-manifold, so χ_j
  is locally constant on ℝ³ ∖ ∂L_j. (A1) puts each fragment in one component
  of ∂L_i ∖ ∂L_j: constant. (A3) puts a neighbourhood in ∂L_i of an authored
  1-cell's interior off ∂L_j: equal across it. (A2): at an interior point p
  of e, a small ball is split by the smooth surface ∂L_j into a part of
  int L_j and a part of the exterior; ∂L_i crosses ∂L_j transversally at p,
  so the two sides of e in ∂L_i lie in opposite parts: flip. (A4): a point
  outside B_j is outside L_j. Labels propagate along paths in the fragment
  graph, so they agree with χ on the seed's component; any cycle of true
  labels has an even number of j-flips, hence a conflict falsifies an Ak. ∎
- **Grades.** A4 is Certified (RZ-66 enclosures), so seed bits are
  Certified. A1 rests on G-2D's completeness (float roots, a sampled
  loop-free test) and A2 on the sampled contact angle (min 80.0 deg, geomap
  arcs): both FloatDecided. **Every propagated bit is therefore
  FloatDecided**, whatever the seed's grade; report it so. A conflict-free
  run is evidence for A1–A3, not a certificate of them.
- **Invariants:** I1 adjacent fragments of one leaf across an authored 1-cell
  have equal `σ⁻`; I2 across a Trace 1-cell they differ in exactly the partner
  bit; I3 `σ⁺ = σ⁻ △ I(F)`; I4 every propagated bit agrees with every certified
  (outside-bbox) seed.
- **Hypotheses, bound to the geometry map** (`loop/geomap/f1__monocoque/`):
  - H1 (geomap leaves) each leaf's boundary is closed and connected (Euler 2):
    expect 1 component per leaf.
  - H2 (geomap adjacency) authored-edge adjacency is consistent (7054 pairs, 0
    disagreements at GM-1) and arc 1-cells are tagged Trace by the cherry-picked
    code: expect `trace_edges > 0`, `conflicts = 0`.
  - H3 (geomap; measured by the orchestrator 2026-10-31 from the fixtures'
    point sets, which include the control nets) the skin spans x [-1980, 700],
    z [104, 699.03]; the cavity spans x [-1484, -500], z [299.31, 777.21]. So
    skin faces beyond the cavity in x, and cavity faces above z = 699.03 (the
    cavity opens through the skin's top), are expected to have enclosures
    disjoint from the other leaf's: both seeds Certified. If not, the refusal
    in step 4 fires and is reported (outcome table).
  - H4 (geomap seeds) the cut is transversal and two-leaf (n = 2): the n>2 rule
    does not fire on this row.

## Observables

- **L0** before your change, after the cherry-pick: the g2 test's L6 line
  (expect the 3847/3853 refusal).
- **L1** the `G-3A R4:` summary line on the real cut.
- **L2** the g2 test's `G-2 L6 realize_tree:` line verbatim after your change:
  R4 passes and R5/R6's verdict appears (R6 may refuse; do NOT fix R6 — it is
  G-3B's input).
- **L3** the 4 unit tests, plus the existing nary.rs classify tests.

Run the real cut with
`CARGO_BUILD_JOBS=1 cargo test --profile quick -p truck123d --test g2_mono_cut_graded_cover -- --nocapture 2>&1 | grep -E "G-3A R4|G-2 L6"`
— grep it; never paste the whole output into your context.

## Tests required (in `nclassify.rs`'s test module)

- `r4_propagates_one_far_seed_across_a_notch_cut`: two leaves, a box and a
  smaller box crossing one of its faces (build them with the same helpers the
  existing nary.rs box tests use); every fragment's `σ⁻` equals the brute-force
  membership of a point well inside that fragment.
- `r4_flips_the_partner_bit_across_an_arc_cell`: two fragments of leaf 0 sharing
  a Trace 1-cell get `σ⁻` differing exactly in bit 1.
- `r4_refuses_an_inconsistent_cycle_naming_the_cell`: a hand-built fragment
  cycle with one deliberately wrong Trace tag refuses `ClassificationParity`
  with "T3 cycle conflict" in the detail.
- `r4_refuses_trace_cells_when_more_than_two_leaves`: three leaves with a Trace
  edge refuse with the n>2 detail.

If building a fragment fixture by hand needs a constructor that is
`pub(crate)`, use it from the test module (same crate). If it is private to
another module, that is a SPEC_GAP: report it, do not widen visibility.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| L1 conflicts 0, L2 shows R4 passed and an R5/R6 verdict | **R4 passes on the real cut (row R4 -> R5/R6)** | G-3B from R6's verdict |
| L1 a T3 cycle conflict across an authored cell | the cell tags or the fragment loops are wrong (an R3 defect) | report the cell; G-3B item |
| L1 a cycle conflict across a trace cell | an arc is mis-tagged or a fragment straddles an arc | report; G-3B item |
| cross-check mismatch | propagation contradicts a certified seed: topology error | STOP; report the fragment |
| step 4 refuses for a component (no disjoint face enclosure) | H3 false for that component | report the component's tightest axis gap; orchestrator designs the seed (no fan fallback) |
| all hypotheses hold, conclusion fails | implementation bug | report the failing invariant |
| a value outside every enumerated class | the map is incomplete | STOP; report |

## Stop conditions

`ANCHOR_MISMATCH`, cherry-pick conflict, SPEC_GAP, or the budget: stop and
write RESULT.json with what you have.

## Done-when

- The 4 tests and the existing `cargo test --profile quick -p truck-shapeops
  --lib boolean` pass; `cargo check -p truck-shapeops -p truck123d
  --all-targets` passes; rustfmt clean on `nclassify.rs`.
- RESULT.json at the worktree root: L0, L1, L2 verbatim, the outcome-table row,
  which seed grade each leaf got. Committed. Only `nclassify.rs` changed beyond
  the cherry-picked commits.
