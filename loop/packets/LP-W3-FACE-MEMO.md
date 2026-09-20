# WORK PACKET LP-W3-FACE-MEMO — shared-face memoization across adjacent leaves

Wave III.3 of `docs/EXCLUSION_FIRST_BUILD_SPEC.md` - feasible, small, and
deliberately LAST: the survey found adjacent leaves solve the same fixed
coordinate with different free boxes today, so memo hits require the
restructure itself (W3-A/W3-B land first). Per-pair memo handle through
`seed_pair_over_leaves` (characteristic.rs:982-1027): a face's solved
result keyed by its fixed coordinate is reused when an adjacent leaf
re-solves the identical hyperface.

```yaml
id:          LP-W3-FACE-MEMO
contract:    [LP-W3-FACE-MEMO]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-W3-CONTRACTION]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_w3_face_memo.rs
read_allow:
  - docs/EXCLUSION_FIRST_BUILD_SPEC.md
  - truck123d/tests/lp_s1_measurement_shim.rs
  - truck123d/tests/lp_seed_leaf_accounting.rs
  - truck123d/src/atlas/tangent_tube.rs
tests_required: [truck123d/tests/lp_w3_face_memo.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn seed_pair_over_leaves' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn interior_critical_seeds' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn leaf_exclusion' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 26, ctx_tokens: 80000}
```

## Pre-made judgements

1.  **Memo key is the exact fixed coordinate** (all four hyperface
    coordinates bitwise-equal; keyed per face index + fixed values). The
    VALUE is the face's full `solve_face` outcome (census + verdict),
    which is a pure function of (pair, face axis, fixed coordinate,
    config) - that purity is what makes reuse sound. If a face's outcome
    depends on anything else (mutable state, per-leaf context), STOP.
2.  **Memo handle is per-PAIR** (`seed_pair_over_leaves` scope), not
    global: adjacent leaves of one pair share it; different pairs never
    share (different jacobians). No cross-pair cache in this packet.
3.  **Census accounting must stay additive and truthful**: a memo HIT
    replays the stored census into the accumulating counters (the leaf
    accountancy of LP-SEED-LEAF-ACCOUNTING stays exact - replayed faces
    count once per consuming leaf, recorded as `face_memo_hits`; do NOT
    double-count the underlying solve). Byte-exact trace ordering: the
    per-pair-immediate lines replay in candidate order as today.
4.  **No behavior change beyond reuse**: verdicts, refusal classes, and
    certified sets are identical to the pre-packet path on every
    fixture; only wall time and the memo counters differ. The dovetail,
    contraction, and absence exits are untouched.
5.  **Obligation-12 stitch interplay (audited 2026-09-20)**: the stitcher
    matches fragment endpoints by certified interval enclosure
    (`FragmentEndpoint::on_seam`, bd_bridge.rs:17813+) and carries
    orientation in fragment-local vertex ordering - it does NOT consume
    seed-stage face solves structurally. The memo therefore cannot
    change what the stitcher matches (it changes only which side of a
    shared face computes the solve). The suite asserts this: with the
    memo on, the stitched-component counts and fragment endpoint
    enclosures are identical to the memo-off run on the fixtures.
5.  No new dependencies; no unsafe; no unwrap/expect outside tests;
    `vendor/truck/**` untouched.

## Done-when

1. `cargo fmt --all -- --check`; `cargo check -p truck123d --locked
   --all-targets` green.
2. New suite `truck123d/tests/lp_w3_face_memo.rs` green: (a) a fixture
   with adjacent leaves sharing hyperfaces achieves memo hits > 0
   (otherwise the restructure premise is false - record and STOP);
   (b) verdicts and census totals are IDENTICAL to pre-packet on all
   fixture batteries except the new hit counters; (c) hit/miss counters
   additive and trace-visible; (d) the leaf-accounting suite's exact
   totals still reconcile (replayed faces counted per consuming leaf).
3. Existing suites green UNMODIFIED.
4. clippy clean on the diff.
5. RESULT.json at the worktree root AFTER the code commit (COMMIT BEFORE
   RESULT).

## Stop conditions

- `anchor_mismatch`: any anchor below min - STOP.
- `impure_outcome`: a face solve's result depends on per-leaf state -
  STOP (memo would be unsound; record the dependency).
- `accounting_drift`: leaf-accounting totals fail to reconcile - STOP.
- `scope_guard`: >350 production LOC - STOP and record.

## House rules

cargoq shim on PATH is the queue; H-3 SAME-LINE opt-outs;
`vendor/truck/**` untouched; RESULT.json at the worktree root, committed
before writing it.
