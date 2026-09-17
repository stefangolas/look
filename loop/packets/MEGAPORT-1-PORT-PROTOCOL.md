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

The packet's front block is the R2 one below (the r1 front block named
truck-evidence as the trait home and is superseded; see the R2
amendment for the recorded SPEC_GAP that forced the move).

## R2 AMENDMENT (orchestrator, 2026-09-17) — port traits live in truck-certified, not truck-evidence

The r1 dispatch stopped SPEC_GAP with hard evidence (ledger, fault
PACKET): truck123d names truck-evidence only TRANSITIVELY (through
truck-certified), Rust cannot name a transitive dependency, and
judgement 5 forbade the manifest amendment that would fix it — the
packet was not implementable as written. The contradiction is resolved
by moving the trait home:

1. The four port traits live in a NEW module
   `vendor/truck/truck-certified/src/megaport.rs` (registered in
   truck-certified's lib.rs). truck123d already depends on
   truck-certified (the CG-BINDING edge), so the funnel can name the
   ports with NO manifest change; the future megastructure impls (CTE
   tangency, ssi_trace, trimclip) implement them in the same crate —
   which is also where they live, so the "traits near their impls"
   property improves. The survey's "traits in truck-evidence" wording
   is amended accordingly; the CG-BINDING evidence-trait convention
   applies to evidence-algebra abstractions, not to funnel-stage
   abstractions.
2. Everything else stands: four ports, default impls = the landed
   inline machinery wrapped (newtype adapters in truck123d), mode
   selection, bit-identical corpus verdicts, no certified-side impls
   shipped, no manifest amendment anywhere.
3. Write set updated: the megaport module and truck-certified's lib.rs
   registration replace the truck-evidence files. Kernel program law is
   honored: the vendor edit happens through this packet's loop, not by
   direct editing.

```yaml
id:          MEGAPORT-1-PORT-PROTOCOL
contract:    [MEGAPORT-1-PORT-PROTOCOL]
class:       design
crates:      [truck-certified, truck123d]
depends_on:  []
write_allow:
  - vendor/truck/truck-certified/src/megaport.rs
  - vendor/truck/truck-certified/src/lib.rs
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

## R3 AMENDMENT (orchestrator, 2026-09-17) — scope split for parallel dispatch

The r2 scope routes the funnel's call sites through the ports
(`bd_bridge.rs` edits), which serializes MEGAPORT-1 behind every kernel
packet on the rows-constructing critical path (2K holds bd_bridge.rs
now). Owner directive: start MEGAPORT-1 now. The scope splits:

- **THIS packet (r3) — the parallelizable core**: the four port traits
  in `truck-certified/src/megaport.rs`, the lib.rs registration, and
  the dispatch-resolution suite (a TEST-ONLY second impl proves the
  ports dispatch). The default impls are exercised through the ports
  directly at the unit level; the funnel's call sites are NOT yet
  routed. bd_bridge.rs and atlas/mod.rs are REMOVED from the write
  set. The corpus bit-identical requirement moves to MEGAPORT-1b.
- **MEGAPORT-1b (booked, tiny)**: route the funnel's call sites
  through the ports (the few-line diff), re-verify corpus
  bit-identity, land after the LP-ADM-2 chain's current kernel packet.
  Same contract, no re-litigation.

```yaml
id:          MEGAPORT-1-PORT-PROTOCOL
contract:    [MEGAPORT-1-PORT-PROTOCOL, MEGAPORT-1B-ROUTE]
class:       design
crates:      [truck-certified, truck123d]
depends_on:  []
write_allow:
  - vendor/truck/truck-certified/src/megaport.rs
  - vendor/truck/truck-certified/src/lib.rs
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

cargoq shim; H-3 same-line opt-outs; no `corpus/ttc/**` edits. The new
vendor module `truck-certified/src/megaport.rs` carries
`#![deny(clippy::unwrap_used)]` (the H-1 rule for new vendor modules;
module-level justified allows only where the landed convention already
carries them). No `vendor/truck/**` edits outside the write-allowed
`megaport.rs` + `lib.rs` registration line. Adapt to the LANDED
representation and record the adaptation. If a port's boundary type cannot be stated without
naming a truck123d or certified type, STOP and record — that is an F1
admission-correspondence finding, an owner adjudication, not a worker
workaround.
