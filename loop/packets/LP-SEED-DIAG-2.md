# WORK PACKET LP-SEED-DIAG-2 — the probe-level discriminator: what do the float "convergences" actually converge to, and why does certified square-system Krawczyk refuse 33,480/33,480

Status: **READY** (authored 2026-09-27 at HEAD 8f2ff18c; registry row to
insert at book time). Class: diagnosis (LP-RATFLUX-DIAG-1 / LP-GATE-DIAG-1
precedent — instruments only, nothing consumed).

## The question this packet answers (one sentence)

For the f1/monocoque corpus row at the merged HEAD (with LP-RES-POLY-SEED-
REFORMULATION active), do the float seed proposals converge to actual
contact points of intersecting surfaces, to closest points of DISJOINT
surfaces, or to roots of the direction-pinned square system that certified
Krawczyk then fails on width — three hypotheses with disjoint fix ladders.

## The measured facts this packet explains

LP-MONO-BUDGET-1-CENSUS (quiet host, HEAD 8f2ff18c, 2 runs bit-identical):
233 candidate pairs; 74 hull-excluded; 159 funnel pairs ALL refuse —
139 `seed_direction_unresolved` + 20 `projection_refused`; zero projected
traces; `face_newton_proposals=33,480, face_newton_converged=0`;
`e4_newton_converged=9,720/9,720` (the float bypass converges everywhere);
κ spend 29,874 refinement steps against the 1M allowance with depth 12/12
— budget nowhere near binding. GATE-DIAG-1's corpus ledger: the failure is
uniform across the refused class (top decile 31.2%), min control-net gap
2.31, hull depth-0 settle 28.2%, fan-out max 13.

## The three hypotheses (mutually exclusive on the readings)

- **H-DISJOINT:** many of the 159 pairs do not intersect at all. The float
  route converges to a closest-point pair; its residual is at the
  gap scale, and the certified refusal is CORRECT. Dominant fix:
  separation strength (difference-system Bernstein hull test, oriented
  slab bounds), not seed machinery.
- **H-GAUGE:** the surfaces intersect, but the direction-pinned gauge
  `ψ_a = Σ aᵢ τ*ᵢ(J)` has no zero in the dyadic leaf box (on an open arc
  the tangent may never sweep through the ⊥a hyperplane inside the box —
  an existence obstruction that WORSENS as boxes shrink). Float converges
  on F alone (‖F‖≈0) with the endpoint possibly outside the box or with
  |ψ_a| strictly positive; certified square Krawczyk correctly reports no
  root of S_a. Dominant fix: curve-level certification (loop detection +
  boundary-crossing seeding + certified continuation), not box seeding.
- **H-WIDTH:** roots of the square system exist in the box (float drives
  ‖S_a‖→0 IN the box) but the Krawczyk qualification radius exceeds the
  box at the depth cap. Dominant fix: a-posteriori verification centered
  at the float root (ε-inflation, Rump absolute term) — the dyadic width
  gate is deleted entirely.

## Design (pre-made)

1. **Per-probe instrument at the float acceptance site.** For every float
   proposal accepted by the bypass Newton, record: which residual the
   iteration drove (`‖F‖` on the 3-equation contact system vs `‖S_a‖` on
   the 4×4 direction-pinned system — name the route); the final f64
   residual(s) in model units; whether the endpoint lies inside the seed
   box; an estimate of the 4×4 point-Jacobian conditioning (‖J‖·‖J⁻¹‖ from
   the point LU, or the singular-value ratio if already computed); the
   angle between the two surface normals at the endpoint. Emitted as
   histogram aggregates per pair verdict class on `LOOK_TRACE`
   (`seed_probe_diag` one line per pair — the per-pair ledger pattern),
   full per-probe table only into the artifact if under ~50k rows,
   otherwise binned histograms.
2. **Per-failure instrument at the certified sites.** For every
   `certify_square4` refusal, record the failure mode: Krawczyk image
   containment (`K(X) ⊄ int X`) vs midpoint-solve divergence; the observed
   contraction factor ‖K(X)−m‖/radius(X); the box width at refusal. Same
   `seed_probe_diag` channel, class `cert_fail`.
