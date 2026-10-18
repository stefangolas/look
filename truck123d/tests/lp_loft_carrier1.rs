//! LP-LOFT-CARRIER-1 required suite -- the exact ruled-loft moments for
//! ellipse and line+arc sections, and the un-refused loft gate.
//!
//! The ruled side patch between corresponding conic segments is integrated in
//! closed form (the trig-atom engine) and the end caps keep the landed
//! `(1/3) d A` divergence moment. A stack whose section curvature structure
//! does not match refuses typed with the named `LoftSectionMismatch` case and
//! is never tessellated to force a match.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-ENV-SPLINE-1
//! precedent).
//!
//! Fixtures:
//! (i)   an ellipse-pair ruled moment matches the closed form to 1e-12;
//! (ii)  an ellipse-section stack's exact volume matches adaptive quadrature
//!       of the ruled surface to 1e-9 AND differs from the chord polygon;
//! (iii) a line+arc stack (the monocoque class) does likewise;
//! (iv)  unmatched section structures refuse typed `LoftSectionMismatch`;
//! (v)   polygon/circle loft volumes are byte-identical to the landed path;
//! (vi)  determinism.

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
    LoftRefusal, PartSpec, ProfileEdge, SolidSpec, TreeNode, loft_carrier_volume,
    loft_pair_side_moment, loft_structure_mismatch,
};

const TAU: f64 = std::f64::consts::TAU;

// ---------------------------------------------------------------------------
// Linear algebra helpers (deliberately independent of the landed kernels)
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

fn v_normalize(a: [f64; 3]) -> [f64; 3] {
    let m = v_norm(a);
    [a[0] / m, a[1] / m, a[2] / m]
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

// ---------------------------------------------------------------------------
// The test's own exact-segment mirror of a recorded profile.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum Seg {
    Line {
        a: [f64; 3],
        b: [f64; 3],
    },
    Arc {
        center: [f64; 3],
        radius: f64,
        u: [f64; 3],
        v: [f64; 3],
        a0: f64,
        a1: f64,
    },
    Ellipse {
        center: [f64; 3],
        xr: f64,
        yr: f64,
        u: [f64; 3],
        v: [f64; 3],
    },
}

fn conic_uv(normal: [f64; 3], x_dir: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let n = v_normalize(normal);
    let u0 = v_normalize(x_dir);
    let d = v_dot(u0, n);
    let u = v_normalize(v_sub(u0, v_scale(n, d)));
    (u, v_cross(n, u))
}

fn parse(profile: &[ProfileEdge]) -> Vec<Seg> {
    profile
        .iter()
        .map(|edge| match edge {
            ProfileEdge::Line { a, b } => Seg::Line { a: *a, b: *b },
            ProfileEdge::Arc {
                center,
                radius,
                normal,
                x_dir,
                start_angle,
                end_angle,
            } => {
                let (u, v) = conic_uv(*normal, *x_dir);
                let a0 = start_angle.to_radians();
                let mut a1 = end_angle.to_radians();
                while a1 < a0 {
                    a1 += TAU;
                }
                Seg::Arc {
                    center: *center,
                    radius: *radius,
                    u,
                    v,
                    a0,
                    a1,
                }
            }
            ProfileEdge::Ellipse {
                center,
                x_radius,
                y_radius,
                normal,
                x_dir,
            } => {
                let (u, v) = conic_uv(*normal, *x_dir);
                Seg::Ellipse {
                    center: *center,
                    xr: *x_radius,
                    yr: *y_radius,
                    u,
                    v,
                }
            }
            ProfileEdge::Circle { .. } | ProfileEdge::Spline { .. } => {
                unreachable!("the exactness fixtures use line/arc/ellipse sections")
            }
        })
        .collect()
}

