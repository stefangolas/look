# WORK PACKET TOPO-ADM-WIRE-1 — wire the certified membership escalation into the admission path (the wiring-gap fix)

Status: **READY (dependency-gated on TOPO-GATE-BUDGETS; write sets clash until it lands)**.
Verdict of record: `probe_out/2026-09-25/REPORT.md` — branch verdict **`wiring-gap`**
for the admission layer. The measured facts this packet builds on:

1. The monocoque's actual carriers are **unit weight** (45696 + 16800 control
   weights exactly 1.0); the landed six-stage containment cascade certifies them
   exactly (ConstantWeight stage, rel width ~3e-16, closes at the production 1e-4).
2. The landed membership routes certify **212/212** sampled real contact cells
   (31 Inside / 75 Outside, **0 Indeterminate**, both routes agreeing).
3. Yet production refuses `E_UNSUPPORTED_ENVELOPE` / witness
   `uncertified_containment`: `clear_flux`
   (`truck123d/src/bd_bridge.rs:15426`) witnesses a clear cell with ONE ray-cast
   (`classify_point`, unit arm, or `classify_point_rational`, rational arm) and
   its `MembershipVerdict::Indeterminate` arm (`:15457`) refuses immediately.
   The landed alternate route and the landed cell-refinement machinery are
   never consulted. That is the gap this packet closes.

THIS IS A PRODUCTION CONTROL-FLOW TASK (design class). The refusal arm gets a
bounded, deterministic, soundness-preserving escalation ladder. It is NOT a
tolerance change, NOT a loosened predicate, and NOT a guess: every admit must
carry a certified membership verdict from landed machinery, and exhaustion is
the SAME typed refusal as today, only recorded.

## The escalation ladder (pre-made design)

In `clear_flux`'s `MembershipVerdict::Indeterminate` arm, replace the immediate
`Err(BooleanVolumeRefusal::MembershipIndeterminate)` with a bounded ladder:

1. **Rung 1 — the alternate route.** If the unit arm's `classify_point` was
   Indeterminate, consult `classify_point_rational` (the landed M12 route,
   `bd_bridge.rs:14965`) on the same witness point, and vice versa. A certified
   verdict wins. (The probe measured both routes agreeing on every sampled
   real cell; disagreement is itself diagnostic — record it, never average.)
2. **Rung 2 — witness-point sweep.** The clear-cell lemma says the verdict at
   ONE point applies to the whole cell; the centre may be pathological while
   the cell is not. Query the fixed deterministic quarter-points
   (`(1/4,1/4) (1/4,3/4) (3/4,1/4) (3/4,3/4)` of the cell square) in canonical
   order; the first certified verdict wins.
3. **Rung 3 — certified bisection.** Bisect the cell once into quadrants;
   each child inherits clearness (a child of a boundary-disjoint connected
   cell is boundary-disjoint and connected — the subset argument the worker
   must verify against the landed clear-cell definition and RECORD in the
   RESULT). Re-witness each child (rung-1 logic, its own quarter-point sweep
   elided: child centre only). A certified child contributes its flux
   bracket; the parent's bracket is the union of the children's. Any child
   still Indeterminate exhausts the ladder.
4. **Exhaustion is typed and recorded, never guessed.** If every rung is
   exhausted, return `BooleanVolumeRefusal::MembershipIndeterminate` exactly
   as today, plus a `MembershipEscalationRecord` (mirror the landed
   `FoldDirectionRecord` pattern from TOPO-T3-D: typed struct, recorded in
   the census, deterministic content) and the counters
   `membership_escalation_rung1_used`, `_rung2_used`, `_rung3_used`,
   `_exhausted`. Routing to refusal is unchanged in kind.

Ladder cap is a named constant (`MEMBERSHIP_ESCALATION_DEPTH`, one bisection
level — rung 3 does not recurse). Determinism: canonical order everywhere, no
wall clock in computed quantities, no HashMap iteration in any output.

## Soundness rules (non-negotiable)

- Only a `MembershipVerdict::Inside`/`Outside` from the LANDED
  `classify_point`/`classify_point_rational` machinery may drive an admit.
  No new classification logic, no tolerance relaxation, no heuristic.
