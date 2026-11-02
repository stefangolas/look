# WORK PACKET GM-2A — the slit's missing variable on the monocoque: transversality, arc polylines and the edge-local fields (H-27)

Status: **BLOCKED until GM-4 lands** (extends GM-4's exporter). Split from GM-2
on 2026-11-02 (owner: "Yeah you can split GM2") so the edge-curve design
(EC-1) can start from a measured answer. The every-row breadth is GM-2B,
which runs in parallel with EC-1.

**Measurement only.** Production behaviour must not change: the `G-2 `,
`G-3C cover:`, `G-3C2 `, `G-3B R3:` and `G-8 ` lines of the g2 real-cut test
are byte-identical before and after.

```yaml
id: GM-2A
class: measurement
crates: [truck-shapeops, truck123d]
needs: [GM-4]
links: [R2-contact, R3-split, R4-classify]
target_level: 3
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/geomap.rs
  - vendor/truck/truck-shapeops/src/boolean/float_cover.rs
  - vendor/truck/truck-shapeops/src/boolean/float_trace.rs
  - vendor/truck/truck-shapeops/src/boolean/nclassify.rs
  - truck123d/src/realize/mod.rs
  - truck123d/tests/gm4_cover_dump.rs
  - loop/geomap/gm4/**
  - loop/geomap/f1__monocoque/gm4.json
budget: {turns: 70, ctx_tokens: 280000}
```

House rules:
- Every cargo invocation goes through the queue. `CARGO_BUILD_JOBS=2`.
- In `float_cover.rs`, `float_trace.rs`, `nclassify.rs` and
  `realize/mod.rs` you may ONLY add read-only accessors beside the
  production code.
- Do NOT run the whole truck123d suite.
- **`nclassify.rs` is over its G9 size cap** (1882 lines at base > 1500;
  rule: never grow it, shrink or split). In it you may only change
  visibility (`fn x` → `pub(crate) fn x`) with zero net added lines. Put any
  accessor or recording code in `geomap.rs`.
- `// H-3` on the same line as any float literal in a test.
- rustfmt changed files only.
- **The dump file (`gm4_dump.json.gz`, ~43 MB) is NOT committed.** Write it
  to `loop/geomap/cache/f1__monocoque/` (untracked; add that path to
  `.gitignore` is the orchestrator's job, not yours). Commit only the
  scripts, the test and `gm4.json`.
- RESULT.json at the worktree root, **not committed**. Commit your work.

## Why

GM-4 M1 returned **none**:
- the 2 slit ends (seeds 83/85, cavity edge 182–183, faces 140/153) have
  the same identity on both faces, the same model point, no fallback and
  no relabel;
- chord deviation does not separate them, because 74 non-slit ends deviate
  more.

GM-4's M4 witness puts the R4 conflict on the same edge (W-SLIT).

The edge is the cockpit trough's straight vertical wall span (collinear
points through an interpolating periodic spline) at station x = −565.92,
the 5th station from the opening's rear end. There the build script itself
documents near-tangent intersections. GM-4's dump cannot test grazing
incidence: it records only a segment count per arc, and no normals.

## What to add (to the GM-4 exporter, schema `gm4/1` → `gm4/1.1`, additive)

**Per seed:**
- both surfaces' unit normals at the seed;
- the SSI tangent `t = n_A × n_B` and `|n_A × n_B|`;
- the edge's unit tangent, both for the true section span (the leaf's
  recorded spline) and for the chord;
- `angle_deg(t, edge)`, with both tangents;
- `tau_along_edge` (0..1);
- `bulge_toward_partner: bool`: does the true span bulge to the partner
  surface's side of the chord;
- `in_sliver: bool`: does the SSI curve's closest approach to the true
  edge lie between the chord and the curve;
- the R1 per-side carrier label (band / cap) of each incident face;
- `span_position`: the seed's parameter within its spline span, and the
  distance to the span's nearest inflection or control point.

