//! LP-ENV-SPLINE-1 required suite -- the exact planar polynomial-spline
//! profile accumulator and the un-refused prism loop gate.
//!
//! `Edge.make_spline(points)` with no tangents/weights records a non-rational
//! (polynomial) interpolating spline. The landed clamped-cubic reconstruction
//! decomposes it exactly into polynomial spans, so a planar line+spline prism
//! loop extends the Green's-theorem `area_vec` arm exactly -- never a
//! samples-as-polygon flattening. A weighted (rational) carrier refuses the
//! named `RationalProfileSpline` case.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-PAR-ENV-1 /
//! LP-TOPO-PAR-1 precedent).
//!
//! Fixtures:
//! (i)   a planar cubic Bezier segment's Green moment matches its closed form;
//! (ii)  a spline-edge loop's exact area matches a 1000-point adaptive
//!       quadrature reference and is STRICTLY different from the chord polygon;
//! (iii) a rational/weighted spline refuses typed `RationalProfileSpline`;
//! (iv)  the door prism volume over a spline section matches an independent
//!       triangulated volume;
//! (v)   determinism.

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

use bd_bridge::{
    ProfileEdge, ProfileSplineRefusal, cubic_span_area_moment, profile_prism_volume,
    profile_spline_area, profile_spline_area_vector, profile_spline_bbox, profile_spline_guard,
    profile_spline_power_spans,
};

// ---------------------------------------------------------------------------
// Polynomial helpers (deliberately independent of the landed `poly_integral`)
// ---------------------------------------------------------------------------

fn poly_eval(c: &[f64; 4], u: f64) -> f64 {
    c[0] + u * (c[1] + u * (c[2] + u * c[3]))
}

fn poly_deriv(c: &[f64; 4], u: f64) -> f64 {
    c[1] + u * (2.0 * c[2] + u * 3.0 * c[3])
}

/// Composite Simpson rule (the 1000-point reference quadrature).
fn simpson(f: &dyn Fn(f64) -> f64, a: f64, b: f64, n: usize) -> f64 {
    let h = (b - a) / n as f64;
    let mut s = f(a) + f(b);
    for i in 1..n {
        let w = if i % 2 == 1 { 4.0 } else { 2.0 };
        s += w * f(a + i as f64 * h);
    }
    s * h / 3.0
}

/// The power-basis coefficients of a planar cubic Bezier with the controls
/// `b` (the exact Bernstein-to-power conversion).
fn bezier_power(b: &[[f64; 2]; 4]) -> ([f64; 4], [f64; 4]) {
    let x = [
        b[0][0],
        3.0 * (b[1][0] - b[0][0]),
        3.0 * (b[2][0] - 2.0 * b[1][0] + b[0][0]),
        b[3][0] - 3.0 * b[2][0] + 3.0 * b[1][0] - b[0][0],
    ];
    let y = [
        b[0][1],
        3.0 * (b[1][1] - b[0][1]),
        3.0 * (b[2][1] - 2.0 * b[1][1] + b[0][1]),
        b[3][1] - 3.0 * b[2][1] + 3.0 * b[1][1] - b[0][1],
    ];
    (x, y)
}

