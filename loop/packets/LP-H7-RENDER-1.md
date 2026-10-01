# WORK PACKET LP-H7-RENDER-1 — the route telemetry + the trace-exit boundary route (folded: the render exists to observe the route)

Status: **READY** (authored 2026-09-30 at HEAD 0f9d51f4; scope folded —
Part A is the session-65 H7 telemetry finding, Part B is the
trace-exit bootstrap route the telemetry exists to observe; both are
small, mechanically specified, and share the die-hard observability
goal). Class: design. Two write-set regions, one worker.

## PART A — render the split/fold/E4 route counters at the door level

Evidence (H7): `characteristic.rs::SeedCensus` carries the full route
telemetry (`split_route_attempts` :960, `fold_route_attempts` :925,
`fold_propose_attempts` :946, E4 family :838-920), but bd_bridge's
`mirror_seed_census` (:24565) copies only a subset into the door-level
`PairProjectionCensus`, and the `trace_projection` format string renders
neither the split-route nor the fold-route family. Trap 4 verbatim: the
die-hard pairs' decision history has been unobservable since ROUTE-3
landed.

1. **Mirror.** Extend `mirror_seed_census` componentwise (`+=`, max for
   `split_route_max_depth` — it is a depth, not a sum):
   `split_route_attempts/certified/refused/max_depth`,
   `split_children_seeded`, `fold_route_attempts/certified/refused`,
   `fold_propose_attempts/converged/fallbacks`. Add the matching `pub
   usize` fields to `PairProjectionCensus` (serde + Default + PartialEq
   convention of the existing mirrored fields; characteristic.rs field
   names are authoritative).
2. **Render.** Append to the END of the `trace_projection` format string
   (exact-key convention; never reorder existing keys):
   `split_route_attempts={} split_route_certified={} split_route_refused={}
   split_route_max_depth={} split_children_seeded={} fold_route_attempts={}
   fold_route_certified={} fold_route_refused={} fold_propose_attempts={}
   fold_propose_converged={} fold_propose_fallbacks={}`.
