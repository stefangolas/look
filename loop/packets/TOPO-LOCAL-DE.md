# WORK PACKET TOPO-LOCAL-DE — root-certificate inheritance, seeded contraction, and the coverage-aware ledger (REUSE-1 + LEDGER-2, combined)

Theory: docs/TOPO_LOCAL_THEORY.md §2 (Lemma 2.1, Theorem 2.3, Lemma 2.4,
Definition 2.5, conditions C1-C5) and §5 A4 (Proposition 5.2).
Spec/contracts: §2-D and §2-E. D and E were separate bookings; they are
combined here because both serialize through the characteristic.rs lane —
one worker run, one merge, one check round. The segments are independently
stop-conditioned; a failure in one does not discard the other's committed
work.

```yaml
id:           TOPO-LOCAL-DE
contract:     [TOPO-LOCAL-DE]
class:        design
crates:       [truck123d]
needs:        []
depends_on:   [TOPO-LOCAL-C]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_topo_local_de.rs
read_allow:
  - docs/TOPO_LOCAL_SPEC.md
  - docs/TOPO_LOCAL_THEORY.md
tests_required: [truck123d/tests/lp_topo_local_de.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn certify_square4' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn krawczyk4' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn contract_square4' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'struct FaceKey' truck123d/src/atlas/characteristic.rs"}
  - {id: A5, min: 2, cmd: "grep -cE 'struct ComponentLedger' truck123d/src/atlas/characteristic.rs"}
  - {id: A6, min: 1, cmd: "grep -cE 'fn ledger_observe_leaf' truck123d/src/atlas/characteristic.rs"}
budget:       {turns: 32, ctx_tokens: 100000}
```

## Segment 1 — REUSE-1: root-certificate inheritance and seeded contraction

1. **C1-C5 audit FIRST** (theory §2.4) — line-level audit of `krawczyk4`
   (CHAR:3939) and `certify_square4` (CHAR:3520): C1 derivative enclosure
   over all of X (slope enclosures break uniqueness inheritance — Remark
   2.2); C2 strict interior on both endpoints per coordinate
   (`krawczyk_certifies` CHAR:3973); C3 S(m) outward interval, m float in X;
   C5 non-degenerate X (holds via `DERIVED_RADIUS_FLOOR`, CHAR:3984). Record
   each verdict in RESULT.json.
2. **C4 + domain (the code change)**: `certify_square4` stores
   `RootCertificate { root, enclosure: R = K(X) ∩ X (outward), domain: X }`.
   Theorem 2.3 requires child ⊆ X; cross-region dedup is impossible without
   X. Storing only X makes case 3 (straddle) far more frequent.
3. **inherit() comparisons-only**: `inherit(cert, child) -> RootInheritance`
   — Unique (R ⊆ Y), Absent (R ∩ Y = ∅), ParentOwned (straddle) — 8 float
   comparisons, no Krawczyk on the child. Uniqueness inheritance REQUIRES a
   derivative enclosure (Remark 2.2) — C1 is load-bearing.
4. **resolve_straddle(cert, children, k_max=2)**: the ≤2 refinement steps of
   Definition 2.5 live HERE — a separate function, never inside inherit().
   Ownership: Unique child owns; Absent children receive certified absence;
   otherwise parent-owned, attached to the children meeting R (Theorem
   2.3(4)).
5. **Root-identity rule**: c1, c2 are the same root only if
   c1.enclosure ⊆ c2.domain or c2.enclosure ⊆ c1.domain.
6. **A3 seeded contraction, UNCLAMPED**: X₀ = R + [−δ,δ]·w(R) (δ = 0.1, then
   1.0, then enumeration fallback) evaluated AS GIVEN in `contract_square4` —
   do NOT intersect with the child box (interface roots would degenerate).
   Prepend the ε-inflation slot to the radius ladder (`derived_radius`
   precedent, CHAR:3991).