/// The shoelace area of a planar `z = 0` polygon (the chord/flattening area).
fn chord_area(points: &[[f64; 3]]) -> f64 {
    let mut s = 0.0;
    for i in 0..points.len() {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        s += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * s.abs()
}

fn v3_sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn v3_cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn v3_dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn v3_norm(a: [f64; 3]) -> f64 {
    v3_dot(a, a).sqrt()
}

/// A smooth closed spline outline (the periodic corpus `make_spline` shape):
/// seven distinct samples, closed on the first.
fn closed_blob() -> Vec<[f64; 3]> {
    vec![
        [1.00, 0.00, 0.0],
        [0.55, 0.85, 0.0],
        [-0.35, 0.95, 0.0],
        [-0.95, 0.30, 0.0],
        [-0.80, -0.70, 0.0],
        [0.10, -1.00, 0.0],
        [0.85, -0.60, 0.0],
        [1.00, 0.00, 0.0],
    ]
}

fn spline_profile(points: Vec<[f64; 3]>) -> Vec<ProfileEdge> {
    vec![ProfileEdge::Spline { points, net: None }]
}

// ---------------------------------------------------------------------------
// (i) A planar cubic Bezier segment's Green moment matches its closed form.
// ---------------------------------------------------------------------------

#[test]
fn cubic_bezier_green_moment_matches_closed_form() {
    // P0=(0,0), P1=(1,0), P2=(1,1), P3=(0,1) in the z = 0 plane.
    // x(u) = 3u - 3u^2, y(u) = 3u^2 - 2u^3.
    // 0.5 int (x y' - y x') du = 0.5 int (9u^2 - 12u^3 + 6u^4) du
    //                        = 0.5 (3 - 3 + 6/5) = 0.6.
    let (x, y) = bezier_power(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
    let moment = cubic_span_area_moment(x, y, [0.0, 0.0, 0.0, 0.0]);
    let closed_form = 0.6;
    assert!(
        (moment[2] - closed_form).abs() / closed_form < 1.0e-12,
        "the cubic Bezier Green moment must match the closed form {closed_form}, got {}",
        moment[2]
    );
    assert!(moment[0].abs() < 1.0e-15 && moment[1].abs() < 1.0e-15);
}

// ---------------------------------------------------------------------------
// (ii) Exact spline-loop area vs an independent quadrature and the chord
// polygon (the flattening falsifier).
// ---------------------------------------------------------------------------

#[test]
fn spline_loop_area_is_exact_and_not_the_chord_polygon() {
    let points = closed_blob();
    let profile = spline_profile(points.clone());

    let area = profile_spline_area(&profile).expect("the closed spline loop is admitted");
    let area_vec = profile_spline_area_vector(&profile).expect("area vector");
    assert!(area_vec[2] > 0.0, "the outline is CCW: got {area_vec:?}");

    // Independent reference: composite Simpson, 1000 points per polynomial
    // span, on the reconstructed power basis.
    let spans = profile_spline_power_spans(&profile).expect("power spans");
    let mut signed = 0.0;
    for span in &spans {
        let (x, y) = (span[0], span[1]);
        let f =
            |u: f64| poly_eval(&x, u) * poly_deriv(&y, u) - poly_eval(&y, u) * poly_deriv(&x, u);
        signed += 0.5 * simpson(&f, 0.0, 1.0, 1000);
    }
    let rel = (area_vec[2] - signed).abs() / signed.abs().max(1.0e-300);
    assert!(
        rel < 1.0e-9,
        "the exact area moment must match the quadrature reference: {rel:e}"
    );

    // The falsifier: the chord polygon area is strictly different, so the old
    // flattening refusal would have been wrong.
    let chord = chord_area(&points);
    assert!(
        (area - chord).abs() > 1.0e-4,
        "the exact area {area} must differ strictly from the chord area {chord}"
    );
    assert!((area_vec[2] - area).abs() < 1.0e-12, "area is |area_vec|");
}

// ---------------------------------------------------------------------------
// (iii) A rational/weighted spline refuses the named case.
// ---------------------------------------------------------------------------

#[test]
fn rational_spline_refuses_typed() {
    let points = closed_blob();
    assert_eq!(profile_spline_guard(&points, None), Ok(()));
    let unit = vec![1.0; points.len()];
    assert_eq!(
        profile_spline_guard(&points, Some(unit.as_slice())),
        Ok(()),
        "all-unit weights are the polynomial carrier"
    );
    let mut weights = vec![1.0; points.len()];
    weights[3] = 0.5;
    assert_eq!(
        profile_spline_guard(&points, Some(weights.as_slice())),
        Err(ProfileSplineRefusal::RationalProfileSpline)
    );
}

// ---------------------------------------------------------------------------
// (iv) The door prism volume over a spline section vs an independent
// triangulated volume.
// ---------------------------------------------------------------------------

#[test]
fn spline_prism_volume_matches_independent_triangulation() {
    let profile = spline_profile(closed_blob());
    let height = 2.5;
    let exact = profile_prism_volume(&profile, height, false).expect("prism volume");

    let area_vec = profile_spline_area_vector(&profile).expect("area vector");
    let mag = v3_norm(area_vec);
    let normal = [area_vec[0] / mag, area_vec[1] / mag, area_vec[2] / mag];
    let spans = profile_spline_power_spans(&profile).expect("power spans");

    // A fine triangulation of the section from the reconstructed power basis
    // (independent of the closed-form moment): 4096 samples per span.
    let samples_per_span = 4096usize;
    let mut ring: Vec<[f64; 3]> = Vec::with_capacity(spans.len() * samples_per_span);
    for span in &spans {
        for k in 0..samples_per_span {
            let u = k as f64 / samples_per_span as f64;
            ring.push([
                poly_eval(&span[0], u),
                poly_eval(&span[1], u),
                poly_eval(&span[2], u),
            ]);
        }
    }
    let mut twice_area = 0.0;
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        twice_area += v3_dot(v3_cross(a, b), normal);
    }
    let triangulated = 0.5 * twice_area.abs() * height;

    let rel = (exact - triangulated).abs() / exact;
    assert!(
        rel < 1.0e-6,
        "the exact prism volume {exact} must match the triangulated {triangulated} ({rel:e})"
    );
}

// ---------------------------------------------------------------------------
// (v) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn spline_accumulator_is_deterministic() {
    let profile = spline_profile(closed_blob());
    let a1 = profile_spline_area(&profile).expect("area");
    let a2 = profile_spline_area(&profile).expect("area");
    assert_eq!(a1.to_bits(), a2.to_bits(), "bit-identical area");

    let v1 = profile_prism_volume(&profile, 2.0, true).expect("volume");
    let v2 = profile_prism_volume(&profile, 2.0, true).expect("volume");
    assert_eq!(v1.to_bits(), v2.to_bits(), "bit-identical prism volume");

    let b1 = profile_spline_bbox(&profile).expect("bbox");
    let b2 = profile_spline_bbox(&profile).expect("bbox");
    assert_eq!(b1, b2, "identical bbox");
}
