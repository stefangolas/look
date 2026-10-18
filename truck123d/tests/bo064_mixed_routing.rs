//! BO-064 required suite -- mixed extraction routing (`L-mixed-routing`).
//!
//! A mixed funnel x canonical pair (a spline loft against a canonical box or
//! z-cylinder) rode the mixed arm's canonical-product extraction
//! (`boolean_product_volume` -> `node_box_patches`), which extracts only
//! Box/z-Cylinder/Lathe. A `Loft` operand hit the extraction refusal and the
//! pair answered `BooleanProductVolumeUnavailable` at EXTRACTION, mapped to
//! `NonCanonicalCarrier`. BO-064 extends the mixed arm to fall back to the
//! certified funnel's own extraction (`admit_swept_pair` -> `extract_patches` ->
//! `extract_local_patches`, which extracts Box/z-Cylinder/Lathe/Loft/Member/
//! Prism) when the canonical product cannot extract -- keeping the canonical
//! product FIRST for every pair it serves and demoting a funnel budget
//! exhaustion to the BO-010 coarse bracket.
//!
//! Per the packet's pre-registered outcome table, the fixture must prove the
//! fallback FIRES on the EXTRACTION refusal and the pair ADVANCES past it; the
//! funnel may then complete (a bracket) or refuse a *different* typed reason
//! (its next real verdict), but it must never again answer the extraction
//! refusal `NonCanonicalCarrier`.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the BO-065 / BC-076
//! precedent). The mixed arm lives in `tree_boolean_bracket`, which the
//! generation path deliberately avoids (BO-061 D1: `tree_facts` answers the
//! coarse constructive bracket without the funnel), so the fallback is driven
//! through the explicit certified entry [`certified_volume_bracket`] -- the
//! landed BO-061 diagnostic that runs the mixed arm. Every float comparison
//! carries `// H-3` on the same line.

#![deny(clippy::unwrap_used)]
#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::redundant_closure,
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

use bd_bridge::{BooleanNode, PartSpec, ProfileEdge, SolidSpec, TreeNode};
use facade::ModeValue;

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

/// A straight spline-section loft stack: `n` sections, each a spline square of
/// side `s` placed at `(x0, y0)`, station `i` at `z0 + dz * i` (the LP-ADM-1 /
/// BO-010 straight-loft shape).
fn straight_loft(n: usize, z0: f64, dz: f64, x0: f64, y0: f64, s: f64) -> SolidSpec {
    let mut sections = Vec::with_capacity(n);
    for i in 0..n {
        let z = z0 + dz * i as f64;
        let corners = [
            [x0, y0, z],
            [x0 + s, y0, z],
            [x0 + s, y0 + s, z],
            [x0, y0 + s, z],
        ];
        let mut edges = Vec::with_capacity(4);
        for j in 0..4 {
            let a = corners[j];
            let b = corners[(j + 1) % 4];
            let mid = [
                0.5 * (a[0] + b[0]),
                0.5 * (a[1] + b[1]),
                0.5 * (a[2] + b[2]),
            ];
            edges.push(ProfileEdge::Spline {
                points: vec![a, mid, b],
                net: None,
            });
        }
        sections.push(edges);
    }
    SolidSpec::Loft {
        sections,
        closed: false,
        reconcile: true,
    }
}

/// A canonical box solid centered on the local origin.
fn box_solid(length: f64, width: f64, height: f64) -> SolidSpec {
    SolidSpec::Box {
        length,
        width,
        height,
    }
}

/// A canonical cylinder of the given axis centered on the local origin.
fn cylinder(radius: f64, height: f64, axis: &str) -> SolidSpec {
    SolidSpec::Cylinder {
        radius,
        height,
        axis: axis.to_string(),
    }
}

/// One placed part node at `(x, 0, 0)`.
fn part(solid: SolidSpec, x: f64) -> TreeNode {
    placed(solid, x, 0.0, 0.0)
}

