# WORK PACKET LP-M2-TANGENCY-ARM — certified tangent and near-coincident pair contact for the Wave-2 rows

Implements the tangency-regime certificate machinery (owner spec: Theorem 22
cost model, MEGAPORT-2 booking, P2 census demand ~5.5k non-transversal pairs).
The transversal machinery (2N chain) requires rank DG = 3; tangential contact
is rank-deficient by nature and refuses honestly today
(`boundary_nontransverse` post-2N2R2). This packet adds the tangent regime's
own certificate family in a NEW inert leaf, routes tangent-suspect pairs
through it from the census, and leaves the transversal path untouched.

Scope guard: ~600-900 production LOC.

```yaml
id:          LP-M2-TANGENCY-ARM
contract:    [LP-M2-TANGENCY-ARM]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  []
write_allow:
  - truck123d/src/atlas/tangency.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lpadm_m2_tangency.rs
read_allow:
  - docs/RI1_CERTIFIED_FLUX_SPEC.md
  - loop/results/LP-ADM-2P-SEED-DIAGNOSIS.json
  - loop/results/TANGENCY-PREMISE-CENSUS.json
tests_required: [truck123d/tests/lpadm_m2_tangency.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'seed_and_project' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 4, cmd: "grep -cE 'boundary_nontransverse' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 2, cmd: "grep -cE 'pub fn certify_slab' truck123d/src/atlas/tangent_tube.rs"}
  - {id: A4, min: 3, cmd: "grep -cE 'tangency' truck123d/src/bd_bridge.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

## Pre-made judgements (spec Theorem 22 + the typed-refusal doctrine)

1. **Two regimes, one leaf** (spec §17):
   (a) **Near-coincident DISTINCT supports** (the common real case): two
   surfaces separated by a physical gap delta. The certificate is
   separation: subdivide the pair domain until the certified hull
   localization radius satisfies `2 Lambda h < delta` (26) — then the
   supports are certifiably distinct, the pair routes to the TRANVERSAL
   path (it is an ordinary separated/intersecting pair after all), and
   the conditioning cost `Theta(alpha (Lambda/delta)^2)` cells is recorded
   in the census counters (`tangency_conditioning_cells`). The hardness is
   bounded and tolerance-independent after separation — Theorem 22.
   (b) **TRUE tangency** (surfaces touching to first order): the contact
   set is where the signed distance function changes sign structure —
   certify via the second-order structure: the contact point/curve
   satisfies `G = 0` AND `DG` rank < 3 AND the Hessian form of the signed
   distance is sign-definite on the certified normal bundle. Certificate:
   Krawczyk containment on the AUGMENTED system (G, first-order condition)
   with the rank-deficiency carried as data, not assumed. Emit
   `tangency_certified` with the contact set's certified enclosure.
2. **The dispatch test**: a pair whose transversality margin is uncertain
   (the 2N2R2 tightened test returns ambiguous, not refusing) routes to
   the tangency leaf; the leaf FIRST attempts separation certification
   (a) — most real pairs separate at modest depth — and only genuine
   first-order contact enters (b). The leaf returns one of:
   `Separated{depth}` (route transversal), `TangencyCertified{...}`,
   `TangencyAmbiguous` (typed refusal, census-counted), or
   `CoincidentSupportUncertified` (defer to the landed co-support oracle
   contract — CS3 Tier 3 stays out of scope).
3. **Census integration**: bd_bridge's pair census counts the new outcomes
   (`tangency_separated`, `tangency_certified`, `tangency_ambiguous`,
   `tangency_conditioning_cells`) alongside the existing 20.4 set —
   additive counters only, no behavioral change to certified transversal
   pairs (their path is byte-identical: the tangency leaf is consulted
   ONLY when the tightened transversality test is ambiguous, which the
   current census shows is every currently-refusing pair).
4. **Soundness invariants**: no seed, trace, or stitch is emitted from
   tangency evidence alone — a `TangencyCertified` contact set feeds the
   census/witness accounting only; boolean verdicts still require the
   transversal path or the co-support oracle. If the tangency certificate
   would need to act as a membership verdict, STOP — that is a different
   packet (the witnesses/selector question is 2E-r2's).
5. **Determinism**: fixed subdivision order, fixed canonical dispatch,
   Morton-order canonical tie-breaking as everywhere in the atlas.
6. **H-1 policy**: no unwrap/expect/panic; typed refusals only.

## Done-when

1. `cargo fmt --all -- --check` exit 0; `cargo check -p truck123d --locked
   --all-targets` green with RUST_MIN_STACK=134217728 and -j 1.
2. New suite green on BOTH profiles. Coverage:
   (a) a synthetic near-coincident pair (gap delta) separates at the
   predicted depth and routes transversal — the conditioning cell count
   matches the Theorem-22 bound within the recorded constant;
   (b) a synthetic exact-tangency pair (quadratic contact) certifies
   `TangencyCertified` with a contact-point enclosure;
   (c) an ambiguous pair (cubic contact, unresolved at ceiling) refuses
   `TangencyAmbiguous` typed with the census counter incremented;
   (d) transversal pairs are byte-identical through the census with and
   without the leaf consulted (the no-behavioral-change invariant);
   (e) determinism across repeated runs.
3. Existing suites green unmodified: the full atlas battery + megaport
   protocol + 2p + 2n2r2 suites.
4. clippy: only the 5 recorded pre-existing bd_bridge warnings; clean on
   the diff.
5. RESULT.json at the worktree root AFTER the code commit.

## Stop conditions

- `anchor_mismatch`: any measured anchor below its min — STOP, record.
- `theory_stop`: if true-tangency containment cannot be certified on the
  augmented system without assuming the rank deficiency (circularity),
  STOP with the derivation — a TangencyAmbiguous refusal for the whole
  class is an honest landing; a fake certificate is not.
- `scope_guard`: >900 production LOC — STOP and record.
- `transversal_regression`: any certified transversal pair changing
  behavior — STOP (the no-behavioral-change invariant is load-bearing).
