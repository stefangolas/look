# Milestone tests (TH-1)

These tests are moved out of the per-packet suite with `#[ignore = "milestone: ..."]`.
The status below is the measured pre-change status on the G-3C2 tree
(`loop/triage/2026-10-31_nextest_quick_g3c2.txt.gz`, nextest quick,
2026-10-31). An ignore is a scheduling move, not a fix: a red test stays red.

Run one from its binary:

```console
cargo nextest run --cargo-profile quick -p truck123d --run-ignored only -E '<filter>'
```

| Test | Binary | Reason | Current status |
|---|---|---|---|
| `the_measure_wall_probe_natural_vs_hull_inside_cell_zero` | `truck123d::coincidence_diagnostic` | RZ-era diagnostic instrument; depends on the parked TT-5 partition reproducing. | **FAIL** (543.725 s), panic at `truck123d/tests/coincidence_diagnostic.rs:2069:5`: `the probe requires the TT-5 partition to reproduce` |
| `the_tt5_typed_u_residue_cells_are_classified` | `truck123d::coincidence_diagnostic` | RZ-era diagnostic instrument; its assert is an RZ-73 cost model, not a per-packet gate. | **FAIL** (1103.900 s), panic at `truck123d/tests/coincidence_diagnostic.rs:1935:5`: `RZ-73 cost model exceeded 5x the ~2 minute prediction` |
| `the_engine_cover_sheets_census_reads_the_landed_pair_set` | `truck123d::engine_cover_census` | Engine-cover census for a parked row, not a per-packet gate. | **PASS** (265.842 s) |
| `heavy_rows_decomposition_recorded` | `truck123d::cert_cost_scale` | Cost record for the two category-6 heavy rows, not a per-packet gate. | **FAIL** (120.345 s), panic at `truck123d/tests/cert_cost_scale.rs:514:5`: `build_power_unit: at least one completed facts call must exercise the per-patch certification phase within 120s (elapsed 120124.9 ms)` |
| `nstation_42_station_timing_kernel_class` | `truck123d` (lib target) | Wall-clock assert; per AGENTS performance numbers come from release builds. | **PASS** (0.025 s) |

Filters:

```console
cargo nextest run --cargo-profile quick -p truck123d --run-ignored only -E 'test(the_measure_wall_probe_natural_vs_hull_inside_cell_zero)'
cargo nextest run --cargo-profile quick -p truck123d --run-ignored only -E 'test(the_tt5_typed_u_residue_cells_are_classified)'
cargo nextest run --cargo-profile quick -p truck123d --run-ignored only -E 'test(the_engine_cover_sheets_census_reads_the_landed_pair_set)'
cargo nextest run --cargo-profile quick -p truck123d --run-ignored only -E 'test(heavy_rows_decomposition_recorded)'
cargo nextest run --cargo-profile quick -p truck123d --run-ignored only -E 'test(nstation_42_station_timing_kernel_class)'
```
