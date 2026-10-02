//! LP-PAR-ENV-1 Part A required suite -- the funnel's data-parallel width cap.
//!
//! The packet bounds the candidate-pair funnel's parallel width to
//! `min(available_parallelism, LOOK_FUNNEL_THREADS)` (default =
//! available_parallelism, i.e. behavior-preserving when the env is unset) and
//! instruments the funnel end with the `funnel_par_diag` line. The pass bar is
//! thread-count independence: every landed counter and the ordered trace must
//! be identical across cap settings, because the cap is a scheduling resource
//! bound, never a certificate predicate.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-TOPO-PAR-1
//! precedent).
//!
//! Env mutation is process-global, so every test that sets
//! `LOOK_FUNNEL_THREADS` is consolidated into one function; the other tests do
//! not depend on the env.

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
    PairCensusWork, PairProjectionCensus, SeedDiag, TimedSeedDiag, format_funnel_par_diag,
    funnel_thread_cap, run_pair_census,
};

/// One synthetic per-pair census delta with an ordered diagnostic, so both the
/// counters and the candidate-order trace are exercised.
fn synthetic_pair(index: usize) -> PairCensusWork {
    let mut census = PairProjectionCensus::default();
    census.transversal = 1;
    census.seeds_certified = 1;
    census.seed_certified_pairs = 1;
    census.seed_leaf_boxes = index + 1;
    census.seed_micros = (index as u64) * 3;
    census.pair_wall_us = (index as u64) * 11;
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
    let trace = vec![format!(
        "seed_diag candidate={index} code=certified directions=0 proposals=0 accepts=0 elapsed_us=0"
    )];
    PairCensusWork { census, trace }
}

/// The non-wall, thread-count-independent signature of one funnel run.
fn signature(census: &PairProjectionCensus, trace: &[String]) -> Vec<String> {
    vec![
        census.candidate_pairs.to_string(),
        census.transversal.to_string(),
        census.seeds_certified.to_string(),
        census.seed_certified_pairs.to_string(),
        census.seed_leaf_boxes.to_string(),
        census.pair_wall_us.to_string(),
        census
            .seed_diags
            .iter()
            .map(|diag| diag.diag.candidate.to_string())
            .collect::<Vec<_>>()
            .join("-"),
        trace.join("|"),
    ]
}

fn run_gate(count: usize) -> (PairProjectionCensus, Vec<String>) {
    run_pair_census(count, |index| {
        // Invert completion order relative to candidate order so a
        // completion-order fold would fail the ordered-trace check.
        std::thread::sleep(std::time::Duration::from_millis(
            ((count - index) % 4) as u64,
        ));
        synthetic_pair(index)
    })
}

// ---------------------------------------------------------------------------
// (ii) The funnel_par_diag line renders and effective_parallelism is computed.
// ---------------------------------------------------------------------------

#[test]
fn funnel_par_diag_renders_and_computes_effective_parallelism() {
    let line = format_funnel_par_diag(4, 1000, 250);
    assert!(line.starts_with("funnel_par_diag "), "got {line}");
    assert!(line.contains("threads_used=4"), "got {line}");
    assert!(line.contains("pair_wall_sum_us=1000"), "got {line}");
    assert!(line.contains("funnel_wall_us=250"), "got {line}");
    assert!(line.contains("effective_parallelism=4"), "got {line}");
    // A zero wall never divides.
    let zero = format_funnel_par_diag(2, 10, 0);
    assert!(zero.contains("effective_parallelism=0"), "got {zero}");
}

// ---------------------------------------------------------------------------
// (i)/(iii)/(iv)/(v) The cap is honored and the counters stay
// thread-count-independent across LOOK_FUNNEL_THREADS=1,2,default.
// ---------------------------------------------------------------------------

#[test]
fn funnel_cap_keeps_counters_thread_count_independent() {
    let count = 12usize;

    unsafe {
        std::env::set_var("LOOK_FUNNEL_THREADS", "1");
    }
    assert_eq!(funnel_thread_cap(), 1, "the cap honors an explicit 1");
    let (census_one, trace_one) = run_gate(count);

    unsafe {
        std::env::set_var("LOOK_FUNNEL_THREADS", "2");
    }
    let cap_two = funnel_thread_cap();
    assert!(cap_two <= 2 && cap_two >= 1, "cap two is honored");
    let (census_two, trace_two) = run_gate(count);

    unsafe {
        std::env::remove_var("LOOK_FUNNEL_THREADS");
    }
    let cap_default = funnel_thread_cap();
    assert!(cap_default >= cap_two, "the default is at least the cap");
    let (census_default, trace_default) = run_gate(count);

    // (i)/(v): every counter and the ordered trace are cap-independent.
    assert_eq!(
        signature(&census_one, &trace_one),
        signature(&census_two, &trace_two),
        "counters/trace differ between the 1 and 2 thread caps"
    );
    assert_eq!(
        signature(&census_one, &trace_one),
        signature(&census_default, &trace_default),
        "counters/trace differ between the capped and default widths"
    );
    // (iv): the unset path is behavior-preserving (equal counters/trace to the
    // capped runs), so no verdict can move.
    assert_eq!(census_default.candidate_pairs, count);
}

// ---------------------------------------------------------------------------
// The production funnel is wired onto the scoped cap and the diag renderer.
// ---------------------------------------------------------------------------

#[test]
fn funnel_cap_is_wired_into_the_production_parallel_section() {
    let source = include_str!("../src/bd_bridge.rs");
    for present in [
        "LOOK_FUNNEL_THREADS",
        "pub fn funnel_thread_cap(",
        "fn with_funnel_pool<",
        "with_funnel_pool(|| {",
        "funnel_par_diag threads_used={threads_used} pair_wall_sum_us={pair_wall_sum_us} funnel_wall_us={funnel_wall_us} effective_parallelism={effective_parallelism}",
        "emit_funnel_par_diag(funnel_thread_cap(), census.pair_wall_us, funnel_wall_us)",
    ] {
        assert!(
            source.contains(present),
            "the LP-PAR-ENV-1 wiring `{present}` must appear in bd_bridge"
        );
    }
}
