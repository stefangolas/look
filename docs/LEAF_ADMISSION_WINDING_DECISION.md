# Decision brief: loft admission — exact winding reconciliation vs source repair

**Status:** open decision, presented for external assessment.
**Decider:** the owner. **Author:** the orchestrator (2026-10-16).
**Scope of this document:** self-contained theory; no repository context is
required to assess it. Repo-specific evidence is cited generically where it
matters.

---

## 1. The decision question

A constructive-solidarity kernel builds leaves (primitive solids) from
*recipes*. One recipe family is the **loft**: a solid interpolated through an
ordered sequence of **stations**, each station carrying a closed planar or
spatial **section** (a closed curve with a traversal direction — its
*winding*).

The kernel's leaf-admission stage certifies each leaf before use. Two
certificates now fire on real input:

- **C1 (station winding inconsistency).** Adjacent stations traverse their
  sections with *opposite* winding. The interpolated surface bands then have
  inconsistent orientation; the solid's orientation is undefined.
- **C2 (authored cell-complex winding failure).** The abstract cell complex
  the recipe *authored* — vertices, edges, faces with oriented incidence —
  fails a winding audit: some edge is not used exactly twice with opposite
  orientation by its two incident faces. The complex is not the boundary of
  an orientable 2-manifold.

Two remedy classes are on the table:

- **Option A — source repair.** Treat C1/C2 as defects in the client
  programs (the recipe sources) and repair the sources so all sections wind
  consistently and the authored complexes audit clean. The kernel keeps
  refusing exactly as it does now.
- **Option B — admission reconciliation.** Extend leaf admission with an
  *exact* normalization step: reverse a section's parameter direction when
  (and only when) that makes the station sequence winding-consistent,
  recording the reversal in the leaf's authored identity. Refusal remains
  only for inputs no exact normalization can repair.

The question: which remedy class should the program adopt, where, and with
what pre-registered criteria.

---

## 2. The geometric setting, precisely

A loft leaf is authored as a cell complex K: stations in order, each
station's section curve, and band faces between consecutive stations. The
post-condition required of a leaf (before it may enter any Boolean stage) is:

1. K is a closed, oriented 2-manifold boundary (the winding audit — every
   1-cell used exactly twice, once per side);
2. every face patch is regular (non-degenerate parameterization);
3. membership agrees with the recipe's intent on sampled points.

Two invariance principles constrain any repair:

- **P-NoResample.** Station sections are never *resampled* — never
  re-derived by evaluating a replacement curve at new parameters. Resampling
  silently perturbs the geometry the author specified and destroys the
  identity link between the authored curve and the built leaf.
- **P-AuthoredIdentity.** The leaf's cell complex is *authored*, not
  inferred from geometry. Every repair must be recorded in the authored
  identity (so two leaves built from differently-normalized inputs remain
  distinguishable, and identity never depends on tolerance-based matching).

---

## 3. The key technical fact: parameter reversal is exact

Reversing a curve's parameterization — mapping `t ↦ c(a + b - t)` for the
curve's parameter interval `[a, b]` — is an **exact reparameterization**:

- the image point set is identical;
- the derivative direction flips sign, which flips the traversal winding;
- no point of the original section is ever replaced, moved, or
  re-approximated.

Therefore reversing a station's section is **not** resampling and does not
violate P-NoResample. It changes representation, not geometry — the same
distinction as reading a curve in the opposite direction. What it *does*
affect is authored identity: the reversed curve must be recorded (e.g. a
flag on the station) so the authored K remains a deterministic function of
the input. This is a bookkeeping obligation, not a mathematical obstacle.

This fact is what makes Option B even eligible: the choice is not
"approximate and normalize" vs "pure and refuse" — it is "exactly
re-represent and normalize" vs "pure and refuse".

---

## 4. The compatibility fact

The program's target is compatibility with a reference CAD library (the
surrogate surface on which the corpus of client programs was authored). That
reference's loft construction is documented behavior-tolerant: it accepts
sequences of sections with mixed winding and internally reconciles them
(its underlying kernel re-orients section wires as needed). The corpus
programs were authored against that reference and built successfully on it.

Consequence: mixed winding in a client program is **not a modeling error by
the corpus's own standard** — it is an input class the compatibility target
accepts. An admission layer that refuses it diverges from the compatibility
surface, and *every* client program that hits the class diverges the same
way, in perpetuity.

---

## 5. The two certificates are not the same defect

The measured evidence (a 4-row sample of a 53-row corpus, run through the
certified admission layer at the first post-implementation census):

| Row class | Certificate | Reading |
|---|---|---|
| nested-loft body part | C1 | stations 1, 2 wind oppositely — a *representation-level* inconsistency between well-formed sections |
| legacy control part | C2 | edge (0,1) of the authored complex is used once, not once-each-way — the *cell complex itself* is not a manifold boundary |

These are categorically different:

- **C1 is exactly the class Option B's reconciliation repairs.** The
  sections are individually well-formed closed curves; only their traversal
  directions disagree. Reversal is exact and decisive.
