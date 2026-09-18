# WORK PACKET LP-ADM-RI1D-TUBE-CONTRACT-PORT — RI1 stage 4: contact-tube error from the 2N3 fragments, FluxIntegrationPort, funnel wiring

Implements the fourth stage of `docs/RI1_CERTIFIED_FLUX_SPEC.md` (Rev. 2,
committed): the A2 resolved trace-tube input contract consumed from the
LANDED 2N3 tangent-tube machinery (§6, Lemma 6.1, the E_∂ term and the
BoundaryTubeFloorExceedsBudget floor), the `FluxIntegrationPort` declaration
in megaport.rs (the fifth stage port, alongside the four landed in
MEGAPORT-1 r3), and the bd_bridge routing of resolved-face flux call sites
through the port. This is the packet that makes RI1 a production consumer of
the census and closes the megaport port set.

Scope guard: ~400-600 production LOC.

```yaml
id:          LP-ADM-RI1D-TUBE-CONTRACT-PORT
contract:    [LP-ADM-RI1D-TUBE-CONTRACT-PORT]
class:       design
crates:      [truck123d, truck-certified]
needs:       [LP-ADM-RI1C-BOUNDARY-OPERATORS, LP-ADM-2N3-TANGENT-TUBE-WIRING]
depends_on:  [LP-ADM-RI1C-BOUNDARY-OPERATORS, LP-ADM-2N3-TANGENT-TUBE-WIRING]
write_allow:
  - truck123d/src/atlas/flux.rs
  - truck123d/src/bd_bridge.rs
  - vendor/truck/truck-certified/src/megaport.rs
  - truck123d/tests/lpadm_ri1d_tube_port.rs
read_allow:
  - docs/RI1_CERTIFIED_FLUX_SPEC.md
  - loop/results/LP-ADM-2N3-TANGENT-TUBE-WIRING.json
tests_required: [truck123d/tests/lpadm_ri1d_tube_port.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'pub struct TubeFragment' truck123d/src/atlas/tangent_tube.rs"}
  - {id: A2, min: 2, cmd: "grep -cE 'pub fn certify_slab' truck123d/src/atlas/tangent_tube.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'mod atlas_tangent_tube' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'pub fn from_code' vendor/truck/truck-certified/src/megaport.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

## Pre-made judgements (spec section -> implementation)

1. **A2 tube contract (spec §0.1 A2, §6)**: consume the 2N3 fragments
   (TubeFragment with its certified parameter-image box and radius ρ_i) and
   the 2C stitch's face topology; form Ê_ij = (E_ij ⊕ [−ρ_i,ρ_i]²) ∩ [0,1]²
   (6.1), G_ij per (6.2), E_∂ per (6.3) — double counting is SOUND, overlaps
   are not removed. The A2 topology clause (R △ R̂ ⊆ U_ρ) is certified from
   the stitch's resolved-face provenance; when it cannot be, the refusal is
   `BoundaryTubeTopologyMissing` — a positional boundary enclosure is NOT
   sufficient.
2. **The floor (spec §6, §9.3)**: β = ↓(η − 2E_∂); β ≤ 0 refuses
   `ResolvedFluxUncertified(Φ_best, BoundaryTubeFloorExceedsBudget)` WITHOUT
   reciprocal/quadrature/precision work (AT-10). Refining E_∂ is upstream's
   job (tighter tubes), never RI1's.
3. **FluxIntegrationPort (megaport.rs)**: declare the fifth stage port in
   the landed port table (PairSsiPort/ProjectionPort/MembershipWitnessPort/
   TrimClassPort precedent — vendor/truck/truck-certified/src/megaport.rs):
   `integrate_face` over a certified resolved face + weight certificate +
   tube set + width budget η, returning `CertifiedFlux` or
   `ResolvedFluxUncertified(Φ_best, reason)`; refusal codes registered
   through the existing `PortRefusal::from_code` table (§17's taxonomy).
   Port types reuse `Enclosure`, `ParamRect`, `CertifiedSurface` — no new
   interval primitive. The dependency law holds: the loop-side crate cannot
   name truck-certified; the geometry runs in truck123d with the port as the
   mirror (the MEGAPORT-1 r3 precedent).
4. **bd_bridge routing**: the resolved-face flux call site in the funnel's
   volume path routes through the new port. One call site, few-line diff;
   the funnel's refusal staging names the RI1 stage
   (`boolean_volume_refusal_stage` precedent). This packet absorbs the
   RI1-relevant slice of MEGAPORT-1B's routing work; MEGAPORT-1B's remaining
   scope (pair-search port routing) is unchanged.
5. **verify.py vendor-layout note**: this packet touches vendor/truck/** —
   verify.py's vendor-layout assumption may refuse (the truck123d-at-root
   gap); hand adjudication (scoped checks at merged HEAD + ledger + registry)
   is the de-facto procedure per STATE's machinery-defect list.
6. **H-1 policy**: vendor/truck/truck-certified carries the existing
   crate-level unwrap allows (MEGAPORT-1 precedent); new code uses no
   unwrap/expect/panic and needs no new allow.

## Done-when

1. `cargo fmt --all -- --check` exit 0; `cargo check -p truck123d --locked
   --all-targets` AND `cargo check -p truck-certified --locked --all-targets`
   green with RUST_MIN_STACK=134217728 and -j 1.
2. New suite green on BOTH profiles. Coverage:
   (a) **AT-10 contact-tube floor** — a certified positive-radius tube set
   with η ≤ 2E_∂ refuses `BoundaryTubeFloorExceedsBudget` with Φ_best = Φ₀
   and NO refinement work performed (assert via a work counter);
   (b) A2 present vs missing — the same face with the stitch topology
   certificate refuses `BoundaryTubeTopologyMissing` when the certificate is
   withheld;
   (c) E_∂ composed from real 2N3 fragment fixtures (the tangent_tube test
   substrate's fragments) matches the hand-computed Σ A_ij G_ij;
   (d) the port round-trip — bd_bridge's routed call site returns the
   RI1 result unchanged through `integrate_face`, and the refusal path
   surfaces the typed code through `PortRefusal::from_code`;
   (e) **AT-8 determinism** — bit-identical endpoints through the port.
3. Existing suites green unmodified (the full atlas battery, same list as
   RI1-A's done-when 3) PLUS the megaport protocol suite.
4. clippy: only the 5 recorded pre-existing bd_bridge warnings; clean on the
   diff in both crates.
5. RESULT.json at the worktree root AFTER the code commit.

## Stop conditions

- `anchor_mismatch`: any measured anchor below its min — STOP, record counts.
- `derivation_stop`: if the A2 topology certificate cannot be derived from
  the landed stitch provenance (a real design gap between 2C/2N3 and RI1),
  STOP with the derivation — do NOT weaken A2 to a positional enclosure.
- `scope_guard`: >600 production LOC — STOP and record.
- `existing_suite_regression`: any listed suite failing — STOP.
