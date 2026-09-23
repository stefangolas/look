//! TOPO-PROBE-1 required suite — the P6 flux-formula sanity probe.
//!
//! MEASUREMENT ONLY. This suite drives the landed certified boolean-volume
//! solver (`certify_boolean_volume`) on manufactured bicubic fixtures and
//! checks that the certified brackets contain the analytically known values.
//! It changes no production code; the TOPO_PROBE instrumentation lives behind
//! the env flag in `bd_bridge.rs` / `probe_tub.rs`.
//!
//! `bd_bridge` is a private module of the `truck123d` library and `lib.rs` is
//! outside this packet's `write_allow`, so the suite compiles the crate's
//! module tree directly with `#[path]` (the LP-DIAG-4 / LP-TOPO-LOCAL-M12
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

#[path = "../src/probe_tub.rs"]
mod probe_tub;

pub use exceptions::{Refused, TruckError, Unresolved};
pub use marshal::ExceptionClass;

use bd_bridge::membership::{
    BooleanVolumeOptions, BooleanVolumeRefusal, ParamCell, cell_flux_bracket,
    certify_boolean_volume, certify_boolean_volume_rational,
};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// Degree-elevation machinery: represent every fixture face as a bicubic
// (degree 3 x 3) tensor-Bernstein patch over [0, 1]^2.
// ---------------------------------------------------------------------------

/// The 4 x 2 degree elevation matrix `E[i][p]` mapping a linear Bezier
/// `(1-t) a + t b` to its degree-3 Bernstein coefficients.
const E: [[f64; 2]; 4] = [
    [1.0, 0.0],
    [2.0 / 3.0, 1.0 / 3.0],
    [1.0 / 3.0, 2.0 / 3.0],
    [0.0, 1.0],
];

fn point(x: f64, y: f64, z: f64) -> [f64; 3] {
    [x, y, z]
}

/// The exact degree-elevated bicubic net of the bilinear patch with corners
/// `(c00, c10, c01, c11)` (u along the first edge, v along the second).
fn elevate(c00: [f64; 3], c10: [f64; 3], c01: [f64; 3], c11: [f64; 3]) -> Vec<Vec<[f64; 3]>> {
    let mut net = vec![vec![[0.0f64; 3]; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            for p in 0..2 {
                for q in 0..2 {
                    let corner = match (p, q) {
                        (0, 0) => c00,
                        (1, 0) => c10,
                        (0, 1) => c01,
                        _ => c11,
                    };
                    let w = E[i][p] * E[j][q];
                    for a in 0..3 {
                        net[i][j][a] += w * corner[a];
                    }
                }
            }
        }
    }
    net
}

fn face_row(
    c00: [f64; 3],
    c10: [f64; 3],
    c01: [f64; 3],
    c11: [f64; 3],
    orientation: f64,
) -> VolumeRow {
    VolumeRow {
        numerator: elevate(c00, c10, c01, c11),
        weights: vec![vec![1.0; 4]; 4],
        orientation,
    }
}

