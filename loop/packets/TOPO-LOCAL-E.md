# WORK PACKET TOPO-LOCAL-E — coverage-aware ledger parity (LEDGER-2)

Theory: docs/TOPO_LOCAL_THEORY.md §5 A4 (Proposition 5.2). Spec/contracts: §2-E.

```yaml
id:           TOPO-LOCAL-E
contract:     [TOPO-LOCAL-E]
class:        design
crates:       [truck123d]
needs:        []
depends_on:   [TOPO-LOCAL-C]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_topo_local_e.rs
read_allow:
  - docs/TOPO_LOCAL_SPEC.md
  - docs/TOPO_LOCAL_THEORY.md
tests_required: [truck123d/tests/lp_topo_local_e.rs]
anchors:
  - {id: A1, min: 2, cmd: "grep -cE 'struct ComponentLedger' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn ledger_observe_leaf' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn finish' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 15, cmd: "grep -cE 'tentative' truck123d/src/atlas/characteristic.rs"}
budget:       {turns: 22, ctx_tokens: 75000}
```

## The change

The ledger's parity invariant fires on non-terminal neighbourhoods: a
refused/unresolved leaf breaks its neighbours' incident quotas and
manufactures a `ParityViolation` that is not a topology fact (observed live:
candidate 0, `parity_violations=1`). Make the ledger coverage-aware:

1. **Three component states**: `Complete` (I(c) = Q(c) ∧ parity holds ∧
   U(c) = 0), `Tentative` (otherwise, parity holding), `Violation`
   (I(c) > Q(c), or U(c) = 0 ∧ parity fails). `ComponentLedger` gains the
   U(c) counter — the number of incident regions not yet terminal — routed
   from the leaf outcomes in `seed_pair_over_leaves_configured`
   (characteristic.rs:1949-1970: certified / excluded-certified / refused).
2. **Only Complete retires regions** (Phase C consumes this). ParityComplete
   alone justifies nothing: an undiscovered arc through a non-terminal region
   adds two incidences and leaves parity unchanged (Proposition 5.2).
3. **Events in ≺ order** at the end of each batch (union-find merge across
   interfaces unchanged; parent-owned roots from Phase D count as one
   incidence).
4. **ACCEPTANCE CHECK (the candidate-0 datum)**: the observed
   `parity_violations=1` reclassifies to `Tentative` ONLY IF U(c) > 0 at the
   moment it fired. The suite must verify this on the candidate-0-class
   fixture; if U(c) = 0 at that moment, the violation is GENUINE — STOP and
   record: the invariant itself needs adjudication before this phase lands
   (do not suppress a real violation to get green).
5. The landed `LedgerRefusal::ParityViolation` type and the
   `completeness_invariant_refuses_a_parity_violation` test semantics change
   under the new rule — sanctioned counter/test amendment, recorded inline
   (the refusal now requires U(c) = 0 as a premise).

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the queue
shim). Do not invoke cargo by absolute path; do not unset the shim. Float
comparison epsilons in tests need `// H-3` ON THE SAME LINE. Write
RESULT.json AT THE WORKTREE ROOT. COMMIT BEFORE writing RESULT.json.
`vendor/truck/**` is off-limits. No unwrap/expect outside tests. The ledger
stays verdict-neutral: a state change must never alter a SeedSet — counters
and the loud `finish()` refusal are the only outputs.

## Done-when

1. fmt / check -p truck123d --all-targets / clippy -p truck123d --lib green.
2. New suite lp_topo_local_e.rs green: (a) a component with a refused
   incident region is Tentative, not Violation, while U(c) > 0; (b) I(c) >
   Q(c) is Violation regardless of U(c); (c) U(c) = 0 ∧ parity fails is
   Violation; (d) Complete requires all three conditions; (e) the candidate-0
   acceptance check (U(c) > 0) verified on the fixture class; (f) verdict-
   neutrality — SeedSets byte-identical with the new ledger on every fixture.
3. Landed suites lp_topo3_ledger (10) and lp_topo5_subdiv (7) green with the
   sanctioned amendment to the parity-refusal test recorded inline.
4. RESULT.json records the state machine and the candidate-0 check outcome.

## Stop conditions

- `scope_guard`: >250 production LOC — STOP and record.
- `verdict_drift`: any SeedSet change on landed fixtures.
- `genuine_violation`: the candidate-0 check finds U(c) = 0 — STOP, adjudicate.
