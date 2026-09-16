# WORK PACKET LP-ADM-2-TOPOLOGY-FIRST — topology-first parallel boolean evaluation (sparse-intersection fast path)

Theory: the LP-ADM-1A addendum (owner-authored), normative text in
`docs/LP_ADM_1A_TOPOLOGY_ADDENDUM.md` (TPC-1/TPC-2, section references
below are to that document). Replaces cell-granular global membership
as the PRIMARY execution strategy with: compiled boundaries ->
broad phase -> parallel certified SSI -> intersection topology ->
connected boundary regions -> ONE membership witness per region ->
parallel/hierarchical flux reduction. MEM-1 remains the local
certified predicate and the hybrid fallback (section 25). This packet
is gated on the LP-ADM-1B interaction census: if the census shows the
corpus rows in the dense/adverse regime (section 17), the packet is
closed with the census as its finding instead of the implementation.
R2 AMENDMENT (orchestrator, 2026-09-16 late): additionally gated on
LP-ADM-2A-SSI-REGIME-CENSUS — 1B's census found the broad phase sparse
(233 / 9444 candidate pairs) but BOTH rows refuse at the solver's
`ExtremeSlabContaminated` bbox-sufficiency gate; 2A measures whether the
MEM-1 hull-exclusion gate dissolves it and produces the SSI verdict
histogram. 2A's RESULT scopes this packet's shape: proceed B-G as
authored, proceed split, or close in the adverse regime.

```yaml
id:          LP-ADM-2-TOPOLOGY-FIRST
contract:    [LP-ADM-2-TOPOLOGY-FIRST]
class:       design
crates:      [truck123d]
depends_on:  [LP-ADM-1B-LOFT-ADMISSION, MEM-3-FUNNEL-ORDERING, LP-ADM-2A-SSI-REGIME-CENSUS]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/facade.rs
  - truck123d/src/atlas/arrangement.rs
  - truck123d/tests/lpadm_topology_first.rs
read_allow:
  - docs/LP_ADM_1A_TOPOLOGY_ADDENDUM.md
  - docs/RATIONAL_PATCH_FLUX_DESIGN.md
  - loop/results/LP-ADM-1B-LOFT-ADMISSION.json
tests_required: [truck123d/tests/lpadm_topology_first.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE '\\bfn spline_loft_boundary_rows\\b' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'pub struct ProjectedTrace' truck123d/src/atlas/arrangement.rs"}
  - {id: A3, min: 1, cmd: "grep -cE '\\bfn cell_flux_bracket\\b' truck123d/src/bd_bridge.rs"}
budget:      {turns: 60, ctx_tokens: 170000}
```

Anchors: A1 lands with LP-ADM-1A; A2 exists (CT-404 arrangement,
atlas/arrangement.rs:160); A3 exists. Measured 2026-09-16.
Re-measure at dispatch.

## Pre-made judgements (do not relitigate; deviations go in RESULT notes)

1. **The addendum's staged order (section 24) is the build order**:
   (A) interaction census on the two target rows BEFORE solver
   changes; (B) parallel candidate SSI — the CT-404 arrangement
   machinery (`ProjectedTrace`, `ArrVertex/ArrEdge/ArrFace`) is the
   certified SSI/graph backend; do not invent a second one; (C)
   certified stitching via construction provenance + interval
   endpoint evidence (never spatial proximity alone); (D) surface cut
   graph; (E) flood-fill components; (F) one MEM witness per
   component; (G) region-level flux; (H) hierarchical flux retirement
   LAST, only after the topology route is green (section 22).
2. **The hybrid fallback is soundness-critical** (section 25): any
   region whose certified intersection topology cannot be completed
   is handed back to the existing cellwise funnel. No region is
   bulk-classified without TPC-1's preconditions certified. The
   cellwise funnel remains the shipped fallback, not dead code.
3. **Determinism (section 13)**: stable IDs for interaction
   components and regions; per-region intervals computed
   independently; deterministic outward-rounded reduction sorted by
   stable ID. Parallel and single-threaded runs must reproduce
   identical results (test obligation).
4. **TPC-2 is the correctness contract**: componentwise selection
   must reproduce the cellwise selection on analytic regression cases
   (acceptance 5) — the two modes return mutually containing or
   identical brackets (acceptance 6).
5. **The trimmed-region representation is internal only** (section
   23): regions = whole patches + cut subdomains + adjacency; no
   general trimming/sewing subsystem, no user-visible BRep in this
   packet.
6. **No new SSI theory** (sections 29-31 of the parent theory): the
   arrangement machinery, hull enclosures, and the funnel's existing
   certified primitives suffice; optional accelerations (tighter
   second-stage bounds, Bézier clipping) are OUT of scope.
7. **Section 35's instrumentation is a deliverable**: N_A, N_B, H, M,
   I, G, R, F, Q, K, D_max + per-stage walls (T_extract, T_BVH,
   T_trans, T_MEM, T_flux, T_sum) in RESULT — the four failure
   classes (too many patches / too many candidates / too much
   subdivision / administrative overhead) must be distinguishable
   from the numbers alone.

## Done-when

1. `cargo check -p truck123d --tests --locked` green.
2. `cargo test -p truck123d --test lpadm_topology_first --locked`
   green: (a) census mode produces the section-18 statistics on
   synthetic sparse-intersection pairs, (b) stitching joins SSI
   fragments across seams via provenance and REFUSES to join on
   proximity alone, (c) flood-fill components match a brute-force
   per-cell classification on analytic pairs (TPC-2 regression),
   (d) hybrid fallback triggers on a constructed unresolved region
   and the combined bracket stays sound, (e) parallel and
   single-threaded reductions are identical (section 28 acceptance 8).
3. Existing suites green unmodified — in particular the cellwise
   funnel tests (the fallback must not regress).
4. **Corpus door probe** (fresh python per row, serial, 120 s cap),
   recorded in RESULT with the section-35 instrumentation:
   `f1/monocoque` and `f1/engine_cover` CONSTRUCT with certified
   brackets; wall times reported per stage. Engineering target
   (section 19): single-digit seconds on the multicore box — an
   engineering target, not a soundness gate; the 120 s ceiling
   remains the acceptance requirement. `f1/cockpit` unregressed.
5. `cargo fmt -p truck123d -- --check`; `cargo clippy -p truck123d
   --lib --locked` clean on the diff.
6. `RESULT.json` at the worktree root, including the census verdict:
   which regime the corpus rows occupy (section 16 vs 17).

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS
the queue shim). Do not invoke cargo by absolute path. H-3: float
comparisons in tests take a same-line `// H-3` opt-out. Do not edit
`vendor/truck/**` or `corpus/ttc/**`. Threading must respect the
kernel's determinism discipline; no wall-clock-dependent output.