/// The six outward-oriented degree-elevated bicubic faces of an axis-aligned
/// box. The orientation sign is chosen so the parametrization normal
/// `X_u x X_v` points outward.
fn box_rows(x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> Vec<VolumeRow> {
    let p = point;
    vec![
        face_row(
            p(x0, y0, z0),
            p(x0, y1, z0),
            p(x1, y0, z0),
            p(x1, y1, z0),
            1.0,
        ),
        face_row(
            p(x0, y0, z1),
            p(x1, y0, z1),
            p(x0, y1, z1),
            p(x1, y1, z1),
            1.0,
        ),
        face_row(
            p(x0, y0, z0),
            p(x1, y0, z0),
            p(x0, y0, z1),
            p(x1, y0, z1),
            1.0,
        ),
        face_row(
            p(x0, y1, z0),
            p(x0, y1, z1),
            p(x1, y1, z0),
            p(x1, y1, z1),
            1.0,
        ),
        face_row(
            p(x0, y0, z0),
            p(x0, y0, z1),
            p(x0, y1, z0),
            p(x0, y1, z1),
            1.0,
        ),
        face_row(
            p(x1, y0, z0),
            p(x1, y1, z0),
            p(x1, y0, z1),
            p(x1, y1, z1),
            1.0,
        ),
    ]
}

fn unit_cell() -> ParamCell {
    ParamCell {
        u_lo: 0.0,
        u_hi: 1.0,
        v_lo: 0.0,
        v_hi: 1.0,
    }
}

/// The exact oriented patch flux sum of a closed 2-cycle (the analytic volume
/// when the faces are outward-oriented).
fn volume_of(rows: &[VolumeRow]) -> f64 {
    let cell = unit_cell();
    let mut sum = 0.0f64;
    for row in rows {
        let [lo, hi] = cell_flux_bracket(row, &cell).expect("a certified patch flux");
        sum += 0.5 * (lo + hi);
    }
    sum
}

fn options(relative_tolerance: f64) -> BooleanVolumeOptions {
    // The Amendment-1 bbox gate is orthogonal to the flux question: the P6
    // fixtures deliberately remove an axis extreme of A, which that
    // sufficient-condition gate refuses. It is disabled so the flux/cover
    // machinery under test is reached.
    BooleanVolumeOptions {
        relative_tolerance,
        max_depth: 8,
        max_cells: 2_000_000,
        enforce_bbox_certificate: false,
        ..Default::default()
    }
}

/// The tightest tolerance in the fallback ladder at which the solver returns
/// a certificate. The default 1e-4 refuses `RefinementBudgetExceeded` on the
/// free crossing flux; the ladder records the tightest bracket reachable.
fn certify_with_fallback(
    a: &[VolumeRow],
    b: &[VolumeRow],
) -> Result<(f64, f64, f64, f64, f64), BooleanVolumeRefusal> {
    let mut last = Err(BooleanVolumeRefusal::RefinementBudgetExceeded);
    for tol in [1.0e-2, 5.0e-2, 0.1, 0.25, 0.5, 1.0, 2.0] {
        match certify_boolean_volume(a, b, &options(tol)) {
            Ok(cert) => {
                return Ok((
                    cert.intersection_lo,
                    cert.intersection_hi,
                    cert.bracket_lo,
                    cert.bracket_hi,
                    tol,
                ));
            }
            Err(err) => last = Err(err),
        }
    }
    last
}

// ---------------------------------------------------------------------------
// Float de Casteljau restriction of a scalar cubic net (for the exact
// reference integral of the Test-2 top sheet).
// ---------------------------------------------------------------------------

fn split_1d(coeffs: &[f64], t: f64) -> (Vec<f64>, Vec<f64>) {
    let n = coeffs.len();
    let mut work = coeffs.to_vec();
    let mut left = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);
    left.push(work[0]);
    right.push(work[n - 1]);
    for k in 1..n {
        for i in 0..(n - k) {
            work[i] = work[i] * (1.0 - t) + work[i + 1] * t;
        }
        left.push(work[0]);
        right.push(work[n - 1 - k]);
    }
    right.reverse();
    (left, right)
}

fn restrict_1d(coeffs: &[f64], a: f64, b: f64) -> Vec<f64> {
    let (_, right) = split_1d(coeffs, a);
    let t = (b - a) / (1.0 - a);
    let (left, _) = split_1d(&right, t);
    left
}

fn restrict_grid(c: &[[f64; 4]; 4], a: f64, b: f64) -> [[f64; 4]; 4] {
    let mut tmp = [[0.0f64; 4]; 4];
    for i in 0..4 {
        let col: Vec<f64> = (0..4).map(|j| c[i][j]).collect();
        let rc = restrict_1d(&col, a, b);
        for j in 0..4 {
            tmp[i][j] = rc[j];
        }
    }
    let mut out = [[0.0f64; 4]; 4];
    for j in 0..4 {
        let row: Vec<f64> = (0..4).map(|i| tmp[i][j]).collect();
        let rr = restrict_1d(&row, a, b);
        for i in 0..4 {
            out[i][j] = rr[i];
        }
    }
    out
}

