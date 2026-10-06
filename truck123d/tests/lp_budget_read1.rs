//! LP-BUDGET-READ-1 required suite -- the solver-budget terminal-state
//! attribution (`solver_budget_diag`) on the global residual scheduler.
//!
//! The packet is a survey: instrument the terminal state of
//! `integrate_patches_global` (and the sibling budget refusal paths) so an
//! instrumented run can attribute which cells burn the refinement budget, how
//! far the final bracket is from the target, and whether the allowance is
//! honestly sized. The diag is additive and `LOOK_TRACE`-gated: with the trace
//! off no line is built and no scheduler decision, budget or verdict changes.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the crate's module tree directly with `#[path]` (the
//! LP-FLUX-CAND-1 / LP-RATFLUX-DIAG-1 precedent).
//!
//! Coverage (PACKET.md done-when 2):
//! * (i) `constructed_exhaustion_renders_a_complete_diag` -- a forced
//!   exhaustion (spent allowance) and a forced drain both render the diag with
//!   every field populated and the correct reason.
//! * (ii) `three_refusal_kinds_render_their_tags` -- each of the three
//!   `deviation_uncertified` kinds renders its kind tag (and the landed stage
//!   mapping agrees).
//! * (iii) `trace_off_is_a_strict_noop` -- with `LOOK_TRACE` unset the run
//!   emits no diag and the refusal/spend are byte-identical.
//! * (iv) `scheduler_diag_is_deterministic` -- repeated instrumented runs
//!   produce the identical diag line.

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

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/mod.rs"]
pub mod atlas_spine;

#[path = "../src/atlas/tangent_tube.rs"]
pub mod atlas_tangent_tube;

#[path = "../src/atlas/flux_poly.rs"]
pub mod flux_poly;

#[path = "../src/atlas/flux_rational.rs"]
pub mod flux_rational;

