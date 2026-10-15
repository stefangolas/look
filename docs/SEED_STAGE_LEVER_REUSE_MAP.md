# Lever Reuse Map — function-level, measured against the tree (2026-09-19)

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Companion to `SEED_STAGE_THREE_LEVER_SPEC.md`. Answers the spec's four
open reads and maps each lever onto landed code. Every claim verified
against HEAD (post LP-SEED-LEAF-ACCOUNTING 361e5f2a). Purpose: packet
authoring substrate — reuse everything landed, size only the true delta.

## Open read answers (spec section "Open reads")

**Read 1 (tracer domain exits): REAL BUILD, contained.** The production
tracer `continue_trace` (tangent_tube.rs:717, inner loop :758) terminates
at the domain edge: the arm at tangent_tube.rs:795-797 discards the
boundary-straddling slab and breaks. `TraceOutcome` (:676-695) has no
exit-face or exit-point field; the domain tested is the hardcoded [0,1]^4
unit cell with 0.05 margin (`outside_domain` :106-108), not the pair's
leaf box. Side finding: the last accepted anchor can be a full slab short
of the true face crossing. HOWEVER the exit-reporting pattern already
exists, landed and certified, in the inert census marchers:
`endpoint_face` (trace_march.rs:734-765) and `endpoint_face4`
(coverage4.rs:1321-1352) return the touched BoundaryFace with a
certified enclosure (`endpoint_enclosure` :671-690). L1 ports a proven
pattern into the production tracer (bisect the boundary-crossing slab to
a certified face point; add an exit event to TraceOutcome).

**Read 2 (adjacency): REAL BUILD, worse than the spec's framing.**
Adjacency does not exist at all — it is not merely stitch-internal. The
production stitch (`stitch_fragment_count`, bd_bridge.rs:17017-17062)
fabricates per-fragment seam ids (:17051-52) that STRUCTURALLY PRECLUDE
cross-fragment joins under `certified_incidence` (arrangement.rs:1050-
1069); it runs per candidate pair only (:17536) and never assembles
global curves. The only adjacency-aware type in the repo —
`SeamIdentity`/`SeamTable` (trace_march.rs:122-189) — is caller-supplied
with NO producer anywhere. Consequence: L1 requires a prerequisite
packet (populate a patch-adjacency structure per operand) plus replacing
stitch's fabricated-provenance shortcut. The spec's failure-mode row
"Adjacency is stitch-internal" is confirmed and escalated.

**Read 3 (transversality floor): still open, one file read** — not
addressed this pass.

**Read 4 (is the B&B deletable post-clearing): YES, most of it.** The
face system is ALREADY the square 3x3 free-minor system, and `krawczyk3`
(characteristic.rs:1461-1492) IS the preconditioned mean-value
interval-Newton operator — applied today exactly ONCE per B&B node
(:894), never iterated, so bisection does all localization. The node
budget is `max_nodes: 4096` (characteristic.rs:269, enforced :877).
Post-RES-POLY (division-free residuals -> tighter J(X)), a Krawczyk
ITERATION inside solve_face can replace most of the uniform B&B for the
certification arm. Honest limits: interval Newton cannot certify
ABSENCE on a wide box — the residual-exclusion prune (:883-889) and the
tangency classifier (:904-912, `face_tangency_evidence` :980-995) still
need subdivision for the Nontransverse/exhaustiveness verdicts. A
generic hybrid (Krawczyk step + prune + bisect under a Budget) exists in
vendor (truck-evidence/src/num/krawczyk.rs:86, inari-based) — vendor is
off-limits; the truck123d-native form reuses krawczyk3 +
krawczyk_certifies + split_free_box3 directly.

## L3 — pair-level certified exclusion: ~90% LANDED, unwired

The cleared polynomial G-tilde ALREADY EXISTS as a landed, tested type:
`HomogeneousPair` (homogeneous.rs:765-860, LP-ADM-2N1) — exact
`C_i = phat_i*wq - qhat_i*wp` per Lemma 2.3, cached first/second
partials, `centered_intersection` (:844). The depth-0 sign-scan
primitive ALREADY EXISTS: `TensorNet3::hull_component(axis)` (:715) and
the restrict-then-scan precedent `early_exit` (:944-948,
`sign_definite_hull` :907). Gap inventory:
1. `TensorNet3` has NO 4-D `restrict` (only 2-D ScalarNet/VectorNet
   restricts exist) — compose 2-D restricts on disjoint axes. ~50-100 LOC.
2. bd_bridge.rs never constructs `HomogeneousPair` — wiring only.
3. Insertion points: depth-0 test in `pair_projection_census` at
   bd_bridge.rs:17290-17294 (beside `pair_hull_disjoint`, before
   `hull_contact_leaf_boxes` :16271 at :17293); per-leaf test in the
   seed closure bd_bridge.rs:17326-17337 BEFORE `leaf_exclusion`
   (characteristic.rs:709). Note: what `ranges_separate`
   (bd_bridge.rs:14909) and today's `leaf_exclusion`/`residual_interval`
   (bd_bridge.rs:16929-16932 -> patch_range :10931) consume is the
   QUOTIENT hull P-Q, not G-tilde coefficients — L3 is strictly
   stronger and complements, per the spec.
