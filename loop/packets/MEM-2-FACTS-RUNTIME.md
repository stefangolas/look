# WORK PACKET MEM-2-FACTS-RUNTIME — kill the JSON/tree-walk overhead in the bd_facts path

The 2026-09-16 runtime analysis
(`docs/HANG_DIAGNOSIS_MEMBERSHIP_PROFILING.md` section 6, whole-run
stack-return-address sampling over f1/monocoque 27.0 s,
f1/engine_cover 15.7 s, f1/cockpit 47.3 s) measured the >10 s rows as
DOMINATED by representation overhead, not geometry:
`content_key` serializes the entire subtree to JSON on every memo
lookup (bd_bridge.rs:4490); `tree_facts_uncached` (4734) re-derives
the whole growing tree per boolean verb (O(N^2) per script);
`flux_tree` (12681) rebuilds the FluxNode tree per call; the
`HierarchyOracle` membership re-runs per BVH node with no cross-call
amortization. This packet removes the overhead without changing any
certified number.

```yaml
id:          MEM-2-FACTS-RUNTIME
contract:    [MEM-2-FACTS-RUNTIME]
class:       design
crates:      [truck123d]
depends_on:  [MEM-1-SUBDIVISION-HIERARCHY]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/membership_facts_runtime.rs
read_allow:
  - docs/HANG_DIAGNOSIS_MEMBERSHIP_PROFILING.md
  - vendor/truck/truck-certified/src/formal/exact.rs
tests_required: [truck123d/tests/membership_facts_runtime.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE '\\bfn content_key\\b' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE '\\bfn tree_facts_uncached\\b' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE '\\bfn count_and_union\\b' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE '\\bfn top_volume_bracket\\b' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 1, cmd: "grep -cE '\\bfn flux_tree\\b' truck123d/src/bd_bridge.rs"}
budget:      {turns: 55, ctx_tokens: 160000}
```

Anchors measured 2026-09-16 at the MEM-1 merge HEAD (A1=1, A2=1, A3=1,
A4=1, A5=1). Re-measure at dispatch.

## Pre-made judgements (do not relitigate; deviations go in RESULT notes)

1. **Bit-identical facts is the invariant.** Every Facts record
   (solid_count, volume, volume_bracket, bbox, seam_mismatch,
   boolean_events, blend, label, color, rows, fold, scheduler,
   hierarchy) must be bit-identical to the pre-change computation for
   the same input tree. The existing facts_cache tests and the
   membership/retire suites pass UNMODIFIED and are the regression
   gate. No certified number may change provenance: caching changes
   WHERE a number comes from, never HOW it is computed.
2. **`content_key` without serialization (L4490).** Replace the
   `serde_json::to_vec` key computation with a canonical structural
   hash computed by a visitor over `TreeNode` (hash enum
   discriminants, then fields in declaration order; f64 fields hashed
   by their `to_bits()` so hashing is exact, never float-canonicalizing).
   Keys are process-local memo keys; cross-run stability is NOT
   required. The subtree walk must NOT allocate per node (no
   intermediate `Value`, no `String`): hash into a single running
   hasher passed by `&mut`.
3. **Per-subtree memoization.** `count_and_union` and
   `top_volume_bracket` consult the existing content-keyed memo for
   each child subtree before descending; only content-novel subtrees
   recurse. Composable facts (solid_count, bbox) may compose from
   child records; the volume bracket of a node is memoized by the
   node's own content key and NEVER derived from child brackets by an
   algebraic rule (subtract/intersect brackets are not child-composable
   - they re-run the certified funnel only when the node itself is
   novel). Bit-identical outputs (judgement 1) are the arbiter if any
   composition looks ambiguous.
4. **Cross-call hierarchy/flux-tree reuse.** The MEM-1 per-patch
   subdivision hierarchies and the `flux_tree` FluxNode tree are
   functions of the operand patches, which recur across the verbs of
   one corpus script. Extend the existing
   `PATCH_CACHE_HITS`/thread-local cache pattern: content-keyed
   (judgement 2's hasher) caches for (a) per-patch subdivision
   hierarchies, (b) per-operand FluxNode trees. Cache size bounded
   (LRU or clear-on-overflow at 64 entries per cache); a bound breach
   clears, it never evicts into incorrectness.
5. **The `HierarchyOracle` membership amortization.** Within one
   `bd_facts` call, the oracle's per-node membership verdicts memoize
   by node canonical id + other-operand hull (the inputs that
   determine the verdict); cross-call reuse rides the same
   content-keyed caches per judgement 4.
6. **No public-signature changes.** `bd_facts` keeps its JSON-in /
   JSON-out pyo3 boundary (the door contract is frozen); all changes
   are internal to bd_bridge.rs. The one-parse-at-entry /
   one-serialize-at-return shape of the boundary stays.

## Done-when

1. `cargo check -p truck123d --tests --locked` green.
2. `cargo test -p truck123d --test membership_facts_runtime --locked`
   green: the new suite covers (a) bit-identical Facts before/after
   for a corpus of constructed trees (build reference records by
   computing Facts both through the memo-cold path and via repeated
   calls - they must compare equal exactly), (b) the budget/LRU bounds
   hold, (c) content-key equality classes (identical trees share keys;
   a 1-ulp change changes the key).
3. Existing suites green unmodified: facts_cache, membership,
   membership_subdivision, atlas retire/BVH suites the tree carries.
4. `cargo fmt -p truck123d -- --check`; `cargo clippy -p truck123d
   --lib --locked` clean on the diff.
5. **The three-row door probe, recorded in RESULT.json** (fresh python
   per row, serial, quiet machine, 120 s cap): f1/engine_cover,
   f1/monocoque, f1/cockpit walls + verdicts via
   `python door.py --engine truck <tree> <module> <entry> <args_json>
   <stl>` from `corpus/ttc/`. Targets (the packet's performance
   obligation, measured on the same quiet machine): engine_cover
   < 10 s, monocoque < 15 s, cockpit < 30 s - each also strictly
   faster than its MEM-1 baseline (15.7 / 27.0 / 47.3 s). Verdicts
   must be unchanged from the MEM-1 probe (construct stays construct,
   typed refusal stays the same typed case).
6. `RESULT.json` at the worktree root (gitignored; orchestrator files
   it).

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS
the queue shim). Do not invoke cargo by absolute path; do not unset
the shim. H-3: float comparisons in tests take a same-line `// H-3`
opt-out. Do not edit `vendor/truck/**` (`exact.rs` is read_allow
reference only) or `corpus/ttc/door.py`.
