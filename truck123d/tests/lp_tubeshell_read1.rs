//! LP-TUBESHELL-READ-1 required suite -- the tube() spline-path-sweep
//! under-integration attribution.
//!
//! The packet is a survey: instrument the tube carrier so an instrumented run
//! emits one `tubesweep_diag segments=<n> deflection=<d> ring_count=<n>
//! predicted_chord_deficit=<frac>` line per tube shell, and prove the
//! closed-form chord-deficit prediction (`1 - N/(2pi) sin(2pi/N)`). The seam is
//! `LOOK_TRACE`-gated and strictly additive: with the trace off no line is built
//! and no carrier, mesh, fact or verdict changes (H1's discriminator is the
//! per-row prediction table, which the packet files from an instrumented run).
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-REFINE-ATTRIB-1 /
//! LP-BUDGET-READ-1 precedent). Env mutation is process-global, so the
//! env-touching assertions are serialised through one lock.
//!
//! Coverage (PACKET.md done-when 2):
//! * (i) `tube_shell_diag_renders_with_the_carrier_parameters` -- a constructed
//!   `bd.sweep(Circle(r), spline)` tube shell (an all-single-circle Loft)
//!   renders the diag with `segments=64`, `deflection=none` and the recorded
//!   ring count, while the measured volume stays exact.
//! * (ii) `predicted_chord_deficit_matches_the_closed_form` -- the prediction
//!   equals the closed-form circle formula on unit cases and decreases
//!   monotonically in the segment count.
//! * (iii) `trace_off_is_a_strict_noop` -- with `LOOK_TRACE` unset the tube
//!   shell emits no diag and the measured volume is bit-identical.
//! * (iv) `tube_shell_diag_is_deterministic` -- repeated instrumented runs
//!   produce the identical diag line and the identical volume bits.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::redundant_closure,
    clippy::approx_constant,
    clippy::similar_names,
    clippy::many_single_char_names,
    clippy::unreadable_literal,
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

use bd_bridge::{
    ProfileEdge, SolidSpec, emit_tubesweep_diag, predicted_chord_deficit, solid_volume,
    with_trace_capture,
};

/// The `LOOK_TRACE` environment is process-global; serialise the tests that
/// mutate it so the capture assertions are not racy. Poisoning is recovered so a
/// failing assertion cannot cascade into unrelated tests.
static TRACE_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn trace_lock() -> std::sync::MutexGuard<'static, ()> {
    TRACE_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

// ---------------------------------------------------------------------------
// Fixtures (the `bd.sweep(Circle(r), spline)` carrier vocabulary).
// ---------------------------------------------------------------------------

fn circle(center: [f64; 3], radius: f64, normal: [f64; 3]) -> Vec<ProfileEdge> {
    vec![ProfileEdge::Circle {
        center,
        radius,
        normal,
    }]
}

/// A right circular tube shell along +z: two stations, radius 3, length 10.
fn straight_tube_shell() -> SolidSpec {
    SolidSpec::Loft {
        sections: vec![
            circle([0.0, 0.0, 0.0], 3.0, [0.0, 0.0, 1.0]),
            circle([0.0, 0.0, 10.0], 3.0, [0.0, 0.0, 1.0]),
        ],
        closed: false,
        reconcile: true,
    }
}

/// A square loft (four line edges per station): a non-tube section stack.
fn square_loft() -> SolidSpec {
    fn ring(z: f64) -> Vec<ProfileEdge> {
        let pts = [[0.0, 0.0, z], [1.0, 0.0, z], [1.0, 1.0, z], [0.0, 1.0, z]];
        (0..4)
            .map(|i| ProfileEdge::Line {
                a: pts[i],
                b: pts[(i + 1) % 4],
            })
            .collect()
    }
    SolidSpec::Loft {
        sections: vec![ring(0.0), ring(2.0)],
        closed: false,
        reconcile: true,
    }
}

fn diag_line(lines: &[String]) -> Option<&String> {
    lines.iter().find(|line| line.starts_with("tubesweep_diag"))
}

/// The closed form `1 - N/(2pi) sin(2pi/N)` evaluated independently in the test.
fn closed_form(segments: usize) -> f64 {
    let n = segments as f64;
    1.0 - (n / (2.0 * std::f64::consts::PI)) * (2.0 * std::f64::consts::PI / n).sin()
}

// ---------------------------------------------------------------------------
// (i) the diag renders on a constructed tube shell with the carrier parameters.
// ---------------------------------------------------------------------------

