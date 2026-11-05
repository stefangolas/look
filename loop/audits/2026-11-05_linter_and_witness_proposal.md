# Proposal for audit: static representation linter plus runtime witnesses

Prepared 2026-11-05 for an external auditor who knows static analysis and
numerical geometry but not this codebase. It answers the review of the REP-3
rewrite of the linter's R2-a and R2-b rules, and states what we propose to do
next, with the evidence for the ordering. Companion documents:
- `loop/audits/2026-11-04_slit_causal_report.md` (the defect this program was
  chasing; Lemmas 1 and 4 are cited below);
- `loop/audits/2026-11-03_slit_evidence.md`.

---

## 1. Context in five sentences

1. The kernel evaluates Booleans on B-rep solids with trimmed NURBS faces in
   six stages: contact (R2), per-face planar arrangement (R3), ℤ₂ inside/outside
   classification (R4), select (R5) and weld (R6).
2. Its most expensive failure class is **one entity derived twice and the two
   values then compared as if they were one**. The monocoque "slit" is the
   latest instance: one seed got two uv values 1.09e-12 apart, the arrangement
   merged points by a fixed tolerance of 1e-12, and the vertex split.
3. `repscan` is a source scanner built in two packets, REP-1 and REP-2, to
   find that class statically. It uses hand- or machine-written `@rep(entity,
   form, role, from)` labels on values, plus a data-flow rule R2-a.
4. An audit of the shipped code (2026-11-04) found R2-a was mostly name
   heuristics, its contract check could never fail, and its ratchet only
   counted sites. A rewrite, REP-3, followed. It is uncommitted, on the
   working tree of `integration/kernel-bg`.
5. You reviewed that rewrite. This document is our response and plan.

## 2. What REP-3 changed (the state you reviewed)

All in `tools/repscan/src/dataflow.rs`. The figures are counts on the real
tree, before and after:

| change | effect |
|---|---|
| Values carry a **set** of origin forms, merged through arithmetic, calls, indexing, tuples and loops | R2-a checks the operands of each comparison, not the whole function's environment |
| Name-only checks (a map lookup whose key text says "key"/"bits", `to_bits() == to_bits()`) moved to a census rule, `R2-a-proxy` | R2-a went from 97 hits to 6; the census holds 135 |
| Ambiguous names resolve to nothing; std adaptor names (`iter`, `map`, …) never resolve through a label | Removed a capture bug: a generated label on `CertifiedTraceChain::iter()` had matched every `.iter()` |
| Contract check: a reported pair with no `contracts.toml` entry fails | Replaces a check that was unreachable (`!contracted && reported == 0`) |
| Site ratchet keyed by `rule \| file \| function \| mechanism` in `sites.json` | Moving a violation to another function fails even at an equal count. Verified on the tree: deleting one baseline key makes `--check` fail |
| R2-b (identity recovered from coordinates) detected on the syntax tree instead of by substrings | Same 8 sites, including the slit's merge functions `canonical_points` and `vertex_index` |

Fixtures:
- all 12 historical-bug fixtures still fail their rule;
- all 3 controls stay quiet, including a new same-producer control that the
  REP-2 code flagged;
- a two-function reproduction of the slit is recorded as a **known miss**.

## 3. Our assessment of your review

We accept 9 of your 10 points and partly dispute one.

