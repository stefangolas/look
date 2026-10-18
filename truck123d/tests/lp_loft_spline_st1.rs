//! LP-LOFT-SPLINE-STATIONS-1 required suite -- loft x spline stations through
//! the landed atom engine.
//!
//! A spline station edge decomposes to the exact LP-ENV-SPLINE-1 polynomial
//! Bezier spans; each span contributes the polynomial atoms `t^p` (`w = 0`) to
//! the same ruled-patch moment integral the line/arc/ellipse carriers use
//! (LOFT-CARRIER-1). Spline stations therefore join the landed
//! common-substation refinement (LP-LOFT-MATCH-1/2) exactly -- a Bezier split
//! is a de Casteljau restriction and a refined Bezier-vs-trig pair is a
//! polynomial-vs-trig atom product. All landed line/arc/ellipse cells are
//! untouched and byte-identical.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-LOFT-CARRIER-1 /
//! LP-LOFT-MATCH-1 precedent).
//!
//! Fixtures:
//! (i)   a spline-station ruled moment matches the closed form `A0 h (k+1)/3`
//!       to 1e-12 relative;
//! (ii)  a spline-station stack's exact volume matches the closed form
//!       `A0 h (k^2+k+1)/3` and adaptive quadrature of the ruled surface to
//!       1e-9, and differs strictly from the chord-polygon estimate;
//! (iii) a mixed spline/arc stack refines (MATCH-1/2 1:1 correspondence) and
//!       integrates, asserted against an independent quadrature of the refined
//!       pairs;
//! (iv)  a rational-weighted spline refuses the typed `RationalProfileSpline`;
//! (v)   the landed polygon/circle/ellipse/arc loft cells are byte-identical and
//!       the landed mixed-structure refusals still fire;
//! (vi)  the spline loft arms are deterministic;
//! (vii) the ground-truth triangulated reference agrees within tolerance.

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
    LoftSegment, PartSpec, ProfileEdge, ProfileSplineRefusal, SolidSpec, TreeNode,
    loft_carrier_volume, loft_pair_side_moment, loft_refined_segments, loft_structure_mismatch,
    profile_spline_area, profile_spline_guard, segment_point, tree_facts,
};

const TAU: f64 = std::f64::consts::TAU;

// ---------------------------------------------------------------------------
// Linear algebra + quadrature helpers (deliberately independent of the landed
// closed-form engines).
// ---------------------------------------------------------------------------

