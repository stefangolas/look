# Contact-Atlas Build Spec (admission layer, structural program)

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

**Status:** proposed program, written 2026-09-25. Root theory: the
owner-authored *Certified Contact-Atlas Admission Solver*, archived verbatim
at [`CONTACT_ATLAS_ADMISSION_THEORY.md`](CONTACT_ATLAS_ADMISSION_THEORY.md)
before any dispatch. Measured context: the admission funnel 190.3 s (gate
74.8, witness residue 93-121, cover 21.1) and the integration completion
extrapolated at W ≈ 1.12e8 box evaluations ≈ 256 s at the measured 2.29 µs/op.

**Relation to [`WITNESS_REDUCTION_BUILD_SPEC.md`](WITNESS_REDUCTION_BUILD_SPEC.md):**
this program **absorbs** its W3-W5 (component witnessing, crossing
propagation, labeled union-find) in the cleaner parameter-space form of
theory Parts VIII-IX, **keeps** its W1 (parse-once, in flight as the amended
TOPO-INTEGRATION-COST) and W2 (projected hulls — the same machinery as
atlas Part I), and adds the structural program: the persistent candidate
frontier (Part II), the parametric graph certificate (Part V), and the exact
flux reduction (Parts X-XIII). Waves below are A-numbered to avoid colliding
with the W-numbering.

House rules apply unchanged: packet loop only; anchors re-derived by
command; H-1/H-3; cargoq; ASCII; the cost-model law; one-verify amendment;
the `_us` timer-key convention; quiet-host measurement discipline (the
seed-timer contamination check is mandatory before any wall number is
trusted).

## 1. Orchestrator verification notes (read before dispatching anything)

The theory was verified theorem-by-theorem on 2026-09-25. All 23 theorems
are sound as stated. Four implementation caveats are binding:

1. **T8's preconditioner is joint-box uniform.** C must be certified over
   Y x T, not per-tau; the inclusion may fail where per-tau inclusions
   would succeed. Practical consequence: RegularArc segments are narrow in
   tau; Theorem 17's continuation stitches them. Budget for narrower boxes
   than the 4x4 gate Krawczyk accepts.
2. **T14's region boundary is an arrangement obligation.** The contact
   arcs must be certified as region boundaries of D_p \ Gamma_p. The landed
   arrangement machinery (ProjectedTrace/ChartProjection/ArrVertex/ArrEdge/
   ArrFace/EulerCheck, atlas/arrangement.rs) is the substrate; its face
   structure must be certified before Cor 13.1's propagation fires.
3. **Exceptional sets route to fallback (T19), never to a guess.** The
   measured monocoque regime is fully transversal (every tangency counter
   zero at every census), so the fast path covers the actual row; the
   fallback is the landed admission path unchanged.
4. **Cor 18.1's anisotropic tubes need only a split-policy change:** the
   binary cell split already produces thin rectangles; split transverse to
   the arc. No rotated-box interval machinery is required.

Governance: **no new refusal arms are required** — Theorem 19's composition
routes unresolved sets to the landed solver unchanged. The RegularArc leaf
verdict extends the gate's vocabulary (Trace -> Trace+ArcCertificate) and
must be recorded in `docs/CERTIFICATE_MAPPING.md` as an additive certificate
kind (A0 below). The flux identity (T14) is booked as a theory addendum to
`docs/RECURSIVE_TOPOLOGY_SPEC.md`'s admission section.

## 2. Substrate audit (theory part -> landed machinery -> disposition)

| Theory part | Landed substrate | Disposition |
|---|---|---|
| I (hierarchical exclusion) | `atlas/bvh.rs` (CT-200): outward-rounded hulls, deterministic median build, one-sided gap contract | **Reused unchanged** — this is the BVH's own theorem |
| II (persistent frontier) | `cover_boxes`/`is_clear`/`q_has_contact` (bd_bridge.rs:15444-15505) — currently re-scans all m patches per cell with **no** persistent candidate set | **The fix target**: C(U) per Theorem 3 is the new persistent structure; A1 |
| III (hull convergence) | the dyadic split machinery on `ParamCell` | **Reused**; termination justification, no code |
| IV (minor regularity) | `gate_minors`/`gate_t1`/`gate_tag`/`tau_star_interval` (characteristic.rs:4544-4620) | **Already landed verbatim** — Theorem 7 is the gate's T1 test |
| V (graph boxes) | `certify_square4`/`krawczyk4`/`krawczyk_certifies`, pair `residual_interval`/`jacobian` evaluators, `CriticalSeed {point, domain, direction, route}` | **Extended**: the 3x3 parametric form (x=(u,v,s), tau=t) with a tau-uniform C; A3. The landed 4x4 fold Krawczyk (T3 leaf) is the precedent |
| VI (atlas completeness) | the recursive gate's leaf structure (Empty/Trace/Residual); `arrangement.rs` (Arrangement/ArrVertex/ArrEdge/ArrFace/EulerCheck) | **Reused + extended**: RegularArc as an upgraded Trace certificate; the projected arrangement of arcs consumes the landed arrangement machinery; A3/A4 |
| VII-VIII (preimage + region constancy) | the cover + clear-cell census; the witness-reduction program's G_adj/G_aug union-find | **Absorbs witness-reduction W3-W5**; the parameter-space form is the theory of record; A2 |
| IX (orientation propagation) | the gate's certified crossings (seeds + minor signs); the witness-reduction crossing machinery | **Same substrate**; the parameter-space form replaces the image-space path construction — the corridor instrument of the witness-reduction spec is RETIRED (Theorem 13 signs from the landed minor machinery instead) |
| X-XI (exact flux reduction + Bernstein primitive) | `flux_rational.rs`: exact Rat arithmetic, `bernstein_from_monomial`, the constant-weight exact stage, `density_interval` (:15230) | **Reused arithmetic; new composition**: the antiderivative recurrence (15.2) is a cumulative sum over landed Bernstein ops; A4 |
| XII (arc integration) | the graph boxes (A3) | **New**: validated Taylor quadrature of (16.1) — the interval inverse in D_xF^{-1} follows the landed Krawczyk preconditioner pattern (midpoint C with interval remainder) | 
| XIII (tube fallback) | `contact_bracket`/`density_interval`; the binary split | **Reused + split-policy change** (transverse-first splitting); the incremental fallback so A4 ships before A3 matures |
| XIV (composition) | `integrate_patches_global` — the funnel driver | **The integration seam**; the atlas is a pre-pass, unresolved sets delegate unchanged |