#[test]
fn tube_shell_diag_renders_with_the_carrier_parameters() {
    let _guard = trace_lock();
    unsafe {
        std::env::set_var("LOOK_TRACE", "1");
    }

    let (volume, lines) = with_trace_capture(|| solid_volume(&straight_tube_shell()));
    let volume = volume.expect("the straight tube shell measures");
    let diag = diag_line(&lines).expect("the tube shell must render tubesweep_diag");

    // The landed angular tessellation is MESH_SEGMENTS = 64; the facts path
    // carries no mesh deflection; the sweep has two recorded rings.
    assert!(diag.contains("segments=64"), "segment count: {diag}");
    assert!(
        diag.contains("deflection=none"),
        "facts-path deflection: {diag}"
    );
    assert!(diag.contains("ring_count=2"), "recorded ring count: {diag}");
    let predicted = predicted_chord_deficit(64);
    assert!(
        diag.contains(&format!("predicted_chord_deficit={predicted}")),
        "the diag carries the closed-form prediction: {diag}"
    );

    // The straight tube volume is the exact circle area times the length; the
    // prediction is the polygon-vs-circle ring deficit, not the measured value.
    let expected = std::f64::consts::PI * 9.0 * 10.0;
    assert!(
        (volume - expected).abs() <= 1e-9 * expected,
        "the straight circle-loft volume is exact: {volume}"
    );

    // A directly constructed emitter call renders the same seam body.
    let (_unit, direct) = with_trace_capture(|| emit_tubesweep_diag(32, Some(0.25), 4));
    let direct = diag_line(&direct).expect("the emitter renders");
    assert!(direct.contains("segments=32"), "{direct}");
    assert!(direct.contains("deflection=0.25"), "{direct}");
    assert!(direct.contains("ring_count=4"), "{direct}");

    // A non-tube section stack (a square loft) emits no tube diag.
    let (_square_volume, square_lines) = with_trace_capture(|| solid_volume(&square_loft()));
    assert!(
        diag_line(&square_lines).is_none(),
        "a non-tube loft emits no tubesweep_diag: {square_lines:?}"
    );

    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
}

// ---------------------------------------------------------------------------
// (ii) the prediction matches the closed-form circle formula on unit cases.
// ---------------------------------------------------------------------------

#[test]
fn predicted_chord_deficit_matches_the_closed_form() {
    // Degenerate counts contribute no deficit.
    assert_eq!(predicted_chord_deficit(0), 0.0);
    assert_eq!(predicted_chord_deficit(2), 0.0);

    // Unit cases: the square (N=4) deficit is exactly 1 - 2/pi.
    assert!((predicted_chord_deficit(4) - (1.0 - 2.0 / std::f64::consts::PI)).abs() < 1e-15);
    // The landed 64-gon deficit is the harness-row-scale prediction.
    let sixty_four = predicted_chord_deficit(64);
    assert!((sixty_four - closed_form(64)).abs() < 1e-15);
    assert!(
        (0.0015..0.0017).contains(&sixty_four),
        "the 64-gon deficit: {sixty_four}"
    );

    // The deficit is positive, bounded by one, and decreases monotonically in N
    // (the higher the segment count the closer the inscribed polygon to the
    // circle).
    let mut previous = 1.0;
    for segments in [3usize, 4, 8, 16, 32, 64, 128, 512] {
        let deficit = predicted_chord_deficit(segments);
        assert!(deficit > 0.0 && deficit < 1.0, "N={segments}: {deficit}");
        assert!(
            deficit < previous,
            "N={segments}: monotone decrease ({deficit} !< {previous})"
        );
        assert!((deficit - closed_form(segments)).abs() < 1e-15);
        previous = deficit;
    }
}

// ---------------------------------------------------------------------------
// (iii) trace off is a strict no-op: no line, identical volume bits.
// ---------------------------------------------------------------------------

#[test]
fn trace_off_is_a_strict_noop() {
    let _guard = trace_lock();
    let tube = straight_tube_shell();

    unsafe {
        std::env::set_var("LOOK_TRACE", "1");
    }
    let (on_volume, on_lines) = with_trace_capture(|| solid_volume(&tube));
    let on_volume = on_volume.expect("trace-on measures");
    let on_diag = diag_line(&on_lines)
        .expect("trace-on renders the diag")
        .clone();

    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
    let (off_volume, off_lines) = with_trace_capture(|| solid_volume(&tube));
    let off_volume = off_volume.expect("trace-off measures");

    assert!(
        diag_line(&off_lines).is_none(),
        "trace off emits no tubesweep_diag: {off_lines:?}"
    );
    assert_eq!(
        on_volume.to_bits(),
        off_volume.to_bits(),
        "the trace must not change the measured volume"
    );
    assert!(!on_diag.is_empty(), "trace-on must render a non-empty diag");
}

// ---------------------------------------------------------------------------
// (iv) determinism: repeated instrumented runs render the identical line.
// ---------------------------------------------------------------------------

#[test]
fn tube_shell_diag_is_deterministic() {
    let _guard = trace_lock();
    unsafe {
        std::env::set_var("LOOK_TRACE", "1");
    }
    let tube = straight_tube_shell();

    let (first_volume, first_lines) = with_trace_capture(|| solid_volume(&tube));
    let (second_volume, second_lines) = with_trace_capture(|| solid_volume(&tube));

    let first_volume = first_volume.expect("first measures");
    let second_volume = second_volume.expect("second measures");
    assert_eq!(
        first_volume.to_bits(),
        second_volume.to_bits(),
        "repeated tube-shell volumes are bit-identical"
    );
    assert_eq!(
        diag_line(&first_lines).expect("first diag"),
        diag_line(&second_lines).expect("second diag"),
        "a repeated instrumented run renders the identical diag"
    );

    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
}
