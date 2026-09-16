# WORK PACKET LP-ADM-1B-LOFT-ADMISSION — admit compiled loft boundary cycles to the boolean funnel

Theory: `LP-ADM-1` (owner-authored), part 2 of 2. Part 1
(LP-ADM-1A-BOUNDARY-EXTRACTOR) landed the neutral extractor, cap rows,
and seam provenance with zero behavior change. This packet flips the
behavior: `SolidSpec::Loft` operands compile to
`CertifiedBoundaryCycle`s and route through the existing boolean
funnel — no `E_UNSUPPORTED_ENVELOPE` for a loft that compiles — and
`f1/monocoque` + `f1/engine_cover` construct certified volume brackets
under the 120 s ceiling.

```yaml
id:          LP-ADM-1B-LOFT-ADMISSION
contract:    [LP-ADM-1B-LOFT-ADMISSION]
class:       design
crates:      [truck123d]
depends_on:  [LP-ADM-1A-BOUNDARY-EXTRACTOR, MEM-3-FUNNEL-ORDERING]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/facade.rs
  - truck123d/tests/lpadm_loft_admission.rs
read_allow:
  - docs/RATIONAL_PATCH_FLUX_DESIGN.md
  - loop/results/MEM-2-FACTS-RUNTIME.json
  - loop/results/MEM-3-FUNNEL-ORDERING.json
tests_required: [truck123d/tests/lpadm_loft_admission.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE '\\bfn spline_loft_boundary_rows\\b' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 2, cmd: "grep -cE 'Refusal::UnsupportedEnvelope' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE '\\bfn swept_pair_is_admitted\\b' truck123d/src/facade.rs"}
  - {id: A4, min: 1, cmd: "grep -cE '\\bfn cell_flux_bracket\\b' truck123d/src/bd_bridge.rs"}
budget:      {turns: 55, ctx_tokens: 160000}
```

Anchors measured 2026-09-16 (A1 lands with 1A; A2=2 at the
MEM-2/GATE-WIDEN HEAD; A3=1 facade.rs; A4=1). Re-measure at dispatch.

## Pre-made judgements (do not relitigate; deviations go in RESULT notes)

0. **AUDIT REVISION (docs/LP_ADM_AUDIT.md, 2026-09-16): the admission
   widening premise is superseded.** The MONO-8 extraction adapter
   (bd_bridge.rs ~L6598) ALREADY extracts `SolidSpec::Loft` operands
   (`spline_loft_volume_rows`) and the funnel already runs the pair —
   the `E_UNSUPPORTED_ENVELOPE` the corpus rows see is a MISLABELED
   funnel failure: `boolean_volume_refusal_to_refusal`
   (bd_bridge.rs:5942) maps SEVEN distinct funnel failures
   (MembershipIndeterminate, BudgetExceeded, ExtremeSlabContaminated,
   MalformedPatch, RationalWeights, BooleanProductVolumeUnavailable,
   RefinementBudgetExceeded) onto the ONE label `NonCanonicalCarrier`.
   This packet's content is therefore: (a) **stage-honest refusal
   mapping** — preserve the funnel refusal kind through the mapping
   (~50 LOC, the highest diagnostic value in the program); (b)
   re-run the corpus rows and RECORD which funnel stage actually
   fails on monocoque/engine_cover/power_unit — that measurement
   selects the stage-2 fix; (c) the canonical-equivalence tests; (d)
   the interaction census (unchanged). The original sections 1-3
   below remain as the architecture target but are NOT obligations
   of this packet.
1. **The admission sequence is LP-ADM-1 section 20's**, implemented on
   top of the landed MEM-3 ordering (do not duplicate MEM-3's
   budget/work-counter machinery — consume it): Preflight ->
   Extract(A) -> Extract(B) -> BoundaryValidate (BC1-BC8 checks:
   weights positive, seams matched, caps closed, provenance present)
   -> MEMCompat -> Transversality -> Solve. The solver runs only on
   an `AdmittedBoundaryPair`.
