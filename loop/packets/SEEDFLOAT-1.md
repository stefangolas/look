# WORK PACKET SEEDFLOAT-1 — R4 seeds a component with a graded point test when no box test applies

Status: **READY** (2026-11-06). Owner: "Fix the headrest caps and rim-bead slivers,
then fuse the 13 bodies and composites"; build-first directive (2026-10-28).

Measured (RIMBEAD-1, `f1/grown/rim_bead_skin`): R3 passes, then R4 refuses:
`SeedUncertified: fragment 2866: no fragment of leaf 1 component 1 has a face enclosure
disjoint from leaf 0's enclosure` (`boolean/nclassify.rs:149`).

R4 labels each connected component of a leaf's fragments from one seed: a fragment whose
face box is disjoint from the other leaf's **whole** box is outside it. A component that
lies entirely inside the other leaf's box has no such fragment. That is geometry, not a
defect: any part of a body sitting within another body's bounding box hits this. So this
gate stops rows on a missing certificate, which the directive forbids:

> Construction is never gated on certification. Every kernel decision carries a grade, and
> construction proceeds on the best grade available.

The module comment at the top of `nclassify.rs` says "there is no point-evaluation or fan
fallback near a curved cut". **The owner's later directive supersedes that for this
case**, provided the grade is recorded and the box test still comes first.

**Compute budget: ≤ 2 h, a hard stop.**

```yaml
id: SEEDFLOAT-1
class: geometry
crates: [truck-shapeops, truck123d]
needs: [RIMBEAD-1]
links: [R4-classify]
target_level: 2
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/seed_float.rs
  - vendor/truck/truck-shapeops/src/boolean/nclassify.rs
  - vendor/truck/truck-shapeops/src/boolean/geomap.rs
  - vendor/truck/truck-shapeops/src/boolean/mod.rs
  - truck123d/tests/seedfloat1_r4.rs
  - loop/scripts/occ_union_volume.py
  - loop/geomap/f1__grown__rim_bead_skin/seedfloat1.json
  - loop/registry/**
budget: {turns: 90, ctx_tokens: 320000}
```

House rules:
- Every cargo invocation goes through the queue. `CARGO_BUILD_JOBS=2`. Run tests with
  `--profile quick`. Never run the full suite. **Name tests exactly:** filters that match
  `the_recorded_mono_pair_left_face_arrangement_is_certified_with_holes` hang.
- **G9:** `nclassify.rs` and `geomap.rs` are over their caps and may not grow. Logic goes in
  the new module `boolean/seed_float.rs` (H-1: `#![deny(clippy::unwrap_used)]`), with a call
  replacing lines in `nclassify.rs`. `point_in_solid` and `fragment_sample_point` are private
  in `geomap.rs`: move them to `seed_float.rs` and have `geomap.rs` call them there, so
  geomap shrinks. Never keep two copies.
- `// H-3` on the same line as any float literal.
- **Grades:** a float-seeded component is `FloatDecided`. Never report it as certified. The
  box test stays first and unchanged, so a row that seeded certified before seeds the same
  fragment now.
- **Never loosen a gate to get green.** T3's parity check still runs on every component, and
  a contradiction still refuses. When no fragment gets an agreeing vote, R4 still refuses
  `SeedUncertified`, with the vote counts in the detail.
- **Must not regress the cut:** `f1/monocoque` still constructs with 3,570 faces and 18,038
  triangles, with the float path not fired, or you explain why.
- **Registry:** after your last code change, run `cargo build --profile quick -p repscan`,
  then `repscan --check`. Review each new site in RESULT.json; then `--write-counts`,
  `--emit-dataflow`, `--emit-boolean-census`, `--emit loop/registry/registry.json`; commit
  `loop/registry/`. If only line numbers moved fail-open tags, rebuild those files'
  `failopen.toml` entries from `--suggest-failopen` and show the total is unchanged.
- RESULT.json at the worktree root, **not committed**. Commit your work.

## The change

When the box test finds no fragment for `(component, other leaf)`:

1. Order the component's fragments by inradius or area, largest first, so samples sit away
   from edges. Try at most a fixed number (say 16, with `// H-3`).
2. For each, take its interior sample and run the three-axis ray test against the other leaf.
   Accept only when **all three axes agree**, as `point_in_solid` reports. A disagreeing or
   empty vote moves on to the next fragment.
3. The accepted answer sets that bit for the seed fragment, and propagation runs as usual.
   Unlike the box seed, the answer can be **inside**.
4. Record it: `witness::event` (`// @witness(r4.float_seed)`), counting attempts and the
   votes rejected. Add an `eprintln!` G-line per float seed with the leaf, component, fragment,
   sample and answer.

## Steps

**Stage 0:** reproduce the refusal on the current head, and list every component on the row
that has no box seed: its leaf, fragment count, total area and bounding box.

**Stage 1:** the change, then the row: its first refusing stage, and how many float seeds fired.

**Stage 2, the correctness check, which is the point of this packet.** If the row constructs:
- `loop/scripts/occ_union_volume.py`: OCC volume of skin ∪ rim bead, built from the same
  operands (`corpus/ttc/trees/f1/src/lib/mono_tub.py`). Plain build123d, with no kernel.
- Compare it with the row's faceted volume. Also check each float seed's answer against the
  sample's own position from OCC (`solid.is_inside`).
- Record all of it in `seedfloat1.json`.

## Tests (`truck123d/tests/seedfloat1_r4.rs`)

- **Inside and outside:** a small cube fully inside another's box, in both cases: one truly
  outside the big solid (a concave one, so the boxes overlap) and one truly inside. Both seed
  correctly. Both refuse on base, so the test must fail there.
- **Certified path first:** a row whose box seed exists fires no float seed, and is
  bit-identical to base.
- **Failure path:** a planted leaf whose ray votes never agree still refuses `SeedUncertified`.
- **Row test,** `#[ignore = "measurement tier"]`: `f1/grown/rim_bead_skin`.

## Formal model

- **H1 (measured at L1: Stage 0's component list):** the refusing component is a compact part
  of the rim bead inside the skin's box, with fragments far enough from the skin for rays to agree.
- **H2 (measured at L2: the row's first refusing stage):** with float seeds, R4 passes.
- **H3 (measured at L2: faceted volume vs OCC union):** the union's volume agrees with OCC to
  within about the same order as the cut's (−0.31%).

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| R4 passes, the row constructs, volume agrees within 1% and every seed matches OCC | the gate was the blocker | merge; re-run the blocked pairs |
| R4 passes, R5 or R6 refuses | the next blocker | merge if nothing regresses; report it |
| R4 passes and constructs, but volume differs by > 1% | a wrong seed, or a wrong topology upstream | STOP; report per-component areas and the OCC comparison |
| a float seed disagrees with OCC | the ray test is unreliable here | STOP; report the sample and its distance to the surface |
| parity contradiction after a float seed | seeds and traces disagree, which means something real is wrong | report the fragments; do not suppress it |
| ray votes never agree on a whole component | the test can't decide it | keep the typed refusal; report the component |
| the monocoque's counts change, or the float path fires on it | the fix reaches further than intended | STOP; explain |
| a value outside every enumerated class | the map is incomplete | STOP; report |

## Callers (traced 2026-11-06 at f587bd12)

- **Link:** R4-classify. `realize_csg_uncached` (`truck123d/src/realize/mod.rs:388`) calls
  `nary_classify` at `:414` (`vendor/truck/truck-shapeops/src/boolean/nclassify.rs`). Seed
  selection is the loop before `nclassify.rs:149`. `point_in_solid` is at
  `boolean/geomap.rs:7052`, diagnostic-only until now.

## Done-when

- Stage 0's list is committed, and the outcome table row is named.
- Tests pass, and the monocoque cut's counts hold.
- The OCC comparison is recorded, if the row constructs.
- The registry is regenerated; RESULT.json written; ≤ 2 h.
