//! CT-404-ARRANGEMENT required suite — the certified planar arrangement of
//! projected contact traces and the Theorem 16 seed classification.
//!
//! The harness under test is `truck123d/src/atlas/arrangement.rs`. The CT-000
//! spine (`truck123d/src/atlas/mod.rs`) is frozen and does not declare this
//! Wave-4 leaf, and the packet's `write_allow` covers only the module and this
//! suite, so no module-registration edit is made (the CT-202 / CT-400
//! precedent). The suite compiles `contract.rs`, `margin.rs`, and
//! `arrangement.rs` directly with `#[path]` and re-exports them under an
//! `atlas` module so the module's `crate::atlas::...` paths resolve exactly as
//! they will once a later integration packet registers it. A minimal stand-in
//! refusal vocabulary supplies the slugs this suite exercises.
//!
//! WAVE-MODE FLATTENED: the fixtures own their synthetic trace structures,
//! mirroring the frozen contracts, rather than consuming CT-402c's landed
//! coverage output.
//!
//! The suite pins the packet's four done-when fixtures:
//!
//! (a) two transversal boxes: the projected traces produce an arrangement whose
//!     `V - E + F` satisfies the Euler check and whose seed classifications
//!     match the hand-derived inside/outside pattern;
//! (b) a three-curve pencil crossing at one point refuses the crossing as the
//!     `TangentCrossing` / junction class (adversarial), and a tangent pair
//!     refuses `TangentCrossing`;
//! (c) a face too thin for a certified interior seed refuses
//!     `SeedUnclassified` (adversarial);
//! (d) the build is deterministic bit-for-bit.

#[path = "../src/atlas/contract.rs"]
pub mod contract;

#[path = "../src/atlas/margin.rs"]
pub mod margin;

#[path = "../src/atlas/arrangement.rs"]
pub mod arrangement;

mod atlas {
    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the symbols this suite pulls in. The names mirror the frozen spec
    /// §26 slugs, so the shared `Uncertified` postfix is intentional.
    pub mod refusal {
        #[allow(clippy::enum_variant_names)]
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
            TransversalityUncertified,
            TraceAdjacencyUncertified,
            ArrangementUncertified,
        }
    }
    pub use crate::{arrangement, contract, margin};
}

use atlas::arrangement::{ArrangementRefusal, ChartProjection, ProjectedTrace, SeedClass, build};

// ---------------------------------------------------------------------------
// Fixture helpers.
// ---------------------------------------------------------------------------

/// A closed, counter-clockwise square loop with a certified tube half-width.
fn square_loop(id: u64, x0: f64, y0: f64, x1: f64, y1: f64, half_width: f64) -> ProjectedTrace {
    ProjectedTrace::new(
        id,
        vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
        true,
        half_width,
    )
}

/// An open straight trace segment.
fn open_segment(id: u64, a: [f64; 2], b: [f64; 2], half_width: f64) -> ProjectedTrace {
    ProjectedTrace::new(id, vec![a, b], false, half_width)
}

/// The class histogram as a sorted label → count map.
fn histogram_map(arrangement: &atlas::arrangement::Arrangement) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = arrangement
        .seed_histogram()
        .into_iter()
        .map(|(class, count)| (class.label(), count))
        .collect();
    out.sort();
    out
}

// ---------------------------------------------------------------------------
// (a) Two transversal boxes: Euler check and the inside/outside pattern.
// ---------------------------------------------------------------------------