- The clear-cell subset argument (rung 3) must be verified against the
  landed definition and cited in the RESULT. If it does NOT hold as landed,
  STOP: that is a SPEC_GAP (escalate; do not force the design).
- `TOPO_PROBE` flag behavior is unchanged: the existing
  `topo_probe_record_site` call in the Indeterminate arm stays (it now fires
  only on ladder exhaustion, which is the intended semantic).

## Falsifying comparison (the acceptance experiment)

The census recipe (2B): release build `-p truck123d --locked` via the cargoq
shim, cdylib staged as `truck123d.pyd` (sha256 + HEAD recorded), SERIAL door
runs from `corpus/ttc`, ONE fresh python per run, the row run TWICE, counters
bit-identical excluding wall-clock keys enforced by the driver. Write
`loop/results/TOPO-ADM-WIRE-1-ACCEPT.json` (the TOPO-T3-P2-G1 precedent;
outside the worker commit is fine, the driver writes it after RESULT).

- `f1/monocoque`: the `membership_indeterminate` refusal must be GONE.
  `membership_cells_certified > 0` in the trace. The row either completes or
  refuses LATER with a DIFFERENT typed witness (a downstream refusal is a
  SUCCESS for this packet as long as membership certified — record it, do
  not chase it). Compare counters vs `loop/results/TOPO-T3-D-ACCEPT.json`:
  every non-`*_us` counter that changes needs one line of justification in
  the RESULT; the escalated admits are expected and justified.
- `f1/nose`: the A4 horizontal check. One run through the same driver; the
  refusal/witness recorded per the same rules. If the nose path cannot run
  in budget, record `not-run` with the exact reason in RESULT and REPORT —
  the generality gap stays honestly open, never papered over.

## Hard constraints (house rules, verbatim)

- All cargo invocations go through the queue (the `cargo` on PATH IS the
  queue shim). Do not invoke cargo by absolute path; do not unset the shim.
- No unwrap/expect/panic on new paths (H-1); float assertions in the new
  test file need the same-line `// H-3` opt-out.