fn seg_point(seg: Seg, t: f64) -> [f64; 3] {
    match seg {
        Seg::Line { a, b } => v_add(a, v_scale(v_sub(b, a), t)),
        Seg::Arc {
            center,
            radius,
            u,
            v,
            a0,
            a1,
        } => {
            let th = a0 + t * (a1 - a0);
            v_add(
                center,
                v_add(v_scale(u, radius * th.cos()), v_scale(v, radius * th.sin())),
            )
        }
        Seg::Ellipse {
            center,
            xr,
            yr,
            u,
            v,
        } => {
            let th = TAU * t;
            v_add(
                center,
                v_add(v_scale(u, xr * th.cos()), v_scale(v, yr * th.sin())),
            )
        }
    }
}

fn seg_deriv(seg: Seg, t: f64) -> [f64; 3] {
    match seg {
        Seg::Line { a, b } => v_sub(b, a),
        Seg::Arc {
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
                v_scale(u, -w * radius * th.sin()),
                v_scale(v, w * radius * th.cos()),
            )
        }
        Seg::Ellipse { xr, yr, u, v, .. } => {
            let th = TAU * t;
            v_add(
                v_scale(u, -TAU * xr * th.sin()),
                v_scale(v, TAU * yr * th.cos()),
            )
        }
    }
}

/// The exact ruled side moment of one matched segment pair by 2-D adaptive
/// Simpson of `X.(X_t x X_s)` (the independent reference).
fn pair_side_reference(a: Seg, b: Seg) -> f64 {
    let inner = |t: f64| -> f64 {
        let c0 = seg_point(a, t);
        let c1 = seg_point(b, t);
        let c0p = seg_deriv(a, t);
        let c1p = seg_deriv(b, t);
        let d = v_sub(c1, c0);
        let g = |s: f64| -> f64 {
            let x = v_add(v_scale(c0, 1.0 - s), v_scale(c1, s));
            let xt = v_add(v_scale(c0p, 1.0 - s), v_scale(c1p, s));
            v_dot(x, v_cross(xt, d))
        };
        adaptive_simpson(&g, 0.0, 1.0, 1.0e-13, 30)
    };
    (1.0 / 3.0) * adaptive_simpson(&inner, 0.0, 1.0, 1.0e-12, 30)
}

fn side_reference(a: &[Seg], b: &[Seg]) -> f64 {
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| pair_side_reference(*x, *y))
        .sum()
}

/// The exact section plane offset/area and orientation from the test's own
/// Green's-theorem quadrature: `(area, normal)`.
fn section_area_normal(segs: &[Seg]) -> (f64, [f64; 3]) {
    let mut av = [0.0f64; 3];
    for seg in segs {
        for i in 0..3 {
            let f = |t: f64| -> f64 { v_cross(seg_point(*seg, t), seg_deriv(*seg, t))[i] };
            av[i] += 0.5 * adaptive_simpson(&f, 0.0, 1.0, 1.0e-12, 30);
        }
    }
    let mag = v_norm(av);
    (mag, [av[0] / mag, av[1] / mag, av[2] / mag])
}

fn section_plane_offset(segs: &[Seg]) -> f64 {
    let (_, n) = section_area_normal(segs);
    v_dot(n, seg_point(segs[0], 0.0))
}

/// The reference volume of an open two-section ruled solid: side quadrature
/// plus the exact `(1/3) d A` end caps.
fn ruled_volume_reference(a: &[ProfileEdge], b: &[ProfileEdge]) -> f64 {
    let (sa, sb) = (parse(a), parse(b));
    let side = side_reference(&sa, &sb);
    let (aa, _) = section_area_normal(&sa);
    let (ab, _) = section_area_normal(&sb);
    let caps = -(1.0 / 3.0) * aa * section_plane_offset(&sa)
        + (1.0 / 3.0) * ab * section_plane_offset(&sb);
    (side + caps).abs()
}

// ---------------------------------------------------------------------------
// Fixture builders.
// ---------------------------------------------------------------------------

fn ellipse_section(z: f64, a: f64, b: f64) -> Vec<ProfileEdge> {
    vec![ProfileEdge::Ellipse {
        center: [0.0, 0.0, z],
        x_radius: a,
        y_radius: b,
        normal: [0.0, 0.0, 1.0],
        x_dir: [1.0, 0.0, 0.0],
    }]
}

