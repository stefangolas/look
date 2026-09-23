# WORK PACKET LP-DIAG-5-INTRA-PAIR-TIMERS — per-phase wall clocks inside one candidate pair

## Context

TOPO-PROBE-1 answered WHERE the monocoque wall goes at pair granularity (18 hard pairs,
99.9% of seed time) but NOT within a pair: `p4.csv` carries totals only. The recursive
certified gate (booked as TOPO-GATE-1) needs the per-phase split to state its cost model
per the program law (per-op x count = predicted wall, named falsifying counter) and to
confirm the dovetail's Krawczyk attempts are where the seconds actually go. This packet
adds the scoped timers. LP-DIAG-1's pattern, extended one level deeper.

## Scope (exact phase list)

Per candidate pair, accumulated on the pair's rayon thread and merged in candidate order
through the existing `run_pair_census` fold (bd_bridge.rs:19010ff - the same machinery
that already folds the per-pair census; do NOT invent a second merge path):

1. hull-separation gate (the per-pair hull exclusion work)
2. each of the 8 face solves, separately: interval B&B time and node count;
   float-Newton time, proposals and converged count; Krawczyk time and attempts
3. loop-free prune consult time
4. the direction dovetail, PER DIRECTION: contraction time and steps; float-Newton time,
   proposals, converged; Krawczyk certifications attempted and succeeded, time
5. total per pair

Emission: extend the per-candidate `seed_diag` line with
`face_us=... dovetail_us=... contraction_us=... krawczyk_us=... newton_us=... prune_us=... hull_us=...`
and add the aggregate phase split to the `trace_projection` line (new named fields,
existing fields untouched - the census driver ignores unknown heads; it is read but not
modified). Optionally a per-direction breakdown line under `LOOK_TRACE` when it does not
bloat the stream beyond ~40 lines per pair; if it would, aggregate per direction-class
(excluded / attempted / succeeded) instead and record the choice in RESULT notes.

## Hard constraints

1. LOOK_TRACE-gated side-channel only (the LP-DIAG-1 discipline): no production verdict,
   control-flow, or non-trace output change. With the env var unset the build behaves
   exactly as before - evidenced by the scoped suites staying green. No bitwise harness.
2. Timers are the ONLY wall-clock quantities; every counter stays deterministic.
3. Timer overhead must not distort the measurement: read the clock once per phase
   boundary (`Instant::now()` at entry/exit), never per interval op.
4. cargo via the cargoq shim; no unwrap/expect on new paths (H-1); float comparisons in
   the new test file need the same-line `// H-3` opt-out.
5. RESULT.json AT THE WORKTREE ROOT; COMMIT BEFORE writing RESULT.json.

## Done-when

1. `cargo fmt --all -- --check` green; `cargo check -p truck123d --locked --all-targets`
   green.
2. Landed suites scoped green: `cargo test -p truck123d --locked --test lp_topo3_ledger
   --test lp_topo5_subdiv --test lp_topo_local_a --test lp_topo_local_b --test
   lp_topo_local_c --test lp_topo_local_de --test lp_topo_local_m12`.
3. One census run of f1/monocoque (the census_row_driver recipe, ceiling 600, quiet
   machine) whose parsed trace yields a per-phase table for the 18 hard pairs
   (ids: 76,77,78,80,89,105,107,108,112,119,140,144,145,147,178,179,180,181) and the
   CONTROL aggregate. The table lands in RESULT.json notes (phase shares, not just
   totals).

```yaml
id:          LP-DIAG-5-INTRA-PAIR-TIMERS
contract:    [LP-DIAG-5-INTRA-PAIR-TIMERS]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  []
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_diag_5_intra_pair_timers.rs
read_allow:
  - loop/scripts/census_row_driver.py
  - loop/results/TOPOLOCAL-DIAG-silence-monocoque.json
  - docs/DIAGNOSTICS.md
tests_required: [truck123d/tests/lp_diag_5_intra_pair_timers.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn run_pair_census' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'seed_diag' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'trace_projection' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn contract_square4' truck123d/src/atlas/characteristic.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn boundary_seeds_inner' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 22, ctx_tokens: 70000}
```
