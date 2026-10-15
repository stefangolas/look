# Boolean construction packet set — wave plan and contract spine

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

*Written 2026-10-09 at the owner's direction. Governing spec:
`docs/BOOLEAN_CONSTRUCTION_BUILD_SPEC.md` (§2A epistemics NORMATIVE, FS
governs). This document decomposes the spec's S0–S9 into dispatchable
packets under ORCHESTRATOR wave mode: contract shims first, parallel
implementation waves against frozen contracts, integration sweep between
waves, one authoritative verification campaign at each shipped milestone.*

---

## 0. Owner actions required before dispatch

1. **D2 transition (blocking everything).** The in-session exception
   (`loop/IN_SESSION_EDITS`) makes `dispatch_ready.py` REFUSE every packet
   whose write set overlaps `truck123d/`, `vendor/truck/**` — i.e. every
   packet below. Choose one:
   - **(recommended)** retire the exception (delete the file) and run this
     program as waves; `session/boolean-construction` becomes the
     integration branch, waved packets fork from the post-shim base; or
   - narrow the scope so only the integration seam files remain reserved.
2. **D4/D5/D7** (the three budgets, the default policy, the required P2
   grade) before **BC-040** lands; D6 (outcome-test wording) before
   **BC-090/BC-100**.
3. Confirm the RAM cap re-derivation (4 workers) and disk headroom (22 GB
   free at writing; the prewarm + N slot targets fit) at dispatch time.

## 1. The spine

One spine document (the build spec) + this packet set. The spine owns:

- the **contract inventory** (§3 below) — every cross-packet seam, frozen
  in a shim before any consumer dispatches;
- the **write-set pre-matrix** (§5) — per-pair collision classes;
- the **integration order** (§6) — dependency order, fast gate between
  merges, one full verification campaign per shipped milestone;
- the **manifest** — base SHAs, packet SHAs, integration amendments,
  verifier version, final composed SHA (mirrors spec §11).

Rolling dispatch (ORCHESTRATOR, session 50): slots refill as they free; a
wave is an integration boundary, never a dispatch barrier. The authoring
pipeline stays ahead of the slots.

## 2. Packet inventory

Classes: `shim` (contract freeze + fixtures, no solver bodies), `build`
(implementation), `integrate` (orchestrator composition + probe run, not a
worker packet), `ship` (outcome-test packet), `finish` (off critical
path). Every build/ship packet carries the five experiment sections
(claim in gap-ledger units, causal chain, one observable per link,
pre-registered outcome table, real-data run) per ORCHESTRATOR "Packets are
experiments". Packet FILES are authored per wave (anchors drift after each
shim; `gen_packet --check` + `packet_lint` preflight before every
dispatch).

