# Witness Reduction Build Spec (admission layer)

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

**Status:** proposed program, written 2026-09-25. Root theory: the
owner-authored *Admission Layer: Witness Reduction Theorems*, archived
verbatim at
[`ADMISSION_WITNESS_REDUCTION_THEORY.md`](ADMISSION_WITNESS_REDUCTION_THEORY.md)
before any dispatch. Measured context: `probe_out/2026-09-25/PHASE0-STAGE-TABLE.md`
(the admission funnel 190.3 s: witness residue 93-121 s = 49-59%, gate 74.8 s,
cover 21.1 s) and the Phase 0 census counters. The program's acceptance is the
transferred TOPO-ADM-WIRE-1 done-when: f1/monocoque admits within the 600 s
ceiling, `membership_indeterminate` gone, `membership_cells_certified > 0`,
outputs bitwise identical.

House rules apply: anchors re-derived by command before quoting; kernel
changes only through the packet loop (`loop/ORCHESTRATOR.md`); new
`Refusal`/evidence arms are booked in `docs/CERTIFICATE_MAPPING.md` first,
never drive-by edits; H-1 (no unwrap/expect/panic on new paths) and H-3
(same-line opt-out) as usual; all cargo via the cargoq shim; ASCII prints;
the cost-model law for every performance claim (per-op x op-count = predicted
wall, falsifying counter named); one-verify amendment — per-wave scoped
checks at merges, the single full verify at integrated HEAD.

## 1. Substrate audit (theory element -> landed machinery -> disposition)

| Theory element | Landed substrate | Disposition |
|---|---|---|
| Φ (the derivation): parse + hierarchy | `parse_patch` (bd_bridge.rs:10962), `with_hierarchies` (:12813) | **Reused unchanged** as Φ; W1 wraps it once per run |
| W (the witness functional) | `classify_point` (:12683), `classify_point_rational` (:14965), `compound_indicator` (:22068) | **Reused unchanged**; signature changes from `&[VolumeRow]` to the shared `&ParsedOperand` |
| The funnel driver | `integrate_patches_global` (:16160) — owns cover accounting, residual queue, clear-cell census, Phase 0 timers | **Integration seam for every wave**; no new pipeline stage |
| Clear-cell partition | `cover_boxes` (:15483), `is_clear` (:15466), `stats.clear_cells` | **Reused unchanged**; G_adj consumes its output |
| Dyadic cell addresses | `ParamCell` (split/diameter/intersects) | **Reused**; Samet neighbor-finding is new but tiny |
| Escalation ladder D + records | `MembershipEscalationRecord`/census (ADM-WIRE-1, landed) | **Reused unchanged** as the per-cell fallback (Cor 2.1) |
| Certified crossings | gate `CriticalSeed {point, domain: Box4, direction, route}` (characteristic.rs), `certify_square4`/`krawczyk_certifies` strict inclusion, G1 canonical store | **Reused unchanged** — the gate's output is the crossing certificate; no new geometric certification |
| The 3x3 Krawczyk system F(t,s) = p(c(t)) − q(s) | the landed SSI square-system evaluators + pair `jacobian` (interval q_s, q_t) | **Reused**; W4 assembles det J_F from landed interval evaluators |
| Union-find precedent | LP-TOPO-3-LEDGER union-find over patch indices (bd_bridge.rs:17276-17944); `arrangement.rs` find() | **Adapted additively**: XOR-offset labels (T4) |
| Hull hierarchy pattern | `atlas/bvh.rs` (CT-200): std-only, caller-supplied `LeafHull`, outward-rounded, deterministic median build | **Reused as the builder** for the 2D projected hierarchy (T5): different leaf input, same builder |
| Ray-cast integration seam | `with_hierarchies`/`cast_ray_with` (:12813/:12849) | **Reused**; W5 registers the projected hierarchy beside it |
| Stage instrumentation | Phase0Census (landed, attempt 0001) | **Reused** as the measurement instrument; keys stay `_us`-suffixed |

**Missing substrate (the only new geometric machinery):**

