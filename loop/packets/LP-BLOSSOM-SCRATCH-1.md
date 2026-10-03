# WORK PACKET LP-BLOSSOM-SCRATCH-1 - thread persistent scratch through every hot blossom/sub_net call site; kill the allocating wrappers

Status: **SUPERSEDED** (folded into LP-ARM-BLOSSOM-1, 2026-10-03) (authored 2026-10-03 at HEAD 0f7692e8). Class: design
(perf; the RIP-attributed fix). Evidence: RIP-ATTRIBUTION-SEED-BLOCK
(loop/rip_histogram.txt) - 2,247 in-module samples on the f1/monocoque
funnel: `blossom_into` (bd_bridge.rs:14657-14659) = ~33%, Vec ALLOCATION
machinery (push_mut/raw_vec grow/swap_chunk/write) = ~22%+. The root
cause: the allocating wrapper `blossom` (bd_bridge.rs ~14504) constructs
fresh `work`/`next` Vecs per call and is STILL ON HOT CONSULT PATHS
despite MEMO-2's scratch-based `blossom_into`; every memo-miss consult
allocates. The same audit applies to `sub_net` vs
`sub_net_into_scratch`.

## Design (pre-made; the worker churns)

1. **The audit.** Enumerate EVERY call site of the allocating wrappers
   (`blossom`, `sub_net`, and any other per-call-allocating evaluation
   helper in the consult path). Classify: hot path (inside
   `run_pair_census`/gate/trace consult flows) vs cold (setup,
   one-shot).
2. **The fix.** Hot sites call the scratch variants with caller-owned
   or thread-local scratch (the landed MEMO-2 pattern:
   `NET_SUBDIV_SCRATCH` RefCell). The allocating wrappers survive ONLY
   for cold sites, marked with a comment naming the cold justification.
   No arithmetic changes: same operations in the same order, results
   bit-identical (the MEMO-2 invariant).
3. **The falsifiable cost model (packet law).** Predicted: the
   allocation-frame sample share (push_mut + raw_vec + swap_chunk +
   write/copied from the RIP histogram, ~22%+) collapses below 5% in a
   re-profile of the same funnel window, and wall drops proportionally
   to the removed allocator churn (target: 10-20% of the untimed seed
   block). Falsifying counter: a re-run of loop/rip_inline2.py against
   the fixed build showing the alloc frames still above 5%.
4. **Scope guard.** No memo semantics change, no consult-order change,
   no arithmetic change. Byte-identical outputs on the whole suite.

## Cost model

Per-op cost: one heap alloc/free pair per consult removed (~1.2M
consults/run); op count unchanged. Predicted wall: the alloc share of
the in-module samples converts ~1:1 to wall (memory-bound inner loops).

## Pass criterion

Fixtures green (byte-identity) + the re-profile shows the alloc-frame
share collapsed + wall improvement recorded.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_blossom_scratch1.rs`: (i) bit-identical
   outputs between the old wrapper path and the scratch path on fixed
   inputs (the MEMO-2 invariant, asserted); (ii) a hot-path call-site
   census: zero allocating-wrapper calls reachable from
   run_pair_census (source-pinned); (iii) determinism.
3. **The re-profile**: loop/rip_inline2.py against the fixed profiled
   build on the monocoque funnel window; the histogram in RESULT.json
   with the alloc-frame share before/after.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-BLOSSOM-SCRATCH-1
contract:    [LP-BLOSSOM-SCRATCH-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-TRACE-EXIT-3]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_blossom_scratch1.rs
  - probe_out/
  - loop/results/LP-BLOSSOM-SCRATCH-1.json
read_allow:
  - loop/results/CENSUS-TRACE-EXIT-3.json
  - loop/rip_histogram.txt
tests_required: [truck123d/tests/lp_blossom_scratch1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn blossom_into' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn sub_net_into_scratch' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'NET_SUBDIV_SCRATCH' truck123d/src/bd_bridge.rs"}
budget:      {turns: 20, ctx_tokens: 100000}
```
