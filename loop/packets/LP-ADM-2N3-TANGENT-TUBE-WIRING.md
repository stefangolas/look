# WORK PACKET LP-ADM-2N3-TANGENT-TUBE-WIRING — tangent-tube continuation, dual-plane projection, census switch, and dispositions

Implements primitive E of owner spec **2N** (§§7–15, 20) and switches
the corpus census to the new path, replacing the superseded
elimination/isolation/axis-chart hooks (2I r1-r2, 2J's elimination
stages, 2L's axis-chart discovery — dispositions below). This is the
packet that makes the monocoque census measurable on the new route.

Scope guard: ~450-650 production LOC.

```yaml
id:          LP-ADM-2N3-TANGENT-TUBE-WIRING
contract:    [LP-ADM-2N3-TANGENT-TUBE-WIRING]
class:       design
crates:      [truck123d]
depends_on:  [LP-ADM-2N2-CHARACTERISTIC-SEEDS]
write_allow:
  - truck123d/src/atlas/tangent_tube.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lpadm_2n3_tangent_tube.rs
read_allow:
  - docs/CONTACT_ATLAS_SPEC.md
  - loop/results/LP-ADM-2L-R4-CHARTS.json
  - loop/results/TANGENCY-PREMISE-CENSUS.json
tests_required: [truck123d/tests/lpadm_2n3_tangent_tube.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'pub fn project_pair' truck123d/src/atlas/trace_march.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'pub struct TensorBernsteinPatch' vendor/truck/truck-certified/src/construct/patches.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn candidate_ssi' truck123d/src/bd_bridge.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

## Pre-made judgements

1. **The slab certificate (spec §§7–10, primitive E)**: predictor from
   the cofactor tangent; orthonormal complement Q by the fixed
   Householder construction; the a-priori Hessian box of §3.4 (M is a
   constant during the quadratic solve — the anti-circularity rule);
   the Y/L bounds of §9; the acceptance quadratic of §10.2 with the
   selection rule (10.6) near `2 r_-` (NOT the exact-point rule
   `mu ell^2` — §10.5's flat-geometry failure is binding); the final
   componentwise interval C-TUBE verification (the scalar sup-norm
   solve is a proposal, never the certificate).
2. **Continuation (spec §13)**: endpoint anchors by square
   interval-Newton/Krawczyk; step growth bounded by the achieved
   margin (§13.2); loop closure by SLAB CONTAINMENT of a certified
   anchor (§13.4 — Theorem 8.2's uniqueness makes this sound without
   a new nonlinear solve); ambiguity emits `incidence_ambiguous`.
   Boundary seeds trace inward only; interior seeds trace both
   orientations.
3. **Projection (spec §15)**: both planes (`(u,v)` and `(s,t)`),
   radius `min` of the componentwise bound (15.1) and the
   `sigma_max(pi Q)` form (15.3); §15.4's non-injectivity caveat is
   recorded in the fragment metadata so 2C treats fragments with
   identity.
4. **Census switch and dispositions**: `bd_bridge`'s pair census
   routes through the new path (the 2I/2L LOOK_TRACE hooks replaced);
   the superseded machinery — `pair_system.rs`'s elimination/phi/
   isolation stages and `chart4.rs`/`coverage4.rs` — is REMOVED from
   the production path in this packet (their suites are retired with
   them or reduced to the retained parts); the removals are listed in
   the RESULT per the disposition rule. The R^3 `certify_chart`/
   `cover_projection` machinery is UNTOUCHED (future accelerator).
5. **Observability (spec §20.4)**: the full counter set is recorded
   per candidate pair, including `cells_loop_free_pruned`,
   `r_selected_over_r_minus`, `rank_floor_minimum`, and
   `uncovered_seed_count` (a successful pair requires zero).
6. **Budget honesty**: the outer runtime contract is the 120 s door
   ceiling; budget exhaustion wraps the named stage refusal. The seed
   stage is the expected dominant term (spec §18.1 as corrected —
   §6 is a cheap early exit, the Theta(L/h_crit) bottleneck is
   otherwise unmitigated); the counters measure it.

## Done-when

1. check/fmt green; the new suite green on BOTH dev and
   `--profile quick`.
2. `truck123d/tests/lpadm_2n3_tangent_tube.rs` green (NEW FILE):
   (a) a synthetic transversal pair: seeds (2N2) -> slab chain ->
       dual-plane projection -> fragments -> landed 2C stitch, end to
       end;
   (b) C-TUBE acceptance/rejection on constructed marginal cases
       (l0 >= 1, Disc <= 0, componentwise failure) — each the typed
       outcome the spec names;
   (c) a closed loop fixture traced from one seed and closed by slab
       containment (no final-step clipping);
   (d) the superseded census hooks are gone and the new counters
       appear; existing suites named in the 2L/2I landings are either
       green unmodified or retired WITH their machinery (listed in
       the RESULT);
   (e) determinism across repeated runs (step proposal, halving,
       growth, radius selection, incidence ordering).
3. `cargo clippy -p truck123d --lib --locked` clean on the diff.
4. **Corpus census** (LOOK_TRACE; staged release pyd built fresh from
   HEAD, installed pyd untouched): `f1/monocoque` records the full
   §20.4 counter set and the stitch census. Expected honest shape:
   NON-ZERO projected traces and stitched components on the 179
   transversal pairs. A typed refusal naming the stage is the honest
   alternative and re-opens the owner adjudication. Door runs serial,
   fresh python per row, 120 s cap; `f1/cockpit` unregressed
   (bit-identical).
5. `cargo clippy -p truck123d --lib --locked` clean on the diff.
6. `RESULT.json` at the worktree root. **COMMIT BEFORE RESULT.**

## House rules

cargoq shim; H-3 same-line opt-outs; no `vendor/truck/**` or
`corpus/ttc/**` edits; door runs serial, never concurrent; determinism
discipline. Spec deviations are recorded adaptations, never silent.
A repeated honest stop on the continuation stage is an owner
adjudication — the worker's fallback is the typed refusal.
