# WORK PACKET RELWARN-1 — release-clean truck-shapeops: retire the superseded G-2B march cluster (PERF-0 unblock)

Status: **READY** (2026-11-07, owner: "do the PERF-0 stuff"). Mechanical
deletion/lint packet. It makes the **plain release build** of
`truck-shapeops` warning-clean so PERF-0's timed artifact
(`cargo test --release -p truck123d --test render1_mono_glb --no-run`) exists.
**No behaviour change and no gate change is permitted.**

Base evidence (PERF-0's captured log,
`loop/slots/2/wt/loop/geomap/perf0/build_plain.log`, HEAD `c0866945`):
`cargo test --release --locked -p truck123d --test render1_mono_glb --no-run`
exits 101. `vendor/truck/truck-shapeops/src/lib.rs:16` carries
`#![cfg_attr(not(debug_assertions), deny(warnings))]`, and the release build
turns 36 warnings into errors. All 36 are in `float_cover.rs` (27), `geomap.rs`
(7: one import, one test-only method, two unnecessary qualifications, two
unneeded `mut`s, one dead method) and `nary.rs` (1: a superseded constructor),
plus one unneeded `mut` in `float_march.rs` (counted in the 36; the exact list
is quoted below). **None is a live-path defect:** the big cluster is the G-2B
mesh/join/march machinery that G-2D (`8814542f`) replaced; its only remaining
callers are inside the cluster itself.

**Compute budget: ≤ 2 h, a hard stop.**

```yaml
id: RELWARN-1
class: mechanical
crates: [truck-shapeops, truck123d]
needs: [TRACE-1]
links: [R2-contact]
target_level: 2
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/float_cover.rs
  - vendor/truck/truck-shapeops/src/boolean/geomap.rs
  - vendor/truck/truck-shapeops/src/boolean/float_march.rs
  - vendor/truck/truck-shapeops/src/boolean/nary.rs
  - loop/geomap/relwarn1/**
  - loop/registry/**
budget: {turns: 40, ctx_tokens: 160000}
```

## House rules

- Every cargo invocation goes through the queue. `CARGO_BUILD_JOBS=2`. Tests
  use `--profile quick`. Never run the full suite.
