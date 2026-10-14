# The Semantic Pipeline Map — a design specification for enforcing global contracts over staged solver pipelines

Status: PROPOSED (v1, for external audit)
Scope: generic design. It is stated in repository-neutral terms; the concrete
application (which pipeline, which stage names) lives in the governing build
spec and its machine-readable map files, not here.

---

## 1. The problem this machinery exists to solve

### 1.1 The pathology: locally-green, globally-null

Consider a pipeline that solves something end to end — an entry that takes a
problem description and an output that must depend on the *solution*, passing
through N stages (extraction, contact/intersection, decomposition,
classification, assembly, emission). The natural way to build such a pipeline
is stage by stage: each stage gets a contract, a test suite, and a gate. Each
stage lands green.

The failure mode this document designs against is the pipeline that is **green
at every stage and null at the end**. Concretely, four recorded instances of
the same underlying defect class:

1. **Islands.** A stage is implemented, unit-tested, and marked done, but has
   zero production callers. Nothing downstream invokes it. In Rust — the
   implementation language assumed here — the `dead_code` lint does not fire
   on `pub` items in a library crate, so an unused public stage produces no
   warning at all. A review of one six-week program found **seven
   consecutively-landed, individually-accepted stages whose tracer, trim, and
   classification functions had no production caller.**
2. **Fallback substitution.** The pipeline's output arm contains a fallback
   path: when the constructed result is unavailable, it emits *one of the
   inputs* as if it were the output. Every stage can be green, every test can
   pass, and the shipped artifact is still bit-identical to "the pipeline did
   nothing." In one recorded case the fallback was consulted-only dispatch:
   the pipeline *asked* the construction stage for a result, ignored the
   answer, and emitted the input mesh — for the entire life of the program.
3. **Consult-only wiring.** A stage is *called* — level 2 in the vocabulary
   below — but its result is never consumed; the caller discards it and
   proceeds on its own representation. Call-graph presence masquerades as
   dataflow.
4. **Narrative drift.** The status document says "every stage landed and
   tested; one call from the verdict." The code says the pipeline has never
   executed a single stage against real data. Nobody noticed for weeks
   because no artifact checked one against the other.

### 1.2 Why normal gates do not catch it

Per-stage verification answers "does this function meet its contract?" The
defects above are all answers to a different question — "does the *composed
system* actually compute what its specification says?" — and that question is
structurally unasked by:

- per-stage unit tests (they exercise the helper, or a test-only door, not the
  production path);
- compile checks (composition is not a type-level fact unless it is made one;
  see §6);
- integration batteries (they run whatever the entry currently does — which
  may be the fallback — and check that *it* is green);
- dead-code lints (blind to `pub` items in libraries, blind to consult-only
  calls, and a fallback suppresses them both anyway).

The deeper failure is epistemic: the loop's gates measured whether code met
its contract, and never whether the contract's composition was real. Over one
recorded window, roughly ten packets landed accepted while the end-to-end
metric — the one number the whole program existed to move — was bit-identical
to its starting value. Each round ended with "the next packet is the last
piece."

### 1.3 The fix in one sentence

**A pipeline's wiring and its meaning are checked artifacts, computed by a
program and enforced by gates — never a narrative in a status document.**

Everything below is that sentence made mechanical.

---

## 2. Design principles

| # | Principle | Rationale |
|---|---|---|
| P1 | **One map per pipeline**, machine-readable, declaring entry, fixture, links, and outcome. | The global view must live in an artifact a program can read, not in prose it cannot. |
| P2 | **Link status is computed, never written by hand.** | Hand-written status is the failure mode (§1.1.4). If a human can type a level, a human will type a wrong level. |
| P3 | **No prose may claim a level the checker has not printed.** | Status documents, ledger rows, and summaries may only quote checker output, with the run's commit. |
| P4 | **A pipeline's level is its weakest link.** | The system property "constructed" is destroyed by the single unwired stage; averaging levels would hide exactly the stage that matters. |
| P5 | **The checker distinguishes "called" from "executes" from "does its job."** | Islands, fallback substitution, and consult-only wiring are respectively invisible below levels 3, 3+dataflow, and 4. |
| P6 | **Unknown is failure.** | A missing probe record, a missing hash, a missing counter read makes the verdict `unverified`, never a pass. Absence of evidence cannot default to success. |
| P7 | **No external oracle.** | Outcome checks use the result itself (structural predicates, self-consistency, guards). Requiring an oracle makes every check unrunnable and therefore unrun. |
| P8 | **Enforcement is graduated and cheap first.** | Static levels run on day one with zero kernel change; dynamic levels land with the fixture; gates land last, once the checker's output has been trusted. |

