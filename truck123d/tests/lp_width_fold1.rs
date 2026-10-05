//! LP-WIDTH-FOLD-1 required suite -- the enclosure-width census is folded
//! through the per-worker delta mechanism.
//!
//! The LP-PERF-INSTR-1 width instrument records on the rayon per-pair bodies but
//! reset and emitted on the coordinator thread, so the run-level read was always
//! `0`. This suite pins the fix: a snapshot/delta pair around each per-pair body
//! and a run-level folded accumulator the emit renders (the landed Phase 0
//! pattern).
//!
//! Coverage (PACKET.md done-when 2):
//! * (i) `direct_recording_populates_the_raw_census` -- the production evaluator
//!   records widths and the raw thread-local reads them.
//! * (ii) `snapshot_delta_fold_accumulates_once_each` -- two bursts on one
//!   thread with an intermediate snapshot fold exactly once each (the
//!   reused-worker double-count guard).
//! * (iii) `min_max_fold_across_two_workers_matches_true_extremes`.
//! * (iv) `folded_census_renders_via_the_emit` -- the folded census is rendered
//!   by the diag line and the emit reads the folded accumulator.
//! * (v) `fold_is_bit_identical_across_runs`.
//! * (vi) `trace_off_is_a_no_op`.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-PERF-INSTR-1 /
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
    Iv, LOCAL_EVAL_WIDTH_BUCKETS, LocalEvalWidthCensus, Patch, accumulate_local_eval_width_fold,
    emit_local_eval_width_summary, format_local_eval_width_diag, local_eval_width_accumulate,
    local_eval_width_census, local_eval_width_delta, local_eval_width_fold, patch_from_nets,
    reset_local_eval_width_census, reset_local_eval_width_fold, restricted_patch_range,
};

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

/// `P(u,v) = (u, v, 0.5 - (u-0.5)^2 - (v-0.5)^2)`: a curved unit-weight patch
/// whose restricted enclosure widths are strictly positive.
fn bump_patch() -> Patch {
    let a = [0.25_f64, -0.25, 0.25];
    let mut data = vec![[0.0_f64; 3]; 9];
    for i in 0..3 {
        for j in 0..3 {
            data[i * 3 + j] = [i as f64 / 2.0, j as f64 / 2.0, 0.5 - a[i] - a[j]];
        }
    }
    patch_from_nets(3, 3, data, vec![1.0; 9], 1.0).expect("an admitted bump patch")
}

fn box_iv(lo: f64, hi: f64) -> Iv {
    Iv { lo, hi }
}

fn empty() -> LocalEvalWidthCensus {
    LocalEvalWidthCensus::default()
}

// ---------------------------------------------------------------------------
// (i) Direct recording through the production evaluator.
// ---------------------------------------------------------------------------

#[test]
fn direct_recording_populates_the_raw_census() {
    let patch = bump_patch();
    reset_local_eval_width_census();
    let _ = restricted_patch_range(&patch, box_iv(0.3, 0.7), box_iv(0.2, 0.8));
    let census = local_eval_width_census();

    assert!(census.samples > 0, "the evaluator must record widths");
    assert_eq!(
        census.buckets.iter().sum::<u64>(),
        census.samples,
        "every recorded width lands in exactly one bucket: {census:?}"
    );
    assert!(census.min.is_finite() && census.min >= 0.0);
    assert!(census.max >= census.min);
}

// ---------------------------------------------------------------------------
// (ii) Snapshot/delta/fold: two bursts, each counted exactly once.
// ---------------------------------------------------------------------------

#[test]
fn snapshot_delta_fold_accumulates_once_each() {
    let patch = bump_patch();
    reset_local_eval_width_census();

    let before = local_eval_width_census();
    let _ = restricted_patch_range(&patch, box_iv(0.1, 0.4), box_iv(0.1, 0.4));
    let mid = local_eval_width_census();
    let first = local_eval_width_delta(&mid, &before);

    let _ = restricted_patch_range(&patch, box_iv(0.55, 0.95), box_iv(0.05, 0.5));
    let after = local_eval_width_census();
    let second = local_eval_width_delta(&after, &mid);

    let mut folded = empty();
    local_eval_width_accumulate(&mut folded, &first);
    local_eval_width_accumulate(&mut folded, &second);

    assert_eq!(
        first.samples + second.samples,
        after.samples,
        "the two deltas must partition the run's samples exactly once"
    );
    assert_eq!(folded.samples, after.samples, "no double count");
    assert_eq!(folded.buckets, after.buckets);
    assert_eq!(folded.min, after.min, "the folded min is the true min");
    assert_eq!(folded.max, after.max, "the folded max is the true max");
}

// ---------------------------------------------------------------------------
// (iii) Min/max fold across two workers' deltas.
// ---------------------------------------------------------------------------

