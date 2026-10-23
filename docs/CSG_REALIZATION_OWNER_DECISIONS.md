# CSG realization refactor — four owner decisions, stated formally

*2026-10-14. Audience: an adjudication agent with **no** knowledge of this
codebase. Every domain term is defined in §0. Each decision states the
question formally, the candidate answers, and what each answer commits the
system to. The adjudicator's deliverable: one verdict per decision with a
one-paragraph justification.*

---

## 0. Background (all you need; nothing below relies on code)

**The system** builds 3D solid models from a *recipe tree*: a rooted tree
whose **leaves** are parametric primitive solids (box, cylinder, sphere,
torus, surface-of-revolution ("lathe"), prism, loft between curves, …) each
equipped with a rigid placement (affine transform); whose **internal
Boolean nodes** apply a regularized set operator — union, intersection,
difference — to their children; and whose **group nodes** collect children
under a label (a named folder; *no* set operation is implied by grouping).

**Realization** is the act of compiling a recipe tree into an explicit
boundary representation (B-rep): a closed, oriented surface made of faces,
edges and vertices, from which one can measure (volume, bounding box,
validity) and produce a triangle mesh for rendering.

**Regularized Boolean semantics** (the standard CSG convention): the result
of an operator is the closure of the interior of the point-set result, so
zero-thickness artifacts (coincident faces, dangling edges) vanish.

**The refactor under way** replaces the current multi-route implementation
(today, several tree shapes have dedicated code paths that answer questions
*without* realizing the geometry) with a single pipeline: normalize the
tree, build each leaf as an independently verifiable closed solid, compute
the arrangement of all leaf boundaries, split faces along it, classify each
fragment's inside/outside *signature* (an n-bit vector recording, for each
leaf, which side the fragment borders), keep the fragments where the
Boolean function of the signature is 1, and assemble them into the result
solid. Each stage is one function with one independently written checker;
failures are typed values (see D4).

**Two verification instruments** matter below: (i) an *oracle* — for any
point not on a leaf boundary, membership of the realized result must equal
the Boolean function applied to the leaves' memberships (pointwise, hence
testable by sampling); (ii) *law tests* — commutativity, idempotence,
De Morgan, n-ary-equals-binary-fold, volume inclusion–exclusion over
certified intervals.

**Governance modes** for making changes (relevant to D2):

- **Mode P (packet)**: a fully pre-specified work order (design decisions
  enumerated in advance, acceptance gates fixed) executed by an independent
  implementer agent; mechanical gates verify the result; one attempt is one
  discrete build+test cycle. If the order under-specifies, the attempt
  halts and escalates a question; a resubmission is another cycle.
- **Mode S (in-session)**: the engineer holding the design implements
  directly with a fast compile/test feedback loop, on a branch, under the
  same merge gates. Faster iteration; weaker separation between author and
  implementer.

These modes differ in **latency and authority**, not implementer
capability: Mode P succeeds exactly when the work order's judgement list is
closed in advance; its cost grows with the number of unknowns discovered
during implementation (each costs one escalation cycle). Mode S pays per-
iteration minutes instead of per-attempt cycles.

---

## D1 — Denotation of a group operand inside a Boolean operator

> **RESOLVED by the owner 2026-10-15 — verdict (a) Union.**
> Groups rewrite transparently into their member lists: f(S1..Sk, X) ===
> f(expanded, X). Normalization stays total; existing scripts keep their
> current effective meaning. RZ-20's GroupDenotation hook fixes to the (a)
> constant on adjudication.


**Question.** The recipe language's denotation function is total except at
one construct: a group G = ⟨S₁,…,S_k⟩ appearing as an *operand* of a
Boolean operator f ∈ {∪, ∩, ∖}. Choose the denotation.

**Candidates.**

- **(a) Union.** ⟦G⟧ = ⋃ᵢ ⟦Sᵢ⟧. Then f(G, X) ≡ f(⟨S₁,…,S_k⟩ expanded, X):
  normalization rewrites the group transparently into the operand list.
  Consequence: existing scripts that pass groups to Booleans keep their
  current effective meaning; normalization stays total; the pipeline's
  operand lists grow by the group's members.
- **(b) Ill-typed.** Reject at normalization with a typed refusal naming
  the construct. Consequence: strictest semantics; scripts using groups in
  Booleans fail loudly and must be rewritten; no silent meaning is
  committed.
- **(c) Pointwise.** f(G, X) applied member-wise, yielding a collection of
  results. Consequence: changes the meaning of every existing script that
  passes a group where a solid is expected; also changes the result type
  (a collection, not a solid), which propagates into emission and
  measurement semantics.

Groups used *outside* Booleans (emission, labeling) are unaffected by this
decision.

**Proposal: (a).** *Adjudicate:* does any script-compatibility or semantic-
purity consideration outweigh (a)?

---

## D2 — Execution mode for the interface-freeze and new-mathematics items