Gap-ledger unit: **ops unblocked** on a row (denominator = S1's checklist,
BC-010's output). "Both rows" = f1/monocoque + f1/engine_cover.

| ID | Step | Class | Title | One-line deliverable |
|---|---|---|---|---|
| BC-SHIM-1 | S2 pre | shim | Epistemics contract shim | C1 types + C2 signature + TrimmedFace rep + fixture kit |
| BC-SHIM-2 | S0 pre | shim | Harness shim | C4 census verdicts + fixture dump tooling + never-refuse trace |
| BC-010 | S1 | build | Requirements census | The two-row op checklist (gap-ledger denominator) |
| BC-020 | S3a | build | Recognition lift | `recognize.rs` admits `BSplineSurface` |
| BC-030 | S3b | build | SSI seam implementation | `SplineSsiEntry` backed by tracer/ssi4, with the certified-box edge fix |
| BC-040 | S2 | build | Policy door | `boolean_with_policy` over the canonical path; volume → P4 |
| I1 | S3 exit | integrate | Capability probe | `boolean_op` on skin×cavity fixture: solid, or first refusing stage located |
| BC-050 | S4a | build | Trim representation | REP-CRV-001/REP-SRF-001 trimmed faces + seams/periodicity |
| BC-060 | S4b | build | Decision discipline | Snap clusters + FS §12 classification with grades |
| I2 | S4 exit | integrate | The cut works | skin − cavity: valid P1 solid, P3, graded P2, ~1% OCC, renders |
| BC-070 | S5 | build | Chaining and fuse | Door chains booleans; n-ary fuse; probes from real B-rep |
| BC-080 | S6 | build | Sweep operands | Rim/hoop/stays/bosses/rack as B-rep sweeps; mirror flip |
| I3 | S6 exit | integrate | The fuse works | 16-body fuse + hoop group construct |
| BC-090 | S7 | ship | Monocoque ships | §4 outcome test passes on mono |
| BC-100 | S8 | ship | Engine cover ships | §4 outcome test passes on EC |
| BC-110 | S9 | finish | Refusal completion | Remaining sites, lemmas + ω table, full joint snap gate, census ledger |

Dependency law: every `needs` edge names a LANDED contract (the ORCHESTRATOR
posture rule). No packet exists that only "should come after" another.

## 3. Contract inventory (what BC-SHIM-1 and BC-SHIM-2 freeze)

### BC-SHIM-1 — the Rust contract shim (new evidence-layer crate)

New workspace crate (e.g. `vendor/truck/truck-epistemics`; `truck_base::
evidence` stays frozen; root `Cargo.toml` gains one member line). Contents:

1. **C1 types** (spec §5):
   - `Policy { tau_in, tau_rep, tau_col, required: PerProperty,
     required_p2_grade }` — the three budgets (2A.3) are dials, D7's grade
     rule is a field;
   - `P2Grade { Certified, Snapped { eta }, FloatDecided }` (2A.4);
   - `PropertyLedger` — per-property status+magnitude, per-decision
     grade/location/margin-or-η, τ_in charged, per-chain-step 𝔪_i;
   - `Delivered<T>` carrying the FS §0.1 certificate tuple;
   - `LocatedRefusal { property, where, magnitude, required, cause,
     resolution }` with the 2A.8 vocabulary (new arms: the two snap
     refusals, the P3 fidelity arms, `LocatedRefusal{P1,…}`). A refusal
     that cannot fill every field is a bug — enforced by constructor.
2. **C2 signature, no bodies**: `boolean_with_policy(a, op, b, policy) ->
   Result<Certified<T> | Delivered<T>, LocatedRefusal>` frozen as the
   entry-point trait/fn the door and the bridge type against.
3. **`TrimmedFace` representation — the wave-2 shared type.** Frozen here
   so BC-050 and BC-060 never design it independently:
   - B-spline carrier + boundary loops as pcurve/3D-curve pairs
     (coedge-level, FS §1), seam edges appearing twice on one face,
     periodicity contract per FS §8;
   - the representation-fidelity fields (tube bounds, same-parameter
     certificate handle, one-sheet (iv-b) discharge) that REP-CRV-001 /
     REP-SRF-001 fill (2A.6);
   - refusing constructors for every state the FS forbids.
4. **Synthetic fixture kit with known ground truths** (wave mode's shim
   rule), each with expected outcome AND expected grade mix: a crossing
   spline pair; a tangential pair inside τ_in (snapped path); one above
   τ_in (refusal path); a coincident pair (FS §13.1); a closed-section
   seam pair (FS §8). Byte-exact expectations; workers build against
   fixtures, never against each other's production code.

Acceptance: types compile, constructors refuse, fixtures load in a plain
`cargo test -p truck-epistemics`. Full normal-loop verify once; its merge
SHA is the wave base.

### BC-SHIM-2 — the harness shim (Python)

Write set: `loop/scripts/census_row_driver.py`, `corpus/ttc/door.py`
(verdict surface only).

1. **C4 verdict vocabulary** (spec §5): `constructed` /
   `constructed-with-notes` (ledger payload: snapped decisions with η,
   float-decided P2 decisions located) / `not_built` (output mesh equals an
   operand, or no result emitted — the S0 check) /
   `refused(property, where)` / `ceiling` / `nondeterministic`. Stable
   counters exclusions updated (the TIMERS-1 trap).
2. **Fixture dump tooling**: serialize the real operand patches (mono skin
   & cavity sections; EC outer skin & cavity) into `cargo test`-loadable
   fixture files, widest mirror pairs first (tasks 1261/1548). The loader
   lives with BC-SHIM-1's kit format.
3. **Never-refuse trace mode** (env-gated) used by BC-010: every op
   recorded with operand type, chain depth, probes, and the script's use of
   the answer; execution continues past refusals.
4. pyd staging on `PYTHONPATH` made the default in the driver (the
   Sep-16-stale-pyd trap; spec §10).

## 4. Wave plan

### Wave 1 — four parallel packets (base = BC-SHIM-1+2 merge SHA)

| packet | write set | needs (landed contract) | claim (gap units) | exit observable |
|---|---|---|---|---|
| BC-010 | door.py trace, new emitter script | BC-SHIM-2 (trace mode) | defines the denominator; itself unblocks 0 ops, gates all claims | the two-row checklist artifact, every op classified with its construction stages |
| BC-020 | `truck-geometry/src/recognize.rs` + tests | SHIM-1 (types) | unblocks operand admission for both rows (prerequisite of every boolean op) | recognition tests admit BSplineSurface; canonical behavior bit-identical |
| BC-030 | `truck123d/src` new lift module + registration | SHIM-1 (C3 seam); consumes ssi4 via the recorded truck-certified edge | unblocks spline×spline intersection for both rows | seam unit tests: tracer backend and ssi4 backend both answer the fixture kit's pairs; **the certified-box edge test wired into the production classification** (dump: edge_terminal reclassified on real mono dump) |
| BC-040 | `bd_bridge.rs` boolean boundary, `facade.rs`, binding marshaling, door.py mapping | SHIM-1 (C1/C2), SHIM-2 (C4) | unblocks "geometry while volume uncertified" — retires the deviation_uncertified gate class | door returns a Delivered (not refusal) on a fixture whose volume bracket is uncertified; every new-path refusal names property+location |

**I1 (integrate, orchestrator):** compose the four on
`session/boolean-construction`; fast gate (`cargo check -p` affected +
packet tests); run the **capability probe**: `boolean_op` on the skin×cavity
fixture through `boolean_with_policy`. Record the first refusing stage with
its location in STATE and in the spec §11 manifest. This recalibrates BC-050/060
sizes and may add amendment packets (small, dispatched against the same
base).

### Wave 2 — two parallel packets (base = I1 SHA)

| packet | write set | needs | claim | exit observable |
|---|---|---|---|---|
| BC-050 | `truck-shapeops/src/boolean/split.rs` spline arm, `truck-geometry` surface ops, `truck-modeling` Face/trim constructors | SHIM-1 (`TrimmedFace`, P3 refusal arms); I1 findings | unblocks face trimming — the stage every cut and fuse output needs | fixture kit: trimmed faces satisfy same-parameter over the span, (iv-b) discharged, arrangement labels preserved (FS §6.3); seam pair produces doubled seam coedges per FS §8 |
| BC-060 | `truck-shapeops/src/boolean/classify.rs`, tangency routing | SHIM-1 (grades, snap refusals) | unblocks keep/discard classification for spline pairs | fixture kit: crossing → certified decision; tangential-in-τ_in → snapped with η; above-τ_in → `SnapExceedsBackwardBudget` located; cycle disagreement → `Contradictory` with the arc witness; **never** a budget-exhaustion refusal at a decidable degeneracy |

Pre-matrix note: BC-050 and BC-060 share the shapeops crate but disjoint
files (split vs classify) — expected textual conflicts resolved at I2.
Both consume (never modify) ssi4/Krawczyk primitives.

**I2 (integrate):** the cut works on real geometry: skin − cavity is a
valid P1 solid with P3 fidelity, every P2 decision graded, float volume
within ~1% of OCC (634,804,090.918 row: the cut solid per OCC), renders via
`look`. Real-row census recorded in STATE (the spec §7 merge bar). The η
distribution of the 36 seed-refused pairs is measured here and recorded
against D4.

### Wave 3 — two parallel packets (base = I2 SHA)

| packet | write set | needs | claim | exit observable |
|---|---|---|---|---|
| BC-070 | door.py chaining, bridge, shapeops fuse/assemble | SHIM-1 (ledger chain fields); I2 | unblocks chains (mono: cut → 16-fuse → group; EC: ≥6 cuts) and n-ary fuse | `_tub_solid` passes `is_valid_shape`; `_fuse_proud` face-count tripwire sees real counts; chained fixture: `CompositionMarginExhausted` names the failing step |
| BC-080 | `truck-modeling` sweeps (spline arm), `truck123d` operand constructors | SHIM-1; I2 (cut result as operand) | unblocks the ~14 fuse tools + hoop operands | fixture kit: facet_sweep/spine_sweep B-rep tools with orientation; `mirror_y` flips orientation; door constructs every tool |

Pre-matrix note: the known collision is `door.py` (both wire operands).
BC-070 owns door.py; BC-080 delivers constructors + tests and its door
wiring lands as an I3 integration amendment (small, named). Do not give
both packets door.py.

**I3 (integrate):** the 16-body fuse and the hoop group construct; probes
answered from the real B-rep; real-row census recorded.

### Wave 4 — two parallel ship packets (base = I3 SHA)

| packet | write set | needs | claim | exit observable |
|---|---|---|---|---|
| BC-090 | tessellation hardening, row glue | D6; I3 | mono ships: 1 row = constructed | §4 outcome test green on mono (all five clauses), census `constructed` (or `constructed-with-notes` under D7) |
| BC-100 | EC-specific boolean work (louvre chain, liner, discs, fin) | D6; BC-070 (chaining); I3 | EC ships: 1 row = constructed | §4 outcome test green on EC |

### Off critical path

**BC-110** (S9): remaining shapeops refusal re-expression, materiality
lemmas + the FS §18 ω table for every decision class the rows hit, the full
joint snap gate if S4 used only singleton clusters (FS "[PROVISIONAL
SUFFICIENT GATE]"), ledger in the census for all rows. Dispatches when a
slot frees and its write set is disjoint from the running wave.
Mechanical ports go back to the normal packet loop.

## 5. Write-set pre-matrix (collision classes)

| pair | class | resolution |
|---|---|---|
| SHIM-1 / SHIM-2 | disjoint (Rust crate vs Python harness) | parallel from the start |
| BC-010 / BC-030 | disjoint (door.py trace vs truck123d lift module) | parallel |
| BC-020 / BC-030 | disjoint files, shared dependency edge (evidence seam) | parallel |
| BC-040 / BC-030 | same crate, disjoint files (bd_bridge/facade/binding vs lift) | parallel; I1 composes |
| BC-050 / BC-060 | same crate, disjoint files (split vs classify), shared shim type | parallel; textual conflicts at I2 |
| BC-070 / BC-080 | door.py collision | BC-070 owns door.py; BC-080's wiring = I3 amendment |
| BC-090 / BC-100 | same outcome test, different rows | parallel; census runs serial |
| any wave packet / BC-110 | disjoint by dispatch (dispatcher checks) | rolling |

Shared types across packets exist ONLY in BC-SHIM-1 (`Policy`,
`PropertyLedger`, `Delivered`, `LocatedRefusal`, `TrimmedFace`, `P2Grade`).
No two workers design the same public type — the shim rule.

## 6. Integration order and verification

- Shims land through the NORMAL loop (each one full verify). Their merge
  SHAs are the wave base; every wave packet forks from that exact base.
- Between merges inside a wave-integration sweep: fast gate only
  (`cargo check -p <affected>` + the packet's test file + cross-packet
  tests), per the one-verify amendment.
- One full verification campaign at **I2** (the cut is the program's
  highest-risk composition) and at the **final composed HEAD** after
  BC-090/BC-100. Never delete or weaken a correctness property; failure
  attribution is by test ownership → owning packet → amendment via
  `--resume`.
- Real-row censuses at I2 and I3 are serial, fresh-process, determinism-
  barred (ORCHESTRATOR rules; spec §7 merge bar). RECORD the wall-time
  environment (free RAM, Chrome) next to every wall number.
- GPU smoke test whenever rendering paths change (BC-090 tessellation
  hardening qualifies).

## 7. Machine and dispatch mechanics (inherited, binding)

- cargoq owns every cargo invocation; the queue shim on PATH for every
  dispatch env. Read `fallback.log` at adjudication.
- RAM cap: 4 workers (re-derive if the baseline changes; rustc 0xc0000409
  anywhere = shrink, not retry).
- Disk: janitor first (`ensure --need`), slot targets reclaimed on re-fork,
  `loop/target-shared` is the whale (22 GB free at writing).
- Worker checks are SCOPED (`cargo check -p` + own tests, `quick` profile,
  `CARGO_INCREMENTAL=1`); nobody runs the verifier per packet.
- `LOOK_FLUX_DUMP`/tracer diagnostics need `LOOK_CURVE_FLUX=1` +
  `LOOK_TRACE=1`; fresh pyd stages on `PYTHONPATH` (spec §10).

## 8. Risks carried into the packets

- **BC-050 is the widest estimate** (trimmed spline faces in a
  canonical-first splitter). **REVISED DOWN by the 2026-10-09 reuse audit
  (§9): the splitter is parametric and surface-agnostic; the canonical
  dependence concentrates in three insertion points.** The probe (I1)
  still runs before wave-2 packet texts are finalized, and the
  `TrimmedFace` freeze keeps BC-050/BC-060 from coupling.
- **The ssi4-vs-tracer backend choice** (BC-030) is an experiment, not a
  commitment: the seam admits both; the fixture kit + the real mono dump
  decide. Pre-register the comparison: curve completeness on the 159
  transversal pairs, terminal classification, wall time.
- **D7 regression risk**: if `required_p2_grade` defaults silently to
  `Certified`, every near-tangent pair subdivides to budget again — the
  freeze, one stage earlier. The shim's default is `Snapped` allowed;
  `FloatDecided` yields `constructed-with-notes`; the owner rules whether
  that ships (D7).
- **Anchor drift**: re-run `gen_packet --check` on every packet after each
  shim/wave merge, before its dispatch (the A6 class).
- **A wave packet whose outcome lands outside its pre-registered table**
  stops its line: observation packet next, never an unplanned amendment
  (ORCHESTRATOR §4).

## 9. Reuse map (audit 2026-10-09, morning session � command-verified against the tree)

The shapeops boolean pipeline is **already surface-agnostic where it
matters**. The canonical dependence concentrates in three narrow
insertion points, and every one has a landed precedent to copy.

### 9.1 What is reusable as-is (no spline work needed)

- **split.rs (4,154 lines)**: the splitter is parametric-space machinery
  (`PolylineCurve<Point2>` loops, clipping, periodic unwrapping,
  containment screens). Only 4 `Surface::` mentions in the whole file.
  `split_fragments(shell_a, shell_b, events, tol) -> FragmentMesh`
  consumes `ContactEvent`s and is surface-blind.
- **classify.rs parity propagation**: seed-and-propagate over the
  adjacency graph, `Same`/`Flip` parities, connected components �
  surface-independent.
- **decide_and_assemble + `Solid::try_new` + homology gates**: generic
  over `Face<Point3, Curve, Surface>`.
- **broadphase.rs** (CFP-009 uniform grid): generic AABB pair screen.
- **`boolean()` entry** (assemble.rs:71): op dispatch, self-pair
  rewrite (`boolean_certified_operands`), empty-solid handling,
  multi-component refusal � all reusable for BC-070.
- **truck-meshalgo**: tessellates faces via their own surfaces � no
  per-type work expected (BC-090 verifies).
- **`facet_sweep<S: SpineCurve>` + `facet_sweep_certified`**
  (truck-modeling): generic over the spine curve; BC-080's paths (rim
  bead polyline, hoop arch) implement/adapt `SpineCurve`.

