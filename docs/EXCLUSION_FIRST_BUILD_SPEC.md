# Build Spec — Exclusion-First Runtime Restructure (A1–A7)

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Owner theory spec: `docs/SEED_STAGE_THREE_LEVER_SPEC.md` + the A1–A7 addendum
(2026-09-20). Machinery survey: three explore reads, 2026-09-20 (hull/separation,
cone/loop/regularity, boundary/contraction) — function-level, file:line cited
below. This is the spine document: it predates every dispatch and is the
cold-start contract for the whole wave.

## 0. Problem, one paragraph

The certified boolean census pays search-shaped proofs of absence on the ~84%
of transversal pairs with no intersection curve (the direction dovetail:
24 directions, doubling budgets, per-candidate certifications). The A1–A7
architecture inverts this: every box pays O(coefficients) exclusion first
(3D control-hull separation per the A1 identity), topology gates authorize
skipping search, and the search arm survives only as the completeness backstop.
Target: monocoque and engine_cover under the 120 s doctrine at ~8 cores.

## 1. Machine facts (measured 2026-09-20, drive the concurrency answer)

- i5-13450HX: 10 physical / 16 logical cores; **15.7 GB RAM, 7.2 GB free at
  spec time** — the validated arithmetic caps the wave at **2–3 workers**
  (cargoq serializes all cargo; rayon census pool capped at 4 by
  census_row_driver since 5df3b08e).
- Loop STOPPED at spec time (OPERATOR_DISABLED armed); workers restart with
  the wave. No LSP (session-51 env). Disk 12+ GB after janitor sweep.
- Two prior RAM incidents this session: the 16-wide rayon thrash (paid) and
  the operator/agent pileup (paid). The 2–3 worker cap is not negotiable
  without re-running the arithmetic.

## 2. Wave structure

### S1 — Measurement shim (contract packet, normal loop, verified before the wave)

Everything downstream reads these counters; they are the wave's frozen contract.

- **G1 answered**: per-census weight/degree histogram (numerator bidegrees,
  weight range per patch class) emitted once on LOOK_TRACE. Settles the
  unit-weight branch — whether the RES-POLY regression attribution stands.
- **A3(iii) exhaustiveness contract**: `FaceSolveCensus` gains
  `nodes_pruned_certified`, `nodes_dropped_at_floor` (the resolution-floor
  drop at characteristic.rs:1253-1255 is currently an UNCOUNTERED soundness
  hole — a dropped node is neither root nor certified-empty), and a derived
  `exhaustive` flag (`capped==0 ∧ dropped==0 ∧ nontransverse==0`). This is
  the flag the absence theorem consumes; survey verdict: build, small.
- **G5 yield counters** (A6): parent-level NLT pass rate, certified boundary
  root count per leaf, and the headline fraction
  `NLT ∧ boundary_roots==0 ∧ ¬capped ∧ ¬nontransverse` — the direct read on
  A5's 4×. Plus the missing emission: `face_interval_nodes/capped`,
  `face_newton_*` currently dead-end in `SeedCensus` — surface them through
  `PairProjectionCensus`/`merge_pair_census` and the per-pair-immediate diag
  lines (order-sensitive; census_row_driver.py is the parser contract).
- Write set: `truck123d/src/atlas/characteristic.rs`, `truck123d/src/bd_bridge.rs`,
  new `truck123d/tests/lp_s1_measurement_shim.rs`. Survey refs:
  FaceSolveCensus characteristic.rs:1068-1084; dead-end point :443-446/:798-799;
  merge_pair_census bd_bridge.rs:17147-17194; trace format :19148.

### Wave I — two parallel workers on the S1 base (contracts frozen by S1)

**W1 — Mechanical eval path** (acceptance: certified set equal-or-grown,
counters additive, measured eval/time split reported — not tuned against).

1. psi dedup: `psi_interval_minors` and `psi_gradient_minors` both evaluate
   `pair.jacobian` + `pair.hessian` over the same domain — evaluate once,
   pass through (verified redundant; characteristic.rs:1612-1620).
2. Basis reuse: `bernstein_iv` recomputed per eval call; all six evals in
   `cleared_jacobian` share the identical (box, degree) — hoist the basis
   per node (verified valid; bd_bridge.rs:17698-17724). Also kills most of
   the per-eval `Vec` allocation churn (the 16-thread contention mechanism).
3. Grid hoist: `pair.residual(point)` is direction-invariant — hoist out of
   the per-direction loop; only `psi_point` and the sort key vary
   (characteristic.rs:1424-1444). ~75% of the grid term.
4. Route reorder: `certify_square4` Minors result checked BEFORE Expanded is
   computed (currently computed then discarded on success;
   characteristic.rs:1461-1469). Free; success paths.

Write set: `characteristic.rs`, `bd_bridge.rs`, new test file. NOT in scope:
the radius ladder (A2 retracted the break — unsound), any control-flow change.

