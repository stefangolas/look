# Correctness linting and implementation discipline — plan of record

Owner-approved 2026-11-02 ("yeah sounds good keep it moving"). It was derived
from two external code reviews and a structured proposal, each checked against
the source; the evaluation is in the session record.

**Principle.** Every value says what it represents (form), how sure it is
(grade), and where it came from (provenance). Any transition that loses
information, gains certainty or changes representation goes through a
named, checked operation. The linter finds bypasses; the types make the
important bypasses unrepresentable.

## Layers

| # | Layer | Mechanism | Where |
|---|---|---|---|
| 0 | existing gates | house rules, G4/G6/G7/G9 (diff-scoped a82d40db), fail-closed V5, packet lint + Callers | verify.py, packet_lint.py |
| 1 | Clippy baseline | deny correctness + suspicious (if clean at L0); reasons on every `#[allow]`; cast lints on identity code. NOT `unwrap_used=deny` alone (pushes authors to fabricated defaults); NOT `perf=deny` | REP-2 step 6 |
| 2 | repscan rules (syn), audit mode + ratchet + same-line tagged opt-outs. Two tiers: tag-scoped (R2-a, exact R2-b; expands module by module) and a tag-free census of every other rule over the whole BOOLEAN PIPELINE (~156k lines, all ours: truck-shapeops/boolean, truck123d realize/csg/observe/oracle/atlas/bd_bridge, truck-epistemics), ratcheted per file. Upstream truck crates and non-boolean code are out of scope (owner 2026-11-02) | REP-1: `@rep` tags, address keys, semantic defaults, silent loss, defaulted trait methods, literal verdicts. REP-2: R2-a cross-derivation equality, R2-b recovered-identity census, R2-c information loss, R2-d strengthening sites, R2-e first-wins canonicalization, R2-f unchecked transformation (warn), R2-g reasonless allow | REP-1, REP-2 |
| 3 | types | `Graded<T,G>` upgraded only by a checker; outcome types (`RootSet::{Certified, Sampled{found,coverage}, Failed}`, `Minimum::{Local,Certified}`, `Assignment::{Greedy{max_gap},Verified}`); `VertexId::{Authored,Seed,Arc,Local{face,slot}}` with checked constructors and witness-gated merges; `Uv<Face>` / `Model` + space-typed tolerances; multiset incidence; `RawCell → RebuiltCell → ValidatedCell`, R4 accepts only `ValidatedGraph` with edge kinds from the edge object | EC-1, then retrofit |
| 4 | property tests | permutation invariance; identity ⇒ coordinates within contract; root coverage on known-count surface pairs (near-double roots, tangency); union-find diameter; lens slit fixtures | EC-1 |
| 5 | runtime witnesses | R4 refusal carries the minimal inconsistent parity cycle with per-edge provenance (GM-4 M4 promoted); refuse at the point of loss (identity drop, bits miss, rejected rebuild); stage checkers in the REP-1 trace | hardening / EC-1 |

## Regression corpus rule

A rule may gate only after it fails on a minimal reconstruction of the
documented incident it targets and stays quiet on the known-good controls:
- `nary_assemble`'s checked weld;
- `corrected_loop_uv`'s `FaceRef::new(0, face)`: the leaf is unused, so it is
  not a bug (verified 2026-11-02).

## Sequence

1. GM-4 (running): which sites actually break the monocoque (identity
   audit, M4 witness).
2. REP-1: tags, map, fail-open rules.
3. REP-2: data-flow rules, Clippy baseline.
4. Hardening packet, only for the site(s) M4 names.
5. EC-1: layers 3–5 in the edge/seed/cell code. Done when the recovered-
   identity count for seeds and edges is 0 and new code has no R2-a flags.
6. Retrofit, one module per packet: float_trace → float_cover → nclassify →
   nassemble. Each packet lowers its ratchet counts.

## Success measures

- Ratchet counts per rule and per file, trending down.
- Recovered-identity count (R2-b).
- Packets from a refusal to its root cause. It was about 7 on the R3/R4 line;
  the target is 1, the refusal naming the cause.
- Every rule keeps failing on its historical bug.

## Not doing

- A general reusable framework before a second consumer exists.
- Gating on mathematical preconditions (unimodality, Newton completeness):
  those become result types.
- MIR or Flowistry data flow as a gate: an on-demand diagnostic only.
- Retrofitting the whole kernel at once.
