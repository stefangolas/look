# The Route Decision Record — a design proposal for design-time decision instrumentation and post-hoc causal reconstruction

Status: PROPOSED (v1, for external audit)
Scope: generic. Repository-neutral; the concrete application (which
pipelines, which decision identifiers) lives in the pipeline maps.

Companion to: the Semantic Pipeline Map spec (static composition via
typed carriers, verification levels, seam probes). That spec proves
what the pipeline *is*; this proposal instruments what a run *decided*.

---

## 1. The problem

When a pipeline run fails — or worse, succeeds while doing something
other than what its design intends — diagnosis currently requires
reconstruction: grepping logs, reading traces, hypothesizing from code.
Three recorded failure patterns motivate a structural fix:

1. **Silent wrong-path.** The run succeeds while routing around an
   intended stage (a fallback substitutes, a flattener declines, a
   filter drops). The failure is the *absence* of an execution. Absence
   appears in no log, no stack, and no verdict.
2. **Evidence destroyed at boundaries.** The component that decided
   knew *why* (which conditions, which eligibility inputs); the
   decision's provenance was flattened into a message string or a
   generic label before it reached the observer.
3. **Archaeology as the diagnosis method.** Each failure is diagnosed
   by an agent reading hundreds of thousands of bytes of trace output
   and inferring the causal chain. The inference is unstructured, so
   the cheapest plausible story tends to win — including stories that
   are wrong. Two recorded instances: a fix landed against a code path
   that was correct but never executed; a full diagnosis cycle spent
   before anyone noticed the failure occurred *before* the stage under
   suspicion.