1. **The corridor instrument** (Cor 3.1 hypothesis 3, as amended in the
   archived theory: "certified disjoint from ∂B by Algorithm A applied along
   the path"). Algorithm A's predicate (`ranges_separate`) and the
   subdivision driver exist; the path-targeted application is new. W4.
2. **The certified B-rep edge correspondence** for A-internal adjacency
   (Theorem 2's cross-patch certificate). The keep-list is a patch set; no
   edge/φ structure is landed. W0 decides the contract; degradation to
   same-patch edges only is sound (more components, more witnesses) and is
   the default until the contract lands.

## 2. Governance (W0, before any wave)

- `docs/CERTIFICATE_MAPPING.md` amendment: the new typed refusal
  **`orientation inconsistency`** (Cor 3.2) with its witness payload (the
  two crossings / the odd cycle). No code in W0.
- The B-rep adjacency contract decision (admitted-inputs amendment to the
  theory doc §0): either (a) keep-lists carry certified edge/φ
  correspondences and cross-patch edges fire, or (b) same-patch-only by
  default with cross-patch edges landing in a later packet. Recorded either
  way; never implicit.
- The determinism contract restated for this program: sequential merges in
  canonical order for refusal tie-breaks (Lemma 4.3); thread-local counters
  + ordered reduction everywhere; every new timer key `_us`-suffixed.

## 3. Waves

**W1 — the shared derivation (T1; Prop 1.2 gives 1.96-2.44x on the funnel).**
`ParsedOperand`: parse + hierarchy computed once per run, immutable
(`&R`, no interior mutability; `Arc<R>` needs `Sync`), consumed by
`classify_point`/`classify_point_rational`/`compound_indicator`/
`integrate_patches_global`. New counters `witness_parse_cache_hits/_misses`
(rebaselined). Output-identity: bitwise by Theorem 1; verified by the
per-patch cover hash + witness-verdict fixtures.
NOTE: W1 is already in flight as the amended TOPO-INTEGRATION-COST
attempt; this spec ratifies it as the wave-1 landing.

**W2 — the projected-hull hierarchy (T5).** Per canonical direction: project
each keep-list patch's control hull to 2D, feed the CT-200 builder, register
beside `with_hierarchies`. Build once per (configuration, direction)
(Cor 5.2). The surviving-patch ray solve stays the existing witness contract
restricted to 2D. New counter `projected_hull_exclusions` (per ray).

**W3 — component witnessing (T2).** Build G_adj (same-patch dyadic edges;
cross-patch per the W0 contract), components, one witness per component
representative (Lemma 2.2 canonical order), ladder fallback per cell on
Indeterminate (Cor 2.1). Counters: `components`, `component_witness_calls`,
`per_cell_fallback_calls`. Falsifying comparison: witness call count before/
after against the measured 10,001.

**W4 — the corridor instrument + crossing propagation (T3).** The corridor:
Algorithm A applied along the segment outside T at path-targeted depth
(cost model: corridor length x depth x per-op, named counter
`corridor_exclusion_evals`). Crossing edges from gate `CriticalSeed`s +
`certify_square4` strict inclusion + assembled det J_F. Monotonicity per
the theory's Remark: a failed hypothesis adds no edge.

**W5 — labeled union-find + the orientation audit (T4).** XOR-offset
union-find over G_aug (label-0 edges from T2; label-1 edges from W4, with
the absolute fact), sequential canonical merges, `orientation inconsistency`
refusal on contradiction. Deliverable counter: `witness_calls_total` — the
measured Cor 4.2 quantity. The acceptance census runs here.

**Sequencing:** W1 -> (W2 ∥ W3) -> W4 -> W5. Write sets are disjoint except
the membership module of bd_bridge.rs, which W1 owns first; W2 lives in
`atlas/` (bvh-adjacent module + the registration seam); W3-W5 re-enter the
membership module serially. Waves are integration boundaries only — the
funnel driver refills behind landed work per the rolling dispatch doctrine.

## 4. Acceptance (the transferred done-when, per wave and at the end)

Per wave: fmt green; `cargo check -p truck123d --locked --lib` green; the
wave's new fixtures green (each theorem gets a fixture with a machine-checked
ground truth: T1 bitwise identity on a fixed query sequence; T2 the
component-partition invariance under merge order; T3 the crossing sign vs
the analytic oracle on a synthetic transversal pair; T4 the odd-cycle
detection and the path-independence of pi; T5 the projected exclusion on a
known miss); scoped landed suites green (lp_topo_adm_wire,
lp_topo_integration_cost, lp_gate1_recursive, lp_topo_t3_p2_g1,
lp_topo_t3_d, lp_topo_gate_budgets, lp_topo_s1_dodge, lp_topo3_ledger,
lp_topo_local_m12, lp_topo_e4_float, lp_topo_probe3, lp_topo_local_c).

Program acceptance (at W5, on a quiet host per the Phase 0 protocol — the
seed stage timer must read ~75 s canonical before any wall number is
trusted): f1/monocoque 2 runs, counters bit-identical excluding `*_us`,
the row admits within the 600 s ceiling, `membership_indeterminate` gone,
`membership_cells_certified > 0`, `witness_calls_total` reported against
Cor 4.2's prediction; a downstream refusal with a DIFFERENT typed witness is
a success (recorded, not chased); f1/nose recorded or honestly `not-run`.

## 5. Cost models (the law, stated before each wave's machinery)

- W1: k >= 10,001 invocations x t_Phi (measured in the Phase 0 data or one
  micro-fixture) = predicted wall saved; falsifying counter:
  `witness_parse_cache_misses`.
- W3: components x per-witness cost vs 10,001 x per-call cost; falsifying
  counter: `component_witness_calls` (predicted small constant per shell).
- W4: corridor evals per crossing x crossings; falsifying counter:
  `corridor_exclusion_evals`.
- W5: witness_calls_total == components-without-crossing-edges (Cor 4.2);
  falsifying counter: any witness outside a component representative.

A wave whose cost model cannot be falsified by its own counters does not
dispatch.
