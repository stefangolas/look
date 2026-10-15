# SURVEY — Connecting the admission funnel to the certified solver megastructures

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Authored 2026-09-17, main session. Premise: the funnel (bd_bridge + the
truck123d atlas chain) and the certified megastructure (truck-certified:
formal/, tangency/, kernel/, construct/, domain/, cfp/) are two engines
grown side by side. The funnel solves the corpus's measured class
(recorded spline/sweep patches, transversal-dominant contact); the
megastructure holds the general certificates the corpus will need as its
class widens. This survey maps what exists, what is missing at the
FORMAL-THEORETIC level and the MACHINERY-ALGORITHM level, and books the
connection work as packets. Nothing here rewrites landed code; the
connection is ports and adapters, per the CG-BINDING precedent (traits
in truck-evidence, impls in truck-certified).

## 1. What the megastructure holds (capability surface, dark unless noted)

### The CTE tangency layer (tangency/*, ~10k LOC) — the degeneracy engine
- `tsystem`: the deflated square system T=(G1,G2,M1,M2) for a chart box.
- `minors` + `qpoly`: chart-minor polynomials and the exact Q-vanishing
  verifier (no CAS dependency) — exact tangency/vanishing certificates.
- `exclude`: the T1.5 five-equation exclusion driver.
- `cascade`: the five-way contact-classifier cascade (stages 0-7) over a
  box — classifies transversal / tangential / isolated / coincident /
  singular contact.
- `a2`: the A2 (Morse-Bott branch) certificate + rank-3 continuation.
- `chart` + `graph`: the rank-2 chart search and the (H-graph) parametric
  Newton/Krawczyk certification.
- `arrange`: T2 carrier-coincidence arrangement into atoms.
- `witness` + `hessian`: the one-witness exact verifier and the reduced
  Hessian definiteness test.
Status: dark (0 consumer calls except shapes vocabulary). This is the
landed answer to the funnel's `TransversalityUncertified`,
`TangentCrossing`/`Junction`, and coincident-support classes.

### The SSI engine + branch tracing (ssi.rs, ssi_trace.rs, ~4k LOC)
- `ssi.rs`: the SSI square-system engine (BG-CK-P2-SYSTEM + KRAWCZYK3).
- `ssi_trace.rs`: branch-tracing continuation loop with the trace
  discipline and chart transitions.
Status: dark. This is the mature general SSI-marching apparatus the
atlas chain (2B/2H/2I) re-implemented at recorded-patch granularity.

### kernel/ (~15k LOC)
- `engine`: the certificate calculus engine (contraction rates, square C1
  entry, the one-dimensional tube theorem).
- `trimclip`: certified crossings of arcs vs closed trim loops of the
  SAME chart + inside/outside arc classification.
- `selfint`: R6 self-intersection residual (deflation, exact cover,
  chart transitions).
- `atlas`/`tracer`/`claims`/`leaf*`/`residual*`/`tier1/2`: the kernel-v2
  pipeline plumbing.
Status: dark except `identity` (partially). `trimclip` is the closest
landed analog to the membership/classification the funnel's consult does.

### formal/ (~25k LOC)
- Support-surface identification: cone/cylinder/torus/sphere, rank-1
  annuli and bands (partially consumer-called: `support` 10, `cone` 11).
- `planar_slice`/`planar_holes`/`planar_developed`: the formal face
  pipeline (rank-0 faces, holes, circular-arc boundaries).
- `xmonotone` + `intersection`: certified pair intersection of
  x-monotone developed pieces (the ARR-003 formal arrangement path).
- `quotient`, `curve2d`, `curve_witness`, `span`, `contact`, `outcome`,
  `deck`, `envelope`, `evidence`: the formal pipeline contracts.
Status: partially live (the analytic arms), mostly dark for the
intersection/arrangement half.

### domain/ (~10k LOC) — the quotient domain
Periodicity: deck lattices, singular strata, canonical region keys,
projection/lifting, revolution adapters. Status: `lattice` partially
live (7 calls). This is the seam/periodicity theory the corpus's
closed splines (engine_cover wraps) will need for seam events.

### construct/ and cfp/
- `bie/ssi4`: restricted-pair interaction solver (dark).
- `volume_facts`: ADM-003 certified volume assembly over admitted
  patches (partially live).
- CFP substrate: `patch_admit`, `ssi_admit`, `bvh`, `hull`,
  `pair_dispatch`, `certified_map` — LIVE (consumer-called). This is the
  existing funnel-side admission bridge for spline-to-analytic dispatch,
  i.e. the one place the two engines already meet.

## 2. The funnel's measured needs (refusal taxonomy, corpus-instrumented)

- Transversal SSI over recorded patches: LANDED (2A/2B/2H/2I chain).
- Tangential candidates: refuse `TransversalityUncertified` today.
  Measured population: monocoque/engine_cover = 0 refused pairs (all
  transversal) — the tangential class is UNMEASURED on the wider corpus.
