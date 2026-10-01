//! LP-H7-RENDER-1 (Part A) required suite — the split/fold/E4 route telemetry
//! rendered at the door level.
//!
//! The H7 finding: `SeedCensus` already carried the full split/fold route
//! counters, but `mirror_seed_census` copied only a subset into the door-level
//! `PairProjectionCensus` and the `trace_projection` format string rendered
//! neither route family. This suite pins the repair:
//!
//! * (i) the door census carries the split-route family and the merge is
//!   additive (the depths merge by MAX);
//! * (ii) the door census carries the fold-route family;
//! * (iii) an unarmed census renders zeros;
//! * (iv) `mirror_seed_census` copies the route fields componentwise;
//! * (v) the `trace_projection` line renders every new key (append-only) and the
//!   per-pair `seed_route_diag` line is emitted immediately.
//!
//! `bd_bridge` is a private module of the `truck123d` library and `lib.rs` is
//! outside this packet's `write_allow`, so the suite compiles the crate's
//! module tree directly with `#[path]` (the LP-DIAG-1 precedent).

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

use bd_bridge::membership::{PairProjectionCensus, format_seed_route_diag, merge_pair_census};

/// A door census delta with only the route counters set (the rest zero).
#[allow(clippy::too_many_arguments)]
fn route_delta(
    split_attempts: usize,
    split_certified: usize,
    split_refused: usize,
    split_max_depth: usize,
    split_children: usize,
    fold_attempts: usize,
    fold_certified: usize,
    fold_refused: usize,
    fold_propose: usize,
    fold_converged: usize,
    fold_fallbacks: usize,
) -> PairProjectionCensus {
    PairProjectionCensus {
        split_route_attempts: split_attempts,
        split_route_certified: split_certified,
        split_route_refused: split_refused,
        split_route_max_depth: split_max_depth,
        split_children_seeded: split_children,
        fold_route_attempts: fold_attempts,
        fold_route_certified: fold_certified,
        fold_route_refused: fold_refused,
        fold_propose_attempts: fold_propose,
        fold_propose_converged: fold_converged,
        fold_propose_fallbacks: fold_fallbacks,
        ..PairProjectionCensus::default()
    }
}

// ---------------------------------------------------------------------------
// (i)/(ii)/(iv) The door census carries the route families; the merge is
// additive, the depths by MAX.
// ---------------------------------------------------------------------------

#[test]
fn split_and_fold_route_families_merge_additively() {
    let first = route_delta(1, 1, 0, 1, 2, 3, 1, 2, 4, 1, 1);
    let second = route_delta(2, 0, 2, 3, 4, 1, 1, 0, 2, 2, 0);
    let mut acc = PairProjectionCensus::default();
    merge_pair_census(&mut acc, first);
    merge_pair_census(&mut acc, second);
    assert_eq!(acc.split_route_attempts, 3);
    assert_eq!(acc.split_route_certified, 1);
    assert_eq!(acc.split_route_refused, 2);
    assert_eq!(
        acc.split_route_max_depth, 3,
        "the split depth is a depth, so it aggregates by MAX"
    );
    assert_eq!(acc.split_children_seeded, 6);
    assert_eq!(acc.fold_route_attempts, 4);
    assert_eq!(acc.fold_route_certified, 2);
    assert_eq!(acc.fold_route_refused, 2);
    assert_eq!(acc.fold_propose_attempts, 6);
    assert_eq!(acc.fold_propose_converged, 3);
    assert_eq!(acc.fold_propose_fallbacks, 1);
}

// ---------------------------------------------------------------------------
// (iii) An unarmed census renders zeros.
// ---------------------------------------------------------------------------

#[test]
fn unarmed_census_has_zero_route_counters() {
    let census = PairProjectionCensus::default();
    assert_eq!(census.split_route_attempts, 0);
    assert_eq!(census.split_route_certified, 0);
    assert_eq!(census.split_route_refused, 0);
    assert_eq!(census.split_route_max_depth, 0);
    assert_eq!(census.split_children_seeded, 0);
    assert_eq!(census.fold_route_attempts, 0);
    assert_eq!(census.fold_route_certified, 0);
    assert_eq!(census.fold_route_refused, 0);
    assert_eq!(census.fold_propose_attempts, 0);
    assert_eq!(census.fold_propose_converged, 0);
    assert_eq!(census.fold_propose_fallbacks, 0);
    assert_eq!(census.trace_seed_attempts, 0);
    assert_eq!(census.trace_seed_certified, 0);
    assert_eq!(census.trace_exit_seeds, 0);
    assert_eq!(census.trace_exit_unresolved, 0);
    assert_eq!(
        format_seed_route_diag(7, 0, 0, 0, 0),
        "seed_route_diag candidate=7 split_attempts=0 split_certified=0 fold_attempts=0 fold_proposals=0"
    );
}

// ---------------------------------------------------------------------------
// (v) The immediacy renderer and the trace keys.
// ---------------------------------------------------------------------------

#[test]
fn seed_route_diag_renders_the_pair_delta() {
    assert_eq!(
        format_seed_route_diag(12, 3, 2, 5, 4),
        "seed_route_diag candidate=12 split_attempts=3 split_certified=2 fold_attempts=5 fold_proposals=4"
    );
}

#[test]
fn trace_projection_renders_every_route_key() {
    let source = include_str!("../src/bd_bridge.rs");
    let line = source
        .lines()
        .find(|line| line.contains("trace_projection candidate_pairs="))
        .expect("the trace_projection format string must be present");
    for field in [
        "split_route_attempts={}",
        "split_route_certified={}",
        "split_route_refused={}",
        "split_route_max_depth={}",
        "split_children_seeded={}",
        "fold_route_attempts={}",
        "fold_route_certified={}",
        "fold_route_refused={}",
        "fold_propose_attempts={}",
        "fold_propose_converged={}",
        "fold_propose_fallbacks={}",
        "trace_seed_attempts={}",
        "trace_seed_certified={}",
        "trace_exit_seeds={}",
        "trace_exit_unresolved={}",
    ] {
        assert!(
            line.contains(field),
            "trace_projection must carry `{field}`"
        );
    }
    // The immediate per-pair route line and the mirror are wired.
    assert!(source.contains("format_seed_route_diag("));
    assert!(source.contains("target.split_route_attempts += source.split_route_attempts"));
    assert!(source.contains("target.split_route_max_depth = target"));
    assert!(source.contains("target.fold_route_attempts += source.fold_route_attempts"));
    assert!(
        source
            .contains("target.fold_propose_fallbacks += source.fold_propose_stagnation_fallbacks")
    );
}

#[test]
fn route_merge_is_deterministic_across_replacements() {
    let delta = route_delta(1, 1, 0, 2, 2, 2, 1, 1, 3, 2, 1);
    let mut left = PairProjectionCensus::default();
    merge_pair_census(&mut left, delta.clone());
    let mut right = PairProjectionCensus::default();
    merge_pair_census(&mut right, delta);
    assert_eq!(left, right);
    assert_eq!(left.split_route_attempts, 1);
    assert_eq!(left.fold_propose_fallbacks, 1);
}
