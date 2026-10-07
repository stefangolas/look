# WORK PACKET LP-SEPARATED-RECORDS-1 - certified-separated pairs carry a no-contact record so the eligibility producer installs on real geometry (mono + EC's shared fix)

Status: **READY** (authored 2026-10-06 at HEAD 0ec8aafe). Class: design
(small amendment; the mechanism is landed and proven, the install is
dead on real geometry for one precisely-known reason). Evidence:
LP-ELIGIBILITY-BRIDGE-1 landed (bed5a1e1, 93-0) and its Part D
validation runs (CENSUS9-MONOCOQUE-CURVEFLUX.json,
CENSUS9-ENGINE-COVER.json) show the producer executing (+12.7s of
panel work on mono's 123 certified pairs) while installing ZERO
leaves: the armed scheduler path is bit-identical to disarmed
(cells_refined=29874, frozen=12218 = census 8's exact numbers), no
`curve_flux_diag` emitted. Root cause (the worker's own RESULT note,
`conservative_condition_1`): certified-separated pairs (hull-excluded,
disjoint, sign-closed, curve-free) yield NO record; condition 1
requires EVERY candidate to carry `Some(record)`; most real tasks
have at least one separated candidate, so nothing is ever eligible.
The packet's original design said separated pairs must NOT block;
the implementation made them block. This packet implements the spec.

## The pre-made design (the worker churns)

1. **The no-contact record.** In `bd_bridge.rs`'s producer (the
   `pair_projection_census_body` arm behind `curve_flux_enabled()`):
   every CERTIFIED no-contact outcome now yields
   `Some(PairFluxComponent record)` with an EMPTY component list and
   zero bracket, in place of the current `None`. The certified
   no-contact outcomes are exactly: the hull-gate exit
   (`hull_separated`), the SSI `Disjoint` verdict with empty leaves,
   the sign-closed early exit (`seed_sign_pairs_closed`), and the
   LP-SEED-CLOSE-1 curve-free close (`seed_curve_free`). All four are
   certificates (certified hull separation / certified emptiness /
   certified sign-definiteness / certified disjointness) - a
   no-contact record is only ever emitted on a certificate, NEVER on
   a refusal, a timeout, or an unreached pair (those stay `None`).
   Implementation shape is yours within the existing
   `PairProjectionCensus.flux_records` carrier; keep the merge
   deterministic (the append fold's candidate order is the contract).

2. **The install rule, restated correctly.** `install_curve_flux_task`
   keeps "every candidate carries `Some(record)`", but now reads the
   records: the task's component set is the concatenation of its
   candidates' non-empty component lists (deterministic order); the
   bracket is the sum over that set. Condition 1 (all candidates
   certified: separated-or-component-carrying) is satisfied by any
   `Some(record)`. Condition 3 (closed-or-edge-terminal) applies to
   the concatenated component set as before.

3. **THE SOUNDNESS TRAP (do not skip this).** A task whose candidates
   are ALL separated has NO contact curves, and its trim region is
   either the whole unit square (patch inside the others) or empty
   (outside) - the curve-flux core does not decide which, and folding
   bracket 0 would silently ZERO the patch's contribution (a wrong
   volume, the exact failure class this program exists to prevent).
   Therefore: a task with an EMPTY concatenated component set gets NO
   leaf installed. The landed path resolves it in ONE clear
   evaluation at the unit cell (the region cache) - it seeds no
   straddle cells, so nothing is lost. The fold fires only on tasks
   with at least one real contact component, which is exactly the
   straddle-heavy population. Assert this in a fixture (see (iii)).

4. **No other behavior changes.** The disarmed path stays
   allocation-free and byte-identical. Refused pairs (mono 36+2, EC
   17) still block their tasks via `None`. The seed stage's certified
   counters are untouched. `vendor/truck` untouched. The lift and the
   panel machinery are untouched.

## Fixtures (in `truck123d/tests/lp_bridge2.rs`; harness per lp_bridge1)

1. (i) a task with one separated candidate (any of the four
   certificate kinds - parametrize all four) and one contact
   candidate with a known bracket: the leaf installs, its bracket
   equals the contact record's bracket alone, census `leaves_folded`
   counts it.
2. (ii) a task with ALL candidates separated: NO leaf installs (the
   door census is untouched), and the scheduler's seed fork takes the
   landed clear path (assert via the existing knob-unset equivalence
   fixtures' mechanism).
3. (iii) a task with one refused (None) candidate: still no install.
4. (iv) determinism: two armed passes, bit-identical bracket sums.
5. (v) all of lp_bridge1's 93 fixtures remain green unchanged (the
   separated record changes only the None-vs-empty distinction its
   fixtures never exercised negatively - if any DOES break, stop and
   file; do not weaken it).

## Validation (ORCHESTRATOR, not the worker)

Post-merge: mono + engine cover re-run armed on the record-bearing
host (the no-pyd trap). Expected: `leaves_folded > 0` on BOTH rows,
the straddle population (mono 12,218 frozen; EC the analogous count)
collapsed for eligible tasks, mono wall at or below 79.2s, and the
volume bracket agreeing with the disarmed census-8/9 certified
bracket. If a row still refuses: file the diag and STOP - the
escalation is the eligibility rule's scope or the residual refused
pairs' tasks, not more wiring.

## Cost model

The producer's per-pair panel work (mono: ~12.7s measured) is already
paid; this packet adds one enum-ish record per separated pair
(~70 mono, ~most of EC's 9444 minus its 506 contact pairs) - O(1)
each, noise. The return: the fold finally engages on the straddle
population (mono 12,218 frozen cells; EC 181,885 cells refined at
248s). Falsifier: the validation run's `leaves_folded` and the
frozen-count collapse; zero folds after this fix = the producer is
wrong somewhere else and the packet escalates.

## Pass criterion

Fixtures green (i)-(v) + disarmed byte-identical + the four
no-contact certificates enumerated exhaustively in the source (a
comment naming each site) + determinism.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets`
   green; clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. `cargo test -p truck123d --locked --test lp_bridge2` green AND
   `--test lp_bridge1 --test lp_curveflux1 --test lp_curveflux_wire1`
   green.
3. All cargo through the queue (the `cargo` on PATH IS the queue
   shim). Do not invoke cargo by absolute path; do not unset the shim.
4. RESULT.json at the WORKTREE ROOT. Status exactly `"done"`. COMMIT
   BEFORE writing RESULT.json. In RESULT notes: (a) the exact sites
   where each of the four no-contact certificates emits its record,
   (b) confirmation that a refused/unreached pair still yields None,
   (c) the empty-component-set task behavior (no leaf, landed path).

```yaml
id:          LP-SEPARATED-RECORDS-1
contract:    [LP-SEPARATED-RECORDS-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-ELIGIBILITY-BRIDGE-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_bridge2.rs
  - probe_out/bridge2/
  - loop/results/LP-SEPARATED-RECORDS-1.json
read_allow:
  - loop/results/LP-ELIGIBILITY-BRIDGE-1.json
  - loop/results/CENSUS9-MONOCOQUE-CURVEFLUX.json
  - loop/results/CENSUS9-ENGINE-COVER.json
  - truck123d/tests/lp_bridge1.rs
tests_required: [truck123d/tests/lp_bridge2.rs]
anchors:
  - {id: S1, min: 1, cmd: "grep -cE 'fn pair_projection_census_body' truck123d/src/bd_bridge.rs"}
  - {id: S2, min: 1, cmd: "grep -cE 'flux_records' truck123d/src/bd_bridge.rs"}
  - {id: S3, min: 1, cmd: "grep -cE 'fn install_curve_flux_task|fn install_curve_flux_leaf' truck123d/src/bd_bridge.rs"}
  - {id: S4, min: 1, cmd: "grep -cE 'pub fn curve_flux_eligible' truck123d/src/bd_bridge.rs"}
  - {id: S5, min: 1, cmd: "grep -cE 'struct CertifiedComponent' truck123d/src/atlas/curve_flux.rs"}
budget:      {turns: 14, ctx_tokens: 70000}
```
