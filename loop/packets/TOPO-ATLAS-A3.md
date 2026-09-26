# WORK PACKET TOPO-ATLAS-A3 — certified regular arc boxes + the projected arrangement (contact-atlas Parts IV-VI)

Status: **READY (dependency-gated on TOPO-ATLAS-A2)**. Theory: `docs/CONTACT_ATLAS_ADMISSION_THEORY.md` Theorems 7-9, Cor 8.1, 9.1.

## Design (pre-made)

1. **The 3x3 parametric graph certificate** (Theorem 8): for a Traced leaf, split the 4x4 system as x=(u,v,s), tau=t; the parametric Krawczyk operator with a tau-UNIFORM preconditioner C over Y x T certifies the graph phi: T -> Y. Narrow-in-tau boxes; Theorem 17's continuation stitches segments. The landed `certify_square4`/`krawczyk4` machinery and pair interval evaluators supply everything; the preconditioner follows the landed midpoint-C-with-interval-remainder pattern.
2. **RegularArc as an additive Trace-certificate kind** (governance: `docs/CERTIFICATE_MAPPING.md` entry is part of this packet). Leaves where the graph form does not close keep the landed verdicts unchanged (Theorem 19 composition — never a verdict change).
3. **The projected arrangement** of the certified arcs through the landed `arrangement.rs` machinery (ArrVertex/ArrEdge/ArrFace/EulerCheck): certify the face structure of D_p \ Gamma_p's enclosure — the region-boundary obligation Theorem 14's application requires.
4. Cor 8.1's no-branching is asserted per arc box and validated by the arrangement's Euler check.

## Cost model

Arc boxes per curve vs traced leaves: the graph form should close on >= the fold-certificate class. Falsifying counter: `arc_boxes` + `arc_continuation_steps` — if continuation steps blow up (>20 per arc), the tau-uniform inclusion is too weak; record and report.

## Done-when

fmt + lib check green; fixtures in `lp_topo_atlas_a3`: a synthetic transversal pair certified as a graph (the analytic oracle), a continuation across two segments with matching endpoints, the no-branching assertion on a known-simple box, the arrangement Euler check on a synthetic two-arc configuration; scoped landed suites green (the standard 12); the f1/monocoque census reports `arc_boxes`/`arc_continuation_steps`/`arrangement_faces_certified`. RESULT.json at the worktree root, committed before writing.

```yaml
id:          TOPO-ATLAS-A3
contract:    [TOPO-ATLAS-A3]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-ATLAS-A2]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/arrangement.rs
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_topo_atlas_a3.rs
  - docs/CERTIFICATE_MAPPING.md
  - probe_out/
read_allow:
  - docs/CONTACT_ATLAS_ADMISSION_THEORY.md
  - docs/CONTACT_ATLAS_BUILD_SPEC.md
  - docs/RECURSIVE_TOPOLOGY_SPEC.md
tests_required: [truck123d/tests/lp_topo_atlas_a3.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn certify_square4' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'struct Arrangement' truck123d/src/atlas/arrangement.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'EulerCheck' truck123d/src/atlas/arrangement.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'Theorem 8' docs/CONTACT_ATLAS_ADMISSION_THEORY.md"}
budget:      {turns: 40, ctx_tokens: 160000}
```
