# WORK PACKET TOPO-E4-ENTRY — wire the e4 proposal arm into the R-leaf dovetail entry

Status: **READY (dependency-gated on TOPO-T3-P2-G1's landing; write sets clash)**.
Theory of record: `docs/RECURSIVE_TOPOLOGY_SPEC.md` section 8 item 7 and the
E4-FLOATARM landing (choose-then-verify; the proposal arm is soundness-neutral).
The measured gap (TOPO-E4-FLOATARM falsifying comparison, recorded in the
ledger): the e4 float-Newton proposal arm engages ONLY on the gate-bypass class
89/119 (16620/14960 proposals, 100% converged); the R-leaf pairs
105/147/108/144 show proposals = 0 — their R leaves enter the dovetail through
`interior_critical_seeds` with K-tagged reordered directions, and that entry
path never reaches the e4 arm. This packet is the mechanical wire.

## Segments

1. Trace the R-leaf entry: from `recursive_gate_partition`'s Residual verdict
   through the `interior_critical_seeds` interface into the per-direction
   dovetail; identify where the bypass-class path invokes `e4_propose` and
   why the R-leaf path does not (cite file:line for both paths).
2. Wire the e4 proposal arm at the shared proposal site so BOTH entries
   propose identically (same iteration constants, same acceptance thresholds;
   direction order still C1-canonical). The Krawczyk acceptance path is
   untouched.
3. Census: `e4_proposals_by_entry` (gate-bypass vs R-leaf counts) — new named
   fields, append-only key order.
4. Acceptance: the f1/monocoque census recipe, 2 runs, bit-identical counters
   excluding wall-clock. The falsifying comparison: R-leaf pairs
   105/147/108/144 must show nonzero proposals in both runs (matching the
   bypass class's revived behavior) OR the packet records FAILED_FITNESS
   honestly — if proposals flow and Krawczyk still does not close, that is
   the certified-radius question, recorded, not hidden.

## Hard constraints

- The certified interval path is untouched; this is float/proposer wiring only
  (soundness-neutral, choose-then-verify). Determinism: canonical order, no
  wall clock in counters. cargo via cargoq; ASCII prints.

## Done-when

1. fmt green; lib check green; new tests in `lp_topo_e4_float` (or a small
   `lp_topo_e4_entry` suite): the R-leaf entry proposes on a synthetic
   residual fixture; the bypass path is unchanged (regression assertions on
   the landed counters).
2. Scoped landed suites green: lp_gate1_recursive, lp_topo_e4_float,
   lp_topo_s1_dodge, lp_topo_t3_p2_g1, lp_topo_local_m12.
3. The acceptance census committed as `loop/results/TOPO-E4-ENTRY-ACCEPT.json`
   with the falsifying comparison stated.
4. RESULT.json AT THE WORKTREE ROOT. COMMIT BEFORE writing RESULT.json.

```yaml
id:          TOPO-E4-ENTRY
contract:    [TOPO-E4-ENTRY]
class:       mechanical
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-T3-P2-G1]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_topo_e4_entry.rs
  - docs/RECURSIVE_TOPOLOGY_SPEC.md
read_allow:
  - loop/results/TOPO-E4-FLOATARM-ACCEPT.json
  - docs/RECURSIVE_TOPOLOGY_SPEC.md
tests_required: [truck123d/tests/lp_topo_e4_entry.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn interior_critical_seeds' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'e4_newton_proposals' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn dovetail_directions' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn recursive_gate_partition' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 18, ctx_tokens: 70000}
```