fn integral_unit(c: &[[f64; 4]; 4]) -> f64 {
    c.iter().flatten().sum::<f64>() / 16.0
}

/// The Test-2 tool: B = {(x,y,z): (x,y) in [-1,2]^2, -1 <= z <= h(x,y)} with
/// `h` the bicubic whose Bernstein coefficients over [-1,2]^2 are `c`.
fn graph_rows(c: &[[f64; 4]; 4]) -> Vec<VolumeRow> {
    let mut rows = Vec::new();

    // Top sheet z = h(x, y): the numerator net is [x_i, y_j, c_ij] with
    // x_i = i - 1, y_j = j - 1 (a linear map degree-elevated into degree 3).
    let mut top = vec![vec![[0.0f64; 3]; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            top[i][j] = [i as f64 - 1.0, j as f64 - 1.0, c[i][j]];
        }
    }
    rows.push(VolumeRow {
        numerator: top,
        weights: vec![vec![1.0; 4]; 4],
        orientation: 1.0,
    });

    // Bottom sheet z = -1.
    let mut bottom = vec![vec![[0.0f64; 3]; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            bottom[i][j] = [i as f64 - 1.0, j as f64 - 1.0, -1.0];
        }
    }
    rows.push(VolumeRow {
        numerator: bottom,
        weights: vec![vec![1.0; 4]; 4],
        orientation: -1.0,
    });

    // The four vertical walls: ruled between z = -1 and z = h on the edge.
    // `edge[i]` is the cubic-in-u Bernstein coefficient list of `h` along the
    // wall's horizontal edge; z is elevated from degree 1 to degree 3 in v.
    let wall = |fixed_axis: usize, fixed: f64, edge: [f64; 4], orientation: f64| -> VolumeRow {
        let mut net = vec![vec![[0.0f64; 3]; 4]; 4];
        for i in 0..4 {
            for k in 0..4 {
                let z = E[k][0] * (-1.0) + E[k][1] * edge[i];
                let horizontal = i as f64 - 1.0;
                net[i][k] = if fixed_axis == 0 {
                    [fixed, horizontal, z] // x fixed, y varies
                } else {
                    [horizontal, fixed, z] // y fixed, x varies
                };
            }
        }
        VolumeRow {
            numerator: net,
            weights: vec![vec![1.0; 4]; 4],
            orientation,
        }
    };

    let x0_edge = [c[0][0], c[0][1], c[0][2], c[0][3]];
    let x1_edge = [c[3][0], c[3][1], c[3][2], c[3][3]];
    let y0_edge = [c[0][0], c[1][0], c[2][0], c[3][0]];
    let y1_edge = [c[0][3], c[1][3], c[2][3], c[3][3]];

    rows.push(wall(0, -1.0, x0_edge, -1.0));
    rows.push(wall(0, 2.0, x1_edge, 1.0));
    rows.push(wall(1, -1.0, y0_edge, 1.0));
    rows.push(wall(1, 2.0, y1_edge, -1.0));

    rows
}

// ---------------------------------------------------------------------------
// P6 Test 1: A = unit cube, B = box [0.5,2] x [-1,2] x [-1,2].
// True V(A \ B) = 0.5.
// ---------------------------------------------------------------------------

#[test]
fn p6_test1_box_difference_contains_true_half_volume() {
    let a = box_rows(0.0, 1.0, 0.0, 1.0, 0.0, 1.0);
    let b = box_rows(0.5, 2.0, -1.0, 2.0, -1.0, 2.0);

    let va = volume_of(&a);
    assert!(
        (va - 1.0).abs() < 1.0e-9, // H-3
        "unit-cube flux sum must be 1.0, got {va}"
    );

    match certify_with_fallback(&a, &b) {
        Ok((_ilo, _ihi, lo, hi, tol)) => {
            assert!(
                lo <= 0.5 + 1.0e-9 && 0.5 <= hi + 1.0e-9, // H-3
                "P6 Test 1 bracket [{lo}, {hi}] must contain 0.5"
            );
            eprintln!("P6 Test 1 OK: bracket=[{lo}, {hi}] true=0.5 rel_tol={tol}");
        }
        Err(refusal) => {
            panic!("P6 Test 1 refused: {refusal:?}");
        }
    }
}

