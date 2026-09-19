# BUILD SPEC: Certified census runtime recovery and efficiency

Status: ACTIVE, owner-adjudicated 2026-09-19 (in-session). Supersedes the
draft "Runtime Recovery" and "engine_cover Efficiency" specs' sequencing;
keeps their levers with the amendments recorded here. Committed before any
packet it names is dispatched (the untracked-spec rule).

## 1. The measured problem

The certified seed stage dominates the census wall and is blind on real
rational geometry:

- f1/monocoque: 233 candidate pairs, 179 transversal, 26 certified (14.5%),
  ~1,215 s wall. Refusal split: 67 `boundary_nontransverse`,
  86 `seed_direction_unresolved` — **with `proposals=0` and `accepts=0` on
  every refused pair** (`LP-ADM-2N2R2-CENSUS.json`).
- f1/sidepod_left (1,272 pairs) and f1/engine_cover (9,444 pairs) never
  complete their census inside 2 x 600/720 s (`LP-CW1-F1-SIDEPOD-LEFT.json`,
  `LP-CW1-F1-ENGINE-COVER.json`).
- SSI classification is negligible (~0.2 ms/pair, bit-identical x2).

## 2. Architecture findings (code-read, `M1-M2-CENSUS-STRUCTURE.json`)

1. **A = 1.** `pair_projection_census` enumerates distinct overlapping
   patch pairs (BVH on control hulls) and seeds each ONCE on the FULL
   `[0,1]^4` parameter box. No funnel-level spatial cells exist; there is
   no cells-per-pair multiplier. The AMORT layer is dropped.
2. **The wiring defect (primary).** `hull_contact_leaf_boxes` computes
   certified depth-5 parametric contact boxes — the curve's location,
   ~3.2/pair on engine_cover — and its only consumer COUNTS them. The seed
   stage re-searches the full domain the broad-phase just localized. An
   inclusion over a 32x-wider-per-axis box cannot propose; `proposals=0`
   is the expected full-box outcome, not a per-direction defect.
3. Consequence: the program is Layers 1-2 of the recovery spec (wiring +
   numerics). The efficiency spec's E1 partially collapses into the wiring
   packet (the depth-5 descent IS a certified funnel filter).

## 3. The packet stack (in dispatch order)

| # | Packet | What it does | Gate |
|---|---|---|---|
| 1 | LP-SEED-DOMAIN-WIRING | Seed per broad-phase leaf box; absolute-coordinate contract asserted; leaf-scale exclusion counted | none — dispatch first |
| 2 | LP-DIAG-3-NEWTON-PROBE | 256-start float Newton on both seed-refused classes; conditioning + boundary distance; pre-registered interpretation contract | write-set after #1 |
| 3 | LP-RES-POLY-SEED-REFORMULATION | Denominator clearing + midpoint preconditioning at leaf scale (the convergence exponent: quadratic vs linear under bisection) | #1 landed |
| 4 | M0 counter-armed re-run | One row, stage walls: falsifies/confirms the boundary-heavy split (F4') | #1 or #3 landed |
| 5 | Boundary-residual decision | RES-POLY judgement 0: does the 2N2R2 face solve share the quotient residual? Gates the ~3x boundary win | read + #4 |
| 6 | E1a normal cones (+E1c k-DOP) | Funnel strengthening beyond the depth-5 descent | #1 landed; X1 |
| 7 | E2 per-surface cache | Coefficient/hull/cone caches keyed by surface | X2 |
| 8 | E3 certified path | Profile-gated (X3): step control / corrector budget / interval-in-predictor / projection warm-start / stitch indexing | X3 |
| 9 | E4 granularity sweep | Patch-split optimum, measured not derived | #1-#3 landed |
| 10 | E5 PAR | Deterministic parallelism (Morton partition + reduction) | last |

Dropped: AMORT (A=1). Off: E6 incremental caching (batch workload — the
interactive/CI case is a product decision, revisit if that changes).
E1b hull-SAT: subsumed by the depth-5 descent.

## 4. Charter constraints (owner review, binding)

1. No per-node direction loop: descend on inclusion alone; the dovetail is
   demotable at leaf scale. "Wrap the existing loop in subdivision" is the
   failure mode.
2. Exclusion is a leaf-scale mechanism only. Full-box exclusion can never
   fire on a transversal pair (zeros exist by SSI verdict).
3. Cross-version bit-identity is NOT an acceptance criterion where numerics
   legitimately change: the invariants are run-determinism (x2
   bit-identical), certified-zero-set equivalence, and typed-refusal
   taxonomy stability. Bit-identity of output is required only where the
   output is definitionally canonical (cell classifications, E1/E2/E5
   refactors).
4. Refusals are unsealed booleans, not safe abstentions. Reported
   completeness counts procedural refusals
   (`seed_budget_exhausted`, `seed_direction_unresolved`) separately from
   geometric ones (`no_zero_in_cell`). A row that completes while
   procedurally refusing 48% of its transversal pairs does not pass
   (owner doctrine, 2026-09-19).
5. The 120 s row ceiling stays the booking trigger; a cap hit books a
   faster solver, never a retry.

## 5. Soundness invariants (all packets)

Krawczyk is the sole numerical seed certificate (an `algebraic_exact`
class may be added later only as an explicit amendment). No tolerance
widening anywhere. Bounded subdivision with owner-set constants recorded
before the run. Typed refusals for every non-seed outcome. Determinism:
Morton-canonical partition and reduction wherever iteration order was
previously incidental; x2 bit-identical runs. Loop-freeness stays
certified by the cell/leaf decomposition, never assumed by a global trace.
Funnel rejections carry proofs (separating axis, certified non-crossing
cones) — never heuristics or distance thresholds.

## 6. Efficiency phase (E-layers) — accepted with amendments

- E2 per-surface cache: accepted; sequence after X2 (surface count,
  pairs-per-surface distribution — folded into the 2N-RUNTIME-AUDIT
  charter). Removes setup noise before certified-path profiling.
- E1a normal cones: accepted WITH a mandatory rational-geometry soundness
  gate (`cone_unsound` stop): control-net normal cones bound the normal
  cone of a rational patch only with correct weighted/homogeneous
  handling — the packet proves it or stops.
- E1c k-DOP BVH: accepted, low priority.
- E1b hull-SAT: dropped (subsumed by the depth-5 descent).
- E3 certified path: accepted, profile-gated. Its five suspects
  (step control, corrector budget, interval-in-predictor, projection
  warm-start, stitch indexing) are the X3 breakout.
- E4 granularity sweep: accepted, after everything else (the optimum moves
  under the levers above).
- E5 PAR: accepted, last; Amdahl ceiling measured by X4 (stitch share).
- E6: off (batch). Revisit on an interactive product case.

## 7. Open questions for the owner

1. Completeness doctrine is assumed per §4.4: procedural refusals cap the
   pass verdict. Confirm or amend.
2. The engine_cover target after the full stack: ~20-30 s (efficiency spec
   §11.2) against the 120 s doctrine. Confirm the target or relax it.
3. The ~2,000 genuinely-intersecting-pairs estimate (E1's prize) is
   unmeasured; X1 decides whether the funnel lever is 3x or nothing.