fn line3(a: [f64; 3], b: [f64; 3]) -> ProfileEdge {
    ProfileEdge::Line { a, b }
}

#[allow(clippy::too_many_arguments)]
fn arc_edge(z: f64, cx: f64, cy: f64, r: f64, s: f64, e: f64) -> ProfileEdge {
    ProfileEdge::Arc {
        center: [cx, cy, z],
        radius: r,
        normal: [0.0, 0.0, 1.0],
        x_dir: [1.0, 0.0, 0.0],
        start_angle: s,
        end_angle: e,
    }
}

/// A CCW rounded rectangle (4 lines + 4 quarter arcs) scaled by `scale` and
/// placed at `z`.
fn rounded_section(z: f64, scale: f64, w: f64, hh: f64, r: f64) -> Vec<ProfileEdge> {
    let w = w * scale;
    let hh = hh * scale;
    let r = r * scale;
    let cx = w - r;
    let cy = hh - r;
    vec![
        arc_edge(z, cx, -cy, r, 270.0, 360.0),
        line3([w, -cy, z], [w, cy, z]),
        arc_edge(z, cx, cy, r, 0.0, 90.0),
        line3([cx, hh, z], [-cx, hh, z]),
        arc_edge(z, -cx, cy, r, 90.0, 180.0),
        line3([-w, cy, z], [-w, -cy, z]),
        arc_edge(z, -cx, -cy, r, 180.0, 270.0),
        line3([-cx, -hh, z], [cx, -hh, z]),
    ]
}

fn rounded_area(w: f64, hh: f64, r: f64) -> f64 {
    4.0 * w * hh - (4.0 - std::f64::consts::PI) * r * r
}

/// The landed polygon loft fixture: a CCW unit square in the `z = z0` plane.
fn square(z0: f64) -> Vec<ProfileEdge> {
    let pts = [
        [0.0, 0.0, z0],
        [1.0, 0.0, z0],
        [1.0, 1.0, z0],
        [0.0, 1.0, z0],
    ];
    (0..4).map(|i| line3(pts[i], pts[(i + 1) % 4])).collect()
}

