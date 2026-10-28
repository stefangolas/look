# Trace topology build spec — certified subdivision boundaries from certified intersection curves

*Amended 2026-10-27 by `docs/CSG_REALIZATION_BUILD_SPEC.md` §16 (Graded
realization, owner decision): this spec no longer gates construction; it
raises certified coverage. Doctrine 1 below is amended accordingly.*

*Drafted 2026-10-22 at HEAD `a9a54d70`. Status: **PROPOSED**. Governing
theory: `docs/TRACE_TOPOLOGY_THEORY.md` (adjudicated 2026-10-21, five
amendments binding). Companion inventory:
`docs/KERNEL_PARSIMONY_BUILD_SPEC.md` (the machinery audit source). This
spec supersedes no other; it sequences and gates the work the root-cause
report and two external reviews scoped (loop/STATE.md 2026-10-21/22).*

---

## 1. Purpose and the one-sentence version

The production rows' covers are complete except for faces cut by certified
intersection curves (`trace-crossed`: mono ~176, engine_cover sheets,
hypercar 1,430). The theory doc specifies how certified curves become
certified subdivision boundaries. This spec turns that theory into
gated, packet-sized tranches whose order is decided by measurements
already running — and which stays correct **regardless of which outcome
the measurements produce**.

**One sentence:** build the missing certificate families (boundary
incidence, separation/join, arrangement, completeness, checker) as
assembly over the proven substrate, in an order chosen by the census, with
every soundness escape routed to typed refusals.

## 2. Terms (self-contained; full glossary in the theory doc and the findings report)

| Term | Meaning |
|---|---|
| Trace | the image of the 3D intersection curve in a face's parameter domain; the cut line |
| Chart | a certified box in the 4D pair-parameter space with an existence-uniqueness witness (landed: R2 pair outcomes) |
| Tube | a certified spatial neighborhood of a trace curve segment (landed, oracle-side: atlas trace_tube/trace_march) |
| Simple-arc face | a face crossed by exactly one certified segment with both endpoints on the face boundary |
| Sub-cell | a region of a crossed face bounded by authored boundary pieces + trace segments; the thing R3 needs instead of the whole face |
| Separator | a continuous function strictly between two trace graphs over an interval — the distinctness certificate |
| Typed-U | a typed unresolved region: honest refusal with certified enclosure; never an approximation |
| E-classes | the parsimony spec's correctness-preservation doctrine (E0 move / E1 exact / E2 on-domain / E3 sound-equivalent / E4 different), binding here by reference |

## 3. Doctrine (inherited, restated for this spec)

