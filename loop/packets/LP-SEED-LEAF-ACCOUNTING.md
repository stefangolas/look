# WORK PACKET LP-SEED-LEAF-ACCOUNTING — every leaf accounted; exclusion as a certificate; no early win

Corrective packet to LP-SEED-DOMAIN-WIRING (landed c9f9bb27). The wiring's
"first certifying leaf wins" (`characteristic.rs:703` — `return Ok` on the
first leaf whose seed certifies) is a COMPLETENESS BUG: a pair whose
intersection curve has two disjoint branches in different leaf boxes gets
one branch seeded and the other silently dropped — a certified exit with no
refusal and no runtime signal, i.e. an unsealed boolean that looks sealed.
This packet replaces early-win semantics with FULL LEAF ACCOUNTING, and
promotes leaf-scale exclusion from a skip to a CERTIFICATE (which is what
makes the certification-rate denominator honest and answers X1).

Also folded in (from the deferred R1, re-scoped per owner review): the
pair-invariant SETUP of the per-leaf face solve is hoisted (the solves
themselves are leaf-local and stay); leaf-scale exclusion runs BEFORE the
face solve so most leaves never pay one; `seed_diag` emission moves from
census-end to per-pair-immediate.

Scope guard: ~200-400 production LOC.

```yaml
id:          LP-SEED-LEAF-ACCOUNTING
contract:    [LP-SEED-LEAF-ACCOUNTING]
class:       design
crates:      [truck123d]
needs:       [LP-SEED-DOMAIN-WIRING, LP-DIAG-1-STAGE-COUNTERS]
depends_on:  [LP-SEED-DOMAIN-WIRING]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_seed_leaf_accounting.rs
read_allow:
  - loop/results/M0-POST-WIRING-RUN1.json
  - loop/results/LAZY-MACHINERY-INVENTORY.json
  - docs/CENSUS_RUNTIME_RECOVERY_SPEC.md
tests_required: [truck123d/tests/lp_seed_leaf_accounting.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn seed_pair_over_leaves' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'seed_leaf_excluded' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'hull_contact_leaf_boxes' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'stage_seed_end' truck123d/src/bd_bridge.rs"}
budget:      {turns: 30, ctx_tokens: 110000}
```

## Judgements

1.  **Every leaf is accounted; there is no early return.** For each
    transversal pair, EVERY leaf box ends in exactly one of three
    counted states: `certified` (a seed set was produced),
    `excluded` (a certified no-intersection verdict — see judgement 2),
    or `refused` (directions exhausted without a certificate). The pair
    aggregates all leaf outcomes: it is `certified` iff >= 1 leaf
    certified, and its seed sets are the UNION of the leaves' certified
    seed sets. The 20.4 and DIAG-1 counter sets remain additive; new
    counters: `seed_leaf_certified`, `seed_leaf_excluded_certified`
    (exclusions that produced a certificate), `seed_leaf_refused`.
2.  **Leaf-scale exclusion is a CERTIFICATE, not a skip.** A leaf whose
    inclusion function certifies `0 not-in incl(F, leaf)` (or whose
    loop-free prune certifies emptiness) emits that verdict as a
    certified no-intersection result for the leaf — counted and,
    under LOOK_TRACE, traceable per leaf. This is what makes the
    certification-rate denominator honest (a refused pair whose leaves
    all certified-empty is a no-curve pair, not an unresolved one) and
    what answers X1 per pair. The exclusion test runs BEFORE the leaf's
    face solve: most contact-candidate leaves carry no curve and must
    not pay one.
3.  **Face-solve hoisting is SETUP-only, never verdict-sharing.** The
    per-leaf face solves solve DIFFERENT problems (a leaf's own boundary
    crossings, mostly interior to [0,1]^4 — they are the seeds for curves
    that never touch the domain boundary). What is pair-invariant is the
    face solve's SETUP: cleared-denominator/polynomial forms of the
    residual, preconditioner bases, any resultant construction. Hoist the
    setup, computed once per pair and shared by every leaf. If the landed
    face solve has no separable setup (it is monolithic over the box),
    record that finding and hoist nothing — do not share verdicts across
    boxes; a pair-level verdict restricted to a leaf covers only the leaf
    faces on the outer boundary (generally the empty set) and is unsound
    as a substitute.
4.  **Acceptance is the elimination fraction and the outcome accounting,
    not the mean wall.** The M0-measured ~20 s/pair is ~6 s/leaf, and a
    3.2x deduplication cannot deliver a 20-60x cut; the load-bearing
    mechanism is exclusion killing most face solves outright. Required
    metrics, measured x2: (a) the fraction of leaf face solves
    eliminated by exclusion (target: majority — recorded, not asserted);
    (b) every leaf accounted in one of the three states; (c) the
    certified seed sets on the pre-change fixtures preserved (the
    fixture pairs that certified still certify, now with ALL their
    leaves accounted); (d) a synthetic two-branch fixture (a pair with
    disjoint curve branches in two leaves) yields BOTH branches' seeds —
    the regression test for the early-win bug.
5.  **`seed_diag` emission moves to per-pair-immediate.** The census-end
    emission loses every diag on a killed run (M0 lost all of them).
    Emit each pair's diag line (with `elapsed_us`, leaf counts, outcome)
    as the pair completes.
6.  **H-1 policy**: no unwrap/expect/panic on the new paths; typed
    refusals only.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green.
2. New suite green on BOTH profiles: (a) the two-branch fixture yields
   both branches; (b) a zero-free leaf emits a certified exclusion and
   is counted `seed_leaf_excluded_certified`; (c) a pair whose every
   leaf is certified-empty resolves as no-curve (typed, counted) — the
   X1 semantics; (d) a fixture pair that certified pre-change still
   certifies with identical seed enclosures; (e) determinism x2
   byte-identical.
3. Existing suites green unmodified (atlas battery, megaport protocol,
   2p/2n2/2n2r2/2n3, wiring suite; the 3 recorded pre-existing
   atlas_selector_semantics failures excepted).
4. clippy clean on the diff (recorded pre-existing warnings excepted).
5. RESULT.json at the worktree root AFTER the commit (COMMIT BEFORE
   RESULT).

## Stop conditions

- `anchor_mismatch`: any measured anchor below its min — STOP.
- `setup_not_separable`: the face solve has no hoistable pair-invariant
  setup — a FINDING, not a failure: record it, hoist nothing, and
  proceed with exclusion-only (judgement 3).
- `exclusion_unsound`: the leaf exclusion cannot be made a certified
  verdict with the landed machinery (e.g. the loop-free prune's emptiness
  argument does not extend to arbitrary leaf boxes) — STOP and record;
  fall back to counted-but-uncertified exclusion and say so in the
  taxonomy.
- `scope_guard`: >400 production LOC — STOP.

## House rules

cargoq shim; H-3 same-line opt-outs; no `vendor/truck/**` or
`corpus/ttc/**` edits; determinism discipline; RESULT.json at the
worktree root, committed before writing it.
