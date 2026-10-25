# R0-CSE DESIGN — leaf interning at the tree compiler (engine_cover_core's exact-duplicate refusal)

Status: DESIGN (2026-10-25, main session, owner-authorized direction —
the RZ-61 escalation's preferred option). Implementation packet: RZ-74
(registered; dispatches when TT-6's loft.rs write set frees). Governing
context: docs/CSG_REALIZATION_BUILD_SPEC.md (the realize pipeline,
R0-normalize), loop/assembly/realize.yaml (R0-normalize link), RZ-59 /
RZ-61 in loop/STATE.md.

## 1. The failure, precisely

`engine_cover_core` refuses typed `COINCIDENT` at R2. RZ-59 proved the
cause: leaves 2 and 20 of that tree are the SAME `trim_prism` authored
twice — identical content digest `0x73927e19eba3db8d` — pinned by the
real-fixture test
`truck123d/src/realize/leaf/loft.rs::the_engine_cover_core_fixture_names_one_exact_duplicate_leaf_pair`.
RZ-61 escalated and proved the duplicate is LOAD-BEARING: the two
occurrences sit in two DISTINCT subtraction nodes (`shell = cut(shell,
sill)`; the exit-bead chain `...cut(exit_bead, sill)...`); removing
either occurrence moves the constructed solid, and factoring the shared
subtraction out of the union changes the OCC reference result
(order-sensitive). So the input is legitimate and the pipeline fails
it: **two identical leaf instances across subtrees surface as the
coincident class, whose landed branch keys on whole-leaf equality and
refuses.**

## 2. The site

`truck123d/src/realize/mod.rs::collect` (R0-normalize's leaf walk)
concatenates per-subtree leaf vectors and hands `(Vec<LeafSolid>,
BoolFn)` upward; `BoolFn`'s expression references leaves by `Var(i)`
indices into that flat vector. Nothing interns: the same authored
recipe+place realized twice becomes TWO `LeafSolid` entries. Every
downstream stage (broadphase, contact, cover, classify) enumerates
leaf PAIRS over that flat vector, so the identical pair exists and the
classifier refuses.

The leaf already carries a content identity:
`truck123d/src/realize/leaf/mod.rs::LeafSolid::digest` (`pub(crate)`,
FNV-1a over the exact bit pattern of the authored `K` — identical
digests mean identical authored topology and geometry). The interning
key already exists.

## 3. The mechanism (RZ-61's preferred direction, verbatim)

**One `LeafSolid`, referenced twice by the `BoolFn` (`Var` reuse); the
cover partitions it once.**

- `collect` interns leaves by `digest()`: the returned vector holds
  UNIQUE leaves; identical occurrences append no new entry.
- The `Var` indices in the `BoolFn` expression are remapped to the
  interned vector (both occurrences of the sill become the same index).
- The tree structure is UNCHANGED: the two subtraction nodes remain
  distinct nodes of the `BoolFn`; only the leaf table dedups.
- Downstream stages consume the deduped vector unchanged — no contact,
  cover, or classify code changes.

## 4. Semantics invariants (each pinned by a test)

- **I1 — evaluation equivalence (the R0 postcondition).**
  `eval(normalize(t), p) == eval_tree(t, p)` on the real fixture trees
  at sampled points. `check_normalized` (`realize/mod.rs`) is
  currently a `Proven(())` stub; RZ-74 gives it a real body exercising
  exactly this property and calls it on the fixture trees. (Giving the
  stub a body is a gate STRENGTHENING, not a loosening.)
- **I2 — the constructed solid is unchanged.** The analytic box row's
  V6/funnel anchor stays bit-identical; the realized witness of every
  existing green row is unchanged. CSE shares the leaf REALIZATION; it
  never reorders or factors boolean operations (RZ-61's OCC
  order-sensitivity caveat is respected by construction).
- **I3 — the COINCIDENT class semantics are narrowed deliberately.**
  The whole-leaf-equality branch of the classifier can no longer fire
  on interned trees, because identical instances no longer exist as
  distinct entries. This is the OWNER-DECIDED change (RZ-61 preferred
  direction). The RZ-59 pin test is AMENDED to pin the new behavior:
  the duplicate pair no longer appears as two leaves; the row proceeds
  past the COINCIDENT refusal (expected next frontier on that row:
  the trace-crossed R2 class). The amendment states the owner decision
  in the test comment — this is a deliberate supersession of a pinned
  behavior, recorded in the ledger, not a loosened gate.
- **I4 — digest is the interning key, so digest soundness is
  load-bearing.** Pre-flight anchor audit: the digest must cover every
  field that affects geometry (recipe, place, and — since RZ-70 — the
  recorded trim composition). If any geometry-affecting field is
  missing from the digest, interning two leaves with equal digests
  but different geometry would be UNSOUND. The packet proves coverage
  (the digest mint site lists its inputs; a test interns two leaves
  differing in every field and asserts distinct digests).

## 5. What this design does NOT do

- **No shared-region coincidence.** RZ-60's divergence (DISTINCT
  leaves with a shared positive-area region) is TT-7-scoped theory
  (the CoincidentRegion certificate); CSE only removes exact-duplicate
  instances.
- **No whole-leaf-across-subtrees coincidence semantics beyond
  dedup.** After interning, the classifier never sees the pair —
  there is no new coincidence SEMANTICS to admit, which is why this
  design needs no theory and no TT-7.
- **No reordering, no factoring, no CSE of boolean subexpressions.**
  Only leaf interning. Expression-level CSE would touch operation
  order (RZ-61's OCC caveat) and is out of scope.

## 6. Scope

Write set: `truck123d/src/realize/mod.rs` (collect + check_normalized
+ the amended/new tests as needed) and the RZ-59 pin site
(`truck123d/src/realize/leaf/loft.rs`). No vendor file is touched —
this is the door-side tree compiler. **Dispatch constraint: loft.rs is
in TT-6's running write set — RZ-74 dispatches when TT-6 lands** (the
fixed dispatcher holds it automatically).

## 7. Risks

- **Digest under-coverage** (I4) — the only soundness risk; mitigated
  by the pre-flight audit + the distinctness test.
- **Index-remap bugs** — mitigated by I1's real checker + the existing
  green rows' anchors.
- **A row that DEPENDED on the duplicate being visible** — none known;
  the classifier's whole-leaf branch was the only consumer, and its
  behavior on interned trees is pinned by I3's amended test.