- Junction / multi-way meetings: refuse typed (arrangement + events.rs).
- Coincident support (spec §17): refused today.
- Unresolved-curve covering fallback (spec §16): refused today.
- Membership witness (`uncertified_containment`): THE current production
  blocker (MONO-5, booked; premise measured twice).
- Periodic seam events (engine_cover wraps): unmeasured; domain/ is the
  theory home.

## 3. The gaps

### Formal-theoretic
- F1. No shared admitted-carrier type: the funnel's `Patch`/rows and the
  megastructure's CFP-admitted carriers and chart types are different
  vocabularies. The CFP modules are the existing bridge for one direction
  only (spline→analytic dispatch); the atlas chain bypassed it with the
  inline `PatchSurface` adapter. Missing: the theorem-level statement
  that a funnel-admitted patch row IS a CFP-admitted certified carrier
  (an admission-correspondence lemma), so one adapter is provably enough.
- F2. The addendum's TPC-1/TPC-2 assume the transversal arm. The
  tangential-class corollary — membership constancy holds when Gamma
  includes CERTIFIED tangential arcs and junction vertices (CTE
  certificates as valid cut evidence) — is not written anywhere. Small
  addendum section; blocks the tangency arm's soundness story.
- F3. MONO-5's formal route is undecided between (a) MEM-1 single-point
  witness wiring (MEM-1 is landed and cited by the addendum as a local
  certified predicate) and (b) new containment theory. The premise probe
  (single-point consult on real row geometry) decides; not yet run.
- F4. The correspondence between the atlas chain's per-leaf fragments and
  `ssi_trace`'s branch traces is unstated. If stated (leaf-chain =
  branch trace under the same Krawczyk discipline), 2I's cross-leaf
  joining can eventually reuse the mature continuation machinery instead
  of growing its own.

### Machinery-algorithm
- M1. The stage-port protocol does not exist: no traits in
  truck-evidence declaring the funnel's stages (SSI verdict, projection,
  witness, trim-classification) with certified-side implementations.
  2H/2I's `cfg(not(test))` registrations are the raw prerequisite and
  landed.
- M2. Carrier adapter, funnel→CFP: rows cannot reach `ssi.rs`/`ssi4`/
  CTE because nothing converts an admitted row patch into their carrier
  types. `PatchSurface` (2I) covers only the pair contact system.
- M3. Tangency arm: `candidate_pair_verdict` refuses the tangential
  class; the adapter from a refused pair to a CTE `TSystem` instance
  (deflated system over the pair/leaf box) is missing.
- M4. Junction vocabulary duplication: `events.rs` (truck123d) junction
  boxes vs CTE witnesses (certified) — two typed vocabularies for the
  same object; one must map onto the other at a port.
- M5. Census instrumentation for the CTE path: the LOOK_TRACE discipline
  (typed per-class counters) does not exist for tangency/coverage
  certificates — without it, the tangency arm cannot be measured per row.

## 4. The connection plan (packets, in order)

- P0 (this document): the survey; committed; the booking record.
- P1. MEGAPORT-1-PORT-PROTOCOL (authorable now, premise-free): define
  the stage ports as traits in truck-evidence (SSI verdict port,
  projection port, witness port, trim-classification port), with the
  landed funnel impls as defaults behind the ports. No behavior change;
  the CG-BINDING pattern generalized. ~300-500 LOC.
- P2. TANGENCY-PREMISE-CENSUS (probe first): measure the tangential/
  junction/coincident-class population across the whole corpus (all
  rows' candidate pairs, LOOK_TRACE counters). Books or kills the
  tangency arm on data. Zero kernel code; door-probe only.
- P3. MONO-5-PREMISE-PROBE (already booked as MONO-5-CERTIFIED-
  CONTAINMENT; probe step first): single-point containment consult on
  real row geometry; decides F3 between MEM-1 wiring (machinery packet)
  and new theory (owner adjudication).
- P4. MEGAPORT-2-TANGENCY-ARM (gated on P2's data): route
  `TransversalityUncertified` pairs through the CTE cascade behind the
  SSI port; LOOK_TRACE counters per class (M3+M5); addendum section F2
  lands first as its theory rider.
- P5. MEGAPORT-3-SSI-TRACE (gated: only if 2I's per-leaf joining strains
  or the corpus demands deeper continuation): state F4's correspondence
  and reuse `ssi_trace` behind the projection port.
- Parked (corpus-shape bets, recorded, no action): `selfint`,
  `canal`, `blend_varradius`, `bie/ssi4` restricted-pair solver,
  `domain/` deep periodicity — revisit when a corpus row names them.

## 5. Disposition rule going forward

Every new machinery packet states which megastructure modules it
considered and why not (packet-lint candidate). Every dark module above
is either P-gated (has a planned port), corpus-parked (recorded bet), or
theory-reference (informed the specs). No retirement; vendor changes
only through the packet loop.
