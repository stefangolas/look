//! LP-REFINE-ATTRIB-1 required suite -- the loft-refuse sub-tag attribution.
//!
//! Every refusal path of `refine_curved_loops` / `loft_sections` now emits its
//! own `loft_refuse_diag reason=<tag> ...` line ADJACENT to the refuse, carrying
//! the station kind vector and the per-station segment counts (the
//! `envelope_refuse!` precedent). The line is `LOOK_TRACE`-gated and folds into
//! a thread-local `LoftRefuseCensus` that this suite reads.
//!
//! The live evidence (probe_out/refine_attrib1/) shows the mono_tub loft class
//! no longer refuses at HEAD: commit LP-LOFT-SPLINE-STATIONS-1 gave spline
//! stations their exact polynomial-Bezier carriers (`segments: Some(_)`), so the
//! historical `segments_missing` (H1) class is already un-refused. This suite
//! pins the instrumentation and the invariants; it never weakens the scope
//! guard.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-LOFT-MATCH-2
//! precedent). Env mutation is process-global, so the env-touching assertions
//! live in one test.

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
    LoftSegment, LoopKind, ProfileEdge, ProfileLoop, SolidSpec, TreeNode, format_loft_refuse_diag,
    loft_carrier_volume, loft_refined_segments, loft_refuse_census, refine_curved_loops,
    reset_loft_refuse_census,
};

const TAGS: [&str; 7] = [
    "segments_missing",
    "empty",
    "join_fractions_none",
    "join_span_degenerate",
    "refine_skipped_kind0_not_curved",
    "guard_refused_after_refine",
    "index_out_of_range",
];

// ---------------------------------------------------------------------------
// Fixture builders (the LP-LOFT-MATCH-2 vocabulary).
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