---

## 3. The map format

One machine-readable file per pipeline. Required fields:

```yaml
pipeline: <name>            # e.g. the construction pipeline for one artifact class
row: <the real workload>    # the concrete end-to-end case the pipeline must solve
entry: <the production path> # stage composition the real workload runs
fixture: <a plain test>     # loads REAL data, runs from entry, seconds not minutes

links:
  - id: <Lk-name>           # stable identifier, referenced by packets and prose
    caller: <fully qualified symbol>
    callee: <fully qualified symbol>
    seam: "<type crossing the boundary>"   # the data shape that crosses
    post: "<observable predicate on real data>"  # what the link must DO, not that it runs
    planned: true|false    # a symbol that does not exist yet is level 0 by definition

outcome: "<end-to-end predicate>"  # what "the pipeline solved it" means, checkable
```

Design requirements on the fields:

- **`entry` names the production path the real workload runs** — not a test
  door, not a convenience wrapper. Everything reachable only from tests is
  excluded from level computation by definition; the map exists to describe
  reality, and a test-only path is not reality.
- **`post` is a predicate on data, not on activity.** "Each touched face
  splits into >= 2 fragments" is a post; "the trim function was invoked" is
  not. Activity counters measure inside a stage; posts measure what crosses
  between stages (§6).
- **`outcome` contains no reference to any external oracle and no "expected
  value" of the quantity being solved for** (volume, count, error norm
  against a hidden truth). It is built from structural predicates: the output
  differs from every input; the result satisfies the domain's validity
  constructor; the producer's own guards pass; bounds containment as
  appropriate to the domain. Rationale: an oracle converts every check into
  an unrunnable one, and an expected-value gate invites tuning the answer
  into the test.
- **`planned` links make the skeleton honest.** A map may declare links to
  symbols that do not exist yet; the checker records them at level 0 and the
  typed-stub discipline (§7) makes the running pipeline *name* the first
  missing link instead of pretending past it.

---

## 4. Choosing seams (the criteria hierarchy)

A seam is a cut of the pipeline where one of the following *structural* facts
holds. These three are constitutive — they define what a seam is:

1. **Representation change.** The data's type changes across the cut. If both
   sides speak the same type, the call is intra-stage and stays out of the
   map. Operational test: the concrete type crossing can be named; if it
   cannot, the map records the edge as `planned` (level 0) rather than
   pretending.
2. **Refusal-vocabulary change.** The set of ways the pipeline can fail
   changes across the cut — because typed refusals must be converted or
   propagated there, and that conversion is where errors hide.
3. **Substitutability.** One side could be replaced without the other
   knowing (a registered backend, a facade over an engine). If substitution
   is inconceivable, the cut is inside a stage.

A fourth signal is **evidential, never constitutive**: a recorded
*composition-class* failure — substitution, omission, consult-only
consumption, an unvalidated crossing — is evidence that a load-bearing edge
exists where the map drew none, and hunts for a missed seam.
*Computation-class* failures (wrong arithmetic or logic inside a stage) are
the unit battery's jurisdiction and never mint map elements; otherwise the
map grows monotonically with agent error and becomes scar tissue rather than
theory. A failure-minted link carries a re-review obligation: once the
underlying failure is fixed, the link must re-justify against the
constitutive tests or be removed.

Calibration: a pipeline family maps to roughly 5–15 links. At 40, calls are
being recorded instead of handoffs; at 3, stages that fail separately have
been merged. Every link must also be load-bearing — deleting it from the map
must weaken some outcome claim, or it was never a seam.

---

## 5. The verification levels

Every link is assigned exactly one level by the checker. The pipeline's level
is its weakest link.