The call stack does not solve this. A stack shows the frames that ran
at a death moment. These failures (a) often have no death moment — the
run succeeds — (b) hide the decision *inside* a frame (the branch
predicate's outcome is not a frame), and (c) cannot represent absence:
the frame that would have been there isn't, and nothing counts what
isn't.

## 2. The core idea

**Decision points are declared at design time; at runtime, each
decision emits a record of its inputs and its chosen arm; the census
aggregates the records into a manifest and diffs the manifest against
the design's expectations.**

The causal chain of a run then becomes a *derived artifact* — a
correlated sequence of decision records — rather than a reconstruction
from traces. The failure "the grouped path never ran for this input"
stops being a research result and becomes a printed diff line:
`expected: grouped ≥ 1; actual: 0; last decision before divergence:
<id, chosen arm, property values>`.

This is decision coverage with recorded witnesses — the runtime
analogue of modified condition/decision coverage (MC/DC) in
safety-critical software certification: not merely "did this branch
execute," but "*which condition values selected it*, and what did they
select it *instead of*."

## 3. What counts as a decision point (inclusion criteria)

Not every branch. A branch is instrumented if and only if it selects
among **map-relevant routes** — that is, its outcome changes which
stages the data flows through. Three inclusion tests (adapted from the
companion spec's seam criteria):

1. **Route divergence.** The branch chooses between two or more
   downstream stages or stage orders.
2. **Stage-vs-fallback.** The branch chooses between an intended stage
   and a substitute/degraded path (the most expensive silent-wrong-path
   class).
3. **Refuse-vs-continue.** The branch decides whether an item proceeds
   or is refused/dropped — including *silent* drops (filters).

Everything else — loop internals, error-handling minutiae, ordering
within a stage — is ordinary code and stays uninstrumented. Calibration
budget: a decision point exists for roughly each map link that can be
*chosen or skipped* (not each link that always executes end to end);
practically, 1–3 per pipeline family, tens across a system. If the set
grows past ~50, the granularity has drifted from decisions to calls.

**Design-time activity:** authoring a pipeline map already asks "under
what conditions does this link run?" (its post and its routing). The
new obligation is to write that condition down as the decision's
**property list** — the inputs of the predicate — and give the decision
a stable identifier. This is a one-line-per-link declaration in the
map, and it is the design-time half of the whole proposal. A decision
that cannot name its properties is not yet understood and should be
recorded as a design gap, not instrumented blindly.

## 4. The record schema

Each decision execution emits one structured record:

```json
{
  "decision": "route-flatten",
  "item": "<correlation id: the work item this decision was about>",
  "context": "<which walk/implementation emitted this record - see §5.1>"
  "properties": {
    "is_chain": true,
    "mode": "union",
    "operand_count": 17,
    "carrier_class": "spline_loft"
  },
  "chosen": "binary_chain",
  "alternatives_considered": ["grouped"],
  "order": 1234
}
```

Field requirements:

- **decision**: the stable design-time identifier. Records with
  unregistered identifiers are a defect in the instrumentation, not
  data.
- **item**: a correlation id tying all records for one work item (one
  node, one row, one request) into a chain. This is what makes the
  causal chain *reconstructible*: the per-item record sequence IS the
  route the item took, end to end.
- **properties**: the predicate's inputs, as named at design time.
  These are the witness values — what MC/DC records. Property values
  must be cheap (already computed by the predicate) and bounded
  (no unbounded payloads).
- **chosen** (and, where the predicate is a multi-way selection,
  **alternatives_considered**): the arm taken.
- **order**: a monotonic sequence number, so the per-item chain
  reconstructs in execution order without wall-clock assumptions.

Emission mechanics: append-only, structured, in-process buffer flushed
with the run's artifacts. Records ride refusals (see §7) — a refused
item still emits the decision records that led to its refusal.

## 5. Aggregation: the manifest and the causal chain

### 5.1 Stage-entry records, the context dimension, and per-context manifests

Two structural rules precede the fold:

1. **Every declared stage emits an ENTRY record** — not only decision
   sites. A stage entry record is `{stage_id, item, context, order}`.
   This makes chain-completeness universal: the failure class
   "statically valid call into a duplicate implementation" (Class E) is
   not a branch and cannot be caught by decision records; but "item
   traversed walk-A's boolean stage and never traversed walk-B's
   declared-equal stage" IS a chain anomaly. The map's stage list is the
   denominator of the check, so a duplicate implementation is a declared
   stage whose entry record never appears in the context the map says
   must traverse it.
2. **The context dimension.** While duplicate implementations exist
   (transitionally — the design goal is one walk per stage), the same
   item legitimately traverses multiple walks. Records carry a
   `context` field identifying which walk/implementation emitted them;
   manifests are emitted PER CONTEXT, never merged. Merging would let
   one walk's clean manifest mask another's divergence (a grouped
   execution in the emit walk masking sixteen binary chains in the
   facts walk). Expectation constraints declare which context they
   govern; a stage declared unique-but-entered-in-two-contexts is
   itself the Class-E anomaly.

At run end, the collector folds records two ways:

1. **The manifest** (per context): per `(decision, chosen)` arm counts. This is the
   coverage view — it makes silent wrong-path failures *countable*.
   "The grouped path never ran" is `{"route-flatten": {"grouped": 0,
   "binary_chain": 17}}` — a field, not a research result.
2. **The per-item chains**: for any correlation id, the ordered record
   sequence. This is the causal view — for a failed item, the chain
   shows exactly which decisions led to its outcome, with the property
   witnesses at each step.

The manifest answers "what did the run do overall"; the chains answer
"what happened to *this* item." Both are required: the manifest catches
population-level routing anomalies (a path that never ran); the chains
catch item-level divergence (this one item took a different route than
its siblings).

## 6. Expectation checking: from the map to the anomaly

The pipeline map declares, per row class or per explicit expectation,
the decision profile a run must satisfy: minimum counts per arm, and
*forbidden* arms (a fallback arm expected never to fire on a canonical
input). At run end the collector diffs manifest against expectations:

- an expected class with items in the admission census but counts below
  its minimum in the declared context, or a forbidden arm with count
  above zero, or a declared stage with zero entries in the governing
  context, marks the verdict **ANOMALOUS** and prints the diff
  as the failure's first line — before any message text.
- the anomalous decision's property witnesses are attached, so the
  anomaly report names not just *that* the route diverged but *which
  property values* caused it.

This converts "absence of execution" from an invisible failure into a
printed diff. It is the same construction as the type system's, one
level up: the compiler makes wrong *composition* unrepresentable; the
expectation diff makes wrong *routing* un-narratable.

## 7. Evidence monotonicity

A boundary may add decision records, never remove or degrade them.
Provenance accumulated by a work item is immutable: downstream stages
append (their own decisions), and the final observer receives the full
chain even when the item was refused — especially then. A boundary
that cannot carry the accumulated chain must refuse rather than
truncate. This is the evidence counterpart of the typed-carrier rule
that a boundary may not substitute an output, and it directly closes
the recorded "evidence destroyed at a boundary" class.

## 8. Volume control

Decision records are O(1) per decision execution, but decision points
inside hot loops (per-element predicates) can execute millions of
times. Rules:

- **Hot-loop decisions emit counts, not records**, per distinct
  property-value witness: the collector sees `{decision, properties-
  hash, chosen, count}` for aggregated executions. The per-item chain
  is only reconstructed for items that end in refusal or anomaly (the
  failures), or for a bounded sample.
- **Speculative chain buffering (the retention policy).** Anomalies are
  known only at run end, but retention is decided at emission; therefore
  per-item chains are buffered SPECULATIVELY: each live item holds a
  bounded per-item ring (its own records), flushed to the run artifact
  on item completion, with a run-level chain budget. Eviction order:
  completed-and-so-far-unremarked items first (their full records have
  already been flushed), then oldest unremarked items; refused items and
  items whose decision witnesses tripped a per-decision threshold are
  pinned (never evicted). Overflow switches the affected items to
  count-only and EMITS THE OVERFLOW MARKER (evidence monotonicity
  applies to the buffer). The budget is sized so that every refused
  item and every item in a below-minimum arm retains its full chain:
  failures are few; that is the allocation priority.
- A global record budget with a documented overflow mode: overflow
  switches the affected decision to count-only and *records that it did
  so* (an overflow must itself be visible, never silent — evidence
  monotonicity applies to the collector).
- The budget is sized so that a failing run always retains full chains
  for its failures: failures are small in number; that is the
  allocation priority.

## 9. What this does NOT do (stated for the auditor)

- It does not prove correctness. It proves *which route ran and why* —
  the geometry/math inside a stage remains the stage's own
  verification burden.
- Completeness of the decision-point set is a human discipline. The
  mitigations are structural: decisions are declared in the map (the
  same artifact gates and levels grade), the survey/review process
  re-derives decision points from recorded failures (each silent
  wrong-path failure adds a decision point — and, unlike a scar-tissue
  heuristic, each such addition is justified by a *routing* failure,
  which is the set the mechanism governs), and the compiler-based class
  of failures needs no decisions at all.
- It does not replace the call stack for genuine crashes; it replaces
  archaeology for *routing* failures.
- Overhead is real but bounded: O(1) appends of already-computed
  values, hot-loop aggregation, and feature-scaling for production
  binaries.

## 10. Rollout order

1. **The schema and the collector** (harness): record format, manifest
   folding, per-item chains, the ANOMALOUS verdict marker. Deliverable:
   the collector can post-process an existing run's already-emitted
   structured output and produce a manifest — demonstrating value
   without new kernel instrumentation.
2. **The first decision points** (design-time declarations + emission):
   the routing decisions implicated by recorded silent-wrong-path
   failures, one pipeline. Deliverable: the failing run reproduces with
   an ANOMALOUS diff naming the divergent decision and its property
   witnesses.
3. **Expectation profiles per row class**, then **evidence
   monotonicity** at the boundaries that recorded degradation events.
4. **Gates** once the diff output has been trusted: a run with an
   unexplained ANOMALY cannot be the basis of an ACCEPTED verdict.

## 11. Claims summary (for the auditor)

| # | Claim | Mechanism |
|---|---|---|
| R1 | Silent wrong-path failures become countable fields, not research results | manifest per (decision, arm) |
| R2 | Per-item causal chains are reconstructible without archaeology | correlation ids + ordered records |
| R3 | Route divergences are caught by diffing against design declarations | expectation profiles derived from the map |
| R4 | Decision provenance survives boundaries | evidence monotonicity |
| R5 | The witness values that caused a divergence are attached to the anomaly | property recording at design time |
| R6 | Overhead is bounded and visible | hot-loop aggregation + recorded overflow |
| R7 | Duplicate implementations are visible as stage-entry anomalies | entry records + per-context manifests + the admission-census denominator |
| R8 | Expectations cannot pass vacuously on unreached decisions | route-independent admission census as the denominator |

## 12. Residual risks for the auditor

1. **Decision-point completeness** — the set is design-time declared;
   an un-instrumented wrong branch remains invisible. Mitigation: the
   failure-driven addition rule + the map coupling; residual risk
   accepted and stated.
2. **Predicate/record drift** — a decision's recorded properties can
   drift from the predicate's real inputs (someone changes the branch,
   not the record). Mitigation: the record is emitted *by* the branch
   (one code motion, both change); a unit test per decision pins the
   property list.
3. **Correlation-id integrity** — chains are only as good as the item
   identity threading; an identity gap splits a chain. Mitigation: a
   chain-completeness check (an item with records from stage A and C
   but none from the intervening B is itself anomalous).
4. **Collector bugs write false evidence** — the collector is
   harness code subject to its own tests; a manifest must be
   reproducible from raw records offline.
5. **Volume surprises** — mis-classified hot loops flood the buffer.
   Mitigation: budgets with visible overflow; load-rehearsal runs.## 6. Worked example: the duplicate walk (the real incident)

A client requests a 17-operand union of curved solids. Design intent: the
tree walk flattens the same-mode chain into ONE grouped execution through
a specialized entry, which resolves its base operand from a recorded
result and produces the union the client's guard can verify. Actual
behavior, established over three verification cycles: the guard refuses
with a face deficit; an instrument added to the grouped entry emits ZERO
records; static reading finally reveals the cause — the client's verb
materializes through a SECOND, divergent walk (the facts layer), which
has its own boolean handling and never routes through the flattener or
the shared realization chain at all. The grouped entry is correct; it is
simply never reached.

Why the naive expectation diff fails, and what closes it:

- **The vacuous denominator.** "Grouped >= 1 for multi-operand same-mode
  unions" evaluated over decision records classifies items by the
  decision's own records — and the unreached decision classifies zero
  items, so the expectation passes vacuously. The admission census
  (route-independent, emitted when the item enters) classifies it as a
  17-operand union at admission; the diff now has a denominator.
- **The context mask.** Even with the denominator, a merged manifest
  shows grouped: 1 from the emit walk (a different, smaller fuse) —
  masking the facts walk's sixteen binary chains. Per-context manifests
  keep the two walks visible independently.
- **The entry-record gap.** The facts walk's boolean stage is a
  statically valid call: the edge exists and executes. But the map
  declares ONE boolean-materialization stage, and its entry record
  appears in the emit context and NOWHERE in the facts context — a
  declared stage with zero entries in a governing context is the
  Class-E anomaly, printed as a diff line with the admission-census
  denominator attached.

With the certificate, the run is ANOMALOUS on first execution, the diff
names the facts walk's boolean stage as unentered, the witnesses carry
the admission classification, and the fix-class is printed: route the
facts walk through the shared realization chain. Three verification
cycles become one run.


