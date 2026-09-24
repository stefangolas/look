# WORK PACKET TOPO-T3-P2-G1 — the fold leaf, multi-crossing pairing, 2-face exclusion, canonical face store

Status: **READY (dependency-gated on TOPO-S1-DODGE's landing)**. Theory of
record: `docs/RECURSIVE_TOPOLOGY_SPEC.md` T3/T3-A, P1/P2/P2-C, F1/F2, G1/G2,
G4. This packet upgrades the gate's certificate set: the FOLD leaf (T3 —
Krawczyk on H=(G, d.tau) certifies a single-arc fold leaf directly instead of
handing it to the dovetail), certified multi-crossing pairing (P2/P2-C —
replacing the landed judgement-7 multi-arc reclassification to R), 2-face
exclusion (F2 — the landed gate never certifies Z off the box edges), and the
canonical face store (G1 — roots shared by global ID across leaf faces, the
substrate for the gluing theorem G2 and the dangling-vertex report G4).

## BRANCH GUARD (worker stop condition — load-bearing)

If TOPO-S1-DODGE's acceptance rerun still shows R leaves on any of the
monocoque hard pairs whose provenance is NOT `dodge_budget`/`dodge_exhausted`,
record the per-pair census verbatim and CONTINUE (this packet's certificates
are the spec's answer to residual folds). If TOPO-S1-DODGE stopped with
SPEC_GAP (control-data-degenerate branch), STOP with SPEC_GAP too — the
certificate upgrades are wasted on an unusable substrate.

## Segments

1. **F2 first (it gates the rest)**: in the face-solve path, after the
   landed per-3-face solves, certify Z off every 2-face (box edge) of each
   leaf by 0 not-in [G] on the edge (subdividing the edge as needed; E3
   guarantees termination). Failure is the typed outcome `edge_meets_Z` —
   routed to R exactly as a Tangential face today (never a loop abort; the
   GATE-0 lesson).
2. **G1 canonical face store**: extend the landed FaceKey memo
   (characteristic.rs:1128) so a solved face's certified roots carry GLOBAL
   root IDs; a split re-solves nothing (the memo already does this) and both
   children reference the same root IDs (invariant I1: every point of Z on
   any leaf face lies in exactly one stored root box; Krawczyk refinement
   shrinks straddlers onto one side). Roots on the outer faces of B0 are
   stored the same way with a boundary flag.
3. **P2 slice uniqueness + P2-C pairing**: for a leaf with more than two
   stored crossings on its faces, build M = [[J](X); d^T] (d = the landed
   best coordinate e_k* — S2 says directional d is worth at most 6x and the
   coordinate version is the landed vocabulary), certify regularity by the
   interval norm test ||I - C M||_inf < 1 with C the float inverse of the
   midpoint, then pair the crossings CONSECUTIVELY by their l_d enclosures
   (Krawczyk-refined until disjoint) with the T2-O alternation check
   (entry/exit must alternate; a violation is the defect assertion). Refuse
   to pair without P2 — the spec's [0,3]x[1,2] counterexample is the test
   fixture.
4. **T3 fold leaf**: for a leaf with exactly two stored crossings where P2
   fails but Krawczyk on H = (G, g) succeeds (g = d.tau, d the coordinate
   direction; [grad g] via interval AD over the E4 differences), emit the
   FOLD verdict: single arc joining the two crossings, one strict extremum at
   the unique H-zero, per Theorem T3. The T3-A assertion (Krawczyk success
   with ZERO crossings) is a defect record, never a verdict. The residual-box
   machinery (residual_box_around, characteristic.rs:4263) is reused for the
   extremum's certificate box — O8 semantics unchanged.
5. **G4 dangling-vertex report**: with any REFUSED leaves present, the
   assembled graph reports dangling vertices (degree < 2) with their root
   IDs — the census gains `graph_vertices`, `graph_dangling`. The gluing
   theorem G2 itself is asserted only when no REFUSED leaves exist.
6. **Census + acceptance rerun**: new named counters only
   (`fold_leaves`, `p2_pairings`, `edge_exclusions`, `t3a_assertions`).
   The f1/monocoque census recipe at the landed HEAD, 2 serial door runs,
   bit-identical-excluding-wall-clock; the falsifying comparison is against
   TOPO-S1-DODGE-ACCEPT.json: R-leaf counts must not GROW, and any pair still
   in the slow class must show its provenance.

## Hard constraints

- The dovetail is never edited. T3 REMOVES work from the dovetail (fold
  leaves stop being R leaves); it never adds.
- The landed E/T/R routing vocabulary is extended, not replaced: EXCLUDED /
  CERTIFIED / FOLD / REFUSED map onto the landed census fields with new named
  fields for FOLD.
- No wall clock in verdicts or counters; canonical order; typed refusals only
  (never a loop abort — the GATE-0 A3' lesson); cargo via the cargoq shim;
  long runs detached from script FILEs; ASCII prints.

## Pre-made judgements

1. d = e_k* (best coordinate by |tau_k(c)|, the S2(2) rule) — NOT a general
   direction. Directional d is an optimization the spec deprioritizes; if a
   fold is degenerate in e_k*, the leaf is R (dovetail) exactly as today.
2. The interval norm test uses the infinity norm with C from a float
   midpoint inverse; failure falls back to the landed T2 path (never to a
   naked float decision — the predicate discipline).
3. P2-C's Krawczyk refinement of crossing boxes reuses the landed 1-D/3-D
   Krawczyk machinery at its landed sites; no new solver.
4. F2's edge subdivision shares the face solver's budget accounting (the
   40/4096/1e-9 constants); an edge that exhausts is `edge_meets_Z`, same as
   a capped face.
5. G1's root IDs are u64 sequence numbers assigned at first solve, canonical
   by (face key, root index) — deterministic across runs (the determinism
   suite asserts bit-identical ID assignment).

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green; every named
   test target compiles and runs.
2. New suite `lp_topo_t3_p2_g1`: (a) the [0,3]x[1,2] mis-pairing fixture —
   P2-C pairs consecutively and the alternation check holds; a constructed
   non-alternating case fires the defect record; (b) a fold fixture
   certifies FOLD with the extremum box, and T3-A fires on a constructed
   zero-crossing case; (c) an edge-crossing fixture routes `edge_meets_Z` to
   R; (d) gluing: a two-leaf synthetic pair assembles a 2-edge graph with
   shared root IDs; with one leaf refused, the dangling report names the
   vertex; (e) determinism: root IDs bit-identical across two runs.
3. Landed suites green scoped: lp_gate1_recursive, lp_gate0_face_complete,
   lp_topo5_subdiv, lp_topo3_ledger, lp_topo_local_m12, lp_topo_probe1,
   lp_topo_s1_dodge.
4. The acceptance rerun (segment 6) committed as
   `loop/results/TOPO-T3-P2-G1-ACCEPT.json` with the falsifying comparison.
5. RESULT.json AT THE WORKTREE ROOT. COMMIT BEFORE writing RESULT.json.

```yaml
id:          TOPO-T3-P2-G1
contract:    [TOPO-T3-P2-G1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-S1-DODGE]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_topo_t3_p2_g1.rs
  - docs/RECURSIVE_TOPOLOGY_SPEC.md
read_allow:
  - loop/results/TOPO-S1-DODGE-ACCEPT.json
  - loop/results/TOPO-GATE-1-ACCEPT.json
  - probe_out/
  - docs/RECURSIVE_TOPOLOGY_SPEC.md
  - docs/RECURSIVE_CERTIFIED_GATE_SPEC.md
tests_required: [truck123d/tests/lp_topo_t3_p2_g1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'struct FaceKey' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn residual_box_around' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn krawczyk4' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn gate_validated_split' truck123d/src/atlas/characteristic.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn interior_critical_seeds' truck123d/src/atlas/characteristic.rs"}
  - {id: A6, min: 1, cmd: "grep -cE 'RECURSIVE_TOPOLOGY_SPEC' docs/RECURSIVE_TOPOLOGY_SPEC.md"}
budget:      {turns: 40, ctx_tokens: 140000}
```