mod atlas {
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_spine::{contract, refusal};
    pub use crate::atlas_tangent_tube::characteristic;
    pub use crate::{flux_poly, flux_rational};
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

use bd_bridge::membership::{
    BooleanVolumeOptions, BooleanVolumeRefusal, Patch, certify_boolean_volume, patch_from_nets,
};
use bd_bridge::{
    SolverBudgetCell, SolverBudgetDiag, SolverBudgetTask, boolean_volume_refusal_stage,
    format_solver_budget_diag, with_trace_capture,
};
use python::binding::VolumeRow;

/// The `LOOK_TRACE` environment is process-global; serialize the tests that
/// mutate it so the capture assertions are not racy.
static TRACE_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

// ---------------------------------------------------------------------------
// Fixtures (the crossing-box pair that genuinely runs contact refinement).
// ---------------------------------------------------------------------------

/// One planar quad as a bicubic tensor-Bernstein patch (the exact tensor degree
/// elevation of the bilinear corner map), weights one.
fn quad_patch(c00: [f64; 3], c10: [f64; 3], c11: [f64; 3], c01: [f64; 3]) -> VolumeRow {
    let e0 = [1.0, 2.0 / 3.0, 1.0 / 3.0, 0.0];
    let e1 = [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0];
    let corners = [[c00, c01], [c10, c11]];
    let mut numerator = vec![vec![[0.0f64; 3]; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            let mut acc = [0.0f64; 3];
            for (a, pair) in corners.iter().enumerate() {
                for (b, corner) in pair.iter().enumerate() {
                    let wa = if a == 0 { e0[i] } else { e1[i] };
                    let wb = if b == 0 { e0[j] } else { e1[j] };
                    let coeff = wa * wb;
                    for (slot, value) in acc.iter_mut().zip(corner.iter()) {
                        *slot += coeff * value;
                    }
                }
            }
            numerator[i][j] = acc;
        }
    }
    VolumeRow {
        numerator,
        weights: vec![vec![1.0f64; 4]; 4],
        orientation: 1.0,
    }
}

/// A closed oriented box `[lo, hi]` as six outward-oriented bicubic patches.
fn box_rows(lo: [f64; 3], hi: [f64; 3]) -> Vec<VolumeRow> {
    let [x0, y0, z0] = lo;
    let [x1, y1, z1] = hi;
    vec![
        quad_patch([x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]),
        quad_patch([x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]),
        quad_patch([x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]),
        quad_patch([x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]),
        quad_patch([x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]),
        quad_patch([x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]),
    ]
}

/// The crossing-box fixture: A = [0, 2]^3 and B pokes through A's top face, so
/// the contact refinement genuinely runs.
fn crossing_boxes() -> (Vec<VolumeRow>, Vec<VolumeRow>) {
    (
        box_rows([0.0, 0.0, 0.0], [2.0, 2.0, 2.0]),
        box_rows([0.5, 0.5, 0.5], [1.5, 1.5, 3.0]),
    )
}

/// The exhaustion options: the bbox gate is disabled and the target width is
/// tiny, so the global scheduler is forced to run.
fn exhaustion_options(max_cells: usize, max_depth: u32) -> BooleanVolumeOptions {
    let mut options = BooleanVolumeOptions::default();
    options.relative_tolerance = 1.0e-9;
    options.max_depth = max_depth;
    options.max_cells = max_cells;
    options.enforce_bbox_certificate = false;
    options
}

fn diag_line(lines: &[String]) -> Option<&String> {
    lines
        .iter()
        .find(|line| line.starts_with("solver_budget_diag"))
}

// ---------------------------------------------------------------------------
// (i) a constructed exhaustion (and a constructed drain) renders the diag with
//     complete fields.
// ---------------------------------------------------------------------------

#[test]
fn constructed_exhaustion_renders_a_complete_diag() {
    let _guard = TRACE_ENV_LOCK.lock().unwrap();
    unsafe {
        std::env::set_var("LOOK_TRACE", "1");
    }

    let (a, b) = crossing_boxes();

    // (i-a) The spent allowance: max_cells = 0 exhausts on the first loop turn
    // with the seeded residual queue still live.
    let spent_options = exhaustion_options(0, 8);
    let (spent_outcome, spent_lines) =
        with_trace_capture(|| certify_boolean_volume(&a, &b, &spent_options));
    assert_eq!(
        spent_outcome,
        Err(BooleanVolumeRefusal::RefinementBudgetExceeded),
        "the zero allowance must refuse RefinementBudgetExceeded"
    );
    let spent_diag =
        diag_line(&spent_lines).expect("the exhaustion must render solver_budget_diag");
    for token in [
        "kind=refinement_budget_exceeded",
        "reason=exhausted",
        "cells_refined=0",
        "max_cells=0",
        "max_depth=8",
        "final_bracket=",
        "target_width=",
        "queued=",
        "frozen=",
        "worst_cells=[{",
        "top_tasks=[",
    ] {
        assert!(
            spent_diag.contains(token),
            "the exhaustion diag must contain {token:?}: {spent_diag}"
        );
    }

    // (i-b) The drained queue: max_depth = 0 freezes every residual at once, so
    // the queue empties while the global bracket still misses the tiny target.
    let drained_options = exhaustion_options(1_000_000, 0);
    let (drained_outcome, drained_lines) =
        with_trace_capture(|| certify_boolean_volume(&a, &b, &drained_options));
    assert_eq!(
        drained_outcome,
        Err(BooleanVolumeRefusal::RefinementBudgetExceeded),
        "the drained queue must refuse RefinementBudgetExceeded"
    );
    let drained_diag = diag_line(&drained_lines).expect("the drain must render solver_budget_diag");
    assert!(
        drained_diag.contains("reason=drained"),
        "the drained queue diag must name the drain: {drained_diag}"
    );
    assert!(
        drained_diag.contains("queued=0"),
        "the drained queue must have no live residual: {drained_diag}"
    );
    assert!(
        drained_diag.contains("frozen=") && !drained_diag.contains("frozen=0 "),
        "the drain must have frozen at least one residual: {drained_diag}"
    );

    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
}

// ---------------------------------------------------------------------------
// (ii) each of the three `deviation_uncertified` kinds renders its kind tag.
// ---------------------------------------------------------------------------

#[test]
fn three_refusal_kinds_render_their_tags() {
    let kinds = [
        ("budget_exceeded", "exhausted"),
        ("refinement_budget_exceeded", "drained"),
        ("rational_flux_inconclusive", "inconclusive"),
    ];
    for (kind, reason) in kinds {
        let diag = SolverBudgetDiag {
            kind: kind.to_string(),
            reason: reason.to_string(),
            cells_refined: 7,
            max_cells: 11,
            max_depth: 3,
            final_bracket: 1.0,
            target_width: 1.0e-6,
            queued: 1,
            frozen: 2,
            worst_cells: vec![SolverBudgetCell {
                task: 0,
                depth: 3,
                lo: 0.25,
                hi: 0.75,
                u_lo: 0.0,
                u_hi: 0.5,
                v_lo: 0.0,
                v_hi: 1.0,
            }],
            top_tasks: vec![SolverBudgetTask {
                task: 0,
                refinements: 7,
                frozen_width: 0.5,
            }],
        };
        let line = format_solver_budget_diag(&diag);
        assert!(
            line.starts_with("solver_budget_diag "),
            "the diag line must carry its own head: {line}"
        );
        assert!(
            line.contains(&format!("kind={kind}")),
            "the {kind} kind tag must render: {line}"
        );
        assert!(line.contains(&format!("reason={reason}")), "{line}");
        assert!(
            line.contains("worst_cells=[{task:0 depth:3 width:"),
            "{line}"
        );
        assert!(line.contains("top_tasks=[{task:0 refinements:7"), "{line}");
    }

    // The landed stage mapping agrees with the two SOLVER_BUDGET kinds (the
    // rational tail is the WEIGHT_HULL stage, the FHC-G1 distinction).
    assert_eq!(
        boolean_volume_refusal_stage(BooleanVolumeRefusal::BudgetExceeded),
        ("SOLVER_BUDGET", "budget_exceeded")
    );
    assert_eq!(
        boolean_volume_refusal_stage(BooleanVolumeRefusal::RefinementBudgetExceeded),
        ("SOLVER_BUDGET", "refinement_budget_exceeded")
    );
    assert_eq!(
        boolean_volume_refusal_stage(BooleanVolumeRefusal::RationalFluxInconclusive),
        ("WEIGHT_HULL", "rational_flux_inconclusive")
    );
}

// ---------------------------------------------------------------------------
// (iii) trace off is a strict no-op: no line, identical refusal and spend.
// ---------------------------------------------------------------------------

#[test]
fn trace_off_is_a_strict_noop() {
    let _guard = TRACE_ENV_LOCK.lock().unwrap();
    let (a, b) = crossing_boxes();
    let options = exhaustion_options(0, 8);

    unsafe {
        std::env::set_var("LOOK_TRACE", "1");
    }
    let (on_outcome, on_lines) = with_trace_capture(|| certify_boolean_volume(&a, &b, &options));
    let on_spent = bd_bridge::budget_spent();
    let on_diag = diag_line(&on_lines)
        .expect("trace-on must render the diag")
        .clone();

    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
    let (off_outcome, off_lines) = with_trace_capture(|| certify_boolean_volume(&a, &b, &options));
    let off_spent = bd_bridge::budget_spent();

    assert!(
        diag_line(&off_lines).is_none(),
        "trace off must emit no solver_budget_diag: {off_lines:?}"
    );
    assert_eq!(
        on_outcome, off_outcome,
        "the trace must not change the scheduler verdict"
    );
    assert_eq!(
        on_spent, off_spent,
        "the trace must not change the recorded spend"
    );
    assert!(
        !on_diag.is_empty(),
        "the trace-on run must render a non-empty diag"
    );
}

// ---------------------------------------------------------------------------
// (iv) determinism: repeated instrumented runs produce the identical line.
// ---------------------------------------------------------------------------

#[test]
fn scheduler_diag_is_deterministic() {
    let _guard = TRACE_ENV_LOCK.lock().unwrap();
    unsafe {
        std::env::set_var("LOOK_TRACE", "1");
    }
    let (a, b) = crossing_boxes();
    let options = exhaustion_options(1_000_000, 0);

    let (first_outcome, first_lines) =
        with_trace_capture(|| certify_boolean_volume(&a, &b, &options));
    let (second_outcome, second_lines) =
        with_trace_capture(|| certify_boolean_volume(&a, &b, &options));

    assert_eq!(first_outcome, second_outcome);
    let first = diag_line(&first_lines).expect("first run renders the diag");
    let second = diag_line(&second_lines).expect("second run renders the diag");
    assert_eq!(
        first, second,
        "a repeated instrumented run must render the identical diag"
    );

    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
}
