# WORK PACKET LOOP-FRONTIER-1 - self-deriving frontier pin (harness)

Status: **READY** (authored 2026-10-15). Base: HEAD.

```yaml
id: LOOP-FRONTIER-1
class: mechanical
crates: [truck123d]
write_allow:
  - truck123d/src/realize/mod.rs
  - truck123d/tests/rz12_skeleton.rs
  - truck123d/tests/rz21_namespaces.rs
links: []
target_level: 0
```

## Problem (paid three times, 2026-10-15)

The frontier tests pin the mono row's first-unpassed stage as a string
constant: `R0-normalize` -> `R1-leaf` -> `R1-leaf: Loft (RZ-22d)`. Every
pipeline landing advanced the truth and stale-pinned the test; the composed
battery caught each one and the orchestrator amended by hand. The pin is a
progress readout (ORCHESTRATOR section 9.5) - its VALUE is the finding - but
its FORM should be derived, not transcribed.

## Task

1. In `realize/mod.rs`, add a test-visible helper
   `pub(crate) fn first_not_built_link() -> Option<String>`: walks the
   composed pipeline's STAGES in map order and returns the link id (plus the
   cause's residual detail, e.g. `R1-leaf: Loft (RZ-22d)`) of the first stage
   whose evaluation on the recorded mono-skin fixture yields
   `Cause::NotBuilt`. Implementation: probe with the same fixture the tests
   use (`tests/fixtures/mono_skin.json`), reuse `realize_tree`; if the
   pipeline constructs (no NotBuilt), return None.
2. Rewrite the two frontier assertions to compare against the helper instead
   of string constants. The assertions then verify the INVARIANT "the door's
   refusal names the pipeline's true first unbuilt link" - never stale, and
   still fail loudly if the door and the helper ever disagree (which would be
   a real defect: two walk paths diverging).
3. Keep each test's non-constant assertions unchanged (backing
   NotBuilt, kind non-null, typed refusal, payload namespaces).

## Done-when

- helper lands; both tests pass against it; the battery's realize gate green
- the string constants `R0-normalize` / `R1-leaf` / `R1-leaf: Loft (RZ-22d)`
  no longer appear as expectations in either test file
- a deliberately introduced mismatch (one commit-local check: change the
  helper's walk order, watch the test fail, revert) demonstrates the gate
  can fail - watched-failing evidence per the G-gate discipline

## Notes for the worker

Write RESULT.json AT THE WORKTREE ROOT. This is a harness packet: no vendor/
edits, no product semantics. The helper is `pub(crate)` + test-gated so no
production surface changes.
