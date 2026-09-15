# WORK PACKET CT-400-TRANSVERSALITY-MARGIN — certified rank margin for pair admission (P6)

Build-spec Wave 4, first packet: admission switches from the scalar
`Iσ` gate to the certified transversality margin `Iσ_tr` (the smallest
singular value of the contact system's Jacobian, evaluated as an
interval over the pair's common parameter box). The theory is CONTACT
ATLAS SPEC §11 (selector uncertainty) and §6 (certified pair search);
the frozen contracts are the landed CT-000 shim (residual model,
refusal vocabulary) and the scheduler. This packet adds ONE device: a
certified lower bound `σ_min_lo > 0` proving the contact system is
transversal on the box, or the honest refusal `RankUncertified` when
the enclosure contains 0.

```yaml
id:          CT-400-TRANSVERSALITY-MARGIN
contract:    [CT-400-TRANSVERSALITY-MARGIN]
class:       design
crates:      [truck123d]
depends_on:  [CT-000-ATLAS-CONTRACT-SHIM]
needs:       [CT-000-ATLAS-CONTRACT-SHIM]
write_allow:
  - truck123d/src/atlas/margin.rs
  - truck123d/tests/atlas_margin.rs
read_allow:
  - docs/CONTACT_ATLAS_SPEC.md
  - docs/THEORY_GAPS_ADMISSION_CONTACT.md
tests_required: [truck123d/tests/atlas_margin.rs]
anchors:
  - {id: A1, min: 1,  cmd: "grep -cE '\\bmod atlas\\b' truck123d/src/lib.rs"}
  - {id: A2, min: 7,  cmd: "grep -cE 'TraceSpanResidual' truck123d/src/atlas/contract.rs"}
  - {id: A3, min: 27, cmd: "grep -cE '\\bpub (struct|enum|fn|trait)\\b' truck123d/src/atlas/scheduler.rs"}
  - {id: A4, min: 5,  cmd: "grep -cE '\\bResolved\\b' truck123d/src/atlas/cosupport.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

Anchors measured at authoring time against the tree containing the
landed CT-000/CT-101/CT-201/CT-202/CT-220/CT-300. **Re-measure at
dispatch** (gen_packet --check refuses the mismatch).

## Pre-made judgements (the worker does not design)

1. **The certified bound is via the normal equations, not an interval
   SVD.** `σ_min(J)² ≥ λ_min(JᵀJ)`, and a sound lower bound on the
   smallest eigenvalue of the symmetric PSD matrix `JᵀJ` over the box is
   `min_i (diag(JᵀJ)_i − Gershgorin radius_i)` where `JᵀJ` is evaluated
   in interval arithmetic over the box with OUTWARD rounding and the
   Gershgorin radii are taken from the interval upper bounds. This is
   the derivation the packet fixes; the worker implements it. If the
   bound is ≤ 0 on a genuinely transversal pair, the answer is
   `RankUncertified` — never a looser "probably positive" heuristic,
   never a floating-point SVD.
2. **The margin is a three-way answer, reusing the CT-300 shape**:
   `Transversal(σ_min_lo) | RankUncertified`. There is no "not
   transversal" positive answer — a proven zero rank is the Iσ=0 case
   the co-support oracle already owns (planar coincidence); this packet
   only CERTIFIES strict transversality.
3. **Admission consumption is OUT OF SCOPE.** The scheduler's admission
   gate switches in CT-210/CT-310 integration. This packet ships the
   device + its certificate record (the bound enters the certificate
   record so the audit can re-derive it).
4. **The Jacobian entries come from the landed residual model**
   (`TraceSpanResidual`'s Φ evaluation); interval evaluation of the
   partials uses outward-rounded interval arithmetic only. No new
   arithmetic layer — reuse the landed interval ops.

## Done-when

1. `cargo test -p truck123d --test atlas_margin --locked` green:
   (a) a known transversal pair (two boxes meeting at a transversal
   edge) certifies `Transversal` with `σ_min_lo > 0` and the recorded
   bound is reproducible bit-for-bit (determinism);
   (b) a near-degenerate grazing pair answers `RankUncertified` — the
   adversarial fixture must place the true σ_min close enough to zero
   that the Gershgorin bound cannot resolve it;
   (c) a singular configuration (shared planar face) answers
   `RankUncertified`, cross-checked against the CT-300 oracle's
   `Resolved` answer for the same pair (the two devices must agree on
   who owns the case);
   (d) an axis-aligned identity Jacobian sanity fixture certifies
   σ_min_lo = 1 exactly (outward rounding must not round the exact
   case).
2. fmt clean; `clippy -p truck123d --lib` clean on the diff.
3. Write `RESULT.json` AT THE WORKTREE ROOT (nowhere else), stating the
   tightness observed: the ratio `σ_min_lo / σ_min_true` on fixture (a)
   — the tightening work in later waves depends on this number being
   recorded honestly.
