# WORK PACKET LP-SEED-CLOSE-1 — a certified-disjoint pair closes as curve-free; it does not route into projection to refuse NoTrace

Status: **READY** (authored 2026-09-30 at HEAD db57040b). Class: design
(flow repair, soundness-neutral). Evidence basis: the session-65 census
(LP-FLUX-WAVE-CENSUS) pair ledger — of 233 candidate pairs, **84 pairs
certified their seed stage EMPTY and then refused typed
`refused:projection`** with `net_gap ≈ 9-15` (control-net gaps an order
of magnitude beyond contact scale) and 2-5 leaves each. These pairs are
CERTIFIED DISJOINT: their leaves carried certified exclusions
(`seed_leaf_excluded_certified = 114` door-level), the seed stage
returned `Ok` with an empty seed set — and the pipeline then routed them
into projection, where `project_pair_tubes` on zero seeds refuses
`TubeRefusal::NoTrace` (tangent_tube.rs, the `census.traces == 0` arm at
~1317). A pair with no contact curve contributes nothing to the
arrangement; refusing it typed is a flow defect that (a) pollutes the
refusal distribution (84 of 159 pair-level refusals are this class), and
(b) cascades — the row's terminal refusal now sits at the facade
(`E_UNSUPPORTED_ENVELOPE`) with 84 phantom refusals upstream of it.

## The soundness line this packet walks (stated precisely)

An empty certified seed set is trustworthy ONLY when the emptiness is
CERTIFIED: every contact leaf that reached `seed_pair` must have closed
with a certified exclusion (`leaf_exclusion` / the sign certificate /
`zero_free_component`), i.e. the leaf census satisfies
`seed_leaf_excluded_certified >= seed_leaf_boxes - seed_leaf_refused`
with `seed_leaf_refused == 0` over the pair's leaves. An empty set from
leaves that merely FOUND nothing (no certified exclusion) is
incompleteness, not disjointness — those pairs keep the landed behavior
(route to projection; the NoTrace refusal is then the honest outcome).
The distinction is mechanical from the leaf census fields that already
exist; do not invent a new predicate.

## Design (pre-made; the worker churns)

1. **The routing fix.** In the certified arm of the per-candidate seed
   stage (bd_bridge.rs, the `Ok((seeds, leaf_census))` arm ending
   `Ok(seeds)` at ~24783): when `seeds.boundary.is_empty() &&
   seeds.critical.is_empty()` AND the certified-disjoint predicate above
   holds, CLOSE THE PAIR as certified curve-free — skip the projection
   stage entirely, contribute no fragments and no traces, increment
   `seed_no_curve_pairs` (the counter exists), and set the ledger
   verdict to a NEW `certified:curve_free` (rendered on the pair_ledger
   line like the existing verdicts).
2. **Otherwise byte-identical.** Pairs with non-empty seed sets keep the
   landed projection route; empty-but-uncertified pairs keep the landed
   NoTrace route; every refusal kind, every counter semantic, every
   tolerance untouched. The aggregate effect: the 84 phantom refusals
   become clean closes and the row-level refusal distribution becomes
   readable (75 true tangential die-hards remain — they are NOT this
   packet's target).
3. **Counters.** `seed_no_curve_pairs` already exists — verify it
   renders on the `trace_projection` line (it is in the format string)
   and add nothing else except the new verdict token. If the door dump
   needs the certified-curve-free count broken out of the certified
   total, add `seed_certified_curve_free_pairs` beside
   `seed_certified_pairs` and render it (trap 4: render it).
4. **Scope guard.** This packet does NOT touch the seed stage's
   internals (no ROUTE-3 split/fold changes), the projection stage's
   machinery, the facade's envelope validation, or the tangential
   die-hards. The ARM-2/MEMO-2 performance work is orthogonal.

## Soundness posture

Closing a certified-disjoint pair is a POSITIVE certified outcome (the
exclusions are Krawczyk/interval certificates the pipeline already
trusts for the loop-free prune and the leaf skip). The wrong-admit
failure mode would be closing a pair that actually HAS contact — the
precondition (every leaf certified-excluded) makes that impossible by
the landed exclusion semantics. The fixture suite pins this: a pair with
a genuine contact curve whose leaves are NOT all certifiably excluded
must NOT close.

## Cost model

Performance impact is secondary (the 84 pairs cost ~273s accumulated —
small); the value is outcome correctness and ledger readability. The
falsifying counters: `seed_no_curve_pairs` rises 0 → ~84, pair-level
`refused:projection` falls to ~0, and the row's terminal refusal (if
unchanged) becomes attributable to the remaining 75 die-hards and the
facade alone.

## Pass criterion

Fixtures green + the post-fix census read: pair-level refusal
distribution loses the `refused:projection` class (84 → ~0),
`seed_no_curve_pairs ≈ 84`, and the row's wall/verdict otherwise
unchanged vs the LP-FLUX-WAVE-CENSUS baseline (this packet is not a
performance claim).

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   qtest green; clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` — does
   not block (recorded in the LEDGER).
2. Fixtures in `tests/lp_seed_close1.rs`: (i) a certified-disjoint pair
   (all leaves exclusion-certified, empty seed set) closes
   `certified:curve_free` with projection never consulted (assert from
   the counters: no tube/projection stage entry for the pair); (ii) a
   pair with contact whose leaves are NOT all certifiably excluded keeps
   the landed route (equal-or-grown iron rule); (iii) a pair with a
   non-empty seed set routes to projection exactly as landed; (iv) the
   ledger renders the new verdict token; (v) determinism across repeated
   runs; (vi) `seed_no_curve_pairs` renders on the door dump.
3. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   The RESULT.json `"status"` field MUST be exactly `"done"` (lowercase)
   — the operator's landable-status list is closed. All cargo
   invocations go through the queue (the `cargo` on PATH IS the queue
   shim). Do not invoke cargo by absolute path; do not unset the shim.
   Write RESULT.json at the WORKTREE ROOT, not loop/results/.

```yaml
id:          LP-SEED-CLOSE-1
contract:    [LP-SEED-CLOSE-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-FLUX-ARM-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_seed_close1.rs
  - probe_out/
  - loop/results/LP-SEED-CLOSE-1.json
read_allow:
  - loop/results/LP-FLUX-WAVE-CENSUS.json
tests_required: [truck123d/tests/lp_seed_close1.rs]
anchors:
  - {id: A1, min: 5, cmd: "grep -cE 'seed_certified_pairs' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 5, cmd: "grep -cE 'seed_no_curve_pairs' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'NoTrace' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn mirror_seed_census' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 10, cmd: "grep -cE 'seed_leaf_excluded_certified' truck123d/src/bd_bridge.rs"}
budget:      {turns: 25, ctx_tokens: 110000}
```
