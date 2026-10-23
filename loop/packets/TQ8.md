# WORK PACKET TQ8 — the tube-separation check on polyline-as-exact arrangement paths (GO-4)

Status: **READY** (authored 2026-10-22; GO-4 gates TT-4's adoption).
Governing: docs/KERNEL_PARSIMONY_BUILD_SPEC.md §4.4 + TQ8. Base: current
integration/kernel-bg.

```yaml
id: TQ8
class: mechanical
crates: [truck-geometry]
write_allow:
  - vendor/truck/truck-geometry/src/arrange.rs
links: [R2-contact]
target_level: 1
```

## Problem (TQ8, verbatim)

`arrange_chart` (truck-geometry/src/arrange.rs:2719; context 2340-2760)
arranges certified PL sample curves **as if exact**. The arrangement of
the polylines is combinatorially equal to the arrangement of the true
curves only under a sufficient condition: the certified tubes around each
true curve are pairwise disjoint EXCEPT inside certified crossing boxes,
and each crossing box contains exactly one polyline crossing. Whether
that is checked is the open question. Under D6/Option B this becomes a
production precondition: the adopted atlas arrangement path relies on
polyline-as-exact, so the check must exist before TT-4.

## Task

1. **Audit** `arrange_chart`'s admission path: does any check establish
   tube separation or crossing-box uniqueness today? Record the finding
   with file:line evidence (the answer decides which outcome row fires).
2. **Add the check if missing**: pairwise certified-tube separation
   outside certified crossing boxes; exactly one polyline crossing per
   crossing box. The check REJECTS (typed) an arrangement whose inputs
   violate the condition — it never alters results for inputs that
   satisfy it (that is the soundness surface: existing baselines must be
   bit-identical).
3. **Pin tests**: (a) two curves with disjoint tubes -> arrange proceeds
   (unchanged output); (b) two curves whose tubes intersect without a
   certified crossing box -> typed rejection naming both curves; (c) a
   crossing box containing two polyline crossings -> typed rejection.
4. **Differential**: the production sweep-face paths that consume
   `arrange_chart` run green with unchanged outputs (the check is
   admission-only on this baseline). If any EXISTING production input
   FAILS the new check, that is a soundness finding on a live path —
   outcome row 3, STOP and register.

## Pre-registered outcome table

| Observation | Meaning | Next move |
|---|---|---|
| The check already exists and is sound | TQ8 answered yes; GO-4 clears on evidence | record the file:line chain; book TT-4 |
| The check was missing; added; baselines unchanged | GO-4 clears with the fix | land; book TT-4 |
| An existing production input fails the new check | a live path arranges polylines as exact where the sufficient condition fails — possible fabricated topology | STOP; register as a soundness finding; owner-ranked fix before TT-4 |
| The tube data does not exist at the call site (no certified tubes reach arrange_chart) | the check cannot be added at this layer; the adoption needs the tube-carrying interface | record; the interface requirement goes into the TT-4 adoption packet text |

## Done-when

- The audit answer + (if needed) the check + pin tests land in
  arrange.rs; fmt/check green; truck-geometry tests green.
- The differential on the consuming production paths is green with
  unchanged outputs (or outcome row 3/4 fired with the evidence).
- RESULT.json at the worktree root; no file outside write_allow touched.
