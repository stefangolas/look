# WORK PACKET LP-FLUX-ARM-2 — the flux arc producer consults at contact-cover scale, not domain scale

Status: **READY** (authored 2026-09-30 at HEAD bea880c5). Class: design
(perf, schedule-only). Evidence: LP-FLUX-ARM-1's corpus falsification —
the producer certified ZERO arc samples on f1/monocoque (0
`flux_arm_diag` lines, refine count 28k unchanged) because its consult
box was (contact-cover bbox in (u,v)) × (q's FULL unit (s,t) domain) —
the seed machinery refuses at that coarse scale (the DIAG-2/ROUTE-2
coarse-box lesson, third instance of the class). The membership call's
533s serial wall is bounded by the isotropic refinement count that the
arc direction would cut.

## Design (pre-made; the worker churns)

1. **Joint cover-cell consult boxes.** For each `GlobalPatchTask` with a
   nonempty contact cover and each of its candidates q: build the JOINT
   overlap boxes — for p-side cover cell `pc` and q-side cover cell `qc`
   (q's own cover against [p], computed via the landed `cover_boxes`
   ~17163 with the same depth, cached per (p,q) candidate pair), keep
   the pairs whose control hulls OVERLAP (the landed
   `ranges_separate_ranged` negation, reusable verbatim). Each
   overlapping (pc, qc) pair defines the 4D consult box
   (pc.(u,v) × qc.(s,t)) — a box at CONTACT scale, where the seed
   machinery's Krawczyk closes (the probe's conditioning ~3.4).
2. **Deterministic selection.** Take the ≤ 8 overlapping pairs with the
   smallest joint volume (deterministic tie-break by (pc, qc) index
   ascending), run the LANDED `characteristic::seed_pair` on each (the
   PatchCharPair adapter, unchanged), collect certified arc samples
   exactly as ARM-1 defined (cap 32/task, first-certified-first,
   refused consults contribute nothing).
3. **Everything else from ARM-1 unchanged:** the consumer at the pop
   site, the staleness guard, the counters (`arm_samples`,
   `arm_tasks_consulted`, `arm_consults_refused`, `arm_producer_us`),
   the schedule-only posture, the soundness bars (fixture brackets
   contain the analytic value; ARM vs pre-ARM overlap; 2-run
   determinism; unarmed paths byte-identical; refinements EXPECTED to
   change).
4. **q-side cover caching.** The per-(p,q) q-side cover is computed once
   per candidate pair per op and stored beside the task (a Vec on the
   task or a side map) — NOT per refinement. Budget it: the cover cost
   is the landed `cover_jobs` cost shape (rayon, work-budgeted).

## Cost model

Consult count: ≤ 8 × tasks × seed-consult cost at CONTACT-scale boxes
(the seed machinery's cost scales with box volume — the coarse-box
refusals previously burned full-domain E4/node budgets for nothing).
Predicted: `arm_samples` > 0 on the corpus (ARM-1's falsified read
flips), refine count 28k → materially down (the band-aspect lever
finally engages), the 533s membership call → bounded by the trace-exit
and cover costs plus a fraction of the refine loop. FALSIFIER: the
census's `flux_arm_diag` (rendered) — if `arm_samples` is still 0 on
f1/monocoque, the joint-box scale is still too coarse and the packet
failed honestly; the next lever is the trace-bridged membership
certificate, not more box shrink.

## Pass criterion

Fixtures green (ARM-1's suite plus the joint-box fixtures) + the
post-fix census: `arm_samples` > 0 on f1/monocoque, `refinements`
materially down, wall down, determinism bar green.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   qtest green; clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` — does
   not block (recorded in the LEDGER).
2. Fixtures in `tests/lp_flux_arm2.rs`: (i) a pair whose arc samples
   certify ONLY at cover scale (the ARM-1 consult box too coarse)
   produces `arm_samples > 0` under this packet; (ii) the ARM-1 bars
   re-run green (bracket validity, overlap, determinism); (iii) the
   q-side cover caches per (p,q) (assert the cover build count); (iv)
   unarmed tasks byte-identical (equal-or-grown); (v) the sample
   selection is deterministic across runs.
3. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   The RESULT.json `"status"` field MUST be exactly `"done"` (lowercase)
   — the operator's landable-status list is closed. All cargo
   invocations go through the queue (the `cargo` on PATH IS the queue
   shim). Do not invoke cargo by absolute path; do not unset the shim.
   Write RESULT.json at the WORKTREE ROOT, not loop/results/.

```yaml
id:          LP-FLUX-ARM-2
contract:    [LP-FLUX-ARM-2]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-H7-RENDER-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_flux_arm2.rs
  - probe_out/
  - loop/results/LP-FLUX-ARM-2.json
read_allow:
  - loop/results/LP-FLUX-WAVE-CENSUS.json
  - loop/results/LP-FLUX-ARM-1.json
tests_required: [truck123d/tests/lp_flux_arm2.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn integrate_patches_global' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 3, cmd: "grep -cE 'fn cover_boxes' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 4, cmd: "grep -cE 'flux_arm_diag' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 4, cmd: "grep -cE 'arm_samples' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn cover_jobs' truck123d/src/bd_bridge.rs"}
budget:      {turns: 25, ctx_tokens: 110000}
```
