# WORK PACKET TOPO-ATLAS-A2 — region witnessing in parameter space (contact-atlas Parts VII-IX)

Status: **READY (dependency-gated on TOPO-ATLAS-A1)**. Theory: `docs/CONTACT_ATLAS_ADMISSION_THEORY.md` Theorems 10-13, Cor 11.1, 13.1. Absorbs witness-reduction W3-W5.

## Design (pre-made)

1. The certified clear union: connected components of the clear-cell set under dyadic edge adjacency (same patch) + certified B-rep edge correspondence (cross-patch, per the W0 contract; default same-patch-only, degraded but sound). One witness per component representative (canonical order: (patch index, dyadic address); Lemma 2.2/4.3 determinism).
2. Orientation propagation: across regular contact arcs, the side classification comes from the gate's certified minor signs (Theorem 13) — the corridor instrument is retired. Propagated labels compose in the XOR union-find (Cor 13.1).
3. Ladder fallback: a component whose representative witness is Indeterminate falls back to the landed per-cell escalation ladder, unchanged (Cor 2.1 invariance).
4. Compound operands: per-operand labels composed per the landed `FoldOperand` modes; the union-find runs per operand.
5. Counters: `witness_calls_total`, `regions`, `propagated_labels`, `per_cell_fallback_calls` — `witness_calls_total` must equal the component count without crossing edges (Cor 4.2/11.1 falsifier).

## Cost model

Witness calls: 10,001 (measured) -> components count (predicted small constant per shell). Falsifier: `witness_calls_total`.

## Done-when

fmt + lib check green; fixtures in `lp_topo_atlas_a2`: component-partition invariance under merge order, one-witness-per-region vs per-cell verdict identity, propagated-label correctness on a synthetic transversal pair, the fallback path; scoped landed suites green (the standard 12); counters deterministic across 3 runs; a 1-run instrumented f1/monocoque census reporting `witness_calls_total` against the prediction. RESULT.json at the worktree root, committed before writing.

```yaml
id:          TOPO-ATLAS-A2
contract:    [TOPO-ATLAS-A2]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-ATLAS-A1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_topo_atlas_a2.rs
  - probe_out/
read_allow:
  - docs/CONTACT_ATLAS_ADMISSION_THEORY.md
  - docs/CONTACT_ATLAS_BUILD_SPEC.md
  - loop/results/TOPO-ATLAS-A1-ACCEPT.json
tests_required: [truck123d/tests/lp_topo_atlas_a2.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn is_clear' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'Gamma_p' docs/CONTACT_ATLAS_ADMISSION_THEORY.md"}
  - {id: A3, min: 1, cmd: "grep -cE 'MembershipEscalationRecord' truck123d/src/bd_bridge.rs"}
budget:      {turns: 30, ctx_tokens: 130000}
```
