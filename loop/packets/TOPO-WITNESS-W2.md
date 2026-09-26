# WORK PACKET TOPO-WITNESS-W2 — the projected-hull ray hierarchy (witness-reduction Theorem 5)

Status: **READY (TOPO-INTEGRATION-COST landed)**. Theory of record:
`docs/ADMISSION_WITNESS_REDUCTION_THEORY.md` Theorem 5 + Corollaries 5.1-5.2;
build spec `docs/WITNESS_REDUCTION_BUILD_SPEC.md` wave W2. Target: the
surviving witness ray casts (`classify_point` 20.0 s post-cache, 9,193
calls, each crossing-counting against 1,092 / 2,924 patches through the 3D
hierarchy).

## The design (pre-made)

1. For each canonical ray direction d (the landed retry-contract direction
   set), project every keep-list patch's control hull to the 2D plane
   orthogonal to d (drop the ray coordinate) with outward rounding.
2. Feed the projected hulls to the **landed CT-200 builder**
   (`atlas/bvh.rs` — std-only, caller-supplied `LeafHull`, deterministic
   median build): one 2D hierarchy per canonical direction, built once per
   configuration (Cor 5.2 — pure function of (C, d), output-identical by
   Theorem 1 of the same doc).
3. The witness ray query becomes: project the ray origin (2D point),
   descend the 2D hierarchy; nodes whose set excludes the projected origin
   discharge ALL patches below them (Theorem 5: the whole line misses).
   Surviving patches proceed through the existing 3D crossing machinery
   (`with_hierarchies`/`cast_ray_with`, landed) unchanged.
4. Soundness: one-sided (containment in a node set is "may hit"); the
   retry contract's attempt order is unchanged (P5).

## Cost model (the law)

Per ray: m hull tests (m = 1,092/2,924) -> O(log m + k) with k = the
projected-near patches. Predicted: `classify_point_us` falls toward the
crossing-solve floor; falsifying counter: `projected_hull_exclusions` per
ray vs the surviving-patch count — if exclusions do not dominate, record
FAILED_FITNESS.

## Hard constraints

Bitwise-identical witness verdicts (the hierarchy only prunes; the
crossing machinery is untouched); determinism (the CT-200 build is
deterministic; canonical direction set); H-1; H-3 same-line; cargoq; ASCII.
The hierarchy is built lazily per direction on first use and cached in the
landed `WITNESS_PARSE_CACHE` substrate (same no-interior-mutability
discipline).

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green.
2. New fixtures in `lp_topo_witness_w2`: a projected-miss case (whole-line
   exclusion proven against a patch the 3D test would visit); a
   projected-hit case (no false exclusion); determinism across 3 runs;
   build-once identity (two queries, one build).
3. Scoped landed suites green: lp_topo_adm_wire, lp_topo_integration_cost,
   lp_gate1_recursive, lp_topo_t3_p2_g1, lp_topo_t3_d,
   lp_topo_gate_budgets, lp_topo_s1_dodge, lp_topo3_ledger,
   lp_topo_local_m12, lp_topo_e4_float, lp_topo_probe3, lp_topo_local_c.
4. The census counters report `projected_hull_exclusions` and the
   `classify_point` wall delta on f1/monocoque (1 instrumented run; the
   full acceptance census belongs to TOPO-ATLAS-A1's landing).
5. RESULT.json AT THE WORKTREE ROOT. COMMIT BEFORE writing RESULT.json.

```yaml
id:          TOPO-WITNESS-W2
contract:    [TOPO-WITNESS-W2]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-INTEGRATION-COST]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/bvh.rs
  - truck123d/tests/lp_topo_witness_w2.rs
  - probe_out/
read_allow:
  - loop/results/TOPO-INTEGRATION-COST.json
  - docs/ADMISSION_WITNESS_REDUCTION_THEORY.md
  - docs/WITNESS_REDUCTION_BUILD_SPEC.md
tests_required: [truck123d/tests/lp_topo_witness_w2.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn classify_point' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'with_hierarchies' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'LeafHull' truck123d/src/atlas/bvh.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'Theorem 5' docs/ADMISSION_WITNESS_REDUCTION_THEORY.md"}
budget:      {turns: 25, ctx_tokens: 110000}
```
