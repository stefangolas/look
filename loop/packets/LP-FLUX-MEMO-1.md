# WORK PACKET LP-FLUX-MEMO-1 — the flux hull memo: restrict each control net once per run, not once per consultation

Status: **READY** (authored 2026-09-29 at HEAD 4b5bae77). Class: design
(perf, schedule-only). Audit basis: session 64's line-level audit of the
boolean-volume flux scheduler (`integrate_patches_global`, bd_bridge.rs
~18823), the measured hot path past the ROUTE-3 frontier (the f1/monocoque
census LP-TANGENT-ROUTE-3-CENSUS: 26k+ refinements, queue 5-8k, ~3.8ms
each, wall past 600s in the refine phase).

## The measured defect (the audit)

Every node of every `q_has_contact_ranged` search (bd_bridge.rs ~17052)
calls `control_range` (~16675) → `child_net`/`child_weight_net` →
`sub_net` (~14088): a full tensor-product de Casteljau blossom of the
patch's control net at the cell's four ABSOLUTE knot values, into FRESH
`Vec` allocations (two nets per call, plus per-column/per-row temporaries).
That result depends ONLY on `(patch, cell)` — and the same (patch, cell)
pairs are re-derived millions of times per boolean op: the refine loop
(~18898-18988) consults `is_clear_candidates` for BOTH children at EVERY
refinement (26k+ measured), each consultation re-walking the same shallow
q-cell prefixes near the contact band, each node re-restricting the same
nets from the root. The landed `from_parent` origin telemetry reads 0
everywhere — the incremental path was designed (counters live) and never
wired.

## Design (pre-made; the worker churns)

**Pure memoization — NOT the incremental parent-bit path.** The packet's
one design decision: cache `sub_net`/`sub_weight_net` results per
`(patch, cell)` instead of deriving child nets from parent nets. Reasons:
(1) `sub_net` is a pure function of `(patch, cell)` with absolute-knot
blossoms, so a memo is BIT-IDENTICAL BY CONSTRUCTION — no new rounding
order, no certification question at all; (2) the incremental path's
bit-identity (one midpoint split from a parent net vs the root blossom at
absolute knots) is exactly the kind of last-ulp question this loop must
not open; (3) the win is the same: the recompute and the allocation churn
both die on hits.

1. **The memo.** A per-run cache keyed by the patch's stable identity and
   the cell's four `f64::to_bits()` values (cells are dyadic midpoints —
   bit-exact keys). It stores the restricted control net and the
   restricted weight net. Hits return the cached nets; misses compute via
   the UNCHANGED `sub_net`/`sub_weight_net` and insert.
2. **Lifetime — install/clear per `integrate_patches_global` call** (the
   landed `install_face_memo` guard pattern, characteristic.rs ~2912:
   install at entry, restore any enclosing memo at every exit including
   panic). NEVER a process-global thread-local: patch addresses can be
   recycled between boolean ops within one process with DIFFERENT nets —
   a pointer key is only sound inside one run's guard.
3. **Soundness under capacity.** A bounded entry cap (record it; suggest
   1<<20) falls through to recompute when full — a cache miss is slower,
   never different. Outputs are bit-identical with or without the memo,
   at any cap, in any fill order.
4. **Consumers.** `control_range` (~16675) and `density_interval`
   (~16753) go through the memo for their `child_net`/`child_weight_net`
   calls; `control_range`'s unit-cell fast path and `control_hull_of_patch`
   stay. The unit-cell key (u=0,v=0 bits) may memo the root clone too —
   harmless either way; pick one and say which in RESULT.json.
5. **Counters (exact, rendered).** `net_memo_hits`, `net_memo_misses`,
   `net_memo_entries`, `net_memo_capped` on a new `net_memo_diag` trace
   line, emitted at the integrate end (trap 4: a counter absent from door
   output is a finding — the line must render on the normal END-of-run
   dump, which the killed 600s census never reached).
6. **Scope guard.** This packet does NOT touch the refinement SCHEDULE
   (no arc direction, no split changes), no refusal kind, no tolerance,
   no cap semantics. The scheduler's pop order, the acceptance test and
   every certificate are byte-identical. It does NOT wire the A4W arc
   direction (booked next as LP-FLUX-ARM-1) and does NOT touch the
   `from_parent` incremental path (its telemetry stays as-is).