#[test]
fn min_max_fold_across_two_workers_matches_true_extremes() {
    let patch = bump_patch();

    // Two independent "workers" (threads) each with their own thread-local raw
    // census: a reused-worker delta must recover each worker's true extremes.
    let (left, right) = std::thread::scope(|scope| {
        let wide = scope.spawn(|| {
            reset_local_eval_width_census();
            let _ = restricted_patch_range(&patch, box_iv(0.0, 1.0), box_iv(0.0, 1.0));
            local_eval_width_census()
        });
        let narrow = scope.spawn(|| {
            reset_local_eval_width_census();
            let _ = restricted_patch_range(&patch, box_iv(0.48, 0.52), box_iv(0.48, 0.52));
            local_eval_width_census()
        });
        (wide.join().expect("worker"), narrow.join().expect("worker"))
    });

    let left_delta = local_eval_width_delta(&left, &empty());
    let right_delta = local_eval_width_delta(&right, &empty());
    let mut folded = empty();
    local_eval_width_accumulate(&mut folded, &left_delta);
    local_eval_width_accumulate(&mut folded, &right_delta);

    assert!(left.samples > 0 && right.samples > 0);
    assert_eq!(folded.samples, left.samples + right.samples);
    assert_eq!(
        folded.min,
        left.min.min(right.min),
        "min is the true extreme"
    );
    assert_eq!(
        folded.max,
        left.max.max(right.max),
        "max is the true extreme"
    );
}

// ---------------------------------------------------------------------------
// (iv) The folded census renders via the emit.
// ---------------------------------------------------------------------------

#[test]
fn folded_census_renders_via_the_emit() {
    let patch = bump_patch();
    reset_local_eval_width_census();
    reset_local_eval_width_fold();

    let before = local_eval_width_census();
    let _ = restricted_patch_range(&patch, box_iv(0.2, 0.8), box_iv(0.2, 0.8));
    let after = local_eval_width_census();
    accumulate_local_eval_width_fold(&local_eval_width_delta(&after, &before));

    let folded = local_eval_width_fold();
    assert!(folded.samples > 0, "the fold received the body's widths");
    assert_eq!(folded.samples, after.samples);

    let line = format_local_eval_width_diag(&folded);
    assert!(line.starts_with("local_eval_width_diag"));
    assert!(line.contains("local_eval_width_samples="));
    assert!(
        !line.contains("local_eval_width_samples=0 "),
        "the folded sample count must be non-zero: {line}"
    );

    // The emit renders the folded accumulator, not the bare thread-local.
    let source = include_str!("../src/bd_bridge.rs");
    let emit_body = source
        .split("pub fn emit_local_eval_width_summary()")
        .nth(1)
        .and_then(|rest| rest.split("\n    pub fn ").next())
        .expect("the width emit exists");
    assert!(
        emit_body.contains("local_eval_width_fold()"),
        "emit_local_eval_width_summary must render the folded census"
    );

    reset_local_eval_width_fold();
    assert_eq!(local_eval_width_fold().samples, 0, "the fold resets");
}

// ---------------------------------------------------------------------------
// (v) Determinism of the folded census across repeated runs.
// ---------------------------------------------------------------------------

#[test]
fn fold_is_bit_identical_across_runs() {
    let patch = bump_patch();
    let run = || {
        reset_local_eval_width_census();
        reset_local_eval_width_fold();
        let before = local_eval_width_census();
        let _ = restricted_patch_range(&patch, box_iv(0.15, 0.65), box_iv(0.25, 0.75));
        let mid = local_eval_width_census();
        accumulate_local_eval_width_fold(&local_eval_width_delta(&mid, &before));
        let _ = restricted_patch_range(&patch, box_iv(0.5, 0.9), box_iv(0.1, 0.6));
        let after = local_eval_width_census();
        accumulate_local_eval_width_fold(&local_eval_width_delta(&after, &mid));
        local_eval_width_fold()
    };
    let first = run();
    let second = run();
    assert_eq!(first, second, "the folded census must be bit-identical");
    assert_eq!(first.buckets.len(), LOCAL_EVAL_WIDTH_BUCKETS);
    assert!(first.samples > 0);
}

// ---------------------------------------------------------------------------
// (vi) Trace-off is a strict no-op.
// ---------------------------------------------------------------------------

#[test]
fn trace_off_is_a_no_op() {
    // The emit is a no-op with LOOK_TRACE unset; calling it must never panic.
    emit_local_eval_width_summary();

    let source = include_str!("../src/bd_bridge.rs");
    let emit_body = source
        .split("pub fn emit_local_eval_width_summary()")
        .nth(1)
        .expect("the width emit exists");
    assert!(
        emit_body.contains("std::env::var_os(\"LOOK_TRACE\").is_none()"),
        "the emit must stay LOOK_TRACE-gated"
    );
}