### 9.2 The three insertion points (each with a landed precedent)

1. **`BoundedStratum`** (truck-evidence `contact/mod.rs`) � add a
   `Spline { carrier: SplineFaceCarrier }` arm. PRECEDENT: the landed
   BIE-006 `Sweep` arm did exactly this for `SpineFrameSweep` ("recipe
   once, realized window... instead of the `Unrecognized` refusal").
2. **`lift_faces` / `lift_edges` / `contact` / `emit_contact`**
   (assemble.rs) � the spline arm: BC-020's `recognize_spline_surface`
   at the lift boundary; the spline x spline seam (BC-030) inside
   `emit_contact`, mapping traced curves onto
   `ContactLocus::ValidatedBranchCover` � the EXISTING container for
   non-exactly-solvable loci (`BranchCover { points, singular_boxes,
   unresolved_boxes }`, produced by gff's `cover_branch` over
   `ImplicitField` pairs). The atlas tracer's chained certified boxes
   are exactly a branch cover.
3. **`require_canonical_carriers` + `surface_ray_crossings`**
   (classify.rs:574/:608) � widen the gate for the spline route and add
   the ray-vs-B-spline oracle. THE ONE NEW ALGORITHM. Options,
   pre-ranked: (a) route spline shells through `classify_from_cells`
   (see 9.3) so no ray oracle is needed on that path; (b) implement
   CLS-SEED-001's certified interval separation against the spline
   patch.

### 9.3 The classification precedent (BC-060's shape)

`classify_from_cells` (sweep_lift.rs, BIE-006) ALREADY classifies a
non-canonical shell without the canonical ray gate: fragment bits seeded
from arrangement-cell containment (a region representative tested against
the OTHER solid's closure), parity propagation unchanged, "the classifier
logic itself is not edited". Splines reuse this route: the cells are the
(u, v) arrangement of the traced intersection curves on each face, which
the tracer already produces.

### 9.4 The output-emission precedent (BC-050's shape)

`windowed_sweep_face` (sweep_lift.rs:134) emits kept fragments as faces
whose carrier is a WINDOWED version of the same carrier � "ASSEMBLE emits
output faces directly, no new surface type". The spline equivalent: a
kept fragment emits as a windowed/sub-surfaced B-spline face (knot
insertion to the trim box) carrying trim loops per the shim's
`TrimmedFace`; `fragment_provenance` (�8.3 identity rows) is reusable
as-is.

### 9.5 Revised estimates (supersedes the �2 table's ranges for these)

| packet | was | now | why |
|---|---|---|---|
| BC-050 | 1,500�4,000 | **800�2,000** | lift arm + contact arm + locus mapping + windowed emission; the splitter itself is reused |
| BC-060 | 800�1,800 | **500�1,200** | route to `classify_from_cells` + the ray-oracle decision + grades |
| BC-070 | 600�1,200 | 600�1,200 | unchanged (wiring; `boolean()` already composes the pipeline) |
| BC-080 | 500�1,200 | 400�1,000 | `SpineCurve` adapters |

BC-030 gains one design option to pre-register: if spline faces can
present an `ImplicitField` view, `cover_branch` consumes them directly
and the certified contact machinery is reusable wholesale; the tracer's
tangent-tube machinery is the fallback. The I1 probe measures both.
