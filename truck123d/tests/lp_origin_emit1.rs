//! LP-ORIGIN-EMIT-1 required suite -- the emission-only restriction-origin
//! line on the corpus cover path.
//!
//! The packet is emission only: it adds one `origin_diag` `LOOK_TRACE` line per
//! kept patch at the landed gate-diag emission seam, reading the origin
//! accumulators `Phase0`-adjacent `restriction_from_parent` /
//! `restriction_from_root` already fill. It changes no counter semantics, no
//! call site, and leaves `ranges_separate_ranged` delegating with the hardcoded
//! `from_parent = false`, so every production call is still counted
//! `from_root`.
//!
//! The suite pins:
//!
//! 1. `origin_diag_renders_from_root_only_line` -- the formatter renders the
//!    packet's exact line, `NaN`-free; and a driven cover call reports
//!    `from_parent` delta `0` with `from_root` delta equal to the driven
//!    `ranges_separate` call count.
//! 2. `origin_emission_is_trace_guarded` -- the new line sits inside the
//!    landed `LOOK_TRACE`-gated `diag_before` seam (the diag-guard pattern), so
//!    an unarmed run records and emits nothing extra.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-GATE-DIAG-1
//! precedent).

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
    cover_partition_frontier, format_origin_diag, gate_diag_census, phase0_census,
    reset_gate_diag_census, reset_phase0_census, reset_work_budget,
};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

/// One unit-weight bilinear plane `z == z0` (the LP-GATE-DIAG-1 fixture shape).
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

// ---------------------------------------------------------------------------
// (1) The formatter and the driven origin deltas.
// ---------------------------------------------------------------------------

#[test]
fn origin_diag_renders_from_root_only_line() {
    // The packet's exact rendering, including the trailing rate.
    assert_eq!(
        format_origin_diag(0, 7),
        "origin_diag from_parent=0 from_root=7 from_root_rate=1.000000"
    );
    // `NaN`-free when nothing ran, and a real mix otherwise.
    assert_eq!(
        format_origin_diag(0, 0),
        "origin_diag from_parent=0 from_root=0 from_root_rate=0.000000"
    );
    assert_eq!(
        format_origin_diag(1, 3),
        "origin_diag from_parent=1 from_root=3 from_root_rate=0.750000"
    );

    // A driven production cover call: the q-side restrictions all come from the
    // root net (the hardcoded `false` bit), so the origin delta is root-only and
    // its count is exactly the driven `ranges_separate` call count.
    reset_gate_diag_census();
    reset_work_budget();
    reset_phase0_census();
    let p = plane_row(0.0);
    let far = vec![plane_row(10.0), plane_row(20.0)];
    let before_origin = gate_diag_census();
    let before_calls = phase0_census().ranges_separate_calls;
    let _ = cover_partition_frontier(&p, &far, 3).expect("far cover");
    let after_origin = gate_diag_census();
    let after_calls = phase0_census().ranges_separate_calls;

    let from_parent = after_origin
        .restriction_from_parent
        .saturating_sub(before_origin.restriction_from_parent);
    let from_root = after_origin
        .restriction_from_root
        .saturating_sub(before_origin.restriction_from_root);
    let driven = after_calls.saturating_sub(before_calls);

    assert_eq!(
        from_parent, 0,
        "the production path never counts from_parent"
    );
    assert!(
        driven >= 1,
        "the fixture must drive at least one restriction"
    );
    assert_eq!(
        from_root, driven,
        "from_root equals the driven ranges_separate call count"
    );

    let line = format_origin_diag(from_parent, from_root);
    assert_eq!(
        line,
        format!("origin_diag from_parent=0 from_root={driven} from_root_rate=1.000000")
    );
}

// ---------------------------------------------------------------------------
// (2) The emission is on the landed LOOK_TRACE gate: an unarmed run emits
//     nothing.
// ---------------------------------------------------------------------------

#[test]
fn origin_emission_is_trace_guarded() {
    let source = include_str!("../src/bd_bridge.rs");

    // The line is emitted at the `filter_diag` seam, immediately after it.
    assert!(source.contains("super::look_trace(&format_filter_diag("));
    assert!(source.contains("super::look_trace(&format_origin_diag(origin_parent, origin_root));"));
    assert!(source.contains("let origin_parent = diag"));

    // The emission seam is reached only with the trace armed (`trace_on`), and
    // the trace helper itself is LOOK_TRACE-gated, so the unarmed run emits
    // nothing.
    assert!(source.contains("let trace_on = std::env::var_os(\"LOOK_TRACE\").is_some();"));
    assert!(source.contains("let diag_before = if trace_on {"));
    assert!(source.contains("if let Some((before, cap_before)) = diag_before {"));
    assert!(source.contains("if std::env::var_os(\"LOOK_TRACE\").is_some() {"));

    // The origin bit is untouched: the landed delegation still passes `false`.
    assert!(source.contains("ranges_separate_ranged_origin(alo, ahi, b, bc, false)"));
}
