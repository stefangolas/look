# WORK PACKET LP-ADM-RI1B-RECIPROCAL-GREEN-ENCLOSURE — RI1 stage 2: reciprocal polynomialization, Green reduction, budgeted enclosure on polynomial-boundary faces

Implements the second stage of `docs/RI1_CERTIFIED_FLUX_SPEC.md` (Rev. 2,
committed): the certified reciprocal reduction (Lemma 2.1-2.5), the Green
antiderivative and contour identity (§4.1), exact polynomial-arc boundary
integration (§5.2), the complete enclosure composition (§7), the canonical
budget allocation (§9), and the staged refinement skeleton (§11) on faces
whose boundary arcs are all polynomial (rational arcs and root isolation are
RI1-C's). The leaf remains additive and inert.

Scope guard: ~450-700 production LOC.

```yaml
id:          LP-ADM-RI1B-RECIPROCAL-GREEN-ENCLOSURE
contract:    [LP-ADM-RI1B-RECIPROCAL-GREEN-ENCLOSURE]
class:       design
crates:      [truck123d]
needs:       [LP-ADM-RI1A-FLUX-NUMERATOR-CONDITIONING]
depends_on:  [LP-ADM-RI1A-FLUX-NUMERATOR-CONDITIONING]
write_allow:
  - truck123d/src/atlas/flux.rs
  - truck123d/tests/lpadm_ri1b_green.rs
read_allow:
  - docs/RI1_CERTIFIED_FLUX_SPEC.md
tests_required: [truck123d/tests/lpadm_ri1b_green.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'pub struct ScalarNet' truck123d/src/atlas/homogeneous.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'pub fn hull' vendor/truck/truck-certified/src/megaport.rs"}
  - {id: A3, min: 3, cmd: "grep -cE 'fn restrict' truck123d/src/atlas/homogeneous.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

## Pre-made judgements (spec section -> implementation)

1. **Reciprocal series (spec §2)**: S_{B,K} by exact Horner evaluation in z_B
   (2.3); f_{B,K} = n · S_{B,K} by exact convolution (2.4 degree bound); the
   scalar c_B⁻³ stays OUTSIDE the polynomial, applied as an outward-rounded
   interval factor at the box contour (7.1) — every polynomial coefficient
   stays exact. Tail bounds: implement the half-radius form (2.9) — with r_*
   = 1/2 it is always valid — and the closed form (2.8) in outward-rounded
   intervals; the ratio bound (2.7) only with its θ < 1 condition.
2. **Green antiderivative (spec §4.1)**: Q_{B,K} per (4.2) with the exact
   factor h/(D_u+1); the contour identity (4.3) over each leaf's computed
   region; NO two-dimensional quadrature anywhere.
3. **Polynomial arcs (spec §5.2)**: method 2, exact Bernstein composition —
   F(t) = Q(γ(t)) v'(t) composed exactly into degree-L_F Bernstein form
   (5.1) and integrated by ((β−α)/(L_F+1)) Σ c_j (5.2). Zero analytic
   quadrature remainder on polynomial arcs.
4. **Enclosure composition (spec §7)**: J_contour, E_recip, E_tot, Φ_cand
   with outward-rounded Minkowski sums in canonical order; E_quad = 0 and
   E_tan = 0 at this stage (no rational arcs, no clusters — RI1-C).
5. **Budget + staged refinement (spec §9, §11)**: β = ↓(η) at this stage
   (no E_∂ yet — a zero tube set IS a valid A2 with ρ_i = 0); targets
   E_recip ≤ β/8, W_contour ≤ β/4; global order bound K_η (10.2) as the
   termination bound, per-box K_B from E_B as the local choice; monotone
   retention Φ_best via (17.2). Stage 4 precision: binary64 first, and the
   operator SHALL refuse `PrecisionLimitExceeded` below its rounding floor
   (spec §11 — this is the typed floor, not a failure).
6. **H-1 policy**: no unwrap/expect/panic; typed refusals only.

## Done-when

1. `cargo fmt --all -- --check` exit 0; `cargo check -p truck123d --locked
   --all-targets` green with RUST_MIN_STACK=134217728 and -j 1.
2. New suite green on BOTH profiles. Coverage (spec §18-19):
   (a) **AT-3** — F1 (a=1) on [0,1]², several decreasing η: reference value
   (2 ln 2 − 1/2)/3 ∈ Φ and wid Φ ≤ η; ZERO weight subdivisions (F1 is
   reciprocal-ready at the root, r = 1/3);
   (b) **AT-4** — F9 (a=9): conditioning splits occur, every leaf r_B ≤ 1/2,
   reference value ((2/9) ln 10 − 1/10)/3 contained;
   (c) polynomial-boundary faces with curved polynomial arcs (the F-fixture
   face {0 ≤ v ≤ u²} on F1): exact polynomial composition path, reference
   1-D value ∫₀¹ (φ₂−φ₁) g du (spec §18: g is v-independent) contained;
   (d) **AT-7 width monotonicity** — retained enclosures non-expanding for
   η₁ > η₂ > η₃;
   (e) **AT-8 determinism** — bit-identical endpoints and refinement metadata
   on repeated runs;
   (f) **RI1-POLY regression** — the W≡1 dispatch reduces to the exact
   polynomial contour semantics and matches the analytic reference; if the
   landed polynomial volume path (bd_bridge certified_spline_loft_volume) is
   verified consumable at authoring time, assert the shared-arithmetic
   comparison the spec's AT-1 names; if NOT consumable, record the
   obstruction instead of asserting (RI1-D owns the cross-path regression).
3. Existing suites green unmodified (the full atlas battery, same list as
   RI1-A's done-when 3).
4. clippy: only the 5 recorded pre-existing bd_bridge warnings; clean on the
   diff.
5. RESULT.json at the worktree root AFTER the code commit.

## Stop conditions

- `anchor_mismatch`: any measured anchor below its min — STOP, record counts.
- `derivation_stop`: if the exact Horner construction, the (5.2) exact
  Bernstein composition, or the outward-rounded composition (7.1)-(7.4)
  cannot be realized without a silent rounding step, STOP with the derivation.
- `scope_guard`: >700 production LOC — STOP and record.
- `existing_suite_regression`: any listed suite failing — STOP.
