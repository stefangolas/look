//! LP-SCHED-TIMERS-1 required suite -- the real serial-stage timers, the
//! frozen-width histogram and the one per-run `phase_wall_diag` summary.
//!
//! The packet is instrumentation only. It replaces the whole-run membership /
//! emit wrappers with LOCAL stage clocks (the trap-12 correction), wraps the
//! cover build, the serial best-first queue (and its consultation sub-stage)
//! and the pair census, folds them into a run-level `PhaseWallCounters`, and
//! renders one `phase_wall_diag` line per run on every exit path (trap 13). It
//! also records the frozen-cell bracket-width histogram at an exhaustion. With
//! `LOOK_TRACE` off nothing is read, counted or emitted, so the disarmed and
//! armed runs are verdict-identical to HEAD.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the crate's module tree directly with `#[path]` (the LP-BUDGET-READ-1
//! / LP-DIAG-4 precedent).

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
    BooleanVolumeOptions, BooleanVolumeRefusal, PHASE_WALL_ORDER, certify_boolean_volume,
    emit_stage_local, frozen_width_histogram, phase_wall_counters, record_frozen_width,
    record_phase_wall, reset_frozen_width_histogram, reset_phase_wall_counters, timed_micros,
};
use bd_bridge::{emit_end_of_run_summaries, with_trace_capture};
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

fn phase_wall_line(lines: &[String]) -> Option<&String> {
    lines
        .iter()
        .find(|line| line.starts_with("phase_wall_diag"))
}

/// The unsigned `key=...` value of one trace line (the DIAG-1 token form).
fn token_u64(line: &str, key: &str) -> u64 {
    let needle = format!("{key}=");
    let start = line
        .find(&needle)
        .unwrap_or_else(|| panic!("missing {needle} in {line}"))
        + needle.len();
    let rest = &line[start..];
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest[..end].parse().expect("unsigned integer token")
}

// ---------------------------------------------------------------------------
// (i) a constructed run emits exactly one `phase_wall_diag` with every phase
//     present and in the canonical order.
// ---------------------------------------------------------------------------

#[test]
fn constructed_run_emits_one_ordered_phase_wall_diag() {
    let _guard = TRACE_ENV_LOCK.lock().unwrap();
    reset_phase_wall_counters();
    unsafe {
        std::env::set_var("LOOK_TRACE", "1");
    }

    let (a, b) = crossing_boxes();
    let options = exhaustion_options(0, 8);
    let (_outcome, lines) = with_trace_capture(|| {
        let _ = certify_boolean_volume(&a, &b, &options);
        emit_end_of_run_summaries();
    });

    let walls: Vec<&String> = lines
        .iter()
        .filter(|line| line.starts_with("phase_wall_diag"))
        .collect();
    assert_eq!(
        walls.len(),
        1,
        "exactly one phase_wall_diag per run: {lines:?}"
    );
    let line = walls[0];
    let mut last = 0usize;
    for phase in PHASE_WALL_ORDER {
        let needle = format!("{phase}=");
        let at = line
            .find(&needle)
            .unwrap_or_else(|| panic!("missing {needle} in {line}"));
        assert!(at >= last, "phase {phase} out of canonical order: {line}");
        last = at;
    }
    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
}

// ---------------------------------------------------------------------------
// (ii) the membership / emit boundaries now measure ONLY their own stage: a
//      constructible delay moves the right timer, and the local interval is
//      exact (`end_us - begin_us == elapsed_us`).
// ---------------------------------------------------------------------------

#[test]
fn stage_local_intervals_measure_only_their_stage() {
    let _guard = TRACE_ENV_LOCK.lock().unwrap();

    // A constructible delay moves only the membership timer.
    reset_phase_wall_counters();
    let ((), elapsed) = timed_micros(|| std::thread::sleep(std::time::Duration::from_millis(5)));
    record_phase_wall("membership", elapsed);
    let counters = phase_wall_counters();
    assert!(
        counters.membership_us >= 4_000,
        "the membership timer must move: {counters:?}"
    );
    assert_eq!(
        counters.emit_us, 0,
        "the emit timer must not move: {counters:?}"
    );
    assert_eq!(counters.pairs_us, 0);

    // The corrected boundary carries an exact local interval.
    reset_phase_wall_counters();
    unsafe {
        std::env::set_var("LOOK_TRACE", "1");
    }
    let (_out, lines) = with_trace_capture(|| {
        emit_stage_local("stage_emit_end", 1000, 250);
        let (a, b) = crossing_boxes();
        let options = exhaustion_options(0, 8);
        let _ = certify_boolean_volume(&a, &b, &options);
    });

    let emit_line = lines
        .iter()
        .find(|line| line.starts_with("stage_emit_end"))
        .expect("the corrected emit boundary must be emitted");
    assert!(emit_line.contains("begin_us=1000"), "{emit_line}");
    assert!(emit_line.contains("end_us=1250"), "{emit_line}");
    assert!(emit_line.contains("elapsed_us=250"), "{emit_line}");

    let membership_end = lines
        .iter()
        .find(|line| line.starts_with("stage_membership_end"))
        .expect("the membership boundary must be emitted");
    let begin = token_u64(membership_end, "begin_us");
    let end = token_u64(membership_end, "end_us");
    let stage_elapsed = token_u64(membership_end, "elapsed_us");
    assert_eq!(
        end - begin,
        stage_elapsed,
        "the membership boundary measures only its stage: {membership_end}"
    );
    assert!(
        phase_wall_counters().membership_us == stage_elapsed,
        "the recorded membership phase equals the emitted interval"
    );
    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
}

