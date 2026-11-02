# WORK PACKET GM-4 — the cover dump (export once, measure by script) + M1 slit discriminator, M3 label oracle, M5 weld conditions

Status: **READY** (FV-1 merged 77d6c3ab). Authored
2026-11-01; owner approved M1+M3+M5 ("yeha") and asked for shorter
measurement cycles. Base: integration/kernel-bg after FV-1.

**Measurement only.** Production behaviour must not change: every `G-2 `,
`G-3C cover:`, `G-3C2 `, `G-3B R3:` and `G-8 ` line of the g2 real-cut test
must be byte-identical before and after your change.

## AMENDMENT 1 (2026-11-02, orchestrator) — do this, then stop

Your work (a00eea90) passed everything verify reached, but was rejected on
two packet-side points. The `loop/geomap/gm4/` scope is fixed in this packet
(it now reads `gm4/**`; no action from you). Do exactly these, nothing else:

1. **G9 file ratchet.** `vendor/truck/truck-shapeops/src/boolean/nclassify.rs`
   was already over its 1500-line cap at base (1882 lines). Your +236 lines
   are charged; the rule is to shrink or split, never grow.
   - Move every item you ADDED to `nclassify.rs` into `geomap.rs`.
   - In `nclassify.rs`, the only change allowed is visibility: `fn name(` →
     `pub(crate) fn name(` (or `pub(super)`) on the existing private items
     your accessor needs, plus any field visibility. No new lines.
   - `nclassify.rs` must end at **≤ 1882 lines**; check with `wc -l`.
   - `nary_classify` itself must not change.
2. **Do not commit the 43 MB dump.**
   - Write it to `loop/geomap/cache/f1__monocoque/gm4_dump.json.gz`
     instead. The directory is git-ignored; create it from the test.
   - Point every script's default input there (`loop/geomap/gm4/common.py`).
   - Remove `loop/geomap/f1__monocoque/gm4_dump.json.gz` from your commit's
     history: you have one commit on top of base, so
     `git rm --cached <path>` and then `git commit --amend --no-edit`, plus a
     new commit for steps 1–2 if you prefer. The file must not appear in
     `git log -p --stat e72543d5..HEAD`.
   - Keep committing `loop/geomap/f1__monocoque/gm4.json`.
3. **Re-check only:**
   - `cargo check -p truck-shapeops -p truck123d --all-targets`;
   - the dump test once: the dump's sha256 must equal your previous dump's,
     because the move is behaviour-neutral;
   - every script's `--selftest`;
   - the g2 lines unchanged.

   Then update RESULT.json (add `amendment_1` with the line counts and the
   sha256 match) and commit.

```yaml
id: GM-4
class: measurement
crates: [truck-shapeops, truck123d]
needs: [FV-1]
links: [R2-contact, R3-split, R4-classify, R6-assemble]
target_level: 3
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/geomap.rs
  - vendor/truck/truck-shapeops/src/boolean/float_cover.rs
  - vendor/truck/truck-shapeops/src/boolean/nclassify.rs
  - truck123d/src/realize/mod.rs
  - truck123d/tests/gm4_cover_dump.rs
  - loop/geomap/gm4/**
  - loop/geomap/f1__monocoque/gm4_dump.json.gz
  - loop/geomap/f1__monocoque/gm4.json
budget: {turns: 80, ctx_tokens: 300000}
```

House rules: every cargo invocation goes through the queue. Build with
`CARGO_BUILD_JOBS=2`. In `float_cover.rs`, `nclassify.rs` and `realize/mod.rs` you may ONLY
add read-only accessors next to the production ones. Do NOT run the whole
truck123d suite. FloatDecided values are never reported as certified.
`// H-3` goes on the same line as any float literal in a test. rustfmt
changed files only. RESULT.json at the worktree root, **not committed**.
Commit your work.

## Why this shape (owner: "do we really need these super long build times for each measurement")