| Level | Name | Meaning | Computed by |
|---|---|---|---|
| 0 | declared | the link is in the map | map parses |
| 1 | exists | caller and callee symbols exist | source scan / language server |
| 2 | called | the caller's body invokes the callee | static call scan |
| 3 | executes | the callee *runs* when the fixture runs from `entry` | function coverage on the fixture run |
| 4 | does its job | the link's `post` predicate holds on the fixture's data | seam-probe records evaluated against `post` |
| 5 | outcome | the pipeline's `outcome` predicate holds | the fixture's final assertion |

**Realism is a property of the fixture, not of the level.** Level 3
certifies *composition*: any fixture that drives `entry` end to end
discharges it, and a synthetic construction with known shape is fully
valid — a pipeline may reach level 3 with no real data at all. Levels
4–5 inherit whatever realism the fixture carries; a pipeline's `row:`
field (the real workload) is therefore an opt-in strengthening, and a
solver pipeline under construction may legitimately run at levels 0–3
indefinitely until its data exists.

### 4.1 What each level buys, in terms of the pathology

- **Level 2 kills silent islands** — but only partially: consult-only wiring
  is level 2. (A caller can invoke a function and discard its result; a
  static call scan sees presence, not dataflow.)
- **Level 3 kills islands completely** and detects dead branches: a callee
  that runs nowhere below the entry cannot be at level 3, whatever its own
  test suite says.
- **Level 4 kills consult-only wiring and fallback substitution**: probes
  record what crossed the seam on the real run; a post like "the emitted
  geometry differs from both operands" fails loudly if a fallback shipped an
  input.
- **Level 5 is the only level that may be called "constructed."**

### 4.2 The claim vocabulary (binding in all documents)

- **landed** — merged into the integration branch. Says nothing about
  execution. A merged PR is "landed" at any level.
- **wired** — level >= 3 on the pipeline's fixture.
- **working** — level >= 4.
- **constructed** (a row/workload) — level 5, with the outcome self-checks
  below.

Every occurrence of these words in a status document, ledger row, or summary
must be accompanied by the checker's printed table and the commit it was
computed at. The checker's output is the only source of these words.

### 4.3 Levels are recomputed, never carried forward

A level is a fact about a specific commit. Any merge, revert, or refactor can
silently drop a link's level (a rename, a moved call, a re-routed dataflow).
Therefore: the checker runs before and after every landing, and the ledger
records `levels_before`, `levels_after`, the predicted delta, and the observed
delta. A landing that predicts a level increase and observes none is a
falsified hypothesis, not a paperwork error.

---

## 6. Seam probes: measuring what crosses, not what stirs

**The distinction.** Existing diagnostics measure activity *inside* a stage:
counters, timers, internal classifications. A stage can burn budget,
increment every counter it owns, and transfer nothing meaningful to its
successor. The instrument that catches this is a **seam probe**: a macro (or
hook) behind a feature flag — compiled out of production builds by default —
that appends one machine-readable record per crossing to the run's artifact:

```
seam!("L4-trim", fragments = n, face = id, differs_from_input = true)
```

The checker evaluates each link's `post` against the probe records produced by
the fixture run. Level 4 exists only where a post is *evaluated*, not where a
probe merely *exists*.

Rules:

1. One record per crossing, appended, fsync-tolerant, cheap. A probe must
   never be able to fail the run by its own failure — but a *missing* record
   where the map requires one makes the link `unverified` (P6), which for
   landing purposes is a failure.
2. New per-stage diagnostics need a written reason a seam probe cannot
   provide the same information. This is the budget discipline that keeps the
   probe layer from regrowing the diagnostics sprawl it replaces.
3. Probes are compiled out of production; their feature is enabled by the
   fixture run and by explicit census runs. Their absence from a production
   binary is itself checkable.

---

## 7. Typed seam carriers: making "a path exists" a compile-time fact

The map and checker say whether a path is wired *after the fact*. The type
system can make an unwired path *unrepresentable*. This section is the
design-level contract; it is stated so it can be applied to any staged
pipeline in any language with nominal types (the Rust specifics are
parenthetical).