// ---------------------------------------------------------------------------
// (iii) the frozen-width histogram counts a constructible frozen population.
// ---------------------------------------------------------------------------

#[test]
fn frozen_width_histogram_counts_a_constructible_population() {
    let _guard = TRACE_ENV_LOCK.lock().unwrap();

    // Direct recording (ungated: a pure observer).
    reset_frozen_width_histogram();
    record_frozen_width(0.25);
    record_frozen_width(1.0e-3);
    record_frozen_width(-1.0); // non-physical: ignored
    let hist = frozen_width_histogram();
    assert_eq!(hist.total, 2, "{hist:?}");
    assert!((hist.sum - (0.25 + 1.0e-3)).abs() < 1e-12, "{hist:?}");
    assert!(
        hist.format().starts_with("frozen_width_diag total=2"),
        "{}",
        hist.format()
    );

    // A drained run (max_depth = 0) freezes a constructible population and the
    // run-level histogram records it.
    reset_frozen_width_histogram();
    unsafe {
        std::env::set_var("LOOK_TRACE", "1");
    }
    let (a, b) = crossing_boxes();
    let options = exhaustion_options(1_000_000, 0);
    let (outcome, _lines) = with_trace_capture(|| certify_boolean_volume(&a, &b, &options));
    assert_eq!(outcome, Err(BooleanVolumeRefusal::RefinementBudgetExceeded));
    let hist = frozen_width_histogram();
    assert!(
        hist.total > 0,
        "the drain must freeze a nonzero population: {hist:?}"
    );
    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
}

// ---------------------------------------------------------------------------
// (iv) verdict-identity: the packet's fixtures' outcomes equal the pre-packet
//      outcomes (byte-identity on the volume path).
// ---------------------------------------------------------------------------

#[test]
fn instrumented_and_disarmed_runs_are_verdict_identical() {
    let _guard = TRACE_ENV_LOCK.lock().unwrap();
    let (a, b) = crossing_boxes();
    let options = exhaustion_options(1_000_000, 0);

    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
    let (off, _) = with_trace_capture(|| certify_boolean_volume(&a, &b, &options));

    reset_phase_wall_counters();
    reset_frozen_width_histogram();
    unsafe {
        std::env::set_var("LOOK_TRACE", "1");
    }
    let (on, _) = with_trace_capture(|| certify_boolean_volume(&a, &b, &options));
    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }

    assert_eq!(
        on, off,
        "instrumentation must not change the volume verdict or certificate"
    );
}

// ---------------------------------------------------------------------------
// (v) the ceiling-tail property (trap 13): a refused run still emits
//     `phase_wall_diag`, carrying the phases recorded before the refusal.
// ---------------------------------------------------------------------------

#[test]
fn refused_run_still_emits_phase_wall_diag() {
    let _guard = TRACE_ENV_LOCK.lock().unwrap();
    reset_phase_wall_counters();
    unsafe {
        std::env::set_var("LOOK_TRACE", "1");
    }

    let (a, b) = crossing_boxes();
    let options = exhaustion_options(0, 8);
    let (outcome, lines) = with_trace_capture(|| {
        let outcome = certify_boolean_volume(&a, &b, &options);
        assert_eq!(outcome, Err(BooleanVolumeRefusal::RefinementBudgetExceeded));
        emit_end_of_run_summaries();
        outcome
    });
    assert_eq!(outcome, Err(BooleanVolumeRefusal::RefinementBudgetExceeded));
    let line = phase_wall_line(&lines)
        .unwrap_or_else(|| panic!("a refused run must still emit phase_wall_diag: {lines:?}"));
    assert!(line.contains("cover="), "{line}");
    assert!(line.contains("scheduler="), "{line}");
    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
}
