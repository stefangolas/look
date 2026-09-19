# WORK PACKET LP-L3-SIGN-TEST — pair-level certified exclusion by Bernstein sign scan

Depth-0 pair-level and per-leaf certified exclusion on the cleared polynomial
G-tilde = Np*wq - Nq*wp, per `docs/SEED_STAGE_THREE_LEVER_SPEC.md` (L3) and
`docs/SEED_STAGE_LEVER_REUSE_MAP.md` (the function-level map this packet
follows). The cleared form and the sign-scan primitives are ALREADY LANDED as
`HomogeneousPair` / `TensorNet3::hull_component` / `sign_definite_hull`
(truck123d/src/atlas/homogeneous.rs, LP-ADM-2N1) — they are INERT (nothing in
bd_bridge.rs constructs HomogeneousPair). This packet WIRES them into the
census flow and adds the one missing primitive (4-D restriction).

A sign-definite Bernstein coefficient hull on ANY component proves that
component of G-tilde has no zero in the box (convex-hull property), hence
Z(G) ∩ B = ∅ — a CERTIFICATE, strictly stronger than the quotient-hull
`ranges_separate` test (bd_bridge.rs:14909) which reasons on the patches'
separate control hulls, not the difference polynomial.

Scope guard: ~200-400 production LOC.

```yaml
id:          LP-L3-SIGN-TEST
contract:    [LP-L3-SIGN-TEST]
class:       design
crates:      [truck123d]
needs:       [LP-RES-POLY-SEED-REFORMULATION]
depends_on:  [LP-RES-POLY-SEED-REFORMULATION]
write_allow:
  - truck123d/src/atlas/homogeneous.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_l3_sign_test.rs
read_allow:
  - docs/SEED_STAGE_THREE_LEVER_SPEC.md
  - docs/SEED_STAGE_LEVER_REUSE_MAP.md
  - loop/results/2N-RUNTIME-AUDIT.json
tests_required: [truck123d/tests/lp_l3_sign_test.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn hull_component' truck123d/src/atlas/homogeneous.rs"}
  - {id: A2, min: 2, cmd: "grep -cE 'fn restrict' truck123d/src/atlas/homogeneous.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'struct HomogeneousPair' truck123d/src/atlas/homogeneous.rs"}
  - {id: A4, min: 4, cmd: "grep -cE 'hull_contact_leaf_boxes' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 4, cmd: "grep -cE 'pair_projection_census' truck123d/src/bd_bridge.rs"}
  - {id: A6, min: 2, cmd: "grep -cE 'seed_leaf_diag' truck123d/src/bd_bridge.rs"}
budget:      {turns: 25, ctx_tokens: 90000}
```

## Pre-made judgements

1.  **New primitive: `TensorNet3::restrict`.** The 4-D coefficient tensor has
    NO sub-box restriction today (only the 2-D `ScalarNet::restrict` :343 /
    `VectorNet::restrict` :552 exist). Add a 4-D restrict on `TensorNet3`
    applying the existing exact de Casteljau 1-D split (`split_1d` :152)
    successively along each of the 4 axes to the target leaf box. Outward
    rounding discipline identical to the landed nets (`HULL_PAD` :86,
    `iv_*` helpers). Reuse, do not reinvent: `hull_component` (:715) is the
    scan; `early_exit` (:944-948) is the restrict-then-scan precedent.
2.  **Depth-0 placement.** In `pair_projection_census` (bd_bridge.rs:17259)
    inside the candidate loop (per-pair body starts :17281), AFTER the
    `pair_hull_disjoint` test (:17290) and BEFORE `hull_contact_leaf_boxes`
    (:17293): construct `HomogeneousPair::new(p, q)` once per surviving pair
    and scan `polynomial().hull_component(axis)` for each of the 3 components
    over the FULL [0,1]^4 domain. Sign-definite on any component ⇒ the pair
    carries no curve: count `seed_sign_pairs_closed`, emit a per-pair-immediate
    trace line `sign_diag pair=<i> depth=0 component=<k> bound=<lo/hi>`
    (LOOK_TRACE only), record the certificate (component index + witnessing
    bound), and SKIP leaf decomposition, seeding, tracing, projection for the
    pair. The count of depth-0 closures is the curve-bearing fraction — the
    answer to open question X1.
