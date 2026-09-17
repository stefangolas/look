# WORK PACKET WAVE-3-EXTRACTION-ARM — the swept-cell extraction arm for the eight pre-census rows

Per the landed WAVE-3-DISCRIMINATOR (verdict **H1 for both
representative rows**, results filed): the eight pre-census rows
(f1/corner_fl, corner_fr, corner_rl, corner_rr, hypercar/details,
hypercar/hinge, hypercar/powertrain, hypercar/suspension_front) refuse
because the cell table ADMITS their funnel-carrier pairs but the
extraction stage has NO ARM to build the swept-cell cross-section
envelopes. The refusal is honest; the fix is the missing primitive.
This packet implements the extraction arm for the corpus's measured
sweep classes and re-probes the eight rows.

Scope guard: ~300-500 production LOC.

```yaml
id:          WAVE-3-EXTRACTION-ARM
contract:    [WAVE-3-EXTRACTION-ARM]
class:       design
crates:      [truck123d]
depends_on:  [WAVE-3-DISCRIMINATOR]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/wave3_extraction_arm.rs
read_allow:
  - loop/results/WAVE-3-DISCRIMINATOR.json
  - loop/results/TANGENCY-PREMISE-CENSUS.json
  - docs/CONTACT_ATLAS_SPEC.md
tests_required: [truck123d/tests/wave3_extraction_arm.rs]
anchors:
  - {id: A1, min: 30, cmd: "grep -cE 'ExtractionUnavailable' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn candidate_pair_verdict' truck123d/src/bd_bridge.rs"}
budget:      {turns: 40, ctx_tokens: 130000}
```

## Pre-made judgements

1. **The discriminator's evidence leads.** The RESULT's recorded trace
   excerpts name the exact extraction path and the carrier classes of
   the two representative rows; the arm is written for THOSE classes,
   not for a general sweep theory. Re-read the discriminator results
   before the survey of the extraction site.
2. **The survey of the extraction site comes first** (the reuse rule):
   the extraction stage's existing arms, the landed CFP/construct
   machinery (`construct/`, `cfp/`), and the capability matrix are
   checked for a reusable extraction path BEFORE any new code. The
   RESULT records what was considered. The megastructure disposition
   rule applies: a landed module that already builds the envelope is
   wired, not reimplemented.
3. **Unsupported classes still refuse typed.** The arm covers the
   measured corpus classes; a class the arm cannot build refuses
   `ExtractionUnavailable` exactly as today (the negative test is
   load-bearing — the 101-style approximation temptation is the fault
   mode this kernel exists to refuse).
4. **The eight rows are the acceptance set**: after the arm lands, each
   row's census is re-run (staged release pyd, LOOK_TRACE, serial door
   probes) and the row either reaches the instrumented stages (its
   blocker moves downstream into the measured wave structure) or the
   typed refusal names the next missing piece. No row is forced.
5. **Determinism and budget honesty** as throughout the chain; walls
   recorded; no silent truncation.

## Done-when

1. check/fmt green; the new suite green on BOTH dev and
   `--profile quick`.
2. `truck123d/tests/wave3_extraction_arm.rs` green (NEW FILE): the arm
   builds the envelope for the measured classes on synthetic fixtures;
   an unsupported class refuses typed; determinism across runs.
3. Existing suites green unmodified.
4. **Corpus re-probe** (staged release pyd, serial, LOOK_TRACE): the
   eight rows' census status recorded — expected honest shape: the
   rows reach the instrumented stages (candidate_ssi lines appear) or
   the typed refusal names the next blocker. SCOPE CAVEAT (owner
   wording): the arm covers the COMMON admission/extraction blocker of
   the eight rows; it does not by itself prove all eight construct —
   downstream blockers (membership class, carrier quirks) may remain
   and are recorded per row, not explained away. `f1/cockpit`
   unregressed (bit-identical).
5. `cargo clippy -p truck123d --lib --locked` clean on the diff.
6. `RESULT.json` at the worktree root. **COMMIT BEFORE RESULT.**

## House rules

cargoq shim; H-3 same-line opt-outs; no `vendor/truck/**` or
`corpus/ttc/**` edits; door runs serial, never concurrent; determinism
discipline. The reuse survey (judgement 2) is a done-when artifact —
a RESULT that ships new extraction code without recording what landed
machinery was considered is a packet fault.
