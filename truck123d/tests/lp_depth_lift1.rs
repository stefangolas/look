//! LP-DEPTH-LIFT-1 required suite -- the scheduler depth ceiling becomes
//! environment-overridable (`LOOK_SCHED_MAX_DEPTH`, default UNCHANGED = 12).
//!
//! The packet lifts the global residual scheduler's depth ceiling behind an
//! environment knob so the monocoque-class rows can be measured at a raised
//! ceiling without moving the landed default. Only the ceiling constant's
//! source changes: the freeze path, the drain logic and every verdict rule are
//! untouched, and with the environment unset the production path is
//! byte-identical.
//!
//! The landed `solver_budget_diag` renders an explicit `depth_ceil` so the
//! census reads the applied ceiling directly.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the crate's module tree directly with `#[path]` (the
//! LP-BUDGET-READ-1 / LP-FLUX-CAND-1 precedent).
//!
//! Coverage (PACKET.md done-when 2):
//! * (i) `env_override_is_parsed_and_unset_is_the_landed_default` -- the parsed
//!   environment value raises the default ceiling, and unset (or malformed)
//!   falls back to the landed 12 byte-identically.
//! * (ii) `raised_ceiling_freezes_at_the_env_ceiling_and_not_before` -- a
//!   constructed refinement run reaches the environment-raised ceiling and
//!   freezes there, while the landed default stops one level shallower.
//! * (iii) `diag_renders_depth_ceil` -- the terminal-state diag line carries
//!   the `depth_ceil` token.
//! * (iv) `depth_lift_is_deterministic` -- repeated instrumented runs under the
//!   same environment produce the identical diag line.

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

use bd_bridge::membership::{BooleanVolumeOptions, BooleanVolumeRefusal, certify_boolean_volume};
use bd_bridge::{
    LANDED_SCHED_MAX_DEPTH, SolverBudgetCell, SolverBudgetDiag, SolverBudgetTask, budget_spent,
    format_solver_budget_diag, sched_max_depth, with_trace_capture,
};
use python::binding::VolumeRow;

/// `LOOK_SCHED_MAX_DEPTH` and `LOOK_TRACE` are process-global; serialize the
/// tests that mutate them so the assertions are not racy.
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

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

/// The drained options: the bbox gate is disabled and the target width is
/// unreachably small, so the scheduler refines to the depth ceiling and drains.
fn drained_options() -> BooleanVolumeOptions {
    let mut options = BooleanVolumeOptions::default();
    options.relative_tolerance = 1.0e-12;
    options.max_cells = 1_000_000;
    options.enforce_bbox_certificate = false;
    options
}

fn diag_line(lines: &[String]) -> Option<&String> {
    lines
        .iter()
        .find(|line| line.starts_with("solver_budget_diag"))
}

unsafe fn set_depth_env(value: Option<&str>) {
    unsafe {
        match value {
            Some(value) => std::env::set_var("LOOK_SCHED_MAX_DEPTH", value),
            None => std::env::remove_var("LOOK_SCHED_MAX_DEPTH"),
        }
    }
}

// ---------------------------------------------------------------------------
// (i) the environment override is parsed; unset (or malformed) is the landed
//     default, byte-identically.
// ---------------------------------------------------------------------------

#[test]
fn env_override_is_parsed_and_unset_is_the_landed_default() {
    let _guard = ENV_LOCK.lock().unwrap();

    unsafe {
        set_depth_env(Some("16"));
    }
    assert_eq!(
        sched_max_depth(),
        16,
        "the parsed environment value must be the scheduler ceiling"
    );
    assert_eq!(
        BooleanVolumeOptions::default().max_depth,
        16,
        "the default options must consume the environment ceiling"
    );

    unsafe {
        set_depth_env(None);
    }
    assert_eq!(
        sched_max_depth(),
        LANDED_SCHED_MAX_DEPTH,
        "unset must be the landed constant"
    );
    assert_eq!(LANDED_SCHED_MAX_DEPTH, 12, "the landed ceiling is 12");
    assert_eq!(
        BooleanVolumeOptions::default().max_depth,
        LANDED_SCHED_MAX_DEPTH,
        "unset must leave the default byte-identical"
    );

    unsafe {
        set_depth_env(Some("not-a-number"));
    }
    assert_eq!(
        sched_max_depth(),
        LANDED_SCHED_MAX_DEPTH,
        "a malformed value must fall back to the landed constant, never refuse"
    );
}

