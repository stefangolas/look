# WORK PACKET LP-SEED-CERT-1 — the proposal→certificate pipeline and boundary-only completion (Phase 4)

Status: **READY** (authored 2026-09-27 at HEAD 8949f93; dispatch gated on
LP-ORIGIN-EMIT-1 landing — write sets overlap bd_bridge.rs/characteristic.rs).
Class: design. This packet IS the Phase-1 forensic answer, turned into code.

## The item-1 finding (why 728 certified boundary roots produce 0 certified pairs)

Cited answer, verified at HEAD 26ac5eb3:

- `boundary_seeds_inner` certifies roots in its interval B&B arm —
  `boundary_roots_certified += 1` (characteristic.rs:1485), 728 on the corpus
  row. These are real, certified, deduplicated boundary seeds.
- But `seed_pair_inner` completes a pair ONLY through one of:
  (a) `loop_free_prune` passing (2027/2030 — the landed no-loop test is a
  direct whole-cell interval cross of the two patch normals,
  `iv_cross(normal_p, normal_q)`, 1171-1176; it fired 6 times of 159 pairs),
  (b) the SCT `domain_certified` partition (2153), or
  (c) certified interior critical seeds — and when the interior solve runs
  and returns empty, the pair REFUSES at 2188-2192
  (`SeedDirectionUnresolved`) **regardless of the boundary seeds it already
  holds**.
- The interior solve is the ψ_a gauge machinery (`interior_critical_seeds`
  / `_over_domain`), which on open monotone arcs has no root to certify —
  the H-GAUGE structural obstruction. So the pipeline demands interior
  seeds precisely where the geometry has none to give, and refuses pairs
  whose decomposition is already complete.

**The unlock, therefore, is the monotonicity/no-loop certificate — more
interior seeds cannot fix this.** The slot already exists (2030); it is
occupied by a weaker device (direct normal-cross interval over the whole
cell, width-killed on real geometry). This packet strengthens that slot and
deletes the gauge sweep.

## Design

### 1. The monotonicity certificate replaces the interior gauge sweep

For a leaf box X: if `0 ∉ ⟦τ*ⱼ⟧(X)` for some coordinate j — evaluated in the
CENTERED form (the `face_minor_centered` pattern: minors are polynomial in
the cleared Jacobian/Hessian, so mean-value evaluation with the landed
`dtau_star_interval` hulls applies) — then xⱼ is strictly monotone on
C ∩ X, no closed component exists, every component meets ∂X, and boundary
seeds are COMPLETE for X. Such a leaf exits through the (a) branch with its
boundary seed set; the interior solve is never entered. Subdivide only
boxes where all four `⟦τ*ⱼ⟧` contain 0 — there, tightening helps by
construction. Where a subdivided box still certifies neither monotonicity
nor seeds, emit the existing typed refusal; the gauge/dovetail sweep is
DELETED from the production path (not demoted to a fallback), with its
counters retained for the census diff.

### 2. A-posteriori certification at float roots (section-pinned)

- **Deduplicate BEFORE certifying**: the E4 proposal pool (~9,720
  converged; 38,880 across the Sep-24 snapshot) is dominated by repeat
  points on the same curve components. Sort by residual, keep proposals
  whose point is not inside an already-certified enclosure or an
  already-certified ancestor box, and certify one-or-few per component per
  box. Certification attempts must scale with components, not proposals.
- **Section-pinned square system**: for float root x* with d = τ*(x*)/|τ*(x*)|
  (already computed by the E4 arm), certify S_sec = (G, d·(x − x*)) on the
  ε-inflated box (relative term from the final correction, ABSOLUTE term per
  Rump — the landed `preview_certify_ladder` device, promoted from diag to
  production). Root existence by construction; 4th Jacobian row constant d
  (zero interval overestimation); det = d·τ* = |τ*| — maximal conditioning.
  One midpoint-preconditioned Krawczyk step (the landed `krawczyk4`), the
  uniqueness enclosure is the seed; dedup again against certified
  enclosures.
