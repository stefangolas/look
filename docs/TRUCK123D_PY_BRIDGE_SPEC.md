# Truck123d Python Bridge — Build Spec (PB program)

> **Historical — program landed or suspended (2026-10-14 markdown audit).** Every packet this doc booked is now DONE or SUSPENDED in `loop/PACKETS.jsonl` (suspended rows are held behind `docs/CSG_REALIZATION_BUILD_SPEC.md`). It is kept because code, tests or scripts cite it. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

**Status:** proposed packet program, written this session. Scope: a
build123d-shaped Python API over the landed kernel, **scoped to the three
showcase models** (waterslide, teapot, amphora). This spec covers
everything needed for a drop-in-flavored competitor *except booleans* —
booleans root in
[`CERTIFIED_INTERACTION_ENGINE_SPEC.md`](CERTIFIED_INTERACTION_ENGINE_SPEC.md)
(the BIE program) and are a deliberate non-goal here.

Companion docs: `CONSTRUCTIVE_GEOMETRY_PLAN.md` (sweep core),
`CERTIFIED_CONSTRUCTION_BUILD_SPEC.md` (loft/blend/shell — consumed, not
duplicated), `BREP_GENERATION_API.md` (landed facade). House rule: every
tree claim below was verified by command this session; re-derive before
quoting in a packet.

## 1. Framing

