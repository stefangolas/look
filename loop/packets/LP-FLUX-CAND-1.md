# WORK PACKET LP-FLUX-CAND-1 — inherit the live candidate set down the refine tree: a parent-certified separation is a child-certified separation

Status: **READY** (authored 2026-09-29 at HEAD 6971f413). Class: design
(perf, work-reduction with bit-identical outputs). Audit basis: session
64's line-level audit of `integrate_patches_global` (bd_bridge.rs
~18823) — every refinement consults `is_clear_candidates` (~17130) over
the task's FULL root candidate set `C(unit)` for BOTH children, though
each consultation certifies most candidates SEPARATED and re-tests them
again at every level.

## The soundness core (one monotonicity fact, stated precisely)

The child control net's hull is contained in the parent's: every child
control point is a convex combination of the parent's (de Casteljau), so
`control_range(q, child_cell)`'s hull ⊆ `control_range(q, parent_cell)`'s
hull for the SAME patch q, and `control_range(p, child) ⊆ control_range(p,
parent)` on the p side. `ranges_separate_ranged` (~16982) certifies
separation by coordinate-wise box disjointness of the two hulls — so a
candidate certified separated against the PARENT cell is certified
separated against EVERY descendant cell. Descendants never need to
re-test it.

## Design (pre-made; the worker churns)

1. **`GlobalCell` gains `live: Vec<u32>`** — the candidate indices NOT
   certified separated during the cell's own consultation, in ascending
   candidate-index order (deterministic; never re-sorted).
2. **The consultation returns what it learned.** Add a sibling of
   `is_clear_candidates` (~17130) that returns
   `(cleared: bool, still_live: Vec<u32>)`: the loop keeps the early
   return on first contact, but every candidate it certified SEPARATED
   (the `q_has_contact_ranged(...) == false` outcomes before the return)
   is dropped from `still_live`; untested candidates (from the first
   contact onward) stay. `is_clear_candidates` itself stays, byte-identical,
   for its other callers.
3. **The refine loop consults `item.live`, not `task.candidates`**
   (~18953-18962): each child's consultation scans ONLY the parent's
   live set and produces the child's own (smaller or equal) live set.
   An empty inherited live set means the child is CLEAR with NO
   consultation at all. The seeding site (~18853) runs the full
   `task.candidates` scan and populates the seed residual's live set.
   The `task.cover.iter().any(intersects)` check is unchanged.
4. **Bit-identity is the PASS BAR.** The booleans are provably identical
   (the monotonicity fact above — a full rescan would return `separated`
   for exactly the candidates the inheritance already dropped), the pop
   order, the split schedule, the width-gate sums and the acceptance
   timing are untouched: `refinements` and every certificate field are
   BIT-IDENTICAL to the pre-packet run at the same options. This is the
   same bar LP-FLUX-MEMO-1 passed. (Contrast with LP-FLUX-ARM-1, which
   changes the schedule — that bar does not transfer here because here
   NOTHING changes but the amount of work per consultation.)
5. **Counters (exact, rendered).** `cand_live_root_total`,
   `cand_scans_saved`, `cand_consults_skipped_clear` on a new
   `cand_inherit_diag` trace line at integrate end (rendered — trap 4).
6. **Scope guard.** No schedule change, no split change, no cap or
   tolerance change, no refusal change. The heap/pop-order question was
   AUDITED and DEMOTED (~1% of wall; and the f64 re-summation order a
   heap would introduce breaks bit-identity) — do NOT touch the pop
   scan or the width-gate sum in this packet. The A4W arming is
   LP-FLUX-ARM-1's, not this packet's.

## Cost model (the cost-model law)

Per-op cost × op count: today's consultation cost ≈ |C(unit)| ×
q_has_contact_ranged × 2 children × refinements. Inherited live sets
shrink geometrically (each level certifies the hull-separated candidates
away; near-clear regions collapse to empty), so the total scan work
drops from |C(unit)| × 2^depth-ish to Σ|live_at_depth|. Predicted 2-5x
off the `is_clear_ns` share on the corpus row (the share the audit
measured as a leading per-refinement cost). FALSIFYING COUNTERS:
`cand_scans_saved / cand_live_root_total` (predicted > 50% saved by
mid-depth), `is_clear_ns` before/after at equal `refinements`, and the
wall. `refinements` MUST be identical — a change means the inheritance
is UNSOUND and the packet fails; do not adjust anything to mask it.

## Pass criterion

Fixtures green + the booked post-landing census read (2B recipe, stripped
release): `refinements` and all certificate fields bit-identical to the
pre-packet run at the same options; `is_clear_ns` and the wall down; the
driver's 2-run determinism bar green.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   qtest green; clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` (union
   volume 17 vs 16) — REPRODUCED at pre-merge HEAD 4de481c4 and recorded
   in the LEDGER; outside this write set; does not block.
2. Fixtures in `tests/lp_flux_cand1.rs`: (i) bit-identity — a synthetic
   pair's full `BooleanVolumeCertificate` and `SchedulerStats.refinements`
   are bit-identical with the inheritance on vs off (a test-visible off
   switch); (ii) the live sets shrink monotonically along a lineage
   (assert on the counters or an instrumented fixture); (iii) an empty
   inherited live set skips the consultation entirely (counter) and the
   cell still certifies identically; (iv) early-return semantics — a
   contact parent's untested candidates stay in the child's live set and
   are consulted there; (v) the unarmed callers of `is_clear_candidates`
   are byte-identical (equal-or-grown iron rule); (vi) determinism:
   repeated runs identical.
3. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   The RESULT.json `"status"` field MUST be exactly `"done"` (lowercase)
   — the operator's landable-status list is closed; a custom token
   stalls the overnight loop. All cargo invocations go through the
   queue (the `cargo` on PATH IS the queue shim). Do not invoke cargo
   by absolute path; do not unset the shim. Write RESULT.json at the
   WORKTREE ROOT, not loop/results/.

```yaml
id:          LP-FLUX-CAND-1
contract:    [LP-FLUX-CAND-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-FLUX-MEMO-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_flux_cand1.rs
  - probe_out/
  - loop/results/LP-FLUX-CAND-1.json
read_allow:
  - loop/results/LP-TANGENT-ROUTE-3-CENSUS.json
  - loop/results/LP-FLUX-MEMO-1.json
tests_required: [truck123d/tests/lp_flux_cand1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn is_clear_candidates' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn integrate_patches_global' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'struct GlobalCell' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn q_has_contact_ranged' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn ranges_separate_ranged_origin' truck123d/src/bd_bridge.rs"}
  - {id: A6, min: 7, cmd: "grep -cE 'contact_bracket' truck123d/src/bd_bridge.rs"}
  - {id: A7, min: 1, cmd: "grep -cE 'fn control_range' truck123d/src/bd_bridge.rs"}
budget:      {turns: 25, ctx_tokens: 110000}
```
