# Boolean refusal epistemics — refactor plan

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

*Drafted 2026-10-09 with the owner. Status: SUPERSEDED as the program
sequencing by `docs/BOOLEAN_CONSTRUCTION_BUILD_SPEC.md` (S0–S9). This
document's §1–§3 diagnosis and design principle, and §9 non-goals/risks,
remain in force; Part A's Phases 0–3 are absorbed into the spec's S0/S2/S9
and Part B's Phases 4–8 into S3–S8. Owner decisions D4/D5 (δ, default
policy) are tracked in the spec's §3.*

*Amended 2026-10-09: this document's §2–§3 model (the single tolerance δ,
and P3 as "output within δ of the true result") used **forward-error**
semantics. That is the wrong footing for booleans. The NORMATIVE model is
now the spec's §2A:*
- *backward-error master semantics,
  `docs/FORMAL_SYSTEM_BREP_GENERATION.md` §0.1;*
- *three budgets τ_in / τ_rep / τ_col;*
- *P2 decision grades;*
- *joint snap clustering (TAN-SNAP-001);*
- *chain composition (FS §18).*

*Read "δ" below as τ_in, and "P3 within δ" as the spec's backward-fidelity
P3.*

---

## 1. Core motivation

The owner's goal has been constant: **construct `f1/monocoque`.** Between
Sep 10 and Oct 9 the loop landed about 240 packets "for monocoque". It never
produced one. The reason is not effort or competence. **The loop's only
instrument, its refusals, could not observe the goal.**

The chain, all on record:

1. **2026-09-09.** `loop/audits/DOOR_GAP_AUDIT-2026-09-09.md` stated: "The
   bridge has zero boolean ops; `run_facade` returns routes/refusals, not
   geometry."
2. **2026-09-10, BRIDGE-BOOLEANS (`c0329e02`), finding F3:** "A routed
   boolean row measures its base operand; the product's realization is the
   booked follow-up." Booleans entered the door as a volume certification.
   `append_node_mesh` emits the first operand's mesh. No follow-up packet
   for realizing the product was ever found.
3. **2026-09-10, Annex C** (`docs/MONO_CLOSURE_BOOKING.md`) made "the kernel's
   own certificates" the definition of green.
4. **The census** defines `constructed` as "door returned ok, no typed
   refusal" (`loop/scripts/census_row_driver.py:21`). For a boolean, ok means
   the *volume certificate closed*.

From then on, "construct the monocoque" meant, operationally, "close the
volume bracket". Every session read the refusal (`deviation_uncertified`) and
dug one layer deeper into the volume proof. No refusal could ever say "the
result geometry does not exist", because nothing asked for it.

Today's refusal is not about the object at all. `deviation_uncertified`:
- **is a borrowed label.** It is defined in `truck-base/src/evidence.rs` as a
  *curve/tessellation deviation* bound (BG-CE-002) and reused by the volume
  funnel.
- **collapses three causes into one.** `BudgetExceeded`,
  `RefinementBudgetExceeded` and `RationalFluxInconclusive` all map to it
  (`truck123d/src/bd_bridge.rs`, `boolean_volume_refusal_to_refusal_spent`).
- **carries effort counters** (depth, subdivisions), not location or
  magnitude.
- **is judged against an internal constant** (`target_width`) that no caller
  asked for.
- **rides an all-or-nothing outcome type.** `Outcome<T> =
  Result<Certified<T>, Refusal>`: an uncertain *volume* destroys the
  *geometry*.

Rough accounting of the ~240 packets since Sep 10 (by packet count, not
effort):

| Share | Work | Value for constructing monocoque |
|---|---|---|
| ~17% | Operands and carriers | Directly useful |
| ~35% | Intersection curves | Useful, but spent mostly on *certifying* the curves rather than using them |
| ~30% | Certified volume | Not useful for construction |
| ~17% | Measurement around volume refusals | Not useful for construction |

