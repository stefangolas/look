//! LP-SWEEP-RESAMPLE-1 required suite -- the adaptive sagitta-bound path
//! resampling for the `tube()` spline-path-sweep carrier.
//!
//! The recorded `bd.sweep(Circle(r), spline)` carrier is a ruled loft between
//! the spline's recorded DEFINING stations, so its side surface is the chord
//! approximation of the true swept tube along the path. This packet resamples
//! the carrier along the exact reconstructed spline (ENV-SPLINE-1's polynomial
//! spans) at a density where each ruled sub-segment's sagitta
//! `|c''| h^2 / 8` stays within the carrier's certified tolerance, so the
//! integrated volume tracks the true path. The resampling changes the sweep
//! carrier's station density ONLY; the ring segmentation, the flux integration
//! and the certification machinery are untouched, and a straight path stays
//! bit-for-bit.
//!
//! Coverage (PACKET.md done-when 2):
//! * (i)   `adaptive_count_respects_the_sagitta_bound` -- a straight path keeps
//!   the recorded (minimum) station count; a tight curve is dense; the count
//!   grows as the tolerance tightens.
//! * (ii)  `resampled_tube_volume_moves_toward_the_true_value` -- a tube swept
//!   over a curved (parabolic) path integrates to `area * arclength` at the
//!   adaptive density, strictly closer than the recorded coarse baseline.
//! * (iii) `straight_path_tube_is_byte_identical` -- a straight tube's volume is
//!   bit-identical to the recorded (non-resampled) carrier.
//! * (iv)  `resampled_tube_volume_is_deterministic` -- repeated production runs
//!   are bit-identical.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-TUBESHELL-READ-1 /
//! LP-REFINE-ATTRIB-1 precedent).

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
    clippy::unnecessary_wraps,
    clippy::unnecessary_lazy_evaluations,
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
    ProfileEdge, SolidSpec, solid_volume, sweep_path_station_count,
    swept_circle_loft_volume_recorded,
};

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

fn circle(center: [f64; 3], radius: f64, normal: [f64; 3]) -> Vec<ProfileEdge> {
    vec![ProfileEdge::Circle {
        center,
        radius,
        normal,
    }]
}

fn tube(sections: Vec<Vec<ProfileEdge>>) -> SolidSpec {
    SolidSpec::Loft {
        sections,
        closed: false,
        reconcile: true,
    }
}

/// The symmetric parabola `z = 2x - x^2` in the plane `y = 0`, through the
/// three exact samples `(0,0,0)`, `(1,0,1)`, `(2,0,0)`. The chord-length ratio
/// of the middle sample is exactly `1/2`, so the `spline_spans3` quadratic's x
/// control row is `(0, 1, 2)` and the reconstructed path is exactly this
/// parabola (its x component is parameter-linear), making its arclength exact.
/// The true sweep volume is then `area * arclength` by the coarea identity for
/// a constant-radius tube. The tangent normals are exact.
fn parabola_samples() -> [[f64; 3]; 3] {
    [[0.0, 0.0, 0.0], [1.0, 0.0, 1.0], [2.0, 0.0, 0.0]]
}

fn parabola_normals() -> [[f64; 3]; 3] {
    let n = (5.0f64).sqrt();
    [
        [1.0 / n, 0.0, 2.0 / n],
        [1.0, 0.0, 0.0],
        [1.0 / n, 0.0, -2.0 / n],
    ]
}

fn parabola_sections(radius: f64) -> Vec<Vec<ProfileEdge>> {
    let points = parabola_samples();
    let normals = parabola_normals();
    (0..3)
        .map(|i| circle(points[i], radius, normals[i]))
        .collect()
}

/// The exact arclength of `z = 2x - x^2` from `x = 0` to `x = 2`:
/// `sqrt(5) + (1/2) asinh(2)`.
fn parabola_arclength() -> f64 {
    (5.0f64).sqrt() + 0.5 * 2.0f64.asinh()
}

/// A straight, collinear path with three defining stations.
fn straight_samples() -> [[f64; 3]; 3] {
    [[0.0, 0.0, 0.0], [0.0, 0.0, 5.0], [0.0, 0.0, 10.0]]
}

/// A tight circular arc path in the plane `y = 0` (radius 2, a quarter turn).
fn tight_arc_samples() -> [[f64; 3]; 4] {
    let r = 2.0f64;
    let mut out = [[0.0f64; 3]; 4];
    for (i, sample) in out.iter_mut().enumerate() {
        let theta = 0.5 * std::f64::consts::FRAC_PI_2 * i as f64;
        *sample = [r * theta.cos(), 0.0, r * theta.sin()];
    }
    out
}