2. **The consult widens to capability, not carrier names.**
   `swept_pair_is_admitted` (facade.rs) gains the
   `CanCompileCertifiedBoundary(S)` predicate: a carrier is admitted
   when its extraction produces a certified boundary cycle — Loft
   joins the swept carriers by producing rows, not by being added to
   a list. A failed extraction refuses typed at EXTRACTION with the
   underlying reason.
3. **MEM compatibility probe FIRST (LP-ADM-1 section 14).** Before any
   wiring: inject a non-unit-weight extracted loft row into the
   MEM-1 classifier. Expected: the corpus loft rows are unit-weight
   (polynomial section interpolation) and MEM accepts them as-is; the
   landed `MembershipRefusal::RationalWeights` (bd_bridge.rs:9157)
   fires only for genuine rational rows. IF a rational row is
   refused, STOP the admission widening for rational rows, implement
   the rational membership adapter (positive-weight hull enclosures;
   Bézier clipping optional, not required), and record it — that is
   this packet's one authorized scope expansion.
4. **Typed refusal algebra (LP-ADM-1 section 19).** Every stage names
   itself: EXTRACTION / WEIGHT_HULL / SEAM / TRANSVERSALITY /
   MEMBERSHIP / SOLVER_BUDGET. The generic
   `E_UNSUPPORTED_ENVELOPE / NonCanonicalCarrier` is no longer a
   valid final answer for a pair that compiles. The two existing
   `Refusal::UnsupportedEnvelope` sites (bd_bridge.rs:828/864, the
   section-lathe/section-prism degenerate-volume guards) are NOT part
   of this packet — leave them; they guard different predicates.
5. **Canonical equivalence before corpus rows** (LP-ADM-1 section 32):
   a loft interpolating to a canonical cylinder/cone-equivalent
   geometry must produce the same bracket class as the canonical
   funnel route (bit-identical if normalization yields identical
   rows; otherwise intersecting brackets containing the analytic
   value).
6. **No new solver, no SSI rewrite, no winding-number approximation**
   (LP-ADM-1 sections 29/31). The funnel is unchanged downstream of
   the compiled boundary.

## Done-when

1. `cargo check -p truck123d --tests --locked` green.
2. `cargo test -p truck123d --test lpadm_loft_admission --locked`
   green: the MEM-compat probe result recorded; canonical equivalence
   tests; a supported `Loft x Loft` cut certifies a bracket on
   synthetic lofts; each refusal stage typed and named (deliberately
   broken fixtures refuse at the right stage — the section-33
   regressions).
3. Existing suites green unmodified (facts_cache, membership,
   membership_subdivision, lpadm_boundary_extractor, loft-volume
   tests).
4. **The corpus door probe** (fresh python per row, serial, 120 s
   cap), recorded in RESULT: `f1/monocoque` and `f1/engine_cover`
   CONSTRUCT with certified volume brackets (the packet's headline
   obligation), plus `f1/cockpit` unregressed (constructs, wall
   within 2x of its 26.4 s MEM-2 baseline) and `f1/power_unit` within
   its MEM-3 post-ordering behavior. A 120 s ceiling timeout on
   monocoque or engine_cover is a FAIL — call it out, do not paper
   over.
5. `cargo fmt -p truck123d -- --check`; `cargo clippy -p truck123d
   --lib --locked` clean on the diff.
6. **Interaction census recorded** (LP-ADM-1A addendum section 18):
   for `f1/monocoque` and `f1/engine_cover`, the door probe RESULT
   additionally reports the compiled patch counts (N_A, N_B), the
   naive pair count, the AABB candidate-pair count after BVH
   traversal, and the candidate interaction-component estimate. Cheap
   instrumentation only — no architecture change in this packet; the
   census decides whether the topology-first route
   (LP-ADM-2-TOPOLOGY-FIRST) applies to these rows.
7. `RESULT.json` at the worktree root.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS
the queue shim). Do not invoke cargo by absolute path. H-3: float
comparisons in tests take a same-line `// H-3` opt-out. Do not edit
`vendor/truck/**` or `corpus/ttc/**` (door probes run the door
unmodified).
