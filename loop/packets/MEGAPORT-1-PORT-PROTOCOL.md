# WORK PACKET MEGAPORT-1-PORT-PROTOCOL — the stage ports between the admission funnel and the certified megastructure

Per `docs/MEGASTRUCTURE_CONNECTION_SURVEY.md` P1 (gaps F1, M1): the
admission funnel (bd_bridge + the truck123d atlas chain) and the
certified megastructure (truck-certified: CTE tangency, ssi_trace,
kernel, formal) are two engines with no shared contract. This packet
creates the CONTRACT layer only: stage ports as traits in
truck-evidence, the landed funnel machinery as the default
implementations, explicit mode selection, zero behavior change. No
megastructure impl ships in this packet — this is the wall-socket, not
the appliances (P4/P5 are separately booked and premise-gated).

Scope guard: ~300-500 production LOC.

```yaml
id:          MEGAPORT-1-PORT-PROTOCOL
contract:    [MEGAPORT-1-PORT-PROTOCOL]
class:       design
crates:      [truck-evidence, truck123d]
depends_on:  []
write_allow:
  - truck-evidence/src/megaport.rs
  - truck-evidence/src/lib.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/mod.rs
  - truck123d/tests/megaport_protocol.rs
read_allow:
  - docs/MEGASTRUCTURE_CONNECTION_SURVEY.md
  - docs/CONTACT_ATLAS_SPEC.md
  - docs/LP_ADM_1A_TOPOLOGY_ADDENDUM.md
  - loop/results/LP-ADM-2I-CORPUS-CENSUS.json
tests_required: [truck123d/tests/megaport_protocol.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn candidate_pair_verdict' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'pub fn project_pair' truck123d/src/atlas/trace_march.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'pub trait ContactSystem' truck123d/src/atlas/chart_inclusion.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'pub fn contact_cover' truck123d/src/bd_bridge.rs"}
budget:      {turns: 40, ctx_tokens: 130000}
```

## Pre-made judgements

1. **Trait home and type direction.** The ports live in
   `truck-evidence` (the CG-BINDING precedent: traits in evidence,
   impls in certified, consumers in truck123d). Every boundary type is
   therefore an evidence-level abstraction — the ports are generic over
   abstract surface-pair / point / box contracts, never over
   truck123d's `Patch`/`VolumeRow` (certified cannot name them) and
   never over certified's carrier types (truck123d cannot depend on new
   certified surfaces without a manifest amendment, which this packet
   does NOT make).
2. **Four ports, one per measured stage** (the section-35 stage list,
   not more):
   (a) `PairSsiPort` — per-pair certified verdict + fragment evidence
       (the 2A/2B census stage; the CTE tangency arm is its future
       second impl);
   (b) `ProjectionPort` — pair contact reduction -> chart coverage ->
       marched traces -> fragments (the 2H/2I stage; `ssi_trace` is its
       future second impl);
   (c) `MembershipWitnessPort` — one certified containment witness at a
       certified point (the 2E/MONO-5 stage; `kernel::trimclip`-class
       machinery is a future impl);
   (d) `TrimClassPort` — certified point/arc vs trim-loop
       classification (the consult stage).
   The abstract input contracts reuse the landed interval-evaluation
   discipline: every port method takes boxes/points and returns
   outward-rounded enclosures or typed refusals — no floats cross a
   port naked.
3. **Default impls are the landed machinery, wrapped.** truck123d
   provides the default impl of every port from its existing inline
   functions (newtype adapters; the existing functions are NOT moved or
   rewritten). The funnel's call sites route through the ports via a
   process-level mode (env/config, the material-mode precedent)
   defaulting to the inline impls. Bit-identical corpus behavior is a
   done-when, not an aspiration.
4. **Registration follows the recorded adaptation**: any atlas/module
   registration needed for the adapters is `#[cfg(not(test))]` (the
   2H/2I precedent so the `#[path]` spine harnesses stay unmodified).
5. **No megastructure impl, no manifest amendment.** truck-certified
   implements nothing in this packet; the dependency graph is unchanged
   (the survey's F1 admission-correspondence lemma is a separate,
   later packet). A port with exactly one impl is the deliverable.
6. **Determinism and LOOK_TRACE discipline carry through the ports**:
   mode selection is process-stable, port dispatch is static
   (monomorphized generics, no dyn in the hot path), and every port
   call site keeps its existing trace counters.

## Done-when

1. check/fmt green; the new suite green on BOTH dev and
   `--profile quick`.
2. `truck123d/tests/megaport_protocol.rs` green (NEW FILE):
   (a) each port resolves to its default (inline) impl under the
       default mode and to the same outputs under an explicit
       alternate-mode request routed to a TEST-ONLY second impl
       (proving dispatch, not shipping one);
   (b) the funnel's corpus verdict path is bit-identical through the
       ports: a synthetic row set's admission/facts outputs are equal
       port-routed and direct-called;
   (c) refusals cross ports as typed values (the evidence-level refusal
       vocabulary maps losslessly to the funnel's codes — a round-trip
       property test);
   (d) existing suites green unmodified (the `#[path]` harness set).
3. `cargo clippy -p truck123d --lib --locked` and
   `cargo clippy -p truck-evidence --lib --locked` clean on the diff.
4. The corpus census is re-run on one row (`f1/monocoque`, staged pyd,
   LOOK_TRACE) and the trace counters are identical to
   `loop/results/LP-ADM-2I-CORPUS-CENSUS.json`'s recorded values — the
   bit-identical evidence at corpus scale.
5. `RESULT.json` at the worktree root. **COMMIT BEFORE RESULT.**

## House rules

cargoq shim; H-3 same-line opt-outs; no `vendor/truck/**` or
`corpus/ttc/**` edits; adapt to the LANDED representation and record
the adaptation. If a port's boundary type cannot be stated without
naming a truck123d or certified type, STOP and record — that is an F1
admission-correspondence finding, an owner adjudication, not a worker
workaround.