fn circle_section(z: f64, radius: f64) -> Vec<ProfileEdge> {
    vec![ProfileEdge::Circle {
        center: [0.0, 0.0, z],
        radius,
        normal: [0.0, 0.0, 1.0],
    }]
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

/// The inscribed chord polygon area of the test's own segment ring.
fn chord_area(segs: &[Seg], chords_per_curve: usize) -> f64 {
    let mut ring: Vec<[f64; 2]> = Vec::new();
    for seg in segs {
        let n = if matches!(seg, Seg::Line { .. }) {
            1
        } else {
            chords_per_curve
        };
        for k in 0..n {
            let p = seg_point(*seg, k as f64 / n as f64);
            ring.push([p[0], p[1]]);
        }
    }
    let mut s = 0.0;
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        s += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * s.abs()
}

// ---------------------------------------------------------------------------
// (i) The ellipse-pair ruled moment matches the closed form to 1e-12.
// ---------------------------------------------------------------------------

#[test]
fn ellipse_pair_ruled_moment_matches_closed_form() {
    // Two coaxial, similarly scaled, parallel ellipses about a common centre:
    // c1 = k c0 + h zhat. The ruled side moment is exactly
    //   M = pi a0 b0 h (k + 1) / 3.
    let a0 = 2.0;
    let b0 = 1.0;
    let k = 3.0;
    let h = 5.0;
    let section0 = ellipse_section(0.0, a0, b0);
    let section1 = ellipse_section(h, k * a0, k * b0);
    let moment = loft_pair_side_moment(&section0, &section1).expect("an ellipse pair is admitted");
    let closed = std::f64::consts::PI * a0 * b0 * h * (k + 1.0) / 3.0;
    let rel = (moment - closed).abs() / closed.abs();
    assert!(
        rel < 1.0e-12,
        "the exact ellipse-pair moment {moment} must match the closed form {closed} ({rel:e})"
    );
}

// ---------------------------------------------------------------------------
// (ii) The ellipse-section stack's exact volume vs adaptive quadrature and the
// chord polygon (the flattening falsifier).
// ---------------------------------------------------------------------------

#[test]
fn ellipse_stack_volume_is_exact_and_not_the_chord_polygon() {
    let a0 = 2.0;
    let b0 = 1.0;
    let k = 2.0;
    let h = 5.0;
    let sections = vec![
        ellipse_section(0.0, a0, b0),
        ellipse_section(h, k * a0, k * b0),
    ];

    let exact = loft_carrier_volume(&sections, false).expect("the ellipse stack is admitted");
    let closed = std::f64::consts::PI * a0 * b0 * h * (k * k + k + 1.0) / 3.0;
    assert!(
        (exact - closed).abs() / closed < 1.0e-12,
        "the exact ellipse volume {exact} must match the closed form {closed}"
    );

    let reference = ruled_volume_reference(&sections[0], &sections[1]);
    let rel = (exact - reference).abs() / reference.abs();
    assert!(
        rel < 1.0e-9,
        "the exact volume {exact} must match the adaptive-quadrature reference {reference} ({rel:e})"
    );

    // The falsifier: the chord polygon's loft volume is strictly different from
    // the exact quadratic section.
    let chord0 = chord_area(&parse(&sections[0]), 16);
    let chord = chord0 * h * (k * k + k + 1.0) / 3.0;
    assert!(
        (exact - chord).abs() > 1.0e-4,
        "the exact volume {exact} must differ from the chord volume {chord}"
    );
}

// ---------------------------------------------------------------------------
// (iii) The line+arc stack (the monocoque class) likewise.
// ---------------------------------------------------------------------------

#[test]
fn line_arc_stack_volume_is_exact_and_not_the_chord_polygon() {
    let (w, hh, r) = (2.0, 1.5, 0.5);
    let a0 = rounded_area(w, hh, r);
    let k = 2.0;
    let h = 4.0;
    let sections = vec![
        rounded_section(0.0, 1.0, w, hh, r),
        rounded_section(h, k, w, hh, r),
    ];

    let exact = loft_carrier_volume(&sections, false).expect("the line+arc stack is admitted");
    let closed = a0 * h * (k * k + k + 1.0) / 3.0;
    assert!(
        (exact - closed).abs() / closed < 1.0e-12,
        "the exact line+arc volume {exact} must match the closed form {closed}"
    );

    let reference = ruled_volume_reference(&sections[0], &sections[1]);
    let rel = (exact - reference).abs() / reference.abs();
    assert!(
        rel < 1.0e-9,
        "the exact volume {exact} must match the adaptive-quadrature reference {reference} ({rel:e})"
    );

    let chord0 = chord_area(&parse(&sections[0]), 8);
    let chord = chord0 * h * (k * k + k + 1.0) / 3.0;
    assert!(
        (exact - chord).abs() > 1.0e-4,
        "the exact volume {exact} must differ from the chord volume {chord}"
    );
}

// ---------------------------------------------------------------------------
// (iv) Unmatched section structures refuse typed `LoftSectionMismatch`.
// ---------------------------------------------------------------------------

#[test]
fn unmatched_section_structures_refuse_typed() {
    // Different section kinds (polygon vs ellipse) never match.
    let mixed = vec![square(0.0), ellipse_section(1.0, 1.0, 1.0)];
    assert_eq!(
        loft_structure_mismatch(&mixed),
        Err(LoftRefusal::LoftSectionMismatch)
    );

    // A curved section whose edge-kind sequence is shifted relative to the
    // first never matches.
    let mut shifted = rounded_section(1.0, 1.0, 2.0, 1.5, 0.5);
    shifted.rotate_left(1);
    let mismatched = vec![rounded_section(0.0, 1.0, 2.0, 1.5, 0.5), shifted];
    assert_eq!(
        loft_structure_mismatch(&mismatched),
        Err(LoftRefusal::LoftSectionMismatch)
    );

    // LP-LOFT-SPLINE-STATIONS-1: a pure polynomial-spline stack now carries an
    // exact per-segment (Bezier) carrier and matches; a polygon station mixed
    // with a spline station still refuses (no common substation).
    let spline = vec![ProfileEdge::Spline {
        points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]],
        net: None,
    }];
    assert_eq!(
        loft_structure_mismatch(&[spline.clone(), spline.clone()]),
        Ok(())
    );
    assert_eq!(
        loft_structure_mismatch(&[square(0.0), spline]),
        Err(LoftRefusal::LoftSectionMismatch)
    );

    // The matched stacks are admitted.
    assert_eq!(loft_structure_mismatch(&[square(0.0), square(5.0)]), Ok(()));
    assert_eq!(
        loft_structure_mismatch(&[circle_section(0.0, 1.0), circle_section(5.0, 1.0)]),
        Ok(())
    );
    assert_eq!(
        loft_structure_mismatch(&[
            ellipse_section(0.0, 2.0, 1.0),
            ellipse_section(5.0, 3.0, 2.0)
        ]),
        Ok(())
    );
    assert_eq!(
        loft_structure_mismatch(&[
            rounded_section(0.0, 1.0, 2.0, 1.5, 0.5),
            rounded_section(5.0, 1.0, 2.0, 1.5, 0.5),
        ]),
        Ok(())
    );
}

