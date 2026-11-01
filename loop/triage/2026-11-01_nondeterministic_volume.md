# Non-deterministic volume (found 2026-11-01 during G-8 verification)

`truck123d/tests/atlas_integrate_fold.rs::two_cluster_union_decomposes_and_sums`
(CT-220-INTEGRATE-FOLD, commit 91ed17af): the union of two disjoint clusters,
each a 2-cube containing a 1-cube, must be 16. It returns **17** (one inner
cube not absorbed) intermittently:

| tree | pass | fail (got 17) |
|---|---|---|
| base c12c9b96 (pre-G-8) | 8 | 7 |
| G-8 tree | 7 | 8 |

nextest runs each test in its own process, so this is non-determinism inside
one evaluation (likely iteration order: HashMap / parallel scheduler in the
component graph or the grouped fuse), not state leaking between tests.
Severity: a WRONG ANSWER, not a refusal. Priority over the refusal triage list.
Repro: `cargo nextest run --cargo-profile quick -p truck123d --test
atlas_integrate_fold -E 'test(=two_cluster_union_decomposes_and_sums)'` x15.