// ---------------------------------------------------------------------------
// P6 Test 2: A = unit cube, B the graph solid. True V(A n B) = integral of h
// over [0,1]^2 (computed exactly by restricting the Bernstein net), and
// V(A \ B) = 1 - that.
// ---------------------------------------------------------------------------

#[test]
fn p6_test2_graph_intersection_contains_true_volume() {
    // A non-trivial bicubic coefficient patch, all values in [0.30, 0.75].
    let c: [[f64; 4]; 4] = [
        [0.30, 0.40, 0.50, 0.60],
        [0.35, 0.45, 0.55, 0.65],
        [0.40, 0.50, 0.60, 0.70],
        [0.45, 0.55, 0.65, 0.75],
    ];
    let restricted = restrict_grid(&c, 1.0 / 3.0, 2.0 / 3.0);
    let true_intersection = integral_unit(&restricted);
    let true_difference = 1.0 - true_intersection;

    let a = box_rows(0.0, 1.0, 0.0, 1.0, 0.0, 1.0);
    let b = graph_rows(&c);

    let vb = volume_of(&b);
    assert!(vb.is_finite(), "graph-solid flux sum must be finite");

    match certify_with_fallback(&a, &b) {
        Ok((ilo, ihi, dlo, dhi, tol)) => {
            assert!(
                ilo <= true_intersection + 1.0e-8 && true_intersection <= ihi + 1.0e-8, // H-3
                "P6 Test 2 intersection bracket [{ilo}, {ihi}] must contain {true_intersection}"
            );
            assert!(
                dlo <= true_difference + 1.0e-8 && true_difference <= dhi + 1.0e-8, // H-3
                "P6 Test 2 difference bracket [{dlo}, {dhi}] must contain {true_difference}"
            );
            eprintln!(
                "P6 Test 2 OK: intersection=[{ilo}, {ihi}] true={true_intersection}; \
                 difference=[{dlo}, {dhi}] true={true_difference}; rel_tol={tol}"
            );
        }
        Err(refusal) => {
            panic!("P6 Test 2 refused: {refusal:?}");
        }
    }
}

// ---------------------------------------------------------------------------
// P6 Test 3: the rational two-sphere flux fixture (TOPO-P6-SPHERE).
//
// A and B are unit spheres with centres 1 apart, both on the z axis so the
// shared centre line is the revolution axis. The lathe arm's profile
// admission only records `Line`/`Spline` edges (no exact `Arc` carrier), so a
// circular-arc profile cannot be admitted there; the rows are authored
// DIRECTLY (route 2 of the packet). Each boundary is the exact rational
// tensor-Bernstein 2-cycle of a sphere of revolution: the angular circle and
// the profile semicircle are each split into rational quadratic (3-control)
// Bezier arcs, and the tensor product is the rational biquadratic patch with
// strictly positive weights:
//
//   X(i, j) = (r_j cos(theta_i), r_j sin(theta_i), z_j) + centre,
//   W(i, j) = Theta_i * w_j  (> 0),
//   A(i, j) = W(i, j) * X(i, j).
//
// The rational entry `certify_boolean_volume_rational` carries the certified
// positive weight channel (FHC-G1); the strict `certify_boolean_volume` would
// refuse these rows `RationalWeights` at parse time.
// ---------------------------------------------------------------------------

/// The exact rational quadratic arc control data `(euclidean controls, weights)`
/// on the unit circle over the angular interval `[a, b]` (radians): the middle
/// control is the tangent intersection `sec(half)` out, with weight
/// `cos(half)`. All weights are strictly positive for `|b - a| < pi`.
fn circle_arc(a: f64, b: f64) -> ([[f64; 2]; 3], [f64; 3]) {
    let half = 0.5 * (b - a);
    let mid = 0.5 * (a + b);
    let sec = 1.0 / half.cos();
    let controls = [
        [a.cos(), a.sin()],
        [sec * mid.cos(), sec * mid.sin()],
        [b.cos(), b.sin()],
    ];
    (controls, [1.0, half.cos(), 1.0])
}

