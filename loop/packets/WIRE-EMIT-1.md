# WORK PACKET WIRE-EMIT-1 — the routing counters emit unconditionally, on refusals too, and the census derives its stage manifest from them

Status: **READY** (authored 2026-10-13; owner-directed — the execution
certificate, spec §8, applied to the census). The triple evidence gap
that cost three census runs to diagnose:

1. The tree-walk routing counters (`TreeWalkStats`:
   `policy_executions`, `grouped_fuse_executions`, `chain_executions`,
   ...) serialize into the facts JSON behind
   `if walk != TreeWalkStats::ZERO` — **the block omits itself exactly
   when everything is zero**, i.e. precisely when zero IS the finding.
2. The facts JSON only emits on the success path: a refused run carries
   no facts, no counters, no routing evidence at all.
3. The census driver aggregates none of the trace stream into a stage
   manifest, so every diagnosis is post-hoc grep archaeology.

```yaml
id: WIRE-EMIT-1
class: mechanical
crates: [truck123d]
write_allow:
  - truck123d/src/bd_bridge.rs
links: [C1-emit-walk]
target_level: 2
```

## Task

1. **Unconditional wiring emission.** Remove the
   `walk != TreeWalkStats::ZERO` guard at the facts serialization site
   (anchor `bc076_wiring`): the block ALWAYS appears, with explicit
   zeros. A zero is evidence; the emission layer may not hide it.
2. **Routing evidence on refusals.** When a boolean row's facts/refusal
   path exits early (admission refusal, realize refusal), the refusal
   payload / trace carries the same wiring block (the walk stats AT the
   point of refusal). A refused run must answer "how far did the
   routing get" without archaeology. Reuse the existing refusal-detail
   plumbing (`REFUSAL_DETAIL` / `set_refusal_detail`) — the block rides
   the typed refusal's payload.
3. **No behavior change.** Counters, routing, verdicts: untouched. This
   is emission only (the FUSE-OBS-1 pattern).

## Callers

- Assembly-map link: C1-emit-walk (row-census) — the wiring counters
  ARE the walk's observables; target_level 2 unchanged.
- Consumers: the census driver (harness, orchestrator-owned) gains
  `stage_execution` parsed from these fields at its next adjudication —
  the driver-side aggregation is harness work and follows this packet
  without one.

## Five sections

1. **Claim.** Every census run — success or refusal — carries its
   routing decisions as structured fields: `policy_executions`,
   `grouped_fuse_executions`, `chain_executions`, `chain_steps`, plus
   the existing realization/funnel counters, on BOTH the facts and the
   refusal paths. The census-3 question ("did the grouped path run?")
   becomes a field read, not 600 KB of grep.
2. **Causal chain.** L1 the walk stats serialize unconditionally ->
   L2 refusal payloads carry them -> L3 the census driver surfaces them
   as `stage_execution` -> L4 verdicts annotate anomalies (expected-
   profile diffs) at adjudication.
3. **One observable per link.** L1: a unit test with an unexercised
   walk asserting the block appears with explicit zeros. L2: a unit
   test where a typed refusal's payload carries the walk stats. L3/L4:
   the orchestrator census rerun's verdict JSON containing
   `stage_execution`.
4. **Pre-registered outcome table.**
   - (a) The refusal path cannot carry the payload without changing
     refusal semantics -> attach via the existing detail map only; if
     that is insufficient, STOP and file (payload-shape decision).
   - (b) Serialization cost measurably slows the row -> the block is
     O(1) fields; if evidence contradicts, STOP and re-design (sampling).
   - (c) A suite asserts the OLD omission behavior (the `!= ZERO`
     guard) -> update the assertion and say so; that assertion encoded
     the anti-pattern.
5. **Real-data run.** The orchestrator's next census run (the BO-072
   adjudication rerun) quotes `stage_execution` from its verdict.

## Done-when

- `cargo fmt --all -- --check` green; `cargo check -p truck123d
  --locked --all-targets` green at `-j 2` or lower.
- The battery suites green (quote counts): bo070_ship_mono,
  bo061_probe_policy, bc076_wiring, bo060_consumers,
  bo071_tangency_probe.
- The two new unit tests green (unconditional emission; refusal-payload
  carry).
- `python loop/assembly/check.py --all` levels unchanged.

## House rules and traps

- All cargo through the shim; `CARGO_TARGET_DIR` pinned; `-j 2` or
  lower; H-3 same-line opt-outs; RESULT.json AT THE WORKTREE ROOT;
  commit BEFORE writing RESULT.json.
- bd_bridge.rs shared with any running split packet — your regions are
  the facts serialization site (anchor `bc076_wiring`) and the refusal
  detail plumbing.

## Stop conditions

- The refusal payload shape cannot absorb the block without a semantic
  change -> STOP with the shape proposal.
