# WORK PACKET CT-500-INTEGRATION — the Wave 4 acceptance battery at the composed HEAD

Build-spec Wave 5. One obligation: the whole Contact Atlas program composes and passes its acceptance battery at the integrated HEAD. Per the one-verify amendment this is the program's authoritative verification event: every wave's devices compose through CT-210/220/310 integration onto the certified boolean funnel, and the battery measures what the program promised — typed-refusal coverage, certified volumes with brackets, and the 120 s owner ceiling on the R4 corpus rows.

```yaml
id:          CT-500-INTEGRATION
contract:    [CT-500-INTEGRATION]
class:       design
crates:      [truck123d]
depends_on:  [CT-000-ATLAS-CONTRACT-SHIM]
needs:       [CT-400-TRANSVERSALITY-MARGIN, CT-401A-CHART-INCLUSION, CT-401B-CHART-EXCLUSION, CT-402A-CHART-COVER, CT-402B-CONTINUATION-CLOSURE, CT-402C-PROJECTION-COVERAGE-JUNCTIONS, CT-403A-DERIVATIVE-ENCLOSURES, CT-403B-APPROXIMANT-REMAINDER, CT-403C-TUBE-FLUX-BOUND, CT-403D-TUBE-K3-UPGRADE, CT-404-ARRANGEMENT, CT-405A-RESOLVED-FLUX-POLY, CT-405B-RESOLVED-FLUX-RATIONAL, CT-406-ISOLATED-EVENTS]
write_allow:
  - truck123d/tests/atlas_acceptance.rs
  - docs/CONTACT_ATLAS_WAVE_MANIFEST.md
read_allow:
  - docs/CONTACT_ATLAS_SPEC.md
  - docs/CONTACT_ATLAS_BUILD_SPEC.md
  - docs/THEORY_GAPS_ADMISSION_CONTACT.md
tests_required: [truck123d/tests/atlas_acceptance.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE '\\bmod atlas\\b' truck123d/src/lib.rs"}
  - {id: A2, min: 3, cmd: "grep -cE 'Resolved|NoPositiveAreaOverlap' truck123d/src/atlas/cosupport.rs"}
budget:      {turns: 60, ctx_tokens: 160000}
```

needs are the full Wave 4 set - this packet dispatches only when the
wave composes. Anchors measured 2026-09-15; re-measure at dispatch.

## Pre-made judgements

1. The battery is the R4 corpus rows plus the program's own fixture
   kit: every formerly CEILING/TYPED-REFUSAL row the program claimed to
   unlock must produce a certified volume with a bracket, at the 120 s
   ceiling. A row that still refuses types honestly — the battery
   RECORDS the refusal, and the wave manifest states which classes
   remain.
2. The wave manifest (this packet's second deliverable) records: base
   SHAs, packet commit SHAs, integration amendments, verifier version,
   final integrated SHA — per the build-spec's manifest discipline.
3. No tolerance is introduced at integration. If two wave devices
   disagree at a seam, the disagreement is a defect to attribute (per
   the wave-mode discipline), never a threshold to widen.

## Done-when

1. `cargo test -p truck123d --test atlas_acceptance --locked` green:
   the R4 unlocked rows certify volumes within brackets under the
   ceiling; the refusal taxonomy is recorded; determinism holds across
   two full battery runs.
2. fmt clean; clippy clean; the wave manifest complete.
3. `RESULT.json` AT THE WORKTREE ROOT with the battery table: row,
   prior verdict, new verdict, runtime, bracket width.