**For an agentic loop building a certified kernel, refusals are the main
signal.** If they measure the proof machinery instead of the delivered
object, the loop optimizes the machinery.

## 2. Design principle

> **Refuse only when a property of the delivered object, which the caller
> requires, cannot be established at the tolerance the caller requires. Every
> refusal says which property, where, by how much, against what tolerance,
> and what would resolve it. Everything else is delivered, with an honest
> ledger.**

Five corollaries:

1. **Properties of the object, not states of the proof.** Refusal kinds name
   output properties (valid shell, intersection topology, accuracy, volume).
   They never name internal stages (budget, Krawczyk, frozen cells). Stages
   go in the *cause* field.
2. **Decisions vs measurements.**
   - *Decisions* are topological: does a curve exist here, does it cross or
     touch, which side is inside. A wrong decision produces a different
     object. **This is where refusals count.**
   - *Measurements* are metric: volume, area, positions. Their uncertainty is
     a number reported against a tolerance. It never withholds the object
     unless the policy requires that property.
3. **Materiality via a tolerance δ.** If a decision cannot be made, but
   every answer yields a result within δ of the true one, it does not
   matter: decide and record it. This is still rigorous. The output is
   provably the *exact* boolean of inputs perturbed by at most δ
   (backward stability), the precise statement production kernels rely on,
   and it can be proven stage by stage.
4. **The caller states what it needs.** A `Policy` (δ, plus required or
   reported for each property) is an input. Internal constants never decide
   whether the caller receives the object.
5. **Additive at the boundary, not global.** There are about 3,950 `Refusal::`
   sites across the workspace (truck-certified 1,612, truck123d 1,517). They
   are not rewritten. The new layer wraps the boolean pipeline's boundary, and
   old `Outcome` APIs become wrappers ("every required property proven" =
   `Certified`).

## 3. The model

### 3.1 Outcomes (three-valued)

| Outcome | Meaning |
|---|---|
| **Certified** | Every required property proven |
| **Delivered** | The value plus a `PropertyLedger`: each property is *proven* / *within δ (float-checked)* / *unknown, located, with magnitude* |
| **Refused** | A *required* property failed above δ, carrying a `LocatedRefusal` |

The hook already exists: `Certificate` carries a `PropMap` and a `Method`
(including `Float`), and the shapeops boolean already returns `Method::Float`.

### 3.2 Property catalogue (booleans)

| ID | Property | Kind | Established by | Default policy |
|---|---|---|---|---|
| P1 | Output is a closed, consistently oriented shell | decision | Exact combinatorial check after assembly (`Solid::try_new`, homology gate) | **Required** |
| P2 | Intersection topology: every contact found; crossing vs tangent decided; each fragment's side decided | decision | Tracer + decision checks, located per face pair | **Required above δ** |
| P3 | Output geometry within δ of the true result | measurement | Per-stage error bounds | **Required at δ** |
| P4 | Volume (and other integral facts) | measurement | Float always; certified bracket if cheap | **Reported** (required only under an opt-in "certified facts" policy) |
| P5 | Tessellation within render tolerance | measurement | meshalgo deviation | **Required at render δ** |

### 3.3 Refusal record

```text
LocatedRefusal {
  property:   P1..P5
  where:      operand + face ids, patch pair, (u,v) / world box
  magnitude:  the uncertainty, in output units (mm, mm³, rad)
  required:   the policy tolerance it was judged against
  cause:      the internal stage that could not decide (a diagnostic, never the headline)
  resolution: what would settle it (more budget, a tangency resolver, input repair, unsupported carrier X)
}
```

A refusal that cannot fill every field is a bug in the refusal.

## 4. Terrain (measured 2026-10-09)

- **Refusal vocabulary:** about 3,950 `Refusal::` sites. Do not refactor it
  globally (principle 5).