fn v_sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn v_add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn v_scale(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn v_cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn v_dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn v_norm(a: [f64; 3]) -> f64 {
    v_dot(a, a).sqrt()
}

/// Adaptive Simpson quadrature (the independent reference integrator).
fn adaptive_simpson(f: &dyn Fn(f64) -> f64, a: f64, b: f64, tol: f64, depth: usize) -> f64 {
    fn rec(
        f: &dyn Fn(f64) -> f64,
        a: f64,
        b: f64,
        fa: f64,
        fm: f64,
        fb: f64,
        whole: f64,
        tol: f64,
        depth: usize,
    ) -> f64 {
        let m = 0.5 * (a + b);
        let lm = 0.5 * (a + m);
        let rm = 0.5 * (m + b);
        let flm = f(lm);
        let frm = f(rm);
        let left = (m - a) / 6.0 * (fa + 4.0 * flm + fm);
        let right = (b - m) / 6.0 * (fm + 4.0 * frm + fb);
        let delta = left + right - whole;
        if depth == 0 || delta.abs() <= 15.0 * tol {
            left + right + delta / 15.0
        } else {
            rec(f, a, m, fa, flm, fm, left, tol / 2.0, depth - 1)
                + rec(f, m, b, fm, frm, fb, right, tol / 2.0, depth - 1)
        }
    }
    let m = 0.5 * (a + b);
    let fa = f(a);
    let fb = f(b);
    let fm = f(m);
    let whole = (b - a) / 6.0 * (fa + 4.0 * fm + fb);
    rec(f, a, b, fa, fm, fb, whole, tol, depth)
}

/// The exact point of one landed segment at `t` (the engine's own evaluation,
/// used as the curve input to the independent reference integrals).
fn seg_point(seg: &LoftSegment, t: f64) -> [f64; 3] {
    segment_point(*seg, t)
}

/// The exact derivative of one landed segment at `t` (analytic, the test's own
/// mirror of the curve algebra).
fn seg_deriv(seg: &LoftSegment, t: f64) -> [f64; 3] {
    match seg {
        LoftSegment::Line { a, b } => v_sub(*b, *a),
        LoftSegment::Arc {
            radius,
            u,
            v,
            a0,
            a1,
            ..
        } => {
            let th = a0 + t * (a1 - a0);
            let w = a1 - a0;
            v_add(
                v_scale(*u, -w * radius * th.sin()),
                v_scale(*v, w * radius * th.cos()),
            )
        }
        LoftSegment::Ellipse {
            x_radius,
            y_radius,
            u,
            v,
            ..
        } => {
            let th = TAU * t;
            v_add(
                v_scale(*u, -TAU * x_radius * th.sin()),
                v_scale(*v, TAU * y_radius * th.cos()),
            )
        }
        LoftSegment::Bezier { control } => {
            let d0 = v_sub(control[1], control[0]);
            let d1 = v_sub(control[2], control[1]);
            let d2 = v_sub(control[3], control[2]);
            let mt = 1.0 - t;
            v_scale(
                v_add(
                    v_scale(d0, 3.0 * mt * mt),
                    v_add(v_scale(d1, 6.0 * mt * t), v_scale(d2, 3.0 * t * t)),
                ),
                1.0,
            )
        }
    }
}

/// The exact side moment sum of two 1:1 segment lists, integrated by adaptive
/// Simpson (the independent reference for the closed-form atom engine).
fn side_reference(a: &[LoftSegment], b: &[LoftSegment]) -> f64 {
    assert_eq!(a.len(), b.len());
    let mut total = 0.0;
    for i in 0..a.len() {
        let f = |t: f64| -> f64 {
            let c0 = seg_point(&a[i], t);
            let c1 = seg_point(&b[i], t);
            let c0p = seg_deriv(&a[i], t);
            let c1p = seg_deriv(&b[i], t);
            let d = v_sub(c1, c0);
            v_dot(c0, v_cross(c0p, d)) + 0.5 * v_dot(c0, v_cross(v_sub(c1p, c0p), d))
        };
        total += (1.0 / 3.0) * adaptive_simpson(&f, 0.0, 1.0, 1.0e-13, 30);
    }
    total
}

/// The exact area and unit normal of a closed segment loop by Green's theorem
/// (the independent cap reference).
fn section_area_normal(segs: &[LoftSegment]) -> (f64, [f64; 3]) {
    let mut av = [0.0f64; 3];
    for seg in segs {
        for i in 0..3 {
            let f = |t: f64| -> f64 { v_cross(seg_point(seg, t), seg_deriv(seg, t))[i] };
            av[i] += 0.5 * adaptive_simpson(&f, 0.0, 1.0, 1.0e-13, 30);
        }
    }
    let mag = v_norm(av);
    (mag, [av[0] / mag, av[1] / mag, av[2] / mag])
}

/// The exact ruled volume of an open two-section solid from the 1:1 refined
/// segments: the independent side quadrature plus the exact `(1/3) d A` caps.
fn ruled_volume_reference(a: &[LoftSegment], b: &[LoftSegment]) -> f64 {
    let side = side_reference(a, b);
    let (aa, na) = section_area_normal(a);
    let (ab, nb) = section_area_normal(b);
    let pa = seg_point(&a[0], 0.0);
    let pb = seg_point(&b[0], 0.0);
    let caps = -(1.0 / 3.0) * aa * v_dot(na, pa) + (1.0 / 3.0) * ab * v_dot(nb, pb);
    (side + caps).abs()
}

/// The independent triangulated volume of an open two-section ruled solid over
/// the 1:1 refined segments: a fine grid over the ruled side plus the two cap
/// fans, summed by the divergence theorem (the ground-truth lever).
fn triangulated_loft_volume(
    a: &[LoftSegment],
    b: &[LoftSegment],
    g_samples: usize,
    s_samples: usize,
) -> f64 {
    assert_eq!(a.len(), b.len());
    let n = a.len();
    let point = |g: f64, s: f64| -> [f64; 3] {
        let x = g * n as f64;
        let (index, t) = if x >= n as f64 {
            (0usize, 0.0)
        } else {
            let index = (x.floor() as usize).min(n - 1);
            (index, x - index as f64)
        };
        let pa = seg_point(&a[index], t);
        let pb = seg_point(&b[index], t);
        v_add(v_scale(pa, 1.0 - s), v_scale(pb, s))
    };
    let mut tris: Vec<[[f64; 3]; 3]> = Vec::new();
    for i in 0..g_samples {
        let g0 = i as f64 / g_samples as f64;
        let g1 = (i + 1) as f64 / g_samples as f64;
        for j in 0..s_samples {
            let s0 = j as f64 / s_samples as f64;
            let s1 = (j + 1) as f64 / s_samples as f64;
            let p00 = point(g0, s0);
            let p10 = point(g1, s0);
            let p11 = point(g1, s1);
            let p01 = point(g0, s1);
            tris.push([p00, p10, p11]);
            tris.push([p00, p11, p01]);
        }
    }
    let bottom: Vec<[f64; 3]> = (0..g_samples)
        .map(|i| point(i as f64 / g_samples as f64, 0.0))
        .collect();
    let top: Vec<[f64; 3]> = (0..g_samples)
        .map(|i| point(i as f64 / g_samples as f64, 1.0))
        .collect();
    for i in 1..g_samples - 1 {
        tris.push([bottom[0], bottom[i + 1], bottom[i]]);
        tris.push([top[0], top[i], top[i + 1]]);
    }
    let mut acc = 0.0;
    for tri in &tris {
        acc += v_dot(tri[0], v_cross(tri[1], tri[2]));
    }
    (acc / 6.0).abs()
}

/// The chord polygon area of a recorded planar `z = const` sample list.
fn chord_area(points: &[[f64; 3]]) -> f64 {
    let mut s = 0.0;
    for i in 0..points.len() {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        s += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * s.abs()
}

// ---------------------------------------------------------------------------
// Fixture builders.
// ---------------------------------------------------------------------------

/// A smooth closed spline outline (the LP-ENV-SPLINE-1 periodic shape), closed
/// on the first sample.
fn blob_points2() -> [[f64; 2]; 8] {
    [
        [1.00, 0.00],
        [0.55, 0.85],
        [-0.35, 0.95],
        [-0.95, 0.30],
        [-0.80, -0.70],
        [0.10, -1.00],
        [0.85, -0.60],
        [1.00, 0.00],
    ]
}

/// A single periodic spline station: the blob scaled about the origin in its
/// plane and placed at `z`.
fn spline_section(scale: f64, z: f64) -> Vec<ProfileEdge> {
    vec![ProfileEdge::Spline {
        points: blob_points2()
            .iter()
            .map(|p| [scale * p[0], scale * p[1], z])
            .collect(),
        net: None,
    }]
}

fn blob_points3() -> Vec<[f64; 3]> {
    blob_points2().iter().map(|p| [p[0], p[1], 0.0]).collect()
}

/// A circle recorded as four quarter arcs (a four-segment curved station).
fn circle4(z: f64, r: f64) -> Vec<ProfileEdge> {
    (0..4)
        .map(|k| ProfileEdge::Arc {
            center: [0.0, 0.0, z],
            radius: r,
            normal: [0.0, 0.0, 1.0],
            x_dir: [1.0, 0.0, 0.0],
            start_angle: 90.0 * k as f64,
            end_angle: 90.0 * (k + 1) as f64,
        })
        .collect()
}

fn line3(a: [f64; 3], b: [f64; 3]) -> ProfileEdge {
    ProfileEdge::Line { a, b }
}

fn square(z0: f64) -> Vec<ProfileEdge> {
    let pts = [
        [0.0, 0.0, z0],
        [1.0, 0.0, z0],
        [1.0, 1.0, z0],
        [0.0, 1.0, z0],
    ];
    (0..4).map(|i| line3(pts[i], pts[(i + 1) % 4])).collect()
}

fn circle_section(z: f64, r: f64) -> Vec<ProfileEdge> {
    vec![ProfileEdge::Circle {
        center: [0.0, 0.0, z],
        radius: r,
        normal: [0.0, 0.0, 1.0],
    }]
}

fn ellipse_section(z: f64, a: f64, b: f64) -> Vec<ProfileEdge> {
    vec![ProfileEdge::Ellipse {
        center: [0.0, 0.0, z],
        x_radius: a,
        y_radius: b,
        normal: [0.0, 0.0, 1.0],
        x_dir: [1.0, 0.0, 0.0],
    }]
}

fn rounded_section(z: f64, w: f64, hh: f64, r: f64) -> Vec<ProfileEdge> {
    let cx = w - r;
    let cy = hh - r;
    vec![
        ProfileEdge::Arc {
            center: [cx, -cy, z],
            radius: r,
            normal: [0.0, 0.0, 1.0],
            x_dir: [1.0, 0.0, 0.0],
            start_angle: 270.0,
            end_angle: 360.0,
        },
        line3([w, -cy, z], [w, cy, z]),
        ProfileEdge::Arc {
            center: [cx, cy, z],
            radius: r,
            normal: [0.0, 0.0, 1.0],
            x_dir: [1.0, 0.0, 0.0],
            start_angle: 0.0,
            end_angle: 90.0,
        },
        line3([cx, hh, z], [-cx, hh, z]),
        ProfileEdge::Arc {
            center: [-cx, cy, z],
            radius: r,
            normal: [0.0, 0.0, 1.0],
            x_dir: [1.0, 0.0, 0.0],
            start_angle: 90.0,
            end_angle: 180.0,
        },
        line3([-w, cy, z], [-w, -cy, z]),
        ProfileEdge::Arc {
            center: [-cx, -cy, z],
            radius: r,
            normal: [0.0, 0.0, 1.0],
            x_dir: [1.0, 0.0, 0.0],
            start_angle: 180.0,
            end_angle: 270.0,
        },
        line3([-cx, -hh, z], [cx, -hh, z]),
    ]
}

fn part_tree(solid: SolidSpec) -> TreeNode {
    TreeNode::Part {
        part: PartSpec {
            solid,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            rz: 0.0,
            rotation: None,
            mirror: None,
            label: None,
            color: None,
        },
    }
}

fn loft_tree(sections: Vec<Vec<ProfileEdge>>) -> TreeNode {
    part_tree(SolidSpec::Loft {
        sections,
        closed: false,
        reconcile: true,
    })
}

// ---------------------------------------------------------------------------
// (i) The spline-station ruled moment matches the closed form.
// ---------------------------------------------------------------------------

#[test]
fn spline_station_ruled_moment_matches_closed_form() {
    // Two similar-scaled, coaxial, parallel spline stations: c1 = k c0 + h zhat.
    // The ruled side moment is exactly A0 h (k + 1) / 3 (the landed derivation,
    // valid for any closed planar curve under a similar scaling).
    let (k, h) = (2.0, 4.0);
    let low = spline_section(1.0, 0.0);
    let high = spline_section(k, h);
    let area0 = profile_spline_area(&low).expect("the spline station area");

    let moment = loft_pair_side_moment(&low, &high).expect("a spline pair is admitted");
    let closed = area0 * h * (k + 1.0) / 3.0;
    assert!(
        (moment - closed).abs() / closed.abs() < 1.0e-12,
        "the exact spline-pair moment {moment} must match the closed form {closed}"
    );

    // The independent quadrature of the exact reconstructed curve agrees.
    let refined = loft_refined_segments(&[low.clone(), high.clone()]).expect("refined");
    let reference = side_reference(&refined[0], &refined[1]);
    assert!(
        (moment - reference).abs() / reference.abs() < 1.0e-9,
        "the exact moment {moment} must match the quadrature reference {reference}"
    );
}

// ---------------------------------------------------------------------------
// (ii) The spline stack volume matches the closed form and adaptive quadrature
// and differs strictly from the chord polygon.
// ---------------------------------------------------------------------------

#[test]
fn spline_stack_volume_is_exact_and_not_the_chord_polygon() {
    let (k, h) = (2.0, 4.0);
    let low = spline_section(1.0, 0.0);
    let high = spline_section(k, h);
    let stack = vec![low.clone(), high.clone()];
    let area0 = profile_spline_area(&low).expect("area");

    let exact = loft_carrier_volume(&stack, false).expect("the spline stack is admitted");
    let closed = area0 * h * (k * k + k + 1.0) / 3.0;
    assert!(
        (exact - closed).abs() / closed < 1.0e-12,
        "the exact spline volume {exact} must match the closed form {closed}"
    );

    // The independent adaptive-quadrature reference of the ruled surface.
    let refined = loft_refined_segments(&stack).expect("refined");
    let reference = ruled_volume_reference(&refined[0], &refined[1]);
    assert!(
        (exact - reference).abs() / reference.abs() < 1.0e-9,
        "the exact volume {exact} must match the adaptive-quadrature reference {reference}"
    );

    // The falsifier: the chord/sample-polygon estimate is strictly different.
    let chord0 = chord_area(&blob_points3());
    let chord = chord0 * h * (k * k + k + 1.0) / 3.0;
    assert!(
        (exact - chord).abs() > 1.0e-4,
        "the exact volume {exact} must differ from the chord volume {chord}"
    );

    // The executor path routes the spline stack through the same exact arm.
    let facts = tree_facts(&loft_tree(stack)).expect("the executor measures the spline loft");
    assert_eq!(exact.to_bits(), facts.volume.to_bits());
}

// ---------------------------------------------------------------------------
// (iii) A mixed spline/arc stack refines and integrates (MATCH-1/2 asserted).
// ---------------------------------------------------------------------------

#[test]
fn mixed_spline_arc_stack_refines_and_integrates() {
    let spline = spline_section(1.0, 0.0);
    let arcs = circle4(4.0, 1.5);
    let stack = vec![spline.clone(), arcs.clone()];

    // The recorded counts differ; the common substation refines both to the
    // same segment count (a strict refinement).
    let refined = loft_refined_segments(&stack).expect("the mixed stack refines");
    assert_eq!(refined[0].len(), refined[1].len(), "1:1 refined segments");
    assert!(
        refined[0].len() > arcs.len(),
        "the substation strictly refines"
    );

    // The correspondence interacts with the landed MATCH-1/2 refinement: at
    // least one refined pair is polynomial Bezier vs trig arc.
    let mixed = refined[0].iter().zip(refined[1].iter()).any(|(x, y)| {
        matches!(x, LoftSegment::Bezier { .. }) && matches!(y, LoftSegment::Arc { .. })
    });
    assert!(mixed, "the fixture must exercise a polynomial-vs-trig pair");

    // The refined pairing integrates exactly: the landed closed-form arm
    // matches the independent quadrature of the same refined pairs.
    let exact = loft_carrier_volume(&stack, false).expect("the mixed stack is admitted");
    let reference = ruled_volume_reference(&refined[0], &refined[1]);
    assert!(
        (exact - reference).abs() / reference.abs() < 1.0e-9,
        "the exact mixed volume {exact} must match the quadrature reference {reference}"
    );

    let side = loft_pair_side_moment(&spline, &arcs).expect("the mixed pair moment");
    let side_reference = side_reference(&refined[0], &refined[1]);
    assert!(
        (side - side_reference).abs() / side_reference.abs() < 1.0e-9,
        "the exact mixed side moment {side} must match the reference {side_reference}"
    );
}

// ---------------------------------------------------------------------------
// (iv) A rational/weighted spline refuses the named case.
// ---------------------------------------------------------------------------

#[test]
fn rational_spline_refuses_typed() {
    let points = blob_points3();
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
// (v) The landed cells are byte-identical and the landed refusals still fire.
// ---------------------------------------------------------------------------

#[test]
fn landed_cells_are_byte_identical() {
    // The landed polygon cell: the unit square loft is exactly 5.
    let polygon = vec![square(0.0), square(5.0)];
    let volume = loft_carrier_volume(&polygon, false).expect("line loft");
    assert_eq!(volume.to_bits(), 5.0f64.to_bits());
    let facts = tree_facts(&loft_tree(polygon)).expect("executor line loft");
    assert_eq!(volume.to_bits(), facts.volume.to_bits());

    // The landed circle cell.
    let circles = vec![circle_section(0.0, 2.0), circle_section(10.0, 2.0)];
    let circle = loft_carrier_volume(&circles, false).expect("circle loft");
    let facts = tree_facts(&loft_tree(circles)).expect("executor circle loft");
    assert_eq!(circle.to_bits(), facts.volume.to_bits());

    // The landed ellipse cell.
    let ellipses = vec![
        ellipse_section(0.0, 2.0, 1.0),
        ellipse_section(5.0, 4.0, 2.0),
    ];
    let ellipse = loft_carrier_volume(&ellipses, false).expect("ellipse loft");
    let facts = tree_facts(&loft_tree(ellipses)).expect("executor ellipse loft");
    assert_eq!(ellipse.to_bits(), facts.volume.to_bits());

    // The landed line+arc cell.
    let arcs = vec![
        rounded_section(0.0, 2.0, 1.5, 0.5),
        rounded_section(4.0, 2.0, 1.5, 0.5),
    ];
    let rounded = loft_carrier_volume(&arcs, false).expect("line+arc loft");
    let facts = tree_facts(&loft_tree(arcs)).expect("executor line+arc loft");
    assert_eq!(rounded.to_bits(), facts.volume.to_bits());

    // The landed mixed-structure refusals still fire (the scope guard).
    assert_eq!(
        loft_structure_mismatch(&[square(0.0), spline_section(1.0, 0.0)]),
        Err(bd_bridge::LoftRefusal::LoftSectionMismatch)
    );
    assert_eq!(
        loft_structure_mismatch(&[ellipse_section(0.0, 1.0, 1.0), circle4(1.0, 1.0)]),
        Err(bd_bridge::LoftRefusal::LoftSectionMismatch)
    );
    assert!(loft_carrier_volume(&[square(0.0), square(0.0)], false).is_ok());
}

// ---------------------------------------------------------------------------
// (vi) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn spline_loft_arms_are_deterministic() {
    let stack = vec![spline_section(1.0, 0.0), spline_section(2.0, 4.0)];
    let v1 = loft_carrier_volume(&stack, false).expect("first");
    let v2 = loft_carrier_volume(&stack, false).expect("second");
    assert_eq!(v1.to_bits(), v2.to_bits(), "bit-identical spline volume");

    let mixed = vec![spline_section(1.0, 0.0), circle4(4.0, 1.5)];
    let m1 = loft_carrier_volume(&mixed, false).expect("mixed first");
    let m2 = loft_carrier_volume(&mixed, false).expect("mixed second");
    assert_eq!(m1.to_bits(), m2.to_bits(), "bit-identical mixed volume");

    let r1 = loft_refined_segments(&mixed).expect("refined");
    let r2 = loft_refined_segments(&mixed).expect("refined again");
    assert_eq!(r1[0].len(), r2[0].len());
    assert_eq!(r1[1].len(), r2[1].len());
    for (x, y) in r1[0].iter().zip(r2[0].iter()) {
        assert_eq!(
            seg_point(x, 0.5),
            seg_point(y, 0.5),
            "the refined spline station is deterministic"
        );
    }
}

// ---------------------------------------------------------------------------
// (vii) The ground-truth triangulated reference agrees within tolerance.
// ---------------------------------------------------------------------------

#[test]
fn spline_loft_matches_triangulated_ground_truth() {
    // A pure spline station stack.
    let stack = vec![spline_section(1.0, 0.0), spline_section(2.0, 4.0)];
    let refined = loft_refined_segments(&stack).expect("refined");
    let exact = loft_carrier_volume(&stack, false).expect("the spline stack is admitted");
    let tri = triangulated_loft_volume(&refined[0], &refined[1], 512, 64);
    let rel = (exact - tri).abs() / tri.abs();
    assert!(
        rel < 1.0e-2,
        "the exact spline volume {exact} must match the triangulated {tri} ({rel:e})"
    );

    // A mixed spline/arc stack.
    let mixed = vec![spline_section(1.0, 0.0), circle4(4.0, 1.5)];
    let refined = loft_refined_segments(&mixed).expect("refined");
    let exact = loft_carrier_volume(&mixed, false).expect("the mixed stack is admitted");
    let tri = triangulated_loft_volume(&refined[0], &refined[1], 512, 64);
    let rel = (exact - tri).abs() / tri.abs();
    assert!(
        rel < 1.0e-2,
        "the exact mixed volume {exact} must match the triangulated {tri} ({rel:e})"
    );
}
