//! TOPO-PAR-1 required suite -- the admission funnel goes wide.
//!
//! The packet parallelizes two independent seams on the existing rayon pool:
//!
//! * the per-pair gate bodies (the landed LP-E5-PAIR-CENSUS-PAR driver: an
//!   indexed ordered collect over an owned candidate set, per-pair records
//!   folded in candidate order); and
//! * the per-patch cover batch of the admission funnel (`cover_jobs`: one
//!   independent `cover_boxes_frontier` per kept operand patch, ordered indexed
//!   collect, per-job thread-local stage-census deltas folded by integer
//!   addition).
//!
//! The packet's hard constraints bound what these fixtures may assert:
//!
//! 1. `cover_batch_matches_serial` -- the parallel batch cover equals the
//!    serial reference partition-for-partition on a synthetic patch set (the
//!    output-identity fixture).
//! 2. `cover_batch_counters_are_thread_count_independent` -- the exact stage
//!    counters and the covers are bitwise identical at 1, 4 and N threads.
//! 3. `gate_pair_bodies_match_serial` -- the E5 driver's merged census and
//!    ordered trace are the same at 1 and N threads on a synthetic pair set.
//! 4. `gate_pair_bodies_are_thread_count_independent` -- the same at 1/4/N.
//!
//! The parallelisms are scheduled BEFORE aggregation; no floating-point value
//! is reduced on any thread (the volume sum stays in the serial global
//! scheduler). The thread count is a runtime property of the active rayon
//! pool, never baked into the schedule.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the TOPO-ATLAS-A1 /
//! LP-E5-PAIR-CENSUS-PAR precedent).

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::redundant_closure,
    clippy::approx_constant,
    dead_code,
    unused_imports
)]

#[path = "../src/atlas/mod.rs"]
mod atlas;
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

use bd_bridge::membership::{
    PairCensusWork, PairProjectionCensus, Phase0Census, SeedDiag, TimedSeedDiag,
    cover_batch_parallel, cover_batch_serial, phase0_census, reset_phase0_census,
    reset_work_budget, run_pair_census,
};
use python::binding::VolumeRow;

use std::time::Instant;

// ---------------------------------------------------------------------------
// Fixtures: a small synthetic boundary patch set with genuine contact.
// ---------------------------------------------------------------------------

/// One unit-weight bilinear plane `z == z0` as a `VolumeRow`.
fn plane_row(z0: f64) -> VolumeRow {
    VolumeRow {
        numerator: vec![
            vec![[0.0, 0.0, z0], [0.0, 1.0, z0]],
            vec![[1.0, 0.0, z0], [1.0, 1.0, z0]],
        ],
        weights: vec![vec![1.0, 1.0], vec![1.0, 1.0]],
        orientation: 1.0,
    }
}

/// A bilinear sheet `z = -1 + 2 v` that crosses the `z == 0` plane, so its
/// image genuinely contacts a sub-cell of the unit square.
fn sloped_row() -> VolumeRow {
    VolumeRow {
        numerator: vec![
            vec![[0.0, 0.0, -1.0], [0.0, 1.0, 1.0]],
            vec![[1.0, 0.0, -1.0], [1.0, 1.0, 1.0]],
        ],
        weights: vec![vec![1.0, 1.0], vec![1.0, 1.0]],
        orientation: 1.0,
    }
}

/// The synthetic patch set: three patches, each against the same opposing set,
/// so the batch is a non-trivial multi-job cover with sub-cell contact.
fn patch_set() -> Vec<VolumeRow> {
    vec![plane_row(0.0), sloped_row(), plane_row(5.0)]
}

fn opposing_set() -> Vec<VolumeRow> {
    vec![
        plane_row(0.0),
        sloped_row(),
        plane_row(10.0),
        plane_row(-10.0),
    ]
}

/// The exact (non-wall) stage counters the batch must reproduce across thread
/// counts. The `_ns` timers are deliberately excluded.
fn cover_counters(census: &Phase0Census) -> (u64, u64, u64, u64, u64, u64) {
    (
        census.cover_cells,
        census.cover_leaves,
        census.ranges_separate_calls,
        census.is_clear_calls,
        census.frontier_nodes_visited_calls,
        census.frontier_inherited_exclusions_calls,
    )
}

fn with_pool<R>(threads: usize, f: impl FnOnce() -> R + Send) -> R
where
    R: Send,
{
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .expect("the rayon pool builds");
    pool.install(f)
}

// ---------------------------------------------------------------------------
// (1) Output identity: parallel batch cover == serial reference.
// ---------------------------------------------------------------------------

#[test]
fn cover_batch_matches_serial() {
    let patches = patch_set();
    let others = opposing_set();

    reset_work_budget();
    reset_phase0_census();
    let (serial, serial_census) =
        cover_batch_serial(&patches, &others, 3).expect("serial batch cover");

    reset_work_budget();
    reset_phase0_census();
    let (parallel, parallel_census) = with_pool(4, || {
        cover_batch_parallel(&patches, &others, 3).expect("parallel batch cover")
    });

    // H-3: the partitions are the same value at every job. This is the hard
    // constraint; the schedule is never a predicate.
    assert_eq!(serial, parallel);
    assert!(
        serial.iter().any(|cover| !cover.is_empty()),
        "the synthetic set must produce a non-trivial cover"
    );
    // The exact counters match too (the parallel run's aggregate is the same
    // integer sum over the same per-job covers).
    assert_eq!(
        cover_counters(&serial_census),
        cover_counters(&parallel_census)
    );
}

// ---------------------------------------------------------------------------
// (2) Thread-count determinism: 1 / 4 / N agree bit-for-bit.
// ---------------------------------------------------------------------------