## 3. Waves

**A0 — governance + contracts (no kernel code).** CERTIFICATE_MAPPING:
RegularArc as an additive Trace-certificate kind. RECURSIVE_TOPOLOGY_SPEC:
the T14 flux-identity addendum. The exceptional-routing contract (T19)
written into the admission section. The B-rep adjacency decision inherited
from the witness-reduction spec's W0.

**A1 — the persistent candidate frontier (Parts II-III).** Replace
`is_clear`'s per-cell linear scan with Theorem 3's inherited candidate set:
C(root) = all opposing restrictions (or the hierarchy's root candidates);
each split filters by Sep; Cor 3.1's permanence makes exclusions free
forever. Dual-tree with the opposing hierarchy (Theorem 4). Counters:
`frontier_candidate_avg`, `frontier_nodes_visited`, `rescans_eliminated`.
Cost model: cover + integration work falls from Theta(N_U * m) to
Theta(|F|) (T20); falsifying counter: `frontier_nodes_visited` vs the
measured 9.2M + 112M baselines. Expected effect on the 1.12e8: the rescan
component disappears; the remainder is genuine contact-refinement work.

**A2 — region witnessing, parameter-space form (Parts VII-IX).** Clear-cell
coalescence via connected components of the certified clear union
(Theorem 12 — the implementable form of Cor 11.1); one witness per
component; orientation propagation across regular contact arcs from the
gate's minor signs (Theorem 13, Cor 13.1). Absorbs witness-reduction W3-W5;
the corridor instrument is retired. Counters: `witness_calls_total`,
`regions`, `propagated_labels`.

**A3 — the parametric graph certificate + projected arc arrangement
(Parts V-VI).** RegularArc leaf boxes: the 3x3 Krawczyk graph form with
tau-uniform C (T8), continuation per T17, the projected arrangement of arcs
through the landed arrangement machinery with certified face structure.
This upgrades the gate's Trace leaves where the graph form closes; leaves
where it does not keep the landed verdicts (T19). Counters:
`arc_boxes`, `arc_continuation_steps`, `arrangement_faces_certified`.

**A4 — exact flux reduction (Parts X-XIII).** Stage 1 (ships first): the
Bernstein antiderivative (T15) + tube fallback (T18) with transverse-first
splitting (Cor 18.1) — contact cells become thin arc-aligned tubes, the
2D refinement concentrates normal to the curve. Stage 2: the full line
integration (T16/T17/Cor 17.1) over A3's certified arcs — the contact
contribution becomes 1D validated quadrature. Falsifying cost model: the
contact-cell count and the integration work unit count against the 1.12e8
baseline (T21: O(L/h) arc records vs O(L/eps) cells; T22: the integrated
remainder O(h^{r+2})).

**A5 — composition + the acceptance census (Parts XIV-XVI).** The funnel
driver composes atlas-resolved sets with landed fallback (T19); the
transferred acceptance runs: f1/monocoque 2 runs, row admits within the
600 s ceiling, `membership_indeterminate` gone, `membership_cells_certified
> 0`, outputs bitwise identical, counters rebaselined; the contact-cell
count and integration work units reported against the T21 predictions.

**Sequencing:** A0 -> A1 -> A2 -> (A3 ∥ A4 stage 1) -> A4 stage 2 -> A5.
A1 and A2 are independent of A3/A4 and ship the near-term wins; A4 stage 1
(tubes) does not wait for A3 (graph boxes) — that is the theory's own
staging (Part XIII: "full line integration is not required for the first
accelerated implementation").

## 4. What this program does not do

- It does not touch the gate's per-pair certificates beyond the additive
  RegularArc upgrade; the landed fold/pairing machinery is consumed as-is.
- It does not promise a 100x speedup (theory Part XVII says so itself); the
  structural claim is the dimension change of the precision-dependent work.
- It does not handle coincident-carrier regimes in the fast path — those
  are Exceptional and route to the landed solver (and, eventually, to the
  CTE T2 machinery, which remains the right instrument for that class).