**W2 — G2′ hull-separation depth histogram** (counter-ONLY: no control flow).

The A1 identity (verified: coefficients `w_i·w̄_j·(p_i−q_j)`, homogeneous
form — matches in-tree `HomogeneousPair` Lemma 2.3 and `Patch.data`'s stored
numerator with strictly-positive weight admission) makes the exclusion test
3D control-hull separation. The survey found the full certified device
ALREADY EXISTS: `separation_certificate` (vendor truck-certified/src/bvh.rs:532)
— float direction search + exact `Expansion` margin, outward-rounded, with
heredity tests — plus `rational_point` (bd_bridge.rs:10809) for exact
Euclidean control points. W2 wires it as a per-candidate-pair counter:
subdivide the control nets adaptively (the `build_coarse_hierarchy`
precedent, bd_bridge.rs:11756 — adaptive, certified, cached), record the
depth at which separation first fires or that it never does, emit the
histogram. The histogram IS φ, and if it works it ships as the gate in
Wave II rather than being discarded.

Write set: new `truck123d/src/atlas/hull_gate.rs` (glue: Patch → Euclidean
net → separation_certificate), `bd_bridge.rs` (census wiring, counter
emission), new test file. Overlap with W1: `bd_bridge.rs` only — expected
textual conflicts, resolved at integration; semantic seam is none (W2 adds
calls, W1 rewrites eval internals).

### Wave II — authored ONLY after the S1 run reports (gated, pre-matrixed here)

Priced by G2′/G5 readout; each is a small packet on a disjoint-ish write set.
Authored against the W1 base with the S1 counter contract.

1. **Hull gate as control flow** (G2′ histogram says separation fires at
   useful depth): promote W2's counter to a certified no-curve exit ahead of
   leaf cover. Write set: `hull_gate.rs`, `bd_bridge.rs`.
2. **T2 strengthening** (G5 says NLT is the binding gate): promote the
   landed Bernstein-hull T2 test (`early_exit`/`sign_definite_hull`,
   homogeneous.rs:987-1049, test-covered) into `loop_free_prune`'s slot —
   the survey confirms the criterion is already T2-correct; only the
   evaluation is weak (naive interval cross, bd_bridge.rs:11215). Note: the
   m×m′ hull form inherits to children; anchor cones do not.
   Write set: `characteristic.rs`, `homogeneous.rs`.
3. **σ_min regularity wiring** (A3(i) blocker): `certify_rank_margin`
   (margin.rs:333-371) is a certified σ_min floor device — interval Gram +
   Gershgorin — currently consumed only at 2×3; `ContactJacobian::from_entries`
   accepts the 3×4 characteristic Jacobian unchanged. Adapter, not a device
   build. This unblocks the A3 absence theorem. Write set: `margin.rs` or a
   sibling adapter + `characteristic.rs` call site.
4. **E5 transplant**: `pair_excludes_zero_tightened` (pair_system.rs:157/
   :788) into the leaf exclusion path. Write set: `characteristic.rs`,
   `pair_system.rs`.

### Wave III — boundary restructure (design-class, after II)

- Domain contraction before B&B: the survey verdict is **partial reuse** —
  `krawczyk3/4` are the interval-Newton projection but are single-shot
  everywhere (never iterated); true Bernstein clipping (hull-projection
  domain slicing) is a BUILD (the bd_bridge.rs:10503 "clipping" is bisection
  + t-slab only; no IPP/LP exists in tree).
- Shared-face memoization: feasible, small — per-pair memo handle through
  `seed_pair_over_leaves`; adjacent leaves solve the same fixed coordinate
  with different free boxes today, so hits require the restructure itself.
- A3 application: with `exhaustive ∧ nontransverse==0 ∧ roots==0`, the leaf
  finishes as certified no-curve WITHOUT the dovetail — the S1 flag is the
  enabling contract; this is where the 4× lives.
- ∂D decision (recorded): the census representation carries no trim domains
  (audit finding) — ∂D is the rectangular hyperfaces. Trims remain tree
  booleans; the lazy program owns the trimmed-region question.
- Backstop: the dovetail stays reachable, unchanged, as the completeness arm.
  T4/SCT full rewrite only if G4 says near-tangency (φ→0).

## 2b. LOC budget (survey-grounded, 2026-09-20)

| Packet | Production LOC | Basis |
|---|---|---|
| S1 measurement shim | ~250–400 | Counters at known sites; census fields + merge; emission plumbing. Test surface (byte-exact trace) outweighs LOC. |
| W1 mechanical | ~200–350 | Private refactors: psi dedup (~40–80), basis hoist (~80–150), grid hoist (~40–80), route reorder (~5–15). No trait changes. |
| W2 G2′ counter | ~250–400 | Glue: Patch → Euclidean net → `separation_certificate` (exists, tested) + adaptive retest loop + histogram emission. |
| Wave II (4 packets) | ~300–550 | All devices exist: T2 promotion (~80–150), σ_min adapter (~60–120), E5 transplant (~60–120), gate flip (~80–150). |
| Wave III boundary | ~500–900 | The one genuine algorithm build: Bernstein clipping / K-iteration (~300–600, zero in-tree precedent) + memo (~100–200) + absence application (~40–80). |
| **Total** | **~1,500–2,600 production** | + ~1,000–1,500 test LOC across ~8 suites |

