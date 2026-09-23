# WORK PACKET THEOREM-INDEX-1 — theorem-to-implementation index and reference graph (survey)

Spec context: docs/TOPO_LOCAL_SPEC.md (the program this indexes). Survey-class
packet: NO kernel writes — the entire deliverable is one JSON file.

```yaml
id:           THEOREM-INDEX-1
contract:     [THEOREM-INDEX-1]
class:        survey
crates:       []
needs:        []
depends_on:   []
write_allow:
  - loop/surveys/
read_allow:
  - docs/TOPO_LOCAL_THEORY.md
  - docs/TOPO_LOCAL_SPEC.md
  - truck123d/src/atlas/
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/
tests_required: []
anchors:
  - {id: A1, min: 4, cmd: "grep -cE 'Theorem (1.3|2.3|3.2|4.6)' docs/TOPO_LOCAL_THEORY.md"}
  - {id: A2, min: 80, cmd: "grep -cE 'pub fn|pub struct|pub enum' truck123d/src/atlas/characteristic.rs"}
budget:       {turns: 18, ctx_tokens: 60000}
```

## The deliverable

`loop/surveys/THEOREM-INDEX-1.json` — a theorem-to-implementation index and
reference graph over the certified Boolean SSI pipeline:

1. **Nodes (two kinds):**
   - `theorem`: every theorem, lemma, corollary and landed certificate device
     in docs/TOPO_LOCAL_THEORY.md (Theorems 1.3/2.3/3.2/4.6/4.11, Lemmas
     1.2/2.1/2.4/4.2-4.5/4.8-4.10, Corollaries 1.4/4.7, Propositions 5.1/5.2,
     Definitions 1.1/2.5/4.1) PLUS the landed pre-theory devices
     (Krawczyk-4 uniqueness, NLT no-loop, hull separation, Lemma 7 cover,
     the Lemma-4 parity invariant, the decisive-ancestor inheritance rule).
   - `implementation`: one row per implementing symbol, with file, line,
     exact name — e.g. certify_square4 (characteristic.rs:3520), krawczyk4
     (:3939), decide_sct (tangent_cone.rs:524), ComponentLedger (:2141),
     PatchAtlas (patch_atlas.rs:89), FaceMemo (:886), shifted_split (:2559),
     seed_subdivide_recursion_first_order_partition, interior_critical_seeds
     (:1188), contract_square4 (:3008), margin::certify_rank_margin
     (margin.rs:333), TensorNet3::restrict (homogeneous.rs:731),
     patch_hessian (bd_bridge.rs:17799) — discover the full set by reading
     the atlas modules; the spec's reuse-mandate table (§3) is the seed list,
     not the census.
2. **Edges:** (theorem → implementation) "is realized by"; (implementation →
   pipeline stage) "runs in" — stage ∈ {tube, projection, ssi, seed, gate,
   subdivision, retirement, dovetail, contraction, membership, emit,
   assembly}; (theorem → theorem) "is used by" — from the theory's own proof
   dependencies; (implementation → packet) "landed by" — from
   loop/LEDGER.jsonl row ids.
3. **Graph block:** a flat edge list `{from, to, kind}` so the index loads as
   a graph without re-parsing prose.

## Survey discipline

- Every `implementation` row's file:line must resolve against the tree at the
  tree's current HEAD (the filing-time `validate_survey.py` check) — an
  invented line fails the packet.
- Every theorem node must cite its theory section; every edge kind from the
  closed set above.
- Confidence per row (high = read the symbol and the theorem; low = inferred
  from naming). Low-confidence rows are expected and useful — they are
  exactly what the orchestrator's review adjudicates.
- NO writes outside `loop/surveys/`. `vendor/truck/**` and
  `truck123d/src/**` are read-only for this packet.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the queue
shim) — though a survey should need none. Write the deliverable at
`loop/surveys/THEOREM-INDEX-1.json` and RESULT.json AT THE WORKTREE ROOT.
COMMIT BEFORE writing RESULT.json.

## Done-when

1. The JSON parses; nodes cover every theory object in
   docs/TOPO_LOCAL_THEORY.md and every landed certificate device discoverable
   in the atlas modules; edges reference only node ids.
2. Every implementation row's (file, line, symbol) resolves at HEAD.
3. RESULT.json records the node/edge counts and the low-confidence row list.

## Stop conditions

- `invented_site`: any row whose (file, line, symbol) does not resolve —
  record the row as unresolved in a side list, never fabricate.
- `scope`: the index covers the SSI/seed pipeline and the TOPO-LOCAL theory —
  do NOT index the whole vendor/truck tree; stop at the certificate devices
  the pipeline actually consumes.
