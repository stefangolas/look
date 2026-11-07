# WORK PACKET PERF-0 — release timing and hot-path profile with V6 off

Status: **READY once RELWARN-1 is landed** (2026-11-07; owner un-held:
"do the PERF-0 stuff"). V6OPT-1 is merged; the plain release artifact this
packet times is broken until RELWARN-1 makes `truck-shapeops` release-clean.
Run by the orchestrator on a quiet machine, with no worker or verify running.

What we have is weak:
- 26.1 s for the monocoque cut is a **quick** build, which AGENTS.md rules out for
  recorded performance numbers.
- The profile had 297 samples on a quick build, with V6 on (V6 was 31% of samples),
  and a sampler that missed later threads (fixed in 163caa86).
- OCC's 21.5 s is the whole row; ours is the cut alone.

**Measurement only. No kernel source is edited. The speed fixes come afterwards,
from this table (the cost-model law).**

**Compute budget: ≤ 3 h, a hard stop.**

```yaml
id: PERF-0
class: measurement
crates: [truck123d]
needs: [V6OPT-1, RELWARN-1]
links: [R2-contact, R3-split, R6-assemble]
target_level: 2
write_allow:
  - loop/geomap/perf0/**
  - loop/results/OCC-CUT-f1__monocoque.json
budget: {turns: 30, ctx_tokens: 160000}
```

House rules:
- Every cargo invocation goes through the queue. Timing uses
  `cargo test --release` or `cargo build --release --locked`, with the release
  profile unchanged and `target/release/` only. **Tests in this packet that are
  not timings use `--profile quick`.**
- **Quiet machine:** run `loop/scripts/busy_check.py` before and after every timed
  run, and store both lines beside the number. A run that isn't quiet at both ends
  is discarded, not averaged in. Retain raw samples and the `look doctor --json`
  fingerprint (AGENTS.md).
- `LOOK_V6_CHECK` unset.
- The profile build uses a separate `CARGO_TARGET_DIR`, with
  `CARGO_PROFILE_RELEASE_DEBUG=line-tables-only` and
  `CARGO_PROFILE_RELEASE_STRIP=none`. This doesn't change code generation, but
  its numbers are **not** recorded as timings; plain release is the timing.
- Check disk first: two release trees need about 10 GB.

## Steps

1. **Timing:** `realize_tree` on the monocoque cut (`render1_mono_glb`'s entry),
   release, 5 fresh-process runs, with the per-stage `stage_trace`. Report every
   sample, not just a mean.
2. **OCC:** `python loop/scripts/occ_cut_timing.py --runs 5 --out
   loop/results/OCC-CUT-f1__monocoque.json`. The script checks volume against the
   reference.
3. **Profile:** RIP sampler (`loop/scripts/native_rip_sampler.py`, recipe in
   `loop/ORCHESTRATOR.md`, "native hot-path attribution"), on the monocoque cut plus
   `f1/mono_downstream/hoop`, `f1/grown/blister_skin` and `f1/beam_wing`. At least
   2,000 samples per row. Report per-stage, per-function and top-20 line shares, and
   samples per thread.
4. **Table:** `loop/geomap/perf0/perf0.json` and a short `REPORT.md`: for each row,
   time per stage, Amdahl's bound for parallel R2/R3 (the share spent in loops
   that could run in parallel), and the top 3 hoists by samples.

## Formal model

- **H1 (measured at L2: release wall vs quick wall):** release is at least 1.5× faster
  than the quick 26.1 s.
- **H2 (measured at L2: per-stage share):** R2 + R3 are over 50% of the cut, so
  parallelizing them is worth a packet.
- **H3 (measured at L2: samples by module):** with V6 off, exact arithmetic and the
  homology computation are the largest named costs.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| R2 + R3 > 50% and most of it in per-pair or per-face loops | parallelism is the lever | STAGEPAR-1, with the Amdahl bound as its target |
| one function or line > 25% | a hoist comes first | a mechanical speed packet, then re-measure |
| R6 dominates | the assembly stage is the cost, as it never was with V6 on | profile R6 and report |
| costs differ a lot across rows | the monocoque isn't representative | rank by row count, not by the monocoque |
| no timed run is quiet at both ends | the machine can't give a clean number now | report; do not record a timing |
| a value outside every enumerated class | the map is incomplete | STOP; report |

## Callers

- **Link:** none (measurement). It times `realize_tree`
  (`truck123d/src/realize/mod.rs:93`). There is no production caller.

## Done-when

- 5 release timings for ours and for OCC, each with its busy-check lines.
- The profile covers 4 rows, and `perf0.json` and `REPORT.md` are committed.
- RESULT.json at the worktree root, not committed; ≤ 3 h.
