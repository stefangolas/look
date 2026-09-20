# WORK PACKET LP-W2-G2-HULL-HISTOGRAM — the G2′ hull-separation depth histogram (counter-only)

Wave I of `docs/EXCLUSION_FIRST_BUILD_SPEC.md` (read it first). The A1
identity (verified: cleared coefficients `w_i·w̄_j·(p_i−q_j)`, homogeneous
form) makes the exclusion test 3D control-hull separation. The certified
device ALREADY EXISTS: `separation_certificate`
(vendor/truck/truck-certified/src/bvh.rs:532 - float direction search +
exact `Expansion` margin, outward-rounded, heredity-tested). This packet
WIRES it as a per-candidate-pair COUNTER: subdivide the control nets
adaptively, record the depth at which separation first fires (or that it
never does), emit the histogram. **Counter-ONLY: zero control-flow
changes, zero verdict changes.** The histogram IS φ; if it reads well it
ships as the Wave II.1 gate - not discarded.

```yaml
id:          LP-W2-G2-HULL-HISTOGRAM
contract:    [LP-W2-G2-HULL-HISTOGRAM]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-S1-MEASUREMENT-SHIM]
write_allow:
  - truck123d/src/atlas/hull_gate.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_w2_g2_hull_histogram.rs
read_allow:
  - docs/EXCLUSION_FIRST_BUILD_SPEC.md
  - vendor/truck/truck-certified/src/bvh.rs
  - truck123d/src/atlas/homogeneous.rs
  - truck123d/tests/lp_s1_measurement_shim.rs
tests_required: [truck123d/tests/lp_w2_g2_hull_histogram.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn separation_certificate' vendor/truck/truck-certified/src/bvh.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn build_coarse_hierarchy' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn rational_point' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'struct PairProjectionCensus' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'struct HomogeneousPair' truck123d/src/atlas/homogeneous.rs"}
budget:      {turns: 30, ctx_tokens: 100000}
```

## Pre-made judgements

1.  **The public surface is FROZEN** (spec section 4, contract 3):
    new `truck123d/src/atlas/hull_gate.rs` exposes
    `separation_depth_histogram(pair) -> HullSeparationCensus`, a counter
    struct. Wave II.1 later flips this to control flow WITHOUT touching
    the census body twice - the struct is the seam. Register the module in
    the atlas mod tree (the expected one-line mod.rs-class conflict with
    W1 is resolved at integration).
2.  **Glue direction**: Patch → Euclidean control net →
    `separation_certificate`. Exact Euclidean control points come from the
    landed `rational_point` (bd_bridge.rs:10809); the homogeneous pair
    form matches in-tree `HomogeneousPair` (homogeneous.rs, Lemma 2.3) and
    `Patch.data`'s stored numerator with strictly-positive weight
    admission.
3.  **Adaptive subdivision reuses the landed precedent**:
    `build_coarse_hierarchy` (bd_bridge.rs:11756) is the adaptive,
    certified, cached hierarchy pattern - mirror its discipline; do not
    invent a second hierarchy device. Record, per candidate pair: the
    depth at which separation FIRST fires, or a distinguished
    never-separates marker; the histogram aggregates depths.
4.  **Counter-ONLY**: the histogram changes NO verdict, gates NOTHING,
    prunes NOTHING in this packet (spec section 5). The census wiring
    rides `PairProjectionCensus` (S1-extended) with `merge_pair_census`
    additive fields + `#[serde(default)]`, and trace emission follows the
    S1 frozen patterns: append-only keys at the END of the aggregate
    trace_projection line, per-pair data on its OWN per-pair-immediate
    line (the streaming-flush pattern - a killed run keeps every line).
    Suggested aggregate key: `hull_sep_hist=` with a compact
    depth:count,depth:count encoding plus `hull_sep_never=`; per-pair head
    `hull_sep_diag` with `candidate=`, `depth=` (or `never`),
    `nodes=`. Byte-exactness of every EXISTING line is load-bearing.
5.  **Certificate math keeps the outward-rounded discipline** (spec
    section 4, contract 5): float direction search, certified decisions
    (`Expansion`/`CertifiedInterval` precedent; next_down/next_up). The
    counter must never record a separation the certificate did not
    certify.
6.  **No new dependencies.** separation_certificate is already in the
    tree; Cargo.toml/Cargo.lock are NOT in the write set. No new unsafe;
    no unwrap/expect outside tests. `vendor/truck/**` is read-only.

## Done-when

1. `cargo fmt --all -- --check` exit 0; `cargo check -p truck123d --locked
   --all-targets` green.
2. New suite `truck123d/tests/lp_w2_g2_hull_histogram.rs` green: (a)
   unit-weight and rational-weight fixture pairs with KNOWN ground truth
   (a separated net at depth d certifies at d; an intersecting net never
   separates); (b) the heredity property holds on subdivided children
   (separation at a parent implies the child histogram is consistent);
   (c) the trace emission contains the aggregate keys and per-pair lines
   with the frozen shapes; (d) zero verdict drift vs the landed suites.
3. Existing suites green UNMODIFIED (`cargo test -p truck123d --lib` plus
   the landed lp_* suites).
4. clippy clean on the diff.
5. RESULT.json at the worktree root AFTER the code commit (COMMIT BEFORE
   RESULT).

## Stop conditions

- `anchor_mismatch`: any measured anchor below its min - STOP, record.
- `device_gap`: separation_certificate cannot consume the net shape the
  glue produces - STOP with the exact signature mismatch; do NOT modify
  vendor/truck to make it fit.
- `verdict_drift`: any landed test verdict would change - STOP;
  counter-only means counter-only.
- `scope_guard`: >550 production LOC - STOP and record.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the
queue shim); do not invoke cargo by absolute path. H-3 float-comparison
opt-outs are SAME-LINE. `vendor/truck/**` and `corpus/ttc/**` untouched.
RESULT.json at the worktree root, committed before writing it.