- **Shapeops B-rep boolean**
  (`vendor/truck/truck-shapeops/src/boolean/`): 11.2k lines (split 4.2k,
  assemble 2.5k, classify 1.9k, ray_cert 1.0k). Pipeline: sweep contact
  events → split → classify → decide and assemble → `Solid::try_new`.
  About 60 refusal sites, many collapsed to a generic `unsupported()`,
  including the final validity gate.
- **Splines are refused by design** at `truck-geometry/src/recognize.rs:155`
  ("Phase-0 scope: splines are `Unrecognized`"). The `Surface` enum already
  holds `BSplineSurface` / `NurbsSurface`.
- **The tracer is in the door crate** (`truck123d/src/atlas`, 41k lines).
  Shapeops cannot call it, because dependencies run the other way. A trait
  seam exists: `SplineSsiEntry` in truck-evidence.
- **No smooth multi-section loft builder** in truck-modeling (only ruled
  `try_wire_homotopy` and sweeps). The door builds spline-loft patches itself
  (`extract_patches`) and never makes a B-rep solid.
- **Monocoque** (`corpus/ttc/trees/f1/src/lib/mono_tub.py`):
  - one cut, skin (42-station loft) minus cavity (25-station loft);
  - one multi-body fuse of about 16 proud bodies;
  - the roll-hoop group.

  The census has only ever reached the cut. The source documents real
  near-tangency hazards (the cavity floor lifted 22 mm to avoid grazing the
  tub top).
- **Intersection-curve substrate on monocoque** (CENSUS-DECISIVE2):
  - 233 candidate patch pairs;
  - 123 seed-certified, 36 seed-refused, 2 projection-refused;
  - 534 traced pieces, 656 stitched components.

  Curve-end classification is wrong on the production path (S1 lives only
  in an unused helper).

## 5. Phases

Every phase that targets a row is written as an experiment
(`loop/ORCHESTRATOR.md` § "Packets are experiments"): a claim, a causal
chain, real-geometry observables, and a pre-registered outcome table.

### Part A — the epistemics refactor (Phases 0–3)

**Phase 0 — Contract and inventory** (read-only survey)
- Fix the property catalogue, the `Policy` shape, and the `LocatedRefusal`
  schema.
- Classify every boolean-path refusal site by property, decision vs
  measurement, and the tolerance it implicitly assumes:
  - about 60 sites in the shapeops boolean;
  - about 25 `BooleanVolumeRefusal` / `SweptAdmissionRefusal` variants;
  - the door's mapping sites.
- **Observable:** the share of today's refusal surface that guards a property
  the default policy requires.
- **Size:** 1–2 packets, 1–2 days.

**Phase 1 — Additive types**
- Add `Policy`, `PropertyLedger`, `Delivered<T>`, `LocatedRefusal` in an
  evidence-layer crate.
- Add a `boolean_with_policy(a, op, b, policy)` entry point. Old APIs wrap
  it; no existing site changes.
- **Size:** 1–2 packets, ~400–800 LOC.

**Phase 2 — Honest refusals in the shapeops boolean**
- Re-express its ~60 sites as located property failures.
- The validity gate reports *which* check failed (open edges, orientation,
  Euler characteristic).
- Apply the materiality rule at decision sites: below δ, decide and record;
  above δ, refuse with a location.
- **Size:** 2–3 packets, ~0.8–1.5k LOC.

**Phase 3 — Door rewiring**
- Corpus booleans call `boolean_with_policy`.
- The volume funnel becomes P4: computed and reported, never gating under the
  default policy.
- Census verdicts come from the ledger: `constructed` /
  `constructed-with-notes` / `refused(property, where)`.
- **New census check:** fail if a boolean row's output mesh equals an
  operand's mesh.
- **Size:** 2 packets, ~0.5–1k LOC.

**Part A total: about 6–9 packets, roughly 1–2 weeks.**

**Expected result:** monocoque's refusal changes from `deviation_uncertified`
to roughly "P1/P2 not established: spline faces are unsupported by the
boolean (`recognize.rs:155`)". That is the honest gap, and it becomes the work
queue for Part B.

### Part B — what the honest refusals will demand (Phases 4–8)