1. **One type per seam, one producer per type.** Each map link's output is a
   distinct nominal type with private fields, and a constructor visible only
   to the stage that produces it. A value of type `Fragments` is proof — at
   compile time — that the stage producing `Fragments` ran on real input.
   (Rust: a newtype or struct per seam, `pub(crate)` constructors, fields not
   exported.)
2. **The output arm accepts only the final seam type.** Whatever emits the
   result takes the final type and nothing else. Emitting an input in place
   of a result then fails to compile. This single signature change makes the
   historical failure mode (§1.1.2) unrepresentable rather than merely
   detectable. A test pins the emitter's signature so a second, untyped emit
   path cannot reappear unnoticed.
3. **One composed entry function.** The pipeline is a single function
   chaining the stages. If it compiles, the path exists. A test asserts that
   its stage list matches the map's link list, in order — so neither the map
   nor the composition can change without the other, and the map cannot
   describe a pipeline the code does not contain.
4. **Honest stubs, never panics.** An unbuilt stage returns a typed refusal
   naming its map link (`NotBuilt { link: "L4-trim" }`). No `todo!`, no
   `unimplemented!`, no panic on a pipeline path. Consequence: on day one a
   new pipeline compiles, runs end to end on real data, and reports *its
   first missing link by name*. The progress readout of the program is then
   a data field, not a human's assessment.
5. **The progress readout is the first `NotBuilt` (or first typed refusal).**
   Each fixture run reports the earliest link the pipeline cannot pass. A
   packet targeting the pipeline must move that point past its link; if it
   does not, the packet changed nothing on the path, whatever its tests say.
   The ledger records before/after.
6. **Stage functions are module-private, with dead code denied in the
   pipeline's module.** (Rust: `pub(crate)` stages plus
   `#![deny(dead_code)]` scoped to the module defeats the pub-item lint
   blind spot of §1.1.1.) Tests exercise stages through the composed function
   or in-crate unit tests — never by promoting a stage to `pub` to make it
   testable, which is exactly the move that makes islands invisible again.
7. **No catch-all arms when matching refusal/error enums.** Match every
   variant explicitly; a wildcard (or binding) catch-all nested inside a
   result match is how a budget-exhaustion or certification refusal gets
   silently converted into a benign path. Enforce with a lint where the
   language has one, else a source check in the verifier.

**Cost.** Steps 1–5 are a one-time 200–400 lines per pipeline when written
with the contract-freeze shim (shared types + fixtures + refusal vocabulary
land first, before parallel stage work). Steps 6–7 are declarations plus one
lint. Recurring cost: running the real fixture per packet — minutes.

**Limits (stated so the audit can check the claims are not oversold).**

- Types prove *composition*, not *correctness*. Levels 3–5 still come from
  coverage, probes, and outcome checks.
- A seam that crosses a module/crate boundary the discipline does not govern
  needs a wrapper type in the composing crate; enforcement inside vendored or
  third-party internals requires a boundary decision of its own.
- A composed function can still contain a conditional that bypasses a stage
  for some input class. The type system proves the stages exist and run in
  order on the *typed path*; it cannot prove every input takes the typed
  path. That residual is exactly what levels 4–5 (probes on real data,
  outcome predicates) are for. The two mechanisms are complements, not
  alternatives.

---

## 8. The execution certificate: evidence as the complement to semantics

The typed-carrier layer (§7) proves *static* composition -- that the path
exists and cannot be bypassed at compile time. It cannot prove what any
given *run* actually did, because routing is input-conditional and absence
of execution appears in no stack trace, no log, and no refusal. The
recorded failure classes split exactly by what happened to the evidence:

- **Class A -- silent wrong-path (the dominant, most expensive class).** The
  run *succeeds* while the pipeline takes a wrong route or skips a stage: a
  fallback ships an input, a flattener routes around a grouped path, a
  filter drops records. The only evidence is the *absence* of an expected
  execution, and absence appears in nothing.
- **Class B -- evidence destroyed at a boundary.** The producer knew (typed
  refusal kinds, structured payloads) and the marshalling degraded it to a
  string or a generic label.
- **Class C -- loud and well-evidenced.** Compiler diagnostics. Already
  perfect, because total and immediate.