3.  **Per-leaf placement.** In the seed closure (bd_bridge.rs:17326-17337),
    BEFORE `characteristic::leaf_exclusion` (:17328): restrict the pair's
    polynomial net to the leaf Box4 and scan. Sign-definite ⇒ the leaf is
    excluded WITH CERTIFICATE: count `seed_sign_leaf_excluded`, emit
    `sign_diag pair=<i> depth=leaf component=<k> bound=<lo/hi>` immediately,
    and skip both the inclusion-residual exclusion and the face solve for
    that leaf. Do NOT overload the landed `seed_leaf_excluded_certified`
    counter (it counts the inclusion-residual route); the sign route gets its
    own counter. Both routes still increment `seed_leaf_excluded` (the
    LEAF-ACCOUNTING invariant `boxes == certified + excluded + refused` is
    untouched and must stay additive).
4.  **HomogeneousPair is per-pair cached, deterministic.** Build it once per
    pair (depth 0) and reuse the same object for the per-leaf tests of that
    pair. Leaf order remains the deterministic hull_contact_leaf_boxes pop
    order. Emission is per-pair-immediate (the LEAF-ACCOUNTING standard) —
    never at census end.
5.  **Completeness guard (non-negotiable).** A sign test that fires on a pair
    or leaf that ACTUALLY carries curve is a soundness bug. The fixture suite
    must include a curve-bearing pair (reuse the transversal fixture family
    from truck123d/tests/lp_seed_leaf_accounting.rs) and assert the sign test
    does NOT fire on its pair domain or its curve-bearing leaves.
6.  **No other behavior change.** Verdicts, refusal taxonomy, and the
    certified-set semantics of pairs the sign test does not close are
    byte-identical to the pre-packet behavior. H-1: no unwrap/expect/panic on
    new paths.

## Done-when

1. `cargo fmt --all -- --check` exit 0; `cargo check -p truck123d --locked
   --all-targets` green.
2. New suite `truck123d/tests/lp_l3_sign_test.rs` green on BOTH dev and quick
   profiles: (a) a disjoint-by-sign fixture (overlapping control hulls, no
   coincidence — construct two patches with interleaved hulls whose G-tilde
   is sign-definite on some component) is closed at depth 0 with the
   witnessing component named; (b) a leaf within a curve-bearing pair's cover
   that is sign-definite is excluded with certificate and never pays a face
   solve (assert via leaf counters); (c) the curve-bearing control pair is
   NOT closed by the sign test at depth 0 and its curve-bearing leaves still
   certify (completeness guard); (d) counters additive:
   `seed_leaf_boxes == certified + excluded + refused` still holds with the
   new route counted; (e) determinism: repeated runs byte-identical.
3. `trace_projection` gains `seed_sign_pairs_closed` and
   `seed_sign_leaf_excluded`; all landed counters unchanged elsewhere.
4. Existing suites green unmodified (lp_seed_leaf_accounting,
   lp_seed_domain_wiring, lpadm_2n1_homogeneous, the atlas battery's
   recorded pre-existing failures excepted).
5. clippy clean on the diff (the recorded pre-existing bd_bridge warnings
   excepted; ZERO new diagnostics on homogeneous.rs or the new test file).
6. RESULT.json at the worktree root AFTER the code commit (COMMIT BEFORE
   RESULT).

## Stop conditions

- `anchor_mismatch`: any measured anchor below its min — STOP, record.
- `sign_unsound`: the sign test fires on any fixture known to carry curve —
  STOP; this is a certificate-validity bug, record the fixture.
- `restrict_infeasible`: a 4-D restrict cannot be built from the landed 1-D
  splits within scope — STOP and record (do not approximate).
- `scope_guard`: >400 production LOC — STOP and record.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the queue
shim). Do not invoke cargo by absolute path; do not unset the shim. H-3
same-line opt-outs for float comparisons in tests. No `vendor/truck/**` or
`corpus/ttc/**` edits. RESULT.json at the worktree root, committed before
writing it.
