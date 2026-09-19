# WORK PACKET LP-L2-FLOAT-PROPOSERS — float-first face solve, Krawczyk decides

Per `docs/SEED_STAGE_THREE_LEVER_SPEC.md` (L2) and
`docs/SEED_STAGE_LEVER_REUSE_MAP.md`: the "float proposes, interval decides"
pattern ALREADY LANDED for the interior 4x4 solve — `polish`
(characteristic.rs:1066-1093) is a plain-f64 Newton whose output is only ever
a box proposal for `certify_square4` -> `krawczyk4` (:1109-1110), with the
`box_around` radius ladder 1e-6/1e-4/1e-2 (:1045). ONLY THE FACE SOLVE lacks
the pattern: `solve_face` (:859-923) runs uniform interval bisection (node
cap `max_nodes: 4096`, characteristic.rs:269, enforced :877) and applies
`krawczyk3` once per node (:894). This packet gives the face solve the same
split: a 3x3 float Newton proposes, `krawczyk3` decides, the B&B is retained
as the fallback arm for exhaustion completeness and the tangency classifier.

Certificates are UNCHANGED: a float proposal carries no guarantee; every
admission still goes through `krawczyk_certifies` (:1529-1535, strict
interior containment). A wrong proposal costs one failed containment check
and cannot produce a false certificate.

Scope guard: ~150-350 production LOC.

```yaml
id:          LP-L2-FLOAT-PROPOSERS
contract:    [LP-L2-FLOAT-PROPOSERS]
class:       design
crates:      [truck123d]
needs:       [LP-RES-POLY-SEED-REFORMULATION]
depends_on:  [LP-RES-POLY-SEED-REFORMULATION]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_l2_float_proposers.rs
read_allow:
  - docs/SEED_STAGE_THREE_LEVER_SPEC.md
  - docs/SEED_STAGE_LEVER_REUSE_MAP.md
  - loop/packets/LP-RES-POLY-SEED-REFORMULATION.md
tests_required: [truck123d/tests/lp_l2_float_proposers.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn polish' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn krawczyk3' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn box_around' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn free_minor3' truck123d/src/atlas/characteristic.rs"}
  - {id: A5, min: 3, cmd: "grep -cE 'max_nodes' truck123d/src/atlas/characteristic.rs"}
  - {id: A6, min: 1, cmd: "grep -cE 'fn solve_face' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 25, ctx_tokens: 90000}
```

## Pre-made judgements

1.  **The 3x3 float Newton.** `polish` is hardwired to the 4x4 direction
    system S_a (`square_point` :1126 / `square_point_jacobian` :1137 /
    `inverse4` :1543). Add a face variant: fixed coordinate (axis, side,
    fixed value — exactly `solve_face`'s face parameterization :863)
    substituted into the free 3 coordinates; f64 residual from the pair's
    EXISTING float point evaluator (`residual`, trait contract
    characteristic.rs:136-138); f64 Jacobian = free 3x3 minor at the point
    (add `free_minor3_point` mirroring the landed `minor3_point` :1385);
    float inverse via the generic `inverse_square::<3>` (:1548-1588).
    Iterate at most 64 times (match `polish` :1066), convergence test in f64
    with an H-3 same-line opt-out. ~30-50 LOC.
2.  **Proposal plumbing inside solve_face, B&B demoted to fallback.** Order
    of arms inside `solve_face`: (a) float-Newton proposals from canonical
    seeds (free-box midpoint, then face-midpoint corners — the analogue of
    `solve_direction`'s sample grid :1013-1033); for each converged proposal,
    `box_around` at the radius ladder 1e-6/1e-4/1e-2, `krawczyk3` +
    `krawczyk_certifies` decides — first certification returns Root exactly
    as today (:894-902). (b) if no proposal certifies, fall through to the
    EXISTING interval B&B loop UNCHANGED (it remains the exhaustion-
    completeness arm and the host of the tangency classifier :904-912,
    `face_tangency_evidence` :980-995). The residual-exclusion prune
    (:883-889) stays. Do NOT delete the B&B in this packet.
3.  **New counters, additive, per-pair-immediate.** `face_newton_proposals`,
    `face_newton_converged`, `face_newton_containment_failed`, and elapsed
    split `face_newton_us` / `face_interval_us` (the float-vs-interval time
    split the spec's instrumentation table requires). Fold into the seed_diag
    / leaf_diag emission lines and the census aggregate — follow the landed
    per-pair-immediate pattern (format_leaf_diag), never census-end
    accumulation.
4.  **Certified-set discipline (non-negotiable).** On every fixture the
    certified set after this packet equals the set before it, or differs only
    by GROWTH, with any newly certified root individually confirmed (spec
    acceptance rule). Single-root fixtures: the certified root's enclosure is
    bit-identical to the pre-packet result (the certificate machinery is
    untouched; only proposal provenance changed). A fixture that loses a
    certification is a STOP, not a tolerance problem.
5.  **The trait contracts do not change.** `CharacteristicPair` (trait
    :134-151) keeps its signatures; RES-POLY's cleared-form adapter lands
    behind the same trait. This packet is generic over the trait exactly like
    `polish` is. H-1: no unwrap/expect/panic on new paths.

## Done-when

1. `cargo fmt --all -- --check` exit 0; `cargo check -p truck123d --locked
   --all-targets` green.
2. New suite `truck123d/tests/lp_l2_float_proposers.rs` green on BOTH dev and
   quick profiles: (a) a single-root face fixture certifies via the Newton
   arm with the B&B never reaching its node cap (assert via the new
   counters); (b) the certified enclosure is bit-identical to the direct
   pre-packet `solve_face` result on that fixture; (c) a no-root face
   fixture exhausts to the same typed outcome as pre-packet (B&B fallback
   arm intact); (d) a many-root face fixture certifies a set equal-or-grown
   vs pre-packet with each root individually confirmed; (e) determinism:
   repeated runs byte-identical.
3. Existing suites green unmodified (lp_seed_leaf_accounting,
   lp_seed_domain_wiring, lpadm_2n2_seeds, lpadm_2n2r2_transversality,
   lpadm_2n3_tangent_tube, lp_diag_1_stage_counters — recorded pre-existing
   atlas_selector_semantics failures excepted).
4. clippy clean on the diff (recorded pre-existing warnings excepted; ZERO
   new diagnostics on characteristic.rs or the new test file).
5. RESULT.json at the worktree root AFTER the code commit (COMMIT BEFORE
   RESULT).

## Stop conditions

- `anchor_mismatch`: any measured anchor below its min — STOP, record.
- `certification_lost`: any fixture certifies LESS after the change — STOP
  and record the fixture (never widen a tolerance).
- `tangency_arm_broken`: the Nontransverse classification changes on any
  pre-classified fixture — STOP (the tangency arm must survive untouched).
- `scope_guard`: >350 production LOC — STOP and record.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the queue
shim). Do not invoke cargo by absolute path; do not unset the shim. H-3
same-line opt-outs for float comparisons in tests (the Newton convergence
test and every fixture assertion will need them). No `vendor/truck/**` or
`corpus/ttc/**` edits. RESULT.json at the worktree root, committed before
writing it.
