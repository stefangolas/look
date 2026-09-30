# WORK PACKET LP-FLUX-MEMO-2 — widen the net memo to the whole funnel run and make `sub_net` allocation-light

Status: **READY** (authored 2026-09-30 at HEAD db57040b). Class: design
(perf, schedule-only, bit-identical). Evidence basis: the session-64/65
H5 probe — two RIP-sampler batches on the live f1/monocoque run (unstripped
release, line tables): `membership::blossom` is 37%+ of in-module CPU,
`sub_net` itself + the heap-allocation cluster (`GetProcessHeap`,
`rust_alloc`, `push_mut`, `dealloc`) another ~35%; and the seed_diag
distribution shows 75 die-hard pairs holding 4,064s of 4,336s seed
accumulation while every named phase timer reads <0.5s. The sampler's
answer: the seed-side hull machinery runs `sub_net`→`blossom` UNMEMOIZED
(LP-FLUX-MEMO-1's guard wraps only `integrate_patches_global`), per call,
from root, into fresh Vecs — the same defect class, a different call site.

## Design (pre-made; the worker churns)

1. **Widen the memo lifetime: install at the per-op funnel entry** (the
   function owning the candidate loop that times `stage_seed_begin`,
   bd_bridge.rs ~24582), NOT per candidate and NOT only per integrate.
   The patches persist across a boolean operation's funnel AND its
   membership stage; one memo per op maximizes the hit population.
   - `install_net_memo` becomes NESTING-IDEMPOTENT: if a memo is already
     installed on this thread, the nested install REUSES it (depth
     counter on the guard) instead of installing a fresh empty one —
     otherwise the landed per-integrate install at
     `integrate_patches_global` would silently DISCARD the seed-phase
     entries. The guard's Drop restores the prior state exactly as the
     landed `install_face_memo` discipline does. This is the one subtle
     decision in the packet; state the semantics you implemented in
     RESULT.json.
2. **Allocation-light `sub_net`.** Add `sub_net_into(patch, cell, out:
   &mut Vec<[f64; 3]>)` that writes the same values into caller-owned
   storage (reusing capacity), with the landed `sub_net` wrapping it.
   Hoist `blossom`'s per-column/per-`k` temporaries into caller-reused
   scratch buffers threaded through from the same call site. Same
   arithmetic, same order, same values — BUFFER REUSE ONLY, so results
   are bit-identical by construction (the MEMO-1 argument, reused
   verbatim). `child_weight_net`/`sub_weight_net` get the same
   into-variant.
3. **Memo misses write through `sub_net_into` into the entry's own
   storage** — a miss costs one fill, a hit costs one clone-free read
   (return a clone for API stability; measure, and if the clone shows in
   the profile, say so in RESULT.json — do not change the public shape
   in this packet).
4. **Counters.** The landed `net_memo_*` counters continue (hits /
   misses / entries / capped); add nothing new except `net_memo_depth`
   (current nesting depth) on the existing `net_memo_diag` line, so the
   widened install is observable.
5. **Scope guard.** No scheduler change, no split change, no refusal or
   tolerance change, no new certification route. The seed stage's
   OUTCOMES and the membership stage's certificates are bit-identical:
   the memo stores exact sub-net results keyed by (patch, cell) and a
   miss recomputes the identical values. This packet's pass bar is
   BIT-IDENTITY of every certificate, every `SchedulerStats.refinements`,
   and every seed-stage typed outcome — the same bar MEMO-1 and CAND-1
   passed. (The ARM-1 schedule-only posture does NOT transfer.)

## Cost model (the cost-model law)

The sampler attributes >60% of in-module CPU to blossom + allocator
across BOTH sampled phases. Widening the memo population from
`integrate`-only to per-op multiplies the hit population by the seed
phase's consult volume (the 75 die-hard pairs run 89-218s of it each);
allocation-light misses remove the ~30% allocator tax on every fill.
Predicted: seed accumulated 4,336s → <1,500s; top-pair seed_diag elapsed
218s → <60s; wall 553s → membership-bounded. FALSIFYING COUNTERS:
`net_memo_hits/misses` on the seed-phase `net_memo_diag` lines (the
per-op wide install makes these non-zero during the seed stage — the
falsifying read is hits>0 OUTSIDE the integrate window), the seed_diag
elapsed distribution, and the door-level wall. If the seed-phase diag
shows zero memo traffic, the install site is wrong and the packet
failed.

## Pass criterion

Fixtures green + the booked post-fix census (2B recipe, stripped release,
recorded numbers): bit-identity of all certificates and `refinements` vs
the pre-packet run at the same options; seed elapsed distribution
collapsed; wall down.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   qtest green; clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` — does
   not block (recorded in the LEDGER).
2. Fixtures in `tests/lp_flux_memo2.rs`: (i) bit-identity on/off for the
   full certificate + `refinements` (the landed off switch); (ii) the
   seed-phase memo traffic is non-zero (a seed-stage hull consultation
   records hits — the falsifier above); (iii) nesting — a nested install
   does NOT clear the outer memo (assert entries survive); (iv)
   allocation-light path — `sub_net_into` reuses capacity across calls
   (assert no reallocation after warmup) with bit-identical values vs
   `sub_net`; (v) determinism across repeated runs; (vi) the unarmed
   paths outside any guard are byte-identical (equal-or-grown).
3. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   The RESULT.json `"status"` field MUST be exactly `"done"` (lowercase)
   — the operator's landable-status list is closed. All cargo
   invocations go through the queue (the `cargo` on PATH IS the queue
   shim). Do not invoke cargo by absolute path; do not unset the shim.
   Write RESULT.json at the WORKTREE ROOT, not loop/results/.

```yaml
id:          LP-FLUX-MEMO-2
contract:    [LP-FLUX-MEMO-2]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-FLUX-ARM-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_flux_memo2.rs
  - probe_out/
  - loop/results/LP-FLUX-MEMO-2.json
read_allow:
  - loop/results/LP-FLUX-WAVE-CENSUS.json
  - loop/results/LP-FLUX-MEMO-1.json
tests_required: [truck123d/tests/lp_flux_memo2.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn install_net_memo' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 3, cmd: "grep -cE 'install_net_memo\\(\\)' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn sub_net' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn blossom' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn integrate_patches_global' truck123d/src/bd_bridge.rs"}
  - {id: A6, min: 1, cmd: "grep -cE 'fn control_range' truck123d/src/bd_bridge.rs"}
  - {id: A7, min: 1, cmd: "grep -cE 'fn build_hierarchies' truck123d/src/bd_bridge.rs"}
  - {id: A8, min: 27, cmd: "grep -cE 'NetMemo' truck123d/src/bd_bridge.rs"}
  - {id: A9, min: 1, cmd: "grep -cE 'fn emit_net_memo_summary' truck123d/src/bd_bridge.rs"}
budget:      {turns: 25, ctx_tokens: 110000}
```
