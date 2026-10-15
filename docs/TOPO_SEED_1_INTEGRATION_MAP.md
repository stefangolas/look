# TOPO-SEED-1 INTEGRATION MAP — theorem-to-codebase binding (2026-09-21)

> **Historical — program landed or suspended (2026-10-14 markdown audit).** Every packet this doc booked is now DONE or SUSPENDED in `loop/PACKETS.jsonl` (suspended rows are held behind `docs/CSG_REALIZATION_BUILD_SPEC.md`). It is kept because code, tests or scripts cite it. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Companion to the TOPO-SEED-1 theorem spec (owner, 2026-09-21). Composed HEAD
`f3ae3292`; line numbers are that tree's. This map binds each theorem case to
the code that must carry it, names the kernel megastructures already built and
their roles, and separates WIRING from NEW BUILDS.

## 1. Why the theorem fits the measured problem exactly

The monocoque trace (`pyd-census-f1__monocoque/stderr_*_run2.txt`) shows the
dovetail budget schedule as the wall clock:

- K(D) = b(64D - 321) for D >= 7 (theorem section 4) predicts the observed
  wall-time-per-budget-unit consistency: candidate 5 (144 dirs, 145.7 s,
  16.38 ms/unit), candidate 43 (193 dirs, 141.2 s, 11.74 ms/unit), candidate 47
  (24 dirs, 17.5 s, 14.40 ms/unit). Three different geometries, three different
  outcomes, one cost constant. The scheduled interval budget IS the hot path.
- `proposals=0 -> accepts=0` on candidates 5/47: the float Newton proposer
  never fires on near-tangential pairs, so every direction degrades to pure
  interval search at full budget. Theorem section 10's rule — "No leaf may
  enter direction enumeration merely because Newton failed" — is aimed
  precisely at this.
- The trace's stall (candidate >=48, >580 s, no diagnostic) violates theorem
  section 12's minimum diagnostic requirement; the routing counters close it.

## 2. Case-by-case code map

| Case | Theorem device | Code that carries it | Status |
|---|---|---|---|
| A | hull absence `0 not-in H_F(X)` | `characteristic.rs` leaf-exclusion arm (E5 tightened exclusion, `leaf_exclusion` at :992; production call :1009 `cfg(not(test))`); atlas `FactKind::Hull` (implemented, unwired) | LANDED (E5); atlas wiring small |
| B | SCT k=0 | `tangent_cone.rs` `decide_sct` -> `SctVerdict::NoCurve` (:456); wiring point `seed_pair_inner` after the A3 absence block (:1385-1396), same certified-empty exit channel (`leaf_excluded_certified=1`) | LANDED (standalone); WIRING = the packet |
| C | k<=1 ACCOUNTED (component continuation) | NO CODE EXISTS. Needs a per-pair component ledger threaded through `seed_pair_over_leaves`; FACE-MEMO's thread-local RAII per-pair state (`ACTIVE_PATCH_ATLAS` pattern, :713-760; `ACTIVE_FACE_MEMO` sibling) is the architectural precedent | NEW BUILD (the largest) |
| D | regular cone + empty boundary | `decide_sct` premises (regularity `margin.rs::certify_characteristic_regularity`, NLT `no_loop_certificate`); boundary facts already in hand at the wiring site: `census.boundary_roots_certified`, `face_interval_capped`, `face_nodes_dropped_at_floor`, `boundary_nontransverse` (all set by `boundary_seeds_inner` BEFORE the dovetail) | LANDED; WIRING |
| E | boundary accounting `#pi_0 = roots/2` | same `decide_sct` count gate (k = roots/2; parity refusal `OddBoundaryRootCount`) | LANDED; WIRING |
| F | cone-directed slice `S_{a,c} = (F, a.x - c)` | `certify_square4` / `krawczyk4` (:4156 area) are GENERIC square-system certifiers — Case F is a new fourth row (`a^T` instead of `psi_a`) over the SAME machinery; witness direction `a` = `NoLoopWitness` of the cone; endpoints p,q = the leaf's certified boundary roots (already emitted by the face solves); RADIUS-SELECT's derived radius applies to this solve | SMALL NEW BUILD (adapter) |
| G | mod-2 degree under k<=1 | NEW: certified `0 not-in S(partial X)` via interval evaluation of the augmented system on the boundary + parity; no code exists | NEW BUILD (small-moderate) |
| H | certified subdivision at seed scale | TENSION: the seed leaf is the OUTER B&B's floor; `SctVerdict::Subdivide` at leaf scale currently falls through to the dovetail. Case H needs either a bounded seed-local subdivision (a mini-B&B under the floor — touches the resolution-floor discipline) or routing the signal to the outer loop | NEW BUILD (needs a design decision) |
| I | second-order tangency (Hessian) | NEW: needs D^2F enclosures (a `D2`/Hessian fact kind beyond `DerivativeBounds`), a certified convexity predicate (`nabla^2 q >= mI`), and a common-graph-frame construction. Genuinely new theory-to-code; the existing tangency arm (`FaceSolve::Nontransverse`, the L2 tangency classifier) is its refusal boundary | NEW BUILD (largest theory lift) |
| J | legacy dovetail unchanged | `interior_critical_seeds_inner` (:1097) + the dovetail loop with CONTRACTION (:880 region), RADIUS-SELECT selection, and the typed refusal vocabulary — UNTOUCHED | LANLED; preserved by construction |

## 3. Kernel megastructures and their roles in the theorem

