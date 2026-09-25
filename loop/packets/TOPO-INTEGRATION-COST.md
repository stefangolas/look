# WORK PACKET TOPO-INTEGRATION-COST — measure then make the integration/refinement layer fast (the is_clear layer)

Status: **READY (dependency-gated on TOPO-ADM-WIRE-1 — landed)**.
Owner directive 2026-09-25: **the 600 s census ceiling STAYS. The integration
layer is SLOW and gets optimized** — no ceiling raise. This packet owns the
transferred TOPO-ADM-WIRE-1 acceptance.

Measured context (TOPO-ADM-WIRE-1 acceptance, in-commit): after the cover
blocker's removal, the integration `is_clear`/refinement layer is the single
largest row cost — **~112M work units ≈ 580–650 s extrapolated on
f1/monocoque** — vs the entire staged certified pipeline at 170 s (seed 74.8,
face 33.5, dovetail 27.0, krawczyk 24.4). The extrapolation came from the
worker's trace arithmetic; **no per-op attribution of this layer exists.**
That is why this packet is measurement-first.

## Segment 1 — the live instrumented probe (BEFORE any optimization)

All instrumentation behind `TOPO_PROBE=1` (the landed process-global flag;
flag off = behavior byte-identical). Run the f1/monocoque census row
instrumented, any step capped at 60 s (record `capped`):

1. **Work-unit distribution**: where do the ~112M units go? Per candidate
   pair, per cell, per refinement depth — a depth histogram and a top-N
   (pair, cell) concentration table. The six-fumbles lesson: distinguish
   op-count from per-op SIZE (products, enclosure widths) — record both.
2. **Dynamic attribution**: if the counters do not localize the cost,
   `loop/scripts/native_rip_sampler.py` on the staged pyd (the ORCHESTRATOR
   RIP-sampler recipe; diagnostic rebuild with strip=false +
   line-tables-only if symbolization needs it, TEMPORARY, revert after) —
   sampler + code-route read TOGETHER, never one alone.
3. **Static route read**: the exact code path a work unit travels (cite
   file:line at HEAD), and why that path is on the hot side.

Deliverable: `probe_out/<date>/integration_cost.csv` + REPORT section —
the cost model as `per-op cost × op count = predicted wall` for the
measured distribution, **and the counter that would falsify it**. The
probe is committed before the optimization is authored.

## Segment 2 — the optimization (soundness-neutral only)

Pre-made judgements (the worker picks from these after the probe; anything
outside them is a SPEC_GAP):

1. **Computed per-layer/per-pair budgets** (the GATE-BUDGETS pattern):
   budgets derived from the measured cost model, never magic constants.
2. **Choose-then-verify float prefilter** (the e4 pattern): a float
   computation PROPOSES (e.g. likely-clear, likely-resolved) and the landed
   certified path VERIFY; a proposal can only save work, never change a
   verdict. Soundness-neutral by construction.
3. **Memoization/interning of repeated enclosure evaluations** on the hot
   route (deterministic keying, no wall clock).
4. **Cheaper per-op enclosure** on the hot path (the six-fumbles class:
   per-op SIZE is a first-class counter).

Hard rules: no tolerance change, no predicate weakening, no `#[allow]`
without justification; no unwrap/expect/panic on new paths (H-1); float
assertions need the same-line `// H-3` opt-out; determinism (canonical
order, no wall clock in computed quantities); typed refusals only; cargo
via cargoq; ASCII prints; long runs detached from script FILEs.

## Segment 3 — the acceptance (the transferred ADM-WIRE-1 done-when)

The census recipe (2B): release build via cargoq, cdylib staged (sha256 +
HEAD recorded), SERIAL door runs, ONE fresh python per run, the row run
TWICE, counters bit-identical excluding wall-clock enforced by the driver.
`loop/results/TOPO-INTEGRATION-COST-ACCEPT.json`.

- **f1/monocoque: the row ADMITS within the 600 s ceiling** — the
  `membership_indeterminate` refusal GONE, `membership_cells_certified > 0`,
  wall_s ≤ 600 on both runs. A downstream refusal with a DIFFERENT typed
  witness is a SUCCESS for this packet (record it, do not chase it).
- **The falsifying comparison** vs the ADM-WIRE-1 acceptance: every
  non-`*_us` counter change justified in the RESULT; the integration layer's
  measured wall (probe vs post-fix) is the headline number — the packet
  states its predicted post-fix wall in Segment 2 and the census measures
  it. Missing the prediction is recorded honestly (fitness note), not
  hidden.
- `f1/nose`: one run through the same driver if in budget, else honestly
  `not-run` with the exact reason (the horizontal check stays open).

## Stop conditions

1. The probe shows the cost is dominated by work that is REQUIRED for
   certification at the landed tolerance (not overhead, not repetition) —
   record the arithmetic; that is a budget-scope decision for the
   orchestrator, not an optimization target. STOP.
2. Any optimization candidate would change a certified verdict path —
   SPEC_GAP, never force.
3. The falsifying counter contradicts the Segment-2 cost model after
   landing — record FAILED_FITNESS honestly with the measured-vs-predicted
   table.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green.
2. New suite `lp_topo_integration_cost` green: the probe fixtures (work-unit
   accounting correctness) + one optimization fixture per shipped mechanism
   (each proves the mechanism saves work AND preserves the certified
   verdict on a case that certifies, and preserves the typed refusal on a
   case that must refuse).
3. Scoped landed suites green: lp_topo_adm_wire, lp_gate1_recursive,
   lp_topo_t3_p2_g1, lp_topo_t3_d, lp_topo_gate_budgets, lp_topo_s1_dodge,
   lp_topo3_ledger, lp_topo_local_m12, lp_topo_e4_float, lp_topo_probe3,
   lp_topo_local_c.
4. The acceptance census: `loop/results/TOPO-INTEGRATION-COST-ACCEPT.json`,
   monocoque 2 runs bit-identical excluding wall-clock, **row admits ≤ 600 s
   both runs**, membership certified > 0; nose recorded or honestly
   `not-run`.
5. RESULT.json AT THE WORKTREE ROOT. COMMIT BEFORE writing RESULT.json.

```yaml
id:          TOPO-INTEGRATION-COST
contract:    [TOPO-INTEGRATION-COST]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-ADM-WIRE-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_topo_integration_cost.rs
  - probe_out/
  - loop/results/TOPO-INTEGRATION-COST-ACCEPT.json
read_allow:
  - loop/results/TOPO-ADM-WIRE-1.json
  - loop/results/TOPO-ADM-WIRE-1-ACCEPT.json
  - probe_out/2026-09-25/
  - docs/RECURSIVE_TOPOLOGY_SPEC.md
  - docs/F1_HYPERCAR_GAP_REGISTER.md
tests_required: [truck123d/tests/lp_topo_integration_cost.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn cover_boxes' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn contact_cover' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'is_clear' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'MAX_WORK|cover_work_budget' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn native_rip_sampler|SuspendThread' loop/scripts/native_rip_sampler.py"}
  - {id: A6, min: 1, cmd: "grep -cE 'TOPO_PROBE' truck123d/src/bd_bridge.rs"}
budget:      {turns: 35, ctx_tokens: 140000}
```