3. **Immediacy.** Extend the per-pair `seed_diag` line with
   `split_attempts={} split_certified={} fold_attempts={} fold_proposals={}`
   (the pair's own delta) — a killed 600s run must still answer "did the
   split route fire on candidate N".
4. **Part A scope guard.** No behavior change; unarmed pairs render
   zeros; the key set grows (safe — the door bit-identity gate compares
   runs of the same build; keys identical across the two census runs).

## PART B — the trace-exit boundary route (bootstrap: the seed no longer requires Δⱼ)

Evidence: the 75 die-hard pairs are regular, well-conditioned contact
points (probe: 100% route_contact, conditioning ~3.4) that are NOT
width-limited (`class_hwidth = 0`) and NOT folds (`fold_dir_attempts`
consult, zero converge) — they fail in the gauge regime because the
boundary-seed route pins certification to the face system
F|_{xⱼ=c}, whose minor Δⱼ is small over a whole NEIGHBORHOOD of a
near-tangential arc. Meanwhile the direction-pinned system with d =
the cofactor secant direction converges on 9,720/9,720 float starts
(DIAG-2 measured), and the tracer already certifies face crossings by
arc bisection. The certificate exists in landed pieces that were never
chained.

**The chain (each stage's landed foundation and delta):**

```
E4 proposal          -> certify_direction_root -> continue_trace_from_interior
(characteristic.rs    (NEW: one pinning-row      (landed: tangent_tube.rs:803,
:8100, verbatim)      swap in certify_square4,    SeedKind::Interior :664, verbatim)
                      characteristic.rs:8151)
                     -> bisect_exit on the leaf planes -> TraceExitSeed
                     (generalize tangent_tube.rs:774/:121/:106)
```

1. **Bootstrap (step 1).** `e4_propose` (characteristic.rs:8100) ALREADY
   builds d = normalized cofactor tangent (lines 8113-8122) and solves
   [G(x); d·(x−x̂)] via `e4_newton_core` — the design's Φ_d, in float,
   verbatim. Delta: ZERO.
2. **Bootstrap certification (step 2, the only new certification code).**
   `certify_direction_root(pair, d, x_hat, cell, config)`: Krawczyk on
   Φ_d = (F, dᵀ(x−x̂)) — the landed `certify_square4` engine with the
   ψ_a gauge row SWAPPED for the constant row dᵀ anchored at x̂ (the
   interval Jacobian is `pair.jacobian(box)` plus one constant row).
   The radius ladder (Minors→Expanded) and
   `critical_seed_from_certificate` reuse unchanged. Soundness for free:
   the strict contraction certifies a unique p ∈ B with F(p)=0 AND
   rank DF(p) = 3 AND dᵀτ(x) ≠ 0 over the whole box (if dᵀτ = 0 for any
   x ∈ B, τ(x) ∈ ker[DF; dᵀ] contradicts nonsingularity). d is a frozen
   CONSTANT defining the system — it is never itself certified. A spurious
   E4 convergence (DIAG-2's correction-size caveat) is absorbed: no root
   in B ⇒ Krawczyk refuses ⇒ retry/refuse, never a false seed.
3. **Interior trace (step 3).** Emit p as a `CriticalSeed`; the landed
   consumer traces `SeedKind::Interior` two-direction verbatim
   (`project_pair_tubes` :1253). Delta: the trace's domain check
   (`outside_domain` :106) constrains to the LEAF box X for this route,
   so exits are detected at X's faces.
4. **Exit bisection (step 4, the one real generalization).** Generalize
   `exit_face`/`bisect_exit` (:121/:774) with the leaf-plane straddle
   target h(x) = xⱼ − c alongside the domain check. Pre-made decisions:
   - **Exit detection uses the slab's h-ENCLOSURE straddling zero**, not
     endpoint signs. A graze that stays straddled at minimum slab width
     refuses TYPED (a new `trace_exit_unresolved` code on the seed_diag
     line) — never silently dropped.
   - Each straddle event bisects independently: a near-graze yields TWO
     exits bracketing the dip (exactly the decomposition's need).
   - `TraceExitSeed` carries the branch ordering (slab index / arc
     parameter), not just the box — near-graze exit enclosures may
     OVERLAP and the pairing consumer disambiguates by parameter.
   - `SeedKind` (:664) gains the mapping arm; `seed_kind()` (:1218)
     maps the exit's face index to Boundary { axis, side }.
5. **Flow site.** The route lives in `seed_pair_inner_impl`'s
   `boundary.nontransverse` branch (:2343) AFTER the split route and the
   fold route refuse — the LAST route before the typed refusal. Order
   fixed: split (landed) → fold (landed) → trace-exit (this packet) →
   typed refusal. On bootstrap success the trace's exits REPLACE the
   face solves for the whole leaf (cleaner; the ROUTE-3 merge dedupe at
   :2030-2052 is the safety net).

**Soundness posture (the Bootstrap Exit Theorem, composition only).**
Krawczyk gives p ∈ C, regular, with dᵀτ ≠ 0 on B; the certified slabs
give a connected non-branching tube through p (Theorem 18 machinery,
landed); the generalized bisection certifies the crossing of Γ through
the face plane in the exit enclosure. Δⱼ is never required. The
wrong-admit guards: (i) the dense-float-trace cross-check on every new
decomposition (the ROUTE-1/3 guard); (ii) the bisection's `sealed` flag
is the acceptance criterion — a float tangent never certifies; (iii)
uncertifiable grazes refuse typed. Soundness is immediate from the
chain; COVERAGE (every eligible component receives a bootstrap attempt)
is inherited from the landed seed-completeness contract — this route
adds a second bootstrap for the same obligation, not a new one.

**Part B scope guard.** No change to the transversal path, the healthy
face solves, the gate, or the interior dovetail; the split/fold routes
run FIRST and unchanged; pairs the old paths certify are byte-identical
(equal-or-grown). The tracer-consumer change (the seed sum type) is
self-contained: `BoundarySeed`'s existing variant and every existing
consumer arm are untouched; the new variant is additive with a default
mapping.

## Cost model (the cost-model law)

Per die-hard pair: 1 E4 proposal (measured ~µs-ms) + 1 Krawczyk (the
landed square-4 cost at the ε-inflated box) + one leaf-scoped trace
(the slab machinery's per-slab cost × the arc's slab count) + per-exit
bisections. Predicted: the 75 die-hards' seed accumulated 4,064s →
dominated by the trace slab count; top-pair elapsed 218s → the trace
cost (bounded by the leaf's arc length / h_min); and — the decisive
read — `boundary_nontransverse` refusals 75 → the residual that neither
certifies nor trace-exits (target: near zero; whatever remains carries
the true typed code). FALSIFIERS: the Part A counters (rendered!) —
`split_route_attempts`/`fold_route_attempts` unchanged (the earlier
routes run first), the new route's attempt/certified counters
(`trace_seed_attempts`, `trace_seed_certified`, `trace_exit_seeds`,
`trace_exit_unresolved` — add to SeedCensus, mirror, render per Part
A), and the seed_diag elapsed distribution. If the new route certifies
0 on the die-hards, the packet failed honestly — the gauge-regime
residual is then the recorded frontier.

## Pass criterion

Fixtures green + the post-fix census (2B recipe, stripped release):
Part A keys render with plausible values (split/fold attempts on the
die-hards NOW OBSERVABLE — the falsifying read for ROUTE-3's corpus
behavior), the trace-exit route's counters read attempts ≥ the die-hard
population and certifications > 0, `boundary_nontransverse` shrinks
materially, determinism bar green.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   qtest green; clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` — does
   not block (recorded in the LEDGER).
2. Fixtures in `tests/lp_h7_render1.rs` (Part A) and
   `tests/lp_trace_seed1.rs` (Part B):
   - A: (i) split-route pair renders non-zero `split_route_*` (door +
     seed_diag); (ii) fold-route pair renders non-zero `fold_route_*`;
     (iii) unarmed pair renders zeros; (iv) max_depth aggregates as max;
     (v) determinism.
   - B: (i) a synthetic near-tangential pair (the DIAG-2 gauge class:
     transversal crossings, tiny |τⱼ| along the arc) whose face solve
     refuses completes via the trace-exit route with BOTH crossings
     certified as TraceExitSeeds; (ii) a graze below the certification
     resolution refuses `trace_exit_unresolved` typed (never dropped);
     (iii) two exits from one graze carry distinct orderings; (iv) the
     dense-float-trace cross-check passes on every new decomposition and
     any mismatch fails; (v) the earlier routes' outcomes are
     byte-identical on pairs they already certify (equal-or-grown);
     (vi) determinism; (vii) a pair whose bootstrap Krawczyk refuses
     keeps the typed refusal.
3. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   The RESULT.json `"status"` field MUST be exactly `"done"` (lowercase)
   — the operator's landable-status list is closed. All cargo
   invocations go through the queue (the `cargo` on PATH IS the queue
   shim). Do not invoke cargo by absolute path; do not unset the shim.
   Write RESULT.json at the WORKTREE ROOT, not loop/results/.

```yaml
id:          LP-H7-RENDER-1
contract:    [LP-H7-RENDER-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-FLUX-MEMO-2]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/atlas/tangent_tube.rs
  - truck123d/tests/lp_h7_render1.rs
  - truck123d/tests/lp_trace_seed1.rs
  - probe_out/
  - loop/results/LP-H7-RENDER-1.json
read_allow:
  - loop/results/LP-FLUX-WAVE-CENSUS.json
  - docs/SEED_BOTTLENECK_THEORY.md
tests_required: [truck123d/tests/lp_h7_render1.rs, truck123d/tests/lp_trace_seed1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn mirror_seed_census' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'pub split_route_attempts' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'pub fold_route_attempts' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 2, cmd: "grep -cE 'pub fold_propose_attempts' truck123d/src/atlas/characteristic.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'trace_projection candidate_pairs' truck123d/src/bd_bridge.rs"}
  - {id: A6, min: 8, cmd: "grep -cE 'seed_codes' truck123d/src/bd_bridge.rs"}
  - {id: A7, min: 2, cmd: "grep -cE 'fn e4_propose' truck123d/src/atlas/characteristic.rs"}
  - {id: A8, min: 2, cmd: "grep -cE 'fn certify_square4' truck123d/src/atlas/characteristic.rs"}
  - {id: A9, min: 1, cmd: "grep -cE 'fn solve_direction_inner' truck123d/src/atlas/characteristic.rs"}
  - {id: A10, min: 1, cmd: "grep -cE 'fn continue_trace' truck123d/src/atlas/tangent_tube.rs"}
  - {id: A11, min: 1, cmd: "grep -cE 'fn bisect_exit' truck123d/src/atlas/tangent_tube.rs"}
  - {id: A12, min: 1, cmd: "grep -cE 'fn exit_face' truck123d/src/atlas/tangent_tube.rs"}
  - {id: A13, min: 1, cmd: "grep -cE 'enum SeedKind' truck123d/src/atlas/tangent_tube.rs"}
  - {id: A14, min: 1, cmd: "grep -cE 'fn seed_pair_inner_impl' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 35, ctx_tokens: 150000}
```