- **C2 is not obviously repairable by reversal.** An edge used once in a
  supposedly-closed complex means the *band structure itself* is malformed —
  either the client recipe is genuinely malformed data (a loft the legacy
  pipeline faked and never truly built), or the leaf *builder* constructed
  the band edges wrongly (a builder bug, i.e. kernel defect, not a client
  defect). No admission-side normalization of section winding addresses an
  edge-incidence defect directly.

**Therefore the decision is not actually A-vs-B as a single choice.** The
correct structure is: B for the C1 class (plus the general principle it
embodies), and a *diagnosis-first* rule for the C2 class — inspect the
offending recipe, classify (malformed data vs builder bug), and only then
repair the source or amend the builder.

---

## 6. Pre-registered assessment criteria

An external assessor should score each option against these, stated before
implementation:

**Coverage.**
- A: per-source; the 4-row sample found the class twice; the remaining 49
  unmeasured rows each carry unmeasured risk of the same defect. Coverage
  grows only by hand.
- B: class-wide, once, at one certified site. New instances are handled
  with zero marginal cost.

**Compatibility.**
- A: diverges from the reference implementation for every mixed-winding
  program; the divergence is silent to the author until refusal.
- B: matches the reference implementation's documented tolerance.

**Exactness / soundness.**
- A: sound by construction (no kernel change).
- B: exact (parameter reversal), but adds a normalization rule whose
  *decision procedure* must itself be certified: which sections reverse?
  The standard rule — orient every section consistently with the first
  station (or with a canonical winding test per closed curve) — is
  deterministic; the risk is not ambiguity of outcome but *bookkeeping*
  (P-AuthoredIdentity: reversals must be recorded).

**Honesty of refusal.**
- A: refusal remains for genuinely malformed complexes (good), but also for
  the benign class (bad).
- B: must keep a typed refusal for the *residually unrepairable* case —
  winding inconsistent **within** a single closed section (a section that
  is not a simple closed curve's consistent traversal, e.g. a figure-eight
  parameterization). This case is real and must not be silently
  "normalized". The refusal taxonomy must distinguish:
  - repaired-by-reversal (proceed, recorded),
  - intra-section inconsistency (refuse: genuinely ambiguous, no exact
    repair exists),
  - cell-complex winding failure (refuse: route to the C2 diagnosis rule).

**Cost and risk.**
- A: low implementation cost, unbounded recurring cost (per-row), and an
  unrepaired-row tax every census.
- B: one design-class packet (decision procedure + identity recording +
  three-way refusal taxonomy + tests on the two known real fixtures);
  moderate cost, paid once. Risk: a wrong normalization rule corrupts
  identity bookkeeping — mitigated by the recording requirement and by
  testing that reversal leaves the point set fixed (an oracle the packet
  can assert exactly).

---

## 7. The recommendation

**Adopt B for C1, diagnosis-first for C2.** Concretely:

1. Implement admission winding reconciliation: for each station after the
   first, test winding consistency against the adopted convention; when
   inconsistent, apply exact parameter reversal and record it in the
   authored identity. Never resample. Refuse (typed) only the intra-section
   case.
2. Refuse C2 certificates as today, but pair each with a mandatory
   diagnosis step that classifies malformed-source vs builder-defect
   before any repair is chosen. Do not bulk-repair sources for C2 on no
   evidence.
3. Re-run the corpus census after (1): the pre-registered expectation is
   that C1-class rows advance past leaf admission; any row still refusing
   with C1 after reconciliation is a falsifier of the implementation (not
   the decision).

**What would change this recommendation:**

- Evidence that the reference implementation does *not* tolerate mixed
  winding (i.e. the compatibility claim in §4 is wrong) → A becomes
  correct for C1 as well, since divergence-from-reference would be a
  property of the inputs, not the kernel.
- Evidence that reversal breaks the downstream stages (e.g. the Boolean
  stage's contact machinery depends on station parameter *direction* in a
  way reversal perturbs) → the reconciliation must move to a
  representation boundary where direction is provably irrelevant, or the
  option reopens. This is checkable before implementation: the direction
  only flows through authored identity and band adjacency, both of which
  are under the implementation's control.
- Evidence that the C2 class is *systematic* (multiple rows failing the
  winding audit identically) → suspicion shifts from malformed data to a
  builder defect shared by the family, and the diagnosis step becomes the
  main line rather than a per-row check.

---

## 8. Summary for the assessor

The decision reduces to three checkable claims:

1. **Exactness:** parameter reversal changes representation, not geometry
   (§3). Verify the mathematics; if accepted, B does not violate the
   no-resampling principle.
2. **Compatibility:** the reference implementation tolerates mixed station
   winding, so refusing it is a compatibility divergence affecting a whole
   input class (§4). Verify against the reference library's documented
   loft behavior.
3. **Disanalogy:** the two certificates are different defect classes; B
   repairs only C1, and C2 requires diagnosis before repair (§5). Verify
   the certificate semantics.

If all three hold, B-for-C1 + diagnosis-for-C2 dominates A on coverage,
compatibility, and honesty of refusal, at a one-time bounded cost. If any
fails, the corresponding part of the recommendation falls with it, and the
criteria in §6 say which.