// ---------------------------------------------------------------------------
// (ii) a constructed refinement run reaches the env-raised ceiling and freezes
//      there; the landed default stops one level shallower.
// ---------------------------------------------------------------------------

#[test]
fn raised_ceiling_freezes_at_the_env_ceiling_and_not_before() {
    let _guard = ENV_LOCK.lock().unwrap();
    let (a, b) = crossing_boxes();

    // The raised ceiling is one level above the landed 12, so reaching it is
    // only possible if the environment override is in force.
    let raised = LANDED_SCHED_MAX_DEPTH + 1;
    unsafe {
        set_depth_env(Some(&raised.to_string()));
    }
    let raised_options = drained_options();
    assert_eq!(raised_options.max_depth, raised);
    let raised_outcome = certify_boolean_volume(&a, &b, &raised_options);
    assert_eq!(
        raised_outcome,
        Err(BooleanVolumeRefusal::RefinementBudgetExceeded),
        "the unreachable target must drain at the ceiling"
    );
    assert_eq!(
        budget_spent().depth,
        raised,
        "the refinement must reach the env-raised ceiling, not stop before it"
    );

    // The landed default (environment unset) must stop one level shallower: the
    // raised run was not simply hitting a fixed ceiling.
    unsafe {
        set_depth_env(None);
    }
    let landed_options = drained_options();
    assert_eq!(landed_options.max_depth, LANDED_SCHED_MAX_DEPTH);
    let landed_outcome = certify_boolean_volume(&a, &b, &landed_options);
    assert_eq!(
        landed_outcome,
        Err(BooleanVolumeRefusal::RefinementBudgetExceeded),
        "the unreachable target must also drain at the landed ceiling"
    );
    assert_eq!(
        budget_spent().depth,
        LANDED_SCHED_MAX_DEPTH,
        "the landed default must stop at 12"
    );
}

// ---------------------------------------------------------------------------
// (iii) the diag renders depth_ceil.
// ---------------------------------------------------------------------------

#[test]
fn diag_renders_depth_ceil() {
    let diag = SolverBudgetDiag {
        kind: "refinement_budget_exceeded".to_string(),
        reason: "drained".to_string(),
        cells_refined: 29874,
        max_cells: 1_000_000,
        max_depth: 16,
        final_bracket: 1.2646e6,
        target_width: 4.0138e4,
        queued: 0,
        frozen: 12218,
        worst_cells: vec![SolverBudgetCell {
            task: 0,
            depth: 16,
            lo: -2.99e2,
            hi: 0.0,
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
        line.contains("depth_ceil=16"),
        "the diag must render the applied depth ceiling: {line}"
    );
    assert!(
        line.contains("max_depth=16"),
        "the landed max_depth token must remain: {line}"
    );
    assert!(
        line.contains("frozen=12218"),
        "the frozen population count must render at the drain return: {line}"
    );
}

// ---------------------------------------------------------------------------
// (iv) determinism: repeated instrumented runs render the identical diag.
// ---------------------------------------------------------------------------

#[test]
fn depth_lift_is_deterministic() {
    let _guard = ENV_LOCK.lock().unwrap();
    unsafe {
        std::env::set_var("LOOK_TRACE", "1");
        set_depth_env(Some("4"));
    }
    let (a, b) = crossing_boxes();
    let options = drained_options();

    let (first_outcome, first_lines) =
        with_trace_capture(|| certify_boolean_volume(&a, &b, &options));
    let (second_outcome, second_lines) =
        with_trace_capture(|| certify_boolean_volume(&a, &b, &options));

    assert_eq!(first_outcome, second_outcome);
    let first = diag_line(&first_lines).expect("the first run must render the diag");
    let second = diag_line(&second_lines).expect("the second run must render the diag");
    assert_eq!(
        first, second,
        "a repeated instrumented run must render the identical diag"
    );
    assert!(
        first.contains("depth_ceil=4"),
        "the deterministic diag must carry the env ceiling: {first}"
    );

    unsafe {
        std::env::remove_var("LOOK_TRACE");
        set_depth_env(None);
    }
}