- **The release gate is the acceptance, and it may not be loosened.** Do NOT
  add `--cap-lints`, do NOT edit `lib.rs:16`, and do NOT add
  `#![allow(dead_code)]`/`#![allow(warnings)]` at crate or module level. The
  honest fix is deletion (or a `#[cfg(test)]` gate for a helper that only the
  file's own unit tests use). A per-item `#[allow(dead_code)]` is a last resort
  and must be named in RESULT with the reason it cannot be deleted.
- **A test of a deleted superseded helper goes with it**, and RESULT names every
  removed/updated test. No test that exercises a live path may be removed.
- **Identity/reporting rules unchanged:** no gate, threshold, refusal, or
  diagnostic is touched by this packet.
- `// H-3` on the same line as any float literal (only expected in test edits).
- **Registry:** after the last code change run `cargo build --profile quick -p
  repscan`, then `repscan --check`; review every changed site in RESULT; then
  `--write-counts`, `--emit-dataflow`, `--emit-boolean-census`, `--emit
  loop/registry/registry.json`; commit `loop/registry/`. Lowering counts is
  expected (dead sites disappear); never raise a ceiling.
- RESULT.json at the worktree root, **not committed**. Commit your work.

## Steps

**L0 — reproduce at this base (through the queue).** Run exactly:

```
cargo build --release --locked -p truck-shapeops
```

It must exit 101 with the 36 errors below. Save the output under
`loop/geomap/relwarn1/` (not committed) and quote the count in RESULT. If it
does not fail identically at this base, STOP and report the delta — the packet's
list is then stale.

**L1 — delete the dead cluster (float_cover.rs).** The compiler's list is the
authority; iterate until the release lib reports no dead-code error. Items at
the recorded lines (they move after TRACE-1; grep by name):

`MESH_DIVISIONS` (45), `MAX_CURVE_SAMPLES` (48), `mesh_face` (570),
`project_curve` (788), `RawArc` fields `run`/`pair`/`certified` (949), `FaceTrim`
field `segments` (959), `trim_nearest` (1003), `DanglingClass` (1036) and
`label` (1049), `DanglingCounts` (1061) and `add`/`total`/`line` (1069),
`RawEnd` (1092), the file-local `EndpointClass` (1100), `classify_endpoints`
(1109), `empty_copy` (1226), `ChainDanglingEnd` (1239), `ChainOutcome` (1247),
`chain_face_arcs` (1269), `shortest_end_distance` (1491), `point_distance`
(1506), `domain_contains` (1512), `MarchPointIndex` (1522) and its impl
(1528), `end_direction` (1575), `MarchChain` (1598), `append_marched` (1609),
`march_face_arcs` (1632).

Rules for the deletion:
- These are private/super-private items with no callers outside the cluster
  (verified by `git grep -w <name> -- vendor/truck/truck-shapeops truck123d`).
  If a live caller appears, **keep that item** and report it — do not delete
  live code.
- `RawArc` and `FaceTrim` may remain live: remove only the named unread
  fields; if the struct itself becomes dead, delete the whole struct and its
  construction sites.
- `point_distance`/`domain_contains` are common names: delete only
  `float_cover.rs`'s definitions; same-named items in other modules stay.
- If a unit test exercises a deleted helper, delete the test and name it in
  RESULT. Do not weaken a surviving test.

**L2 — the small fixes.**
- `float_cover.rs`: remove the unnecessary `super::nary::` qualification at the
  recorded 462 site.
- `geomap.rs`: remove the unused `ParametricSurface3D` import (20); remove the
  unnecessary `super::nary::` qualifications at the recorded 693 and 765
  sites; remove the unneeded `mut` at the recorded 2570 and 6915 sites; gate
  `Json::as_bool` (150) with `#[cfg(test)]` — it is used only by this file's
  unit tests (7535/7544) and is dead in a release lib.
- `float_march.rs`: remove the unneeded `mut` at the recorded 324 site.
- `nary.rs`: delete the unused `pub(crate) fn from_parts` (1803); the live
  constructor is `from_parts_with_sources`. Update the source-text test near
  `nary.rs:3709` (`nary_src.contains("pub(crate) fn from_parts")`) to assert
  the surviving constructor; keep the fragment sub-vertex privacy assertions
  exactly as they are. `nary.rs` must not grow (base 3775 after TRACE-1) and
  should shrink.

**L3 — acceptance (all through the queue):**

1. `cargo build --release --locked -p truck-shapeops` exits **0**.
2. `cargo test --release --locked -p truck123d --test render1_mono_glb --no-run`
   exits **0** (this is the artifact PERF-0 times).
3. `cargo test --profile quick -p truck-shapeops --lib boolean` green (the
   baseline set: known pre-existing failures unchanged; list them if any).
4. Real-cut control, one run:
   `cargo test --profile quick -p truck123d --test render1_mono_glb -- --ignored --nocapture --test-threads=1`
   must report the same `faces=3570`, `triangles=18038`, `vertices=9021`,
   volume `607077601.6857116` as RENDER-1/EC-1. A changed count is a STOP.
5. Registry as the house rule says.

**L4 — RESULT.json.** Record: the L0 error count and the L3 exit codes; every
deleted item and every removed/updated test with its one-line reason; the
`git grep` evidence for each item whose caller status was checked; the cut
control numbers; and `"timings_recorded": "none"` (this packet records no
performance number).

## Formal model

- **Objects and invariants.** Every retained item keeps at least one caller
  reachable from a production entry; every deleted item had none outside the
  cluster. No public type's live fields, signatures or semantics change. The
  release lib compiles with zero warnings under the existing
  `deny(warnings)`; the gate itself is untouched.
- **H1 (measured at L0):** the 36 errors are exactly the quoted items and
  their intra-cluster helpers; no live production path is among them.
- **H2 (measured at L2):** no test outside the cluster calls a deleted item;
  the nary source-text assertion is the only test edit required.
- **H3 (measured at L3):** the real cut is bit-identical (counts and volume
  above), so the deletion cannot have changed geometry.
- **H4 (measured at L3):** the PERF-0 plain-release artifact builds
  (`cargo test --release --locked -p truck123d --test render1_mono_glb --no-run`
  exits 0) — that command is this hypothesis's measurement.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| all four L3 checks hold | the cluster was dead and the release build is honest | land; PERF-0 may run |
| a deleted item has a live caller | H1 false: the list mixed live code | STOP; restore that item, report the caller |
| the cut counts change | H3 false: a deleted item was on the live path | STOP; bisect the cluster, do not land |
| a new release warning appears outside the cluster | the warning set is not bounded by the list | report it; delete only if it is the same dead/superseded class, else STOP |
| the release build still fails after the list | a non-dead code warning was masked by the first 36 | iterate on the compiler's new list, same rules |
| all hypotheses hold, conclusion fails | implementation bug (release still fails or the cut moves) | bisect the deletion against the compiler's own invariant; never re-theorize |
| a value outside every class | the map is incomplete | STOP; report |

## Callers

- **No production caller; island by deletion.** The cluster is unreachable
  from `truck123d::realize::realize_tree` (R2/R3 path) and from every other
  entry; the compiler's dead-code errors are the proof. The packet's effect is
  on the build gate at `vendor/truck/truck-shapeops/src/lib.rs:16`, which is
  the precondition PERF-0 (loop/packets/PERF-0.md) needs.

## Done-when

- `cargo build --release --locked -p truck-shapeops` exit 0 and
  `cargo test --release --locked -p truck123d --test render1_mono_glb --no-run`
  exit 0, both reproduced at the packet's HEAD.
- The cut control is bit-identical; the registry is regenerated and
  `repscan --check` is green; `loop/registry/` committed.
- RESULT.json at the worktree root (not committed); ≤ 2 h.