/// One placed part node at `(x, y, z)`.
fn placed(solid: SolidSpec, x: f64, y: f64, z: f64) -> TreeNode {
    TreeNode::Part {
        part: PartSpec {
            solid,
            x,
            y,
            z,
            rz: 0.0,
            rotation: None,
            mirror: None,
            label: None,
            color: None,
        },
    }
}

/// One recorded boolean row over two operand nodes.
fn boolean(mode: ModeValue, a: TreeNode, b: TreeNode) -> TreeNode {
    TreeNode::Boolean {
        boolean: BooleanNode {
            mode,
            a: Box::new(a),
            b: Box::new(b),
        },
        // BO-063's optional placement (an unmirrored row).
        placement: None,
    }
}

/// Whether a certified outcome is the EXTRACTION carrier refusal (the one
/// BO-064 exists to route away from), rendered from the typed refusal's debug
/// form so the assertion needs no imported refusal vocabulary.
fn is_extraction_refusal(outcome: &Result<[f64; 2], impl std::fmt::Debug>) -> bool {
    match outcome {
        Ok(_) => false,
        Err(refusal) => format!("{refusal:?}").contains("NonCanonicalCarrier"),
    }
}

// ---------------------------------------------------------------------------
// (1) A spline_loft x Box mixed pair routes to the funnel fallback and completes.
// ---------------------------------------------------------------------------

#[test]
fn spline_loft_box_pair_routes_to_the_funnel_fallback() {
    bd_bridge::reset_mixed_extraction_fallbacks();
    let tree = boolean(
        ModeValue::Subtract,
        part(straight_loft(2, 0.0, 5.0, 0.0, 0.0, 3.0), 0.0),
        part(box_solid(1.0, 1.0, 1.0), 300.0),
    );

    let bracket = bd_bridge::certified_volume_bracket(&tree).expect(
        "a spline-loft x box pair must route to the funnel fallback and complete, \
         never refuse boolean_product_volume_unavailable",
    );
    assert!(bracket[0] <= bracket[1]); // H-3: a sound interval is ordered, not a length
    assert!(
        bd_bridge::mixed_extraction_fallbacks() >= 1,
        "the canonical product refused EXTRACTION and the funnel fallback must have fired"
    );

    // The generation path (BO-061 D1: the coarse constructive bracket) also
    // completes on the same pair.
    bd_bridge::tree_facts(&tree).expect("the mixed pair completes through tree_facts");
}

// ---------------------------------------------------------------------------
// (2) A spline_loft x z-Cylinder mixed pair routes to the funnel fallback: it
//     completes or names its next real verdict, never the extraction refusal.
// ---------------------------------------------------------------------------

#[test]
fn spline_loft_cylinder_pair_routes_to_the_funnel_fallback() {
    bd_bridge::reset_mixed_extraction_fallbacks();
    // The tool sits clear of the loft so the funnel's extraction cannot fail
    // for a spatial reason; the packet's `spline_loft*cylinder` class.
    let tree = boolean(
        ModeValue::Subtract,
        part(straight_loft(2, 0.0, 2.0, 0.0, 0.0, 2.0), 0.0),
        part(cylinder(0.5, 1.0, "z"), 200.0),
    );

    let outcome = bd_bridge::certified_volume_bracket(&tree);
    assert!(
        bd_bridge::mixed_extraction_fallbacks() >= 1,
        "the canonical product refused EXTRACTION and the funnel fallback must have fired"
    );
    // The fallback advanced the pair past the EXTRACTION refusal. The funnel
    // then either completes (a bracket) or names a DIFFERENT typed reason (its
    // next real verdict) -- never the extraction refusal `NonCanonicalCarrier`.
    match &outcome {
        Ok(bracket) => assert!(bracket[0] <= bracket[1]), // H-3: a sound interval is ordered
        Err(_) => assert!(
            !is_extraction_refusal(&outcome),
            "the pair must advance past the EXTRACTION refusal, got {outcome:?}"
        ),
    }

    // The generation path completes on the same pair regardless.
    bd_bridge::tree_facts(&tree).expect("the mixed pair completes through tree_facts");
}

