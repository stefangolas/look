//! LP-LOFT-MATCH-1 required suite -- the exact common substation for mixed
//! line+arc loft stacks.
//!
//! A stack of line+arc stations whose edge-kind sequences (and segment counts)
//! differ across the chain is split at the union of the stations' join
//! parameters. Splitting an arc at a parameter is exact (the same trajectory
//! over a sub-interval) and splitting a line is exact, so every station then
//! carries the same refined segment count and consecutive stations correspond
//! 1:1. Each refined pair feeds the landed trig-atom engine (line/line,
//! line/arc, arc/line, arc/arc are all elementary), so the mixed stack has an
//! exact ruled carrier. A polygon or ellipse station mixed with line+arc
//! stations still refuses typed `LoftSectionMismatch`, and the refinement of
//! an already-matched stack is the identity.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-LOFT-CARRIER-1
//! precedent).
//!
//! Fixtures:
//! (i)   the refinement matches segment counts and splits arcs exactly;
//! (ii)  a mixed line/arc ruled moment matches adaptive quadrature to 1e-9 and
//!       differs from the chord-polygon estimate;
//! (iii) a full mixed stack's volume matches a triangulated reference and the
//!       closed form;
//! (iv)  Polygon/Ellipse mixed stacks still refuse typed;
//! (v)   same-structure stacks are byte-identical (identity refinement);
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
    LoftRefusal, LoftSegment, ProfileEdge, loft_carrier_volume, loft_pair_side_moment,
    loft_refined_segments, loft_structure_mismatch,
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
            ProfileEdge::Circle { .. }
            | ProfileEdge::Ellipse { .. }
            | ProfileEdge::Spline { .. } => {
                unreachable!("the exactness fixtures use line/arc sections")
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
    }
}

/// The test's own independent `LoftSegment` copy, for comparing the code's
/// refinement against the recorded profile.
fn lift(seg: LoftSegment) -> Seg {
    match seg {
        LoftSegment::Line { a, b } => Seg::Line { a, b },
        LoftSegment::Arc {
            center,
            radius,
            u,
            v,
            a0,
            a1,
        } => Seg::Arc {
            center,
            radius,
            u,
            v,
            a0,
            a1,
        },
        LoftSegment::Ellipse { .. } => unreachable!("line+arc fixtures only"),
        LoftSegment::Bezier { .. } => unreachable!("line+arc fixtures only"),
    }
}

/// The exact arc length of one test segment.
fn segment_length_seg(seg: Seg) -> f64 {
    match seg {
        Seg::Line { a, b } => v_norm(v_sub(b, a)),
        Seg::Arc { radius, a0, a1, .. } => radius * (a1 - a0).abs(),
    }
}

/// The normalized arc-length join parameters of one loop (the same
/// seam-aligned arc-length parameterization the code's refinement uses).
fn seg_fractions(segs: &[Seg]) -> Vec<f64> {
    let total: f64 = segs.iter().map(|s| segment_length_seg(*s)).sum();
    let mut fractions = Vec::with_capacity(segs.len() + 1);
    fractions.push(0.0);
    let mut cumulative = 0.0;
    for seg in segs {
        cumulative += segment_length_seg(*seg);
        fractions.push(cumulative / total);
    }
    if let Some(last) = fractions.last_mut() {
        *last = 1.0;
    }
    fractions
}

fn seg_index_at(fractions: &[f64], g: f64) -> usize {
    let n = fractions.len() - 1;
    let mut index = 0;
    while index + 1 < n && fractions[index + 1] <= g + 1.0e-12 {
        index += 1;
    }
    index
}

/// The section point by normalized arc-length parameter `g in [0, 1]`.
fn section_point_g(segs: &[Seg], fractions: &[f64], g: f64) -> [f64; 3] {
    let index = seg_index_at(fractions, g);
    let span = fractions[index + 1] - fractions[index];
    let t = if span > 0.0 {
        ((g - fractions[index]) / span).clamp(0.0, 1.0)
    } else {
        0.0
    };
    seg_point(segs[index], t)
}