1. **The seed pipeline spine** (`characteristic.rs`):
   `seed_pair_over_leaves` -> per leaf `seed_pair_inner` -> exclusion arm ->
   A3 absence -> dovetail. The admission hierarchy of theorem section 10
   INSTALLS BETWEEN the A3 block (:1396) and the dovetail call (:1400) — the
   A3 absence exit (:1385-1396) is the template for every terminal exit
   (certified-empty channel, counter, return).
2. **CERT-ATLAS** (`patch_atlas.rs`): `FactKind::DerivativeBounds` is DOCUMENTED
   as "the derivative (characteristic Jacobian) bounds over the node" — it IS
   `J(X)` of theorem section 3, built and never consumed. Wiring it: route
   `pair.jacobian(cell)` (:1336, inside the SIGMA `cfg(not(test))` block)
   through `atlas_query(FactKind::DerivativeBounds, cell, flatten(jacobian),
   |fact| margin(fact).is_transversal())` — the decisive flag makes a
   transversal-certified ancestor inherit to every descendant (enclosure-over-
   superset is valid on subsets; `contains_node` is already the meet). This
   serves the cone/regularity premise of Cases B/D/E/F.
3. **SCT-CONE** (`tangent_cone.rs`): Cases B/D/E verbatim (`SctEvidence::
   from_jacobian` at :396 computes regularity + cone + NLT from `J(X)` alone;
   hull and boundary facts are caller-supplied — exactly the wiring seam).
   `NoLoopWitness` (direction `d` + outward-rounded `|d.tau| > 0` margin) IS
   the theorem's `|a.t| >= delta > 0` certificate of Lemma 3/5 — Case F's
   slice direction comes from it for free.
4. **The Krawczyk certification engine** (`krawczyk3`/`krawczyk4`/
   `krawczyk_certifies`/`certify_square4`): Case F's one-solve replacement and
   Case G's per-boundary-point evaluations ride the same engine; the
   CONTRACTION iterated operator is the same containment argument iterated.
5. **The census/trace nervous system** (`SeedCensus` -> `accumulate_seed_census`
   -> bd_bridge `mirror_seed_census`/`merge_pair_census` ->
   `PairProjectionCensus` -> per-pair-immediate `look_trace` lines): theorem
   section 11's required diagnostics (`sct_k0`, `cone_directed_slice`,
   `dovetail_entered`, ...) ride exactly this flow — the
   `contraction_diag`/`face_memo_diag` precedent gives the emission pattern and
   the A3 trace_projection finality pin gives the constraint (new lines, never
   appended keys).
6. **The dovetail and its counter block** (`directions_tried`,
   `SeedDirectionUnresolved`, budget schedule `base << min(idx,6)` at :878):
   Case J, preserved byte-identically; `dovetail_entered`/`dovetail_exhausted`
   counters wrap it without touching it.

## 4. New builds, ordered by lift

1. **WIRING PACKET (Cases A/B/D/E/J + counters + diagnostics)** — no new
   algorithms; connect landed structures at `seed_pair_inner`:
   atlas-DerivativeBounds-sourced jacobian, `decide_sct` before the dovetail,
   `NoCurve` -> certified-empty exit, everything else -> counted dovetail.
   Counters: the theorem's routing set, on `SeedCensus` (serde default,
   appended) + the bd_bridge mirror + a `sct_route_diag` line. Harness-compat:
   the SIGMA/E5 `cfg(not(test))` pattern with inline
   `crate::atlas::tangent_cone::...` paths (harnesses compile the leaf without
   `margin`/`tangent_cone`; test builds keep the landed arm).
2. **CASE F PACKET** — the directed-slice adapter: `S_{a,c}` builder (fourth
   row `a^T`, slice constant `c` between the certified endpoints' `a`-images),
   one `krawczyk4` certification at the derived radius; endpoints plumbed from
   the leaf's certified boundary roots. Budget: one `64b` solve (theorem
   section 7).
3. **CASE C PACKET** — the component ledger: per-pair continuation state
   (FACE-MEMO RAII pattern), marking adjacent leaves ACCOUNTED; changes the
   per-leaf independent-seeding architecture (theorem section 13's inversion of
   control — the largest architectural step and the gateway to the
   intersection-graph evolution).
4. **CASE G PACKET** — the mod-2 degree device over the augmented system.
5. **CASE H DESIGN** — seed-local subdivision vs outer-loop signal routing
   (needs the resolution-floor decision first).
6. **CASE I PACKET** — the second-order tangency device (Hessian enclosures,
   convexity certificate, graph frame): the only genuinely new mathematics.

## 5. Acceptance hooks (theorem section 12 -> this tree)

- The routing counters make candidate >=48's silence impossible: every leaf
  emits exactly one terminal route.
- Candidates 5/43/47/>=48 are re-run by the census row driver on
  `f1/monocoque` (the same pair stream; the trace IS the before/after) —
  acceptance is per the theorem: D collapses on admitted leaves, candidate 43's
  two certified seeds remain represented, and no leaf enters the dovetail on
  Newton failure alone.
- The certified-set equal-or-grown iron rule is the per-case soundness gate;
  the differential identity battery pattern (RADIUS/FACE-MEMO suites) is the
  test vehicle for each packet.

## 6. Sequencing

The wiring packet (section 4.1) is owner-directed NOW. Cases F, C, G follow in
lift order; H needs its design decision; I is the theory frontier. The
theorem's section 13 end-state (component graph, membership witnesses per
region) is the architectural direction the ledger (Case C) starts.
