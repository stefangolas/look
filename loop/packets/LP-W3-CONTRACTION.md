# WORK PACKET LP-W3-CONTRACTION — iterate the interval-Newton contraction: domain shrinking before branch-and-bound

Wave III.2 of `docs/EXCLUSION_FIRST_BUILD_SPEC.md` - the one genuine
algorithm build. The survey verdict: `krawczyk4` /
`krawczyk_certifies` (characteristic.rs:1906/:1940) are the interval-Newton
projection but are consumed SINGLE-SHOT everywhere - never iterated - and
the bd_bridge.rs:10503 "clipping" is bisection + t-slab only; no
hull-projection domain slicing exists in tree. This packet builds the
iterated contraction: run the interval-Newton/Krawczyk operator as a FIXPOINT
loop that shrinks the leaf's free box BEFORE the branch-and-bound spends its
node budget, with certified box containment at every step.

```yaml
id:          LP-W3-CONTRACTION
contract:    [LP-W3-CONTRACTION]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-W3-A3-ABSENCE]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_w3_contraction.rs
read_allow:
  - docs/EXCLUSION_FIRST_BUILD_SPEC.md
  - vendor/truck/truck-evidence/src/num/krawczyk.rs
  - truck123d/tests/lp_s1_measurement_shim.rs
tests_required: [truck123d/tests/lp_w3_contraction.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn krawczyk4' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn krawczyk_certifies' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn certify_square4' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 3, cmd: "grep -cE 'dovetail_directions' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 32, ctx_tokens: 100000}
```

## Pre-made judgements

1.  **The contraction operator**: one contraction step applies the landed
    interval-Newton/Krawczyk machinery to the leaf's free box and returns
    the intersection of the old box with the step's enclosing region.
    Iterate: (fixed-point when the box stops shrinking) | (budget
    exhaustion) | (empty intersection => certified NO solutions in the
    leaf - an exclusion, sound by interval-Newton's containment
    argument) | (the box no longer contains the converged point =>
    the contraction tightened onto it; hand the shrunken box to the
    existing certification).
2.  **Soundness invariant, absolute and test-mandated**: contraction only
    ever SHRINKS the search domain. Every solution of the system inside
    the original box is inside every contracted box. Any fixture where
    the pre-contraction path certified geometry that the post-contraction
    path loses is an instant STOP.
3.  **The radius ladder stays dead.** A2's retraction is load-bearing:
    Krawczyk containment is NOT monotone in box width. The iteration
    here is the CONTAINMENT/contraction operator re-applied to a
    shrinking box (monotone domain reduction), not a containment-verdict
    retried across radii. If the design starts looking like a radius
    ladder, STOP and record.
4.  **Integration point**: contraction runs at leaf entry, before the
    B&B budget is spent and before the dovetail. A fully-contracted
    empty box is a certified exclusion (counts as pruned-certified);
    a contracted non-empty box feeds the EXISTING pipeline - the B&B,
    routes, and dovetail backstop are untouched downstream.
5.  **Budgeted, counted, per-leaf-immediate**: iteration cap (a small
    fixed constant, pre-decided: 8), every contraction's verdict counted
    on SeedCensus (`contraction_steps`, `contraction_excluded`,
    `contraction_tightened`; serde-default, additive, mirrored, trace
    keys appended at END, per-pair counters ride the existing
    per-pair-immediate lines).
6.  **Outward-rounded discipline throughout** (next_down/next_up; the
    Expansion/CertifiedInterval precedent): the shrink direction is
    certified, the float parts are hints only.
7.  No new dependencies; no new unsafe; no unwrap/expect outside tests;
    `vendor/truck/**` READ-ONLY (krawczyk.rs is a reference, not a write
    target).

## Done-when

1. `cargo fmt --all -- --check`; `cargo check -p truck123d --locked
   --all-targets` green.
2. New suite `truck123d/tests/lp_w3_contraction.rs` green: (a) a fixture
   where contraction certifies emptiness - the leaf excludes without
   B&B; (b) a fixture where contraction tightens onto the solution and
   the existing pipeline certifies it on the SHRUNKEN box with the
   certified set intact; (c) the containment property on randomized
   boxes: solutions of the original box are inside the contracted box
   (property test, outward-rounded); (d) certified sets on the
   L2/L3/RES-POLY batteries equal-or-grown; (e) counters additive and
   trace-visible.
3. Existing suites green UNMODIFIED.
4. clippy clean on the diff.
5. RESULT.json at the worktree root AFTER the code commit (COMMIT BEFORE
   RESULT).

## Stop conditions

- `anchor_mismatch`: any anchor below min - STOP.
- `containment_violation`: any randomized/property case where a solution
  of the original box is outside the contracted box - STOP immediately
  (unsound).
- `ladder_gravity`: the design drifts toward retrying a verdict across
  radii - STOP (judgement 3; A2's retraction governs).
- `scope_guard`: >800 production LOC - STOP and record.

## House rules

cargoq shim on PATH is the queue; H-3 SAME-LINE opt-outs;
`vendor/truck/**` untouched; RESULT.json at the worktree root, committed
before writing it.