// ---------------------------------------------------------------------------
// (3) A non-z cylinder refuses typed at the funnel's extraction site.
// ---------------------------------------------------------------------------

#[test]
fn non_z_cylinder_refuses_typed_from_the_extraction_site() {
    bd_bridge::reset_mixed_extraction_fallbacks();
    // The tool is an x-axis cylinder; neither the canonical product nor the
    // funnel extracts a non-z axis (`extract_local_patches`, the cylinder arm),
    // so the pair keeps a typed refusal -- the fallback fired and the funnel's
    // extraction stage refused, which is CORRECT.
    let tree = boolean(
        ModeValue::Subtract,
        part(straight_loft(2, 0.0, 7.0, 0.0, 0.0, 2.0), 0.0),
        part(cylinder(0.5, 1.0, "x"), 400.0),
    );

    let outcome = bd_bridge::certified_volume_bracket(&tree);
    let message = format!("{outcome:?}");
    assert!(
        message.contains("NonCanonicalCarrier"),
        "the non-z cylinder must keep the typed extraction refusal, got {message}"
    );
    assert!(
        bd_bridge::mixed_extraction_fallbacks() >= 1,
        "the fallback must have been attempted before the funnel's extraction refused"
    );
}

// ---------------------------------------------------------------------------
// (4) A canonical x canonical pair is untouched (the bc076 pattern pin).
// ---------------------------------------------------------------------------

#[test]
fn canonical_pair_volume_is_bit_identical() {
    // The bc076 `legacy_direct_entry_is_byte_identical` pin: a two-box cut is
    // canonical x canonical and never enters the mixed arm; the fallback cannot
    // disturb it.
    let node = BooleanNode {
        mode: ModeValue::Subtract,
        a: Box::new(part(box_solid(2.0, 2.0, 2.0), 0.0)),
        b: Box::new(part(box_solid(1.0, 1.0, 1.0), 0.0)),
    };
    let first = bd_bridge::canonical_boolean_volume(&node).expect("the canonical cut measures");
    let second =
        bd_bridge::canonical_boolean_volume(&node).expect("the canonical cut measures again");
    assert_eq!(first.to_bits(), second.to_bits());
    assert!((first - 7.0).abs() < 1.0e-4); // H-3: analytic cut volume, not a length
}

// ---------------------------------------------------------------------------
// (5) A mixed pair with no extraction failure keeps the canonical verdict
//     (the canonical product is tried strictly first).
// ---------------------------------------------------------------------------

#[test]
fn mixed_pair_served_by_the_canonical_product_reports_its_verdict() {
    bd_bridge::reset_mixed_extraction_fallbacks();
    // Two disjoint canonical z-cylinders (the FHC-G1 `end_to_end_cylinder_union`
    // fixture: r = 1, h = 2, centred at the origin and at (4, 4, 4)) are served
    // by the canonical product end to end. The pair carries no funnel carrier,
    // so it never enters the mixed arm and the fallback counter stays zero --
    // the order guarantee's control.
    let tree = boolean(
        ModeValue::Add,
        placed(cylinder(1.0, 2.0, "z"), 0.0, 0.0, 0.0),
        placed(cylinder(1.0, 2.0, "z"), 4.0, 4.0, 4.0),
    );
    let bracket = bd_bridge::certified_volume_bracket(&tree)
        .expect("the canonical cylinder union is served by the canonical product");
    assert!(bracket[0] <= bracket[1]); // H-3: a sound interval is ordered, not a length
    let expected = 4.0 * std::f64::consts::PI;
    assert!(
        bracket[0] <= expected + 1.0e-3 && expected - 1.0e-3 <= bracket[1], // H-3: the analytic union volume, not a length
        "the canonical cylinder union bracket {bracket:?} must contain {expected}"
    );
    assert_eq!(
        bd_bridge::mixed_extraction_fallbacks(),
        0,
        "no extraction failure: the funnel fallback must not fire"
    );
}
