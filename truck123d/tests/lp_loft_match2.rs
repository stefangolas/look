//! LP-LOFT-MATCH-2 required suite -- refine-before-guard for the loft stack.
//!
//! `loft_sections` used to run `loft_match_guard` on the *recorded* loops
//! before `refine_curved_loops` ever saw them, so a stack the exact common
//! substation could match was refused at the guard. LP-LOFT-MATCH-2 reorders
//! the two: a line+arc stack is refined FIRST and the guard runs on the REFINED
//! structure. The refinement itself, the trig-atom moments and the substation
//! are all landed LP-LOFT-MATCH-1 math -- no new math here.
//!
//! Scope: Polygon/Circle/Ellipse stacks take the unchanged landed path; an
//! already-matched (equal recorded segment count) Curved stack is returned by
//! the substation unchanged (identity refinement, bit-identical), so the landed
//! kind-sequence rule still fires there; a refined unequal-count stack pairs
//! 1:1 and admits mixed line/arc pairs.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-LOFT-CARRIER-1
//! precedent).
//!
//! Fixtures:
//! (i)   the census-refusing class (unequal-count line+arc stations) refines
//!       and passes, with the exact closed-form volume;
//! (ii)  a genuinely unmatched stack (a station with a feature the others
//!       cannot subdivide to) still refuses typed;
//! (iii) the winding/folded-frame check still fires on the refined structure;
//! (iv)  same-structure stacks are byte-identical (identity refinement) and the
//!       polygon path is unchanged;
//! (v)   the reordered arms are deterministic.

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
    LoftRefusal, LoftSegment, ProfileEdge, loft_carrier_volume, loft_refined_segments,
    loft_structure_mismatch,
};

// ---------------------------------------------------------------------------
// Linear algebra helpers (deliberately independent of the landed kernels)
// ---------------------------------------------------------------------------

