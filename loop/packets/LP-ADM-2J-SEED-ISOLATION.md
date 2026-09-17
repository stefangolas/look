# WORK PACKET LP-ADM-2J-SEED-ISOLATION — sub-leaf certified root isolation between elimination and seeding

Chain: 2A -> ... -> 2H -> 2I -> **2J (this)**. LP-ADM-2I r2 landed the
per-leaf elimination (415 monocoque leaves eliminate) and named its
honest stop with a measured witness: the 2x2 Krawczyk seed solve closes
on **0/415 real leaves** — a product leaf box (pc x qc) is far wider
than the implicit-function certificate's radius of validity (recorded
witness: center residual O(10), |dG_e/dt| O(10)-O(10^2), the
interval-Newton image lands ~+-1442 against a t-range of width 0.5).
Three strengthenings at LEAF granularity were derived and measured —
all fail the same `phi_range` certificate. This packet fixes the
GRANULARITY of the seed stage, not the theory: **the seed box need not
be the leaf box.** Subdivide within the leaf, prune by certified
interval exclusion, accept a sub-box when the landed 2x2 Krawczyk seed
solve closes on it. Pure composition of the landed interval machinery
plus standard certified branch-and-bound; no chart-machinery
generalization.

Scope guard: ~250-450 production LOC.

```yaml
id:          LP-ADM-2J-SEED-ISOLATION
contract:    [LP-ADM-2J-SEED-ISOLATION]
class:       design
crates:      [truck123d]
depends_on:  [LP-ADM-2I-PAIR-CONTACT-SYSTEM]
write_allow:
  - truck123d/src/atlas/pair_system.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lpadm_2j_seed_isolation.rs
read_allow:
  - docs/CONTACT_ATLAS_SPEC.md
  - loop/results/LP-ADM-2I-PAIR-CONTACT-SYSTEM-r2.json
tests_required: [truck123d/tests/lpadm_2j_seed_isolation.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'pub fn project_candidate_pair' truck123d/src/atlas/pair_system.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'pub struct ReducedPair' truck123d/src/atlas/pair_system.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'SeedUnavailable' truck123d/src/atlas/pair_system.rs"}
  - {id: A4, min: 3, cmd: "grep -cE 'hull_contact_leaf_boxes' truck123d/src/bd_bridge.rs"}
budget:      {turns: 40, ctx_tokens: 130000}
```

## Pre-made judgements

1. **Seed finding is root isolation, not chart certification.** The
   landed `certify_chart` refuses to subdivide (that loop is CT-402's);
   the SEED stage has no such obligation — a seed is a proven root of
   the reduced system, and branch-and-bound is the standard certified
   way to find one. The r2 failure was running the Krawczyk solve on a
   box far wider than its contraction radius; r3 shrinks the box first.
2. **The isolation loop is sound and bounded.** Within each eliminated
   leaf: a deterministic queue of sub-boxes (split the widest axis at
   the midpoint; ties to the lowest axis index). Prune a sub-box when
   the landed interval residual excludes zero in ANY component
   (`0 notin F_i(box)` — certified exclusion, no tolerance). Accept a
   sub-box when the LANDED 2x2 Krawczyk seed solve closes on it, trying
   each of the three coordinate slices in canonical order (fix u / fix
   v / fix s at the sub-box midpoint — the r2 single fixed-slice
   choice is the recorded defect). Depth cap and MIN_BOX floor bound
   the work; a leaf whose queue empties or bottoms out refuses typed
   (`SeedUnavailable`, unchanged vocabulary) and is counted in the
   census. No approximate seed is ever consumed — the accept test IS
   the landed Krawczyk certificate.
3. **Cost control is a first-class deliverable.** The prune is strong
   away from the contact curve (the residual excludes zero there), so
   surviving sub-boxes cluster near the curve; the depth cap bounds the
   pathological case. Per-leaf isolation walls and sub-box visit
   counts are recorded in the census (the judgement-5 budget rule
   extends to isolation); a leaf that hits the depth cap refuses typed
   rather than overrunning. If monocoque's 415 leaves cannot be
   isolated within the recorded budget, the RESULT reports the wall
   and the distribution — never a silent truncation.
4. **Everything downstream is unchanged.** On an accepted sub-box the
   certified seed flows into the LANDED coverage -> chart -> march ->
   join chain exactly as r2 wired it; the chart-domain search remains
   coverage's subdivision loop (the seed point is a proven root; the
   chart certificate is certify_chart's own obligation). Cross-leaf
   joins stay on the landed parametric incidence; cross-pair on
   `SeamIdentity`.
5. **Determinism.** Queue order canonical, split rule deterministic,
   slice order canonical; identical input gives identical seeds,
   census, and fingerprints.

## Done-when

1. check/fmt green; the new suite green on BOTH dev and
   `--profile quick`.
2. `truck123d/tests/lpadm_2j_seed_isolation.rs` green (NEW FILE):
   (a) a synthetic transversal pair isolates, seeds, covers, marches,
       and stitches end to end (the landed r2 path, now fed by the
       isolation stage);
   (b) a leaf whose curve misses the midpoint slice still yields a
       certified seed (the r2 defect, reproduced as a fixture and
       fixed by isolation);
   (c) the interval-exclusion prune never removes a sub-box containing
       a sampled root (soundness property on sampled fixtures);
   (d) a leaf with no root (parallel-planes class) bottoms out at the
       depth cap and refuses `SeedUnavailable` typed — bounded work,
       no hang;
   (e) determinism: identical input gives identical isolation traces,
       seeds, census, and fingerprints.
3. Existing suites green unmodified (`lpadm_2i_pair_system`,
   `lpadm_2h_trace_march`, `lpadm_2d_regions`, `lpadm_2c_stitching`).
4. **Corpus census** (LOOK_TRACE; staged release pyd built fresh from
   HEAD, the installed pyd untouched): `f1/monocoque` records the
   isolation + seed + march + stitch counters per row. The expected
   honest shape is NON-ZERO seeds on the 415 eliminated leaves and
   non-zero stitched components; a typed refusal naming the exact
   stage is the honest alternative. Door runs serial, fresh python per
   row, 120 s cap; `f1/cockpit` unregressed (bit-identical).
5. `cargo clippy -p truck123d --lib --locked` clean on the diff.
6. `RESULT.json` at the worktree root. **COMMIT BEFORE RESULT.**

## House rules

cargoq shim; H-3 same-line opt-outs; no `vendor/truck/**` or
`corpus/ttc/**` edits; door runs serial, never concurrent; determinism
discipline. Adapt to the LANDED representation and record the
adaptation. If the isolation stage cannot close within the depth cap
on the synthetic fixtures, STOP and record the derivation attempt —
switching to the R^4 chart-machinery generalization remains an owner
adjudication, not a worker choice.
