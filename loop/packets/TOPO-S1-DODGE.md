# WORK PACKET TOPO-S1-DODGE — the dovetailed dense dodge + gate totality (G3)

Status: **READY (dependency-gated on TOPO-PROBE-2's landing)**. The theory of
record is `docs/RECURSIVE_TOPOLOGY_SPEC.md` (S1/S1-C, G3, Theorem C, section 8
items 3 and 6). This is the spec's MINIMAL COMPLETENESS FIX: the measured R
leaves on pairs 105/108/144/147 fired after exactly three Tangential candidates
at depth <= 3, which per S1-C is the expected behaviour of a fixed 3-candidate
dodge when |Bad_k(X)| >= 3 — "not evidence about the geometry".

## BRANCH GUARD (worker stop condition — load-bearing)

If TOPO-PROBE-2's REPORT.md branch verdict for ANY probe class is
`control-data-degenerate` (both r* ways ~1e-20 or worse), STOP with SPEC_GAP
before implementing: the sane-r* premise of the dense dodge is refuted and the
program rebooks toward X2. Record the verdict lines verbatim. If the verdict is
`evaluator-bug`, `sane`, or `dodge-failure`, proceed — the dodge is mandated on
all three (S1-C is unconditional).

## Segments

1. **Dense candidate sequence (S1)**: extend `gate_validated_split`
   (characteristic.rs:4070) from the fixed list {m, m+w/8, m-w/8} to the
   spec's dense middle-half sequence m, m+-w/8, m+-w/16, m+-3w/16, ... ,
   accepting the first plane whose FaceSolve succeeds AND whose new 2-faces
   pass the landed face-solve path. Keep `shifted_split`'s root-dodging as the
   fallback among accepted planes (FaceKey stability composed as landed).
2. **Dovetailing (S1-C)**: candidate face solves run round-robin with
   geometrically growing budgets so a bad candidate (FaceSolve that never
   finishes) cannot block a good one. Per-candidate budget seeds from the
   landed face budgets (40/4096/1e-9); growth factor 4; cap the total dodge
   budget at 8x the landed per-pair face budget — exceeding it is a typed
   REFUSED with provenance `dodge_budget`, never a hang.
3. **Totality (G3)**: every leaf consumed by the seed stage emits exactly one
   verdict record {EXCLUDED, CERTIFIED, FOLD-less-R, REFUSED(provenance)} with
   its consumer path (`recursive_gate_partition` / first-order / straight-to-
   dovetail). A candidate whose gate census is nodes=0 while its broad-phase
   contact leaf exists is an ASSERTION failure in diagnostic builds and a
   typed census record `totality_violation` in release — this is the 89/119
   class (nodes=0 in TOPO-GATE-1-ACCEPT.json). The routing provenance lines
   are LOOK_TRACE-gated (the PROBE-2 D4 recipe, now permanent).
4. **Census**: `gate_dodge` counters (candidates tried, accepted index,
   dovetail rounds, budget refusals) and `totality_records` join the existing
   gate census head; new named fields only. The sanctioned-counter-semantics
   rule applies: landed counter-expectation suites update inline with
   justification.
5. **Acceptance rerun**: the f1/monocoque census recipe at the landed HEAD,
   2 serial door runs, counters bit-identical excluding wall-clock. Record
   per-pair walls against TOPO-GATE-1-ACCEPT.json (the falsifying comparison:
   pairs 105/108/144/147 must leave the 69-126 s class or the packet FAILED
   its fitness claim — record honestly either way).

## Hard constraints

- The dovetail is never edited; R leaves re-enter it unchanged (C1 direction
  identity). The face solver's verdict semantics are unchanged; the dodge only
  chooses candidate planes and budgets.
- No wall clock in any verdict or counter. Canonical order everywhere.
- cargo via the cargoq shim; long runs from script FILEs, detached, polled;
  ASCII prints (cp1252).

## Pre-made judgements

1. The dense sequence is the spec's example (m, m+-w/8, m+-w/16, m+-3w/16,
   ...) capped at 16 candidates; exceeding it before success is
   REFUSED(dodge_exhausted) — S1-C guarantees termination in theory, budgets
   guarantee it in the build.
2. The dodged plane is accepted even when it cuts a certified root box
   (transversal crossing = F1(ii)-certifiable); the landed root-dodging
   applies only to choosing among ACCEPTED planes (FaceKey stability), not to
   rejecting candidates. This supersedes the landed compose-order — record in
   the ledger (sanctioned by the spec's G1 note).
3. Totality records are emitted at the SAME site for every consumer path so
   the census cannot double-count a leaf.
4. h_min = 2^-24, N_max = 2^16 unchanged (retuning is a new packet).

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green (all-targets
   resource caveat: every named test target must compile and run).
2. New suite `lp_topo_s1_dodge`: (a) a synthetic multi-fold leaf where the
   3-candidate list refuses and the dense sequence succeeds; (b) dovetail
   ordering: a never-finishing candidate does not block a good one (budget
   growth observable in counters); (c) totality: every leaf of the fixture
   carries exactly one verdict record; (d) the nodes=0 assertion fires on a
   constructed bypass fixture.
3. Landed suites green scoped: lp_gate1_recursive, lp_gate0_face_complete,
   lp_topo5_subdiv, lp_topo3_ledger, lp_topo_local_m12, lp_topo_probe1.
4. The acceptance rerun (segment 5) committed as
   `loop/results/TOPO-S1-DODGE-ACCEPT.json` with the falsifying comparison
   against TOPO-GATE-1-ACCEPT.json stated in its verdict field.
5. RESULT.json AT THE WORKTREE ROOT. COMMIT BEFORE writing RESULT.json.

```yaml
id:          TOPO-S1-DODGE
contract:    [TOPO-S1-DODGE]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-PROBE-2]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_topo_s1_dodge.rs
  - docs/RECURSIVE_TOPOLOGY_SPEC.md
read_allow:
  - loop/results/TOPO-GATE-1-ACCEPT.json
  - probe_out/
  - docs/RECURSIVE_TOPOLOGY_SPEC.md
  - docs/RECURSIVE_CERTIFIED_GATE_SPEC.md
tests_required: [truck123d/tests/lp_topo_s1_dodge.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn gate_validated_split' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn recursive_gate_partition' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn dovetail_directions' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'TOPO-GATE-1-ACCEPT' loop/results/TOPO-GATE-1-ACCEPT.json"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn interior_critical_seeds' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 30, ctx_tokens: 110000}
```