The bridge is a **naming + semantics table with zero geometric content**,
exactly the doctrine the landed Rust facade already follows
(`truck-shapeops/src/facade.rs` header: "Python selectors are NOT part of
the facade (booked with the pyo3 program)"). This program is that booking.
Three layers, each independently testable:

```
Python (build123d-shaped: BuildPart/BuildSketch sugar, selectors, primitives)
   ↕  pyo3 (Outcome → typed exception; tables → dataclasses)
Rust client layer (selectors-lite, sketch arcs, concave caps, assembly emitter)
   ↕  (existing)
kernel (facade + constructive + certified, landed)
```

**Portability contract:** every model is a serde data table
(`showcases/tables/*.json`) interpreted by a thin builder. The Python side
consumes the same tables. A model built from Python must produce a
byte-identical report JSON to the same table built from Rust — this is the
drop-in claim made testable.

## 2. Substrate audit (verified by command this session)

| Need | Status | Anchor |
|---|---|---|
| Fluent selectors over live topology | **ABSENT** — the facade doc explicitly books selectors to this program | `truck-shapeops/src/facade.rs:10`; iteration substrate EXISTS: `face_iter`, `absolute_boundaries`, edge census pattern (`spine_sweep_conformance.rs:52`), `solid_bounding_box` (`cad.rs`) |
| Edge identity machinery | **LANDED** — reuse, do not duplicate | `truck-topology/src/entity_id.rs`: `EntityId`, `Op`, `OpKind`, and a `Selector` primitive (`sel(base, selector)` :176) — PB-001 must consume this vocabulary |
| Sketch arcs in profiles | **PARTIAL** — `arrange.rs` `Carrier2D` is `Line | CircleCarrier` (:682), and `CircleCarrier` carries a parameter range `(c.t0, c.t1)` :690 — trimmed circles (arcs) are representable; what's missing is the authoring level (3-point/tangent arc constructors) and arc×line/arc×arc Region2 cells | `truck-geometry/src/arrange.rs:682-708` |
| Concave caps on the facet path | **ABSENT** — `ring_is_convex` gate refuses | `truck-modeling/src/facet_sweep.rs:164` |
| Per-face CDT for caps | **WRONG SUBSTRATE (corrected 2026-09-05, PB-003 r1 stop)** — the CDT lives in `truck-meshalgo`, which depends on `truck-modeling`; a modeling→meshalgo edge is a cycle, so it is unreachable from the facet path. Cap triangulation must be self-contained in `truck-modeling` (PB-003 r2: deterministic ear-clipping over planar hole-free cap rings) | `truck-meshalgo/Cargo.toml` dependency direction; no CDT entry in modeling's closure |
| pyo3 / any Python binding | **ABSENT** — greenfield | no `pyo3`/`pyclass` occurrence in the workspace |
| Build123d-named facade entries | **LANDED** (Rust) | `truck-shapeops/src/facade.rs`: extrude/extrude_vector/revolve/fillet/chamfer/mirror/rotate/scale/translate/section/split/bounding_box/boolean_op/make_face/make_hull |
| Constructive sweeps | **LANDED** | `truck-modeling/src/{spine_sweep,facet_sweep}.rs` |
| Loft/Gordon/shell/blend ports | **BOOKED, RUNNING** (CC program) | consumed via `showcases/src/cc_ports.rs` anti-corruption layer |
| Assembly emission (multi-solid, no booleans) | **PARTIAL** | `truck-assembly` (STEP assembly graph resolver, used by `look`) exists; a Rust-side assembly-emitter entry over multiple `Solid`s is small |
| STEP out of constructive surfaces | **ABSENT, booked elsewhere** | TR-NRB-001; `truck-stepio/out` typed-refuses `SpineFrameSurface` (`out/geometry.rs`, test `step_out_refuses_spine_frame_variants_typed`). Non-goal here; STL/OBJ renders |
| Defects pinned by the showcase battery | **LANDED witnesses** | `docs/defects/DEFECT_INDEX.md` rows `ORI-FRAME-*`, `SEM-FACET-*`, `NUM-INTERPOLE-OVERSHOOT-001` — the bridge inherits the stable-regime constraints (spine interpolation n ≲ 48) and must surface the typed refusals, not hide them |

## 3. Packet plan

Packet = unit of work sized to ~50% of a worker context. Write-set
disjointness per the scheduler's law; merge only along same-module chains.

### Phase A — Rust client layer (no Python)

| Packet | Class | Content | Write set | Depends |
|---|---|---|---|---|
| `PB-000-CONTRACT` | design | Freeze the Python-facing API table (build123d name → Rust entry), the refusal→exception mapping table, the table-schema version (`tables/*.json` v1), and the byte-determinism contract (same table + same kernel rev → identical report JSON). Book mapping rows into `docs/CERTIFICATE_MAPPING.md` if any new evidence variant appears (target: none) | `docs/TRUCK123D_PY_BRIDGE_SPEC.md` amendments, `showcases/src/cc_ports.rs` doc freeze | — |
| `PB-001-SELECTORS` | mechanical | Scoped selector layer in a new `truck-modeling::selectors` module: `FaceRef`/`EdgeRef` iteration over a `Solid`, per-face centroid + AABB (fan-sampled, reusing the harness method), `sort_by_axis`, `group_by_axis`, `filter_by_plane`, `take`/`last`, and resolution into `BlendSpec`-compatible edge names (endpoint pairs for straight edges, canonical rim for circles). Consumes `entity_id.rs`'s `Selector` for identity. Difficulty 2/10 | new module + tests | 000 |
| `PB-002-SKETCH-ARCS` | design | Arc authoring + arrangement: `arc_three_point`, `arc_radius` constructors producing trimmed `CircleCarrier`s; Region2 cells for arc×line and arc×arc reusing the landed analytic intersections; profile assembly accepting mixed line/arc loops. The teapot silhouette switches to arcs. **Amended 2026-09-05 (ttc audit):** the scope also lands periodic/open `Spline` authoring through point lists (`Spline(*pts, periodic=True)`-shaped) — the F1/Falcon-Heavy section idiom is spline→make_face→loft, so arcs alone do not reach the corpus. Difficulty 3–4/10 (the Region2 cells are wiring; the loop assembly needs the endpoint-pairing care of P3) | `truck-geometry/src/arrange.rs` additive + new `sketch.rs` | 000 |
| `PB-003-CONCAVE-CAPS` | mechanical | Facet backend: non-convex cap rings triangulate through the per-face CDT path instead of fan+convexity-gate; the convexity fast path stays for convex rings (bit-identical behavior there — V5 identity guard). The U-chute negative test inverts to a positive test. Difficulty 3/10 | `truck-modeling/src/facet_sweep.rs` cap section + tests | 000 |

### Phase B — Python bridge

| Packet | Class | Content | Write set | Depends |
|---|---|---|---|---|
| `PB-004-PYO3-CORE` | mechanical | New crate `truck123d/` (pyo3): module init, `Outcome` → typed exception hierarchy (`Refused`, `Unresolved`, with `EnvelopeCase`/witness payload), `Budget`/verdict marshaling, GIL policy (all kernel calls release GIL; no kernel type crosses the boundary except via opaque handles), serde round-trip of tables. Difficulty 3/10 | new crate + Cargo workspace member | 000 |
| `PB-005-PYTHON-FACADE` | design | build123d-shaped Python: `BuildPart`/`BuildSketch` context managers (thin sugar over data tables — the Python side EDITS TABLES, then submits; statefulness is Python-side only), `Mode` algebra sugar, primitives (`Box`, `Cylinder`, `Polygon`, `Polyline`), `extrude`/`revolve`/`sweep`/`loft`/`fillet`/`chamfer` entry points, scoped selectors exposed fluently, `export_stl`/`export_step`. Difficulty 3/10 — the design constraint is that nothing computes in Python | `truck123d/src/*.py` + pyo3 surface | 001, 004 |
| `PB-006-ASSEMBLY` | mechanical | Multi-solid assembly emission: N solids + intended-contact/evidence list → STEP assembly via `truck-assembly`; the teapot ships as body+spout+handle with recorded contact intents until BIE lands. Difficulty 2/10 | `truck-modeling` additive or `truck123d` client | 004 |
| `PB-007-CONFORMANCE` | design | The three showcase scripts **in Python** as the conformance battery: each produces report JSON byte-equal to the Rust run of the same table; refusal battery (the typed-refusal tests of `battery_construction.rs`) mirrored as pytest `raises`; determinism test. **Amended 2026-09-05:** the battery also consumes PB-008's corpus rows for the canonical-only ttc subset. Gate for the whole program | `truck123d/tests/` | 005, 006, 008 |
| `PB-008-TTC-HARNESS` | design | The text-to-cad corpus harness (spec §8): vendor the F1 + Falcon-Heavy model trees (MIT, Thompson Labs LLC) under `corpus/ttc/` with provenance headers; land `docs/PY_BRIDGE_COMPAT_SURFACE.md` (the build123d-compat vocabulary the corpus exercises — distinct from PB-000's kernel-facing API table); a runner executing corpus scripts against the compat module, asserting geometry facts + report JSON + **STL** (never STEP for swept parts — TR-NRB-001 boundary); per-script timing in three regimes (OCC baseline, our drop-in, native facade) per the BENCHMARKS fresh-vs-resident doctrine; staged skips with recorded reasons for boolean-heavy scripts until BIE lands. Difficulty 4/10 | `corpus/ttc/**`, `docs/PY_BRIDGE_COMPAT_SURFACE.md`, `truck123d/compat/`, `truck123d/tests/ttc_harness.rs` | 002, 006 |

## 4. Dependency graph

```text
PB-000 ─┬→ PB-001 ─┐
        ├→ PB-002  ├→ PB-005 ─┐
        ├→ PB-003  │           ├→ PB-007 ←── PB-008-TTC-HARNESS (002, 006)
        └→ PB-004 ─┴→ PB-006 ──┘
```

PB-001/002/003 are mutually write-disjoint and parallel-eligible after 000.
PB-004 is independent of A-phase packets. PB-008 depends on PB-002 (spline
authoring reaches the corpus) and PB-006 (assembly emission for the
multi-part trees); its canonical-only subset is runnable earlier through
the staged skips.

> **Program status (PB-000-CONTRACT, LANDED):** the shim packet is complete.
> The four contracts are frozen in [`docs/PY_BRIDGE_CONTRACT.md`](PY_BRIDGE_CONTRACT.md):
> the 25-row API mapping table (16 landed facade entries + the 9 CC-port
> forwards the showcases consume through `showcases/src/cc_ports.rs`), the
> two-class refusal→exception mapping (`Refused` / `Unresolved`, nothing to a
> bare `Exception`), the `tables/*.json` schema v1 (v1-by-omission — no
> version field), and the byte-determinism contract. No new evidence variant
> appeared, so no mapping rows were booked into `CERTIFICATE_MAPPING.md`
> (target met). `showcases/src/cc_ports.rs` carries the anti-corruption-layer
> doc freeze; `showcases/tests/pb_contract.rs` pins all four contracts. Later
> packets type against that document.

## 5. Gates and invariants

- **Zero geometric content in Python and in the bridge crate**: every
  operation dispatches to a landed kernel entry or refuses; a reviewer can
  diff the Rust facade against the Python surface and find no math.
- **Byte-determinism**: same table, same kernel rev → identical report JSON
  from Rust and Python (PB-007 is the executable form).
- **Refusal fidelity**: every typed kernel refusal surfaces as a typed
  Python exception carrying witness payloads; nothing degrades to a bare
  `Exception` or a silent default.
- **Stable-regime inheritance**: the spine-interpolation bound
  (NUM-INTERPOLE-OVERSHOOT-001) and the facet convexity/caps behavior are
  visible in the Python docs as kernel-refusal semantics, not papered over.
- **Naming conformance**: no restricted alternative names (`sweep_frame`,
  `loft_ribs`) at the Python layer — build123d names (`sweep`, `loft`,
  `fillet`, `offset`) with typed refusals where geometry is outside the
  envelope, per the facade doctrine.
- Existing entry points stay bit-identical (PB-003's convex fast path is
  the sensitive one — V5 identity guard applies).

## 6. Estimates

| Phase | Packets | LOC (code+tests) | Sessions |
|---|---|---|---|
| A (Rust client) | 4 | ~3k | 2–3 |
| B (Python bridge) | 4 | ~3.5k | 2–3 |
| **Total** | 8 | **~6.5k** | **4–6** |

The program is deliberately shallow: its only design-class packets are
PB-000, PB-002, PB-005, PB-007. Everything else is mechanical and
parallel-eligible. It can start immediately — nothing in it waits on CC,
and its outputs (selectors, arcs, concave caps) are consumed by the
showcases whether or not the Python layer ships first.

## 7. Non-goals (explicit)

- **Booleans on non-canonical carriers** — root theory is
  `CERTIFIED_INTERACTION_ENGINE_SPEC.md` (BIE program). Until then the
  teapot ships as an assembly (PB-006) and the pool as a sweep terminus.
- **NURBS conversion / STEP out of constructive surfaces** (TR-NRB-001) —
  separate follow-on; STL/OBJ covers render and print.
- **Shell/offset as Python operations** — CC-021..026; the amphora wall is
  authored into the silhouette.
- **General workplanes / arbitrary-axis revolve** — P9/P10 conjugation
  substrate; not exercised by the three models (all are z-canonical).
- **mesh Booleans, fuzzy intent recovery, ShapeFix analogues** — out of
  scope indefinitely; the typed-refusal doctrine is the product.

### 7a. Deferred parity scope — owner-routed items (added 2026-09-06, session 54; rulings 2026-09-07)

The PB-010 parity audit surfaced items that NO active packet covers. They are
recorded here so they survive session boundaries. Owner rulings of
2026-09-07:

1. **Animate/kinematic parity — RULED: deferred.** No animate mode for now;
   the GLB animation-node question stays with the render path. Revisit only
   on explicit owner request. f1.py's kinematic table rows are recorded as a
   permanent client-layer deferral, not a pending packet.
2. **Appearance/stage JSON — PROPOSED (owner confirmation pending):** route
   to the render-path owner as look-side renderer config, per PB-009
   decision 4 (material/stage vocabulary is renderer config). The bridge
   treats `f1_stage.appearance.json` as out of scope.
3. **Facade color op — PROPOSED (owner confirmation pending):** keep
   deferred-by-design permanently. Colors already flow end-to-end through
   the data tables and PB-009's GLB emitter; no `facade.rs` `color` op is
   planned. Recorded in the drop-in doc's gap list as not-planned.
4. **Release cadence — RULED: cut when everything is done.** The release
   (with the issue-#1 pcurve fix) is tagged after the CFP one-verify,
   PB-011, and the PB one-verify land and are green.
5. **heal(boolean-result) — RULED: client-layer identity (owner
   2026-09-07).** The kernel refuses to produce invalid boolean output, so
   the corpus `repair` helper's own valid-shape early return
   (`corpus/ttc/trees/f1/src/lib/surfaces.py:172` — `if is_valid_shape(shape):
   return shape`) IS the semantics: a heal/repair call site in the compat
   layer returns its input unchanged and emits a visible
   warning/no-op notice; matrix cell 8 flips `unavailable` → `client-layer`
   with the identity backed by an executable closed+oriented assertion.
   ShapeFix analogues remain a non-goal.

## 8. External corpus harness — earthtojake/text-to-cad (added 2026-09-05)

**Provenance.** `github.com/earthtojake/text-to-cad`, MIT (Thompson Labs
LLC), audited from a shallow clone the same day. The `models/**/src` trees
are build123d scripts; `skills/cad` is the execution contract; the F1 and
Falcon-Heavy trees (~40 files, `lib/` files 20–46 KB each) are the harness
corpus — chosen as the hardest available models. `cadgen.build123d` is a
transparent PEP 562 re-export of genuine build123d ("no wrapper objects,
same signatures, never improved"), so the corpus exercises the real
build123d API and the compat surface must answer to it, name for name.

**Measured API surface** (F1 + Falcon-Heavy `lib/`, by command):

| Surface | Uses | Verdict |
|---|---|---|
| Algebra operators `+` `-` `&` | 1107 | the dominant verb; canonical×canonical lands today, sweep×canonical unlocks with BIE — the staged-skip list exists because of this row |
| Plane/Location algebra (`plane * shape`, `plane.offset(d)`, `Pos`, `Rotation`) | ~250 | client-layer arithmetic; zero kernel content. Note: the 19 `.offset(` hits are ALL `Plane.offset` frame moves, NOT kernel `offset` — no solid-offset requirement hides here |
| Primitives (`Box`, `Cylinder`, `Sphere`, `Torus`, `Compound`) | ~110 | facade/kernel landed |
| `make_face` / topology types (`Edge`, `Face`, `Wire`, `Solid`, `Shape`) | ~50 | facade landed; compat typing only |
| `Spline(*pts, periodic=True)` sections → loft | ~15 | PB-002 amended scope (spline authoring) |
| `loft` / `revolve` / `extrude` / `sweep` / `fillet` / `chamfer` / `mirror` | ~20 | facade landed; the loft entry rides cc_ports (CC landed) |
| Selectors (`.faces()`, `.filter_by()`, builder mode) | 4 total | the corpus is algebra-mode; PB-001's fluent selectors are for OUR Python layer, not for corpus reach |

**Correctness oracle.** The corpus itself documents the OCC baseline's
failure mode: its `_solid` helper notes OCC's ThruSections *silently
returns a self-intersecting shape past ~25 sections while reporting
valid*, so it builds ruled + smooth and compares volume/bounds. The
harness records per-script: volume, AABB, solid count, and the certified
validity verdict — where OCC's oracle is a volume-diff heuristic, ours is
the landed three-valued validity. A script passes when geometry facts
match the OCC-derived reference within recorded tolerance AND our verdict
is `Certified` (or the typed refusal matches the booked envelope line).

**Timing oracle.** Per-script wall clock in three regimes — OCC/build123d
baseline (recorded once on this machine from the pip-installed corpus
toolchain), our Python drop-in, and the native Rust facade entry for the
same model table — fresh-process and resident-session kept separate per
`docs/BENCHMARKS.md`. Published claims only from the physical-GPU
machine's fresh-process numbers.

**Staged skips.** `corpus/ttc/SKIPS.json` lists every script not runnable
at the current program stage with a machine-checked reason
(`booleans-on-swept-carriers: awaiting BIE-006`, `step-out:
TR-NRB-001`). A skip without a reason row is a harness failure. The skip
list is an output of the program's progress, never a threshold to tune.

**Licensing.** Vendored trees keep their upstream headers and carry a
`corpus/ttc/PROVENANCE.md` (repo, commit sha, license). Test fixtures,
not kernel code — the `vendor/truck/**` write-gate doctrine does not
apply, but nothing under `corpus/` is imported by production code.

**Boundaries.** The harness never feeds `@step` STEP outputs for swept
parts (TR-NRB-001); it never requires builder-mode (`BuildPart`) — the
corpus doesn't use it; and it never reimplements `cadgen`'s daemon/store —
our runner is a plain process-per-script door.
