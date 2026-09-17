# WORK PACKET WAVE-3-DISCRIMINATOR — classify the pre-census refusals on the swept-cell rows

Per `docs/MEGASTRUCTURE_CONNECTION_SURVEY.md` P3-analog and the booked
CORPUS-WAVE-3-EXTRACTION row: 8 rows refuse BEFORE the instrumented
stages (f1/corner_fl, corner_fr, corner_rl, corner_rr, hypercar/details,
hypercar/hinge, hypercar/powertrain, hypercar/suspension_front —
recorded in `loop/results/TANGENCY-PREMISE-CENSUS.json`). The
three-way question was posed weeks ago and never run:

- **H1 — missing extraction arm**: the cell table ADMITS the pair
  (facade.rs:216 admits every funnel-carrier pair) but the extraction
  stage cannot build the swept-cell cross-section envelopes (honest
  typed refusal; the fix is a real extraction primitive).
- **H2 — sweep-domain representation mismatch**: a LOFT-1-shaped
  unification problem in a new costume (two operands' recorded sweep
  sections disagree; the fix is a normalization law).
- **H3 — mislabeled refusal**: the MEM-3 class — the named stage is not
  the failing stage (the fix is a re-route, possibly trivial).

This packet runs the discriminator on TWO representative rows — one f1
(`f1/corner_fl`) and one hypercar (`hypercar/powertrain`) — and records
the stage-attributed verdict. MEASUREMENT ONLY: no kernel code changes.

Scope guard: one driver script + one results file; no source edits.

```yaml
id:          WAVE-3-DISCRIMINATOR
contract:    [WAVE-3-DISCRIMINATOR]
class:       measurement
crates:      [truck123d]
depends_on:  []
write_allow:
  - loop/scripts/wave3_discriminator.py
  - loop/results/WAVE-3-DISCRIMINATOR.json
read_allow:
  - loop/results/TANGENCY-PREMISE-CENSUS.json
  - docs/CONTACT_ATLAS_SPEC.md
tests_required: []
anchors:
  - {id: A1, min: 8, cmd: "grep -cE 'E_UNSUPPORTED_ENVELOPE' loop/results/TANGENCY-PREMISE-CENSUS.json"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn candidate_pair_verdict' truck123d/src/bd_bridge.rs"}
budget:      {turns: 30, ctx_tokens: 100000}
```

## Pre-made judgements

1. **The probe is serial, fresh python per row, staged release pyd**
   (the 2B recipe: `cargo build --release -p truck123d --locked`,
   `target/release/truck123d.dll` staged as `truck123d.pyd` on
   PYTHONPATH/PATH; LOOK_TRACE=1; LOOK_DOOR_TIMEOUT=600 for the probe
   — the extended ceiling is diagnostic only and recorded as such; the
   production 120 s verdict is quoted separately from the run without
   the extension).
2. **The discriminator reads the FULL trace, not just the last line**:
   which stage emits the refusal (facts / admission consult /
   extraction), which carrier pair and arm, what the recorded operands'
   section structures look like (count, planarity, closed-ness where
   recorded), and whether the refusal compares two well-formed
   sections (H2), fires from an arm-absent path (H1), or originates
   upstream of the named stage (H3).
3. **Both rows must reach the same verdict class for one wave packet to
   cover them; divergent verdicts are recorded per row** and the wave
   splits accordingly. No forcing.
4. **No oracle or funnel modification.** This packet measures; a probe
   edit that changes any refusal is a fault.

## Done-when

1. The driver script is committed at `loop/scripts/wave3_discriminator.py`
   and runs both rows end to end.
2. `loop/results/WAVE-3-DISCRIMINATOR.json` records, per row: the full
   stage attribution, the carrier pair, the trace excerpts backing the
   verdict, and the H1/H2/H3 verdict (per row).
3. `RESULT.json` at the worktree root states the wave verdict and the
   next packet's shape (extraction arm / normalization law / re-route)
   with the evidence. **COMMIT BEFORE RESULT.**

## House rules

cargoq shim; door runs serial, never concurrent; no `vendor/truck/**`
or `corpus/ttc/**` edits; PYTHONIOENCODING=utf-8 for any cargo output
piping. The verdict wording is the contract — an H-verdict without the
trace excerpt backing it is a packet fault.
