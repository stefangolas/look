# WORK PACKET GO-5 — the one-arithmetic declaration for the certificate families (TQ3 scoped)

Status: **READY** (authored 2026-10-23; GO-5 gates TT-5). Base: current
integration/kernel-bg.

```yaml
id: GO-5
class: survey
crates: []
write_allow:
  - docs/TRACE_TOPOLOGY_THEORY.md
links: [R2-contact]
target_level: 1
```

## Question (gates table, verbatim)

"The certificate families declare ONE arithmetic (inari or
certified-RN+ulp) and the theory's soundness argument is stated in that
semantics; width-consuming control-flow sites enumerated." TQ3's
monotonicity argument is externally banked; this packet makes the
declaration operational for TT-5's certificate stack.

## Task

1. **Enumerate the certificate families' arithmetic** (the exclusion +
   graph + partition stack in truck-shapeops: carrier_bspline's
   iv_*/krawczyk_defect/contraction_norm, nary's enclosures,
   cert_check's recomputes, the adopted arrangement.rs): for each, the
   actual interval semantics (inari / RN+ulp with the PZ-73
   whole-interval guard / exact rational). Evidence file:line.
2. **Declare the ONE arithmetic** for the certificate families: the
   declaration states which semantics the soundness argument is stated
   in (the theory's directed-outward-rounding requirement) and whether
   the declared semantics is SOUND for it (outward rounding on every
   bound; non-finite ⇒ whole interval per PZ-73). If the families are
   mixed, the declaration states the crossing points and proves (or
   flags) soundness at each crossing — mixed is acceptable ONLY if
   every crossing is outward-safe.
3. **Enumerate the width-consuming control-flow sites**: every site in
   the boolean/arrangement stack where an interval WIDTH (not just
   inclusion) drives a decision — subdivision depth, budgets,
   contraction < 1 tests, margin thresholds, the 65,536-piece
   partition budget. Each site: file:line, what width drives, and the
   monotonicity class (acceptance-monotone: tighter only adds
   certifications / potentially non-monotone: tighter could flip).
   Non-monotone sites are the TT-5 driver's declared hazards.
4. **Record the declaration** in docs/TRACE_TOPOLOGY_THEORY.md as a new
   numbered section (GO-5 Declaration — normative), citing the
   enumeration. Edits to the theory doc are ADDITIVE (a new section +
   the adjudication register row); no existing section is rewritten.

## Outcome table

| Observation | Meaning | Next move |
|---|---|---|
| One semantics dominates and it is outward-safe; non-monotone sites few and named | GO-5 clears; TT-5's driver inherits the declared hazards | land; TT-5 gates open |
| The families are mixed with an unsound crossing | a certificate stack crossing between semantics without an outward-safe seam | the crossing sites are fixed (small packet) BEFORE TT-5 |
| A non-monotone site sits on an acceptance path | tighter arithmetic could flip verdicts — TQ3's hazard class | named in the declaration; TT-5's outcome table carries it |

## Done-when

- The declaration section lands in the theory doc (additive); the
  enumeration tables (families + width sites) are in RESULT.json at the
  worktree root and summarized in the doc section.
- No source file modified; fmt n/a (docs only).