1. **Every stage produces a certificate, a grade, or a typed refusal.**
   *(Amended 2026-10-27, CSG spec §16.)* No approximate acceptance
   *labelled as certified*, no polyline dressed as a certified curve.
   Where a certificate does not finish, the decision is graded
   `Snapped { eta }` (TAN-SNAP-001, `eta <= tau_in`, joint clusters only)
   or `FloatDecided`, and construction proceeds. This spec's work moves
   decisions up the grades; it no longer gates the realize path.
   *(Original text: "Every stage produces a certificate or a typed
   refusal. No approximate acceptance, no tolerance snapping, no polyline
   dressed as a curve.")*
2. **Complete is a conclusion, not a flag.** The landed
   `excluded.is_empty()` tier is superseded by certificate-backed
   completeness (Stage A1) — the current flag remains the operating
   verdict until A1 lands, and is labeled as such in every census.
3. **The checker is the authority.** A certificate that only the producer
   can re-derive is not landed. Gate-1 (TT-2) verifies every family this
   spec introduces, from data alone.
4. **Behavior changes follow the E-class doctrine** (parsimony §2): any
   change to accepted outputs is E3 and needs a differential run + owner
   approval; substrate work is E0/E1/E2.
5. **Soundness gaps halt the line.** If any instrument (RZ-60 fixtures,
   the checker, an audit) shows an expected-refusal accepted or a
   certificate verified that is false, work on this spec stops until the
   gap is closed. This overrides every schedule in §7.

## 4. Baselines (what "nothing broke" means)

Parsimony §3 applies (battery, GPU smoke, STEP corpus, oracle
self-tests), plus:

6. The census determinism bar (G11) on all four production rows.
7. The adversarial fixture suite (RZ-60): every expected-refusal fixture
   still refuses with the same kind and predicate; every
   expected-acceptance fixture still certifies.
8. The fixture-probe baselines (scratch/bd_*_probe.py results, STATE
   2026-10-22): mono_skin/mono_cavity construct with identical witnesses
   and V6 brackets; the typed refusals of skin−cavity, engine_cover_sheets
   (trace-crossed) and engine_cover_core (coincident) are byte-stable.

## 5. Machinery inventory (audit result — build ON these, never beside them)

| Need | Landed substrate | Location |
|---|---|---|
| Interval arithmetic (directed rounding) | inari integration | truck-evidence |
| Bernstein basis: eval, derivatives, span restriction, range hull | landed | carrier_bspline + utilities |
| Krawczyk operator (generic, directed rounding, bisection stack + budget) | landed | truck-evidence/src/num/krawczyk.rs:86 |
| Certified box subdivision at production scale | landed | membership/atlas programs |
| Contact charts (4D boxes + uniqueness witnesses) | landed | R2 pair outcomes |
| Per-side parameter traces | landed | SEAM-1 adapters (assemble.rs) |
| Cell records with Trace-segment slots + gluing checker | landed (unpopulated) | RZ-43 types, checks.rs |
| Certified tubes around trace curves | landed (oracle-side) | atlas trace_tube/trace_march |
| Planar arrangement engines (three, incl. half-edges + winding + Euler check) | landed | truck-geometry/arrange.rs; formal/planar_slice.rs; atlas/arrangement.rs:440 |
| Root isolation, two arithmetics | landed | num/roots.rs (inari); atlas/flux.rs (exact rational) |
| Predicate-verdict + authority types | landed | kernel/evidence.rs ClaimVerdict; formal/evidence.rs |
| Isotopy certification | landed | truck-evidence/src/fid/ (8.7k) |
| Root-cause/instrument patterns | landed | the census driver, fixture probes |

Reservoir: ~29k unreachable-but-planned lines in truck-certified with
recorded plan dispositions (parsimony §4.8–4.9) — consulted before any new
module is authored; never silently duplicated (gate Z2).

## 6. Governance gates (clear BEFORE the gated tranche; all cheap)

| Gate | Content | Blocks |
|---|---|---|
| **GO-1 (owner, O3)** | Oracle-independence ruling: may production adopt oracle-side machinery (atlas arrangement/tubes) once verified, or must it be re-implemented production-side? | TT-4 |
| **GO-2 (PZ-73)** | Atlas interval NaN semantics fixed (soundness fix, E2 domain-verified) before any atlas numeric helper enters a certificate | TT-3, TT-4 |
| **GO-3 (TQ15)** | Contraction-form survey across all 11 Krawczyk sites (matrix, not Hadamard) before any site's output feeds a new certificate | TT-5 |
| **GO-4 (TQ8)** | The tube-separation check added to any polyline-as-exact arrangement path the program relies on | TT-4 |
| **GO-5 (interval unification, TQ3 scoped)** | The certificate families declare ONE arithmetic (inari or certified-RN+ulp) and the theory's soundness argument is stated in that semantics; width-consuming control-flow sites enumerated | TT-5 |

## 7. Tranches and packets (prefix `TT-`)

### TT-0 — Formalization notes (external theory agent; parallel, before their consumers)

- **F1 Separator schema** (PS-2): the concrete constructible family for
  the separating graph (piecewise-affine over a certified refinement;
  per-piece sign certificates); soundness paragraph; checker fields.
- **F2 TraceFold certificate** (theory §8, Amendment 3): the projection-
  fold instantiation — isolate the fold point, certify the fold type and
  the two-branch local structure, via the §7 Morse machinery.
- **F3 Multi-pair composition lemma**: per-pair completeness + conservative
  broadphase ⇒ per-face trace completeness over the union of pairs; the
  named justification the TT-2 checker's coverage audit cites.

Each is a half-page proposition; none is open research. F1 gates TT-3's
checker fields; F2 gates the fold vertex class; F3 gates TT-2's coverage
audit.

### TT-1 — Boundary incidence + pairing (PS-1, PS-6; unconditional)

The 1D restricted-system isolation certificate (edge, isolated root,
continuation chain) over the landed root isolators; the two-sided pairing
record over landed charts and jets. Usable by every later tranche;
independent of the census outcome. Real-fixture test: the recorded mono
pair's certified-trace endpoints classify (edge, side) with interval
coordinates.

### TT-2 — Gate-1 checker skeleton (unconditional, grows per family)

Verifies from data alone: partition coverage; per-leaf exclusion
inequalities; graph inclusions/contractions; composition agreements;
incidence and cyclic orders. Grows one module per certificate family as
this spec lands them. Must reject deliberately corrupted witnesses
(negative tests are part of the suite — a checker that has never failed is
untrusted, ORCHESTRATOR rule).

### TT-3 — Separation and join certificates (PS-2; gated on GO-2, F1)

The separator search over certified tubes; join via Compose on overlaps;
the distinctness certificate family from F1. Test: on the real mono pair,
every adjacent segment pair in the census is certified distinct or joined.

### TT-4 — The certified face arrangement (PS-3; gated on GO-1, GO-2, GO-4)

Predicate-layer swap over an existing arrangement engine (the
oracle/government decision picks which): certified tubes in, cells +
DCEL + Euler check out; per-cell regularity certificates per theory §12
(immersion via the normal-cone bound; injectivity via the convex-region
criterion per span, sub-cells kept within spans); TraceFold vertices per
F2. Test: the mono pair's crossed faces subdivide into certified cells
whose boundary cycles close and whose union recovers the face.

### TT-5 — Stage A1 completeness (PS-4; gated on GO-3, GO-5)

The 4D partition driver over pair domains: Bernstein-hull and Krawczyk
exclusion leaves, exhaustive graph-atlas leaves, typed-U leaves with
certified enclosures; the completeness certificate (theory §5 identity);
the census verdict upgraded from the tier flag to the certificate (the
§3.2 doctrine). This tranche ABSORBS the census's own upgrade: the
distinct-causes extension and ρ_f reporting ride its instrument.

### TT-6 — Sub-cell certification wiring into R3 (the vertical slice; gated on TT-1 + TT-3 + TT-4 subset)

Populate the landed cell records' Trace slots on the real pair; R3 accepts
certified sub-cells; the checker verifies the sub-cell boundary cycles.
**Restricted first theorem** (the review's step 5): one certified embedded
transverse arc, two boundary endpoints, two certified fragments. Acceptance
per the review: both fragments exist; their union recovers the face;
relative interiors disjoint; the shared boundary is exactly the certified
trace; the reconstructed Boolean boundary is correct.

### TT-7 — Exceptional topology (PS-7; DEFERRED — owner gate)

Tangency (Morse/Hessian certificates), coincident regions (certified
reparameterization), isolated zeros. The typed-U fallback keeps every
non-transversal case honestly refusing; this tranche expands COVERAGE and
is scheduled only by explicit owner decision after TT-6.

### TT-8 — Multi-body composition (SolidSet; separate spec, cross-referenced)

Per-solid certificates + separation/noninterference evidence + assembly
representation. Design class (main session); not part of this spec's
packet list; the output-representation contract per external review #2.

## 8. The outcome-conditional dispatch matrix (branch-complete)

The running census (RZ-56) reads: simple-arc fraction, endpoint evidence
classes (certifiable vs undecidable), unresolved-pair share, per-row
histograms. The matrix covers every branch; no branch requires new theory
(§ theory coverage) and none is unscheduled:

| Census read | First tranche | Then | Explicitly deferred |
|---|---|---|---|
| simple-arc ≈ 1.0 on mono (endpoints certifiable) | TT-1 → TT-3 → TT-4 (subset) → TT-6 | mono reaches R3+; new R4–R9 gaps surface and route to their owners | hypercar tail |
| simple arcs high, real tail | TT-1 → TT-3 → TT-4 full | TT-6 on simple faces; tail via the full arrangement | — |
| fragmented (multi-segment dominant) | TT-1 → TT-3 → TT-4 full | TT-6 last; hypercar re-scoped to general-case driver | — |
| endpoints largely undecidable | TT-5 FIRST (A1 machinery; census upgrade included) | then the matrix re-runs with the completed instrument | subdivision work until A1 |
| unresolved pairs dominate | tracer certification/budget packet (pre-registered separately) | re-census; then this matrix | — |
| visibility gap / instrument nondeterminism | harness fix, re-run | — | — |

Any census read outside this table halts the trace line for re-diagnosis
(packets-are-experiments stopping rule) — the table is the
pre-registration.

## 9. Acceptance envelope (release targets, per external review #2)

- **This spec targets the internal experimental release and the path to the
  restricted certified spline-Boolean release.** The general-purpose kernel
  target is explicitly out of scope.
- A row "constructs" only at the assembly-map's level 5 with the checker
  verifying the certificate chain (theory §18's final correctness
  contract).
- Incomplete cases refuse with typed-U + certified enclosure — refusal is
  a valid release outcome for every case outside the accepted envelope.

## 10. Owner decisions requested

- **OD-1 (GO-1/O3):** oracle-independence ruling for the atlas
  arrangement/tube machinery.
- **OD-2:** commission TT-0's three formalization notes (external agent;
  recommended first).
- **OD-3:** confirm the restricted-release target (§9).
- **OD-4:** whether TT-7 (exceptional topology) is commissioned after TT-6
  or deferred indefinitely.
- **OD-5:** the tracer-budget packet if the census's unresolved share
  dominates (pre-registration of that packet follows the read).

## 11. Risks and pre-registered halts

| Risk | Detection | Halt action |
|---|---|---|
| Soundness gap (accepted refusal / false certificate) | RZ-60, TT-2 negative tests, any audit | line halts (§3.5); gap closed before any further tranche |
| Transversality fails widely | typed-U share explodes in TT-5's partition | absorb per theory §7; if the absorbed share blocks construction, owner re-plans |
| Substrate trust breaks (a landed primitive is unsound) | GO-2/GO-3 surveys, differential runs | the primitive is fixed under its E-class before anything builds on it |
| Theory audit (Gate 4) finds an unproved hypothesis | external re-audit against the review's six-property list | the proof is written before the implementation that assumes it |
| Hidden wiring regressions (parsimony §12.3 solver slots) | PZ-60's registration test | fails the battery; no tranche lands |

## 12. What this spec deliberately does NOT do

- No carrier-vocabulary extension before RZ-58's Gate-2 experiment
  classifies the NonCanonicalCarrier failure (separate line).
- No fixture re-record for the engine_cover_core COINCIDENT class before
  RZ-59's diagnosis (separate line).
- No enrollment of new corpus rows (owner-sequenced).
- No deletion of the current tier flag before TT-5's certificate replaces
  it (the flag stays the honest operating verdict, labeled as such).
