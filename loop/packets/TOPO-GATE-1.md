# WORK PACKET TOPO-GATE-1 — the Recursive Certified Gate

Status: **READY (dependency-gated)**. Theory is closed by Addendum A (consolidated in
the spec of record): the four-way face outcomes (A3′), Lemma 3a with the validated
split, the Theorem 2 endpoint proof, Theorems 4′/9′ constants, Convention C1, and
Obligation O8. The dispatcher holds this packet until its dependencies land
(TOPO-GATE-0-FACE-COMPLETE, LP-DIAG-5-INTRA-PAIR-TIMERS, TOPO-P6-SPHERE).

## Specification of record

`docs/RECURSIVE_CERTIFIED_GATE_SPEC.md` (owner-authored 2026-09-23, base + Addendum A).
The packet defers to it for the algorithm (E/T/R leaf tests, the amended DFS loop with
validated splits, R-leaf K-tagging, face reuse, proposer changes), the correctness
claims, and the obligations. This packet adds the audit-grounded engineering decisions
and implements O8.

**AMENDED 2026-09-23 (adjudication of TOPO-GATE-0): the packet absorbs Part B (the
intra-pair per-phase timers) that TOPO-GATE-0 did not deliver.** Contract, unchanged
from the withdrawn LP-DIAG-5: per candidate pair, scoped timers (hull gate; 8 face
solves with B&B/Newton/Krawczyk splits; prune; per-direction contraction/Newton/Krawczyk)
accumulated on the pair's rayon thread and merged through the existing `run_pair_census`
fold; `seed_diag` gains `face_us/dovetail_us/contraction_us/krawczyk_us/newton_us/
prune_us/hull_us`; `trace_projection` gains the aggregate split (new named fields only -
the census driver ignores unknown heads); LOOK_TRACE-gated side-channel only; timers are
the only wall-clock quantities. The acceptance census in done-when 3 then yields the
per-phase table for the 18 hard pairs - the cost-model evidence - in the same run.

## Audit ground truth (measured 2026-09-23, this session)

- Hard pairs carry 2-3 broad-phase contact leaves, all refused; leaf count is uniform,
  so the 11-197 s spread is per-leaf size, not leaf count (falsifies the
  leaf-count-x-4860 hypothesis).
- The dovetail DOES attempt per-direction interval exclusion (`contract_square4`,
  2-7 of 24 directions excluded per hard pair, 34-545 contraction steps) but cannot
  exclude curve-carrying leaves: S_a's interval residual straddles zero there.
- The gate stops because the FIRST-1 stall rule keys on the E-exclusion margin only
  (`first_order_margin`, characteristic.rs:1829 - distance/width of the residual),
  which is identically zero on curve-carrying leaves; depth 6 / 16 global children /
  width 1e-6 ceilings then hand the leaf to the dovetail.
- The face solver is being completed by TOPO-GATE-0 (single-root-per-face and the
  Nontransverse loop abort are its two A3 violations, confirmed in source).
- Certified controls (85/87/121/123) never enter the dovetail (directions=0): they
  close at the gate. That is the target behavior for the hard pairs.

## Pre-made judgements (the section-10 obligations, resolved from the audit)

1. **Split rule: reuse `shifted_split`.** The spec's longest-edge bisection is the same
   width-halving class; the landed shift keeps certified root boxes whole and is
   FaceKey-stable. The 4-bisections-halve-width termination argument holds.
2. **Node identity: keep `NodeKey`.** The E/T/R partition stays node-aligned with the
   Dovetail(U)/ledger seam; the R leaves carry the same identity the current
   Unfinished partition carries.
