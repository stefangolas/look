# WORK PACKET TOPO-ATLAS-A5 — composition + the acceptance census (contact-atlas Part XIV, Theorem 23)

Status: **READY (dependency-gated on TOPO-ATLAS-A4)**. Theory: `docs/CONTACT_ATLAS_ADMISSION_THEORY.md` Theorem 19 (conservative composition), Theorem 23.

## Design (pre-made)

1. The funnel driver composes the atlas pre-pass with the landed admission path per Theorem 19: atlas-resolved sets (clear regions, arcs, region labels, boundary integrals/tubes) + unresolved sets delegated unchanged. No verdict semantics change; the fast path can only add certificates.
2. The admission acceptance census (the twice-transferred done-when): f1/monocoque 2 serial quiet-host runs, row admits within the 600 s ceiling OR refuses with a certified-DIFFERENT typed witness payload; outputs bitwise identical; counters rebaselined; the full stage table reported against the program's cost models.
3. Aggregation correctness (T23E): canonical summation of resolved intervals + outward envelopes.

## Done-when

fmt + lib check green; the acceptance census `loop/results/TOPO-ATLAS-A5-ACCEPT.json`; the stage table + counter deltas in the RESULT; scoped landed suites green (the standard 12 + the atlas suites). RESULT.json at the worktree root, committed before writing.

```yaml
id:          TOPO-ATLAS-A5
contract:    [TOPO-ATLAS-A5]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-ATLAS-A4]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_topo_atlas_a5.rs
  - probe_out/
  - loop/results/TOPO-ATLAS-A5-ACCEPT.json
read_allow:
  - docs/CONTACT_ATLAS_ADMISSION_THEORY.md
  - docs/CONTACT_ATLAS_BUILD_SPEC.md
  - loop/results/TOPO-ATLAS-A1-ACCEPT.json
tests_required: [truck123d/tests/lp_topo_atlas_a5.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'Theorem 19' docs/CONTACT_ATLAS_ADMISSION_THEORY.md"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn integrate_patches_global' truck123d/src/bd_bridge.rs"}
budget:      {turns: 25, ctx_tokens: 120000}
```