- No new geometric primitives where landed ones exist. Reuse
  `classify_point`, `classify_point_rational`, `cell_flux_certified`, the
  census drivers at their landed sites (re-verify cites at HEAD before use —
  TOPO-GATE-BUDGETS and TOPO-PROBE-3 have both moved this file since the
  probe's line numbers were recorded).
- ASCII prints. Long runs detached from script FILEs, never foreground.

## AMENDMENT (orchestrator, 2026-09-25, after attempt 0001's SPEC_GAP)

Attempt 0001 landed the ladder (commit 67b6c4dc, fully tested, all scoped
suites green) and honestly reported the acceptance falsified: the escalation
counters are all 0 because **the row refuses in `contact_cover` /
`cover_boxes` (the fixed `MAX_WORK = 1 << 22` work budget,
`bd_bridge.rs:11761`) BEFORE any `clear_flux` call**. PROBE-3's A1 site table
was derived from the landed payload (its Anomaly 1), not a live run; the live
instrumented run locates the ORIGIN at the cover work budget. The diagnosis
is superseded; the ladder stays.

**Phase 2 — the computed cover-work budget** (this amendment; the
GATE-BUDGETS pattern one layer earlier):

1. State the cost model FIRST (the cost-model law): per-op cost × op count =
   predicted wall for cover construction on the monocoque row, and name the
   counter that would falsify it — before changing any constant.
2. Replace the fixed `MAX_WORK` refusal with a computed budget derived from
   the measured cost model (the landed per-pair computed-r* adaptive-budget
   pattern is the precedent; a measured-budget constant is acceptable if the
   derivation is recorded). This is a COMPUTATIONAL budget, not a
   certificate predicate: soundness is untouched; a work-budget refusal is
   "not enough compute", never "not certifiable".
3. The typed refusal on budget exhaustion stays typed and recorded (add
   `cover_work_budget_exhausted` counters: requested, granted, spent).
4. Phase-1's ladder then gets its live exercise: with the cover built, the
   clear cells reach `clear_flux`, and the escalation counters must go
   nonzero on the real row.
5. Phase-2 acceptance = the ORIGINAL acceptance, unchanged: monocoque 2
   runs bit-identical excluding wall-clock, `membership_indeterminate`
   refusal GONE, `membership_cells_certified > 0`; nose recorded (or
   honestly `not-run`).
6. STOP CONDITION (added): if the computed budget implies cover work that
   cannot complete within the census ceiling (600 s), STOP and record the
   arithmetic — the row needs the budget re-scope decision escalated, not a
   silent larger constant.

## Stop conditions

1. The clear-cell subset property fails to verify as landed -> SPEC_GAP.
2. Any landed test asserts a refusal on a fixture that the ladder now
   certifies: UPDATE the expectation in place with the justification
   (sanctioned counter-semantics change, session-50 rule) — but if the
   flip contradicts the clear-cell lemma, that is stop condition 1.
3. Any rung would need NEW math (not a re-entry into landed machinery) ->
   SPEC_GAP; the ladder is wiring only.

## Deliverables

- `truck123d/src/bd_bridge.rs`: the ladder in `clear_flux`'s Indeterminate
  arm + `MembershipEscalationRecord` + the four census counters.
- `truck123d/tests/lp_topo_adm_wire.rs` (new): flag-off ladder evidence —
  a synthetic clear cell whose centre witness is Indeterminate but whose
  quarter-point witnesses certify (rung 2 closes); a bisection case (rung 3
  closes); an all-rungs-exhausted case returning the unchanged typed
  refusal with a populated record; determinism (two calls, identical
  records).
- `docs/RECURSIVE_TOPOLOGY_SPEC.md`: a short admission-wiring subsection —
  the ladder, the subset argument, the exhaustion semantics.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green.
2. New suite `lp_topo_adm_wire` green (all four cases above).
3. Landed suites green scoped: lp_topo3_ledger, lp_topo5_subdiv,
   lp_topo_local_m12, lp_topo_probe1, lp_topo_probe2, lp_topo_s1_dodge,
   lp_topo_e4_float, lp_topo_t3_p2_g1, lp_topo_t3_d, lp_topo_probe3.
4. The acceptance experiment: `loop/results/TOPO-ADM-WIRE-1-ACCEPT.json`
   written by the driver, monocoque 2 runs bit-identical excluding
   wall-clock, `membership_indeterminate` refusal gone,
   `membership_cells_certified > 0`; nose recorded (or honestly `not-run`).
5. RESULT.json AT THE WORKTREE ROOT. COMMIT BEFORE writing RESULT.json.

```yaml
id:          TOPO-ADM-WIRE-1
contract:    [TOPO-ADM-WIRE-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-PROBE-3, TOPO-GATE-BUDGETS]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_topo_adm_wire.rs
  - docs/RECURSIVE_TOPOLOGY_SPEC.md
  - loop/results/TOPO-ADM-WIRE-1-ACCEPT.json
read_allow:
  - probe_out/2026-09-25/REPORT.md
  - probe_out/2026-09-25/
  - loop/results/TOPO-T3-D-ACCEPT.json
  - loop/results/TOPO-T3-P2-G1-ACCEPT.json
  - loop/results/TOPO-PROBE-3.json
  - docs/RECURSIVE_TOPOLOGY_SPEC.md
  - docs/F1_HYPERCAR_GAP_REGISTER.md
tests_required: [truck123d/tests/lp_topo_adm_wire.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn clear_flux' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn classify_point_rational' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'MembershipIndeterminate' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'wiring-gap' probe_out/2026-09-25/REPORT.md"}
  - {id: A5, min: 1, cmd: "grep -cE 'FoldDirectionRecord' truck123d/src/atlas/characteristic.rs"}
  - {id: A6, min: 1, cmd: "grep -cE 'fn contact_cover' truck123d/src/bd_bridge.rs"}
  - {id: A7, min: 1, cmd: "grep -cE 'uncertified_containment' truck123d/src/marshal.rs"}
budget:      {turns: 30, ctx_tokens: 120000}
```