- **Class D -- loud but undescriptive.** A refusal fires but carries no
  route or provenance, so diagnosis requires archaeology.

Three mechanisms close A, B, and D. They are the dynamic counterpart of
§7: the type system proves what the pipeline *is*; the execution
certificate proves what the run *did*.

**7a. The flight recorder.** Every seam crossing appends one structured
record -- seam id, route decision, outcome, refusal kind, operand
identity -- via the probe macro, always on in census and row runs
(feature-gated out of production binaries only). The records are cheap
(the values are already computed) and append-only. They are not
diagnostics; they are the run's account of itself.

**7b. The manifest and the expectation diff.** At run end, the driver
folds the records into a stage manifest (execution counts per seam, routes
taken, refusal kinds) and diffs it against the expectations the map
declares. Each link's `post` acquires a machine-checkable form for the
runs it governs; the row's expected execution profile is *derived from the
map*, not authored alongside it. A contradiction prints as a diff line and
marks the verdict `ANOMALOUS`. Absence of an expected crossing is the
primary anomaly -- the negative-space evidence that stack traces
structurally cannot provide. Consequence: a run's verdict is not accepted
while its manifest contradicts the map, and no mechanism claim about how a
row executed is admissible without quoting the manifest.

**7c. Evidence monotonicity at boundaries.** A boundary may add evidence,
never remove it. Refusal and result carriers carry an immutable
provenance list (originating stage, route decision, kind, payload);
marshalling appends and never truncates; a boundary that cannot preserve
the provenance must refuse rather than degrade. This makes Class B
structurally impossible -- the same construction that makes the fallback
emission unrepresentable (§7.2), applied to evidence instead of geometry.

**Why not the call stack.** Stack traces answer "where did it die." Class
A failures have no death moment; the stack is a successful run's stack. A
stack shows frames, not routing *decisions*. And absence of execution
never appears in a stack -- the frame that would have been there isn't.
The certificate answers the question the stack cannot: *what did this run
never do*, by diffing the recorded run against the promised pipeline.

---

## 9. The gates

Once the checker's output has been trusted for some runs, its output becomes
binding. Five gates; each states what it refuses and why it cannot be
reasonably routed around.

1. **Packet gate.** Every packet whose outcome targets a pipeline must
   declare the links it touches and a target level. Its write scope must
   include the caller file of each declared link — or the packet must declare
   itself an island and name the link packet that will connect it. A packet
   titled "wiring" must flip a link to level >= 3 or it did no wiring.
   *Catches:* work whose cost is real but whose effect on the pipeline is
   zero, decided at authoring time rather than discovered at the census.
2. **Verifier gate.** The verifier fails any newly added function that is
   unreachable from a declared entry and unnamed in any map, unless declared
   an island. *Catches:* the pub-item lint blind spot; makes "new public
   stage with no caller" a rejection rather than a fact discovered weeks
   later by review.
3. **Landing gate.** Runs the checker before and after. Refuses acceptance
   if any link's level drops, or if a targeted link misses its target level.
   The ledger row records `levels_before`, `levels_after`,
   `predicted_delta`, `observed_delta`, and the broken link on failure.
   *Catches:* silent regressions of wiring during unrelated landings — the
   most common way a wired pipeline becomes unwired without anyone deciding
   to unwire it.
4. **Dispatch gate.** Refuses packets that declare no link. Holds new island
   packets while the pipeline is below level 3, or while more than N islands
   are open. *Catches:* the "build the stage before its caller exists"
   pattern, which is how islands are minted.
5. **Integration immutability.** Integration steps of the governing build
   spec cannot be struck; they can only be *replaced* by a link packet with a
   target level. *Rationale:* the recorded precedent is that the only three
   steps connecting two stages were struck under schedule pressure, nothing
   noticed, and the program continued measuring green local gates for two
   more weeks.

**Gate discipline.** Never widen a gate to get a green light. If a gate
fails, either the gate is wrong (fix the gate, say so in the commit, and
confirm the fixed gate still catches the thing it was built for) or the code
is wrong (fix the code). A gate that has only ever been observed passing is
indistinguishable from a gate that cannot fail; deliberately break the thing
it catches and watch it fail before trusting it.

---

## 10. The experiment layer: what the map does NOT decide

