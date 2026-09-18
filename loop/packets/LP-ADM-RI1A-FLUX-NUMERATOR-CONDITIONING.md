# WORK PACKET LP-ADM-RI1A-FLUX-NUMERATOR-CONDITIONING — RI1 stage 1: flux numerator n, weight conditioning, reciprocal-ready subdivision

Implements the first stage of the certified rational-face flux integrator spec
`docs/RI1_CERTIFIED_FLUX_SPEC.md` (Rev. 2, committed): the exact flux numerator
construction, the certified weight conditioning machinery, dyadic
reciprocal-ready subdivision, the coarse enclosure, and the RI1-POLY/RI1-CONST
dispatch detection. The leaf is additive and inert: nothing runs outside its
own suite and no solver path changes.

Scope guard: ~450-700 production LOC.

```yaml
id:          LP-ADM-RI1A-FLUX-NUMERATOR-CONDITIONING
contract:    [LP-ADM-RI1A-FLUX-NUMERATOR-CONDITIONING]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  []
write_allow:
  - truck123d/src/atlas/flux.rs
  - truck123d/tests/lpadm_ri1a_flux.rs
read_allow:
  - docs/RI1_CERTIFIED_FLUX_SPEC.md
tests_required: [truck123d/tests/lpadm_ri1a_flux.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'pub struct ScalarNet' truck123d/src/atlas/homogeneous.rs"}
  - {id: A2, min: 3, cmd: "grep -cE 'fn restrict' truck123d/src/atlas/homogeneous.rs"}
  - {id: A3, min: 15, cmd: "grep -cE 'TensorBernsteinPatch' vendor/truck/truck-certified/src/construct/patches.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'pub struct Enclosure' vendor/truck/truck-certified/src/megaport.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

## Pre-made judgements (spec section -> implementation)

1. **Flux numerator (spec §0.2, Lemma 0.1)**: build
   `n(u,v) = (1/3) det(N, N_u, N_v)` DIRECTLY from N by exact Bernstein
   differentiation (the 2N1 net substrate's exact forward differences) and
   multiplication (exact convolution). deg n ⪯ (3d_u−1, 3d_v−1) per (0.7);
   retain the exact smaller landed degree. NEVER form N·m/W² (no exact
   polynomial division). The exponent is THREE: g = n/W³ (Rev. 2 Appendix A
   erratum — Rev. 1's W⁴ is WRONG; AT-2 guards this).
2. **Weight hulls + conditioning (spec §1)**: H_B(W) by exact de Casteljau
   restriction (hull nesting 1.1); centre c_B the exact dyadic midpoint;
   r_B = (b_B − a_B)/(b_B + a_B) exactly (1.2); z_B has exact rational
   Bernstein coefficients.
3. **Reciprocal-ready subdivision (spec §3)**: dyadic square boxes only,
   child order (u⁻,v⁻),(u⁺,v⁻),(u⁻,v⁺),(u⁺,v⁺), Morton leaf order with
   lexicographic tie-breaking; split iff r_B > 1/2 (3.1); uniform depth bound
   J_W = ceil(log2+ κ_W) per Lemma 3.3 with a caller depth ceiling emitting
   `SubdivisionDepthExceeded`. Positivity pre-subdivision (§3.1) when upstream
   certifies W > 0 but the root coefficient minimum is non-positive;
   `WeightNotPositive` when it does not.
4. **Dispatch detection (spec §15)**: RI1-POLY iff every coefficient of W is
   exactly 1; RI1-CONST iff all equal one exact c > 0. Detection is exact
   coefficient comparison, never numeric.
5. **Coarse enclosure (spec §17.1)**: G₀ = ↑(|H(n)|/w_lo³), Φ₀ = [−G₀, G₀] —
   a complete certified enclosure exists before any refinement.
6. **H-1 policy**: the new leaf carries the module-level
   `#![deny(clippy::unwrap_used)]`-style discipline of the 2N leaves (no
   unwrap/expect/panic; typed refusals only). vendor/truck/** is untouched.

## Done-when

1. `cargo fmt --all -- --check` exit 0; `cargo check -p truck123d --locked
   --all-targets` green with RUST_MIN_STACK=134217728 and -j 1 (the
   environmental rustc stack mitigation recorded by the landed 2K/2L/2N1/2N2/
   2N3 RESULTs).
2. New suite green on BOTH profiles: `cargo test -p truck123d --test
   lpadm_ri1a_flux --locked` and `--profile quick`. Coverage:
   (a) **AT-2 integrand exponent** — fixture F1 of spec §18.1 (a=1): evaluate
   the constructed n and g = n/W³ at several exact rational (u,v) and assert
   exact equality with (18.2) g = (1+2au)/(3(1+au)²);
   (b) **AT-11 degenerate weight** — a fixture with a non-positive root
   coefficient and no upstream positivity certificate returns
   `WeightNotPositive` immediately; a tiny-w_lo fixture with a depth ceiling
   returns `SubdivisionDepthExceeded` carrying Φ₀;
   (c) **AT-12 pre-subdivision** — positive weight with non-positive root
   coefficient minimum plus certified upstream positivity completes §3.1 and
   reaches readiness;
   (d) **AT-4 precondition** — F9 (a=9, weight hull [1,10]) subdivides to
   readiness with every leaf r_B ≤ 1/2 (J_W = 4 per Lemma 3.3);
   (e) **dispatch detection** — W≡1 and W≡c fixtures route RI1-POLY /
   RI1-CONST; a general W routes to the rational path (stage 2 is RI1-B's);
   (f) determinism — identical input gives identical leaves, c_B, r_B, and
   Φ₀ endpoints.
3. Existing suites green unmodified: the full atlas battery
   (lpadm_2n1_homogeneous 7/0, lpadm_2n2_seeds 8/0, lpadm_2n3_tangent_tube
   7/0, and the 2h/2i/2j/2k/2l/2m/chart_inclusion/cover suites) — the leaf is
   additive and inert.
4. clippy: `cargo clippy -p truck123d --lib --locked` reports only the 5
   recorded pre-existing bd_bridge warnings; clean on the diff.
5. RESULT.json at the worktree root AFTER the code commit (COMMIT BEFORE
   RESULT).

## Stop conditions

- `anchor_mismatch`: any measured anchor below its min — STOP, record counts.
- `derivation_stop`: if the exact-degree bookkeeping of (0.7) or the exact
  midpoint arithmetic of §1.2 cannot be realized on the 2N1 substrate without
  silent rounding, STOP with the derivation and the exact obstruction.
- `scope_guard`: >700 production LOC — STOP and record.
- `existing_suite_regression`: any listed suite failing — STOP.

Recorded adaptation note: registration in `atlas/mod.rs` is NOT in the write
set; the leaf is exercised through the test's `#[path]` harness (the 2N2/2N3
precedent). RI1-D owns wiring.