3. **The fix-A preview (the decisive measurement).** For each accepted
   float probe, re-run ONE midpoint-preconditioned Krawczyk step on a box
   centered at the float endpoint with radius `c·max(‖residual‖, ε_abs)`
   for a small ladder of c (e.g. {2, 10, 100}) — ε-inflation WITH the
   Rump absolute term, diag-only, nothing consumed. Count how many probes
   certify at each rung. If a rung certifies most of the 9,720, fix A's
   win is measured directly (predicted: the 33,480 failed attempts
   collapse to ~10k single verifications); if none certify at any rung,
   the root does not exist (H-DISJOINT or H-GAUGE) and fix A is dead —
   equally decisive.
4. **Classification, one of the three hypotheses per verdict class**, each
   backed by the counter-fields above; MEASURED-DIFFERENT is an allowed
   outcome (the readings win over this packet's framing).
5. **No behavior change.** The landed funnel is byte-identical without the
   diag flag; every new counter additive and inert (Theorem 19 posture);
   the fix-A preview runs in a side channel on cloned boxes only.

## Cost model

Not applicable (diagnosis). The preview adds one Krawczyk step per accepted
probe (~9,720) — microseconds each, bounded by the existing per-pair work
budgets; record the paired-run wall delta anyway.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green; qtest green.
2. The instruments land (additive); the artifact
   `loop/results/LP-SEED-DIAG-2.json` records: per verdict class — the
   residual/angle/conditioning histograms, the cert-failure mode split,
   the ε-inflation ladder certification counts, and the H-DISJOINT /
   H-GAUGE / H-WIDTH classification with the fields that prove it.
3. Fixtures in `tests/lp_seed_diag2.rs`: (i) a synthetic intersecting
   rational pair classifies H-WIDTH (float in-box, ‖S_a‖→0, preview rung
   certifies); (ii) a synthetic disjoint pair at gap g classifies
   H-DISJOINT (float residual ≈ g); (iii) a synthetic open-arc pair with a
   tangent that never sweeps ⊥a classifies H-GAUGE (F-driven endpoint,
   |ψ_a| bounded away from 0 in the box).
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.

```yaml
id:          LP-SEED-DIAG-2
contract:    [LP-SEED-DIAG-2]
class:       diagnosis
crates:      [truck123d]
needs:       []
depends_on:  [LP-GATE-DIAG-1]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_seed_diag2.rs
  - probe_out/
  - loop/results/LP-SEED-DIAG-2.json
read_allow:
  - loop/results/LP-MONO-BUDGET-1-CENSUS.json
  - loop/results/LP-GATE-DIAG-1.json
  - loop/packets/LP-RES-POLY-SEED-REFORMULATION.md
tests_required: [truck123d/tests/lp_seed_diag2.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn certify_square4' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn krawczyk_certifies' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 7, cmd: "grep -cE 'SeedDirectionUnresolved' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 4, cmd: "grep -cE 'fn seed_pair_over_leaves' truck123d/src/atlas/characteristic.rs"}
  - {id: A5, min: 10, cmd: "grep -cE 'e4_newton_converged' truck123d/src/atlas/characteristic.rs"}
  - {id: A6, min: 8, cmd: "grep -cE 'face_newton_proposals' truck123d/src/atlas/characteristic.rs"}
  - {id: A7, min: 1, cmd: "grep -cE 'fn square_point_jacobian' truck123d/src/atlas/characteristic.rs"}
  - {id: A8, min: 2, cmd: "grep -cE 'fn e4_residual' truck123d/src/atlas/characteristic.rs"}
  - {id: A9, min: 5, cmd: "grep -cE 'fn residual' truck123d/src/atlas/characteristic.rs"}
  - {id: A10, min: 1, cmd: "grep -cE 'fn seed_pair_over_leaves_configured' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 35, ctx_tokens: 140000}
```