The map prevents false *wiring* claims. It cannot prevent false *effect*
claims — "this mechanism, if correct, moves the end-to-end number." That
layer is supplied by packet-level experiment discipline, which the map
complements:

1. **The scoreboard is the outcome check** (the rendered/computed row against
   its reference and the gap list). Ledgers decompose the gap; activity
   counters are diagnostics, never progress. Count width, not tasks: "114
   tasks blocked" is meaningless; "X of the total gap sits on those tasks" is
   a fact.
2. **Headroom before mechanism**: before authoring a fix, compute what the
   gap becomes if the mechanism works perfectly on everything it is eligible
   for. If that number is still above target, the packet is booked partial up
   front, or the mechanism's scope is widened first. This kills the "the
   next packet is the last piece" cycle with arithmetic instead of
   exhortation.
3. **Every outcome-targeted packet carries five sections**: the claim in gap
   units; the causal chain of links that must all hold; one observable per
   link emitted by the production path on real data (grep-verified to measure
   what it claims to measure); a pre-registered outcome table (what each
   possible break means about the problem, and the next move); and a real-data
   run before adjudication.
4. **The stopping rule**: an outcome outside the pre-registered table means
   the model of the problem is wrong — stop building on that line; the next
   packet is observation (dump, render, cross-tabulate), never another
   amendment. Two consecutive packets with zero gap movement and no in-table
   explanation suspend the line pending a written re-diagnosis. Every line
   has a packet budget recorded when it opens.
5. **Language discipline**: "decisive", "final fix", "one packet from
   constructed" are forbidden without a headroom number quoted next to them.
   The next session reads the status document as authoritative; inflated
   prose becomes the next session's false premise.

The connection to the map: rule 3's "causal chain of links" *is* the map's
link list. The map gives the packet a pre-existing, checker-verified
vocabulary for its chain, so a packet can no longer cite a spec section
instead of a caller, or wire the wrong path by inventing its own stage list.

---

## 11. Rollout order (and why this order)

1. **Maps + static checker (levels 0–2).** Pure tooling: parse the map,
   resolve symbols, scan call bodies. Runs on day one, no kernel change, no
   fixture. *Buys:* the end of hand-written levels; the first honest table;
   the end of "does this function even exist" adjudication errors.
2. **The fixture + coverage + seam probes (levels 3–4).** The fixture is a
   plain test loading real dumped data and running from `entry`. Coverage
   turns "exists" into "executes"; probes turn "executes" into "did its
   job." *Buys:* island detection in both directions; consult-only wiring
   detection; the first level-4 evidence.
3. **Typed seam carriers.** Applied to new pipelines from day one (walking
   skeleton with `NotBuilt` refusals); applied to an existing pipeline by
   introducing the seam types at its contract-freeze shim and re-typing the
   output arm first — the emitter signature is the highest-value single
   change, per §7.2. *Buys:* the historical failure mode becomes a compile
   error; progress becomes a data field.
4. **The gates.** Only after the checker's output has been trusted for
   several runs. Gate-by-gate: packet and landing gates first (they act at
   decision points where a human is present), verifier and dispatch gates
   second, integration immutability as policy immediately (it costs nothing —
   it is a rule about what may be deleted).

**Trust-building requirement:** until a gate exists, the orchestrator applies
it by hand at every adjudication and says so in the ledger. A gate is only
automated after its by-hand application has caught at least one real issue or
held for a full wave without a false positive — a gate whose by-hand form
never fired has never been observed working, and per §9 is untrusted by
default.

---

## 12. Claims summary (for the auditor)

