# Known flaky tests (adjudicated, never silently skipped)

- `truck123d::realize_laws law_inclusion_exclusion_on_volume_intervals` (2026-11-01 FV-1 run, 2026-11-02 FCT-1 run).
  Pure arithmetic on proptest-random boxes, no kernel call. It asserts
  `union_ie` inside the enclosure with a 1e-9 slack, then `intervals_intersect`
  strictly on the same value: a rounding-level case passes the first and fails
  the second. Seeds: `loop/triage/2026-11-01_realize_laws.proptest-regressions`.
  Fix (booked, test owner): use the same slack in both assertions. Not a
  regression of any packet; adjudicate by seed if it appears in V5.

- `truck123d::loft_multistation floor_shaped_stack_certifies_in_bounded_wall`
  (2026-11-04 TST-1 run). A wall-clock-bounded test: 5.3 s at base, 1,104 s
  in the packet run under memory/CPU contention (machine at its commit
  limit), 10.4 s alone in quick on the same tree. It asserts elapsed wall
  time, so any contended verify can fail it. Adjudicate by an isolated
  rerun; fix (booked): bound it on work (spans/iterations), not wall time.