/// A CCW rounded rectangle (4 lines + 4 quarter arcs) placed at `z`.
fn rounded_section(z: f64) -> Vec<ProfileEdge> {
    let (w, hh, r) = (2.0, 1.5, 0.5);
    let (cx, cy) = (w - r, hh - r);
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

fn square(z0: f64) -> Vec<ProfileEdge> {
    let pts = [
        [0.0, 0.0, z0],
        [1.0, 0.0, z0],
        [1.0, 1.0, z0],
        [0.0, 1.0, z0],
    ];
    (0..4).map(|i| line3(pts[i], pts[(i + 1) % 4])).collect()
}

/// A single spline section (the mono_tub `half_section_face` carrier class).
fn spline_section(z: f64, s: f64) -> Vec<ProfileEdge> {
    vec![ProfileEdge::Spline {
        points: vec![[0.0, z, 0.0], [s, z, 0.0], [s, z, s], [0.0, z, s]],
        net: None,
    }]
}

fn spline_loft_solid(sections: Vec<Vec<ProfileEdge>>) -> TreeNode {
    TreeNode::Part {
        part: bd_bridge::PartSpec {
            solid: SolidSpec::Loft {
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

/// A directly constructed station loop, so the unreachable-by-construction
/// refusal classes (a hand-built `segments: None` or empty carrier) can be
/// driven through `refine_curved_loops`.
fn probe_loop(kind: LoopKind, segments: Option<Vec<LoftSegment>>) -> ProfileLoop {
    ProfileLoop {
        verts: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]],
        normal: [0.0, 0.0, 1.0],
        area: 1.0,
        scale: 1.0,
        circle: None,
        bbox: [[0.0; 3], [1.0; 3]],
        kind,
        segments,
    }
}

fn line_seg(a: [f64; 3], b: [f64; 3]) -> LoftSegment {
    LoftSegment::Line { a, b }
}

// ---------------------------------------------------------------------------
// (i) Each sub-tag fires on a constructed stack of its class, and (iv) the
//     `LOOK_TRACE` gate is a strict no-op with the trace off.
// ---------------------------------------------------------------------------

#[test]
fn sub_tags_fire_on_their_constructed_classes() {
    // (iv) LOOK_TRACE unset: no counter moves, no line is built.
    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
    reset_loft_refuse_census();
    let _ = refine_curved_loops(&[
        probe_loop(
            LoopKind::Curved,
            Some(vec![line_seg([0.0; 3], [1.0, 0.0, 0.0])]),
        ),
        probe_loop(LoopKind::Curved, None),
    ]);
    let _ = loft_carrier_volume(&[square(0.0), rounded_section(1.0)], false);
    let off = loft_refuse_census();
    assert!(off.reasons.is_empty(), "trace off records nothing");
    assert!(off.shapes.is_empty(), "trace off records nothing");

    // (i) LOOK_TRACE on: the constructed classes name their sub-tags.
    unsafe {
        std::env::set_var("LOOK_TRACE", "1");
    }

    // H1 `segments_missing`: a curved station 0 without a per-segment carrier
    // list on a later station (the historical spline-station class).
    reset_loft_refuse_census();
    let _ = refine_curved_loops(&[
        probe_loop(
            LoopKind::Curved,
            Some(vec![line_seg([0.0; 3], [1.0, 0.0, 0.0])]),
        ),
        probe_loop(LoopKind::Curved, None),
    ]);
    assert!(
        loft_refuse_census()
            .reasons
            .contains_key("segments_missing"),
        "H1 segmentless station is named"
    );

    // `empty`: an explicitly empty per-segment carrier list.
    reset_loft_refuse_census();
    let _ = refine_curved_loops(&[
        probe_loop(
            LoopKind::Curved,
            Some(vec![line_seg([0.0; 3], [1.0, 0.0, 0.0])]),
        ),
        probe_loop(LoopKind::Curved, Some(Vec::new())),
    ]);
    assert!(
        loft_refuse_census().reasons.contains_key("empty"),
        "empty carrier is named"
    );

    // `join_fractions_none`: a station whose every segment has zero arc length.
    reset_loft_refuse_census();
    let _ = refine_curved_loops(&[
        probe_loop(
            LoopKind::Curved,
            Some(vec![line_seg([0.0; 3], [1.0, 0.0, 0.0])]),
        ),
        probe_loop(LoopKind::Curved, Some(vec![line_seg([2.0; 3], [2.0; 3])])),
    ]);
    assert!(
        loft_refuse_census()
            .reasons
            .contains_key("join_fractions_none"),
        "a zero-length station is named"
    );

    // H1 `refine_skipped_kind0_not_curved`: station 0 polygon, later curved.
    reset_loft_refuse_census();
    assert!(loft_carrier_volume(&[square(0.0), rounded_section(1.0)], false).is_err());
    assert!(
        loft_refuse_census()
            .reasons
            .contains_key("refine_skipped_kind0_not_curved"),
        "the station-0-only gate skip is named"
    );

    // `guard_refused_after_refine`: station 0 curved, a seam-shifted station.
    let mut shifted = rounded_section(1.0);
    shifted.rotate_left(1);
    reset_loft_refuse_census();
    assert!(loft_carrier_volume(&[rounded_section(0.0), shifted], false).is_err());
    assert!(
        loft_refuse_census()
            .reasons
            .contains_key("guard_refused_after_refine"),
        "a refined-then-refused stack is named"
    );

    // The census renders deterministically.
    let first = loft_refuse_census();
    reset_loft_refuse_census();
    let mut shifted = rounded_section(1.0);
    shifted.rotate_left(1);
    let _ = loft_carrier_volume(&[rounded_section(0.0), shifted], false);
    assert_eq!(
        format_loft_refuse_diag(&first),
        format_loft_refuse_diag(&loft_refuse_census()),
        "the loft_refuse_diag rendering is deterministic"
    );

    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
}

// ---------------------------------------------------------------------------
// The instrumented wiring: every sub-tag the packet enumerates names its
// refusal path, and the two structurally unreachable classes (`join_span_degenerate`
// cannot fire because `loop_join_fractions` always pins exact 0.0/1.0 and is
// monotone; `index_out_of_range` cannot fire because the union contains every
// station's own join fraction, so no window crosses a station boundary) are
// still wired.
// ---------------------------------------------------------------------------

#[test]
fn every_sub_tag_is_wired() {
    let source = include_str!("../src/bd_bridge.rs");
    assert!(
        source.contains("fn emit_loft_refuse_diag"),
        "emitter present"
    );
    assert!(
        source.contains("fn loft_stack_shape"),
        "shape renderer present"
    );
    assert!(
        source.contains("pub(crate) fn refine_curved_loops"),
        "the substation is test-visible"
    );
    for tag in TAGS {
        assert!(
            source.contains(tag),
            "the LP-REFINE-ATTRIB-1 sub-tag `{tag}` must appear in bd_bridge"
        );
    }
    // The evidence line carries the station kind vector and per-station counts.
    assert!(source.contains("kinds={kinds} counts=[{}]"));
    // The gate emits its own line for the station-0-only skip.
    assert!(source.contains("refine_skipped_kind0_not_curved"));
    assert!(source.contains("guard_refused_after_refine"));
}

// ---------------------------------------------------------------------------
// (ii) The attributed mono_tub class (a multi-station spline stack) is
//      admitted with exact geometry, and (v) the arms are deterministic.
// ---------------------------------------------------------------------------

#[test]
fn spline_mono_tub_class_is_admitted_exactly() {
    let sections = vec![spline_section(0.0, 1.0), spline_section(5.0, 2.0)];

    let volume = loft_carrier_volume(&sections, false).expect("the spline stack un-refuses");
    assert!(volume > 0.0, "positive exact volume");

    // The executor measures the same arm bit-for-bit (exactness).
    let facts = bd_bridge::tree_facts(&spline_loft_solid(sections.clone())).expect("measured");
    assert_eq!(
        volume.to_bits(),
        facts.volume.to_bits(),
        "the arm and the executor agree bit-for-bit"
    );

    // An unequal-count pure substation refines to the common substation 1:1.
    let fine = vec![ProfileEdge::Spline {
        points: vec![
            [0.0, 5.0, 0.0],
            [1.0, 5.0, 0.0],
            [2.0, 5.0, 0.0],
            [2.0, 5.0, 1.0],
            [2.0, 5.0, 2.0],
            [0.0, 5.0, 2.0],
            [0.0, 5.0, 1.0],
        ],
        net: None,
    }];
    let stack = vec![spline_section(0.0, 2.0), fine];
    let refined = loft_refined_segments(&stack).expect("the unequal spline stack refines");
    assert_eq!(refined[0].len(), refined[1].len(), "1:1 refined segments");

    // Determinism.
    let again = loft_carrier_volume(&sections, false).expect("again");
    assert_eq!(volume.to_bits(), again.to_bits(), "bit-identical rerun");
}

// ---------------------------------------------------------------------------
// (iii) An already-admitted stack is bit-identical (the polygon fast path is
//       untouched and pinned with a golden digest).
// ---------------------------------------------------------------------------

#[test]
fn already_admitted_stacks_are_bit_identical() {
    // The landed polygon/circle fast path: the unit-square loft is exactly 5.
    assert_eq!(
        loft_carrier_volume(&[square(0.0), square(5.0)], false)
            .expect("polygon loft")
            .to_bits(),
        5.0f64.to_bits(),
        "the polygon loft golden digest is unchanged"
    );

    // An equal-count curved stack is the identity refinement (bit-identical).
    let sections = vec![rounded_section(0.0), rounded_section(4.0)];
    let refined = loft_refined_segments(&sections).expect("refined");
    assert_eq!(refined[0].len(), 8);
    assert_eq!(refined[1].len(), 8);
    for loop3 in &refined {
        for seg in loop3 {
            assert!(matches!(
                seg,
                LoftSegment::Line { .. } | LoftSegment::Arc { .. }
            ));
        }
    }
}