#[test]
fn two_transversal_boxes_arrangement_matches_hand_derivation() {
    // Box A projects to the square `[0, 2]^2`; box B to `[1, 3]^2`. They cross
    // transversally at `(2, 1)` and `(1, 2)`. The hand-derived arrangement is
    // V = 10 (4 + 4 corners, 2 crossings), E = 12, F = 4 (A∩B, A\B, B\A, and
    // the unbounded cell), c = 1, so V - E + F = 2 = 1 + c.
    let projection = ChartProjection {
        lo: [0.0, 0.0],
        hi: [3.0, 3.0],
        traces: vec![
            square_loop(1, 0.0, 0.0, 2.0, 2.0, 1.0e-6),
            square_loop(2, 1.0, 1.0, 3.0, 3.0, 1.0e-6),
        ],
    };
    let arrangement = build(&projection).expect("the transversal boxes must build");

    let (vertices, edges, faces, components, satisfied) = arrangement.euler_table();
    assert_eq!(
        (vertices, edges, faces, components),
        (10, 12, 4, 1),
        "hand-derived V/E/F/components"
    );
    assert!(satisfied, "Euler's formula must hold: V - E + F = 1 + c");

    // Hand-derived inside/outside pattern: one cell inside A only, one inside B
    // only, one inside both, and one outside.
    let histogram = histogram_map(&arrangement);
    for expected in [
        ("inside:[1]", 1usize),
        ("inside:[1,2]", 1),
        ("inside:[2]", 1),
        ("outside", 1),
    ] {
        assert!(
            histogram.contains(&(expected.0.to_string(), expected.1)),
            "missing {expected:?} in {histogram:?}"
        );
    }
    assert_eq!(histogram.len(), 4, "seed classification classes");

    eprintln!(
        "CT-404 fixture (a): V={vertices} E={edges} F={faces} c={components} euler={satisfied} \
         histogram={histogram:?}"
    );
}

// ---------------------------------------------------------------------------
// (b) A three-curve pencil refuses the junction class; a tangent pair refuses
// `TangentCrossing`.
// ---------------------------------------------------------------------------

#[test]
fn three_curve_pencil_refuses_the_junction_class() {
    // Three traces through the origin with pairwise distinct directions: every
    // pair crosses transversally, but three passes meet at one point, so the
    // arrangement refuses the junction.
    let projection = ChartProjection {
        lo: [-2.0, -2.0],
        hi: [2.0, 2.0],
        traces: vec![
            open_segment(1, [-1.0, 0.0], [1.0, 0.0], 1.0e-6),
            open_segment(2, [0.0, -1.0], [0.0, 1.0], 1.0e-6),
            open_segment(3, [-1.0, -1.0], [1.0, 1.0], 1.0e-6),
        ],
    };
    let refusal = build(&projection).expect_err("the pencil must refuse");
    assert!(
        refusal.is_junction_class(),
        "the pencil must be a junction-class refusal: {refusal:?}"
    );
    assert_eq!(refusal, ArrangementRefusal::Junction);
    eprintln!(
        "CT-404 fixture (b): refusal={} junction_class=true",
        refusal.code()
    );
}

#[test]
fn tangent_pair_refuses_tangent_crossing() {
    // Two collinear overlapping traces are tangent at every shared point; the
    // crossing is not certified transversal.
    let projection = ChartProjection {
        lo: [-2.0, -2.0],
        hi: [2.0, 2.0],
        traces: vec![
            open_segment(1, [-1.0, 0.0], [1.0, 0.0], 1.0e-6),
            open_segment(2, [-0.5, 0.0], [0.5, 0.0], 1.0e-6),
        ],
    };
    let refusal = build(&projection).expect_err("the tangent pair must refuse");
    assert_eq!(refusal, ArrangementRefusal::TangentCrossing);
    assert!(refusal.is_junction_class());
    eprintln!("CT-404 fixture (b'): refusal={}", refusal.code());
}

// ---------------------------------------------------------------------------
// (c) A face too thin for a certified interior seed refuses `SeedUnclassified`.
// ---------------------------------------------------------------------------

