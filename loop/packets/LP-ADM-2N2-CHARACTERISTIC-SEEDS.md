# WORK PACKET LP-ADM-2N2-CHARACTERISTIC-SEEDS — square seed systems: boundary faces, height-critical interiors, dovetail, rank-floor detection

Implements primitive D of owner spec **2N** (§§5–6, 16): the square
seed systems whose certified roots place at least one seed on every
connected contact component (Theorem 5.5), the deterministic direction
dovetail (§5.6), the loop-free early exit from 2N1 as the per-cell
skip, and the §5.7 negative rank-floor detector. Consumption of 2N1's
landed nets and tangent leaf; no bd_bridge edits (the census wiring is
2N3's).

Scope guard: ~450-650 production LOC.

```yaml
id:          LP-ADM-2N2-CHARACTERISTIC-SEEDS
contract:    [LP-ADM-2N2-CHARACTERISTIC-SEEDS]
class:       design
crates:      [truck123d]
depends_on:  [LP-ADM-2N1-HOMOGENEOUS-NETS]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lpadm_2n2_seeds.rs
read_allow:
  - docs/CONTACT_ATLAS_SPEC.md
tests_required: [truck123d/tests/lpadm_2n2_seeds.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'pub fn certify_chart' truck123d/src/atlas/chart_inclusion.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn isolate_seed' truck123d/src/atlas/pair_system.rs"}
budget:      {turns: 40, ctx_tokens: 130000}
```

## Pre-made judgements

1. **Boundary seeds (spec §5.1)**: the eight codimension-1 face
   systems `F|_{x_j = c}` are square 3x3; their regular isolated roots
   are the boundary seeds, with H2 discharged by the same certificate
   (§5.1.2's equivalence chain). Edges/corners follow §5.1.3: admission
   requires regularity on EVERY incident face; deduplication by
   enclosure intersection; failure emits `boundary_nontransverse` with
   the offending face index.
2. **Interior critical seeds (spec §5.2)**: the square 4x4 system
   `S_a = (F, psi_a)` with `psi_a = a . tau*`. BOTH evaluation routes
   from §18.4 are implemented and instrumented separately: expanded
   `psi_a` (the exact Bernstein product, ~7e3 coefficients per
   component) and interval 3x3 minors — the spec mandates measuring,
   not assuming (judgement: the counters `critical_seed_boxes` per
   route are the deliverable).
3. **The 2N1 early exit runs first per carrier cell** (spec §6 as
   corrected): constant-sign characteristic hull over the cell skips
   the critical solve entirely (`cells_loop_free_pruned`), and
   cell-boundary face solves run on pruned cells too (spec §6.4 —
   pruning removes the 4-D critical solve, never the 3-D face solves).
4. **Direction dovetail (spec §5.6.2)**: `e_1..e_4`, then signed
   low-integer combinations, geometrically increasing budgets per
   direction. Exhaustion without a localized failure pattern emits
   `seed_direction_unresolved`.
5. **Rank-floor detection (spec §5.7)**: `k = 3` distinct
   non-parallel directions failing on the same (or nested) box emits
   `pair_rank_floor_failed` with the witness box — routing the pair to
   singular-contact machinery. This is a negative detector; the RESULT
   never claims a rank proof.
6. **Exhaustiveness accounting (spec §16)**: every carrier cell's
   seed domain terminates in the certified partition
   `K = union B_empty + union B_root`; only then is the seed set
   declared exhaustive (`seed_isolation_incomplete` otherwise).
   Budget exhaustion is the typed alternative — no approximate seed is
   ever emitted (the 2J/2I load-bearing judgement, restated).

## Done-when

1. check/fmt green; the new suite green on BOTH dev and
   `--profile quick`.
2. `truck123d/tests/lpadm_2n2_seeds.rs` green (NEW FILE):
   (a) boundary seeds: a synthetic pair whose contact arc meets the
       domain face transversally yields a certified face root; an
       edge/corner case admits per §5.1.3(2) and a tangential arrival
       refuses `boundary_nontransverse`;
   (b) a closed interior loop fixture (the 2N1 bump pair) yields a
       certified critical seed via the dovetail (Lemma 5.4's
       guarantee, tested);
   (c) the loop-free early exit: the anti-separated planar fixture
       skips the critical solve (`cells_loop_free_pruned` recorded)
       and remains seed-complete by its face solves;
   (d) the rank-floor detector: a constructed rank-2 contact emits
       `pair_rank_floor_failed` with a witness box after k=3
       directions;
   (e) determinism across repeated runs (direction order, subdivision
       tie-breaks, seed ordering).
3. Existing suites green unmodified.
4. `cargo clippy -p truck123d --lib --locked` clean on the diff.
5. `RESULT.json` at the worktree root, recording BOTH `psi_a` routes'
   box counts (the §18.4 measurement). **COMMIT BEFORE RESULT.**

## House rules

cargoq shim; H-3 same-line opt-outs; the new leaf carries the H-1
deny; no `vendor/truck/**` or `corpus/ttc/**` edits; determinism
discipline. Spec deviations are recorded adaptations, never silent.