| # | your point | verdict | action |
|---|---|---|---|
| 1 | Mixing producers in arithmetic is not an equality claim (`(a + b).abs() <= TOL`) | Correct | Restrict R2-a's proximity mechanism to **difference-shaped** operands: `\|x−y\| ≤ T`, componentwise, squared, or a norm of a difference. Every other mixed-origin comparison is reported only as advisory. |
| 2 | Unknown provenance is indistinguishable from "no tracked producer" | Correct | `Provenance { known: BTreeSet<Form>, unknown: bool }`. Merges union `known` and OR `unknown`. A comparison with `unknown` set is counted unresolved, never cleared. |
| 3 | Merging a method's inputs into its result is not a representation | **Partly disputed.** `STD_METHODS` only stops label lookup by name; it does not declare the method transparent. `unwrap_or(fallback)` already keeps both origins, because arguments are merged. We agree that `surface.evaluate(uv)` produces a model-space point, not "uv ∪ surface". | Now: unlabelled method results keep their dependencies with `unknown = true`. Later: explicit transfer rules for labelled producer methods, written with the hand labels (§6, step 4). |
| 4 | A known base can still pick up another entity's field label | Correct (our bug) | Resolve a field by name only when the base is untracked. If the base's entity is known and conflicts with the candidate, mark it unresolved. |
| 5 | Traversal order is not control flow: shadowing, branch joins, initializer order | Mostly correct. The initializer's origins are computed before binding, so `let x = f(x)` reads the old `x`. But comparisons nested inside an initializer are visited after the binding, and inner-block shadowing leaks out. | Add a lexical scope stack and evaluate the initializer before binding. Assignments in `if`/`match` arms merge into the prior set instead of replacing it. No full control-flow engine (§5). |
| 6 | UNDECIDED contracts acknowledge a pair but don't justify it | Correct | Existing uses stay grandfathered in the baseline. A **new use** of an UNDECIDED pair fails. |
| 7 | Function-level site keys miss a swap inside one function | Correct; our test only covered moves between functions | Fingerprint each site as (normalized comparison AST, producer pair, mechanism) within its function. |
| 8 | R2-b counts any subtraction as a distance | Correct | Low priority. R2-b's role changes (§4): it lists where runtime witnesses go, and a false positive costs one extra counter. We tighten it only if that list becomes noisy. |
| 9 | Ten adversarial fixtures | Correct, and the most valuable item | Adopt all ten. Write them first, so each fix lands with a test that failed before it. |
| 10 | Separate four properties: numeric influence, representation, entity, established guarantee | Correct as a target design | Deferred, with the reason in §5. Recorded as the target model for a general linter. |

**Until the adversarial fixtures pass, R2-a becomes advisory:** it reports,
but does not block verify. Its 6 current hits all pair labels that REP-1
generated from item names (e.g. `Leaf.probes` vs `Leaf.k`). We believe they
are labelling artefacts, and they are recorded as UNDECIDED. R2-c/d/e/g, the
census and the site ratchet stay blocking.

## 4. Evidence that sets the priorities: the failure history

We checked the nine packets on the monocoque's R3/R4 line (G-3A … EC-0). For
each defect, the question was: would a *perfect* version of each tool have
caught it?

| defect (packet) | perfect intra-procedural R2-a | perfect inter-procedural R2-a | runtime witness |
|---|---|---|---|
| Slit: the tracer's corrected start vs the stored inversion; one seed, two DCEL vertices (GM-3 … EC-0) | no (crosses a function boundary) | yes, **if** the labels distinguish the two producers | yes: identity→vertex injectivity; margin census at the merge |
| One crossing recomputed per segment, getting two values (G-3C) | no | possibly | yes: injectivity |
| 1,366 foreign vertex ids, local indices colliding with authored ids (G-3A) | no (not a comparison) | no | yes: namespace and injectivity check on R3 output |
| Rebuild fallback returned raw local cells (G-3B) | no | no | yes: a fallback firing counter |
| G-3B's fix silently dropped 259 arc pieces (found in G-3C) | no | no | yes: a fallback firing counter |
| 356 shared edges whose two faces' surfaces differ by more than τ, up to 126 mm (G-8 H4) | no | no | yes: a measured "bounded by τ" contract per shared edge |

In order of confidence:
- An intra-procedural static rule would have caught **none** of the defects
  that cost packets.
- An inter-procedural rule catches one or two, conditional on accurate labels.
  Today's 553 labels were generated from names: 541 claim `authoritative`, and
  each form is the item's own name.
- Runtime witnesses at the sites the scanner lists today catch all six.
- We estimate 5–6 of the 9 packets would have been avoided or much shorter.
  This is hindsight: it assumes the witnesses existed at those sites, which the
  scanner now makes mechanical.

So the static tool should be made **honest and cheap**, and the main
investment should go to runtime witnesses keyed by the static tool's output.

## 5. What we will not do now, and why