> **RESOLVED by the owner 2026-10-14, before adjudication — do not
> re-adjudicate.** Verdict: **(a) Mode P throughout.** The owner's reasoning,
> recorded verbatim: the implementer agents' capability is not in question;
> a work order specced to a closed judgement list is sufficient, so the
> author's job is to close the judgement list. All packets in this program
> are authored accordingly (each pre-makes its judgements; the escalation
> path of candidate (c) remains available as the loop's ordinary
> SPEC_GAP mechanism). Kept in this document for context only.

**Question.** For four work items of the refactor, choose the governance
mode. The items: (i) the seam-type system + walking skeleton (its purpose
is to expose, at low cost, what the type design gets wrong); (ii) loft-leaf
topology construction; (iii) n-ary contact computation; (iv) signature
classification. Items (ii)–(iv) involve mathematics new to this codebase.

**Candidates.**

- **(a) Mode P throughout**, on the position that a work order with a
  closed judgement list succeeds with an independent implementer. Cost
  model: each unknown discovered mid-implementation costs one escalation
  cycle (build + test + re-specification). Benefit: maximal separation of
  author and implementer; every attempt leaves an auditable work order.
- **(b) Mode S** for the four items, Mode P elsewhere. Benefit: minutes-
  scale iteration while the type design converges. Cost: author ==
  implementer for those items (no independent check *of the design
  process*; the merge gates still apply).
- **(c) Hybrid (bounded resubmission)**: Mode P with a standing amendment
  protocol — the implementer halts on any judgement not in the order, the
  author answers it in writing, the attempt resumes. Escalation latency is
  paid only for genuine unknowns.

**Position of the requesting engineer (recorded):** Mode P with a closed
judgement list is preferred and assumed sufficient; capability of the
implementer is not in question. *Adjudicate:* given the cost models above,
which mode (or per-item assignment) minimizes total wall-clock and risk
while preserving auditability?

---

## D3 — Disposition of the legacy verification engine

> **RESOLVED by the owner 2026-10-15 — do not re-adjudicate.** Verdict:
> **(b) delete after validation — and do NOT preserve L as a dev-only
> oracle.** The owner's reasoning, recorded verbatim in substance: 60k+
> LOC should not be carried as a volume oracle; instead **calculate the
> volumes of existing parts once and hold onto those** (banked golden
> volumes per row/leaf fixture, computed by L during the V6 validation
> window), or use a different oracle. Disposition: RZ-54 DELETES
> oracle/ + atlas after the window. Post-deletion referees for
> Facts.volume: (1) the banked golden volumes, (2) the V1 point-sampling
> oracle, (3) the V2 law tests (incl. inclusion-exclusion on certified
> intervals). V6 cross-check applies only while the funnel exists (RZ-50
> through RZ-54).

**Question.** After the refactor's pipeline computes measurements itself,
what happens to the legacy engine L — an independent, certified, flux-based
volume computation (~65k lines) built by the *previous* program?

**Setting.** The new pipeline's volume measurement N produces a certified
interval [lo, hi] ∋ true volume via surface integrals over the realized
boundary. L produces a certified interval by an entirely different method
(cell-wise flux over patch intersections). The cross-check property
**V6**: on every accepted build, interval_N ∩ interval_L ≠ ∅. Two
independent interval computations disagreeing is strong evidence of a
defect in at least one.

**Candidates.**

- **(a) Retain as dev-only oracle.** L moves out of production linkage
  into a development-only artifact; V6 runs on every accepted build
  forever. Cost: ~65k lines carried, occasionally maintained. Benefit: a
  permanent independent referee for N.
- **(b) Delete after validation.** Run V6 during a stated validation
  window; then delete L. Cost: after the window, N has no independent
  numeric referee (only the oracle of §0(i) and the law tests remain).
  Benefit: minimal surface.
- **(c) Frozen one-time instrument.** Freeze L at a tagged revision, use it
  for the validation window, then archive (not delete) without maintenance.

**Proposal: (a).** *Adjudicate:* is a permanent independent numeric referee
worth ~65k maintained lines, or is the oracle + law-test regime
sufficient?

---

## D4 — Extension of the failure taxonomy by six kinds

> **RESOLVED by the owner 2026-10-15 — approved.** The six §6.3 refusal-kind
> amendments are IN: RZ-10b flips READY and dispatches with Wave 2. This
> also unblocks the NotBuilt RefusalKind the skeleton stubs currently carry
> as a local carrier (RZ-11/RZ-12 recorded adaptation).


**Question.** Failures are typed values carrying (stage, input identity, a
*justification strength* ("backing"), and a closed-vocabulary *kind*).
Backings: **Disproven** (a property provably fails; witness attached),
**Inconclusive** (a certificate failed; retry or escalation may succeed),
**NotBuilt** (no implementation covers this input; carries *no* claim about
the object). The current codebase has ~139 failure types with ad-hoc
semantics; **mislabeling** — assigning an existing kind that does not match
the actual cause — is a documented defect class (a topology gap today
reports as an unrelated vocabulary entry).

The refactor requests six new kinds, each tied to one stage and one
invariant:

| # | Kind | Backing | Raised when |
|---|---|---|---|
| 1 | `NotBuilt{link}` | NotBuilt | the input class has no implementation; `link` names the pipeline stage that would own it |
| 2 | `LeafComplexInvalid` | Disproven | a leaf's combinatorial topology fails the closed-manifold condition (e.g. an edge not shared by exactly two faces) |
| 3 | `LeafPatchIrregular` | Inconclusive | a leaf's surface map could not be certified regular on the face interior |
| 4 | `ClassificationParity` | Inconclusive | a parity invariant over the classification graph failed — proving a contact trace is missing (an upstream incompleteness, surfaced honestly) |
| 5 | `SeedUncertified` | Inconclusive | no certified seed point exists for a connected component of the classification graph |
| 6 | `AssemblyNonManifold` | Disproven | the assembled result's boundary fails the closed-manifold check |

**Proposal: approve all six as specified.** *Adjudicate:* (i) is each
kind's backing assignment sound (in particular: is `NotBuilt` correctly
*not* a claim about the object, and is parity failure correctly
*Inconclusive* rather than *Disproven*, since it proves an upstream
incompleteness rather than a property of the geometry)? (ii) is the
closed-vocabulary discipline (new causes must extend this list, never
relabel into an approximately-matching existing kind) the right constraint?

---

## Adjudication deliverable

One verdict per decision (D1–D4): the chosen option and a one-paragraph
justification in the terms defined above. Decisions D1 and D4 are semantic
commitments (they define what the system means); D2 is an execution-policy
choice; D3 is an asset-disposition choice.

---

## D5 — Mono tub solid semantics (owner-adjacent, raised in the RZ-00 diagnosis)

> **RESOLVED by the owner 2026-10-15.** Verdict: **the tub is a CLOSED SOLID
> with a ruled flat floor.** Each of the 42 open section arcs is closed by a
> straight floor chord connecting its endpoints across the bottom; the loft
> of closed rings is watertight. The open sheet was an authoring artifact
> (the numeric scars in mono_tub.py comments belong to the cavity tool; no
> closure attempt was ever recorded). Booked as packet MONO-TUB-CLOSURE
> (authoring fix + fresh closed fixture dump + recorded mono census re-run);
> RZ-22d retargets onto the closed fixture; the authoring-time typed refusal
> for open-section lofts in solid contexts rides RZ-10b's kind set.

## D6 — Oracle-independence ruling (parsimony-spec O3; trace-spec GO-1/OD-1)

> **RESOLVED by the owner 2026-10-22 (in session). Verdict: OPTION B —
> verified per-module adoption, with a sunset.**

Note on IDs: this is the *parsimony* spec's O3 ("may oracle and production
share primitives"), gated into the trace-topology build spec as GO-1/OD-1.
It is NOT the CSG spec's O3 (volume-engine endgame), which was resolved as
D3 above.

**Ruling.** Production may adopt named oracle-side modules into production
crates by E0-move + domain proof, module by module, each adoption
conditioned on its recorded soundness gates. For the trace-topology program
this names exactly: `atlas/arrangement.rs::build` (projected traces with
certified tubes → faces + Euler check) and the `trace_tube`/`trace_march`
machinery. Each is admitted only after (a) GO-2 — the atlas interval NaN
semantics fix (PZ-73) — lands, and (b) GO-4 — the tube-separation check on
any polyline-as-exact arrangement path (TQ8) — is present. Blanket
class-based sharing is NOT approved (Option C declined): E1 merges stay
within one side of the line.

**Reasoning on record.** The oracle was never a correctness gate (owner
directive 2026-10-10: no reference kernel and no volume value is ever a
gate); correctness rests on the self-validating certificate chain. The
oracle's demonstrated value is diagnostic (prototyping substrate, bring-up
diffs, V6 cross-engine agreement as recorded evidence), so strict
independence (Option A) buys diagnostic-grade insurance at ~1.5–2.5k LOC
and the program's highest-variance component (the graph-atlas leaf
builder, no in-repo precedent). Full sharing (Option C) would dissolve the
differential property wholesale; B keeps it for everything not adopted.

**Sunset.** The oracle stays runnable over the same inputs during the
TT-4/TT-6 bring-up as a fast topology diff (the Euler-check disagreement
is the cheap debugger). After the trace line's vertical slice holds on the
real pair, the remaining oracle surface is retired per the D3 precedent
("deletion after the validation window").

**Consequences booked.** TT-4 re-scopes from full re-implementation
(~2.5–4k LOC, 3–5 packets) to adoption + adapters (~1–1.5k, 1–2 packets);
the trace line's remaining critical path is ~3.5–5k LOC over ~4–5 packets
(TT-3 checker, TT-4 adoption, TT-6 vertical slice, plus TT-2's skeleton).
Front-loading sequence before the first TT-3/TT-4 packet: GO-2 (PZ-73),
GO-4 (TQ8 tube-separation), and the PZ-32 plan review of the R2
reservoir candidates (`kernel/tracer`, `ssi_trace`, `kernel/contact`) —
gate Z2 forbids silently duplicating them.
