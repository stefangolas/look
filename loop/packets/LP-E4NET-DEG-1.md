# WORK PACKET LP-E4NET-DEG-1 - exact degree elevation unblocks engine cover's net construction: raise lower-degree patches to the uniform degree before the cleared-net composition (the computed fix for non_bicubic_pair x512)

Status: **READY** (authored 2026-10-05 at HEAD e17619ec). Class: design
(the computed fix for engine cover's first named gate; LP-E4NET-READ-1's
brief). Evidence: the `e4net_diag` histogram (probe_out/e4net_read1/):
**100%** of the 512 refused pairs are `non_bicubic_pair` (0
`pole_in_domain`) - 240 degree-(3,1) 4x2 patches among 3,120 bicubic
4x4 patches; `build_pair_net`'s composition gates on the exact (3,3)
degree class and refuses the rest, so the E4 float arm never runs
(`e4_gradient_unavailable` x9,994 leaf-level events) and no pair
bootstraps. Bernstein degree elevation is EXACT (a (3,1) net raises to
(3,3) by inserting zero-degree control rows - the represented function
is bit-identical up to rounding, and the elevation arithmetic is
convex-combination exact in the same outward discipline as
restriction).

## Design (pre-made; the worker churns)

1. **The elevation helper.** `patch_degree_raise(patch, target_rows,
   target_cols)`: exact Bernstein degree elevation per axis (the
   standard insertion rule, outward-rounded; the same rounding
   discipline as the landed restriction machinery). Idempotent,
   unit-weight and rational patches both supported (weights elevate
   like any scalar net).
2. **The call site.** In `build_pair_net`'s admission: instead of
   refusing a non-(3,3) pair outright, elevate BOTH patches to the
   component-wise max degree of the pair (rows/cols independently),
   THEN run the landed composition unchanged. The refusal stays for
   cases elevation cannot fix (if any exist in the predicate - READ
   the predicate; the elevation replaces only the degree-class arm).
   The `non_bicubic_pair` reason remains the typed refusal for
   whatever the predicate still rejects, with the histogram reporting
   the post-fix split.
3. **The rounding audit (the soundness bar).** Degree elevation's
   rounding is the same convex-combination class as restriction, but
   the E4 net is used for float PROPOSALS (never certificates) - state
   in the doc comment exactly what rigor contract the composed net
   carries (proposals only; certification remains the interval/Krawczyk
   machinery) so the fix cannot be misread as weakening a certificate.
4. **Scope guard.** No certificate change; no Krawczyk change; the
   composition itself untouched. vendor/truck untouched. Pairs that
   built nets before build the SAME nets (the elevation only runs on
   the previously-refused arm) - byte-identity for the
   already-admitted population.
5. **The validation run (the worker runs it).** f1/engine_cover, one
   driver run, LOOK_TRACE=1, ceiling 1800s: EXPECTED - the
   `e4_gradient_unavailable` count collapses (the 240 elevated patches'
   pairs admit), the trace/bootstrap machinery engages, and the
   histogram reports the post-fix split. The row verdict may still be
   refused at its NEXT gate (a 506-pair row may walk several gates) -
   the pass criterion is the admission change + the attribution of
   whatever comes next, NOT a constructed row.

## Cost model

240 elevated patches; elevation cost O(net) once per patch, cached
with the net build. The falsifier: the run's `e4net_diag` histogram
(non_bicubic_pair -> ~0 for the degree-class arm) and the
`e4_gradient_unavailable` collapse. The next gate (if any) is named by
the same run - the facade-walk pattern, one instrumented run per gate.

## Pass criterion

The elevation landed + the admission change demonstrated (the run's
histogram: the degree-class refusals gone) + the next-gate attribution
filed + already-admitted nets byte-identical + determinism.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_e4net_deg1.rs`: (i) elevation exactness
   (a (3,1) patch evaluated at sample points before/after raise to
   (3,3): identical to rounding); (ii) the previously-refused pair now
   builds a net; (iii) an already-admitted pair's net is byte-identical;
   (iv) the post-fix histogram split; (v) determinism.
3. The validation run filed to `probe_out/e4net_deg1/`.
4. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-E4NET-DEG-1
contract:    [LP-E4NET-DEG-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-E4NET-READ-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_e4net_deg1.rs
  - probe_out/e4net_deg1/
  - loop/results/LP-E4NET-DEG-1.json
read_allow:
  - probe_out/e4net_read1/e4net_histogram.json
  - loop/results/CENSUS-8-ENGINE-COVER.json
  - loop/scripts/census_row_driver.py
tests_required: [truck123d/tests/lp_e4net_deg1.rs]
anchors:
  - {id: I1, min: 1, cmd: "grep -cE 'fn build_pair_net' truck123d/src/bd_bridge.rs"}
  - {id: I2, min: 1, cmd: "grep -cE 'non_bicubic_pair' truck123d/src/bd_bridge.rs"}
  - {id: I3, min: 1, cmd: "grep -cE 'fn patch_weight_eval' truck123d/src/bd_bridge.rs"}
budget:      {turns: 16, ctx_tokens: 80000}
```
