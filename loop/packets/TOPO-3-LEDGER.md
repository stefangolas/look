# WORK PACKET TOPO-3-LEDGER — the union-find component ledger over certified face roots

TOPO-SEED-1 integration packet 2 (docs/TOPO_SEED_1_INTEGRATION_MAP.md; theorem
sections 8, 10-13 as revised by the owner's theory revision 2026-09-21 — see
the TOPO-3 registry row note for the authoritative algorithm). The problem:
the seed stage pays per LEAF; the revision makes the topology combinatorial
over certificates the pipeline already produces (`k_X = b_X / 2` under the NLT
cone premises), so the per-leaf duplicate payment collapses to a union-find
over certified face roots.

```yaml
id:          TOPO-3-LEDGER
contract:    [TOPO-3-LEDGER]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-1-WIRING]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_topo3_ledger.rs
read_allow:
  - docs/TOPO_SEED_1_INTEGRATION_MAP.md
  - docs/TOPO_SEED_1_PROBLEM_STATEMENTS.md
  - docs/EXCLUSION_FIRST_WAVE_END_READOUT.md
tests_required: [truck123d/tests/lp_topo3_ledger.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn seed_pair_over_leaves' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'tangent_cone::decide_sct\(' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn atlas_query' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn format_sct_route_diag' truck123d/src/bd_bridge.rs"}
budget:      {turns: 30, ctx_tokens: 90000}
```

## The algorithm (owner theory revision, authoritative)

1. **Vertices**: each certified face root is a union-find vertex, keyed by
   `(hyperface axis, bitwise fixed coordinate, dyadic face piece, root box)`.
   EDGE/CORNER ROOTS (the recorded open detail): a root lying on the codim-2
   intersection of two hyperfaces is emitted by TWO face solves as two
   vertices — dedupe by box overlap on the shared edge, with the
   incident-leaf count invariant extended (edge root: 4 incident leaves, or 2
   on the outer boundary; corner: 8/4). The dedupe tie-break must be
   deterministic and documented in the suite.
2. **Edges**: a leaf whose gate-consulted boundary count is `b = 2` adds ONE
   union-find edge `(p, q)` — that edge is the whole arc event (`k = 1` plus
   two roots forces the arc to join them). `b = 0` is the landed certified-
   empty exit (no exclusion arm needed). `b >= 4` routes the leaf to the
   seed-local subdivision (TOPO-5-SUBDIV; until that lands, the leaf keeps
   the landed dovetail path — the ledger records it as unresolved).
3. **Classes = components**: emit one seed per class. The component graph has
   maximum degree 2, so cycles are simply classes with no boundary vertex —
   they fall out of the extraction and need no special closing step.
4. **The ACCOUNTED win**: when a `b = 2` leaf's edge merges into an ALREADY-
   POPULATED class (an adjacent leaf's arc reached the shared hyperface
   first), the leaf is ACCOUNTED — its boundary seeds join the component and
   the leaf skips any remaining unresolved work. Count `ledger_accounted`.
5. **Completeness invariant (the global Lemma-4 parity)**: a root on an
   interior hyperface has EXACTLY 2 incident leaves; a root on the outer
   boundary of the pair's domain EXACTLY 1; any other count is a LOUD typed
   refusal — including a root on a face shared with an excluded box (that
   would contradict the exclusion certificate). Never a silent skip.
6. **Tentative classes**: classes touching an unresolved (dovetail) leaf are
   marked tentative; they may emit duplicate seeds, which is safe for
   completeness — duplicates merge when downstream work reaches a face root
   belonging to another class.

## Pre-made judgements

1. **No numerical work is added**: the ledger consumes the face solves the
   pipeline already runs (FACE-MEMO-cached where adjacent); the cost is
   `O(R alpha(R))` for `R` face roots plus the hash lookups.
2. **Adjacency is lazy**: the hash lookup on the root key IS the adjacency
   relation; no eager leaf-adjacency graph is built.
3. **Certified-set equal-or-grown**: the ledger only merges certified roots
   and skips work on leaves whose content is already accounted; a refused
   leaf stays refused with its typed refusal. The differential suite asserts
   ledger-on and ledger-off produce identical certified sets and identical
   landed census fields on every fixture.
4. **Scoping follows the FACE-MEMO pattern**: per-pair thread-local RAII
   (`ComponentLedger` installed by `seed_pair_over_leaves`, guard save/
   restore); a bare `seed_pair` sees no ledger and is byte-identical.
5. **Harness compat**: `cfg(not(test))` on the production wiring with the
   suite source-pinning the call sites (the SIGMA-MIN / TOPO-1 pattern);
   the suite drives the ledger directly.

## Done-when

1. fmt / check --all-targets / clippy(lib) green.
2. New suite green: (a) union-find unit tests (edge merge, cycle class
   without boundary vertex, tentative marking); (b) the completeness
   invariant fires its loud refusal on a manufactured parity violation;
   (c) ledger-on vs ledger-off differential identity on a multi-leaf fixture;
   (d) `ledger_accounted > 0` on an adjacent-leaf fixture and the
   accountancy identities hold (`hits + misses == faces_solved` unchanged;
   the leaf fold reconciles); (e) source pins of the production wiring.
3. Existing suites green UNMODIFIED; the routing counters from TOPO-1
   (`sct_route_diag`) unchanged in format.
4. The new counters (`ledger_accounted`, ledger class/vertex counts) flow
   SeedCensus -> accumulate -> bd_bridge mirror/merge -> a
   `ledger_diag` per-pair-immediate line in both arms (the established
   pattern; the A3 trace_projection finality pin respected).
5. RESULT.json AT THE WORKTREE ROOT after the code commit (COMMIT BEFORE
   RESULT).

## Stop conditions

- `completeness_violation`: any fixture where a component is present but
  unaccounted-and-unseeded - STOP (the ledger missed content).
- `certified_shrink`: any certified set shrinks - STOP immediately.
- `parity_drift`: the incident-leaf invariant refuses on a fixture the
  landed pipeline certifies - STOP and record (a dedupe bug).
- `scope_guard`: >500 production LOC - STOP and record.
