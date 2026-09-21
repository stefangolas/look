# WORK PACKET LP-W4-SCT-CONE — the certified 4D tangent cone and the single-component gate

Theorem-spec addendum B (audit 2026-09-20): obligations 3-5 and the B3/SCT
gate. This is the topology tier: a certified tangent cone over a box, an
NLT half-space separator with a witness, and the boundary-count gate that
finishes k=0 (absence, the A3 case) and k=1 (trace-ready) boxes without
subdivision or the dovetail. Every terminal verdict rests on separately
certified premises; failure always routes to SUBDIVIDE. Owner directive
2026-09-20: ship without readout gating.

```yaml
id:          LP-W4-SCT-CONE
contract:    [LP-W4-SCT-CONE]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-W3-FACE-MEMO]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/atlas/tangent_cone.rs
  - truck123d/tests/lp_w4_sct_cone.rs
read_allow:
  - docs/EXCLUSION_FIRST_BUILD_SPEC.md
  - loop/packets/LP-W3-A3-ABSENCE.md
  - truck123d/src/atlas/homogeneous.rs
  - truck123d/src/atlas/margin.rs
tests_required: [truck123d/tests/lp_w4_sct_cone.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn certify_square4' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn sign_definite_hull' truck123d/src/atlas/homogeneous.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn certify_rank_margin' truck123d/src/atlas/margin.rs"}
budget:      {turns: 34, ctx_tokens: 110000}
```

## Pre-made judgements

1.  **The tangent cone (H3), in projective form**: under certified
    regularity (the rank-margin device), the null direction of the 3x4
    interval Jacobian has components equal to the four 3x3 minors with
    alternating signs. A tangent direction's minor-quadruple
    representation is defined only up to POSITIVE scaling, and the NLT
    sign test is scale-invariant - so there is NO normalization step:
    the cone IS the outward-rounded interval box of the four minors
    (enclose each minor as an interval), and
    `pub fn certified_tangent_cone(jacobian: &[[Iv; 4]; 3]) ->
    Option<TangentCone>` returns that box. None = any minor straddles
    zero (the cone is not strictly one-sided) = SUBDIVIDE signal, never
    a verdict. Validity requires the rank margin to certify first
    (H1) - the cone routine asserts its precondition.
2.  **NLT**: `pub fn no_loop_certificate(cone: &TangentCone) ->
    Option<NoLoopWitness>` - a witness direction d with the
    outward-rounded inequality d.tau > 0 for every cone generator (the
    sign_definite_hull margin pattern in 4D; the f64 search for d is
    untrusted). Inheritance: cones only SHRINK under subdivision -
    cache at the highest node where computed (the W2 atlas discipline).
3.  **SCT count**: with NLT witnessed, every component of Z is an arc
    with endpoints on the boundary and pi_d strictly monotone; the
    component count is half the certified transverse boundary-root
    count. The gate consumes the A3-absence machinery's EXHAUSTIVE
    boundary enumeration (obligation 6 - a capped face invalidates the
    count and forces subdivision), Krawczyk-isolated roots (obligation
    7), and per-root transversality via the rank margin at the root
    (obligation 8 - the implicit-function-theorem composition).
4.  **The decision procedure is the B4 flow**: hull separation (if the
    hull_gate device is reachable) -> regularity -> NLT -> boundary
    count. k=0 = certified no-curve; k=1 = a typed TRACE-READY terminal
    (the tracer consumes it; do not wire the tracer in this packet);
    k>=2 or any failed premise = SUBDIVIDE. A depth budget with a typed
    budget-exhausted terminal DISTINCT from all verdicts, counted in the
    census (obligation 9).
5.  **Soundness bar, absolute**: a fixture where the gate certifies
    absence/trace-ready but the existing pipeline certifies different
    geometry is an instant STOP. Certified set equal-or-grown on every
    fixture battery. The dovetail stays reachable unchanged as the
    backstop.
6.  **dD = the rectangular hyperfaces** (the recorded decision - the
    census carries no trim domains; the carrier-first/clip-after route).
7.  No new dependencies; no unsafe; no unwrap/expect outside tests;
    `vendor/truck/**` read-only.

## Done-when

1. fmt/check green; new suite green: (a) the cone enclosure on a
   certified-regular fixture contains the analytic null direction;
   (b) NLT witnesses on loop-free fixtures and refuses on a constructed
   loop fixture; (c) the k=0 / k=1 / k>=2 counts on fixtures with known
   ground truth; (d) premises-broken -> SUBDIVIDE (the backstop);
   (e) certified sets equal-or-grown on the L2/L3/RES-POLY batteries.
2. Existing suites green UNMODIFIED; clippy clean on the diff.
3. RESULT.json at the worktree root AFTER the code commit.

## Stop conditions

- `anchor_mismatch`: any anchor below min - STOP.
- `premise_uncertified`: a terminal verdict would issue on an
  uncertified premise - STOP (unsound).
- `verdict_drift`: certified sets change - STOP immediately.
- `scope_guard`: >800 production LOC - STOP and record.

## House rules

cargoq shim on PATH is the queue; H-3 SAME-LINE opt-outs;
`vendor/truck/**` untouched; RESULT.json at the worktree root, committed
before writing it.