// ---------------------------------------------------------------------------
// (v) Polygon/circle loft volumes remain byte-identical to the landed path.
// ---------------------------------------------------------------------------

#[test]
fn polygon_and_circle_loft_volumes_are_byte_identical() {
    // The landed line-section value is exactly 5.0 (1 x 1 x 5).
    let polygon = vec![square(0.0), square(5.0)];
    let volume = loft_carrier_volume(&polygon, false).expect("the line loft is admitted");
    assert_eq!(volume.to_bits(), 5.0f64.to_bits());
    let facts = bd_bridge::tree_facts(&part_tree(SolidSpec::Loft {
        sections: polygon.clone(),
        closed: false,
        reconcile: true,
    }))
    .expect("the executor measures the line loft");
    assert_eq!(volume.to_bits(), facts.volume.to_bits());

    // The circle arm stays the landed analytic trig quadrature.
    let circles = vec![circle_section(0.0, 2.0), circle_section(10.0, 2.0)];
    let volume = loft_carrier_volume(&circles, false).expect("the circle loft is admitted");
    let facts = bd_bridge::tree_facts(&part_tree(SolidSpec::Loft {
        sections: circles,
        closed: false,
        reconcile: true,
    }))
    .expect("the executor measures the circle loft");
    assert_eq!(volume.to_bits(), facts.volume.to_bits());
    let expected = std::f64::consts::PI * 4.0 * 10.0;
    assert!((volume - expected).abs() / expected < 1.0e-12);
}

// ---------------------------------------------------------------------------
// (vi) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn conic_loft_arms_are_deterministic() {
    let ellipse = vec![
        ellipse_section(0.0, 2.0, 1.0),
        ellipse_section(5.0, 4.0, 2.0),
    ];
    let e1 = loft_carrier_volume(&ellipse, false).expect("ellipse");
    let e2 = loft_carrier_volume(&ellipse, false).expect("ellipse again");
    assert_eq!(e1.to_bits(), e2.to_bits(), "bit-identical ellipse volume");

    let rounded = vec![
        rounded_section(0.0, 1.0, 2.0, 1.5, 0.5),
        rounded_section(4.0, 2.0, 2.0, 1.5, 0.5),
    ];
    let r1 = loft_carrier_volume(&rounded, false).expect("line+arc");
    let r2 = loft_carrier_volume(&rounded, false).expect("line+arc again");
    assert_eq!(r1.to_bits(), r2.to_bits(), "bit-identical line+arc volume");

    let m1 = loft_pair_side_moment(&ellipse[0], &ellipse[1]).expect("moment");
    let m2 = loft_pair_side_moment(&ellipse[0], &ellipse[1]).expect("moment again");
    assert_eq!(m1.to_bits(), m2.to_bits(), "bit-identical side moment");
}
