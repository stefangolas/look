# WORK PACKET LP-NETSHAPE-1 - measure the patch net shapes and miss locality; decide lever 1 before designing it

Status: **READY** (authored 2026-10-02 at HEAD f8faf994). Class: design
(measurement probe; SEED_BOTTLENECK_THEORY section 11 lever 1's
empirical gate). Evidence: the untimed 91% block (~3,219 thread-seconds
over <=1.2M memo misses = milliseconds per miss) implies LARGE nets —
but no census capture records r, c, the degree, or the span structure
of the monocoque patch set. Lever 1 (Bezier-span extraction + knot-
aligned covers: 3+ orders of magnitude on the dominant term) APPLIES
only if the patches are low-degree multi-span B-splines; if they are
single high-degree Bezier patches it is void and lever 2 is a constant
~5x. This packet measures; it does not design.

## Design (pre-made; the worker churns)

1. **The dump.** A LOOK_TRACE-gated `net_shape_diag` line at patch
   record time (the recording layer): `net_shape_diag
   id=<patch digest> rows=<r> cols=<c> deg_u=<p> deg_v=<q>
   spans_u=<s_u> spans_v=<s_v> rational=<0|1>`. The knot vectors are
   already in the surface structure; spans = distinct interior knots.
   Emitted once per distinct patch (dedup by digest).
2. **The probe run.** Stage the f1/monocoque row (2B recipe, ONE run,
   LOOK_TRACE=1) and RECORD in RESULT.json the full distribution:
   rows x cols histogram, degree(s), span counts, rational fraction,
   and the total control points across distinct patches. If the worker
   environment cannot stage the row, attribute on the largest available
   corpus row and say so.
3. **The locality read.** From the same run's net_memo_diag /
   census counters: misses per distinct (patch, cell) key vs repeat
   consultations (cross-pair reuse share) - this decides how much
   lever 2's memo-simplification is worth.
4. **Scope guard.** NO kernel behavior change: one diag line, emitted
   under LOOK_TRACE, deduped. No lever lands here. The deliverable is
   the distribution and the decision it forces:
   - bicubic multi-span dominant -> lever 1 (span extraction + knot-
     aligned cover tops) is booked as the design packet;
   - single high-degree Bezier dominant -> lever 1 VOID, lever 2
     (parent-net carrying) is the design packet, constant ~5x;
   - mixed -> both, weighted by control-point share.

## Cost model

Trivial. The value: 3+ orders of magnitude on the dominant seed term is
the largest performance lever in the program's history and its
applicability is currently UNKNOWN. Measuring first costs one diag line;
designing blind costs a dispatch on the wrong lever.

## Pass criterion

The distribution recorded in RESULT.json + the lever decision stated
and justified by it. No correctness bars (no behavior change); the
unarmed byte-identity and determinism conventions still apply.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff.
2. Fixtures in `tests/lp_netshape1.rs`: (i) the diag line renders the
   correct r/c/degree/spans for a constructed multi-span surface;
   (ii) dedup by digest emits once per distinct patch; (iii) unarmed
   byte-identity; (iv) determinism.
3. RESULT.json at the worktree root (the distribution inline). COMMIT
   BEFORE writing RESULT.json. Status exactly `"done"`. All cargo
   through the queue shim. RESULT at the WORKTREE ROOT.

```yaml
id:          LP-NETSHAPE-1
contract:    [LP-NETSHAPE-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-TRACE-EXIT-3]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_netshape1.rs
  - probe_out/
  - loop/results/LP-NETSHAPE-1.json
read_allow:
  - loop/results/CENSUS-TRACE-EXIT.json
  - docs/SEED_BOTTLENECK_THEORY.md
tests_required: [truck123d/tests/lp_netshape1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn unit_weight' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'struct Patch' truck123d/src/bd_bridge.rs"}
budget:      {turns: 16, ctx_tokens: 80000}
```