7. **FACE-MEMO audit (BOUNDED)**: candidate 0 measured 2 hits / 22 misses
   across subdivision children. Hypothesis: sibling boxes compute their
   shared face coordinate by different float expressions, so bitwise
   `FaceKey`s differ where they should match. Diagnose; if confirmed, fix by
   key canonicalization or expression alignment. **If the fix exceeds +100
   LOC, record the diagnosis and the fix design in RESULT.json and defer the
   fix to a follow-up packet — the audit must not bloat this packet.**

## Segment 2 — LEDGER-2: coverage-aware parity

1. **Three component states**: `Complete` (I(c) = Q(c) ∧ parity holds ∧
   U(c) = 0), `Tentative` (otherwise, parity holding), `Violation`
   (I(c) > Q(c), or U(c) = 0 ∧ parity fails). `ComponentLedger` gains the
   U(c) counter — incident regions not yet terminal — routed from the leaf
   outcomes in `seed_pair_over_leaves_configured`.
2. **Only Complete retires regions** (Phase C's `dovetail_domain` consumes
   this). ParityComplete alone justifies nothing: an undiscovered arc through
   a non-terminal region adds two incidences and leaves parity unchanged
   (Proposition 5.2).
3. **Events in ≺ order** at the end of each batch (union-find merge across
   interfaces unchanged; parent-owned roots from Segment 1 count as one
   incidence).
4. **ACCEPTANCE CHECK (the candidate-0 datum)**: the observed
   `parity_violations=1` reclassifies to `Tentative` ONLY IF U(c) > 0 when it
   fired — the suite verifies this on the candidate-0-class fixture; if
   U(c) = 0, the violation is GENUINE: STOP and record, the invariant needs
   adjudication before landing (do not suppress a real violation for green).
5. The ledger stays verdict-neutral: state changes never alter a SeedSet.
   The landed `completeness_invariant_refuses_a_parity_violation` test
   semantics change under the new rule — sanctioned amendment, recorded
   inline (the refusal now requires U(c) = 0 as a premise).

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the queue
shim). Do not invoke cargo by absolute path; do not unset the shim. Float
comparison epsilons in tests need `// H-3` ON THE SAME LINE. Write
RESULT.json AT THE WORKTREE ROOT. COMMIT BEFORE writing RESULT.json.
`vendor/truck/**` is off-limits. No unwrap/expect outside tests. Do not add
a new interval-helper set — follow characteristic.rs's local convention.

## Done-when

1. fmt / `cargo check --locked -p truck123d --all-targets` /
   `cargo clippy --locked -p truck123d --lib` green.
2. New suite lp_topo_local_de.rs green, covering — Segment 1: (a) the C1-C5
   audit table with line evidence; (b) inheritance three-case + union case
   (Theorem 2.3(4)) on manufactured boxes; (c) resolve_straddle decides
   within k_max=2 or parent-owns; (d) root-identity rule; (e) seeded
   contraction certifies an interface root that child-clamping would lose.
   Segment 2: (f) refused incident region ⇒ Tentative while U(c) > 0;
   (g) I(c) > Q(c) ⇒ Violation regardless; (h) Complete requires all three
   conditions; (i) the candidate-0 U(c) > 0 check; (j) verdict-neutrality —
   SeedSets byte-identical with the new ledger on every fixture.
3. Landed suites lp_topo5_subdiv, lp_topo3_ledger, lp_w3_face_memo,
   lp_w4_radius_select green; sanctioned amendments recorded inline.
4. RESULT.json records the audit table, the memo diagnosis, the state
   machine, and the candidate-0 check outcome.

## Stop conditions

- `scope_guard`: >650 production LOC combined — STOP and record.
- `soundness` (Segment 1): any inheritance verdict contradicted by a direct
  solve on the fixtures.
- `memo_regression`: FACE-MEMO hit rate drops on any landed fixture.
- `verdict_drift` (Segment 2): any SeedSet change on landed fixtures.
- `genuine_violation` (Segment 2): the candidate-0 check finds U(c) = 0 —
  STOP, adjudicate.
