# WORK PACKET LP-ADM-RI1C-BOUNDARY-OPERATORS — RI1 stage 3: certified root isolation, crossing enclosures, ambiguity cells, rational arcs

Implements the third stage of `docs/RI1_CERTIFIED_FLUX_SPEC.md` (Rev. 2,
committed): certified univariate root isolation with simple/cluster outcomes
(§4.2), crossing endpoint enclosures (§4.3), ambiguity cells and the E_tan
term (§4.4, Lemma 4.2), composite Gauss-Legendre integration of rational arcs
with interval Taylor jets (§5.3), and partition composition (§16). This
completes the RI1 operator on fully general admitted faces. The leaf remains
additive and inert.

Scope guard: ~550-800 production LOC.

```yaml
id:          LP-ADM-RI1C-BOUNDARY-OPERATORS
contract:    [LP-ADM-RI1C-BOUNDARY-OPERATORS]
class:       design
crates:      [truck123d]
needs:       [LP-ADM-RI1B-RECIPROCAL-GREEN-ENCLOSURE]
depends_on:  [LP-ADM-RI1B-RECIPROCAL-GREEN-ENCLOSURE]
write_allow:
  - truck123d/src/atlas/flux.rs
  - truck123d/tests/lpadm_ri1c_boundary.rs
read_allow:
  - docs/RI1_CERTIFIED_FLUX_SPEC.md
tests_required: [truck123d/tests/lpadm_ri1c_boundary.rs]
anchors:
  - {id: A1, min: 3, cmd: "grep -cE 'krawczyk' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'pub fn stitch' truck123d/src/atlas/arrangement.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'pub fn from_code' vendor/truck/truck-certified/src/megaport.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

## Pre-made judgements (spec section -> implementation)

1. **Root isolation (spec §4.2)**: for each arc and each grid line of the
   leaf arrangement, isolate roots of the defining univariate polynomial
   (u(t) − u₀, or U(t) − u₀ H(t) for rational arcs) into disjoint certified
   intervals, each SIMPLE (exactly one simple root) or an UNRESOLVED CLUSTER
   (contains every root in I, multiplicity unresolved). Coincident arcs are
   detected exactly (identically-zero defining polynomial) and handled
   canonically per (§4.2): vertical coincident arcs contribute to the one
   adjacent box on the R̂ side per orientation; horizontal ones contribute
   zero (dv = 0). Isolation may reuse the retained machinery's univariate
   isolators where consumable; the Krawczyk machinery of characteristic.rs is
   the multivariate precedent, not the tool here.
2. **Endpoint enclosures (spec §4.3)**: dyadic representative t̃ ∈ I; the
   contour correction [t̃ − t⁺, t̃ − t⁻] · F_I (4.4) and the box-edge
   antiderivative correction (4.5); both intervals live inside J_contour and
   shrink with isolation precision.
3. **Ambiguity cells (spec §4.4)**: the canonical cluster decision (treat as
   non-crossing; assign by the side containing γ(midpoint(I))); Z = the
   axis-aligned box enclosing γ(I); E_tan per (4.7) with hulls on
   Z ∩ [0,1]²; Lemma 4.2's confinement is the soundness spine — every box
   loop stays CLOSED.
4. **Rational arcs (spec §5.3)**: composite Gauss-Legendre, fixed packet
   order q_r = 2 (C₂ = 1/4320, remainder h⁵ M₄/4320); per-span bounds
   M_{2q,I} via directed-rounded interval Taylor-jet composition; span count
   per (5.5); arcs whose interval H enclosure touches zero are subdivided
   first; `DerivativeJetUncertified` at the span ceiling; A3's h_γ checked at
   admission with `RationalArcDenominatorUncertified` on failure. NO
   sample-based error estimates (Gauss-Kronrod/Richardson are inadmissible).
5. **Partition composition (spec §16)**: outsum over subfaces with the
   outward-rounded Minkowski sum; Theorem RI1-ADD.
6. **Staged refinement (spec §11)**: stages 3-4 land here — span subdivision
   to E_quad ≤ β/8, then precision steps p₀, 2p₀, 4p₀, ... to E_tan ≤ β/8 and
   W_contour ≤ β/4, then the computed-width certification test (9.1).
7. **H-1 policy**: no unwrap/expect/panic; typed refusals only.

## Done-when

1. `cargo fmt --all -- --check` exit 0; `cargo check -p truck123d --locked
   --all-targets` green with RUST_MIN_STACK=134217728 and -j 1.
2. New suite green on BOTH profiles. Coverage (spec §18-19):
   (a) **AT-5 irrational crossings** — F9 on R = {0 ≤ v ≤ u²}: crossings at
   u = √v₀; the 1-D reference value is contained and wid Φ ≤ η;
   (b) **AT-6 tangency** — F9 on R = {1/2 + (u−1/3)² ≤ v ≤ 1}: an unresolved
   cluster is produced at the non-dyadic tangency u = 1/3, E_tan strictly
   decreases across precision steps, reference value contained;
   (c) **AT-9 partition composition** — a known face split into
   zero-overlap subfaces; outsum contains the analytic whole-face value;
   (d) rational-arc fixture — a rational trim arc (U/H, V/H) with certified
   H ≥ h_γ integrates within budget; an arc with an uncertified denominator
   refuses `RationalArcDenominatorUncertified`;
   (e) **AT-8 determinism** — bit-identical endpoints and refusal metadata;
   (f) E_tan → 0 with precision on the AT-6 fixture (the Lemma 4.2
   contraction, measured).
3. Existing suites green unmodified (the full atlas battery, same list as
   RI1-A's done-when 3).
4. clippy: only the 5 recorded pre-existing bd_bridge warnings; clean on the
   diff.
5. RESULT.json at the worktree root AFTER the code commit.

## Stop conditions

- `anchor_mismatch`: any measured anchor below its min — STOP, record counts.
- `derivation_stop`: if simple-vs-cluster certification cannot be discharged
  by the available isolator machinery without a silent multiplicity guess,
  STOP with the derivation — a guessed multiplicity is a soundness break,
  never a workaround.
- `scope_guard`: >800 production LOC — STOP and record.
- `existing_suite_regression`: any listed suite failing — STOP.