Every mathematical device already exists and is tested; the work is
sequencing, wiring, counters, and one new algorithm (clipping). The critical
path is the two instrumented census runs (S1 readout, then G2′/G5), not LOC.

## 3. Write-set pre-matrix

| Packet | characteristic.rs | bd_bridge.rs | homogeneous.rs | margin.rs | pair_system.rs | hull_gate.rs (new) | tests (new) |
|---|---|---|---|---|---|---|---|
| S1 shim | ✓ | ✓ | — | — | — | — | ✓ |
| W1 mechanical | ✓ | ✓ | — | — | — | — | ✓ |
| W2 G2′ counter | — | ✓ | — | — | — | ✓ | ✓ |
| II.1 hull gate | — | ✓ | — | — | — | ✓ | ✓ |
| II.2 T2 strengthen | ✓ | — | ✓ | — | — | — | ✓ |
| II.3 σ_min wiring | ✓ | — | — | ✓ | — | — | ✓ |
| II.4 E5 transplant | ✓ | — | — | — | ✓ | — | ✓ |
| III boundary | ✓ | ✓ | — | — | — | — | ✓ |

Rules: S1 → W1 ∥ W2 (bd_bridge textual conflict expected, mod.rs-class);
Wave II packets pairwise: II.2 ∥ II.3 ∥ II.4 (disjoint except
characteristic.rs for II.3/II.4 — sequence those two); II.1 after W2 lands.
Integration sweep per wave with `cargo check -p truck123d` between merges;
one full verify per wave at composed HEAD.

## 4. Contracts frozen here (before any Wave I dispatch)

1. `FaceSolveCensus` gains `nodes_pruned_certified`, `nodes_dropped_at_floor`,
   `exhaustive` (derived). Signature per S1; Wave II.4/III consume read-only.
2. The G5 counter names (NLT pass, boundary root count, A3-finishable
   fraction) and their trace-line emission order — per-pair-immediate,
   census_row_driver-compatible.
3. `hull_gate.rs` public surface: `separation_depth_histogram(pair) ->
   HullSeparationCensus` (counter struct), so Wave II.1 flips control flow
   without touching the census body twice.
4. The absence-theorem predicate, frozen as a function name and signature:
   `absence_certificate(census) -> bool` ≡ `exhaustive ∧ nontransverse==0 ∧
   boundary_roots==0 ∧ nlt_pass` — implemented in S1 as a counter-derived
   boolean BEFORE it gates anything.
5. All certificate math keeps the outward-rounded discipline (next_down/
   next_up; the `Expansion`/`CertifiedInterval` precedent) — float search,
   certified decisions, per A1 consequence 2.

## 5. Acceptance gates (unchanged from doctrine)

- Certified set equal-or-grown on every fixture battery, per change.
- Counters additive; per-stage walls sum to the row wall.
- No gate widened; the dovetail and every typed refusal survive unchanged.
- Byte-exact LOOK_TRACE ordering maintained (E5's streaming-flush contract).
- G2′/G5 counters are instruments: they change no verdicts in Wave I.

## 6. Sequencing summary

1. Commit this spec. Land the stranded sampler deliveries (slot 10
   `ee90d069` primary, slot 7 `8f32af04` compare-and-supersede, slot 1
   ADM-2E) — batched into S1's integration sweep, not before.
2. Author + dispatch S1 (normal loop, full verify). Run ONE instrumented
   monocoque census; G1+G5+exhaustiveness read out of one stderr.
3. Author + dispatch W1 ∥ W2 on the S1 base.
4. Read G2′ histogram + G5 yield → author Wave II packets that the numbers
   justify; G4 (LOOK_NEWTON_PROBE, already landed) picks gates-vs-SCT.
   **AMENDED 2026-09-20, owner directive: Wave II ships without readout
   gating.** All four Wave II packets are authored pre-readout (the ~300-550
   LOC per packet with every device landed makes full authoring cheaper than
   the calendar time of gated census runs; the census readout steps in §6.2
   become optional evidence, not dispatch prerequisites). The sequencing that
   survives is write-set arithmetic only: II.1 after W2 lands (its
   hull_gate.rs substrate), II.3 → II.4 (shared characteristic.rs leaf
   pipeline), II.2 free-running.
5. Wave III per §2; re-run monocoque, then engine_cover once, against the
   model's prediction (analysis-first: the prediction precedes the run).

## 7. Wave manifest (empty; filled at integration)

- base SHA: (S1 landing merge)
- packets / commits / integration amendments: —
- verifier version: one-verify (per-wave composed-HEAD battery)
- final integrated SHA: —
