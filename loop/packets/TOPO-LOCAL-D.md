# WORK PACKET TOPO-LOCAL-D — root-certificate inheritance and seeded contraction (REUSE-1)

Theory: docs/TOPO_LOCAL_THEORY.md §2 (Lemma 2.1, Theorem 2.3, Lemma 2.4,
Definition 2.5, conditions C1-C5). Spec/contracts: §2-D.

```yaml
id:           TOPO-LOCAL-D
contract:     [TOPO-LOCAL-D]
class:        design
crates:       [truck123d]
needs:        []
depends_on:   [TOPO-LOCAL-C]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_topo_local_d.rs
read_allow:
  - docs/TOPO_LOCAL_SPEC.md
  - docs/TOPO_LOCAL_THEORY.md
tests_required: [truck123d/tests/lp_topo_local_d.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn certify_square4' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn krawczyk4' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn contract_square4' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'struct FaceKey' truck123d/src/atlas/characteristic.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn derived_radius' truck123d/src/atlas/characteristic.rs"}
budget:       {turns: 26, ctx_tokens: 85000}
```

## The change

Produced Krawczyk certificates are discarded; children re-solve and the
dovetail re-enumerates. Spend them:

1. **C1-C5 audit FIRST** (theory §2.4) — a line-level audit of `krawczyk4`
   (CHAR:3939) and `certify_square4` (CHAR:3520): C1 derivative enclosure over
   all of X (slope enclosures break uniqueness inheritance — Remark 2.2); C2
   strict interior on both endpoints per coordinate (`krawczyk_certifies`
   CHAR:3973); C3 S(m) outward interval, m float in X; C5 non-degenerate X
   (holds via `DERIVED_RADIUS_FLOOR`, CHAR:3984). Record each verdict.
2. **C4 + domain (the code change)**: `certify_square4` stores
   `RootCertificate { root, enclosure: R = K(X) ∩ X (outward), domain: X }` —
   the inheritance currency. Theorem 2.3 requires child ⊆ X and cross-region
   dedup needs X; storing only X makes case 3 (straddle) far more frequent.
3. **inherit() comparisons-only**: `inherit(cert, child) -> RootInheritance`
   — Unique (R ⊆ Y), Absent (R ∩ Y = ∅), ParentOwned (straddle) — 8 float
   comparisons, no Krawczyk on the child. Uniqueness inheritance REQUIRES a
   derivative enclosure (Remark 2.2) — the audit's C1 is load-bearing.
4. **resolve_straddle(cert, children, k_max=2)**: the ≤2 refinement steps of
   Definition 2.5 live HERE — a separate function, never inside inherit().
   Ownership: Unique child owns; Absent children receive certified absence;
   otherwise parent-owned, attached to the children meeting R (Theorem 2.3(4)).
5. **Root-identity rule**: certificates c1, c2 are the same root only if
   c1.enclosure ⊆ c2.domain or c2.enclosure ⊆ c1.domain — implement for
   ledger/seed dedup.
6. **A3 seeded contraction, UNCLAMPED**: given R, X₀ = R + [−δ,δ]·w(R)
   (δ = 0.1, then 1.0, then enumeration fallback) evaluated AS GIVEN in
   `contract_square4` — do NOT intersect with the child box (interface roots
   would degenerate to zero-width slivers and never certify). The child
   context constrains where the result is consumed, not the contraction
   domain. Prepend the ε-inflation slot to the radius ladder
   (`derived_radius` precedent, CHAR:3991).
7. **FACE-MEMO audit** (rides here): candidate 0 measured 2 hits / 22 misses
   across subdivision children. Hypothesis: sibling boxes compute their shared
   face coordinate by different float expressions, so bitwise `FaceKey`s
   differ where they should match. Diagnose; if confirmed, fix by key
   canonicalization or expression alignment — recorded as whichever the
   evidence supports.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the queue
shim). Do not invoke cargo by absolute path; do not unset the shim. Float
comparison epsilons in tests need `// H-3` ON THE SAME LINE. Write
RESULT.json AT THE WORKTREE ROOT. COMMIT BEFORE writing RESULT.json.
`vendor/truck/**` is off-limits. No unwrap/expect outside tests.

## Done-when

1. fmt / check -p truck123d --all-targets / clippy -p truck123d --lib green.
2. New suite lp_topo_local_d.rs green: (a) the C1-C5 audit results recorded
   with line evidence; (b) inheritance three-case + union case (Theorem 2.3
   (4)) on manufactured parent/child boxes; (c) resolve_straddle decides
   within k_max=2 or parent-owns; (d) root-identity rule; (e) seeded
   contraction certifies an interface root that child-clamping would lose;
   (f) memo audit verdict with before/after hit rates on the subdivision
   fixture.
3. Landed suites (lp_topo5_subdiv, lp_topo3_ledger, lp_w3_face_memo,
   lp_w4_radius_select) green; counter amendments sanctioned-inline.
4. RESULT.json records the audit table and the memo diagnosis.

## Stop conditions

- `scope_guard`: >350 production LOC — STOP and record.
- `soundness`: any inheritance verdict contradicted by a direct solve on the
  fixtures.
- `regression`: FACE-MEMO hit rate drops on any landed fixture.
