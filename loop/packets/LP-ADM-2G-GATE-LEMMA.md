# WORK PACKET LP-ADM-2G-GATE-LEMMA — the extremal-witness survival theorem replaces the ExtremesSurvive bbox gate (Boolean difference)

OWNER-AUTHORED THEORY (normative, 2026-09-17). The packet implements it
verbatim; deviations are RESULT findings, never silent edits.

## 0. The audit (measured at HEAD, orchestrator)

- `BooleanVolumeCertificate.bbox_lo/hi` is **documented as a certified
  enclosure** ("the certified `bbox(A)` enclosure the gate preserves",
  bd_bridge.rs:14400-14405), and the volume bracket itself **never
  consumes it** — the bracket is `diff = V(A) − V(A∩B)` in divergence
  form (bd_bridge.rs:15288-15291). Soundness therefore requires
  enclosure semantics only: `bbox_lo/hi` must contain the true
  `bbox(A\B)`; tightness is a *facts-quality* obligation (Amendment 1
  demanded the exact answer `bbox(A\B) = bbox(A)`, and the
  recorded-reference facts band effectively requires tightness on rows
  whose references bind bbox).
- The gate is the FIRST thing the difference solver does after patch
  parse (bd_bridge.rs:15231-15235), BEFORE the contact cover — a genuine
  lemma failure is fatal and nothing downstream runs.
- `enforce_bbox_certificate` (default true) stays; the replacement is
  the gate's implementation, never its bypass.
- Control hulls only give `h_A(d) ≤ h_H(A)(d)`; the landed gate treated
  hull-face equality as the certificate — sound only when equality is
  separately established, and far too strong for the corpus lofts: `B`
  may attain the same coordinate somewhere while being spatially
  disjoint from the actual arg-extreme locus of `A`.

```yaml
id:          LP-ADM-2G-GATE-LEMMA
contract:    [LP-ADM-2G-GATE-LEMMA]
class:       design
crates:      [truck123d]
depends_on:  [LP-ADM-2A-SSI-REGIME-CENSUS]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/gate_lemma.rs
read_allow:
  - docs/LP_ADM_1A_TOPOLOGY_ADDENDUM.md
  - loop/results/LP-ADM-2A-SSI-REGIME-CENSUS.json
tests_required: [truck123d/tests/gate_lemma.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE '\\bfn extremes_survive_with_hull\\b' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 8, cmd: "grep -cE 'ExtremeSlabContaminated' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 5, cmd: "grep -cE 'enforce_bbox_certificate' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE '\\bfn classify_point\\b' truck123d/src/bd_bridge.rs"}
budget:      {turns: 50, ctx_tokens: 150000}
```

Anchors measured 2026-09-17 at HEAD (A1=1, A2=12, A3=6, A4=1).
Re-measure at dispatch.

## 1. The formal theory (owner-authored, normative)

For compact solids `A, B ⊂ R³` and direction `d ∈ {±ex, ±ey, ±ez}`:

    h_A(d) = max_{a∈A} d·a                (the true geometric support value)
    F_A(d) = {a∈A : d·a = h_A(d)}         (the true arg-extreme set)

**Core lemma (survival).** If there exists `p ∈ F_A(d)` with `p ∉ B`,
then `h_{A\B}(d) = h_A(d)`.

*Proof.* `h_{A\B}(d) ≤ h_A(d)` since `A\B ⊆ A`. Conversely `p ∈ A\B`
(by `p ∈ A`, `p ∉ B`) with `d·p = h_A(d)`, so `h_{A\B}(d) ≥ h_A(d)`. □

**The strengthening this lemma buys:** it is sufficient to certify ONE
surviving true arg-extreme witness. Proving the whole extremal set
`F_A(d)` disjoint from `B` — what the projection test implicitly
attempted — is strictly stronger than necessary.

**The enclosure/tight distinction (the audit's content).** A Bernstein
control hull only gives `h_A(d) ≤ h_{H(A)}(d)`; equality holds only when
a surface point attains the hull face. The certificate's bbox is an
enclosure by type; a face value `v` is a valid enclosure face iff
`v ≥ h_{A\B}(d)` (for a max face). A face is **SURVIVED-TIGHT** when
`v = h_{A\B}(d)` is certified via the lemma (witness + maximality); it
is **SURVIVED-ENCLOSURE** when only `v ≥ h_{A\B}(d)` is known. The
gate's per-face outcome records which level was certified. Amendment 1's
tight answer is recovered exactly when every face is SURVIVED-TIGHT.

## 2. Pre-made judgements (do not relitigate; deviations go in RESULT notes)

1. **Staged certified fast path, in order.**
   (a) **Stage 0 — the O(1) global hull/projection test is RETAINED**
   verbatim as the cheapest sufficient certificate: a pair it decides
   takes the identical code path with bit-identical facts (regression
   pin). The MEM-1 refined-hull retry (2A) is retained as stage 0b.
   (b) **Stage 1 — localization.** For direction `d`: compute each
   patch's certified upper support bound `upper(P,d)` (interval
   evaluation of `d·P` over the patch — the landed interval machinery;
   the control hull's own extreme is its coarse form). Compute `L` = the
   best certified *attained* lower bound (evaluated surface points:
   Bernstein domain corners are surface points, so their `d·p` values
   are attained; refine by evaluating candidate patches). Reject patch
   `P` as an arg-extreme candidate when `upper(P,d) < L` — sound because
   `upper(P,d) < L ≤ h_A(d)` proves `P` cannot contain the arg-extreme.
   Iterate: each new witness raises `L` and shrinks the candidate set.
   (c) **Stage 2 — witness certification.** On the candidate set, certify
   `p ∈ F_A(d)` with `p ∉ B`: maximality of `p` is certified when every
   OTHER candidate patch's `upper(P,d) ≤ d·p` (outward-rounded one-sided
   comparison); `p` is an exact surface point (an evaluated Bernstein
   point at fixed parameters); `p ∉ B` is certified by the landed MEM-1
   point classification (its typed `Indeterminate` is NOT a witness —
   try the next candidate). As soon as one witness is certified, the
   directional extreme is **SURVIVED-TIGHT** with face value
   `next_up(d·p)` (enclosure-safe rounding of the attained value).
   (d) **Stage 3 — slab-aware decomposition for positive-dimensional
   extremal loci.** When a candidate patch's extremal locus is
   positive-dimensional (an entire face at the extreme), subdivide the
   patch (de Casteljau, the landed machinery) and apply stages 1-2 per
   child; a child whose upper bound drops below the face value leaves
   the candidate set, a child retaining it contributes witness density.
   Depth-capped; exhaustion hands the FACE to stage 4.
   (e) **Stage 4 — refusal, only genuinely.** A direction whose survival
   cannot be certified within the machinery and budget above refuses
   `ExtremeSlabContaminated` — the vocabulary, marshal site, and payload
   are unchanged. No widening, no proximity inference, no tolerance.