| item | why deferred |
|---|---|
| The four-property model (your #10) | The right design for a general numerical linter, but a large redesign with no packet in our history it would have saved. Revisit when the tool has a second user or hand labels exist. |
| A full control-flow engine (SSA or dataflow lattice) | R2-a is advisory. Scopes plus conservative merges remove the false confidence you identified; full precision buys little while it does not gate. |
| Inter-procedural propagation | Without accurate labels it would propagate names. It comes after step 4 below. |
| Proper transfer rules for every method | They require knowing what each producer returns, which is the hand-labelling work. |

## 6. The proposal, in order

**Step 1: make R2-a honest (the orchestrator, directly; about 300 lines).**
1. Write your ten adversarial fixtures as tests. Each must fail on the
   current code where your review says it should.
2. Then implement:
   - the difference-shaped proximity rule (#1);
   - explicit unknown provenance (#2);
   - unlabelled method results marked unknown (#3, first half);
   - the field fallback fix (#4);
   - a scope stack, initializer-before-binding, and merging branch
     assignments (#5);
   - per-expression fingerprints (#7);
   - new uses of UNDECIDED pairs fail (#6).
3. Each fix lands with the fixture it turns green. R2-a stays advisory until
   all ten pass and the real-tree findings have been re-triaged by hand.

**Step 2: WIT-1, runtime witnesses (a kernel packet, after the slit fix EC-1).**

The mechanism is one process-wide macro, `witness!(site_key, value)`, feeding
counters that the existing per-row geometry dump exports. Placement is
mechanical: the sites are the scanner's own output.

| witness | placed at | records | would have caught |
|---|---|---|---|
| margin census | every tolerance comparison R2-a/R2-b lists | log-binned \|d − T\|/T per row: <0.1, 0.1–1, 1–10, >10 | the slit (2 merges in the 1–10× band); G-3B's near-side seeds |
| injectivity | every R2-b site (identity recovered from coordinates) | per row, identity→result not single-valued, or result→identity not single-valued, with the face and identity | the slit, G-3C, G-3A, G-3B's two-id corners |
| fallback counter | every fail-open site in REP-1's census (`let … else { continue }`, `unwrap_or(default)`, rebuild fallbacks) | per-row firing counts | G-3B (×2) |
| measured contract | each `bounded` contract, plus a shared-edge contract (one physical edge, one geometry) | the measured maximum disagreement against the bound | G-8 H4; the lead suspect for the current 29% area disagreement with the reference kernel |

A new scanner rule makes the witnesses mandatory: every R2-b site and every
`bounded` contract site must carry an `@witness(name)`, so no new site can
appear unwitnessed.

Cost: about 1 line per site (roughly 8 R2-b sites, 162 fail-open sites and a
handful of contract sites), the macro, and a dump section. The counters are
written into a process-wide table, so they're cheap enough to stay on in
measurement runs.

**Step 3: rank triage by execution.** Join the witness dump with the stage
trace. Scanner hits on code no row reaches go to the back. Hits on a failing
row's path, or with fallbacks firing, go to the front.

**Step 4: labels from measured provenance.**
- Record a route tag at the 5–10 key producers in the Boolean core: the seed
  inversion, the incident-face inversion, the tracer's corrected start, the
  side snap and arc vertices.
- Where a comparison actually receives two routes on a real row, that is a
  confirmed cross-producer pair. Write its `@rep(..., from=...)` label from
  the data.
- This replaces generated labels with measured ones. Proper transfer rules
  and inter-procedural R2-a become worthwhile only after it.

## 7. Questions for the auditor

1. Is the **difference-shaped** restriction (#1) the right boundary for a
   blocking proximity rule? Are there proximity idioms in numerical code
   (relative tolerances, `approx_eq` helpers, ULP comparisons) it should also
   cover?
2. For explicit unknown provenance (#2), should a comparison touching
   `unknown` count only as "unresolved", or should a `known` cross-producer
   pair still be reported when `unknown` is also set?
3. Is merge-on-branch (#5 lite) sound enough for an **advisory** rule, given
   that we don't model loops beyond binding loop variables from their
   iterable?
4. Does §4's reading of the history, that runtime witnesses would have
   caught what static analysis could not, over-claim? In particular, is there
   a static formulation of "identity erased at a type boundary, then recovered
   from coordinates" that is both cheap and precise?
5. For the margin census, is log-binned \|d − T\|/T the right statistic, or
   should it record the distribution of d/T near 1 directly, so
   tolerance-straddling pairs (Lemma 1's empty safe window) are visible
   without binning artefacts?
6. Is there a reason to prefer your four-property model *now*, for example
   because the advisory R2-a's findings will be misread without it?

## 8. Where to look

- Rewrite: `tools/repscan/src/dataflow.rs`
  - `R2a::forms` and `check_pairs`;
  - `RecoveryVisitor` (R2-b) and `BitsProxy` (the census);
  - `uncontracted_pairs`, `site_regressions`, and the unit tests at the end
    of the file.
- Fixtures: `tools/repscan/fixtures/`, including the new
  `tolerance_same_form.rs` and `slit_two_functions.rs`.
- Registry outputs: `loop/registry/dataflow.json`, `sites.json`,
  `contracts.toml` (6 UNDECIDED entries added by REP-3).
- History: `loop/LEDGER.jsonl` rows G-3A, G-3B, G-3C, G-3C2, GM-3, GM-3B, G-8,
  GM-4, GM-2A; `loop/results/EC-0.json`.
