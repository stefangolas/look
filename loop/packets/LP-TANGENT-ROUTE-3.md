# WORK PACKET LP-TANGENT-ROUTE-3 — at a tangential face, subdivide first; the fold route is the last resort, not the first

Status: **READY** (authored 2026-09-29 at HEAD b71cd4db). Class: design
(flow repair, second stage — see docs/SEED_BOTTLENECK_THEORY.md §8.3 and
STATE session 63's deciding census). Depends on the landed
LP-TANGENT-ROUTE-1/2 (the fold route and the true-code propagation are in
the tree and stay).

## The measured defect (deciding census LP-TANGENT-ROUTE-2-CENSUS, 2 runs)

The fold route is LIVE and FUTILE on the failing monocoque cut: 3,464
attempts, 433 stagnation fallbacks, **zero** `fold_propose_converged`,
zero certifications — and the wall ROSE 96 → 344s paying for them. The
armed float probe read 136/139 refused pairs with genuine contact zeros
(residuals ~1e-13, conditioning ~3.4 — well-conditioned REGULAR points).
The failing faces hold **TWO CLOSE CROSSINGS** of `xⱼ = c`
(near-tangency at the leaf box scale), not folds: `Sⱼ` has no certifiable
root at the coarse box scale, and face Krawczyk fails for the same
reason — the two roots are not separated at that scale. The cure is the
standard subdivision move, not fold certification.

## The consumer contract (read this session — the 1a reading task, decision (a) is pre-made from it)

`tangent_tube.rs` `project_pair_tubes` (lines 1228-1335) consumes the
seed set as follows: every boundary seed spawns `continue_trace` with
`SeedKind::Boundary { axis: face/2, side: face % 2 }` — a ONE-direction
march inward; every critical seed spawns a two-direction march
(`SeedKind::Interior`); and every seed point must lie on SOME trace's
slab reach (`contains_point(&slab.reach, ...)`, line 1304) or the pair
refuses typed `uncovered_seed`. The tracer knows NOTHING about leaves:
it consumes certified points of `C` in pair-domain coordinates.
Consequences, decided now:

1. **Internal split-face crossings are dropped from the merged seed
   set.** A crossing of `C` certified on a child's dyadic split plane is
   a genuine transverse point of `C`, but it is NOT a domain-boundary arc
   endpoint; emitting it would inject artificial arc endpoints into the
   tracer/arrangement population. The merged set keeps (i) child
   boundary seeds that lie on the ORIGINAL leaf's faces and (ii) child
   critical seeds. Internal-face crossings are interior points of `C`;
   the arcs through them are traced from the original-face seeds and
   critical seeds, and the existing pair-level `uncovered_seed` check is
   the mechanical guard that nothing was lost — an uncovered seed is a
   DETECTED defect, never a silent loss.
2. **The merged set dedupes by certified point** (a crossing near a
   split plane can be certified by two children through the shared-face
   memo replay). Bit-equal or within the certification radius ⇒ one
   seed.
3. **Children run with `face_margin: 0`** (the landed ROUTE-1 child
   config): the split plane is a hard boundary, so a child's face box
   cannot reach back across it.

## Design (all three STATE decisions pre-made; the worker churns)

**Decision (b) — the discrimination order at the
`boundary.nontransverse` site (characteristic.rs:2343-2356): SUBDIVIDE
FIRST, FOLD LAST, TYPED ON EXHAUSTION.** The fold-first ordering burned
250s of futile wall in the census; do not stack the two at the same
scale.

1. **Split route (first).** At the site, before any fold attempt: split
   the leaf into the two dyadic halves along a FREE axis of the
   tangential face and re-seed both children through the UNCHANGED
   `seed_pair_inner_impl` (the full leaf path: boundary, prune, gate,
   interior). Bounded depth: reuse the `FOLD_DEPTH` thread-local
   mechanism with its own constant `SPLIT_ROUTE_MAX_DEPTH: u32 = 3`
   (leaf attempt = depth 0; recursion increments; exhaustion stops
   splitting).
   - **Split axis rule:** among the three axes ≠ j (j = face/2), pick
     the one with the LARGEST leaf-box extent; lowest index on ties.
     NEVER split along xⱼ: the face `xⱼ = c` is retained by exactly one
     child, so an xⱼ-split cannot separate two crossings that both lie
     on that face (the ROUTE-1 packet already paid for this lesson in
     the other direction). The two close crossings are close in the
     face's FREE coordinates; halving the largest free extent
     maximally separates them per level.
   - **Why the children certify:** at each crossing τ*ⱼ ≠ 0 (the probe
     reads regular, well-conditioned points), so the crossing is
     genuinely transverse — only its SEPARATION from its neighbour
     defeats Krawczyk at the coarse scale. On a fine-enough child the
     two crossings separate onto different children (or certify as
     absent), and the ordinary face solve closes.
   - **Why the fold moves to the interior stage:** a fold of `xⱼ|_C`
     strictly inside the leaf is a critical point of the height `xⱼ` on
     `C`; the child containing it runs the UNCHANGED interior/dovetail
     stage and certifies it there. The fold is not a face event once
     the box scale separates the crossings.
2. **Fold route (last, at the exhausted minimal child).** Only when the
   split depth is exhausted AND the minimal child still shows the
   tangential event does `fold_route_attempt` run (the landed
   `certify_fold` on `Sⱼ = (F, τ*ⱼ)`, cleared-form proposer per
   ROUTE-2). At the fine scale a TRUE fold's Krawczyk closes (the
   census's failure was the coarse box scale, gate_max_depth=3, not the
   mathematics). A fold that still cannot certify keeps the landed
   typed `BoundaryNontransverse { face }` refusal — true code, already
   V2-propagated. The 1/139 `seed_direction_unresolved` population and
   the 20 `projection` refusals are NOT this packet's target.
