//! LP-E5-PAIR-CENSUS-PAR required suite — the census pair loop goes wide.
//!
//! The packet parallelizes the single census seam (the candidate loop inside
//! `pair_projection_census`) with rayon and a byte-exact trace contract. This
//! suite pins the contract the extraction must preserve:
//!
//! * (a) a multi-pair fixture (>= 8 candidate pairs, mixed
//!   certified/refused/disjoint, at least one pair with leaf diagnostics) run
//!   at 1 thread and at N threads produces IDENTICAL census counter values and
//!   byte-identical `LOOK_TRACE` streams modulo wall-clock fields;
//! * (b) `seed_diags` order is candidate order in both;
//! * (c) the two rank fields MIN-accumulate with the `INFINITY` sentinel
//!   preserved when no pair sets them;
//! * (d) single-pair and zero-pair edge fixtures are unchanged.
//!
//! `bd_bridge` is a private module of the `truck123d` library and `lib.rs` is
//! outside this packet's `write_allow`, so the suite compiles the crate's
//! module tree directly with `#[path]` (the LP-DIAG-1 / LP-ADM-2P precedent).
//!
//! Why this drives `run_pair_census` rather than `pair_projection_census`: the
//! production census body carries the `cfg(not(test))` atlas leaf dependency
//! (the same gate every `#[path]` spine harness in this crate respects), so it
//! is not compiled under `cfg(test)`. The parallel driver, the per-pair record
//! type and the field-class merge are deliberately NOT gated — they carry no
//! leaf dependency — so this suite exercises exactly the seam the packet
//! extracted: candidate-order collect, per-field-class merge and ordered trace
//! replay. The production wiring onto the driver is pinned by the source check
//! in `census_uses_the_parallel_driver`.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity
)]

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/mod.rs"]
pub mod atlas_spine;

#[path = "../src/atlas/tangent_tube.rs"]
pub mod atlas_tangent_tube;

mod atlas {
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_spine::{contract, refusal};
}

#[path = "../src/bd_bridge.rs"]
mod bd_bridge;
#[path = "../src/exceptions.rs"]
mod exceptions;
#[path = "../src/facade.rs"]
mod facade;
#[path = "../src/gil.rs"]
mod gil;
#[path = "../src/glb_emit.rs"]
mod glb_emit;
#[path = "../src/marshal.rs"]
mod marshal;
#[path = "../src/python.rs"]
mod python;

pub use exceptions::{Refused, TruckError, Unresolved};
pub use marshal::ExceptionClass;

use std::time::{Duration, Instant};

use bd_bridge::membership::{
    LeafDiag, PairCensusWork, PairProjectionCensus, STAGE_ORDER, SeedDiag, StageTiming,
    TimedSeedDiag, format_leaf_diag, format_seed_diag_with_elapsed, format_stage_timing,
    run_pair_census,
};

// ---------------------------------------------------------------------------
// Wall-clock normalization: the acceptance gate compares the trace stream
// "modulo the wall-clock elapsed_us/*_micros fields only".
// ---------------------------------------------------------------------------