// ---------------------------------------------------------------------------
// (i) The adaptive count respects the sagitta bound.
// ---------------------------------------------------------------------------

#[test]
fn adaptive_count_respects_the_sagitta_bound() {
    let tolerance = 1.0e-3;

    // A straight (collinear) path has zero curvature: the count collapses to
    // the two endpoints (the minimum station count).
    let straight = straight_samples();
    assert_eq!(
        sweep_path_station_count(&straight, tolerance),
        2,
        "a straight path keeps the minimum station count"
    );

    // A tight curve is dense: many more stations than the recorded samples.
    let tight = tight_arc_samples();
    let tight_count = sweep_path_station_count(&tight, tolerance);
    assert!(
        tight_count > tight.len(),
        "a tight curve must resample densely ({tight_count} vs {})",
        tight.len()
    );

    // Tightening the tolerance increases the count monotonically.
    let coarse = sweep_path_station_count(&tight, 1.0e-2);
    let fine = sweep_path_station_count(&tight, 1.0e-6);
    assert!(
        coarse < tight_count && tight_count <= fine,
        "the count must grow as the tolerance tightens ({coarse}, {tight_count}, {fine})"
    );

    // The cap is respected even under an absurd tolerance (the path is bounded
    // and the subdivision is clamped).
    let capped = sweep_path_station_count(&tight, 1.0e-30);
    assert!(
        capped <= 16384,
        "the adaptive count must be capped: {capped}"
    );
}

// ---------------------------------------------------------------------------
// (ii) The resampled tube volume moves toward the true value.
// ---------------------------------------------------------------------------

#[test]
fn resampled_tube_volume_moves_toward_the_true_value() {
    let radius = 0.5;
    let sections = parabola_sections(radius);
    let true_volume = std::f64::consts::PI * radius * radius * parabola_arclength();

    let coarse =
        swept_circle_loft_volume_recorded(&sections, false).expect("the coarse carrier measures");
    let resampled =
        solid_volume(&tube(sections)).expect("the resampled production carrier measures");

    let coarse_error = (coarse - true_volume).abs();
    let resampled_error = (resampled - true_volume).abs();
    assert!(
        resampled_error < coarse_error,
        "resampling must move the volume toward area*arclength: coarse {coarse} (err {coarse_error}), resampled {resampled} (err {resampled_error}), true {true_volume}"
    );
    assert!(
        resampled_error / true_volume < 1.0e-3,
        "the resampled volume must land within the comparison band: err {}",
        resampled_error / true_volume
    );
}

// ---------------------------------------------------------------------------
// (iii) A straight-path tube is byte-identical to the recorded carrier.
// ---------------------------------------------------------------------------

#[test]
fn straight_path_tube_is_byte_identical() {
    // Two-station straight tube (the landed cylinder form).
    let straight = vec![
        circle([0.0, 0.0, 0.0], 2.0, [0.0, 0.0, 1.0]),
        circle([0.0, 0.0, 10.0], 2.0, [0.0, 0.0, 1.0]),
    ];
    let recorded = swept_circle_loft_volume_recorded(&straight, false).expect("recorded");
    let production = solid_volume(&tube(straight.clone())).expect("production");
    assert_eq!(
        production.to_bits(),
        recorded.to_bits(),
        "a straight two-station tube must stay byte-identical"
    );
    let exact = std::f64::consts::PI * 4.0 * 10.0;
    assert!((production - exact).abs() / exact < 1e-12);

    // A multi-station collinear tube is likewise unchanged.
    let mut multi = Vec::new();
    for z in [0.0, 3.0, 7.0, 10.0] {
        multi.push(circle([0.0, 0.0, z], 1.5, [0.0, 0.0, 1.0]));
    }
    let recorded = swept_circle_loft_volume_recorded(&multi, false).expect("recorded multi");
    let production = solid_volume(&tube(multi)).expect("production multi");
    assert_eq!(
        production.to_bits(),
        recorded.to_bits(),
        "a collinear multi-station tube must stay byte-identical"
    );
}

// ---------------------------------------------------------------------------
// (iv) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn resampled_tube_volume_is_deterministic() {
    let sections = parabola_sections(0.75);
    let first = solid_volume(&tube(sections.clone())).expect("first");
    let second = solid_volume(&tube(sections)).expect("second");
    assert_eq!(
        first.to_bits(),
        second.to_bits(),
        "repeated resampled volumes are bit-identical"
    );
}
