# Boolean buildout assembly map — the spine for S3→S7 execution

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

*Drafted 2026-10-10 from the four-part integration audit (HEAD `cde13ca3`)
and the 2026-10-10 read-only review in `loop/STATE.md`. Governing spec:
`docs/BOOLEAN_CONSTRUCTION_BUILD_SPEC.md` (S0–S9, contracts C1–C4,
§4 outcome test). This map organizes the spec's EXECUTION: the stage DAG,
the contract freeze, the integration steps, the write-set pre-matrix, and
the rigor gates. It follows the spine-workflow guidance in
`loop/ORCHESTRATOR.md` ("The build-spec spine workflow") and adopts the
review's §5.6 scaffolding as gates. Status: **SPINE DRAFT — gates on the
owner decisions in §0.***

*Revised 2026-10-10 by Claude at the owner's direction: (1) every OCC
reference and every volume gate removed (owner directive: no reference
kernel, no volume gate); (2) skeleton-first reordering of the integration
steps (§4); (3) the missing fuse-onto-trimmed-faces step added (IE, the
spec's S6); (4) the trim envelope pre-registered (§7); (5) the seam list
is now the machine-readable map `loop/assembly/mono.yaml`, checked per
ORCHESTRATOR.md "The assembly map". Where this doc and the map disagree on
link status, the checker's output wins.*

---

## 0. Owner decisions gating the spine (nothing below dispatches before these)

1. **Manifest edges**: `truck123d → {truck-shapeops, truck-topology,
   truck-geometry, truck-modeling}`. Verified acyclic (no vendor crate
   depends on truck123d; truck123d/Cargo.toml:37-71). Added once, one
   line each, per the manifest law.
2. **Mode + scope**: `loop/IN_SESSION_EDITS` naming branch
   `session/boolean-construction` (or successor) with scope
   `truck123d, truck-shapeops, truck-evidence, truck-geometry,
   truck-topology, door.py, census_row_driver` for the design-heavy
   steps IB–ID. Mechanical waves (IE fixtures, IF row glue) go to
   packets. Rationale: ORCHESTRATOR "When to use packets instead" —
   design-heavy, cross-crate, exploratory; workers cannot run real rows.
3. **Volume is not a construction gate, and there is no reference
   kernel** (owner-ruled 2026-10-09, restated 2026-10-10): volume is
   computed only when a script asks for it and is never gating, never
   compared to a reference, never part of an outcome predicate.
   `constructs` means the outcome self-checks in §1.

Cheap, unconditional, do first regardless: **SEAM-C** (census fail-open
fix, loop/scripts/census_row_driver.py — orchestrator-owned) and
**SEAM-V** (volume demotion — one catch-arm widening in
bd_bridge.rs:10892-10896 + the canonical fallback; test fixture).

## 1. The scoreboard

- **Two scoreboards, both mechanical:**
  1. **The pipeline level** from `python loop/assembly/check.py mono`
     (ORCHESTRATOR "The assembly map": links at levels 0–5; the pipeline
     is its weakest link).
  2. **The outcome self-checks** (ORCHESTRATOR §8) on each Boolean result:
     - the emitted mesh differs from every operand's mesh (hash);
     - `Solid::try_new` accepts the result (closed, oriented, manifold);
     - face counts move as the row expects (`_fuse_proud`'s tripwire);
     - the result's bbox sits inside the operands' (a cut inside its
       base's box);
     - the row script's own guards pass (`is_valid_shape`).
- **No reference kernel, no volume gate.** The census runs with no
  `reference` (`row_config.reference: null`); `facts_mismatch` against a
  reference file is not a gate for this program. Each milestone is
  rendered with `look` and looked at.
- **Headline rule** (ORCHESTRATOR rule 1): every census/STATE headline
  leads with the pipeline level and rows-constructed-FOR-REAL (verdicts
  backed by the self-checks), never counters. The "7 rows constructed"
  era is over: `match: None` reads **unverified**.
- **Language discipline** (rule 5): no "one packet away", "the last
  piece", "decisive" without a headroom number. A step is a hypothesis
  until its observable has read on real data.

## 2. The stage DAG (what exists, what is missing — audited, file:line at cde13ca3)

```
 corpus row (python, unmodified)
   │  door.py records TreeNode; record-time admission probe (bd_facts)
   ▼
 [A] Operator solids (SolidSpec) ── mesh today via solid_mesh/loft_mesh ──┐
   │                                                                      │
 [B] Extract exact patch rows (extract_local_patches, bd_bridge.rs:12121) │  MESH LEG
   │   provenance vocabulary EXISTS (BoundaryRowProvenance :3704)         │  (works today,
   │   but is DISCARDED at :12145-12152                                   │   but Boolean
   ▼                                                                      │   nodes emit
 [C] ★ STITCHER (S3, missing): patches → truck-topology Solid             │  boolean.a —
   │                                                                      │  bd_bridge.rs
 [D] shapeops boolean (assemble.rs:71) — analytic-only today              │  :12720-12725
   │   D1 lift      recognize_surface refuses splines (assemble.rs:739)   │
   │   D2 contact   no spline arm (contact/mod.rs:276-449)                │
   │   D3 split     no spline arm (split.rs:217-228)                      │
   │   D4 classify  refuses splines (classify.rs:594-597)                 │
   │   D5 assemble  Solid::try_new gates (assemble.rs:117-129)            │
   ▼                                                                      │
 [E] ★ Result Solid → tessellate (truck-meshalgo, EXISTS) → soup ──────────┘
   │
 [F] ★ Probes from result (tree_facts answers face count/validity/volume/bbox)
   │
 [G] census (census_row_driver.py) — fail-open today (match:None → constructed)
```

★ = missing/unwired. The other boxes exist ("landed" = merged, nothing
more); their execution level on the real fixture is what
`check.py` prints, not this diagram.

Not drawn above, and missing: **[D′] Boolean on an already-booleaned
operand.** Mono fuses ~16 tools onto the CUT tub, whose faces are trimmed
spline faces. The lift, contact and `trim_spline_face` (full carrier
rectangle, at most one trace) all have to accept trimmed faces. That is
step IE in §4.

### The 11 seams (the wiring list)

| Seam | Site | Adapter | Size |
|---|---|---|---|
| M manifests | truck123d/Cargo.toml | 4 path-dep lines | ~8 LOC |
| C census honesty | census_row_driver.py:304-307,480-490 | set `LOOK_DUMP_FIXTURES`; `match:None → unverified`; result-vs-operand check | ~30-60 LOC |
| V volume demotion | bd_bridge.rs:10892-10896, canonical fallback | catch `FunnelRefused` budget kinds → `swept_budget_bracket` | ~50 LOC + fixture |
| S3 stitcher | new module (see §3) | provenance propagation; vertex/edge interning from `BoundaryEdgeId`; net→`BSplineSurface<Vector4>`; Face/Shell/Solid; orientation derivation | 1,200-2,000 LOC |
| 0 lift | assemble.rs:739-742 | branch to `recognize_spline_surface` before refusing | 50-150 LOC |
| 1 contact | assemble.rs:87 bypass | call `dispatch_spline_spline_ssi` on recognized pairs; `SplineTrace::from_component_a/b` (split.rs:2814) already exist | 150-300 LOC |
| 2 split | split.rs:217-228 | `SplineTrimmedFace → Face` + `Fragment{origin}` + `FragmentMesh.adjacency` parity graph — NO precedent | 800-1,200 LOC |
| 3 classify | classify.rs:1570-1585, 1787 | build `SplineDecisionTrace` from Curves+mesh; unwrap `Delivered.inside_other` | 400-600 LOC |
| 4 assembly | assemble.rs:117-129 | none new; single-component gate OK for mono (one lobe) | ~0 |
| E emit | bd_bridge.rs:12720/12756/14191 | `boolean_op` → `robust_triangulation` → `Vec<Triangle>`; typed refusals preserved | 200-400 LOC |
| P probes | tree_facts (bd_bridge.rs:8735) | answer from result solid; retires the box-carrier `_n_faces` lie | 200-400 LOC |
| F fuse-on-trimmed | lift + SEAM-1 + `trim_spline_face` (split.rs:3424) | accept faces that already carry trim loops: trace against the trimmed face, re-trim inside existing loops, keep shared edges | 600-1,200 LOC |

This table is mirrored link-by-link in `loop/assembly/mono.yaml`, which is
the authoritative, checkable form.

Row-specific extras: door list-subtract branch (door.py:2649-2656, EC's
12-louvre cut); EC chain depth 5 (`boolean_chain` exists, never exercised
past step 1); drivetrain fold-bracket policy (bd_bridge.rs:10859);
SectionPrism annular caps (NOT needed for mono — holes are sign-flips
today, bd_bridge.rs:12280 — needed for hole-bearing B-rep rows).

## 3. Contract freeze (the shim — BEFORE any parallel work)

Contracts precede concurrency (ORCHESTRATOR spine rule). These types and
signatures freeze first, in ONE amendment, with refusing constructors and
fixture kit; they are the wave base:

1. **`StitchedSolid`** (stitcher output): `truck_topology::Solid` +
   provenance record (which carrier rows, which BoundaryEdgeIds
   consumed, orientation decisions). Owner: the stitcher module (see
   mode decision §0.2 — in-session, landing in truck123d).
2. **`FragmentMesh.adjacency` semantics** for the spline path: the
   parity-graph contract (Flip across trace arcs, Same elsewhere) the
   classifier propagates over. Owner: truck-shapeops/split.rs doc + a
   pinning test in the shim.
3. **`spline_decision_trace(components, mesh) → SplineDecisionTrace`**
   signature (SEAM-3a producer). Owner: truck-shapeops/classify.rs.
4. **Result-mesh interface**: the emit leg consumes
   `ResultGeometry { solid: Solid, triangles: Vec<Triangle> }` — the
   seam between boolean execution and `append_node_mesh`. Owner:
   truck123d/bd_bridge.rs (emit side frozen, producer plugged in IC).
5. **Probe-from-result interface**: `result_facts(solid) → {faces,
   valid, volume_p4, bbox}` consumed by `tree_facts`. Owner:
   truck123d.

## 4. Integration steps (never struck without replacement — review §4, lesson 1)

**Skeleton first** (ORCHESTRATOR "The assembly map" §4): the pipeline runs
end to end on the real fixture by the end of IC, using the crudest
Boolean that works, BEFORE the certified seams are built. Every later
step replaces a link that already executes.

| Step | Content | Falsifiable observable (pipeline level from `check.py`) | Est. |
|---|---|---|---|
| IA | SEAM-C + SEAM-V (+ fixtures env in driver); `mono.yaml` + `check.py` levels 0–2 | re-census re-verdicts the corpus honestly; `unverified` appears; `check.py` prints today's levels (pipeline 0) | 0.5-1 day |
| IB | **S3 stitcher + first `boolean_op` on skin×cavity** | a recorded Solid, OR the first refusing stage with file:line — EITHER IS SUCCESS; L1 (operand B-rep) reaches level 4 | 2-5 days |
| IC | **Skeleton: SEAM-M + SEAM-E + SEAM-P on the fixture**, with the Boolean link filled by whatever executes: `boolean_op` if IB got a Solid, else truck's legacy float `and`/`or` (transversal/integrate/mod.rs:139) on the same stitched operands, panics contained and typed | mono's door emits the RESULT mesh (not `boolean.a`), probes answer from it; the coverage hook + `seam!` probes land; every link on the path reaches level 3; render looked at | 3-5 days |
| ID | SEAM-0/1/2/3: the certified seams REPLACE the skeleton's Boolean link, on the real skin×cavity fixture | the self-checks pass through the certified path; L3–L5 reach level 4 | 1-3 weeks |
| IE | **Fuse onto trimmed faces + the tool operands (spec S6)**: SEAM-F; blister, rim bead, headrests, bosses, rack (all lofts) and the hoop group through the pipeline | the 16-tool fuse and the hoop group construct; `_fuse_proud`'s face-count tripwire sees real counts | 1-2 weeks |
| IF | **mono §4 outcome run** (BC-090 re-run, orchestrator, 120s cap, 2 runs, no reference) | `constructed` with every self-check passing and pipeline level 5; render looked at | 1-2 days |
| IG | EC wave (chains depth 5, list-subtract, dzus fold) | EC self-checks at the 120s cap | 1-2 weeks |
| IH | corpus wave (mono-class rows: airbox, sidepods, details, cockpit, drivetrain) | rows-constructed-for-real count rises, per-row verdicts at 120s | 1-2 weeks |
| II | hypercar family (admission lifts + rational-patch flux) | per §8 | 2-6 weeks |

Rolling dispatch applies (author the next wave while workers run); the
wave is a bookkeeping boundary, never a barrier.

## 5. Write-set pre-matrix (parallelism plan)

| Unit | Files | Parallel with |
|---|---|---|
| Stitcher (IB) | truck123d (new module), Cargo.toml | IC adapters (shapeops files) — contract via shim |
| SEAM-0/1 | assemble.rs, contact/mod.rs, recognize.rs | SEAM-2 (split.rs), SEAM-3 (classify.rs) — file-disjoint; shared types frozen in shim |
| SEAM-2 | split.rs | SEAM-3 only through `FragmentMesh` (frozen §3.2) |
| SEAM-3 | classify.rs | — |
| SEAM-E/P (IC skeleton) | bd_bridge.rs, new `construct/` module | serialized after SEAM-V and the stitcher's provenance plumbing (all three touch bd_bridge.rs: one unit at a time, in that order) |
| Driver/census | loop/scripts | always parallel-safe |

Rule: when two parallel units must call each other's new functions, the
entry-point signature is frozen IN BOTH texts (amendments-parallelize
rule). bd_bridge.rs is the serialization bottleneck — one truck123d
amendment per step, never two concurrent.

## 6. Rigor gates (enforcement — the anti-island scaffold, review §5.6 + ORCHESTRATOR)

0. **The assembly map governs** (ORCHESTRATOR "The assembly map"): every
   step declares the `mono.yaml` links it moves and its target level;
   landing requires the checker to show the target reached and no link
   regressed. Until `check.py`'s gates exist, the orchestrator applies
   them by hand and says so in the ledger note.
1. **Five-section packets** for every row-targeted step; claim in gap
   units (rows-constructed-for-real, census verdicts), one observable
   per link, pre-registered outcome table, real-data run inside the
   adjudication.
2. **Production-path or it didn't land**: every step names the
   production call site it wires; observable comes from that site. A
   `pub fn` with no non-test caller at merge time = the island class —
   verify fails it unless the packet declares `island: true` and names
   its wiring step.
3. **Fixture-coverage gate**: the dumped real skin×cavity pair runs
   under coverage (`cargo llvm-cov`, quick profile) at each merge of
   IB–ID; the merged diff must execute on that fixture. Synthetic
   fixtures prove wiring; the real fixture proves geometry.
4. **Ledger effect fields**: every LEDGER row for a step records
   `predicted_delta` / `observed_delta` (gap units) / `broken_link`.
   Zero-effect steps are filed MEASURED-FALSIFIED, not "progress".
5. **Census integrity**: census tree contains the steps under test
   (`merge-base --is-ancestor` per packet); expected diag lines present;
   `unverified` is never reported as `constructed`.
6. **Stopping rule + budgets**: per line of attack, a packet budget
   written when the line opens; two consecutive zero-Δ packets with no
   in-table explanation suspends the line pending a re-diagnosis
   half-page in STATE.
7. **Cost-model law** for every perf-motivated packet: `per-op cost ×
   op count = predicted wall`, the falsifying counter named, 60s
   instrumented probe on the pathological fixture before landing.
8. **120s cap doctrine**: no 600s+ row runs; verdicts are
   constructed / typed-located-refusal / ceiling (ceiling = measured
   result → the speed queue).
9. **One-verify amendment**: scoped checks between merges
   (`cargo check -p` + the step's tests + neighbor suites); the full
   verifier once at program end. Never loosen a gate to get green.
10. **STATE discipline**: OUTCOME block first, rewritten last, checked
    against `slot_status.py`; commit messages carry reasoning.

## 7. Pre-registered outcome tables (the two that matter most)

**IB (stitcher + boolean_op):**
- Solid comes out → run the self-checks on it, render it, proceed to IC
  with `boolean_op` as the skeleton's Boolean link.
- `Solid::try_new` refuses (NotClosedShell/NotConnected/NotManifold) →
  the stitcher's interning/orientation is the defect; fix in-session,
  same day.
- shapeops refuses at the lift (expected first run) → SEAM-0 is the
  next edit; the refusal text names the site — this is SUCCESS for IB's
  observable, not a failure.
- A panic (ZeroRange-class, BC-050's booked limits) → the conditioning
  population is real; scope the fix, do not widen tolerances.

**IC (skeleton):**
- The door emits a result mesh that passes the self-checks → proceed to ID.
- The legacy float Boolean returns `None` or panics on skin×cavity → record
  the failing face pair; it is the same intersection ID must solve. The
  skeleton then emits a typed refusal for this node, and the other links
  still reach level 3 on a simpler real pair from the row.

**ID (certified seams on the real pair):**
- The cut passes every self-check through the certified path → proceed
  to IE.
- Passes `Solid::try_new` but the render shows kept and discarded regions
  swapped, or the bbox check fails → orient/flip defect in SEAM-2 or the
  stitcher (the assembler's flip-toward-empty logic, assemble.rs:994).
- **Expected first break: a trace outside `trim_spline_face`'s envelope.**
  The envelope admits, per face, no trace, ONE open trace running
  boundary-to-boundary, or ONE closed interior trace; any other locus
  refuses (split.rs:3410-3424). The real mono data showed 302
  interior-open components across 159 pairs (pre-BC-030 producer; recount
  first). So: count traces per face and the interior-open share on the
  fixture before writing SEAM-2. If faces carry several traces, or traces
  end inside the face, extending the envelope is the work item, not an
  adapter detail.
- Tracer unresolved on real curves (the 36 seed-refused class) →
  policy decision per pair class; gauge-rotation probe may be
  re-proposed WITH this outcome link (it was suspended without one).
- Trim non-terminates / open-curve loops → BC-050's booked limits are
  the work item; the pair fixture isolates it (rule 7).

**IE (fuse onto trimmed faces):**
- A tool's contact with the cut tub crosses an existing trim loop →
  SEAM-F must intersect the new trace with the existing loops; expect
  this on the rim bead, which runs along the cockpit opening.
- `_fuse_proud` raises "a survival-cell body is buried inside the tub" →
  the face count did not grow: a tool was classified fully inside, or the
  fuse fell back to a no-op. Check that tool's contact components first.

## 8. Theory ledger

**IA–IH (mono + EC + mono-class rows): NO new theory.** The four landed
islands pass their own fixtures; the work is adapters within frozen
contracts, plus extending the trim envelope (§7, ID/IE), which is
engineering, not theory. Soundness gates are `Solid::try_new` + the
assembler's existing invariants + FS §1.1 validity. The theory questions
are settled (T1–T9 delivered; D7 verdict shape landed).

**II (hypercar rotational carriers + nose/power_unit/corners): ONE
theory-adjacent obligation** — rational-weight patch flux in the
certified funnel (`cell_flux_exact` over `w(u,v) ≠ const` patches). The
substrate is landed and audited (ADM lemma wave L1–L5, Theorem D
reciprocal-power bounds, gap register §1); the work is the soundness
DEMONSTRATION on real cylinder/cone pairs plus solver wiring. Budget it
as its own wave (2-6 weeks); it does not gate mono/EC. (Note: this
obligation serves the volume funnel, which no longer gates construction.
Re-check whether hypercar rows need it at all once volume is off the
construction path.)

Everything else that looks like theory is engineering within landed
theory: hierarchical exclusion (interval-separation certificates,
TOPO-ATLAS-A1 pattern), FragmentMesh parity (T-notes verified-partition),
chain margins (2A.7, implemented), coverage bookkeeping (BC-077).

The P3b certified-length rework remains STRUCK (serves the volume
certificate, which is not a goal).
