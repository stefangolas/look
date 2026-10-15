# The Carrier Coverage Matrix + the Horizontal Spaces

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

*Written 2026-10-03 (orchestrator audit, HEAD 03ac198a). The LP-CARRIER-MATRIX-1
work breakdown. Source: the LP-LOFT-MATCH-CENSUS gate walk, the
2026-09-12 gap register (stale in parts, refreshed below), and the
code audit of this date.*

## 1. The exact-carrier matrix (construction x curve-class)

| construction \ edge class | Line | Arc | Ellipse | Spline (poly) | Rational |
|---|---|---|---|---|---|
| **Prism/extrude** (area x h) | landed | landed | landed | **ENV-SPLINE-1** | named guard (typed) |
| **Loft** (ruled side moments) | landed | **LOFT-CARRIER-1** | **LOFT-CARRIER-1** | UN_SHIPPED (atom engine covers it) | named guard |
| **Loft correspondence** (mixed stations) | **MATCH-1/2** | **MATCH-1/2** | UN_SHIPPED (substation extension) | UN_SHIPPED | named guard |
| **Lathe/revolve** | landed | landed (rational segs landed: `lathe_edge_segments` -> `RationalSegment`) | landed via conic segments | landed (`spline_spans` -> cubic Bernstein) | **PARTIAL - the swept admission consumes rational segments** |
| **Sweep** | landed admission | landed admission | needs per-class verification | **spline-loft pairs close (test landed)** | partial (same rational path) |
| **Boolean** (certified solver) | unit-weight | unit-weight | unit-weight | unit-weight | **OPEN - THEORY-ADJACENT (L5 substrate landed, demonstration owed)** |

Legend: landed = exact facts ship; UN_SHIPPED = the landed algebra covers
the cell, the wiring does not; named guard = refuses typed, honest.

## 2. The register refresh (2026-09-12 -> 2026-10-03)

- **Gap 2 (OCC probe idioms; cockpit, engine_cover, monocoque):**
  monocoque RESOLVED (four censuses run past it). engine_cover: unverified
  until its first census. cockpit: unverified.
- **Gap 1 (rational-weight flux; airbox, details, drivetrain, nose,
  sidepod_left/right, 6+ rows): OPEN.** The L5 lemma substrate is landed;
  the demonstration + solver wiring is the design project.
- **Gap 3 (drop-in attribute surface; 4+4 rows): presumed OPEN.**
- **Gap 4b (degenerate planar fan cap; 2 suspension rows): presumed OPEN.**
- **Gap 4 (diagnosis; floor, diffuser, aero, wheels, hinge, powertrain):
  partially walked** - the door-side typed propagation landed in the
  interim waves; per-row re-census owed.
- **Gap 5 (power_unit cost): superseded by the section 10/11 perf program.**

## 3. The horizontal spaces (the meta-lesson of the packet history)

1. The exact-carrier matrix (this document, section 1).
2. The typed-refusal vocabulary: every refusal site named, or it is an
   unwalkable gate (the register's DIAGNOSIS class).
3. The observability mirror: every counter mirrored + rendered +
   per-call attributed (trap 4; bit the exit_seal histogram itself).
4. The binding/attribute surface: corpus python idioms vs kernel-backed
   answers (register gap 3).
5. The seed-stage route matrix: routes x pair-geometry classes - the
   die-hards are cells here (TRACE-EXIT-4 in flight).
6. The degenerate-input space per carrier (register 4b's pattern).
7. The determinism invariant: every counter ordered-fold by construction
   (TOPO-PAR-1).
8. The rational boundary: where the closed-form algebra ends; the
   L5-backed design project.

## 4. The work breakdown (sized packets, in order)

1. **LP-LOFT-MATCH-2** (RUNNING): refine-before-guard reorder. ~150 LOC.
2. **LP-LOFT-SPLINE-STATIONS-1**: loft x spline stations via the landed
   atom engine (the matrix's smallest missing cell - the decomposition
   is ENV-SPLINE-1's, the moments are LOFT-CARRIER-1's). ~300-500 LOC.
3. **LP-LOFT-MATCH-CENSUS (5b)**: census after 2+3 - the walk either
   completes or names the next cell.
4. **LP-RATIONAL-FLUX-1**: the theory-adjacent demonstration + solver
   wiring (6+ rows). ~800-1200 LOC. Booked after 3 - the biggest
   single-row-unblocking packet available.
5. **LP-REFUSAL-NAMES-1**: door-side typed propagation for the
   diagnosis rows (floor, diffuser, aero). ~200 LOC.
6. **LP-ATTRIBUTE-SURFACE-1**: register gap 3. ~300 LOC.
7. **LP-TRACE-EXIT-4** (RUNNING, parallel): the die-hard chain.
8. **The degenerate-input census** (per carrier, after the walk
   completes): register 4b's generalization.

## 1b. The COMPLETE construction enumeration (audited 2026-10-03, SolidSpec + TreeNode)

The full recorded vocabulary - TreeNode = Part | Group | Boolean | Fillet;
SolidSpec = the twelve carriers below. The section-1 matrix covered six;
the audit found five more carriers and one tree op with unaudited
coverage. This is the definitive construction list (serde-enforced:
an unrecorded kind is a NAMED vocabulary gap, never silent).

| carrier | facts coverage | audited? |
|---|---|---|
| Box | analytic, landed | presumed (primitive) |
| Cylinder | analytic facts landed; RATIONAL-patch boundary = the boolean-flux blocker (register gap 1) | yes (register) |
| Cone | analytic, landed | presumed (primitive) |
| Sphere | analytic, landed | presumed (primitive) |
| Torus | analytic, landed | presumed (primitive) |
| Lathe | line+spline profile wedges, exact (rational segments in the swept admission) | yes (this audit) |
| SectionLathe | multi-contour revolve, holes via negative flux | landed per doc; per-class audit owed |
| Prism | the gate-1/2 walk (ENV-SPLINE-1, LOFT-CARRIER-1) | yes |
| SectionPrism | multi-contour prism | UNAUDITED |
| TrimPrism | the FHC-TRIM tensor-Bernstein 2-cycle | landed per register 4b; the fan-cap degenerate is its known open cell |
| Loft | the gate-2/3/4 walk + MATCH-1/2 | yes |
| Member | UNKNOWN - the swept-admission tests exercise it; exactness coverage unaudited | UNAUDITED |
| Fillet (tree op) | blend-profile certificates (AUTHOR-EXT-FILLET-HALO), certified radius + edge count | landed; interaction with the exact-carrier matrix unaudited |
| Boolean (tree op) | the certified funnel for unit-weight patches; rational-weight operands = register gap 1 | yes (register) |

## 1c. The corrected audit conclusion

The matrix's missing cells are NOT only loft-x-spline: SectionPrism,
Member, and the Fillet-x-carrier interaction are unaudited carriers, and
the analytic primitives' boolean interactions are the rational-flux
blocker. The definitive per-carrier verification is EMPIRICAL (each
carrier's census/facts on corpus rows) plus the source audit packets.
The work breakdown (section 4) gains: LP-MEMBER-COVERAGE-1 and
LP-SECTION-PRISM-1 (audits, cheap), slotted after census 5b.
