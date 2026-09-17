# WORK PACKET LP-ADM-2K-BERNSTEIN-PRUNE — subdivision-tightened enclosures for the seed-isolation prune

Chain: ... 2I -> 2J -> **2K (this)**. LP-ADM-2J landed the isolation
machinery and recorded a measured honest stop: the prune NEVER fires on
real monocoque leaves — the control-hull interval residual of
`G = P - Q` straddles zero on essentially every sub-box (0/2,000,000
sub-boxes pruned in a 2M-node diagnostic; min t-width 0.0156 at depth 20
with no Krawczyk contraction). Root cause: a coordinate control hull
over a sub-box of a large spline patch is a hopelessly loose enclosure
of the patch's range. The fix is the classical one — **subdivision
tightening**: de Casteljau subdivision of the patch (in its Bernstein
form) produces range enclosures that converge quadratically to the true
range, so the exclusion `0 notin G_i(box)` starts firing away from the
curve and the branch-and-bound contracts. No new theory: the landed
`TensorBernsteinPatch` substrate (consumer-called, `construct/patches`)
plus the landed isolation loop, recomposed.

Scope guard: ~250-450 production LOC.

```yaml
id:          LP-ADM-2K-BERNSTEIN-PRUNE
contract:    [LP-ADM-2K-BERNSTEIN-PRUNE]
class:       design
crates:      [truck123d]
depends_on:  [LP-ADM-2J-SEED-ISOLATION]
write_allow:
  - truck123d/src/atlas/pair_system.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lpadm_2k_bernstein_prune.rs
read_allow:
  - loop/results/LP-ADM-2J-SEED-ISOLATION.json
  - docs/CONTACT_ATLAS_SPEC.md
tests_required: [truck123d/tests/lpadm_2k_bernstein_prune.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn isolate_seed' truck123d/src/atlas/pair_system.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'TensorBernsteinPatch' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'pub fn project_candidate_pair' truck123d/src/atlas/pair_system.rs"}
budget:      {turns: 40, ctx_tokens: 130000}
```

## Pre-made judgements

1. **The prune's enclosure, not the search, is what changes.** The
   landed `isolate_seed` loop (queue, split rule, accept test, budget)
   stands verbatim. The sub-box's residual exclusion test is upgraded:
   each patch's image range over the sub-box is enclosed by SUBDIVIDED
   Bernstein bounds (de Casteljau split of the patch's Bernstein form
   to the sub-box, then the control-hull enclosure of the tightened
   form), and `G`'s exclusion runs on the tightened ranges. Subdivision
   depth per prune call is bounded and deterministic (canonical:
   deepest-axis first, fixed budget), with the tightened enclosure
   cached per sub-box when the search revisits it.
2. **Soundness is inherited, not re-proven.** The de Casteljau split is
   exact (the subdivided control points bracket the true range — the
   variation-diminishing property of the Bernstein form), and the
   landed outward-rounding discipline wraps every interval. A pruned
   sub-box carries the certificate chain: split + tightened hull +
   `0 notin G_i`. If any step cannot be certified outward-rounded, it
   refuses typed rather than widening.
3. **The acceptance test is unchanged**: the landed 2x2 Krawczyk seed
   solve, three canonical slices, node/depth budget. 2K only makes the
   prune fire so the budget reaches contraction-radius boxes.
4. **The escalation is recorded, not taken**: if tightened enclosures
   still cannot prune (measured: the diagnostic counters — pruned /
   visited / phi_hits — must move materially or the honest stop
   repeats), the R^4 chart-machinery generalization is the owner
   adjudication. The RESULT must record the counters either way.
5. **Determinism**: subdivision and cache decisions are canonical;
   identical input gives identical isolation traces, seeds, census,
   fingerprints.

## Done-when

1. check/fmt green; the new suite green on BOTH dev and
   `--profile quick`.
2. `truck123d/tests/lpadm_2k_bernstein_prune.rs` green (NEW FILE):
   (a) the tightened enclosure contains the point image on sampled
       roots and is strictly tighter than the control-hull enclosure on
       subdivided boxes (the tightening property, measured);
   (b) a synthetic transversal pair isolates, seeds, covers, marches,
       stitches end to end through the LANDED 2H/2I/2J interfaces;
   (c) a leaf that the r2 prune could not exclude IS excluded by the
       tightened prune at a recorded depth (the r2 witness leaf from
       the 2J honest negative, reproduced as a fixture);
   (d) budget exhaustion still refuses typed `SeedUnavailable` with the
       counters recorded — bounded work, no hang;
   (e) determinism across repeated runs.
3. Existing suites green unmodified (`lpadm_2j_seed_isolation`,
   `lpadm_2i_pair_system`, `lpadm_2h_trace_march`, `lpadm_2d_regions`,
   `lpadm_2c_stitching`).
4. **Corpus census** (LOOK_TRACE; staged release pyd built fresh from
   HEAD, installed pyd untouched): `f1/monocoque` records the isolation
   counters (pruned/visited/phi_hits/seeds) and the stitch census. The
   expected honest shape: pruned/visited moves from 0/2M to material
   exclusion, non-zero seeds, non-zero stitched components. A typed
   refusal naming the stage is the honest alternative and re-triggers
   the owner adjudication (judgement 4). Door runs serial, fresh
   python per row, 120 s cap; `f1/cockpit` unregressed.
5. `cargo clippy -p truck123d --lib --locked` clean on the diff.
6. `RESULT.json` at the worktree root. **COMMIT BEFORE RESULT.**

## House rules

cargoq shim; H-3 same-line opt-outs; no `vendor/truck/**` or
`corpus/ttc/**` edits; door runs serial, never concurrent; determinism
discipline. Adapt to the LANDED representation and record the
adaptation. The R^4 generalization remains out of scope for the worker
(judgement 4) — a repeated honest stop on tightened enclosures is an
owner adjudication, not a worker pivot.
