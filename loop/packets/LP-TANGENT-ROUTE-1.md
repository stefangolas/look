# WORK PACKET LP-TANGENT-ROUTE-1 — a tangential face arrival is a fold or a singularity, not a refusal

Status: **READY** (authored 2026-09-27 at HEAD 5536b454; design corrected
2026-09-27 after owner review — attempt 0001 killed pre-work). Class:
design (flow repair — the line-level audit's V1+V2; see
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

**The theory violation:** a tangential face arrival means τ*ⱼ = 0 near
the face — which happens in two distinct regimes: (1) a FOLD of xⱼ|_C at
a regular point of C (τ* ≠ 0, tangent parallel to the face) — a required
node of the Morse decomposition; (2) a SINGULAR POINT of C (τ* = 0
entirely: DF drops rank — self-intersection or cusp of C). The
implementation discards the leaf's certified boundary roots and refuses,
in both regimes.

## Design (owner-corrected: split along the transverse axis, not xⱼ)

1. **Certify the fold.** At the `boundary.nontransverse` site: the
   tangential face gives axis j = face/2. Certify the fold with the
   direction-pinned square system Sⱼ = (F, τ*ⱼ) — a = eⱼ in the landed
   `solve_direction_inner` — on the ε-inflated box at the float root
   (the E4 route converges; Krawczyk via the unchanged `certify_square4`
   path). **The determinant, precisely:** expanding along the gauge row,
   det[Sⱼ] = ±⟨∇τ*ⱼ, τ*⟩ = ±|τ*|·(d/ds τ*ⱼ). The first factor is the
   tangent norm; the second is the fold's NONDEGENERACY — exactly the
   measurable quantity separating the generic route from the
   degenerate-fold refusal. Read it off the Sⱼ conditioning (the armed
   probe's ~3.4 readings suggest healthy); do not replace it with |τ*|,
   or the degenerate outcome loses its trigger. Sⱼ is nonsingular iff
   the fold is nondegenerate AND C is regular there; a failure here
   means a degenerate fold or a singular point of C (τ* = 0 makes Sⱼ
   singular too), not a transversal failure.
2. **Split along a TRANSVERSE axis, never along xⱼ.** k = argmax|τ*ₖ|
   over the coordinates at the certified fold; split the leaf at the
   MIDPOINT of the fold's certified xₖ-enclosure. (An xⱼ-split at the
   fold's xⱼ-value RECREATES the defect: the plane xⱼ = f is tangent to
   C at the fold, the original face xⱼ = c is untouched so both close
   crossings stay on the same face of the same piece, and the tangential
   event reappears on the new face.) The xₖ-split gives: the fold becomes
   a TRANSVERSE crossing of the new face (the relevant minor there is
   |τₖ| ≈ |τ*| — the best conditioning available); each half contains
   exactly one fold branch, so the two close crossings on xⱼ = c land in
   different halves; xⱼ|_C is monotone on each half subject to (3).
   Implementation: bounded-depth recursion — process the two pieces
   through the leaf seeding path again, depth-capped, merging the seed
   sets; typed refusal on exhaustion.
3. **Pairing needs certified exclusion, not just a certified fold.**
   Krawczyk proves uniqueness only inside its own box. "Unique critical
   point of xⱼ|_C in the piece" requires showing Sⱼ has no roots in the
   REST of each half — 0 ∉ ⟦Sⱼ⟧ on the complement, or subdivision to
   that effect; a second fold elsewhere in the leaf silently breaks the
   monotonicity argument. With the xₖ-split the pairing is simple: one
   branch per half, joined across the shared face at the fold's
   transverse crossing. If a half holds several monotone arcs,
   monotonicity and loop-freeness alone do not fix endpoint pairing —
   verify the existing pairing logic covers that case before counting
   the leaf complete.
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

**Wrong-admit guard (mandatory).** This is a NEW certification route: its
real worst case is a WRONG ADMIT, not a labeled refusal — an unsound
split (the xⱼ-split is the concrete example) would produce a tangent
face, or a pairing built on a false monotonicity premise. Before any
census admit from this path is trusted, cross-check each new
decomposition against a DENSE FLOAT TRACE of the curve (cheap; catches
exactly this class).

**Count provenance.** 141 vs 139 are different populations: 141 =
door-level totality violations across the row's several funnel calls;
139 = the failing 233-pair cut's own refusals. Any before/after number
states which population it refers to.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   qtest green; clippy clean on the diff.
2. Fixtures in `tests/lp_tangent_route1.rs`: (i) a synthetic pair whose
   curve folds strictly inside a leaf completes via the xₖ-split with
   the two close crossings certified on separate pieces; (ii) a pair
   with no certifiable fold refuses with its TRUE code at the PAIR
   level; (iii) `seed_codes` renders the true leaf-code distribution;
   (iv) the dense-float-trace cross-check runs on every new
   decomposition and any mismatch fails the fixture; (v) byte-identity
   for pairs the old path certified (equal-or-grown iron rule).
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