#[test]
fn thin_face_refuses_seed_unclassified() {
    // Box A projects to `[0, 1]^2`; box B to `[δ, 1+δ]^2` with δ = 1e-3. The
    // L-shaped slivers of width δ are thinner than `2 * half_width = 1.2e-3`,
    // so no point in them clears the certified tube: no interior seed exists.
    let delta = 1.0e-3;
    let half_width = 6.0e-4;
    let projection = ChartProjection {
        lo: [-0.5, -0.5],
        hi: [1.5, 1.5],
        traces: vec![
            square_loop(1, 0.0, 0.0, 1.0, 1.0, half_width),
            square_loop(2, delta, delta, 1.0 + delta, 1.0 + delta, half_width),
        ],
    };
    let refusal = build(&projection).expect_err("the thin sliver must refuse a seed");
    assert_eq!(refusal, ArrangementRefusal::SeedUnclassified);
    assert_eq!(
        refusal.atlas_refusal(),
        atlas::refusal::AtlasRefusal::ArrangementUncertified
    );
    eprintln!("CT-404 fixture (c): refusal={}", refusal.code());
}

#[test]
fn wide_face_control_certifies() {
    // The same topology with a wide offset and a thin tube certifies, so the
    // refusal in `thin_face_refuses_seed_unclassified` is caused by the width.
    let projection = ChartProjection {
        lo: [-0.5, -0.5],
        hi: [1.5, 1.5],
        traces: vec![
            square_loop(1, 0.0, 0.0, 1.0, 1.0, 1.0e-4),
            square_loop(2, 0.5, 0.5, 1.5, 1.5, 1.0e-4),
        ],
    };
    let arrangement = build(&projection).expect("the wide control must build");
    assert!(arrangement.euler.satisfied);
    assert_eq!(arrangement.euler.faces, 4);
    let (vertices, edges, faces, components, satisfied) = arrangement.euler_table();
    eprintln!(
        "CT-404 fixture (c'): V={vertices} E={edges} F={faces} c={components} euler={satisfied} \
         histogram={:?}",
        histogram_map(&arrangement)
    );
}

// ---------------------------------------------------------------------------
// (d) Determinism: the build reproduces bit-for-bit.
// ---------------------------------------------------------------------------

#[test]
fn arrangement_build_is_bit_for_bit_deterministic() {
    let projection = ChartProjection {
        lo: [0.0, 0.0],
        hi: [3.0, 3.0],
        traces: vec![
            square_loop(1, 0.0, 0.0, 2.0, 2.0, 1.0e-6),
            square_loop(2, 1.0, 1.0, 3.0, 3.0, 1.0e-6),
        ],
    };
    let first = build(&projection).expect("first build");
    let second = build(&projection).expect("second build");
    assert_eq!(first, second, "the arrangement must rebuild identically");
    assert_eq!(
        first.fingerprint(),
        second.fingerprint(),
        "the content fingerprint must reproduce bit-for-bit"
    );
    eprintln!(
        "CT-404 fixture (d): fingerprint={:#018x}",
        first.fingerprint()
    );
}

// ---------------------------------------------------------------------------
// Supporting: the refusal mapping and the histogram shape.
// ---------------------------------------------------------------------------

#[test]
fn refusal_codes_are_stable_and_map_to_the_atlas_vocabulary() {
    assert_eq!(
        ArrangementRefusal::TangentCrossing.code(),
        "tangent_crossing"
    );
    assert_eq!(ArrangementRefusal::Junction.code(), "junction");
    assert_eq!(
        ArrangementRefusal::SeedUnclassified.code(),
        "seed_unclassified"
    );
    assert_eq!(
        ArrangementRefusal::ArrangementUncertified.code(),
        "arrangement_uncertified"
    );
    assert!(ArrangementRefusal::TangentCrossing.is_junction_class());
    assert!(ArrangementRefusal::Junction.is_junction_class());
    assert!(!ArrangementRefusal::SeedUnclassified.is_junction_class());
    assert_eq!(
        ArrangementRefusal::Junction.atlas_refusal(),
        atlas::refusal::AtlasRefusal::TraceAdjacencyUncertified
    );
}

#[test]
fn seed_class_labels_are_stable() {
    assert_eq!(SeedClass::Outside.label(), "outside");
    assert_eq!(
        SeedClass::Inside { traces: vec![2, 7] }.label(),
        "inside:[2,7]"
    );
}
