# WORK PACKET FV-1 — the multi-component union fold returns a wrong, tight volume about half the time; the grouped fuse grades a coarse fallback as Certified

Status: **READY** (authored 2026-11-01; owner: "definitely fix the
correctness bug"). Base: integration/kernel-bg at or after 1e1c8191.

You are fixing a located defect class. The orchestrator has reproduced and
bisected it (below). Do not re-derive what is listed as measured. If
something you need is outside `write_allow`, that is a SPEC_GAP: stop and
report the file, the line and why.

```yaml
id: FV-1
class: design
crates: [truck123d]
needs: []
links: [fold-volume]
target_level: 3
write_allow:
  - truck123d/src/oracle/membership.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/src/bd_bridge/telemetry.rs
  - truck123d/tests/fv1_fold_isolation.rs
budget: {turns: 80, ctx_tokens: 300000}
```

House rules: every cargo invocation goes through the queue. Build with
`CARGO_BUILD_JOBS=2`. Test under the quick profile. Do NOT run the whole
truck123d suite; the orchestrator runs it at merge. **Do not edit
`truck123d/tests/atlas_integrate_fold.rs`**: its oracle (16) is correct
(see "The oracle is right"). Never update a pinned value to pass. Never
report a FloatDecided value as certified. `// H-3` goes on the same line as
any float literal in a test. rustfmt changed files only. RESULT.json at the
worktree root, and **do not commit RESULT.json**. Commit your work.

## What is measured (orchestrator, 2026-11-01, DLL built from 1e1c8191's tree)

Harness: `bd_facts(tree_json)` from a fresh python process per run (one
process per evaluation, so every process-wide memo starts empty). Boxes are
CENTERED on the part position: `box(s) at (x,y,z)` spans `[x-s/2, x+s/2]`
per axis. `A0 = 2-cube at (1,1,1)`, `A1 = 1-cube at (1,1,1)` (strictly
inside A0), `B0/B1` = the same pair translated. All are left-associated
union chains.

| case | operands | true volume | observed (runs) |
|---|---|---|---|
| test `two_cluster_union_decomposes_and_sums` | A0, A1, B0@(11,1,1), B1@(11,1,1) | 16 | 16 x4, **17 x4** (8 runs); bracket `[17-2e-14, 17+2e-14]` when wrong |
| `rev` | B0, B1, A0, A1 | 16 | 16 x3, **17 x3** |
| `four_y` | A0, A1, B0@(1,11,1), B1@(1,11,1) | 16 | 16 x1, **17 x5** |
| `four_far` | A0, A1, B0@(101,1,1), B1@(101,1,1) | 16 | 16 x5, **17 x1** |
| `four_y`, `RAYON_NUM_THREADS=1` | | 16 | 16 x3, **17 x5** |
| `four_y`, `RAYON_NUM_THREADS=2` | | 16 | 16 x7, **17 x1** |
| `A0A1B0` (components {A0,A1}, {B0}) | | 16 | 16 x6 |
| `A0B0B1` (components {A0}, {B0,B1}) | | 16 | 16 x6 |
| `pairA` (2 operands, binary path) | A0, A1 | 8 | 8 x6 |
| `three_gen` (one component) | A0, A1, 0.5-cube@(1.2,1.1,0.9) | 8 | 8 x6 |

When wrong, the fold stats are identical to a right run
(`components=2 graph_edges=2 boolean_dispatches=2 memo_hits=4`).

**What this pins down:**
1. The wrong value needs **two non-singleton components**, i.e. two
   `fold_selected` calls in one `certify_fold_volume`. One non-singleton
   component (with or without singletons) is always right.
2. The error is +1 = one inner cube's volume: one sub-fold returns 9
   (A0 ∪ A1 counted as the sum, the inner cube not absorbed) with a
   certified-width bracket. **That is a wrong answer reported as certain.**
3. It is per-process random and **survives `RAYON_NUM_THREADS=1`**, so it
   is not a thread race. Rust's `HashMap`/`HashSet` `RandomState` is
   seeded per process: an iteration order, or an address order, decides
   whether the second sub-fold reads something the first one left.
4. The rate depends on the clusters' placement (x vs y translation), so the
   wrongly-read state is geometry-dependent, not a counter.

## The oracle is right

`box_at(size, x, y, z)`: `a0 = box_at(2.0, 1.0, 1.0, 1.0)` is the 2-cube
`[0,2]^3`, `a1` the 1-cube `[0.5,1.5]^3`, strictly inside. Each cluster's
union is 8, the total is 16. 17 is wrong.

## Possibility space for the cause (every finding lands in exactly one)

| id | class | signature |
|---|---|---|
| K1 | hash-order dependence of a VALUE | a `HashMap`/`HashSet` iterated in the fold path; the iteration order changes a sum, a selection or a first-match |
| K2 | address-order dependence | sorting, keying or tie-breaking by a pointer or allocation address |
| K3 | cross-sub-fold state | process-wide or thread-local state written by sub-fold 1 and read by sub-fold 2 under a key that does not determine the value (a key missing an input, a 64-bit collision, an entry valid for one operand set and read for another) |
| K4 | per-call state scoped too wide | a registry or memo cleared per boolean-volume call or per `bd_facts`, not per `fold_selected` |
| K-OUT | none of these | STOP, report |

Measured facts 1 to 3 say the cause is (K1 or K2) combined with (K3 or K4):
an order decides WHICH leftover state sub-fold 2 reads. Name the exact
pair.

## Steps

1. **L0 (base, before any change).** Write
   `truck123d/tests/fv1_fold_isolation.rs`, which runs `bd_facts` in N = 20
   fresh python processes per case (reuse the staging pattern in
   `atlas_integrate_fold.rs`; copy it, do not import it), for the cases
   `four_x` (the test's), `rev`, `four_y` and `four_far` above. Record the
   histogram of volumes. Expect some 17s on the base: **the test must FAIL
   on the base first.** Record that.
2. **Locate.** Under `LOOK_TRACE` (or a test-only hook), print each
   component's sub-fold certificate (`bracket_lo`, `bracket_hi`) in
   `certify_fold_volume`. Then, one at a time, clear each piece of state
   that survives between the two `fold_selected` calls: the process-wide
   memos in `bd_bridge.rs` (`own_volume_memo`, `product_memo`,
   `bracket_memo`, `patch_memo`, `count_memo`, `facts_memo`) and the
   thread-locals in `membership.rs` that hold values, not counters (the
   net memo `ACTIVE_NET_MEMO`, the hierarchy oracle memo, the clear-region
   cache, `ATLAS_PREPASS`, the CT-310 co-support state, and any others you
   find). The one whose clearing makes all 20 runs return 16 is the carrier.
   Then read its key and its iteration and name the K pair. This step is
   diagnosis only; revert the clearing.
3. **Fix the carrier at its key or scope, not by clearing.** The rules:
   - **I-ISO (sub-fold isolation):** the certificate `fold_selected`
     returns is a function of its operand rows and options only.
   - **I-KEY:** a memo entry is read only under a key that encodes every
     input its value depends on, and value-affecting iteration over a hash
     collection is replaced by a deterministic order (sorted keys or a
     `BTreeMap`).
   Clearing a cache between sub-folds is acceptable ONLY if the carrier is
   per-call state (K4) whose documented scope is "one boolean-volume call";
   then scope it per `fold_selected` and say so.
4. **Grade honesty in the grouped fuse (separate defect, same path).**
   `tree_boolean_with_coverage` delivers the grouped fuse with
   `canonical_policy_ledger(P2Grade::Certified, Some(0.0), fold_volume)`
   whether or not `boolean_fold_volume` succeeded. When the fold refused
   and `fold_bracket` came from `fuse_realized_fold_bracket` (the coarse
   `[max, sum]` bound) or is `None`, the ledger must not say `Certified`;
   use the grade the epistemics crate defines for a reported, non-certified
   bound. Measured example: a 1-cube straddling the 2-cube's face
   (`A1 at (0.75,1,1)` style) gives a fold bracket `[8,10]` and a reported
   volume 9 for a true 8.5 (or 8 with a deeper inner cube). The bracket is
   honest; the `Certified` label is not. Do not change the facts `volume`
   field's definition (BO-061 D1 documents it as the bracket midpoint).
5. **Record only, do not change:** `bd_facts` reports the union of two
   disjoint clusters with `bbox` = the base operand's box and
   `solid_count = 1`. `count_union_uncached` documents this ("a routed
   boolean row's measured geometry is its base operand"). Report it in
   RESULT as an owner question; do not touch it.

## Callers (traced 2026-11-02, recorded after dispatch)

- **Link:** R0/facts boolean folds (volume of a grouped fuse).
- **Production chain:** `bd_bridge::tree_boolean_with_coverage`
  (`truck123d/src/bd_bridge.rs:3937`) → the n-ary fold → `fold_selected` →
  the membership oracle's witness parse, memoized in `WITNESS_PARSE_CACHE`
  (`truck123d/src/oracle/membership.rs:1857`, cleared at `:1162`). Both files
  are in this write set, so there is no island.

## Formal model

- **Theorem 8B (union decomposition), as used.** If the operands split into
  components C_1..C_m that are pairwise certified disjoint (hull
  separation), then V(∪ all) = Σ_k V(∪ C_k). It is correct. The
  implementation also needs **I-ISO**, which the code never stated: each
  V(∪ C_k) must be computed from C_k alone. The measured failure violates
  I-ISO, not 8B.
- **Hypotheses, bound to measurements:**
  - H1 (measured at L0: the 20-run histograms on the base) the base gives
    17 on some of 20 runs for at least one case.
  - H2 (measured at L0, step 2: the 20-run histogram with each candidate
    state cleared) exactly one carrier, whose clearing gives 20/20 = 16.
  - H3 (measured at L0 and L2: the same histograms and per-component
    brackets after the fix) 20/20 = 16 on every case, and the
    per-component brackets are bit-identical across the 20 processes.
- **Grades:** the fix makes the certified value correct; nothing changes
  grade except step 4, which can only lower a label.

## Observables

- **L0:** the 20-run histograms per case on the base; the test fails.
- **L1 (unit/integration tests in `fv1_fold_isolation.rs`):**
  `two_cluster_union_is_16_in_every_process` (all 4 cases, 20 processes
  each; failed on base first);
  `each_sub_fold_matches_its_cluster_alone` (the per-component bracket
  equals the bracket of that cluster folded alone, bit for bit);
  `a_coarse_grouped_fuse_bracket_is_not_graded_certified` (step 4).
- **L2:** the same histograms after the fix; the named carrier and K pair,
  with the key's fields before and after.
- **L3:** `cargo nextest run --cargo-profile quick -p truck123d --test
  atlas_integrate_fold` x 5, all green; and the test files whose names
  contain `fold`, `fuse` or `cosupport`, green apart from base failures you
  confirm on the base.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| H1, H2, H3 hold | defect fixed at its carrier | merge |
| H1 false (no 17 in 20 runs on base) | the repro depends on the environment | STOP; report your environment and 3 runs of the orchestrator's cases |
| H2 false: no single clearing fixes it | two carriers, or K1/K2 inside one sub-fold | report every clearing's histogram; fix only if each carrier is named |
| H2 false: the carrier is outside write_allow | SPEC_GAP | report file, line, key |
| H3 false after the fix | the fix is partial | report the histograms |
| all hypotheses hold, conclusion fails (20/20 = 16 but `atlas_integrate_fold` still flakes) | implementation bug in the test or the fix | report the failing invariant |
| a cause outside K1–K4 | the map is incomplete | STOP; report |

## Anchors (verified 2026-11-01 at 1e1c8191; count exact, `rg -c`)

| file | pattern | expect |
|---|---|---|
| `truck123d/src/oracle/membership.rs` | `pub fn certify_fold_volume\(` | 1 |
| same | `fn fold_selected\(` | 1 |
| same | `fn accumulate_certificate\(` | 1 |
| same | `fn own_volume_bracket\(` | 1 |
| `truck123d/src/bd_bridge.rs` | `pub fn fuse_nary\(` | 1 |
| same | `fn facts_boolean_bracket\(` | 1 |
| same | `fn fuse_realized_fold_bracket\(` | 1 |

If a count differs, STOP: `ANCHOR_MISMATCH`.

## Done-when

L0 recorded (fails on base); the carrier and K pair named; the 3 L1 tests
pass; L2 20/20 on every case; L3 green apart from confirmed base failures;
`cargo check -p truck123d --all-targets` passes; rustfmt clean;
RESULT.json (not committed) with the outcome row; work committed.