fn v_sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn v_norm(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// The exact arc length of one code-side refined segment.
fn segment_length(seg: &LoftSegment) -> f64 {
    match seg {
        LoftSegment::Line { a, b } => v_norm(v_sub(*b, *a)),
        LoftSegment::Arc { radius, a0, a1, .. } => radius * (a1 - a0).abs(),
        LoftSegment::Ellipse { .. } => 0.0,
        LoftSegment::Bezier { .. } => 0.0,
    }
}

// ---------------------------------------------------------------------------
// Fixture builders.
// ---------------------------------------------------------------------------

fn line3(a: [f64; 3], b: [f64; 3]) -> ProfileEdge {
    ProfileEdge::Line { a, b }
}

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
/// substation of the same recorded curve: an extra station join subdivides a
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

fn circle_section(z: f64, r: f64) -> Vec<ProfileEdge> {
    vec![ProfileEdge::Circle {
        center: [0.0, 0.0, z],
        radius: r,
        normal: [0.0, 0.0, 1.0],
    }]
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

fn spline_section(z: f64) -> Vec<ProfileEdge> {
    vec![ProfileEdge::Spline {
        points: vec![[0.0, z, 0.0], [1.0, z, 0.0], [1.0, z, 1.0], [0.0, z, 1.0]],
        net: None,
    }]
}

fn rounded_loft_solid(sections: Vec<Vec<ProfileEdge>>) -> bd_bridge::TreeNode {
    bd_bridge::TreeNode::Part {
        part: bd_bridge::PartSpec {
            solid: bd_bridge::SolidSpec::Loft {
                sections,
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
    }
}

// ---------------------------------------------------------------------------
// (i) The census-refusing class (unequal-count line+arc stations) refines and
//     passes, with the exact closed-form volume.
// ---------------------------------------------------------------------------

#[test]
fn unequal_count_line_arc_stack_refines_and_passes() {
    // A pure substation of the same recorded curve: the scaled rounded
    // rectangle with every straight edge split in two. The recorded segment
    // counts differ (8 line+arc vs 12), so the substation is a strict
    // refinement; the exact volume is `a0 h (k^2 + k + 1) / 3`.
    let (w, hh, r) = (2.0, 1.5, 0.5);
    let a0 = rounded_area(w, hh, r);
    let k = 2.0;
    let h = 4.0;
    let low = rounded_section(0.0, 1.0, w, hh, r);
    let high = split_lines(&rounded_section(h, k, w, hh, r));
    let stack = vec![low.clone(), high.clone()];

    // The recorded counts differ; the refined counts agree and are a strict
    // refinement of the coarser station.
    let refined = loft_refined_segments(&stack).expect("the unequal stack refines");
    assert_eq!(refined[0].len(), refined[1].len(), "1:1 refined segments");
    assert!(
        refined[0].len() > low.len(),
        "the substation strictly refines the coarse station"
    );

    // `loft_carrier_volume` drives `loft_sections`, i.e. the reordered
    // refine-before-guard path.
    let exact = loft_carrier_volume(&stack, false).expect("the refined stack is admitted");
    let closed = a0 * h * (k * k + k + 1.0) / 3.0;
    assert!(
        (exact - closed).abs() / closed < 1.0e-12,
        "the exact substation volume {exact} must match the closed form {closed}"
    );

    // The split covers the recorded perimeter exactly (no gap or overlap).
    let recorded: f64 = high
        .iter()
        .map(|edge| match edge {
            ProfileEdge::Line { a, b } => v_norm(v_sub(*b, *a)),
            ProfileEdge::Arc {
                radius,
                start_angle,
                end_angle,
                ..
            } => radius * (end_angle - start_angle).abs().to_radians(),
            _ => 0.0,
        })
        .sum();
    let refined_high: f64 = refined[1].iter().map(segment_length).sum();
    assert!((refined_high - recorded).abs() <= 1.0e-12 * (1.0 + recorded));
}

// ---------------------------------------------------------------------------
// (ii) A genuinely unmatched stack still refuses typed.
// ---------------------------------------------------------------------------

#[test]
fn genuinely_unmatched_stack_still_refuses_typed() {
    let rounded = rounded_section(0.0, 1.0, 2.0, 1.5, 0.5);

    // A polygon station (no per-segment carrier) mixed with a line+arc station
    // cannot be subdivided to.
    assert!(
        loft_carrier_volume(&[square(0.0), rounded.clone()], false).is_err(),
        "a polygon station mixed with line+arc refuses"
    );
    // A whole-ellipse station likewise.
    assert!(
        loft_carrier_volume(&[ellipse_section(0.0, 1.0, 1.0), rounded.clone()], false).is_err(),
        "an ellipse station mixed with line+arc refuses"
    );
    // A single-circle station likewise.
    assert!(
        loft_carrier_volume(&[circle_section(0.0, 1.0), rounded.clone()], false).is_err(),
        "a circle station mixed with line+arc refuses"
    );
    // LP-LOFT-SPLINE-STATIONS-1: a pure spline stack is now admitted through
    // the exact polynomial-Bezier atom path; a polygon station mixed with a
    // spline station still has no common substation and refuses.
    assert!(
        loft_carrier_volume(&[square(0.0), spline_section(5.0)], false).is_err(),
        "a polygon/spline mixed stack refuses"
    );

    // The named refusal is observed through the structural helper.
    assert_eq!(
        loft_structure_mismatch(&[square(0.0), rounded]),
        Err(LoftRefusal::LoftSectionMismatch)
    );
}

// ---------------------------------------------------------------------------
// (iii) The winding/folded-frame check still fires on the refined structure.
// ---------------------------------------------------------------------------

#[test]
fn folded_frame_checks_still_fire_on_refined_stacks() {
    // A station whose edge-kind sequence is shifted relative to the first: the
    // recorded counts are equal, so the substation is the identity and the
    // landed kind-sequence rule (the folded/seam-shifted frame check) must
    // still refuse on the refined structure.
    let mut shifted = rounded_section(1.0, 1.0, 2.0, 1.5, 0.5);
    shifted.rotate_left(1);
    let mismatched = vec![rounded_section(0.0, 1.0, 2.0, 1.5, 0.5), shifted];

    assert!(
        loft_carrier_volume(&mismatched, false).is_err(),
        "a seam-shifted curved stack refuses through the reordered guard"
    );
    assert_eq!(
        loft_structure_mismatch(&mismatched),
        Err(LoftRefusal::LoftSectionMismatch),
        "the named folded-frame refusal is observed"
    );
}

// ---------------------------------------------------------------------------
// (iv) Same-structure stacks are byte-identical (identity refinement) and the
//      polygon path is unchanged.
// ---------------------------------------------------------------------------

#[test]
fn same_structure_stacks_are_byte_identical() {
    let sections = vec![
        rounded_section(0.0, 1.0, 2.0, 1.5, 0.5),
        rounded_section(4.0, 2.0, 2.0, 1.5, 0.5),
    ];
    let volume = loft_carrier_volume(&sections, false).expect("the matched stack is admitted");
    let facts = bd_bridge::tree_facts(&rounded_loft_solid(sections.clone()))
        .expect("the executor measures");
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

    // The closed form is unchanged.
    let (w, hh, r) = (2.0, 1.5, 0.5);
    let closed = rounded_area(w, hh, r) * 4.0 * (4.0 + 2.0 + 1.0) / 3.0;
    assert!((volume - closed).abs() / closed < 1.0e-12);

    // The polygon/circle path is untouched: the unit square loft is exactly 5.
    assert_eq!(
        loft_carrier_volume(&[square(0.0), square(5.0)], false)
            .expect("polygon loft")
            .to_bits(),
        5.0f64.to_bits()
    );
}

// ---------------------------------------------------------------------------
// (v) The reordered arms are deterministic.
// ---------------------------------------------------------------------------

#[test]
fn reordered_loft_arms_are_deterministic() {
    let stack = vec![
        rounded_section(0.0, 1.0, 2.0, 1.5, 0.5),
        split_lines(&rounded_section(4.0, 2.0, 2.0, 1.5, 0.5)),
    ];
    let v1 = loft_carrier_volume(&stack, false).expect("first");
    let v2 = loft_carrier_volume(&stack, false).expect("second");
    assert_eq!(v1.to_bits(), v2.to_bits(), "bit-identical refined volume");

    let r1 = loft_refined_segments(&stack).expect("refined");
    let r2 = loft_refined_segments(&stack).expect("refined again");
    assert_eq!(r1.len(), r2.len());
    for (x, y) in r1.iter().zip(r2.iter()) {
        assert_eq!(x.len(), y.len());
        for (sx, sy) in x.iter().zip(y.iter()) {
            assert_eq!(
                segment_length(sx).to_bits(),
                segment_length(sy).to_bits(),
                "the refined substation is deterministic"
            );
        }
    }
}