**Phase 4 — Operands as B-rep**
- Wrap the door's spline-loft patches into truck solids: B-spline faces,
  shared edges, caps, the mirrored half-sections.
- Independent of Phases 2–3; can run in parallel.
- **Size:** 2–4 packets, ~1–2k LOC.

**Phase 5 — Spline intersections inside the boolean**
- Implement `SplineSsiEntry` with the atlas tracer, lift spline faces, and
  emit spline×spline contact events.
- Wire the S1 certified-box edge test into the production path.
- The 36 refused pairs become located P2 refusals: each one either decided
  (gap below δ) or named with its gap (above δ).
- **Size:** 3–5 packets, ~1.5–3k LOC.

**Phase 6 — Split, classify and sew spline faces**
- Trim B-spline faces along traced (u, v) curves.
- Classify by ray against spline, once per fragment.
- Sew the kept fragments.
- **Largest and most uncertain phase:** split.rs is built around canonical
  surfaces.
- **The first packet is an experiment:** one real skin/cavity patch pair,
  split and classified, with pre-registered outcomes on whether the traced
  curves are fit for trimming (closed or reaching edges, accurate, consistent
  across both operands).
- **Size:** 4–8 packets, ~2–5k LOC.

**Phase 7 — Tessellate the trimmed result; the door emits it**
- **Size:** 1–3 packets.

**Phase 8 — The ~16 fuses**
- Same machinery, plus whatever carriers they need beyond lofts (blade
  members, swept plates).
- **Size:** 2–6 packets.

**Total through Phase 8, a constructed monocoque under the new epistemics:
about 20–35 packets, very roughly 4–8 weeks.** Phase 6 drives most of the
range.

## 6. Sequencing

```text
Phase 0 ──> Phase 1 ──> Phase 2 ──> Phase 3 ──┐
                                             ├──> Phase 5 ──> Phase 6 ──> Phase 7 ──> Phase 8
Phase 4 (parallel from the start) ───────────┘
```

- Part A goes first. It is cheap, and it replaces a scoreboard that cannot
  see the goal with one that names the real gap.
- Phase 6's first packet is pulled as early as Phase 4 allows, because it
  shrinks the largest uncertainty.

## 7. Owner decisions (block Phase 1)

1. **δ, the tolerance that defines "doesn't matter".** Relative (for
   example 1e-6 of model size) or absolute (for example 1e-3 mm). It decides
   which near-tangent pairs can be resolved and which must refuse.
2. **The default policy.** Proposed: P1, P2, P3 and P5 required; P4
   reported. A "certified facts" opt-in that requires P4 preserves the
   existing volume machinery without letting it gate construction.

## 8. What this would have changed for monocoque

- `deviation_uncertified` is P4, which is reported. The row would never have
  refused for it, and the volume program would not have been the work queue.
- The real gap, that no result geometry exists, appears immediately as P1
  not established. The census check "output mesh equals an operand" makes it
  impossible to miss.
- The 36 seed-refused pairs become concrete geometric questions, such as
  "cavity floor vs tub top near x = …, gap 0.4 mm". Each is either below δ
  and decided, or above δ and named. They stop being an opaque budget
  exhaustion.

## 9. Non-goals and risks

**Non-goals**
- Rewriting the global `Refusal` / `Outcome` vocabulary.
- Deleting the certified volume machinery. It stays, as P4 under an opt-in
  policy.
- Certifying every input exactly. A boolean on general splines that is
  certified for every input is an open research problem; this plan targets
  correctness to within δ, located where it fails.

**Risks**
- **Phase 6 scope:** spline trimming and sewing in a splitter built around
  canonical surfaces.
- **Near-tangency regions above δ:** may need a dedicated tangency resolver.
- **Trimmed-face tessellation quality** on long, thin spline faces.
- **The frozen `truck_base::evidence` vocabulary:** Phase 1 must stay
  additive, so it lives in an evidence-layer crate, not in `truck-base`.