True delta: ~200-400 LOC production (TensorNet3::restrict + wiring +
counters) + fixture tests. Write set: homogeneous.rs, bd_bridge.rs.

## L2 — float-first certify-last: the pattern ALREADY LANDED for 4x4

`polish` (characteristic.rs:1066-1093) is a plain-f64 64-iteration
Newton on the 4x4 system S_a, already used exactly as "float proposes,
interval decides": `solve_direction` (:1004-1062) samples (:1013-1033),
polishes (:1039), builds boxes via `box_around` (:1046, def :1719) at
radii 1e-6/1e-4/1e-2 (:1045), and `certify_square4` -> `krawczyk4`
(:1109-1110) decides. Same discipline documented in pair_system.rs
(`seed_polish_axis` :469, "polish is a starting box only, never a
certificate"). ONLY THE FACE SOLVE lacks the pattern. True delta:
1. A 3x3 float Newton on the face-restricted system (polish is hardwired
   to S_a) — f64 residual from `pair.residual` with fixed axis
   substituted, f64 Jacobian = midpoint of `free_minor3` (:1649) or a
   `free_minor3_point` mirroring `minor3_point` (:1385). ~30-50 LOC.
2. Proposal seeds: midpoints/corners of the free box; box-radius ladder
   reusing the :1045 pattern.
3. Optionally the Krawczyk-iteration form of Read 4 above.
Minimal diff: characteristic.rs ONLY (rework solve_face's proposal arm
:877-921; keep B&B fallback for exhaustion + the tangency arm). No
adapter change; krawczyk3/krawczyk_certifies (:1461/:1529),
inverse_square (:1548-1588, generic const-N) reused as-is.
NOTE: interval arithmetic here is hand-rolled outward-rounded [f64;2]
(characteristic.rs:1787-1828, next_down/next_up from contract.rs:35,40);
inari exists only in vendored truck-evidence.

## E5 — parallelism: ONE seam, careful merge contract

No rayon/std-thread parallelism exists in truck123d (Cargo.toml deps
:37-53; std::thread only in timer/caches thread-locals :6028/:11448 and
tests). The census pair loop is a single seam:
`pair_projection_census` (bd_bridge.rs:17259), loop at :17280.
Minimal diff: par_iter over candidates with pair_body = loop body
(:17281-17553) returning a per-pair (census-delta, trace-lines,
TimedSeedDiag); merge with `+=` / `BTreeMap::extend` (seed_codes :16598)
/ ordered concat (seed_diags, candidate-ordered — index :17355/:17416
preserves order) / MIN-merge for the two rank fields with the inf
sentinel (:17273-74, :17518-23). TRACE IS ORDER-SENSITIVE: stage
begin/end pairs and per-pair-immediate diag emission (:17367-17379) are
parsed positionally by loop/scripts/census_row_driver.py — buffer
per-pair lines, flush in candidate order after collect. Hazards:
`WORK_COUNTER`/`charge_work` and caches are thread-locals (:11448) —
per-thread budgets, merged separately if ever surfaced. ~200-500 LOC.

## L1 — component march: prerequisite chain (re-priced)

Slot-in: adjacency table built once after :17271; marcher replaces the
per-pair trace-and-count (:17119-17174 + :17536); exit handoff re-enters
`continue_trace` with the exit anchor's (u,v)/(s,t) coords (last anchor
is absolute; `slab.tangent` :520 is the gauge) via `SeedKind::Boundary`
on the entered face; containment re-certification primitive exists
(`certify_chart4`, chart4.rs:327). Packet chain:
1. ADJACENCY-SHIM: populate SeamTable per operand (patch-grid/topology
   neighbors) — the missing producer. Real packet, types exist.
2. TRACER-EXIT: port endpoint_face4's certified-exit pattern into
   continue_trace (bisect the straddling slab; TraceOutcome exit event;
   leaf-relative domain). Moderate surgery, proven pattern.
3. MARCH: component-level driver over surviving pairs.
Cross-pair shared state today: NONE (adapter rebuilt per pair :17312;
continue_trace carries no caches).

## Revised schedule shape (owner-question answer)

Serial irreducibles: RES-POLY lands (running), L1 chain (2 packets +
marcher), measurement runs (M0-2 baseline + engine_cover doctrine run,
600s-class each). L3 + L2 + E5 are ONE parallel worker-cycle the day
RES-POLY's contracts land (write sets: L3 = homogeneous.rs+bd_bridge.rs,
L2 = characteristic.rs only, E5 = bd_bridge.rs — textual mod.rs-class
conflicts expected at integration only). L2+L3 integration should be
coordinated with RES-POLY's adapter edit (bd_bridge.rs:16923-16982) —
same file, three branches, same base: wave-mode write-set pre-matrix
applies.