3. **Merge (per the consumer contract above).** Union of the children's
   seed sets, deduped; original-face boundary seeds + critical seeds
   kept; internal-face crossings dropped; the children's censuses
   folded with the existing `accumulate_seed_census`.

**Decision (c) — completeness and pairing (owner-corrected; completeness
≠ connectivity).** The merged seed set is COMPLETE when (i) every
crossing of `C` with the leaf's original faces is a certified boundary
seed — each such point lies in exactly one depth-d child that retains
the face, and that child's unchanged face solve certifies it or the
failure is typed — and (ii) every interior critical point of `C` in the
leaf is certified, by the child's interior stage or the demoted fold
route. This packet CLAIMS NO PAIRING: pairing follows at the consumer
from per-piece monotonicity after the split + loop-freeness + the
unique-critical-point property (§8.3(3) as owner-corrected — "enter and
leave through the same face" was wrong and is not assumed anywhere
here). The tracer's coverage check is the mechanical backstop, not the
proof.

## Counters and identity

- New: `split_route_attempts`, `split_route_certified`,
  `split_route_refused`, `split_route_max_depth`,
  `split_children_seeded`. The fold counters stay and must now read
  ~0 attempts on the corpus row (the identity that falsifies the cost
  model: fold attempts ≈ 0 + certifications > 0 ⇒ the route order is
  right; fold attempts still ≈ 3,400 ⇒ the split did not absorb the
  population and the packet failed).
- Unarmed paths byte-identical (Theorem 19 posture): the entire change
  lives inside the `boundary.nontransverse` branch; a leaf with no
  tangential face never reaches it.

## Cost model (the cost-model law)

Per tangential leaf: one split (O(1)) + ≤ 2 child leaf-runs per level ×
depth 3 ⇒ ≤ 8 child leaf-runs, each at half the linear scale (interval
face-solve cost roughly halves per level in node count on the separated
population). Predicted wall on the failing cut: 344s → under the ~96s
pre-ROUTE-2 baseline plus the child re-seed cost; the falsifying
counters are `split_route_attempts` / `split_children_seeded` (bounded
by 8 × the refusing-leaf count) and the fold-attempt collapse above.

## Wrong-admit guard (mandatory, as ROUTE-1)

This is a NEW certification route; its real worst case is a WRONG ADMIT.
Before any census admit from the split route is trusted, cross-check
each new decomposition against a DENSE FLOAT TRACE of the curve (cheap;
catches exactly this class). A mismatch fails the fixture.

**Count provenance:** 141 = door-level totality violations across the
row's several funnel calls; 139 = the failing 233-pair cut's own
refusals. Any before/after number states its population.

## Pass criterion

The booked post-landing census (LOOK_TRACE + LOOK_NEWTON_PROBE=1, cancel
OFF, release build via cargoq, 2B recipe): the wall falls toward the
pre-ROUTE-2 baseline OR the remaining refusals carry true codes that
name the next layer (per STATE's wave item 2). Fold attempts collapse;
`boundary_nontransverse` refusals shrink measurably (target: the
136/139 two-close-crossings population re-enters or closes typed).

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   qtest green; clippy clean on the diff.
2. Fixtures in `tests/lp_tangent_route3.rs`: (i) a synthetic pair whose
   face holds two close transverse crossings (near-tangency, NO fold in
   the leaf) completes via the split route with both crossings
   certified on separate children; (ii) a pair with a true fold inside
   the leaf still completes (via the interior stage or the demoted fold
   route — assert which, from the counters); (iii) exhaustion keeps the
   typed `BoundaryNontransverse` refusal at the PAIR level with the
   true code; (iv) internal-face crossings are absent from the merged
   set while the dense-float-trace cross-check passes on every new
   decomposition and any mismatch fails the fixture; (v) byte-identity
   for pairs the old path certified (equal-or-grown iron rule); (vi)
   the fold counters read zero attempts on fixture (i).
3. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   All cargo invocations go through the queue (the `cargo` on PATH IS
   the queue shim). Do not invoke cargo by absolute path; do not unset
   the shim. Write RESULT.json at the WORKTREE ROOT, not loop/results/.

```yaml
id:          LP-TANGENT-ROUTE-3
contract:    [LP-TANGENT-ROUTE-3]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-TANGENT-ROUTE-2]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_tangent_route3.rs
  - probe_out/
  - loop/results/LP-TANGENT-ROUTE-3.json
read_allow:
  - docs/SEED_BOTTLENECK_THEORY.md
  - loop/results/LP-TANGENT-ROUTE-2-CENSUS.json
  - loop/results/LP-TANGENT-ROUTE-2.json
  - loop/results/LP-TANGENT-ROUTE-1.json
tests_required: [truck123d/tests/lp_tangent_route3.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn seed_pair_inner_impl' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 7, cmd: "grep -cE 'BoundaryNontransverse' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn fold_route_attempt' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 2, cmd: "grep -cE 'fn certify_fold' truck123d/src/atlas/characteristic.rs"}
  - {id: A5, min: 2, cmd: "grep -cE 'FOLD_SPLIT_MAX_DEPTH' truck123d/src/atlas/characteristic.rs"}
  - {id: A6, min: 1, cmd: "grep -cE 'fn seed_pair_over_leaves_configured' truck123d/src/atlas/characteristic.rs"}
  - {id: A7, min: 1, cmd: "grep -cE 'certify_fold\\(' truck123d/src/atlas/characteristic.rs"}
  - {id: A8, min: 4, cmd: "grep -cE 'fold_route_attempts' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 25, ctx_tokens: 110000}
```
