//! PATHFIX-1 Stage 2 contracts: identity at the float cover.
//!
//! The private identity fallbacks are exercised by the unit tests in
//! `boolean::float_cover`; these integration contracts cover the public
//! cover-side witnesses and their neutrality.

#![deny(clippy::unwrap_used)]

use std::sync::Mutex;

use truck_shapeops::boolean::float_trace::{FaceKey, SeedId, TraceArc};
use truck_shapeops::boolean::sliver_cell::{retrace_drop, seeded_anchors};
use truck_shapeops::boolean::witness;

/// Serializes the two witness tests in this binary (they share the registry).
static TEST_LOCK: Mutex<()> = Mutex::new(());

fn seed(root: usize) -> SeedId {
    SeedId {
        edge_leaf: 0,
        edge_lo: 3,
        edge_hi: 4,
        other_leaf: 1,
        other_face: 7,
        root,
    }
}

fn arc(start: Option<SeedId>, end: Option<SeedId>, unmatched: bool) -> TraceArc {
    TraceArc {
        pair: ((0, 2), (1, 7)),
        left_points: vec![[0.0, 0.0], [0.5, 0.5]], // H-3: unit-square fixture
        right_points: vec![[0.0, 0.0], [0.5, 0.5]], // H-3: unit-square fixture
        start,
        end,
        closed: false,
        unmatched,
        stop: "left_domain",
        eta: 0.0, // H-3: fixture arc carries no residual
    }
}

/// Re-anchoring a seed on a second arc is counted, and the anchor table is
/// unchanged by the count.
#[test]
fn a_reused_seed_anchor_is_counted_not_changed() {
    let _guard = TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    witness::reset();
    let first = arc(Some(seed(0)), None, false);
    let second = arc(Some(seed(0)), None, false);
    let arcs = vec![first, second];
    let anchors = seeded_anchors(&arcs);
    let key: (FaceKey, FaceKey, SeedId) = ((0, 2), (1, 7), seed(0));
    assert_eq!(
        anchors.get(&key).map(Vec::as_slice),
        Some([0usize, 1usize].as_slice()),
        "both arcs stay anchored to the same seed"
    );
    let snapshot = witness::snapshot();
    assert_eq!(
        snapshot.events.get(&("cover", "anchor_reused")).copied(),
        Some(1),
        "the second anchor is counted"
    );
    witness::reset();
}

/// A non-retracing unmatched arc is not dropped; the witness does not change
/// the decision.
#[test]
fn a_non_retracing_arc_is_kept() {
    let _guard = TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    witness::reset();
    let anchored = arc(Some(seed(0)), Some(seed(1)), false);
    let far = TraceArc {
        pair: ((0, 2), (1, 7)),
        left_points: vec![[0.25, 0.25], [0.75, 0.75]], // H-3: unit-square fixture
        right_points: vec![[0.25, 0.25], [0.75, 0.75]], // H-3: unit-square fixture
        start: Some(seed(0)),
        end: None,
        closed: false,
        unmatched: true,
        stop: "partner_domain",
        eta: 0.0, // H-3: fixture arc carries no residual
    };
    let arcs = vec![anchored, far.clone()];
    let anchors = seeded_anchors(&arcs);
    assert!(
        retrace_drop(&far, &arcs, &anchors).is_none(),
        "an arc on a different curve is not a retrace"
    );
    witness::reset();
}