/// Replaces the wall-clock value of `begin_us` / `end_us` / `elapsed_us` with a
/// fixed marker, leaving every other token byte-for-byte.
fn normalize_trace(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .map(|line| {
            line.split(' ')
                .map(|token| {
                    for key in ["begin_us=", "end_us=", "elapsed_us="] {
                        if token.starts_with(key) {
                            return format!("{key}<wall>");
                        }
                    }
                    token.to_string()
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

fn micros(started: Instant) -> u64 {
    started.elapsed().as_micros() as u64
}

/// The counter-value projection: every wall-clock field is zeroed so the merge
/// contract is compared "modulo wall-clock fields only".
fn stable_census(census: &PairProjectionCensus) -> PairProjectionCensus {
    let mut stable = census.clone();
    stable.tube_micros = 0;
    stable.seed_micros = 0;
    stable.projection_micros = 0;
    stable.stitch_micros = 0;
    stable.seed_elapsed_us_certified_total = 0;
    stable.seed_elapsed_us_refused_total = 0;
    for diag in &mut stable.seed_diags {
        diag.elapsed_us = 0;
    }
    stable
}

fn stage(trace: &mut Vec<String>, name: &'static str, begin_us: u64, end_us: u64) {
    trace.push(format_stage_timing(&StageTiming {
        name,
        begin_us,
        end_us,
    }));
}

/// The fixture class of one synthetic candidate pair. The census body's three
/// terminal arms: a certified pair (leaf diagnostics), a seed-refused pair
/// (leaf diagnostics), and a non-transversal disjoint pair (no diagnostics).
#[derive(Clone, Copy, PartialEq, Eq)]
enum PairClass {
    Certified,
    Refused,
    Disjoint,
}

impl PairClass {
    fn code(self) -> &'static str {
        match self {
            PairClass::Certified => "certified",
            PairClass::Refused => "pair_rank_floor_failed",
            PairClass::Disjoint => "disjoint",
        }
    }
}

/// One synthetic per-pair body record. The counter values are index-derived so
/// they are deterministic; the trace timestamps come from the live clock so the
/// suite proves the normalization is real.
fn synthetic_pair(index: usize, class: PairClass, started: Instant) -> PairCensusWork {
    let mut census = PairProjectionCensus {
        rank_floor_minimum: f64::INFINITY,
        r_selected_over_r_minus: f64::INFINITY,
        ..PairProjectionCensus::default()
    };
    let mut trace: Vec<String> = Vec::new();
    let ssi_end = micros(started);
    stage(&mut trace, "stage_ssi_end", 0, ssi_end);
    match class {
        PairClass::Certified => {
            let seed_end = micros(started);
            stage(&mut trace, "stage_seed_begin", ssi_end, ssi_end);
            stage(&mut trace, "stage_seed_end", ssi_end, seed_end);
            let timed = TimedSeedDiag {
                diag: SeedDiag {
                    candidate: index,
                    code: class.code(),
                    directions: 1 + index,
                    proposals: 2,
                    accepts: 1,
                },
                elapsed_us: seed_end.saturating_sub(ssi_end),
            };
            trace.push(format_seed_diag_with_elapsed(&timed));
            trace.push(format_leaf_diag(&LeafDiag {
                candidate: index,
                code: class.code(),
                leaves: 2,
                certified: 1,
                excluded_certified: 1,
                refused: 0,
                elapsed_us: seed_end.saturating_sub(ssi_end),
            }));
            census.seed_diags.push(timed);

            census.transversal = 1;
            census.seeds_certified = 1;
            census.boundary_seeds = 2;
            census.critical_seeds = 1;
            census.cells_loop_free_pruned = 3;
            census.rank_floor_minimum = 0.25 + index as f64 * 0.01;
            census.r_selected_over_r_minus = 1.5 + index as f64 * 0.01;
            census.slabs_certified = 4;
            census.slab_rejected_contraction = 1;
            census.projected_traces = 1;
            census.fragments = 2;
            census.stitched_components = 1;
            census.tube_micros = 10 + index as u64;
            census.seed_micros = 20 + index as u64;
            census.projection_micros = 30 + index as u64;
            census.stitch_micros = 40 + index as u64;
            census.seed_certified_pairs = 1;
            census.seed_elapsed_us_certified_total = 5 + index as u64;
            census.seed_leaf_boxes = 2;
            census.seed_leaf_excluded = 1;
            census.seed_leaf_excluded_certified = 1;
            census.seed_prune_consults = 1;

            let tube_end = micros(started);
            stage(&mut trace, "stage_tube_begin", seed_end, seed_end);
            stage(&mut trace, "stage_tube_end", seed_end, tube_end);
            let projection_end = micros(started);
            stage(&mut trace, "stage_projection_begin", tube_end, tube_end);
            stage(&mut trace, "stage_projection_end", tube_end, projection_end);
            let stitch_end = micros(started);
            stage(
                &mut trace,
                "stage_stitch_begin",
                projection_end,
                projection_end,
            );
            stage(&mut trace, "stage_stitch_end", projection_end, stitch_end);
        }
        PairClass::Refused => {
            let seed_end = micros(started);
            stage(&mut trace, "stage_seed_begin", ssi_end, ssi_end);
            stage(&mut trace, "stage_seed_end", ssi_end, seed_end);
            let timed = TimedSeedDiag {
                diag: SeedDiag {
                    candidate: index,
                    code: class.code(),
                    directions: 3 + index,
                    proposals: 1,
                    accepts: 0,
                },
                elapsed_us: seed_end.saturating_sub(ssi_end),
            };
            trace.push(format_seed_diag_with_elapsed(&timed));
            trace.push(format_leaf_diag(&LeafDiag {
                candidate: index,
                code: class.code(),
                leaves: 1,
                certified: 0,
                excluded_certified: 0,
                refused: 1,
                elapsed_us: seed_end.saturating_sub(ssi_end),
            }));
            census.seed_diags.push(timed);

            census.transversal = 1;
            census.seed_refused = 1;
            census.seed_refused_pairs = 1;
            *census.seed_codes.entry(class.code()).or_insert(0) += 1;
            census.cells_loop_free_pruned = 1;
            census.seed_elapsed_us_refused_total = 7 + index as u64;
            census.seed_leaf_boxes = 1;
            census.seed_leaf_refused = 1;
            census.tangency_ambiguous = 1;
            census.tangency_conditioning_cells = 2;

            let tube_end = micros(started);
            stage(&mut trace, "stage_tube_begin", seed_end, seed_end);
            stage(&mut trace, "stage_tube_end", seed_end, tube_end);
            stage(&mut trace, "stage_projection_begin", tube_end, tube_end);
            stage(&mut trace, "stage_projection_end", tube_end, tube_end);
            let stitch_end = micros(started);
            stage(&mut trace, "stage_stitch_begin", tube_end, tube_end);
            stage(&mut trace, "stage_stitch_end", tube_end, stitch_end);
        }
        PairClass::Disjoint => {
            // The later stages do not run: the canonical begin/end pair is
            // emitted with elapsed 0 so the stage sequence stays complete.
            for name in STAGE_ORDER.iter().skip(1) {
                stage(&mut trace, name, ssi_end, ssi_end);
            }
        }
    }
    PairCensusWork { census, trace }
}

/// The fixture class of pair `index`, cycled so the mixed fixture hits every
/// terminal arm and carries leaf diagnostics.
fn class_of(index: usize) -> PairClass {
    match index % 3 {
        0 => PairClass::Certified,
        1 => PairClass::Refused,
        _ => PairClass::Disjoint,
    }
}

fn run_fixture(threads: usize, count: usize) -> (PairProjectionCensus, Vec<String>) {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .expect("the rayon pool builds");
    pool.install(|| {
        run_pair_census(count, |index| {
            // Completion order is deliberately inverted relative to candidate
            // order, so an implementation that merged in completion order would
            // fail the order assertions.
            std::thread::sleep(Duration::from_millis(((count - index) % 4) as u64));
            synthetic_pair(index, class_of(index), Instant::now())
        })
    })
}

// ---------------------------------------------------------------------------
// (a)+(b) The mixed multi-pair fixture: identical counters and byte-identical
// normalized trace, seed_diags in candidate order, at 1 and N threads.
// ---------------------------------------------------------------------------

#[test]
fn parallel_census_matches_serial_on_a_mixed_fixture() {
    let count = 12usize;
    let (serial, serial_trace) = run_fixture(1, count);
    let (parallel, parallel_trace) = run_fixture(4, count);

    assert_eq!(
        serial.candidate_pairs, count,
        "the driver records the candidate count"
    );
    assert_eq!(
        stable_census(&serial),
        stable_census(&parallel),
        "the merged census counter values must be thread-count-independent"
    );
    assert_eq!(
        normalize_trace(&serial_trace),
        normalize_trace(&parallel_trace),
        "the LOOK_TRACE stream must be byte-identical modulo wall-clock fields"
    );

    // The fixture is genuinely mixed.
    let certified = (0..count)
        .filter(|&i| class_of(i) == PairClass::Certified)
        .count();
    let refused = (0..count)
        .filter(|&i| class_of(i) == PairClass::Refused)
        .count();
    let disjoint = (0..count)
        .filter(|&i| class_of(i) == PairClass::Disjoint)
        .count();
    assert!(
        certified >= 1 && refused >= 1 && disjoint >= 1,
        "mixed arms"
    );
    assert_eq!(
        serial.transversal,
        certified + refused,
        "only transversal pairs increment `transversal`"
    );
    assert_eq!(serial.seeds_certified, certified);
    assert_eq!(serial.seed_refused, refused);
    assert!(
        serial.seed_leaf_boxes > 0,
        "at least one pair carries leaf diagnostics"
    );
    assert!(
        serial_trace
            .iter()
            .any(|line| line.starts_with("seed_diag ")),
        "leaf diagnostics are present in the trace"
    );

    // (b) seed_diags is candidate order, not completion order.
    let indices: Vec<usize> = serial.seed_diags.iter().map(|d| d.diag.candidate).collect();
    let expected: Vec<usize> = (0..count)
        .filter(|&i| class_of(i) != PairClass::Disjoint)
        .collect();
    assert_eq!(
        indices, expected,
        "seed_diags must be concatenated in candidate order"
    );
    let serial_diags: Vec<SeedDiag> = serial.seed_diags.iter().map(|d| d.diag).collect();
    let parallel_diags: Vec<SeedDiag> = parallel.seed_diags.iter().map(|d| d.diag).collect();
    assert_eq!(
        parallel_diags, serial_diags,
        "the diag sequence is thread-count-independent"
    );

    // The trace's per-pair blocks appear in candidate order too: the first
    // `seed_diag` line for candidate k must precede the first for candidate
    // k+1 (when both exist).
    let mut seen: Vec<usize> = Vec::new();
    for line in &parallel_trace {
        if let Some(rest) = line.strip_prefix("seed_diag candidate=") {
            let candidate: usize = rest
                .split(' ')
                .next()
                .and_then(|v| v.parse().ok())
                .expect("seed_diag carries a candidate index");
            seen.push(candidate);
        }
    }
    let mut sorted = seen.clone();
    sorted.sort_unstable();
    assert_eq!(seen, sorted, "trace diag order is candidate order");
}

// ---------------------------------------------------------------------------
// (c) The two rank fields MIN-accumulate; the sentinel survives when no pair
// sets them.
// ---------------------------------------------------------------------------

#[test]
fn rank_fields_min_accumulate_with_the_sentinel_preserved() {
    // Every pair is disjoint: nothing sets either rank field, so the driver's
    // final sentinel normalization applies.
    let (none, _) = run_pair_census(5, |_index| PairCensusWork {
        census: PairProjectionCensus {
            rank_floor_minimum: f64::INFINITY,
            r_selected_over_r_minus: f64::INFINITY,
            ..PairProjectionCensus::default()
        },
        trace: Vec::new(),
    });
    assert_eq!(none.rank_floor_minimum, 0.0, "untouched rank floor -> 0.0");
    assert_eq!(
        none.r_selected_over_r_minus, 1.0,
        "untouched selection ratio -> 1.0"
    );

    // Two pairs set the ranks; the merged value is the MIN, not a sum.
    let (merged, _) = run_pair_census(2, |index| {
        let (rank, ratio) = if index == 0 { (0.75, 2.5) } else { (0.25, 3.5) };
        PairCensusWork {
            census: PairProjectionCensus {
                rank_floor_minimum: rank,
                r_selected_over_r_minus: ratio,
                ..PairProjectionCensus::default()
            },
            trace: Vec::new(),
        }
    });
    assert_eq!(merged.rank_floor_minimum, 0.25);
    assert_eq!(merged.r_selected_over_r_minus, 2.5);
}

// ---------------------------------------------------------------------------
// (d) Single-pair and zero-pair edges are unchanged.
// ---------------------------------------------------------------------------

#[test]
fn single_pair_and_zero_pair_edges() {
    let (zero, zero_trace) = run_pair_census(0, |_index| unreachable!("no pairs"));
    assert_eq!(zero.candidate_pairs, 0);
    assert_eq!(zero.transversal, 0);
    assert_eq!(zero.rank_floor_minimum, 0.0);
    assert_eq!(zero.r_selected_over_r_minus, 1.0);
    assert!(zero_trace.is_empty());

    let (single, single_trace) = run_pair_census(1, |index| {
        assert_eq!(index, 0);
        synthetic_pair(0, PairClass::Certified, Instant::now())
    });
    assert_eq!(single.candidate_pairs, 1);
    assert_eq!(single.transversal, 1);
    assert_eq!(single.seeds_certified, 1);
    assert_eq!(single.seed_diags.len(), 1);
    assert_eq!(single.seed_diags[0].diag.candidate, 0);
    assert!(
        single_trace
            .iter()
            .any(|line| line.starts_with("seed_leaf_diag candidate=0 ")),
        "the single pair's leaf diagnostics are present"
    );
}

// ---------------------------------------------------------------------------
// (e) The production census is wired onto the parallel driver.
// ---------------------------------------------------------------------------

#[test]
fn census_uses_the_parallel_driver() {
    let source = include_str!("../src/bd_bridge.rs");
    for present in [
        "pub fn run_pair_census",
        "pub fn merge_pair_census",
        // Orchestrator amendment 2026-09-19 (streaming ordered flush): the
        // post-collect `map(body).collect()` fold became a reorder-buffer
        // `for_each` that prints each pair's lines as its in-order
        // predecessor completes; the parallel-driver + candidate-order
        // property is unchanged, the kill-blindness is gone.
        "into_par_iter().for_each(|index|",
        "guard.complete(index, (work.census, work.trace))",
        "acc.seed_diags.extend(delta.seed_diags)",
        "run_pair_census(candidates.len()",
        "pair_projection_census_body",
        "super::look_trace(line)",
    ] {
        assert!(
            source.contains(present),
            "the LP-E5-PAIR-CENSUS-PAR wiring `{present}` must appear in bd_bridge"
        );
    }
    // The rank fields are MIN-accumulated, never summed.
    assert!(
        source.contains("acc.rank_floor_minimum.min(delta.rank_floor_minimum)"),
        "rank_floor_minimum must MIN-accumulate"
    );
    assert!(
        source.contains(".min(delta.r_selected_over_r_minus)"),
        "r_selected_over_r_minus must MIN-accumulate"
    );
}
