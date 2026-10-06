//! LP-E4NET-READ-1 required suite -- the refused-pair-net attribution read.
//!
//! TOPO-E4-FLOATARM's `build_pair_net` returns a typed `PairNetRefusal`, but
//! every production call site discards it with `.ok()`. This suite pins the
//! landed instrumentation: the typed reason already fires on a constructed
//! pair (`non_bicubic_pair` on an out-of-scope degree, `pole_in_domain` on a
//! non-positive weight); every refusal is named on the LOOK_TRACE `e4net_diag`
//! line and folded into a process-wide histogram rendered by
//! `emit_end_of_run_summaries`; with the trace off the recording is a strict
//! no-op; and both the census and the end-of-run rendering are deterministic.
//!
//! INSTRUMENTATION ONLY: the net construction's behavior (the same pairs
//! refused, the same `Option`) is unchanged.
//!
//! `bd_bridge` is a private module of `truck123d`, so the suite compiles the
//! module tree with `#[path]` (the LP-MIRROR-HYG-1 / LP-ENV-1 precedent).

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
    PairNetRefusal, Patch, build_pair_net, pair_net_from_raw, patch_from_nets,
};
use bd_bridge::{
    capture_end_of_run_summaries, e4net_census, record_e4net_refusal, reset_e4net_census,
};

/// A valid unit-weight bicubic patch (the admitted case).
fn unit_bicubic() -> Patch {
    patch_from_nets(4, 4, vec![[0.0f64; 3]; 16], vec![1.0f64; 16], 1.0).expect("unit bicubic")
}

/// A valid unit-weight degree-`(2, 3)` patch (the out-of-scope case).
fn deg_2_3() -> Patch {
    patch_from_nets(3, 4, vec![[0.0f64; 3]; 12], vec![1.0f64; 12], 1.0).expect("degree 2x3")
}

// ---------------------------------------------------------------------------
// (i) Each refusal reason fires on a constructed pair, and the admitted pair
// still builds its net (the behavior is unchanged).
// ---------------------------------------------------------------------------

#[test]
fn each_refusal_reason_fires_on_a_constructed_pair() {
    let non_bicubic = build_pair_net(&deg_2_3(), &unit_bicubic())
        .expect_err("a degree-(2,3) pair must refuse non-bicubic");
    assert_eq!(non_bicubic, PairNetRefusal::NonBicubicPair);
    assert_eq!(non_bicubic.code(), "non_bicubic_pair");

    let data = vec![[0.0f64; 3]; 16];
    let mut bad_weights = vec![1.0f64; 16];
    bad_weights[5] = -0.25;
    let pole = pair_net_from_raw(4, 4, &data, &bad_weights, 4, 4, &data, &vec![1.0f64; 16])
        .expect_err("a non-positive weight must refuse");
    assert_eq!(pole, PairNetRefusal::PoleInDomain);
    assert_eq!(pole.code(), "pole_in_domain");

    // The admitted pair is still admitted (instrumentation only).
    assert!(build_pair_net(&unit_bicubic(), &unit_bicubic()).is_ok());
}

// ---------------------------------------------------------------------------
// (ii)/(iii)/(iv) The histogram mirrors the run-level summary; trace off is a
// strict no-op; the census and its rendering are deterministic. All
// `LOOK_TRACE` mutation lives here so the process-global flag is not raced.
// ---------------------------------------------------------------------------

#[test]
fn refused_net_census_mirrors_run_level_and_is_deterministic() {
    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
    reset_e4net_census();
    record_e4net_refusal(PairNetRefusal::NonBicubicPair, 1, 2, "test_site_a");
    assert_eq!(
        e4net_census().total,
        0,
        "trace-off records nothing (strict no-op)"
    );
    assert!(
        capture_end_of_run_summaries().is_empty(),
        "trace-off emits nothing"
    );

    unsafe {
        std::env::set_var("LOOK_TRACE", "1");
    }
    reset_e4net_census();
    record_e4net_refusal(PairNetRefusal::NonBicubicPair, 7, 9, "test_site_a");
    record_e4net_refusal(PairNetRefusal::NonBicubicPair, 1, 2, "test_site_a");
    record_e4net_refusal(PairNetRefusal::PoleInDomain, 3, 4, "test_site_b");

    let census = e4net_census();
    assert_eq!(census.total, 3);
    assert_eq!(census.reasons.get("non_bicubic_pair"), Some(&2));
    assert_eq!(census.reasons.get("pole_in_domain"), Some(&1));

    let lines = capture_end_of_run_summaries();
    let summary = lines
        .iter()
        .find(|line| line.starts_with("e4net_diag total="))
        .unwrap_or_else(|| panic!("the end-of-run set must render e4net_diag; got {lines:?}"));
    assert!(summary.contains("total=3"), "{summary}");
    assert!(summary.contains("non_bicubic_pair=2"), "{summary}");
    assert!(summary.contains("pole_in_domain=1"), "{summary}");
    assert!(summary.contains("test_site_a=2"), "{summary}");
    assert!(summary.contains("test_site_b=1"), "{summary}");

    // Determinism: an identical refusing run renders the identical lines.
    reset_e4net_census();
    record_e4net_refusal(PairNetRefusal::NonBicubicPair, 7, 9, "test_site_a");
    record_e4net_refusal(PairNetRefusal::NonBicubicPair, 1, 2, "test_site_a");
    record_e4net_refusal(PairNetRefusal::PoleInDomain, 3, 4, "test_site_b");
    let again = capture_end_of_run_summaries();
    assert_eq!(lines, again, "the census rendering is deterministic");

    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
}

// ---------------------------------------------------------------------------
// The end-of-run helper carries the new summary (source pin).
// ---------------------------------------------------------------------------

#[test]
fn e4net_summary_is_part_of_the_end_of_run_set() {
    let bd_source = include_str!("../src/bd_bridge.rs");
    assert!(
        bd_source.contains("emit_e4net_summary();"),
        "the refused-net histogram is part of the end-of-run set"
    );
    assert!(
        bd_source.contains("fn emit_e4net_summary()"),
        "the aggregate emitter is landed"
    );
}
