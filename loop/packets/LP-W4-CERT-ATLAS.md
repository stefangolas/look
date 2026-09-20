# WORK PACKET LP-W4-CERT-ATLAS — per-patch certificate atlas: compute unary facts once, inherit down subdivision

A7 near-free rows of the SSI theorem spec (audit 2026-09-20): control
hull, normal cone, weight range, derivative bounds are UNARY patch facts
rebuilt per leaf/pair today. Cache them per subdivision node; cones and
hulls only SHRINK under subdivision, so a parent's certificate is valid
on every child - compute at the highest node where it fires, never
recompute below.

```yaml
id:          LP-W4-CERT-ATLAS
contract:    [LP-W4-CERT-ATLAS]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-W3-FACE-MEMO]
write_allow:
  - truck123d/src/atlas/patch_atlas.rs
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_w4_cert_atlas.rs
read_allow:
  - docs/EXCLUSION_FIRST_BUILD_SPEC.md
  - truck123d/src/atlas/homogeneous.rs
  - truck123d/tests/lp_wave2_t2_strengthen.rs
tests_required: [truck123d/tests/lp_w4_cert_atlas.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn sign_definite_hull' truck123d/src/atlas/homogeneous.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn seed_pair_over_leaves' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 26, ctx_tokens: 80000}
```

## Pre-made judgements

1.  **The atlas is a per-pair node-keyed cache** of unary patch facts
    (hull enclosure, normal cone, weight range, derivative bounds),
    populated lazily at the highest subdivision node where queried,
    inherited by children by construction (shrinking-monotone facts).
    Scope is per PAIR (different pairs recompute; no cross-pair cache).
2.  **Consumers are the existing gates** (hull separation, T2
    half-space test, rank margin inputs) - the packet rewires their
    fact sources, not their predicates. Predicate semantics are
    untouched; only where the numbers come from changes.
3.  **Certified-set equal-or-grown; verdicts identical** on every
    fixture battery. Zero behavior change beyond reuse, memo counters
    recording hit/miss.
4.  No new dependencies; no unsafe; no unwrap/expect outside tests;
    `vendor/truck/**` untouched.

## Done-when

1. fmt/check green; new suite green: inheritance property (a parent's
   cached fact is a valid enclosure for every child - property test);
   verdicts identical with cache on vs off; hit/miss counters visible.
2. Existing suites green UNMODIFIED; clippy clean on the diff.
3. RESULT.json at the worktree root AFTER the code commit.

## Stop conditions

- `anchor_mismatch`: any anchor below min - STOP.
- `impure_fact`: any atlas fact depends on per-leaf context - STOP.
- `verdict_drift`: any fixture verdict changes - STOP.
- `scope_guard`: >350 production LOC - STOP and record.

## House rules

cargoq shim on PATH is the queue; H-3 SAME-LINE opt-outs;
`vendor/truck/**` untouched; RESULT.json at the worktree root, committed
before writing it.