/// The exact rational tensor-Bernstein boundary 2-cycle of a unit sphere
/// centred at `center`, revolved about the z axis: `na` angular arcs times
/// `np` profile-semicircle arcs of rational biquadratic patches. Every weight
/// is strictly positive.
fn rational_sphere_rows(center: [f64; 3], na: usize, np: usize) -> Vec<VolumeRow> {
    let mut rows = Vec::with_capacity(na * np);
    for a in 0..na {
        let lo = 2.0 * std::f64::consts::PI * a as f64 / na as f64;
        let hi = 2.0 * std::f64::consts::PI * (a + 1) as f64 / na as f64;
        let (ang, ang_w) = circle_arc(lo, hi);
        for p in 0..np {
            let phi_lo = -0.5 * std::f64::consts::PI + std::f64::consts::PI * p as f64 / np as f64;
            let phi_hi =
                -0.5 * std::f64::consts::PI + std::f64::consts::PI * (p + 1) as f64 / np as f64;
            let (prof, prof_w) = circle_arc(phi_lo, phi_hi);
            let mut numerator = vec![vec![[0.0f64; 3]; 3]; 3];
            let mut weights = vec![vec![0.0f64; 3]; 3];
            for i in 0..3 {
                for j in 0..3 {
                    let w = ang_w[i] * prof_w[j];
                    let r = prof[j][0];
                    let x = w * r * ang[i][0] + w * center[0];
                    let y = w * r * ang[i][1] + w * center[1];
                    let z = w * prof[j][1] + w * center[2];
                    numerator[i][j] = [x, y, z];
                    weights[i][j] = w;
                }
            }
            rows.push(VolumeRow {
                numerator,
                weights,
                orientation: 1.0,
            });
        }
    }
    rows
}

/// The certified flux bracket of a closed rational 2-cycle: the interval sum of
/// the per-patch `cell_flux_bracket` brackets (the analytic volume when the
/// rows are outward-oriented).
fn volume_bracket_of(rows: &[VolumeRow]) -> [f64; 2] {
    let cell = unit_cell();
    let mut lo = 0.0f64;
    let mut hi = 0.0f64;
    for row in rows {
        let [rlo, rhi] = cell_flux_bracket(row, &cell).expect("a certified patch flux");
        lo += rlo;
        hi += rhi;
    }
    [lo, hi]
}

/// The rational fallback ladder: the tightest tolerance in the ladder at which
/// `certify_boolean_volume_rational` certifies, with the certificate's
/// `(intersection_lo, intersection_hi, bracket_lo, bracket_hi, tolerance)`.
fn certify_spheres_with_fallback(
    a: &[VolumeRow],
    b: &[VolumeRow],
) -> Result<(f64, f64, f64, f64, f64), BooleanVolumeRefusal> {
    let mut last = Err(BooleanVolumeRefusal::RefinementBudgetExceeded);
    for tol in [1.0e-4, 1.0e-3, 1.0e-2, 5.0e-2, 0.1, 0.25, 0.5, 1.0, 2.0] {
        match certify_boolean_volume_rational(a, b, &options(tol)) {
            Ok(cert) => {
                return Ok((
                    cert.intersection_lo,
                    cert.intersection_hi,
                    cert.bracket_lo,
                    cert.bracket_hi,
                    tol,
                ));
            }
            Err(err) => last = Err(err),
        }
    }
    last
}

/// The two fixture spheres: A centred at the origin, B centred at `(0, 0, 1)`.
fn two_unit_spheres() -> (Vec<VolumeRow>, Vec<VolumeRow>) {
    let a = rational_sphere_rows([0.0, 0.0, 0.0], 8, 4);
    let b = rational_sphere_rows([0.0, 0.0, 1.0], 8, 4);
    (a, b)
}