## Cost model (the cost-model law)

Per-op cost × op count: today's hull-test cost ≈ sub_net (~rows×cols
blossoms + ~2 net allocs + temporaries) × nodes-per-consultation
(≤ 4096 cap, typically tens) × |candidates| × 2 children × 26k
refinements. The memo replaces every REPEAT visit with one hash lookup +
clone-free read: predicted ≥ 90% hit rate on the shared-prefix
population, `is_clear_ns` down 3-10x, wall per 1000 refinements down
~1.5-3x, whole refine phase down ~1.5-3x (the clear-child witness and
queue overheads are untouched). FALSIFYING COUNTERS: `net_memo_hits /
net_memo_misses` (predicted ≥ 9:1 on the corpus row), `is_clear_ns`
before/after, `refinements` at equal target width (must be IDENTICAL —
bit-identity), and the door-level wall. If hit rate is low or the wall
does not move, the packet failed; do not widen caps to make it look
better.

## Pass criterion

Fixtures green + a booked post-landing census read (the ROUTE-3 census
recipe, stripped release, recorded numbers): `refinements` and every
certificate field BIT-IDENTICAL to the pre-packet run at the same HEAD's
options, wall down. The determinism bar (2 runs, counters bit-identical
excluding wall keys) is enforced by the driver as always.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   qtest green; clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` (union
   volume 17 vs 16) — reproduced at pre-merge HEAD 4de481c4, recorded in
   the LEDGER; it is OUTSIDE this packet's write set and does not block.
2. Fixtures in `tests/lp_flux_memo1.rs`: (i) bit-identity — a synthetic
   pair's full `BooleanVolumeCertificate` (bracket lo/hi, value, width)
   and `SchedulerStats.refinements` are BIT-IDENTICAL with the memo
   installed vs a run with the memo disabled (a test-visible off switch
   or fresh-process comparison through the installed-guard reset);
   (ii) hit-rate — the same shallow-prefix consultation pattern records
   `net_memo_hits > net_memo_misses`; (iii) capacity — a tiny cap
   produces bit-identical output with `net_memo_capped > 0`;
   (iv) lifetime — nested/marker guard restore leaves no cross-run
   contamination (a second op with recycled storage reads fresh nets);
   (v) the unarmed paths (cover build, witness classification outside
   the guarded scope) are byte-identical (equal-or-grown iron rule).
3. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   All cargo invocations go through the queue (the `cargo` on PATH IS
   the queue shim). Do not invoke cargo by absolute path; do not unset
   the shim. Write RESULT.json at the WORKTREE ROOT, not loop/results/.

```yaml
id:          LP-FLUX-MEMO-1
contract:    [LP-FLUX-MEMO-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-TANGENT-ROUTE-3]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_flux_memo1.rs
  - probe_out/
  - loop/results/LP-FLUX-MEMO-1.json
read_allow:
  - loop/results/LP-TANGENT-ROUTE-3-CENSUS.json
  - loop/results/LP-TANGENT-ROUTE-3.json
tests_required: [truck123d/tests/lp_flux_memo1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn sub_net' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn child_net' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn control_range' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn q_has_contact_ranged' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn integrate_patches_global' truck123d/src/bd_bridge.rs"}
  - {id: A6, min: 1, cmd: "grep -cE 'fn is_clear_candidates' truck123d/src/bd_bridge.rs"}
  - {id: A7, min: 7, cmd: "grep -cE 'contact_bracket' truck123d/src/bd_bridge.rs"}
  - {id: A8, min: 1, cmd: "grep -cE 'fn child_weight_net' truck123d/src/bd_bridge.rs"}
  - {id: A9, min: 5, cmd: "grep -cE 'sub_weight_net' truck123d/src/bd_bridge.rs"}
  - {id: A10, min: 1, cmd: "grep -cE 'fn density_interval' truck123d/src/bd_bridge.rs"}
budget:      {turns: 25, ctx_tokens: 110000}
```
