# PERF-0 - release timing and hot-path profile (2026-11-09)

Code: `packet/PATHFIX-1-rows` at `6eb51a86` + the uncommitted probe edit (test code only). Release profile unchanged, `LOOK_V6_CHECK` unset, `loop/scripts/busy_check.py` before and after every timed run. Raw samples and logs in `raw/`, numbers in `perf0.json`. Hardware in `raw/hardware.json`; `look doctor --json` was not available in this tree.

## Timing (release, fresh process; quiet runs only)

| Row | Quiet runs | Wall (s) | R2 (s) | R3 (s) | R6 (s) | Quick build, for comparison |
|---|---|---|---|---|---|---|
| `f1/ladder/00_cut` (monocoque cut) | 4 of 5 | 7.83-8.17, median 7.95 | 3.11-3.19 | 1.90-2.15 | 2.71-2.82 | 26.1 s (older run) |
| `f1/ladder/02_rim_bead` (refuses at R3) | 3 of 3 | 113.8-117.1, median 114.0 | 66.9-68.1 | 46.8-47.7 | - | about 230 s |
| `f1/ladder/07_wb_upper_aft` (refuses at R3) | 1 of 3 | 157.7 | 92.5 | 65.1 | - | about 254 s |

OCC: not measured. `loop/scripts/occ_cut_timing.py` failed with `ModuleNotFoundError: No module named 'cadgen'` (`raw/occ.log`).

## Profile (RIP sampler, line-table build, every thread every 20 ms)

| Row | In-kernel samples | Largest costs |
|---|---|---|
| cut | 842 (packet asks 2,000) | `gates::homology` `xor_row` 23.5% + `row_rank_mod2` 5.6% (homology.rs:348 alone 23.4%); `try_bspline_basis_functions` 8.9%; `cert_check.rs` about 8% |
| `grown/blister_skin` | 999 | `try_bspline_basis_functions` 16.4%; `xor_row` 5.9%; `carrier_bspline::invert3` 3.4% |
| `ladder/02_rim_bead` | 3,071 | `try_bspline_basis_functions` 17.8%, `homogeneous` 5.7%, knot-span search (`presearch`, `rposition`), `invert3` 3.8%, `der_mn` 2.5% |
| `ladder/07_wb_upper_aft` | 2,815 | `try_bspline_basis_functions` 18.9%, `homogeneous` 5.1%, `invert3` 3.8%, `der_mn` 2.6% |
| `mono_downstream/hoop` | 0 | finishes before the sampler attaches |

Stage attribution by source path is rough: 52-68% of samples landed in files outside the kernel's `boolean/` tree (NURBS evaluation, arithmetic and iterator code), which the classifier could not assign to a stage. The function and line tables are exact.

## Hypotheses

- **H1 (release at least 1.5x faster than quick 26.1 s): holds.** 7.95 s, 3.3x.
- **H2 (R2 + R3 over 50% of the cut): holds.** 64%. R6 is the other 35% (2.75 s). On the refusing ladder rows R2 + R3 are all of the time.
- **H3 (exact arithmetic and homology are the largest named costs): holds for the cut, not for the slow rows.** The cut's largest cost is the homology rank check (about 29%). The slow rows are dominated by NURBS surface evaluation inside point inversion (`carrier_bspline::invert3`): basis functions, knot-span search, homogeneous division and derivatives.

## Outcome table rows that apply

- **"One function or line > 25%" -> a hoist first.** On the cut, `homology.rs:348` is 23.4% on its own and the homology rank check about 29%. On the slow rows, the NURBS evaluation family together is well over 25%.
- **"Costs differ a lot across rows" -> rank by row count, not by the monocoque.** The cut is homology-bound; every refusing ladder row is evaluation-bound.

## What the next speed packet needs (cost-model law)

1. Counters before any change: `invert3` calls per row, surface evaluations per call, and basis-function evaluations per surface evaluation. The profile names the cost; it does not say whether the count or the per-call cost is the lever.
2. Candidate hoists, each to be stated as per-op cost x op count: precomputed Bezier spans per patch (no knot search and no basis recursion per evaluation); caching the span and basis for repeated evaluations at nearby parameters inside Newton; a word-packed or sparse elimination for the homology rank mod 2.
3. Parallel R2/R3 (STAGEPAR-1) remains worth doing: R2 + R3 are 64% of the cut and all of the slow rows.

## Limits

Cut and `blister_skin` profiles are under 2,000 samples. One quiet run for `ladder/07`. The sampler suspends threads, which slows the run but not the attribution. No OCC comparison.
