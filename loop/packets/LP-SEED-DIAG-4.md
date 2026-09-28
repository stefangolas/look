# WORK PACKET LP-SEED-DIAG-4 — why does the probe ledger drain empty on the production path? (minimal discriminators)

Status: **READY** (authored 2026-09-27 at HEAD efeac9a5). Class: diagnosis
(forensics). The LP-SEED-DIAG-3-CENSUS bounded a contradiction: the
production `e4_propose` call site (characteristic.rs:7191, the ONLY one)
answered 9,720 times; the probe push sits 16 lines later (7207-7211); the
arm ran (the per-pair emission lines printed); no rayon exists in the
module — yet the ledger drains `probes=0` on all 233 pairs, deterministically,
across two census runs, while every fixture passes via the test hook.
Static analysis is exhausted; this packet instruments the three surviving
hypotheses so ONE corpus run decides among them.

## The three hypotheses (mutually exclusive on the readings)

- **H-THREAD:** pushes execute but land on a different thread's thread-local
  than the drain reads (a thread-identity mismatch under the rayon pair
  pool or the release-only gate path).
- **H-FLAG:** the push site executes with `seed_probe_diag_on()` FALSE on
  the production thread — the arm state does not reach the site (an
  intervening disarm, a nested scope, or the env check differing between
  the arm site and the push site).
- **H-PATH:** `solve_direction_inner` is NOT the function the corpus row's
  direction solves run through — the 9,720 E4 answers come from a site
  this packet's forensics has not found (the release-only
  `recursive_gate_partition` machinery is the prime suspect: it is
  `#[cfg(not(test))]`, so no fixture has ever executed it).

## Design (pre-made — discriminators only, nothing consumed)

1. **Global push counters (AtomicU64, process-wide, thread-independent).**
   At the push site: `SEED_PROBE_SITE_REACHED` (incremented unconditionally
   when the loop body reaches the push), `SEED_PROBE_PUSH_OK` (flag was on,
   push executed), `SEED_PROBE_FLAG_OFF` (flag was off). Emitted in the
   per-pair `seed_probe_diag` line as `site=<n> ok=<n> flagoff=<n>`, drained
   via the same per-pair delta pattern. Readings:
   - `site=0` → H-PATH (the site is never reached; next forensics: the gate
     path's own proposal loop).
   - `site>0, flagoff>0, ok=0` → H-FLAG (the arm state does not reach the
     site; the delta between arm thread and push thread is recorded by (2)).
   - `ok>0` while the drained `probes` stay 0 → H-THREAD (the push lands on
     a foreign thread-local; the fix is a per-job/atomic drain).
2. **Thread identity.** The arm site records
   `std::thread::current().id()` (as u64 hash) into the pair emission line
   (`arm_thread=<n>`), and the push site records the pushing thread id into
   each record (`push_thread=<n>`). Same-thread confirmed/refuted
   numerically.
3. **Path probe.** Additive counters on the interior-solve entries:
   `sdi_calls` (solve_direction_inner invocations), `entries_over_domain`,
   `entries_whole_cell`, `gate_partitions` (recursive_gate_partition
   entries), emitted in the same per-pair line. This directly answers
   whether the corpus row's direction solves traverse the instrumented
   function at all, and through which of the two interior entries.
4. **Same discriminators for the origin fold.** `ORIGIN_INC_TOTAL` /
   `ORIGIN_FOLD_TOTAL` atomics at the increment site and the fold site,
   emitted on the `origin_diag` line (`inc=<n> fold=<n>`): distinguishes
   "increments never fire" from "the fold misses them".
5. **No behavior change.** Atomics and fields only; unarmed runs
   byte-identical; nothing consumed (Theorem 19 posture).

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green; qtest green.
2. Fixtures in `tests/lp_seed_diag4.rs`: (i) the H-THREAD discriminator
   reads ok>0 with drained>0 when armed on one thread; (ii) `flagoff`
   increments when the ledger is disarmed with the site reached; (iii)
   `sdi_calls`/`gate_partitions` count on the synthetic pair through the
   production entry; (iv) unarmed runs byte-identical.
3. The artifact `loop/results/LP-SEED-DIAG-4.json` states which hypothesis
   the fixtures leave open — the corpus run (booked, cancel OFF) decides.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.

```yaml
id:          LP-SEED-DIAG-4
contract:    [LP-SEED-DIAG-4]
class:       diagnosis
crates:      [truck123d]
needs:       []
depends_on:  [LP-SEED-DIAG-3]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_seed_diag4.rs
  - probe_out/
  - loop/results/LP-SEED-DIAG-4.json
read_allow:
  - loop/results/LP-SEED-DIAG-3-CENSUS.json
tests_required: [truck123d/tests/lp_seed_diag4.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn solve_direction_inner' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn push_seed_probe' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn seed_probe_diag_on' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn gate_diag_mut' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn interior_critical_seeds_over_domain' truck123d/src/atlas/characteristic.rs"}
  - {id: A6, min: 1, cmd: "grep -cE 'fn recursive_gate_partition' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 20, ctx_tokens: 90000}
```