GM-3 and GM-3B each wrote ~1,000 lines of Rust measurement code inside the
kernel crates, so every new question cost a kernel rebuild and a merge.
This packet builds ONE exporter. After it lands, a measurement is a Python
script over the dump (seconds, no build), and a re-measure after a fix is
one ~10 s test run that rewrites the dump. **Put the analysis in Python,
not Rust**, except for quantities that need the kernel's geometry: surface
evaluation and point-in-solid against the leaves. Those go into the dump.

## Part A — the dump (Rust)

`pub fn gm4_cover_dump(leaves, raw_leaves) -> Result<String, String>` in
`geomap.rs`, reusing GM-3/GM-3B's code (`slit_census`, `r4_conflict_site`,
`point_in_solid`, `parse_stl`, the face charts and side images), plus a
`realize::gm4_cover_dump(tree)` wrapper next to `gm3b_measure`. The test
`gm4_cover_dump.rs` runs it on the real mono cut and writes
`loop/geomap/f1__monocoque/gm4_dump.json.gz`. The output must be
deterministic: byte-identical over 2 fresh processes. Schema
(`"schema": "gm4/1"`; ids are the production ids; points are `[x,y,z]`):

- `leaves[]`: `{leaf, name}`.
- `faces[]`:
  - `{leaf, face, kind}`, where kind is `band`, `cap`, `line` or `other`;
  - `surface: {degrees, closed_u, closed_v}`;
  - `loop` (vertex ids), `loop_uv`, `d4` (chart relation);
  - `edges[]`: for each loop side,
    `{v0, v1, curve: "spline_span"|"line"|..., partner_face, chord_sagitta}`.
    `chord_sagitta` is the max distance, over 33 samples, between the side
    evaluated on this face's surface and the straight chord.
- `shared_edges[]`:
  `{leaf, v0, v1, faces:[f,g], side_gap_surface_to_surface}`, from
  `g8_shared_edge_side_gap_census` (call it here, NOT in `check_leaf`).
- `seeds[]`, one per seed (arc endpoint on an authored edge):
  - `{id, leaf, edge:[v0,v1], faces:[f,g]}`;
  - `on_face_f` and `on_face_g`: `{uv, model_from_surface, identity}`, i.e.
    the identity the float cover assigns to this seed when lifting face f,
    and the same for g;
  - `model_on_chord` (the nearest chord point), `chord_distance`,
    `dist_to_nearest_vertex`;
  - `degree` (from the G-2 trace), `arcs` (arc ids ending here),
    `partner_leaf_face`.
- `arcs[]`:
  `{id, leaf, face, partner:{leaf, face}, end_seeds:[s0,s1], segments, length, slit: bool}`.
- `dcel[]`, per crossed face:
  - `vertices[]`: `{id, uv, model, identity, degree, degree_arc_only}`;
  - `edges[]`: `{from, to, kind: "arc"|"boundary"|"authored", left_cell, right_cell}`.
- `fragments[]`:
  - `{id, leaf, face, area_model, area_uv, sample, inradius}`;
  - `labels`: `{propagated: [..] | null, conflict: bool, pip_axes: [3 x bool|null], occ_stl: bool|null}`.
    `propagated` gives the labels R4 assigned before refusing (both
    candidates where the two paths disagree); `pip_axes` the 3-axis ray
    parity vs the OTHER leaf (`point_in_solid`); `occ_stl` the sample point's
    containment in `loop/references/f1_monocoque_cut_occ.stl` (with its
    tolerance), or null when the sample lies within 1e-3 of the STL.
