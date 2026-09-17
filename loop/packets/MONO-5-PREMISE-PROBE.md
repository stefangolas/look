# WORK PACKET MONO-5-PREMISE-PROBE — does the containment oracle certify at a single point on the all-enclosure carrier class?

Per `docs/MEGASTRUCTURE_CONNECTION_SURVEY.md` P3 and the booked
MONO-5-CERTIFIED-CONTAINMENT row: monocoque/engine_cover refuse
`uncertified_containment` at the per-cell admission consult (measured
twice, most recently at HEAD 51aebfa1). The open question that decides
MONO-5's scope: does the LANDED MEM-1 machinery (`membership::classify_point`
— fresh-direction retries, certified clipping, `MAX_DEPTH`-bounded) certify
a SINGLE-point containment query on the same carrier class that fails
per-cell? If yes, 2E's one-witness-per-region route needs only wiring
(a machinery packet); if no, MONO-5 is new theory (owner adjudication).

This packet is a MEASUREMENT: its only production-code change is
none — the write set is one new test file. The probe runs the oracle
over a synthetic corpus-class fixture and records the certificate vs
refusal distribution honestly.

Scope guard: one new test file, no production edits.

```yaml
id:          MONO-5-PREMISE-PROBE
contract:    [MONO-5-PREMISE-PROBE]
class:       measurement
crates:      [truck123d]
depends_on:  []
write_allow:
  - truck123d/tests/mono5_premise_probe.rs
read_allow:
  - docs/MEGASTRUCTURE_CONNECTION_SURVEY.md
  - loop/results/LP-ADM-2I-CORPUS-CENSUS.json
tests_required: [truck123d/tests/mono5_premise_probe.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'pub fn classify_point' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'pub struct MembershipCertificate' truck123d/src/bd_bridge.rs"}
budget:      {turns: 30, ctx_tokens: 100000}
```

## Pre-made judgements

1. **The probe measures the CLASS, not the exact row.** The corpus rows
   refuse before the membership phase, and their recorded row JSON is
   produced by the corpus tree at runtime (not loadable from rust).
   The fixture is therefore a same-class synthetic: a spline-loft /
   rational-patch solid pair with an ALL-ENCLOSURE tool face (the
   configuration the 2G landing note names as monocoque's honest hard
   case: "B genuinely consumes the arg-extremes"), plus a
   partially-overlapping pair and a disjoint pair as controls.
2. **The measurement records the full distribution, never a pass/fail
   compression**: per query point — certified Inside / certified
   Outside / typed indeterminate (with the refusal code) — over points
   sampled in the tool interior, the tool exterior, near the shared
   boundary, and deep inside the base. Near-boundary and
   grazing-ray cases are expected indeterminates; the informative
   cells are the deep-interior and deep-exterior ones.
3. **Honest reporting**: the RESULT records the distribution table and
   the verdict against the premise. "The oracle certifies single-point
   on this class" is claimed ONLY if the deep-interior/deep-exterior
   cells certify at better than the recorded per-cell consult's
   behavior; any looser claim is a packet fault. No production code
   changes to make the probe pass — a probe edit that weakens the
   oracle is a fault, not a fix.
4. **No oracle modifications.** `classify_point`, `classify_ray`,
   `MAX_DEPTH`, `RETRY_BOUND` are read-only for this packet. If the
   oracle refuses for fixture-construction reasons (malformed rows),
   fix the FIXTURE, not the oracle, and record the adaptation.

## Done-when

1. check/fmt green; the new suite green on BOTH dev and
   `--profile quick`.
2. `truck123d/tests/mono5_premise_probe.rs` green (NEW FILE): the
   fixture builds; the distribution table is recorded in the suite
   output AND in RESULT (per configuration: all-enclosure /
   partial-overlap / disjoint; per region: deep-tool-interior,
   deep-base-interior, deep-exterior, near-boundary).
3. Existing suites green unmodified (test-only write set; nothing else
   may change).
4. `RESULT.json` at the worktree root records the premise VERDICT:
   WIRING (the oracle certifies single-point on this class — MONO-5
   shrinks to a 2E-witness wiring packet) or THEORY (the oracle refuses
   deep-interior/deep-exterior — MONO-5 needs the owner-adjudicated
   derivation), with the distribution as evidence. **COMMIT BEFORE
   RESULT.**

## House rules

cargoq shim; H-3 same-line opt-outs; no `vendor/truck/**` or
`corpus/ttc/**` edits. This packet measures; it does not fix. The
verdict wording above is the contract — a RESULT that claims WIRING
without the deep-cell certifications is a packet fault.