**Per arc:** the polyline in model space and both uv images (not just the
segment count).

## What to measure (`loop/geomap/gm4/m6_transversality.py`)

Bin every seed (132 in M1's population):

| bin | signature |
|---|---|
| T-GRAZE | `angle_deg < 10` |
| T-DEG | `\|n_A × n_B\| < 1e-3` |
| T-SLIVER | transversal, `in_sliver` and `bulge_toward_partner` |
| T-CROSS | transversal and not in the sliver |
| T-OUT | anything else |

Report:
- the contingency table bin × slit;
- **the smallest rule over ALL dumped fields (GM-4's plus these) that
  separates the 2 slit ends from the 130**: computed, not guessed, as in
  M1;
- for every arc that ends at a slit seed, the arc's turning points relative
  to edge 182–183 (where its distance to the edge, measured in the surface,
  has a local extremum) and their distances.

`--selftest` with hand-made seeds for each bin, before the real data.

## Formal model

- **H-27 (measured by M6):** the 2 slit ends are T-GRAZE or T-DEG; the 130
  others are T-CROSS.
- **Consequence for EC-1:**
  - if H-27 holds, an authoritative edge curve alone is NOT sufficient: a
    tangential SSI/edge contact must be a vertex event (touch and turn
    back), not a crossing;
  - if the slit ends are T-SLIVER, the authoritative curve alone fixes it.
- Grades: all values are FloatDecided diagnostics.

## Observables

- **L0:** the g2 lines before and after (byte-identical). The dump twice,
  equal sha256: the two fresh processes are required, as in GM-4.
- **L1:** `m6_transversality.py --selftest` passes; M1 to M5 still pass
  their selftests.
- **L2:** the M6 table, the separating rule, and the turning points of the
  slit arcs.
- **L3:** the dump test's wall time.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| slit ends T-GRAZE or T-DEG, others T-CROSS (H-27 holds) | the slit is a tangential SSI/edge contact | EC-1 = authoritative edge curve + tangential-contact vertex events |
| slit ends T-SLIVER, others T-CROSS | the curve crosses inside the chord–curve gap | EC-1 = authoritative edge curve alone |
| a rule separates them, but on another field | a different mechanism, now named | EC-1 designed from that field |
| no rule separates them | still a missing variable | report candidates; EC-1 waits one more measurement |
| all hypotheses hold, conclusion fails (H-27 holds but some T-CROSS end is also a slit on another row in GM-2B) | the rule is mono-specific | report at GM-2B |
| a value outside every enumerated bin | the map is incomplete | STOP; report |

## Callers (traced 2026-11-02)

- **Link:** none completed. It is an instrument over R2–R4 on the
  monocoque cut.
- **Production caller:** none, by design. `gm4_cover_dump` is called only
  from `truck123d/tests/gm4_cover_dump.rs` (in this write set), beside
  `realize::gm3b_measure` (`truck123d/src/realize/mod.rs:287`). It is an
  island on purpose.

## Anchors (verified 2026-11-02 at the integration head; count exact, `rg -c`)

| file | pattern | expect |
|---|---|---|
| `vendor/truck/truck-shapeops/src/boolean/geomap.rs` | `pub fn gm3b_measure\(` | 1 |
| `vendor/truck/truck-shapeops/src/boolean/float_trace.rs` | `pub fn edge_face_roots<` | 1 |
| `truck123d/src/realize/mod.rs` | `pub fn gm3b_measure\(` | 1 |

GM-4's `gm4_cover_dump` lands with GM-4. If a count differs, STOP:
`ANCHOR_MISMATCH`.

## Done-when

The L0 identity holds; the dump is deterministic and NOT committed; the
selftests pass; M6 is reported with the separating rule; `cargo check -p
truck-shapeops -p truck123d --all-targets` passes; rustfmt clean;
RESULT.json with the outcome row; work committed.
