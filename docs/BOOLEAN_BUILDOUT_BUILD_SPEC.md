# Boolean buildout build spec — packet decomposition for S3→S7

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

*Drafted 2026-10-10. Governing spec: `docs/BOOLEAN_CONSTRUCTION_BUILD_SPEC.md`
(S0–S9, contracts C1–C4, §4 outcome test — unchanged and still normative).
Stage DAG, seam audit, and rigor gates: `docs/BOOLEAN_BUILDOUT_ASSEMBLY_MAP.md`
(this spec implements its §4 integration steps as packets). All file:line
anchors audited at HEAD `cde13ca3`. Status: **BOOKED — gates on the owner
decisions in the map's §0 (manifests, mode/scope, volume-not-gating).***

*Revised 2026-10-10 by Claude at the owner's direction: no OCC reference
and no volume gate anywhere (outcomes are the map's §1 self-checks);
skeleton first (new BO-035 runs the pipeline end to end before the
certified seams); new BO-055 for the fuse onto trimmed faces (the
spec's S6, previously missing); the trim envelope pre-registered in
BO-050; every packet declares its `loop/assembly/mono.yaml` links and
target level.*

---

## 1. The packet graph

```
 BO-010 honest verdicts + mono.yaml/check.py ─┐ (parallel-safe)
 BO-020 contract shim ── BO-030 stitcher (IB) ── BO-035 SKELETON (IC):
                                                 emit + probes + whatever
                                                 Boolean executes
                                                      │  pipeline runs end to end
                         BO-040 lift+contact ── BO-050 split ── BO-060 classify
                         (SEAM-0/1)             (SEAM-2)        (SEAM-3) + door list-subtract
                         └──────── certified path REPLACES the skeleton's Boolean (ID) ───┘
                                                      │
                                   BO-055 fuse onto trimmed faces + tool operands (IE)
                                                      │
                                   BO-070 mono §4 (orchestrator run, not a packet) (IF)
                                                      │
             BO-080 EC wave ──── BO-090 corpus wave ──── BO-100 hypercar family
```

**Dispatch mode.** BO-030/035/040/050/055 are design-heavy and
cross-crate: in-session per ORCHESTRATOR ("When to use packets instead")
under the map's §0.2 scope. BO-010, BO-020, BO-060 are mechanical once
contracts freeze: worker-dispatchable. BO-080+ are packet waves.
bd_bridge.rs is the serialization bottleneck: **never two concurrent
units editing it.** Order of its edits: BO-010 (SEAM-V), BO-030
(provenance plumbing), BO-035 (emit/probes), then BO-080+.

**Every packet declares** `links: [...]` (IDs from
`loop/assembly/mono.yaml`) and `target_level`, per ORCHESTRATOR "The
assembly map". The levels named in each done-when below are those
targets.

**Rolling rule.** Author the next packet while one runs; a wave is a
bookkeeping boundary, never a barrier (ORCHESTRATOR, session 50).

---

## 2. The packets

### BO-010 — Honest verdicts (SEAM-C + SEAM-V, condensed)

**Why.** The census fails open (`match: None → constructed`,
census_row_driver.py:482-490; all SWEEP-WIRED constructed rows have
`operands: []`) and the volume probe refuses mono/airbox-class rows
through the funnel arm's incomplete demotion (bd_bridge.rs:10892-10896
catches only `BudgetExhausted`; `FunnelRefused(BudgetExceeded)`
→ `swept_refusal_to_refusal`:11139 → retired `deviation_uncertified`).
Both fixes are small, file-disjoint, and unblock every later observable.

**Write set:** `loop/scripts/census_row_driver.py`,
`truck123d/src/bd_bridge.rs`, `truck123d/tests/bo010_honesty.rs` (new),
`loop/results/BO-010.json`.

**Implementation.**
1. Driver: set `LOOK_DUMP_FIXTURES` to a per-run temp dir in
   `probe_row`'s `extra_env` (:304-307) so door.py:5126-5170 emits
   operand STLs + hashes; `derive_verdict`: `match: None → unverified`
   (:480-490); extend the operand dump past the first boolean
   (`_find_first_boolean`, door.py:5099) to all boolean operands
   (door-side, door.py is in the scope's read/write by the map §0.2).
2. Kernel: widen the funnel arm's catch —
   `SweptAdmissionRefusal::FunnelRefused(kind ∈ {BudgetExceeded,
   RefinementBudgetExceeded, RationalFluxInconclusive}) → swept_budget_bracket(boolean)`
   (the mixed arm's proven pattern, :10903-10910); same demotion at the
   canonical-arm fallback the review flagged. Do NOT touch the
   marshalling functions (`boolean_volume_refusal_to_refusal_spent`
   :10303) — lpadm_loft_admission.rs:339-378, lp_mono_budget1.rs:147-186,
   lp_ratflux_diag1.rs:216-241 pin them.

3. Map: write `loop/assembly/mono.yaml` (links from the map's §2 seam
   table) and `loop/assembly/check.py` for levels 0–2 (static), per
   ORCHESTRATOR "The assembly map".

**Done-when.** Driver: `unverified` verdict appears for operand-less
runs; rear_wing re-verdicts honestly. Census runs pass no `reference`.
`check.py mono` prints the current levels (expected: pipeline level 0).
Kernel: real-geometry loft×loft
budget-exhausted fixture returns a coarse bracket through `tree_facts`
(never `deviation_uncertified`); bc076_wiring suite stays green.
**Observable on real data (orchestrator):** mono + airbox re-run at the
120s cap → real verdicts (constructed-with-honest-mesh or a located
refusal), recorded in loop/results/.

### BO-020 — Contract shim (the freeze)

**Why.** Contracts precede concurrency (ORCHESTRATOR spine rule). Four
seam types must freeze before BO-030..060 build against them.

**Write set:** `truck-shapeops/src/boolean/{split,classify}.rs` (signatures
+ pin tests only), `truck123d/src/bo020_shim.rs` (new types),
`truck123d/tests/bo020_shim.rs`, `truck-shapeops/tests/bo020_shim.rs`.

**Frozen contracts.**
1. `StitchedSolid { solid: Solid<Point3,Curve,Surface>, provenance:
   StitchProvenance }` — stitcher output; `StitchProvenance` names
   consumed `BoundaryEdgeId`s and per-face orientation decisions.
   Refusing constructor: a solid failing `Solid::try_new` gates
   (solid.rs:18-31) cannot be built.
2. `FragmentMesh.adjacency` parity semantics PINNED (doc + test):
   `AdjacencyParity::Flip` across trace arcs, `Same` elsewhere — the
   classifier's propagation contract (classify.rs).
3. `spline_decision_trace(components: &[SplinePairComponent], mesh:
   &FragmentMesh) -> Result<SplineDecisionTrace, LocatedRefusal>` —
   signature only; body lands in BO-060.
4. `ResultGeometry { solid: Solid, triangles: Vec<Triangle> }` — the
   emit leg's input; fixture kit provides a hand-built two-faces-and-a-
   cut solid (copy interior_loop.rs:108-147) so BO-060 builds without
   the pipeline.
5. `result_facts(&Solid) -> ResultFacts { faces, valid, bbox }` — the
   probe interface. Volume is computed only when a script asks for it,
   through a separate call, and never feeds a verdict.

**Done-when.** Types + refusing constructors + fixtures compile and
test; both neighbor suites (bc050_trim, bc060_decision) green. This is
the wave base.

### BO-030 — Operand stitcher (S3 / IB — the falsifiable step)

**Why.** The extractor produces exact, closed tensor-Bernstein 2-cycles
for every mono carrier with a sewing-grade provenance vocabulary
(`BoundaryRowProvenance`/`BoundaryEdgeId`, bd_bridge.rs:3704-3715) — and
discards it (:12145-12152). No truck-topology Solid is ever built
(no manifest edge, truck123d/Cargo.toml:37-71).

**Write set:** `truck123d/Cargo.toml` (+4 lines: shapeops, topology,
geometry, modeling — acyclic, map §0.1), `truck123d/src/stitch.rs` (new),
`truck123d/src/bd_bridge.rs` (provenance plumbing only),
`truck123d/tests/bo030_stitch.rs`.

**Implementation plan against existing code.**
1. Stop discarding provenance: Loft/Member/Prism/TrimPrism/SectionPrism
   arms of `extract_local_patches` (:12121-12288) return
   `(Vec<Patch>, Vec<BoundaryRowProvenance>)`; wrappers thread it.
2. Convert each `VolumeRow` net → exact `BSplineSurface<Vector4>`
   (Bernstein net = clamped B-spline; the `SplineFaceCarrier` form,
   spline_carrier.rs:61-103). Rational rows pass weights verbatim.
3. Intern vertices/edges from shared `BoundaryEdgeId`s (pointer-identity
   rule, vertex.rs:90-92; τ_col = 0.1mm per D4). Split closed rings into
   ≥2 edges (self-loop hazard, interior_loop.rs:102-107).
4. `Face` per patch via the bc060 pattern (bc060_decision.rs:65-80);
   `Face::invert()` on negative orientation (interior_loop.rs:123);
   **derive per-face orientation from loop winding** — spline-loft rows
   are orientation-nominal (+1, bd_bridge.rs:4031), never trusted.
5. Caps: planar quads/fans (`loft_cap_row` :11341, `loft_cap_fan`
   :11382); degenerate fan apex = repeated vertex handling.
6. `Shell` → `Solid::try_new` (the P1 gate); refuse located on
   non-planar cap / unsewn edge.
7. Scope guard: mono needs Box/Loft only (its tree has zero other
   carriers — audited); implement those two first, other carriers
   follow the same pattern in BO-090.

**Five sections (row-targeted — the map's §7 table governs).** Claim:
skin×cavity stitched solids enter `truck_shapeops::facade::boolean_op`
(facade.rs:262) and the call records a Solid OR a located refusal with
file:line. Observables: `Solid::try_new` gate result per operand;
boolean_op's first refusal site. Outcome table: map §7 (IB).

**Depends:** BO-020. **Mode:** in-session (design-heavy).
**Links:** L1-operand-brep → level 4 (`post`: `Solid::try_new` accepts each
operand; face count = extracted patch count; render looked at).
**Done-when:** the real dumped skin×cavity pair stitches into two valid
solids, and boolean_op's verdict (Solid, or first refusing stage with
file:line) is recorded in probe_out/ as the IB artifact.

### BO-035 — The skeleton (IC): the pipeline runs end to end

**Why.** Skeleton first (ORCHESTRATOR "The assembly map" §4). Before any
certified seam is built, the door must execute a Boolean on stitched
operands and emit THAT result, so every later packet replaces a link
that already executes, and the first real-data failure shows up in days.

**Write set:** `truck123d/src/construct/` (new module: execute, emit,
probes), `truck123d/src/bd_bridge.rs` (the three emit arms + `tree_facts`
call-outs only), `truck123d/tests/assembly_mono.rs` (the real fixture
test from `entry`), the `seam!` probe macro + the coverage hook.

**Implementation.**
1. **Execute.** For each Boolean node: stitch operands (BO-030), call
   `boolean_op`; if it refuses, fall back to truck's legacy float
   `and`/`or` (transversal/integrate/mod.rs:139; cut = `and(a, b.not())`)
   on the same solids, with panics contained and turned into a typed
   refusal naming the face pair. Record which executor ran.
2. **Emit (SEAM-E, bd_bridge.rs:12720/12756/14191).** Replace the
   `boolean.a` arm in `append_node_mesh`, `append_node_mesh_cached` and
   `collect_node_payloads`: tessellate the result via `truck-meshalgo`
   (`robust_triangulation`, tessellation/mod.rs:167) →
   `PolygonMesh.to_polygon()` → `Vec<Triangle>`. Placements are baked by
   `place_row` (:11207); match the world-space convention. Refusals stay
   typed.
3. **Probes (SEAM-P, `tree_facts` :8735-8780).** Implement `result_facts`;
   answer face count / validity / bbox from the result solid, so
   `is_valid_shape` and the `_n_faces` tripwire (mono_tub.py:685-722)
   answer truthfully with zero corpus changes.
4. **Instrument.** Land the `seam!` probe (feature `assembly-probe`) at
   each map link and the coverage hook on `assembly_mono.rs`, so
   `check.py` can report levels 3–4.

**Links:** L2-boolean, L6-emit, L7-probes → level 3; pipeline level ≥ 3.
**Done-when:** on the real skin×cavity fixture, the door emits a mesh that
is not `boolean.a`'s, the self-checks run (pass or a named failure), and
the render is looked at. If neither executor produces a solid, the
skeleton emits the typed refusal and the links still reach level 3 on a
simpler real pair from the row.

### BO-040 — Lift + contact seams (SEAM-0/1)

**Write set:** `truck-shapeops/src/boolean/assemble.rs`,
`truck-evidence/src/contact/mod.rs`,
`truck-shapeops/tests/bo040_lift_contact.rs`.

**Implementation.**
1. SEAM-0: at the lift (assemble.rs:739-742), before refusing
   `Unrecognized`, branch to `recognize_spline_surface`
   (recognize.rs:367-391); `Ok(carrier)` diverts the face into the
   spline sub-pipeline. A code branch, not a type conversion.
2. SEAM-1: a spline×spline branch after the broadphase that calls
   `dispatch_spline_spline_ssi` (spline_pair.rs:205) directly —
   bypassing `contact()`'s canonical-only `BoundedStratum` vocabulary —
   and maps `SplinePairOutcome::Curves` to per-side `SplineTrace` via
   the EXISTING adapters (`SplineTrace::from_component_a/b`,
   split.rs:2814-2835). `Unresolved`/`Refused` propagate typed. The
   tracer backend self-registers from truck123d (lib.rs:121) — already
   satisfied in any process linking the pyd.

**Depends:** BO-020 (types), BO-030 (real operands to test on).
**Done-when:** the real pair's 123 seed-certified contact components
trace through the production path (`SplinePairOutcome::Curves`, node
counts recorded); mixed spline×analytic pairs refuse typed with a named
site (explicitly out of scope — the corpus's first cuts are
spline×spline).

### BO-050 — Split adapter (SEAM-2 — the no-precedent adapter)

**Write set:** `truck-shapeops/src/boolean/split.rs`,
`truck-shapeops/tests/bo050_split_wiring.rs`.

**Implementation.** `SplineTrimmedFace → Face<Point3,Curve,Surface>`:
carrier → `Surface::BSplineSurface`; `SplineTrimEdge.world` →
`Curve::BSplineCurve`; loops → `Wire`s with SHARED `Vertex` handles
(honoring `seam_pairs` + `uv_window`, split.rs:2913-2933); then
`Fragment{origin}` and a fabricated `FragmentMesh` whose `adjacency`
parity graph flips across trace arcs (the BO-020-pinned semantics).
Single-shell guard respected (assemble.rs:79-83).

**Pre-registered outcome table.** (a) Wires close and faces build →
proceed. (b) `Wire::is_closed` fails on real loops → the trace's
loop-closure data (terminals, closed flag) is the defect — diagnose on
the pair fixture, do not widen tolerances. (c) Faces build but
`shell_condition ≠ Closed` → orientation/seam handling in BO-030's
interning is implicated; attribute via the provenance record.
(d) `ConstraintInsertionIncomplete`-class failures arrive at BO-070's
tessellation, not here — note and defer. (e) **Expected first break:
a trace outside `trim_spline_face`'s envelope** (split.rs:3410-3424:
per face, no trace, ONE open boundary-to-boundary trace, or ONE closed
interior trace; anything else refuses). Before writing the adapter,
count traces per face and the interior-open share on the real fixture
(the pre-BC-030 producer showed 302 interior-open components across 159
pairs; recount). If faces carry several traces or traces end inside the
face, extending the envelope is this packet's main work, and its LOC band
grows.

**Depends:** BO-020, BO-040 (trace input). **Links:** L4-trim → level 4.
**Done-when:** the real pair's traced loops split every touched face
into ≥ 2 fragments (the link's `post`), recorded per face by the `seam!`
probe; the fragment render is looked at.

### BO-055 — Fuse onto trimmed faces + tool operands (IE; the spec's S6)

**Why.** Previously missing from this plan. Mono fuses ~16 tools onto the
CUT tub, and the hoop group fuses two stays onto the hoop. After the cut,
the tub's faces are trimmed spline faces. The lift, the contact branch
and `trim_spline_face` (full carrier rectangle, at most one trace) all
assume untrimmed faces.

**Write set:** `truck-shapeops/src/boolean/{assemble,split}.rs`,
`truck123d/src/construct/`, `truck-shapeops/tests/bo055_trimmed.rs`,
`truck123d/tests/assembly_mono.rs` (extended to the fuse chain).

**Implementation.**
1. Lift and contact accept faces with existing trim loops: trace against
   the carrier, then clip the traces to the face's trim region.
2. Trim inside existing loops: a new trace that meets an existing loop
   splits that loop; shared edges stay shared across both operands.
3. Tool operands: blister, rim bead (`swept_plate`), headrest shoulders,
   bosses and rack (`blade_member`), hoop (`blade_path`) and stays are all
   lofts in the door's recording; stitch them via BO-030 and run each fuse
   through the pipeline. `mirror_y` flips orientation (check face
   orientation after mirroring).
4. The 16-tool fuse runs as a sequential fold first. T6 batching is a
   later optimization, not a dependency.

**Pre-registered outcomes.** (a) The rim bead's contact crosses the
cockpit-opening trim loop → step 2 is exercised; expect it here first.
(b) `_fuse_proud` raises "a survival-cell body is buried inside the tub"
→ the face count did not grow: a tool was classified fully inside, or
its contact was lost; check that tool's contact components. (c) A tool
fails `Solid::try_new` before the fuse → BO-030's interning on that
carrier shape.

**Links:** L8-fuse-on-trimmed → level 4. **Done-when:** the 16-tool fuse
and the hoop group construct on the real row; every self-check passes;
`_fuse_proud`'s tripwire sees real counts; the render is looked at.

### BO-060 — Classify wiring + door list-subtract (SEAM-3 + D4)

*Revised: D2 (emit) and D3 (probes) moved to BO-035, the skeleton, so the
pipeline emits real results before the certified seams exist. They stay
below for reference; build them in BO-035, not here.*

Two file-disjoint deliverables (D1, D4), consumers of frozen contracts;
one worker (or one in-session pass). Gated independently; either can
SPEC_GAP without blocking the other.

**Write set:** `truck-shapeops/src/boolean/classify.rs`,
`truck123d/src/bd_bridge.rs`, `corpus/ttc/door.py`,
`truck123d/tests/bo060_consumers.rs`, `truck-shapeops/tests/bo060_classify.rs`,
`loop/results/BO-060.json`.

**D1 — classify wiring (SEAM-3, classify.rs).** Implement
`spline_decision_trace` (BO-020 signature): components → seeds via
`seed_admissibility`/`transversal_minor` (classify.rs:1440/:1411),
boxes from `SplinePairNode.certified_box` (spline_pair.rs:63-71),
per-adjacency `ContactOrder`s. Route the classify stage through
`classify_spline_pair` (classify.rs:1782) when the mesh is spline-
origin; unwrap `Delivered.inside_other` into the
`FragmentClassification` `decide_and_assemble` consumes
(assemble.rs:926-934, 984); map `LocatedRefusal` → typed refusal.

**D2 — emit (SEAM-E, bd_bridge.rs:12720/12756/14191).** Replace the
`boolean.a` arm in `append_node_mesh`, `append_node_mesh_cached`, and
`collect_node_payloads`: execute via the wired pipeline → tessellate
via `truck-meshalgo` (`robust_triangulation`, tessellation/mod.rs:167 —
CDT + parity flood over trim loops, triangulation.rs:10645) →
`PolygonMesh.to_polygon()` → `Vec<Triangle>` soup → extend. Keep
`dispatch_boolean` for the class consult; refusals stay typed
(:37370). Placements already baked by `place_row` (:11207) — match the
world-space convention.

**D3 — probes (SEAM-P, bd_bridge.rs tree_facts :8735-8780).** Implement
`result_facts` and answer face count / validity / bbox from the
constructed solid when the root is a boolean with a realized result.
Consumers (`is_valid_shape`, the `_n_faces` tripwire,
mono_tub.py:685-722) then answer truthfully with ZERO corpus changes.
`.volume` is computed only on request and never feeds a verdict (map
§0.3).

**D4 — door list-subtract (door.py:2649-2656).** `cut`/`intersect` with
a list operand folds to sequential same-mode booleans (the wheels.py
guarded idiom, wheels.py:177-193, is the precedent — here unguarded at
the door level so EC's 12-louvre cut records as a chain). Door-side
only; kernel sees an ordinary chain.

**Depends:** BO-020; D1 additionally BO-050 and the BO-035 skeleton for
its REAL-data done-when (synthetic-fixture green is LOCAL_GREEN, not
DONE — ORCHESTRATOR wave rule).

**Links:** L5-classify → level 4. **Done-when (real data).** On the
skin×cavity fixture, through the certified path that replaces the
skeleton's Boolean: the result passes every self-check (map §1: not an
operand's mesh, `Solid::try_new` ok, bbox inside the base's, the row's
guards); classify's delivered grades are ledgered; the render is looked
at. On the corpus: EC's cut-4 records as a 12-step chain (record-time
probe list).

### BO-070 — mono §4 outcome test (orchestrator run, NOT a worker packet)

The §4 run at merged HEAD (BC-090's machinery, 120s cap, 2 runs,
determinism, **no `reference` passed**). Gates:
- the census tree contains BO-010..060 and BO-055 (`merge-base
  --is-ancestor` each);
- `check.py mono` prints pipeline level 5;
- expected seam-probe records present;
- verdict `constructed` with every self-check passing (map §1): result
  mesh hash differs from every operand's, `Solid::try_new` ok on both
  solids, `_fuse_proud`'s face-count tripwire passes, bboxes inside the
  operands', `is_valid_shape` passes;
- the render is looked at (cockpit opening, rim, bosses, hoop present).

No volume value and no reference kernel enters the verdict. Failure modes
are pre-registered in the map's §7 tables. On pass: BC-090 flips DONE,
mono ships.

### BO-080 — EC wave (packet)

EC through the wired pipeline: chain depth 5 (`boolean_chain`,
bd_bridge.rs:9818 — exercised past step 1 for the first time; per-step
margin ledger names failing steps), dzus 25-fold (T6 batching may
collapse it — the `BatchPlan` machinery is landed, :9960-10019),
tessellation hardening for thin trimmed faces (the S7 named risk,
`ConstraintInsertionIncomplete`) if BO-070's precedent shows it.
Write set: bd_bridge.rs, split.rs (hardening only),
`truck123d/tests/bo080_ec.rs`. Done-when: EC §4 at the 120s cap with
honest verdicts; per-step chain ledger recorded.

### BO-090 — Corpus wave (mono-class rows, packets)

Row-glue packets (BC-105 pattern) + carrier completion: stitcher arms
for Cylinder/Prism/SectionPrism/Lathe (mono only needed Box/Loft) —
reuse note: verified 2026-10-10 that truck-modeling has no loft builder
(`multi_sweep`/`closed_sweep` are Wire-level trait methods), so the
loft class genuinely needs patch-row stitching; but Box/Cylinder/
prism-class operands may build via truck-modeling's `primitive`/`extrude`
builders (extrude.rs:758, primitive.rs:195) instead of patch conversion
where the carrier semantics match exactly,
SectionPrism annular caps (hole wires, `Face::try_new` multi-wire,
face.rs:29-44 — replaces the sign-flip representation :12280), prism
conic-ring extraction (the hypercar/interior refusal: route
`spline_prism_sections`' conic refusal, :3074-3084, through the landed
rational fallback pattern :12154-12162), mixed funnel×canonical routing
(hinge/details class: admit via `admit_swept_pair` when
`node_box_patches` refuses, :9186), drivetrain fold-bracket policy
(honor the "P4 reported, never gating" contract at :10859 instead of
refusing). Rows: airbox, sidepods×2, details, cockpit, drivetrain,
nose, power_unit, suspensions. Done-when: rows-constructed-for-real
count rises with per-row honest verdicts at the 120s cap.

### BO-100 — Hypercar family (separate wave family)

Admission lifts + the ONE theory-adjacent obligation: rational-weight
patch flux in `cell_flux_exact` over `w(u,v) ≠ const` patches —
substrate landed and audited (ADM L1–L5, Theorem D; gap register §1);
the work is the soundness demonstration on real cylinder/cone pairs +
wiring. Its own wave, budgeted 2-6 weeks, does NOT gate mono/EC. Plus
door-side row glue (`E_NOT_A_KERNEL_ROW` class) and §4b degenerate fan
cap. Sized by the post-BO-090 re-census.

### The perf line (parallel, never gating construction)

The membership speed queue (16 rows >120s; mono membership 55.3s:
classify_point 12.24s + cell_flux 12.21s on a FLAT cover, no cell-level
hierarchy) proceeds as its own packet family (BC-081 as authored):
cell-tree hierarchical exclusion on certified parent separation +
cover parallel-width measurement + classify_point cost attribution.
Every packet carries the cost-model law (`per-op cost × op count =
predicted wall`, falsifying counter named). Note: with volume off the
construction path (BO-010), this line gates RENDER WALL TIME for the
ceiling'd rows, not construction correctness.

---

## 3. Verification plan

- **Between merges:** `cargo check -p <affected>`, the packet's tests,
  neighbor suites named per packet; fixture-coverage gate (map §6.3)
  for IB–ID merges.
- **Once at program end:** the full verifier at composed HEAD
  (one-verify amendment).
- **Every packet:** anchors re-run at dispatch (`gen_packet --check` +
  `packet_lint`); census-tree ancestor checks for any §4-class run.
- **STATE:** OUTCOME block first; rewritten last; checked against
  `slot_status.py`.

## 4. Budget summary (LOC, incl. tests — map §2 band)

| Packet | Band |
|---|---|
| BO-010 | ~150 |
| BO-020 | ~300 |
| BO-030 | 1,200–2,000 |
| BO-035 (skeleton: execute, emit, probes, `seam!`, coverage hook) | 600–1,000 |
| BO-040 | 200–450 |
| BO-050 | 800–1,200 (more if the trim envelope must grow; outcome (e)) |
| BO-055 (fuse onto trimmed faces + tool operands) | 600–1,200 |
| BO-060 (classify + list-subtract; emit/probes moved to BO-035) | 500–800 |
| BO-080/090 | 1,500–3,000 |
| BO-100 | 2,000–4,500 |
| **Total** | **≈ 7,500–14,500** |

The risk mass is not LOC: it is BO-050's adapter meeting real curves
(the trim envelope, outcome (e)), BO-055's fuse onto trimmed faces, and
BO-100's rational-flux obligation (which serves the volume funnel; check
whether it is still needed once volume is off the construction path).
Everything else is bounded by named precedents.
