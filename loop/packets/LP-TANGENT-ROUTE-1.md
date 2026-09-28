# WORK PACKET LP-TANGENT-ROUTE-1 — a tangential face arrival is a turning point, not a refusal

Status: **READY** (authored 2026-09-27 at HEAD 5536b454). Class: design
(flow repair — the line-level audit's V1+V2; see
docs/SEED_BOTTLENECK_THEORY.md §8).

## The defect (verified at line level, this session's audit)

At `seed_pair_inner_impl` (characteristic.rs:2023-2029), a leaf whose
boundary solve ends with ANY face in the tangential event is refused
immediately:

```rust
if let Some(face) = boundary.nontransverse {
    census.boundary_nontransverse = 1;
    return Err(SeedFailure { refusal: BoundaryNontransverse { face }, census });
}
```

This fires BEFORE the loop-free prune, the absence certificate, the gate,
and the interior solve — measured consequences on the corpus row:
`sdi_calls=0`, `gate_partitions < pairs`, `boundary_roots_certified=728`
while `boundary_seeds=0` in the returned sets, and all 139 refusing pairs
labeled with the pair-level hardcoded default
`seed_direction_unresolved` (characteristic.rs:2594, the else-branch of
the leaf loop) regardless of the true leaf failure.

**The theory violation:** a tangential face arrival — the curve touching
xⱼ = c without crossing — is a TURNING POINT of xⱼ|_C, a required node of
the Morse decomposition, not a failure. The implementation discards the
leaf's certified boundary roots (the arcs' entry/exit points on the other
faces) and refuses.

## Design (pre-made) — owner-corrected: split at the fold, not certify-and-keep

1. **Certify the fold.** At the `boundary.nontransverse` site: the
   tangential face gives axis j = face/2. Certify the fold with the
   direction-pinned square system Sⱼ = (F, τ*ⱼ) — a = eⱼ in the landed
   `solve_direction_inner` — on the ε-inflated box at the float root
   (the E4 route converges; Krawczyk via the unchanged `certify_square4`
   path). Sⱼ is nonsingular iff the fold is nondegenerate AND C is
   regular there; a refusal here means a degenerate fold or singular
   point, not a transversal failure.
2. **Split the leaf at the fold's certified xⱼ-enclosure** (or move the
   face plane off the critical value). Generically the fold sits strictly
   inside the leaf and the face exhibits two close crossings (or none) —
   that proximity is what defeats face Krawczyk. On each piece xⱼ|_C is
   monotone, so the ordinary face certification goes through on both
   pieces. Implementation: bounded-depth recursion — process the two
   pieces through the leaf seeding path again, depth-capped, merging the
   seed sets; typed refusal on exhaustion.
3. **Pairing, correctly stated.** Both branches leave the fold in the
   SAME xⱼ-direction and may exit through OTHER faces. The valid pairing
   needs: the fold is the UNIQUE critical point of xⱼ|_C in the piece
   (certified: the split at the fold's enclosure plus no further
   τ*ⱼ-zeros in the piece) plus loop-freeness; pairing follows from
   monotonicity on either side. Do not claim "same face" pairing.
4. **Typed outcomes for the non-generic regimes.** Degenerate folds
   (higher-order/flat contact — not "cusps": where τ* ≠ 0, C is smooth)
   and singular points of C (τ* = 0: DF drops rank; Sⱼ singular too)
   carry their own typed refusal/outcome — they never fold silently into
   the transversal route. The M2 tangency arm's conditioning machinery is
   their designated consumer.
5. **V2 — propagate real leaf codes.** In `seed_pair_over_leaves_configured`'s
   leaf loop, record the first leaf `Err`'s refusal and use it as the
   pair-level refusal when no leaf certified — replacing the hardcoded
   `SeedDirectionUnresolved` default. `NoContactCurve` keeps its
   all-excluded-certified precedence. Populate the `seed_codes`
   histogram from the per-leaf Err codes (it has never rendered).
6. **Counters.** `fold_route_attempts/certified/refused/split_depth`,
   folded; unarmed paths byte-identical (Theorem 19 posture). Soundness:
   fold certificates come from the landed Krawczyk route; float proposals
   never certify.
7. **Scope guard.** The gate-`Resolved` boundary merge (the second audit
   finding) is NOT in this packet — it touches the tracer's seed
   contract; it lands as its own step after this fix's census.

## Pass criterion

The booked post-landing census (LOOK_TRACE, LOOK_NEWTON_PROBE=1, cancel
OFF): refused pairs split measurably into fold-certified (re-entering),
curve-free (closing as E via the strengthened route or remaining typed),
and singular/typed; every remaining refusal carries its TRUE leaf code.
The armed probe cross-reads fold residuals and conditioning.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   qtest green; clippy clean on the diff.
2. Fixtures in `tests/lp_tangent_route1.rs`: (i) a synthetic pair whose
   curve touches a face tangentially completes the leaf with a certified
   turning seed and the other faces' boundary roots retained; (ii) a pair
   with no certifiable turning point refuses `BoundaryNontransverse`
   (true code) at the PAIR level; (iii) `seed_codes` renders the true
   leaf-code distribution; (iv) byte-identity for pairs the old path
   certified (equal-or-grown iron rule).
3. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.

```yaml
id:          LP-TANGENT-ROUTE-1
contract:    [LP-TANGENT-ROUTE-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-GATE-DIAG-5]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/tests/lp_tangent_route1.rs
  - probe_out/
  - loop/results/LP-TANGENT-ROUTE-1.json
read_allow:
  - docs/SEED_BOTTLENECK_THEORY.md
  - loop/results/LP-GATE-DIAG-5-CENSUS.json
tests_required: [truck123d/tests/lp_tangent_route1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn seed_pair_inner_impl' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 2, cmd: "grep -cE 'BoundaryNontransverse' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn solve_direction_inner' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn start_grid' truck123d/src/atlas/characteristic.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn seed_pair_over_leaves_configured' truck123d/src/atlas/characteristic.rs"}
  - {id: A6, min: 7, cmd: "grep -cE 'SeedDirectionUnresolved' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 25, ctx_tokens: 110000}
```