#[test]
fn p6_sphere_volume_a_contains_4pi_over_3() {
    let (a, _b) = two_unit_spheres();
    let [lo, hi] = volume_bracket_of(&a);
    let true_va = 4.0 * std::f64::consts::PI / 3.0;
    assert!(
        lo <= true_va + 1.0e-9 && true_va <= hi + 1.0e-9, // H-3
        "V(A) bracket [{lo}, {hi}] must contain 4*pi/3 = {true_va}"
    );
    assert!(
        hi - lo <= 0.5,                                  // H-3
        "V(A) bracket width {} is not reasonably tight", // H-3
        hi - lo
    );
    eprintln!(
        "P6 Sphere V(A) OK: bracket=[{lo}, {hi}] width={} true={true_va}",
        hi - lo
    );
}

#[test]
fn p6_sphere_lens_contains_5pi_over_12() {
    let (a, b) = two_unit_spheres();
    let true_lens = 5.0 * std::f64::consts::PI / 12.0;
    match certify_spheres_with_fallback(&a, &b) {
        Ok((ilo, ihi, _dlo, _dhi, tol)) => {
            assert!(
                ilo <= true_lens + 1.0e-9 && true_lens <= ihi + 1.0e-9, // H-3
                "V(A n B) bracket [{ilo}, {ihi}] must contain 5*pi/12 = {true_lens}"
            );
            eprintln!(
                "P6 Sphere lens OK: bracket=[{ilo}, {ihi}] width={} true={true_lens} rel_tol={tol}",
                ihi - ilo
            );
        }
        Err(refusal) => {
            panic!("P6 Sphere lens refused: {refusal:?}");
        }
    }
}

#[test]
fn p6_sphere_cut_contains_11pi_over_12() {
    let (a, b) = two_unit_spheres();
    let true_cut = 11.0 * std::f64::consts::PI / 12.0;
    match certify_spheres_with_fallback(&a, &b) {
        Ok((_ilo, _ihi, lo, hi, tol)) => {
            assert!(
                lo <= true_cut + 1.0e-9 && true_cut <= hi + 1.0e-9, // H-3
                "V(A \\ B) bracket [{lo}, {hi}] must contain 11*pi/12 = {true_cut}"
            );
            eprintln!(
                "P6 Sphere cut OK: bracket=[{lo}, {hi}] width={} true={true_cut} rel_tol={tol}",
                hi - lo
            );
        }
        Err(refusal) => {
            panic!("P6 Sphere cut refused: {refusal:?}");
        }
    }
}

// ---------------------------------------------------------------------------
// Code-path citation: the divergence form must carry BOTH boundary families
// (the flux over dA inside B and the flux over dB inside A). This pins the
// `GlobalPatchTask` construction the report cites.
// ---------------------------------------------------------------------------

#[test]
fn p6_code_path_integrates_both_flux_families() {
    let source = include_str!("../src/bd_bridge.rs");
    assert!(source.contains("let mut tasks: Vec<GlobalPatchTask<'_>>"));
    assert!(
        source.contains("others: &b_parsed,"),
        "the A-family task must integrate A patches against B"
    );
    assert!(
        source.contains("others: &a_parsed,"),
        "the B-family task must integrate B patches against A"
    );
}

// ---------------------------------------------------------------------------
// P1/P2/P3/P7 probe driver (TOPO-PROBE-1).
//
// Ignored by default: it reads the production dump written by `TOPO_PROBE=1`
// (rows_a.txt / rows_b.txt / candidates.txt / options.txt). It is a pure
// measurement entry point and never feeds back into the pipeline.
// ---------------------------------------------------------------------------

#[test]
#[ignore = "TOPO-PROBE-1: reads the production dump; run with --ignored"]
fn topo_probe_p1_p2_p3() {
    let out = std::env::var("TOPO_PROBE_OUT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../probe_out/2026-09-23")
        });
    match probe_tub::run_probe(&out) {
        Ok(msg) => eprintln!("{msg}"),
        Err(err) => panic!("probe failed: {err}"),
    }
}
