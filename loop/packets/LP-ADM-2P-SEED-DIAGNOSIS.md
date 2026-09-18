# WORK PACKET LP-ADM-2P-SEED-DIAGNOSIS — why did the seed stage refuse 179/179 real monocoque transversal pairs?

Measurement packet with a minimal instrumentation slice. The
MONOCOQUE-CENSUS-PROBE (loop/results/MONOCOQUE-CENSUS-PROBE.json, HEAD
f3aadabe) measured the first complete census on real monocoque geometry:
SSI classified 179 transversal pairs (0 refused, 495 fragments), then the
2N2/2N3 seed stage certified 0 of 179 (`seed_refused=179,
critical_seeds=0`). The aggregate trace does not say WHY each pair refused.
The per-pair typed refusal already exists (`TubeRefusal::Seed
(characteristic::SeedRefusal)`, `SeedRefusal::code()`); this packet emits
the refusal-code distribution and per-pair budget counters, then measures
the real corpus row through the door and records the diagnosis.

Scope guard: ~150-300 production LOC (instrumentation only — no algorithm
changes, no certificate changes).

```yaml
id:          LP-ADM-2P-SEED-DIAGNOSIS
contract:    [LP-ADM-2P-SEED-DIAGNOSIS]
class:       measurement
crates:      [truck123d]
needs:       []
depends_on:  []
write_allow:
  - truck123d/src/bd_bridge.rs
  - loop/scripts/seed_refusal_diagnosis.py
  - loop/results/LP-ADM-2P-SEED-DIAGNOSIS.json
  - truck123d/tests/lpadm_2p_seed_diagnosis.rs
read_allow:
  - loop/results/MONOCOQUE-CENSUS-PROBE.json
  - loop/results/LP-ADM-2N2-CHARACTERISTIC-SEEDS.json
  - loop/results/LP-ADM-2N3-TANGENT-TUBE-WIRING.json
tests_required: [truck123d/tests/lpadm_2p_seed_diagnosis.rs]
anchors:
  - {id: A1, min: 17, cmd: "grep -cE 'SeedRefusal' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 4, cmd: "grep -cE 'seed_refused' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'trace_projection' truck123d/src/bd_bridge.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

## Instrumentation judgements (what to emit, nothing more)

1. **Refusal-code histogram**: extend the census with a per-code counter
   map over `SeedRefusal::code()` (the 2N2 refusal vocabulary — budget
   exhaustion, containment failure, direction exhaustion, rank floor, ...)
   printed in the `trace_projection` line as `seed_codes={code=count,...}`.
   Counting is per transversal pair; order-stable (BTreeMap) for
   determinism.
2. **Per-pair budget counters**: for each refused pair record (candidate
   index, dovetail directions tried, proposal boxes evaluated, Krawczyk
   accept attempts) — the data that separates MECHANISM (a) coarse
   proposals from (b) budget exhaustion from (c) evaluation defect. Emit
   as a second trace line `seed_diag candidate=<idx> code=<code>
   directions=<n> proposals=<n> accepts=<n>` — door stderr captures it.
3. **NO behavior changes**: the certificate path, thresholds, and refusal
   semantics are untouched. If a fix looks obvious mid-run, STOP and record
   it — the fix is 2N2-r2's, adjudicated on this packet's evidence.
4. **Measurement script** (`loop/scripts/seed_refusal_diagnosis.py`): the
   2B recipe exactly as the strays probe and census probe used — release
   build -p truck123d, cdylib staged as truck123d.pyd, serial door run from
   corpus/ttc, LOOK_TRACE=1, 600 s diagnostic cap (the 120 s ceiling is not
   the question here), f1/monocoque. Parse the WHOLE stdout (pretty-printed
   multi-line JSON), capture stderr trace lines, extract the histogram +
   per-pair lines, write loop/results/LP-ADM-2P-SEED-DIAGNOSIS.json with:
   wall time, the full counter set, the refusal-code histogram, the per-pair
   table, and the three candidate mechanisms marked CONFIRMED/REFUTED/
   UNRESOLVED each with its evidence. Record determinism of the counters
   across TWO runs (the census probe's single-sample caveat).
5. **Test**: the synthetic 2N2 bump/transversal fixtures drive the histogram
   emission (a known mix of codes asserted); the suite proves the
   instrumentation, the script proves the corpus measurement.
6. **H-1 policy**: no unwrap/expect/panic in the diff.

## Done-when

1. `cargo fmt --all -- --check` exit 0; `cargo check -p truck123d --locked
   --all-targets` green with RUST_MIN_STACK=134217728 and -j 1.
2. New suite green on BOTH profiles; existing suites green unmodified
   (lpadm_2n1 7/0, lpadm_2n2 8/0, lpadm_2n3 7/0, and the 2h/2i/2j/2k/2l/2m/
   chart_inclusion/cover list).
3. clippy: only the 5 recorded pre-existing bd_bridge warnings; clean on the
   diff.
4. `loop/results/LP-ADM-2P-SEED-DIAGNOSIS.json` exists with the histogram,
   the per-pair table, the mechanism adjudications, and two-run determinism
   data; the script is committed and re-runnable by command.
5. RESULT.json at the worktree root AFTER the code commit.

## Stop conditions

- `anchor_mismatch`: any measured anchor below its min — STOP, record counts.
- `refusal_not_reached`: if the door run cannot reproduce the census state
  (candidate/transversal counts differ from the probe's 233/179 beyond
  documented nondeterminism), STOP and record the delta — the census
  determinism question then takes priority over the seed question.
- `obvious_fix`: if the emitted data makes a fix self-evident, STOP anyway —
  record the proposed fix as adjudication input; never fold a certificate
  change into a measurement packet.
- `existing_suite_regression`: any listed suite failing — STOP.