2. **Enclosure fallback is per-face and recorded.** A face the witness
   path cannot certify TIGHT but whose enclosure is available (the hull
   face) is reported SURVIVED-ENCLOSURE with the hull face value and the
   per-face level recorded in the gate outcome (extend
   `BboxGateOutcome`); the packet states per row which faces were tight.
   The amendment-1 tight contract is met on rows where all six faces
   certify tight; a mixed outcome is an honest facts record, and its
   facts-parity consequence is a RESULT finding, never a silent loosening.
3. **Bit-identity for currently-decided pairs.** Cockpit, floor,
   diffuser, and every constructing row take the identical path with
   bit-identical facts (stage 0 unchanged; the new machinery engages
   only where the gate today refuses `ExtremeSlabContaminated`).
4. **No bypass.** `enforce_bbox_certificate` keeps its meaning and its
   default; disabling it (the FHC-B prism path and the two tests) is
   untouched.
5. **No new SSI/optimization theory beyond the lemma.** The certified
   global-optimization fallback (certifying `h_A(d)` to closed precision,
   Krawczyk-style) is OUT of scope: the lemma is precisely the device
   that avoids needing it. If the witness path cannot close a face, the
   honest answer is stage 4's refusal or stage-fallback enclosure —
   never an uncertified "tight" claim.
6. **Cost is instrumented.** The gate reports per-direction: candidate
   count, localization passes, witness attempts, and wall — distinguish-
   able in the census instrumentation. The O(1) path's cost is unchanged.

## 3. Done-when

1. `cargo check -p truck123d --tests --locked` green; fmt clean; the new
   suite green on dev, `--profile quick`, AND `--release` (the LOFT-1
   lesson; record all three).
2. `truck123d/tests/gate_lemma.rs` green (NEW FILE: no `unwrap`/`expect`
   in helpers without a same-line justification):
   (a) the 2A synthetic slab pair still takes stage 0 bit-identically
   (regression pin);
   (b) a pair that refuses `ExtremeSlabContaminated` today, whose true
   arg-extreme locus is certifiably outside `B`, gets SURVIVED-TIGHT on
   the contaminated faces and its facts bbox matches an independent
   derivation;
   (c) the soundness negative: a pair whose arg-extreme locus IS inside
   `B` does NOT get a survival certificate — its face reflects the
   consumption (or refuses), never a false tight face;
   (d) a positive-dimensional extremal locus (a whole face at the
   extreme) resolves through stage 3;
   (e) an exhausted-candidate case refuses `ExtremeSlabContaminated`
   with the vocabulary unchanged;
   (f) determinism: identical results across repeated runs and profiles.
3. Existing suites green unmodified (`facts_cache`, `cert_cost_scale`,
   `membership_subdivision`, `loft_multistation`).
4. **Door probe re-run** (fresh python per row, serial, 120 s cap,
   staged release pyd), recorded in RESULT: `f1/monocoque` and
   `f1/engine_cover` must get PAST the gate — CONSTRUCT, or a typed
   refusal from a LATER stage with the stage named by the 1B vocabulary;
   the `ExtremeSlabContaminated` refusal must be GONE for both.
   `f1/cockpit`, `f1/floor`, `f1/diffuser` unregressed (bit-identical
   facts where constructing). `f1/suspension_front` recorded (same-gate
   sentinel). Neither row may burn >120 s.
5. `RESULT.json` at the worktree root, including the per-row per-face
   level table (tight/enclosure/refused per direction). **COMMIT the
   work BEFORE writing RESULT.json.**

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the
queue shim). Do not invoke cargo by absolute path. H-3: float comparisons
in tests take a same-line `// H-3` opt-out. Do not edit `vendor/truck/**`
or `corpus/ttc/**`. Door runs are serial, never concurrent. Threading
respects the kernel's determinism discipline.
