# WORK PACKET TOPO-P6-SPHERE — the rational two-sphere flux fixture (P6 completion)

## Context

TOPO-PROBE-1 verified the flux-formula soundness on POLYNOMIAL fixtures (cube/box and
bicubic graph solid: every certified bracket contained the true value) but SKIPPED the
rational fixture for budget. Rational patches are the monocoque's regime (the hard pairs
are `spline_loft*spline_loft`, the M2 rational cascade is landed), so the soundness of the
rational path has never been fixture-tested. This packet closes that gap BEFORE the
recursive-gate work rides the same path (its Lemma-8 cleared-denominator G-evaluation is
exactly this regime).

Target facts: two unit spheres with centres 1 apart. The lens (intersection) has exact
volume 5*pi/12; the cut has V(A\B) = 4*pi/3 - 5*pi/12 = 11*pi/12. V(A) alone brackets to
4*pi/3.

## Fixture construction (pre-made judgements)

1. Build each sphere's boundary as the surface of revolution of a circular-arc profile
   that does NOT touch the rotation axis, through the landed lathe arm
   (`placed_lathe_patches` / `lathe_patch_rows`, bd_bridge.rs:6671+) so the patches are
   rational biquadratic elevated to rational bicubic `VolumeRow`s with positive weights.
   Avoid pole-degenerate patches entirely: choose the profile arc so no patch edge
   collapses to a point (the certified parser refuses `NonRegularPatch`).
2. If the lathe arm's profile admission refuses the arc, author the rational rows
   directly: each spherical cap of the lens is the revolution of an arc between two
   parallels; the two caps' union (plus nothing else - the lens boundary is exactly the
   two caps) is the certified cycle. Record which route was used in RESULT notes.
3. The patch layout must cover each cap with no gaps: verify coverage by checking the
   certified V(A) bracket FIRST (must contain 4*pi/3 with a reasonably tight width);
   a V(A) bracket missing 4*pi/3 is a construction bug, not a kernel bug - fix the
   fixture before drawing any conclusion.
4. Then run `certify_boolean_volume_impl` (bd_bridge.rs:19902) for:
   - V(A n B): bracket must contain 5*pi/12,
   - V(A \ B): bracket must contain 11*pi/12.
5. Record the brackets, the widths, and the `relative_tolerance` that certified. If the
   production default 1e-4 refuses by `RefinementBudgetExceeded` (the polynomial
   fixtures needed 0.25), record the tractability observation and certify at the loosest
   tolerance that closes - the soundness check is CONTAINMENT, not tightness.

## Hard constraints

1. MEASUREMENT ONLY: no production change. The fixture lives in the probe harness.
2. If any bracket EXCLUDES its true value: STOP and report immediately - that is a
   soundness bug in the rational flux path and outranks everything else (the
   TOPO-PROBE-1 P6 doctrine).
3. cargo via the cargoq shim; ASCII prints; RESULT.json AT THE WORKTREE ROOT, COMMIT
   BEFORE writing RESULT.json.
4. The two-run determinism bar applies to the fixture numbers (brackets must reproduce
   bit-identically across two fresh processes).

## Deliverables

- New tests in `truck123d/tests/lp_topo_probe1.rs` (the landed probe harness, `#[path]`
  spine): `p6_sphere_volume_a_contains_4pi_over_3`, `p6_sphere_lens_contains_5pi_over_12`,
  `p6_sphere_cut_contains_11pi_over_12`.
- `probe_out/<date>/p6_sphere.md`: the construction route, the coefficient/weight
  layout, the brackets, the tolerance used, and the two-run determinism record.
- Float-comparison assertions need the same-line `// H-3` opt-out; no unwrap/expect on
  new paths (H-1).

```yaml
id:          TOPO-P6-SPHERE
contract:    [TOPO-P6-SPHERE]
class:       measurement
crates:      [truck123d]
needs:       []
depends_on:  []
write_allow:
  - truck123d/tests/lp_topo_probe1.rs
  - truck123d/src/probe_tub.rs
  - probe_out/
read_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/characteristic.rs
  - probe_out/2026-09-23/REPORT.md
tests_required: [truck123d/tests/lp_topo_probe1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn placed_lathe_patches' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn lathe_patch_rows' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn parse_rational_patch' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'p6_test1_box_difference_contains_true_half_volume' truck123d/tests/lp_topo_probe1.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn certify_boolean_volume_impl' truck123d/src/bd_bridge.rs"}
budget:      {turns: 20, ctx_tokens: 60000}
```