#[test]
fn cover_batch_counters_are_thread_count_independent() {
    let patches = patch_set();
    let others = opposing_set();
    let logical = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let counts = [1usize, 4, logical.max(4)];

    let mut reference: Option<(
        Vec<Vec<bd_bridge::membership::ParamCell>>,
        (u64, u64, u64, u64, u64, u64),
    )> = None;
    for &threads in &counts {
        reset_work_budget();
        reset_phase0_census();
        let (cover, census) = with_pool(threads, || {
            cover_batch_parallel(&patches, &others, 3).expect("parallel batch cover")
        });
        assert!(census.cover_cells > 0, "the batch aggregate is populated");
        match &reference {
            None => reference = Some((cover, cover_counters(&census))),
            Some((reference_cover, reference_counters)) => {
                assert_eq!(
                    *reference_cover, cover,
                    "covers differ at {threads} threads"
                );
                assert_eq!(
                    *reference_counters,
                    cover_counters(&census),
                    "exact counters differ at {threads} threads"
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Pair-set fixtures: a synthetic per-pair census body for the E5 gate driver.
// ---------------------------------------------------------------------------

/// One synthetic per-pair census delta. The class cycles through
/// certified/refused/disjoint so every arm is exercised and the per-pair
/// records carry candidate order.
fn synthetic_pair(index: usize) -> PairCensusWork {
    let mut census = PairProjectionCensus::default();
    if index % 3 != 2 {
        // A transversal pair with a seed diagnostic; the third class is a
        // disjoint pair with no diagnostic.
        census.transversal = 1;
        census.seed_certified_pairs = 1;
        census.seeds_certified = 1;
        census.seed_micros = (index as u64) * 3;
        census.seed_leaf_boxes = index + 1;
        census.seed_diags.push(TimedSeedDiag {
            diag: SeedDiag {
                candidate: index,
                code: "certified",
                directions: index % 4,
                proposals: index,
                accepts: index + 1,
            },
            elapsed_us: (index as u64) * 7,
        });
        *census
            .seed_codes
            .entry("seed_direction_unresolved")
            .or_insert(0) += 1;
    }
    let trace = vec![format!(
        "seed_diag candidate={index} code=certified directions=0 proposals=0 accepts=0 elapsed_us=0"
    )];
    PairCensusWork { census, trace }
}

fn run_gate(threads: usize, count: usize) -> (PairProjectionCensus, Vec<String>) {
    with_pool(threads, || {
        run_pair_census(count, |index| {
            // Completion order is deliberately inverted relative to candidate
            // order, so a completion-order merge would fail the order check.
            std::thread::sleep(std::time::Duration::from_millis(
                ((count - index) % 4) as u64,
            ));
            synthetic_pair(index)
        })
    })
}

/// The non-wall census fields the gate driver must reproduce.
fn gate_counters(census: &PairProjectionCensus) -> (usize, usize, usize, usize, usize) {
    (
        census.transversal,
        census.seeds_certified,
        census.seed_certified_pairs,
        census.seed_leaf_boxes,
        census.seed_diags.len(),
    )
}

// ---------------------------------------------------------------------------
// (3) Gate driver: parallel == serial census and candidate order.
// ---------------------------------------------------------------------------

#[test]
fn gate_pair_bodies_match_serial() {
    let count = 12usize;
    let (serial, serial_trace) = run_gate(1, count);
    let (parallel, parallel_trace) = run_gate(4, count);

    assert_eq!(serial.candidate_pairs, count);
    assert_eq!(gate_counters(&serial), gate_counters(&parallel));
    assert_eq!(
        serial_trace, parallel_trace,
        "the ordered trace replay is candidate order"
    );

    // seed_diags is candidate order, not completion order.
    let indices: Vec<usize> = serial.seed_diags.iter().map(|d| d.diag.candidate).collect();
    let expected: Vec<usize> = (0..count).filter(|&i| i % 3 != 2).collect();
    assert_eq!(indices, expected);
    assert!(
        serial.seed_diags.len() >= 8,
        "at least 8 pairs carry diagnostics"
    );
}

// ---------------------------------------------------------------------------
// (4) Gate driver: 1 / 4 / N agree bit-for-bit.
// ---------------------------------------------------------------------------

#[test]
fn gate_pair_bodies_are_thread_count_independent() {
    let count = 15usize;
    let logical = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let counts = [1usize, 4, logical.max(4)];
    let mut reference: Option<(PairProjectionCensus, Vec<String>)> = None;
    for &threads in &counts {
        let run = run_gate(threads, count);
        match &reference {
            None => reference = Some(run),
            Some((reference_census, reference_trace)) => {
                assert_eq!(
                    gate_counters(reference_census),
                    gate_counters(&run.0),
                    "exact counters differ at {threads} threads"
                );
                assert_eq!(
                    reference_trace, &run.1,
                    "ordered trace differs at {threads} threads"
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// (5) The production admission cover is wired onto the parallel scheduler.
// ---------------------------------------------------------------------------

#[test]
fn admission_cover_uses_the_parallel_scheduler() {
    let source = include_str!("../src/bd_bridge.rs");
    for present in [
        "fn cover_jobs(",
        "jobs.par_iter()",
        "cover_boxes_frontier(job.patch, job.others, &job.candidates, depth)",
        "fn phase0_accumulate(",
        "phase0_absorb(&base_phase0, &delta)",
        "set_work_spent(base_work.saturating_add(charged))",
        "cover_jobs(&jobs, options.cover_depth, granted_work, true)?",
        "std::mem::take(&mut a_candidate_sets[index])",
        "std::mem::take(&mut b_candidate_sets[index])",
    ] {
        assert!(
            source.contains(present),
            "the TOPO-PAR-1 wiring `{present}` must appear in bd_bridge"
        );
    }
}