- `r4`: the conflict site (`r4_conflict_site`) verbatim.
- **Atlas §10e coverage (added 2026-11-01).** The dump must hold every L0–L4
  representation listed in `loop/POSSIBILITY_ATLAS.md` §10e.2 (R-REP), so
  that later questions are scripts and not packets. In addition to the
  above:
  - `vertices[]`:
    `{leaf, v, stored, on_faces:[{face, uv, model_from_surface}], on_edges:[{edge, curve_end, chord_end}]}`;
  - per face: `proxy_deviation` (max surface–fan distance, P10), `bbox`,
    `net_hull_excess` (P2), `degeneracy` (min |S_u × S_v| over a 9×9 grid);
  - per arc: the max residual on each surface; the max distance between
    each uv image's lift and the polyline;
  - per DCEL vertex: the distance between its lift and its source entity's
    position;
  - per fragment: `area_uv_times_jacobian` vs `area_model`;
  - `symmetry`: the detected mirror (GM-3 L3's plane) and, for every face,
    its image face and residual.
  A field the code cannot produce is `null` with a reason string; never
  omit it.
- **Identity-path audit (added 2026-11-02 from an external code review,
  verified against the source).** The float cover passes identity through
  four different equality notions: incidence; model distance ≤ tau_in
  (`seed_identities`); uv distance ≤ POINT_TOL (`find_dcel_vertex`); exact
  bits (`canonical_cell_identity`). Each step can fail silently. Dump, per
  face, the counts and the member lists:
  - `seed_groups[]`: `{root, members, max_member_to_root, diameter}` in
    model units. Union-find is transitive, so a chain of tau_in unions can
    move a member farther than tau_in when it takes the root's model point
    (float_cover.rs ~1890).
  - `identity_drops[]`: arc vertices whose `find_dcel_vertex` found no
    vertex in `canonical_vertices` (float_cover.rs ~2265), so their shared
    identity was discarded with no counter.
  - `identity_conflicts[]`: DCEL vertices that two different identities
    matched, where `or_insert` kept the first one without comparing them.
  - `fallback_hits`: cell vertices reaching each branch of
    `canonical_cell_identity`: authored, canonical, `local(vertex)`
    (line ~2323), `local(position)` (line ~2326).
  - `local_id_collisions[]`: the same `local_vertex_identity` value given to
    two coordinates more than tau_in apart on one face. Lines 2323 and 2326
    feed a DCEL vertex index and a cell position into the SAME
    `(leaf, face, n)` slot, so position p and DCEL vertex p collide (a
    candidate wrong weld at R6).
  - `relabels[]`: face-boundary segments that `remap_float_cell` relabels as
    `Trace` (float_cover.rs ~2395). Split them into (i) an endpoint that is
    truly off the boundary, and (ii) an endpoint whose exact-bits lookup in
    `bits_to_vertex` missed, so `unwrap_or(false)` made it "off boundary". R4
    flips the label across Trace edges, so a case (ii) relabel inverts a
    label: a candidate R4 cycle-conflict mechanism.
  - `slit_drops[]` and `rebuild_fallbacks[]`: each backtrack removal, with
    whether its two ids came from a `local_vertex_identity` fallback, and
    each cell whose rebuild was rejected and silently replaced by the
    unrepaired original.
  - `r4_graph`: R4's adjacency exactly as `fragment_graph` builds it
    (`nclassify.rs:285`): `{fragment, neighbor, kind, cell}` per edge, plus
    each edge's provenance: the `CellSegmentSource` before and after the
    `remap_float_cell` relabel, whether either endpoint's id came from a
    `local_vertex_identity` fallback, and whether its cell was a rebuild
    fallback. Add the seeds and the BFS assignment record (the fragment and
    edge that first set each bit) through a read-only accessor next to
    `nary_classify`, which must not change.
  These go in `identity_audit` in the dump, and M1's table gains a column
  per audit count for each slit/non-slit end.

## Part B — the measurements (Python, `loop/geomap/gm4/*.py`)

Each script reads only the dump, writes its section of
`loop/geomap/f1__monocoque/gm4.json`, and has a `--selftest` that bins
hand-made records (the known-answer controls, instrument rule I1). The
controls must pass before the real data enters any claim.

**M1 `m1_slit_discriminator.py`.** Population: every arc end on an authored
edge whose geometric gap to the chord exceeds tau_in (GM-3B: 132 of them).
For each end, record:
- whether its arc is a slit;
- whether its two faces computed the seed's model point differently
  (`|model_from_surface_f − model_from_surface_g|`, and each vs
  `model_on_chord`);
- whether the two identities are equal;
- the edge's curve kind and its faces' kinds;
- `dist_to_nearest_vertex`;
- the seed's degree.

Bin each end into exactly one of:

| bin | signature |
|---|---|
| Q1 | identities differ between the two faces (I-SEED violated at the seed) |
| Q2 | identities equal, but one face's DCEL vertex for it has degree_arc_only 1 and is not on that face's boundary within POINT_TOL in uv |
| Q3 | seed within tau_in of an authored vertex and identified with the vertex on one side only |
| Q4 | seed degree 3 (two arcs end here) |
| Q0 | none of the above, and no slit (consistent) |
| Q-OUT | anything else, including a slit end in Q0 |

Report the contingency table bin × slit, and **the smallest rule that
separates the 2 slit ends from the other 130**, computed and not guessed:
the single field, or pair of fields, that splits them with no exceptions,
or "none".

**M3 `m3_label_oracle.py`.** For every fragment:

| bin | signature |
|---|---|
| A | pip_axes unanimous, = occ_stl, = propagated (where defined) |
| B | pip_axes unanimous = occ_stl, propagated differs (**propagation error**) |
| C | pip_axes unanimous, occ_stl differs (a leaf/reference disagreement: check R1d, Lemma W) |
| D | pip_axes split (AMBIG) |
| E | occ_stl null (on the reference boundary) |
| F | propagated null (R4 did not reach it) |
| OUT | anything else |

Report counts, area per bin, and the face list for B and C. Also report
whether B or C fragments touch any over-tau shared edge (R1d cap edges).

**M5 `m5_weld.py`.** W1 asks whether every arc vertex appears with the same
identity on both operands' DCELs; bins: shared / near (< tau_in) /
missing. W2 asks whether every seed's identity appears on BOTH faces of
its edge; bins: both / one / neither. Report counts and lists.

**M0 `m0_atlas_table.py` (run first).** Bin EVERY R-REP pair and R-INC
check in the dump with atlas §10e.3's rules. For each (entity, relation,
quantity), write the histogram, the grade mix and the members of the AMBIG
and OUT bins to `gm4.json` → `atlas_table`. This is the full pre-tabulation
for mono at this commit. Report also the broken orbits (R-SYM: a cell whose
mirror image lands in a different bin).

