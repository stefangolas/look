# WORK PACKET LP-DIEHARD-DUMP-1 - the one-shot full-state characterization of the die-hard class: compensated minor magnitudes, stall ladders, and pair-identity clustering for every event, in one instrumented run

Status: **READY** (authored 2026-10-04 at HEAD db1cbd7f). Class: survey
(instrumentation + a dump; NO fix, NO behavior change - the fix design
reads off the distributions this packet produces). MOTIVATION (owner
directive): the incremental probe-and-fix loop spent a packet per
hypothesis on this class; the class is now known (CERT-FIXTURE-1:
certified-regular rank-3 points; DIEHARD-TANGENT-1: the interval
cofactor floor sits above the true minors; DISJOINT-ROUTE-1: the 84
projection refusals are the same trace-stall population). What is
missing is the DISTRIBUTION - one run that dumps the complete
per-event state, from which the fix (or the boundary) is designed once.

## Design (pre-made; the worker churns)

1. **The per-event dump record.** Extend the seed/trace telemetry so
   that each of these events emits ONE structured record (the existing
   LOOK_TRACE line stream; a stable `diehard_dump` prefix, one line of
   key=value pairs, parseable by the driver's stderr capture):
   * Trigger: `zero_norm` seed collapse OR `step_floor` direction stall
     (both exit_seal sites; the record names which).
   * Identity: the candidate pair indices (the two patch ids), the leaf
     ordinal, the direction (+/-) for stalls.
   * Certificate context: the certified root (4 floats), the root
     enclosure R (per-axis lo/hi), the box X half-widths.
   * **The compensated minor magnitudes**: the four 3x3 minors of the
     point Jacobian evaluated through the landed `det3_dd` compensated
     route (LP-COFACOTOR-DD-1's helper) - as (hi, lo) double-double
     pairs rendered at full precision, PLUS the entry half-widths of
     the interval Jacobian at the 1-ULP cell (the enclosure-error
     scale).
   * **The stall ladder** (stall records only): the attempted step
     sizes from the march's last direction (the sequence the halving
     loop took down to the floor), the final slab width, the contraction
     factor at the last accepted slab.
   * **The surface export** (the owner's outside-analysis requirement):
     per event, the TWO patches' full control nets (rows, cols, the
     control points, the weights - exact float values renderable as
     exact rationals), the parameter boxes of the two patches
     involved in the certified root, and the certified root itself.
     With rank DF = 3 proven on the box, the exported pair is the
     COMPLETE raw material for outside analysis: the cleared contact
     system `G_poly = w_q A_p - w_p A_q` is a polynomial in (u, v, s, t)
     reconstructible exactly from the nets, its point Jacobian at the
     certified root is computable in EXACT rational arithmetic (float
     coefficients are exact rationals - the true cofactor vector and
     the true minor magnitudes have NO cancellation floor outside
     float), and the contact curve's local normal form (tangent,
     curvature scale, box-exit directions, the march's required step
     scale) follows by series expansion. The export makes the
     characterization consumable by any outside process (a CAS, a
     symbolic modeler, or an agent) without pipeline access.
2. **The runs.** One instrumented driver run per row: f1/monocoque AND
   f1/engine_cover (the 506-pair row comes free - the same dump
   applies; its population is the generalization read). Records land in
   the census JSON's stderr capture as today.
3. **The offline analysis (the orchestrator's or an outside process's -
   not the worker's).** The worker files the dumps; the packet does NOT
   require the analysis. The analysis consumes the per-event records
   AND the surface exports, producing: the exact (rational-arithmetic)
   cofactor magnitudes at each certified root - the true
   near-tangency depth with no float floor; the minor-magnitude
   histogram (decade buckets); the enclosure-error-to-minor ratio
   distribution; the stall-ladder step-size histogram; the pair-id
   clustering against the build123d tree (WHICH features the events
   live on); and, where warranted, the contact curve's local normal
   form per exported pair. The fix packet (or the boundary
   declaration) is designed from those in one pass.
4. **Scope guard.** INSTRUMENTATION ONLY: no decision path reads the
   dump; the event outcomes are byte-identical; the dump renders only
   under LOOK_TRACE; the compensated evaluation at the dump site does
   not alter the seed path's own behavior (it reads the same entries).
   The certification chain is FROZEN. bd_bridge.rs untouched if the
   telemetry sites live in the atlas modules (they do - both trigger
   sites are in tangent_tube.rs).
5. **Cost-model law compliance.** The measurement's falsifier is its
   own completeness: every zero_norm event and every step_floor stall
   in the run must carry exactly one dump record (counts asserted
   against the existing exit_seal histogram in the same run).

## Cost model

One instrumented run per row (~2-4 min each, warm) + the dump lines.
The value: converts the remaining die-hard program from N
hypothesis-fix packets to ONE analysis + ONE fix. The falsifier of the
approach: if the dump's distributions show the convertible population
is empty (true minors below the enclosure error everywhere) AND the
stall ladders show microscopic steps at every stall, then the class is
genuinely boundary-grade and the declaration follows with numbers -
that outcome costs one packet total, which is the point.

## Pass criterion

The dump records complete (count-asserted against the exit_seal
histogram) for both rows + determinism (two runs, identical record
sets modulo wall-clock) + zero behavior change (existing counters
bit-identical).

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_diehard_dump1.rs`: (i) a constructed collapse
   event emits a complete dump record (every key present); (ii) a
   constructed stall emits the ladder record; (iii) the record count
   matches the exit_seal histogram in the fixture run; (iv) trace-off
   no-op; (v) determinism.
3. Both rows' instrumented runs filed to `probe_out/diehard_dump1/`
   (the raw stderr captures + the extracted record sets as JSON).
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-DIEHARD-DUMP-1
contract:    [LP-DIEHARD-DUMP-1]
class:       survey
crates:      [truck123d]
needs:       []
depends_on:  [LP-COFACOTOR-DD-1]
write_allow:
  - truck123d/src/atlas/tangent_tube.rs
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_diehard_dump1.rs
  - probe_out/diehard_dump1/
  - loop/results/LP-DIEHARD-DUMP-1.json
read_allow:
  - loop/results/LP-COFACOTOR-DD-1.json
  - loop/results/LP-DIEHARD-TANGENT-1.json
  - loop/results/CENSUS-7-MONOCOQUE.json
tests_required: [truck123d/tests/lp_diehard_dump1.rs]
anchors:
  - {id: E1, min: 1, cmd: "grep -cE 'zero_norm' truck123d/src/atlas/tangent_tube.rs"}
  - {id: E2, min: 1, cmd: "grep -cE 'step_floor' truck123d/src/atlas/tangent_tube.rs"}
  - {id: E3, min: 1, cmd: "grep -cE 'fn det3_dd' truck123d/src/atlas/tangent_tube.rs"}
budget:      {turns: 16, ctx_tokens: 80000}
```