- **The certificate judge is never gated by the proposer**: Krawczyk runs on
  the best iterate whenever the float polish STAGNATES (relative iterate
  change at the evaluation's rounding floor), not only when a tolerance is
  met. `face_polish` moves to the cleared residual (`cleared_residual`,
  overridden at bd_bridge.rs:22442 — the quotient `residual` at 22346 is
  the measured 0%-convergence cause: its cancellation floor sits above the
  hardcoded 1e-14 acceptance). Any retained acceptance bound is COMPUTED
  from the cleared evaluation's rounding bound, never a constant.

### 3. The interval B&B face arm: kept, demoted to fallback

It is the only certified COMPLETENESS source for faces (float proposals can
miss a component entirely) and produced the 728 roots. It runs for a face
only when the float→Krawczyk route certified nothing there. This is also
how its 28.5 s shrinks: certified faces never pay the 151,725-node
exhaustive walk.

### 4. Regression guards (land with this packet)

- **Reach-rate floor**: CI assertion that the face/interior
  proposal-to-Krawczyk reach rate (proposals that reach a Krawczyk attempt,
  from the counters this packet wires) stays ≥ a floor set from the
  fixture/census baseline. The last four rounds failed silently through a
  dead gate — an attempt-count ceiling alone would not catch that.
- **Certified-seed floor**: the corpus row's certified-seed count stays ≥
  its post-landing measured value.
- **Attempt ceiling**: certification attempts on the corpus row stay ≤
  ~2× the new measured count (the number must not silently return).

## Pass criterion

Every pair the census classifies as contact holds ≥1 certified seed per
component; every remaining pair is certified disjoint or carries an
explicit typed refusal. Measured by the booked post-landing LOOK_TRACE
census (the DIAG-2 instruments ride it), not by fixtures alone.

## Fixtures (tests/lp_seed_cert1.rs)

1. An open monotone arc pair with certified boundary roots completes with
   boundary-only seeds and zero interior solve entries (the item-1 unlock,
   as a test).
2. A box with a genuine interior turning point: monotonicity fails on all
   four coordinates, subdivision reaches a certifiable turning point or
   the typed refusal — never a silent pass.
3. A stale-tolerance pair (residual floor above any constant tolerance)
   certifies via the stagnation route — the proposer cannot veto the judge.
4. Dedup: N collapsed proposals on one component produce exactly one
   certification attempt chain.
5. Byte-identity: with the diag off and on fixtures where the old path
   already certified, the certified sets are equal-or-grown (the iron
   rule).

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   qtest green; clippy clean on the diff.
2. The monotonicity certificate, section-pinned certification, dedup,
   stagnation-triggered Krawczyk, cleared-residual polish, fallback demotion
   and the three regression guards land; suite green on both profiles.
3. The gauge sweep is unreachable from the production seed path (source-
   pinned assertion), its counters retained.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.

```yaml
id:          LP-SEED-CERT-1
contract:    [LP-SEED-CERT-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-SEED-DIAG-2, LP-ORIGIN-EMIT-1]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_seed_cert1.rs
  - probe_out/
  - loop/results/LP-SEED-CERT-1.json
read_allow:
  - loop/results/LP-SEED-DIAG-2.json
  - loop/results/LP-MONO-BUDGET-1-CENSUS.json
  - docs/RECURSIVE_TOPOLOGY_SPEC.md
tests_required: [truck123d/tests/lp_seed_cert1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn certify_square4' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn loop_free_prune' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn face_polish' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn e4_newton_core' truck123d/src/atlas/characteristic.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'SeedDirectionUnresolved' truck123d/src/atlas/characteristic.rs"}
  - {id: A6, min: 1, cmd: "grep -cE 'fn boundary_seeds_inner' truck123d/src/atlas/characteristic.rs"}
  - {id: A7, min: 1, cmd: "grep -cE 'fn face_minor_centered' truck123d/src/atlas/characteristic.rs"}
  - {id: A8, min: 1, cmd: "grep -cE 'fn solve_face_interval_roots' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 35, ctx_tokens: 160000}
```