| # | Claim | Mechanism | Enforced from | Status in this design |
|---|---|---|---|---|
| C1 | No stage can be landed with no production caller and remain unnoticed | Verifier gate (unreachable pub fn), level-2 check | rollout 1 + 4 | specified |
| C2 | The output cannot silently be an input | Typed emit arm (compile time) + level-4 `post` on real data | rollout 3 + 2 | specified |
| C3 | "Called" cannot masquerade as "executes" | Level 3 = coverage from `entry` on real data | rollout 2 | specified |
| C4 | "Executes" cannot masquerade as "does its job" | Seam probes evaluated against `post` | rollout 2 | specified |
| C5 | The map and the code cannot drift apart | Stage-list consistency test + checker recomputation at every landing | rollout 1 + 4 | specified |
| C6 | Progress is readable from a data field, not a narrative | `NotBuilt` readout + checker tables as the only source of claim words | rollout 3 + 1 | specified |
| C7 | A landing cannot silently drop the pipeline's wiring level | Landing gate: refuse on any level drop | rollout 4 | specified |
| C8 | Effect claims are falsifiable per packet | Five-section discipline + pre-registered outcome tables + stopping rule | policy layer (§10) | specified |
| C9 | The whole layer costs minutes per packet, not hours | Static checker + one fixture run + probes behind a feature flag | — | design target |
| C10 | A run that took a wrong route or skipped a stage is marked ANOMALOUS, not accepted | Execution certificate: flight recorder + manifest + expectation diff (§8) | rollout 2 | specified |
| C11 | Boundary marshalling cannot degrade evidence | Evidence monotonicity (§8.7c) | rollout 2 | specified |
| C12 | Numerical soundness (the result denotes the solution within tolerance tau) | **NOT this machinery** | separate theory layer | explicitly out of scope |

C12 deserves emphasis in the negative: nothing above certifies that the
mathematics is right. The map, types, and probes certify that the pipeline
*exists, runs, and transfers what it claims to transfer*; the outcome
predicate certifies the *shape* of success (difference from inputs, validity
constructors, guards). Whether the computed result is the mathematically
correct solution within a stated tolerance is a theory program of its own
(interval enclosures, backward-error certification, soundness theorems) and
must not be claimed as a side effect of wiring enforcement.

---

## 13. Residual risks the audit should probe

1. **Static-level gaming.** A caller can add a token call to satisfy level 2
   in a dead branch. Mitigation is ordering, not elimination: level 2 is a
   waystation; the gates target levels 3–5, which require real dataflow.
2. **Fixture drift from the production path.** If `entry` in production and
   the fixture's entry diverge (a wrapper, a cache, a different dispatch),
   levels 3–4 measure the wrong path. Mitigation: `entry` is stated as the
   production symbol(s); the fixture imports the same symbols; any new emit
   path requires a map change by the verifier gate.
3. **Probe overhead and Heisenbugs.** Probes behind a feature flag are
   compiled out of production, but the fixture run carries them; if probe
   cost distorts the run's behavior (timeouts, budget exhaustion), level 4
   measures a different program. Mitigation: probes are append-only records
   of values already computed; the budget impact is asserted small and
   re-checked after any probe addition.
4. **Gate fatigue / false positives.** A gate that rejects valid work gets
   routed around. Mitigation: §9's trust-building requirement (by-hand first,
   automate only after observed catches) and the explicit "never widen a gate
   to get green" rule, which requires gate changes to be recorded with the
   evidence that forced them.
5. **Map sprawl.** One map per pipeline is cheap at one pipeline and a
   discipline burden at ten. Mitigation: the map is derived from the governing
   build spec's assembly section, not authored independently; a pipeline
   without a spec section does not get a map.
6. **The checker itself is unverified code.** The checker's levels are the
   source of truth for claim words; a checker bug writes false claims into
   every ledger. Mitigation: the checker is harness code, subject to its own
   tests (a deliberately broken link must lower the level; a renamed callee
   must fail level 1); its output records the commit it ran at, so any table
   is reproducible.

---

## 14. Summary

The machinery converts three questions that were previously answered by
prose — *does the path exist, does it execute, does it mean anything* — into
computed artifacts: a map per pipeline, levels 0–5 computed by a checker,
seam probes that record what crosses between stages, typed seam carriers that
make an unwired or fallback path a compile error, and five gates that refuse
work, landings, and dispatches that cannot state their link-level effect.
Its complement is the packet-level experiment discipline that makes *effect*
claims falsifiable. Its explicit limit is that it certifies composition and
transfer, not mathematical soundness, which remains a separate theory
program. The design's justification is not hypothetical: every mechanism in
it corresponds to a recorded, costly failure of the pipelines it governs, and
each failure class is enumerated with the mechanism that closes it.