3. **Budgets bind to DIRECTION IDENTITY.** The K-tagged e_k prefix reorders TRIAL
   order only; the 4*2^min(i,6) schedule stays attached to the canonical 24. (The
   owner's convention decision; implemented this way unless overridden.)
4. **T2′ face condition is the four-way outcome** from TOPO-GATE-0 per A3′: Empty |
   Complete | Tangential | Capped — Tangential and Capped both route to R with K(L)
   (never Subdivide); T2′ passes only on Empty/Complete.
5. **Validated splits**: implement `validated_split` (three candidate planes m, m±w/8,
   first non-Tangential wins; internal face outcome cached for both children) and
   Lemma 3a's guarantee comes with it. Keep `shifted_split`'s root-dodging within the
   plane choice where the two devices compose; FaceKey stability is preserved.
6. **O8 (unclipped residual boxes)**: R-leaf certificate boxes for S_{e_k} are centred
   at the proposal, cross leaf faces, and clip only to the margin-extended pair cell
   (`face_margin` device). `box_around`'s leaf clipping must not apply on this path.
   Seeds are recorded once by ledger enclosure-intersection.
7. **Multi-arc T leaves default to reclassification R** (the spec's own fallback)
   unless the entry/exit accounting closes cleanly; labeled seeds (sign(tau*_k) x
   outward sign) are additive census, not a ledger format change, in this packet.
8. **Face-solve cost is budgeted and counted.** N_max accounting includes face-solver
   nodes; the falsifying counters are `face_interval_nodes` (already landed) and the
   new gate census (E/T/R counts, depth histogram, face-cache hit rate, node count vs
   the l/h_T shape, smallest width reached per pair = the empirical h_T).
9. **Proposer changes** (1e-10 handoff, interval-arm-first faces, leaf-centre + |M_k|
   minimizer starts in R leaves) land here, soundness-neutral per Lemma 7; landed
   counter-expectation tests are updated inline with justification (the
   sanctioned-counter-semantics rule).
10. **Parameters**: h_min = 2^-24, N_max = 2^16 per pair; face budgets unchanged
    (40/4096/1e-9). Retuning requires a new packet.
11. **The dovetail is never edited** - R leaves enter it through the existing
    `interior_critical_seeds` interface with reordered directions (C1: budgets bind to
    direction identity) and O8-compliant boxes. The typed refusal semantics are
    unchanged.
12. **Determinism**: canonical stack order (children pushed low-before-high), canonical
    direction order, no wall-clock in any verdict or counter.

## AMENDED 2026-09-23 (adjudication of attempt 0001) — remaining scope

Attempt 0001 delivered the gate core and exited pre-commit (commit guardrail);
the orchestrator committed AS DELIVERED (f44b785d) and merged (66063683) after
independent scoped verification at the slot worktree (fmt/check green;
lp_gate1_recursive 7/7; lp_gate0_face_complete 4/4; lp_topo_probe1 green incl.
the P6 sphere fixtures; lp_topo_local_m12 102/102). **Part 1 is LANDED.** The
remaining scope of this packet, unchanged in contract:

1. **Production wiring** (stop condition 2 of 0001): swap the seed-local
   subdivision recursion's Unfinished-leaf path to consult
   `recursive_certified_gate` (Empty -> the certified-empty channel; Trace ->
   trace-ready with its seeds; Residual -> the typed UNFINISHED event feeding
   the dovetail exactly as today, K-tagged direction order per C1). The dovetail
   is never edited. Landed counter-expectation suites update inline with
   justification (the sanctioned-counter-semantics rule, judgement 9); the
   FIRST-1 supersession is recorded in the ledger with this landing.
2. **Part B intra-pair timers** (absorbed from GATE-0; bd_bridge.rs untouched
   in 0001): the contract above, unchanged.
3. **THE ACCEPTANCE EXPERIMENT (done-when 3)**: the f1/monocoque census rerun
   at the landed HEAD through the wired seam - the 18 hard pairs
   (76,77,78,80,89,105,107,108,112,119,140,144,145,147,178,179,180,181) with
   the per-pair walls recorded against the control-pair class (0.04-0.27 s) and
   the 1.6 s target (a prediction, not a gate); the gate census (empirical h_T
   = smallest width per pair, node count by verdict, R-leaf count - the
   done-when bar is ZERO R leaves) ships with it.

The wiring is soundness-neutral by construction (the gate's E/T/R partition is
verified; R leaves take the byte-identical dovetail path), but the census run
is its validation: the wired seam must keep every landed topo suite green and
the census counters bit-identical excluding wall-clock across the two door
runs, before the numbers are recorded.

## Done-when

1. fmt/check green; ALL landed topo suites green scoped (the FIRST-1 suite is updated
   for the superseded per-chain budget in the same landing, justification inline -
   this supersedes a landed invariant per the owner's spec, recorded in the ledger).
2. New suite `lp_gate1_recursive`: E/T/R soundness fixtures (a leaf with two arcs ->
   R or two-seed T per judgement 5; a turning-point leaf -> R -> dovetail certifies,
   Theorem 6's case; a certified-empty leaf; a certified one-arc T leaf).
3. THE ACCEPTANCE EXPERIMENT (A.7): the f1/monocoque census rerun at the landed HEAD -
   the 18 hard pairs (76,77,78,80,89,105,107,108,112,119,140,144,145,147,178,179,180,181)
   rerun with ZERO R leaves plus the soundness checks; per-pair walls recorded against
   the control-pair class (0.04-0.27 s) and the 1.6 s target (a prediction, not a gate).
   The gate census (empirical h_T = smallest width per pair, node count by verdict)
   ships with it.
4. P6 sphere fixture (TOPO-P6-SPHERE) still green at this HEAD.

```yaml
id:          TOPO-GATE-1
contract:    [TOPO-GATE-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  ["TOPO-GATE-0-FACE-COMPLETE", "LP-DIAG-5-INTRA-PAIR-TIMERS", "TOPO-P6-SPHERE"]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_gate1_recursive.rs
  - docs/RECURSIVE_CERTIFIED_GATE_SPEC.md
read_allow:
  - loop/packets/TOPO-GATE-0-FACE-COMPLETE.md
  - probe_out/
  - docs/TOPO_LOCAL_THEORY_M2.md
tests_required: [truck123d/tests/lp_gate1_recursive.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn shifted_split' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn interior_critical_seeds' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn first_order_margin' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn decide_sct' truck123d/src/atlas/tangent_cone.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn dovetail_directions' truck123d/src/atlas/characteristic.rs"}
  - {id: A6, min: 1, cmd: "grep -cE 'TOPO-GATE-0-FACE-COMPLETE' loop/PACKETS.jsonl"}
budget:      {turns: 40, ctx_tokens: 150000}
```