**M4 `m4_conflict_witness.py`** (added 2026-11-02 from an external review).
From `r4_graph`, find the **minimal inconsistent cycle** at the R4 conflict:
the two assignment paths from the seeds to fragments 3992/3993, closed into a
cycle C whose parity sum over C is not 0 for the conflicting bit. Use a
parity union-find (weighted disjoint sets) over the same edges, so the
witness does not depend on BFS order. For each edge of C, print its kind and
provenance. Bins for the edge(s) whose kind would make C consistent if it
were flipped:

| bin | signature |
|---|---|
| W-RELABEL | a FaceBoundary→Trace relabel whose endpoint lookup missed by bits (case ii) |
| W-FALLBACK | an endpoint id from a `local_vertex_identity` fallback |
| W-REBUILD | the edge lies on a rebuild-fallback cell |
| W-SLIT | the edge is adjacent to a removed backtrack |
| W-CLEAN | no audit flag: the edge kinds are as authored and traced |
| W-OUT | anything else |

`--selftest`: a 4-cycle with one wrong kind must yield exactly that edge.

**M2-lite** (in M5's script, cheap): for every face pair whose enclosures
overlap but which has no arc, list it as a candidate closed intersection
loop. This is a count, not a verdict.

## Callers (traced 2026-11-02 at b0e30c98)

- **Link:** none completed. GM-4 is an instrument: it observes R2-contact,
  R3-split, R4-classify and R6-assemble on the real mono cut and changes no
  link's level.
- **Production caller:** none, by design. The new
  `realize::gm4_cover_dump(tree)` sits next to `realize::gm3b_measure`
  (`truck123d/src/realize/mod.rs:287`), whose only caller is a test
  (`truck123d/tests/gm3b_edge_surface_images.rs:53`). The only caller of
  `gm4_cover_dump` is `truck123d/tests/gm4_cover_dump.rs`, which is in this
  write set. It is an island on purpose: no production path may call it.

## Formal model

- **Hypotheses, bound to measurements:**
  - H-24 (measured by M1 on the GM-3B L3 population) the slit ends are
    separated from the non-slit E2 ends by a rule over the dumped fields;
    prediction: Q1 (I-SEED), per `loop/STAGE_CONTRACTS.md`.
  - H-25 (measured by M3 on the GM-3 L5 component) every propagated label
    that is defined and conflict-free agrees with unanimous PIP and the OCC
    STL (bin B empty outside the conflict component).
  - H-26 (measured by M5 on all seeds) W2 holds everywhere except at the
    slit ends.
- **Grades:** all values are FloatDecided diagnostics.

## Observables

- **L0:** the g2 lines before and after (byte-identical). Then the dump
  twice; the sha256 values must be equal.
- **L1:** each script's `--selftest` passes.
- **L2:** M1, M3 and M5 tables in `gm4.json`, plus the separating rule.
- **L3:** wall time of the dump test (expected: tens of seconds) and of
  each script.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| M1 rule = Q1 (identities differ at exactly the slit ends) | I-SEED is the slit mechanism | edge-curve design packet (one seed object per edge, both faces reference it) |
| M1 rule is another field | a different mechanism, now named | design from that field |
| M1 "none" | the dumped fields do not explain the slit | report; the dump lacks a variable; name candidates |
| M3 bin B non-empty outside the conflict | **silent propagation errors exist** | STOP-level report to the orchestrator before any R4 work |
| M3 bin C non-empty | the leaves disagree with OCC (cap holes?) | report faces; check against R1d edges |
| `local_id_collisions` non-empty | two distinct points share one identity; R6 can weld them | report each with its fragments; it belongs in the edge-curve design's scope as a defect, not a measurement |
| `identity_drops` > 0 at exactly the slit ends | the silent drop in `canonical_vertices` is the slit mechanism (refines Q1/Q2) | edge-curve design: identity comes from the edge object, not a uv search |
| M4 witness in W-RELABEL / W-FALLBACK / W-REBUILD / W-SLIT | the R4 conflict is a reconstruction defect upstream of R4, now named | hardening packet for that mechanism before or inside the edge-curve design |
| M4 witness W-CLEAN | every edge kind on the cycle is as authored/traced, yet parity fails | the classification theory (T3 hypotheses) is violated by the geometry itself: STOP-level report |
| a case (ii) relabel sits on the R4 conflict path (face 139, fragments 3992/3993) | a bits miss turned an authored edge into a label-flipping Trace edge: a candidate R4 conflict mechanism | report it; the edge-curve design must give segment kind from the edge object, not a coordinate lookup |
| `max_member_to_root` > tau_in for some group | a transitive chain moved a seed past tolerance | report the group; the seed partition needs a diameter bound |
| M5 W2 fails beyond the slit ends | R6 will fail even after R4 passes | include in the edge-curve design's scope |
| all hypotheses hold, conclusion fails (the rule is found, but a fix built on it does not remove the slits) | implementation bug in the dump or the hypothesis chain | report the failing link |
| a value outside every enumerated bin | the map is incomplete | STOP; report |

## Anchors (verified 2026-11-01 at 51d3f3fd; count exact, `rg -c`)

| file | pattern | expect |
|---|---|---|
| `vendor/truck/truck-shapeops/src/boolean/geomap.rs` | `pub fn gm3b_measure\(` | 1 |
| same | `pub fn slit_census\(` | 1 |
| same | `fn l5_section\(` | 1 |
| same | `fn point_in_solid\(` | 1 |
| same | `fn parse_stl\(` | 1 |
| `vendor/truck/truck-shapeops/src/boolean/nclassify.rs` | `fn fragment_graph\(` | 1 |
| `truck123d/src/realize/mod.rs` | `pub fn gm3b_measure\(` | 1 |

If a count differs, STOP: `ANCHOR_MISMATCH`.

## Done-when

L0 identity holds; the dump is deterministic; the selftests pass; M1, M3
and M5 are reported with the separating rule; `cargo check -p
truck-shapeops -p truck123d --all-targets` passes; rustfmt clean;
RESULT.json with the outcome rows; work committed.