fn section_deriv_g(segs: &[Seg], fractions: &[f64], g: f64) -> [f64; 3] {
    let index = seg_index_at(fractions, g);
    let span = fractions[index + 1] - fractions[index];
    let t = if span > 0.0 {
        ((g - fractions[index]) / span).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let deriv = seg_deriv(segs[index], t);
    if span > 0.0 {
        v_scale(deriv, 1.0 / span)
    } else {
        deriv
    }
}

/// The exact ruled side moment of two sections by 2-D adaptive Simpson over
/// the normalized arc-length loop parameter (the independent reference).
fn pair_side_reference_global(a: &[Seg], b: &[Seg]) -> f64 {
    let fa = seg_fractions(a);
    let fb = seg_fractions(b);
    let inner = |g: f64| -> f64 {
        let c0 = section_point_g(a, &fa, g);
        let c1 = section_point_g(b, &fb, g);
        let c0p = section_deriv_g(a, &fa, g);
        let c1p = section_deriv_g(b, &fb, g);
        let d = v_sub(c1, c0);
        let g_inner = |s: f64| -> f64 {
            let x = v_add(v_scale(c0, 1.0 - s), v_scale(c1, s));
            let xt = v_add(v_scale(c0p, 1.0 - s), v_scale(c1p, s));
            v_dot(x, v_cross(xt, d))
        };
        adaptive_simpson(&g_inner, 0.0, 1.0, 1.0e-13, 30)
    };
    (1.0 / 3.0) * adaptive_simpson(&inner, 0.0, 1.0, 1.0e-11, 30)
}

/// The chord-polygon version of a section (each arc replaced by its chord).
fn chord_segs(segs: &[Seg]) -> Vec<Seg> {
    segs.iter()
        .map(|seg| Seg::Line {
            a: seg_point(*seg, 0.0),
            b: seg_point(*seg, 1.0),
        })
        .collect()
}

/// The independent triangulated volume of an open two-section ruled solid: a
/// fine grid over the ruled side plus the two end-cap fans, all outward
/// oriented, summed by the divergence theorem.
fn triangulated_volume(a: &[Seg], b: &[Seg], g_samples: usize, s_samples: usize) -> f64 {
    let fa = seg_fractions(a);
    let fb = seg_fractions(b);
    let point = |g: f64, s: f64| -> [f64; 3] {
        let pa = section_point_g(a, &fa, g);
        let pb = section_point_g(b, &fb, g);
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

// ---------------------------------------------------------------------------
// Fixture builders.
// ---------------------------------------------------------------------------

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

/// Split every straight edge of a recorded profile at its midpoint (a pure
/// substation of the same recorded curve: the extra station join subdivides a
/// line into two collinear lines).
fn split_lines(profile: &[ProfileEdge]) -> Vec<ProfileEdge> {
    let mut out = Vec::new();
    for edge in profile {
        match edge {
            ProfileEdge::Line { a, b } => {
                let m = [
                    0.5 * (a[0] + b[0]),
                    0.5 * (a[1] + b[1]),
                    0.5 * (a[2] + b[2]),
                ];
                out.push(line3(*a, m));
                out.push(line3(m, *b));
            }
            other => out.push(other.clone()),
        }
    }
    out
}

/// A circle recorded as four quarter arcs (a four-segment curved section).
fn circle4(z: f64, r: f64) -> Vec<ProfileEdge> {
    (0..4)
        .map(|k| arc_edge(z, 0.0, 0.0, r, 90.0 * k as f64, 90.0 * (k + 1) as f64))
        .collect()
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

fn ellipse_section(z: f64, a: f64, b: f64) -> Vec<ProfileEdge> {
    vec![ProfileEdge::Ellipse {
        center: [0.0, 0.0, z],
        x_radius: a,
        y_radius: b,
        normal: [0.0, 0.0, 1.0],
        x_dir: [1.0, 0.0, 0.0],
    }]
}

fn close(a: [f64; 3], b: [f64; 3], tol: f64) -> bool {
    v_norm(v_sub(a, b)) <= tol
}

/// The exact arc length of one code-side refined segment.
fn segment_length_loft(seg: &LoftSegment) -> f64 {
    match seg {
        LoftSegment::Line { a, b } => v_norm(v_sub(*b, *a)),
        LoftSegment::Arc { radius, a0, a1, .. } => radius * (a1 - a0).abs(),
        LoftSegment::Ellipse { .. } => 0.0,
        LoftSegment::Bezier { .. } => 0.0,
    }
}

// ---------------------------------------------------------------------------
// (i) The refinement matches segment counts and splits arcs exactly.
// ---------------------------------------------------------------------------

#[test]
fn refinement_matches_counts_and_splits_arcs_exactly() {
    let a = rounded_section(0.0, 1.0, 2.0, 1.5, 0.5);
    let b = circle4(3.0, 1.0);
    let sections = vec![a.clone(), b.clone()];

    let refined = loft_refined_segments(&sections).expect("a mixed stack refines");
    assert_eq!(refined.len(), 2, "one refined segment list per station");
    assert_eq!(
        refined[0].len(),
        refined[1].len(),
        "the common substation gives every station the same refined count"
    );
    assert!(
        refined[0].len() > 4,
        "the union of join parameters is a strict refinement"
    );

    // The circle4 station splits into sub-arcs of the same circle: exact
    // carrier, contiguous, closed, and covering the recorded perimeter.
    let circle_center = [0.0, 0.0, 3.0];
    for (k, seg) in refined[1].iter().enumerate() {
        match seg {
            LoftSegment::Arc {
                center,
                radius,
                u,
                v,
                a0,
                a1,
            } => {
                assert_eq!(center, &circle_center);
                assert_eq!(radius.to_bits(), 1.0f64.to_bits());
                assert_eq!(u, &[1.0, 0.0, 0.0]);
                assert_eq!(v, &[0.0, 1.0, 0.0]);
                assert!(*a1 > *a0);
            }
            _ => panic!("the refined circle4 station stays arcs"),
        }
        for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let p = bd_bridge::segment_point(*seg, t);
            let radial = v_norm([p[0], p[1], p[2] - 3.0]);
            assert!(
                (radial - 1.0).abs() < 1.0e-15,
                "split arc point {p:?} is off the recorded circle (r = {radial})"
            );
        }
        let next = &refined[1][(k + 1) % refined[1].len()];
        assert!(
            close(
                bd_bridge::segment_point(*seg, 1.0),
                bd_bridge::segment_point(*next, 0.0),
                1.0e-15
            ),
            "refined segments {k} and {} do not meet exactly",
            (k + 1) % refined[1].len()
        );
    }

    // The split covers each recorded trajectory exactly: the refined total arc
    // length equals the recorded perimeter with no gap or overlap.
    let recorded_a: f64 = parse(&a).iter().map(|seg| segment_length_seg(*seg)).sum();
    let refined_a: f64 = refined[0].iter().map(segment_length_loft).sum();
    assert!((refined_a - recorded_a).abs() <= 1.0e-12 * (1.0 + recorded_a));
    let recorded_b: f64 = parse(&b).iter().map(|seg| segment_length_seg(*seg)).sum();
    let refined_b: f64 = refined[1].iter().map(segment_length_loft).sum();
    assert!((refined_b - recorded_b).abs() <= 1.0e-12 * (1.0 + recorded_b));

    // Every refined arc of the rounded station lies on a recorded arc's circle.
    for seg in &refined[0] {
        if let LoftSegment::Arc { center, radius, .. } = seg {
            for t in [0.0, 0.5, 1.0] {
                let p = bd_bridge::segment_point(*seg, t);
                let radial = v_norm(v_sub(p, *center));
                assert!(
                    (radial - radius).abs() < 1.0e-14,
                    "refined rounded arc point is off its recorded circle"
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// (ii) A mixed line/arc ruled moment vs adaptive quadrature and the chord.
// ---------------------------------------------------------------------------

#[test]
fn mixed_line_arc_moment_matches_quadrature_and_differs_from_chord() {
    let a = rounded_section(0.0, 1.0, 2.0, 1.5, 0.5);
    let b = circle4(4.0, 2.0);

    let moment = loft_pair_side_moment(&a, &b).expect("a mixed line/arc pair is admitted");

    // The mixed correspondence is exercised: at least one refined pair is a
    // line against an arc.
    let refined = loft_refined_segments(&[a.clone(), b.clone()]).expect("refined");
    let mixed = refined[0].iter().zip(refined[1].iter()).any(|(x, y)| {
        matches!(x, LoftSegment::Line { .. }) != matches!(y, LoftSegment::Line { .. })
    });
    assert!(mixed, "the fixture must exercise a mixed line/arc pair");

    let reference = pair_side_reference_global(&parse(&a), &parse(&b));
    let rel = (moment - reference).abs() / reference.abs();
    assert!(
        rel < 1.0e-9,
        "the exact mixed moment {moment} must match adaptive quadrature {reference} ({rel:e})"
    );

    // The falsifier: the chord polygon is strictly different from the exact
    // arc moment.
    let chord = pair_side_reference_global(&chord_segs(&parse(&a)), &chord_segs(&parse(&b)));
    assert!(
        (moment - chord).abs() > 1.0e-4,
        "the exact moment {moment} must differ from the chord moment {chord}"
    );
}

// ---------------------------------------------------------------------------
// (iii) A full mixed stack's volume vs a triangulated reference + closed form.
// ---------------------------------------------------------------------------

#[test]
fn mixed_stack_volume_matches_triangulated_reference_and_closed_form() {
    // A pure substation of the same recorded curve: the scaled rounded
    // rectangle with every straight edge split in two. The exact volume is the
    // closed form `a0 h (k^2 + k + 1) / 3`.
    let (w, hh, r) = (2.0, 1.5, 0.5);
    let a0 = rounded_area(w, hh, r);
    let k = 2.0;
    let h = 4.0;
    let low = rounded_section(0.0, 1.0, w, hh, r);
    let high = split_lines(&rounded_section(h, k, w, hh, r));
    let substation = vec![low.clone(), high.clone()];

    let exact = loft_carrier_volume(&substation, false).expect("the substation stack is admitted");
    let closed = a0 * h * (k * k + k + 1.0) / 3.0;
    assert!(
        (exact - closed).abs() / closed < 1.0e-12,
        "the exact substation volume {exact} must match the closed form {closed}"
    );

    // The ground-truth lever: an independent triangulated volume.
    let tri = triangulated_volume(&parse(&low), &parse(&high), 256, 64);
    let rel = (exact - tri).abs() / tri.abs();
    assert!(
        rel < 1.0e-2,
        "the exact volume {exact} must match the triangulated reference {tri} ({rel:e})"
    );

    // A genuinely different mixed stack (rounded rectangle vs a circle).
    let mixed = vec![rounded_section(0.0, 1.0, 2.0, 1.5, 0.5), circle4(4.0, 2.0)];
    let mixed_exact = loft_carrier_volume(&mixed, false).expect("the mixed stack is admitted");
    let mixed_tri = triangulated_volume(&parse(&mixed[0]), &parse(&mixed[1]), 256, 64);
    let mixed_rel = (mixed_exact - mixed_tri).abs() / mixed_tri.abs();
    assert!(
        mixed_rel < 1.0e-2,
        "the exact mixed volume {mixed_exact} must match the triangulated reference {mixed_tri} ({mixed_rel:e})"
    );
    // And the chord polygon is strictly different.
    let chord = triangulated_volume(
        &chord_segs(&parse(&mixed[0])),
        &chord_segs(&parse(&mixed[1])),
        256,
        64,
    );
    assert!(
        (mixed_exact - chord).abs() > 1.0e-3,
        "the exact mixed volume {mixed_exact} must differ from the chord volume {chord}"
    );
}

// ---------------------------------------------------------------------------
// (iv) Polygon/Ellipse mixed stacks still refuse typed.
// ---------------------------------------------------------------------------

#[test]
fn polygon_or_ellipse_mixed_stacks_still_refuse_typed() {
    let rounded = rounded_section(1.0, 1.0, 2.0, 1.5, 0.5);

    assert_eq!(
        loft_structure_mismatch(&[square(0.0), rounded.clone()]),
        Err(LoftRefusal::LoftSectionMismatch),
        "a polygon station mixed with line+arc refuses"
    );
    assert_eq!(
        loft_structure_mismatch(&[ellipse_section(0.0, 1.0, 1.0), rounded.clone()]),
        Err(LoftRefusal::LoftSectionMismatch),
        "an ellipse station mixed with line+arc refuses"
    );
    assert!(
        loft_carrier_volume(&[square(0.0), rounded.clone()], false).is_err(),
        "the volume arm refuses the mixed polygon stack"
    );
    assert!(
        loft_carrier_volume(&[ellipse_section(0.0, 1.0, 1.0), rounded], false).is_err(),
        "the volume arm refuses the mixed ellipse stack"
    );

    // A matched line+arc stack is admitted.
    assert_eq!(
        loft_structure_mismatch(&[
            rounded_section(0.0, 1.0, 2.0, 1.5, 0.5),
            rounded_section(5.0, 2.0, 2.0, 1.5, 0.5),
        ]),
        Ok(())
    );
}

// ---------------------------------------------------------------------------
// (v) Same-structure stacks are byte-identical (identity refinement).
// ---------------------------------------------------------------------------

#[test]
fn same_structure_stacks_are_byte_identical() {
    let sections = vec![
        rounded_section(0.0, 1.0, 2.0, 1.5, 0.5),
        rounded_section(4.0, 2.0, 2.0, 1.5, 0.5),
    ];
    let volume = loft_carrier_volume(&sections, false).expect("the matched stack is admitted");
    let facts = bd_bridge::tree_facts(&bd_bridge::TreeNode::Part {
        part: bd_bridge::PartSpec {
            solid: bd_bridge::SolidSpec::Loft {
                sections: sections.clone(),
                closed: false,
                reconcile: true,
            },
            x: 0.0,
            y: 0.0,
            z: 0.0,
            rz: 0.0,
            rotation: None,
            mirror: None,
            label: None,
            color: None,
        },
    })
    .expect("the executor measures the matched stack");
    assert_eq!(
        volume.to_bits(),
        facts.volume.to_bits(),
        "the arm and the executor agree bit-for-bit"
    );

    // The refinement is the identity: every refined segment is the recorded
    // segment, bit-for-bit.
    let refined = loft_refined_segments(&sections).expect("refined");
    assert_eq!(refined[0].len(), 8);
    assert_eq!(refined[1].len(), 8);
    for (refined_seg, recorded) in refined[0].iter().zip(parse(&sections[0]).iter()) {
        match (refined_seg, recorded) {
            (LoftSegment::Line { a, b }, Seg::Line { a: oa, b: ob }) => {
                assert_eq!(a, oa);
                assert_eq!(b, ob);
            }
            (
                LoftSegment::Arc { a0, a1, .. },
                Seg::Arc {
                    a0: oa0, a1: oa1, ..
                },
            ) => {
                assert_eq!(a0.to_bits(), oa0.to_bits());
                assert_eq!(a1.to_bits(), oa1.to_bits());
            }
            _ => panic!("identity refinement must preserve the kind sequence"),
        }
    }

    // The closed form is unchanged.
    let (w, hh, r) = (2.0, 1.5, 0.5);
    let closed = rounded_area(w, hh, r) * 4.0 * (4.0 + 2.0 + 1.0) / 3.0;
    assert!((volume - closed).abs() / closed < 1.0e-12);
}

// ---------------------------------------------------------------------------
// (vi) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn mixed_loft_arms_are_deterministic() {
    let mixed = vec![rounded_section(0.0, 1.0, 2.0, 1.5, 0.5), circle4(4.0, 2.0)];
    let v1 = loft_carrier_volume(&mixed, false).expect("mixed");
    let v2 = loft_carrier_volume(&mixed, false).expect("mixed again");
    assert_eq!(v1.to_bits(), v2.to_bits(), "bit-identical mixed volume");

    let m1 = loft_pair_side_moment(&mixed[0], &mixed[1]).expect("moment");
    let m2 = loft_pair_side_moment(&mixed[0], &mixed[1]).expect("moment again");
    assert_eq!(m1.to_bits(), m2.to_bits(), "bit-identical mixed moment");

    let r1 = loft_refined_segments(&mixed).expect("refined");
    let r2 = loft_refined_segments(&mixed).expect("refined again");
    assert_eq!(r1.len(), r2.len());
    for (x, y) in r1.iter().zip(r2.iter()) {
        assert_eq!(x.len(), y.len());
        for (sx, sy) in x.iter().zip(y.iter()) {
            match (sx, sy) {
                (LoftSegment::Arc { a0, a1, .. }, LoftSegment::Arc { a0: b0, a1: b1, .. }) => {
                    assert_eq!(a0.to_bits(), b0.to_bits());
                    assert_eq!(a1.to_bits(), b1.to_bits());
                }
                (LoftSegment::Line { a: _, b: _ }, LoftSegment::Line { a: _, b: _ }) => {}
                _ => panic!("refinement kinds are deterministic"),
            }
        }
    }
}
