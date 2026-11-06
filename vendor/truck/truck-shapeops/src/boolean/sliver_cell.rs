#![deny(clippy::unwrap_used)]

//! RIMBEAD-1: a dangling trace that only retraces an arc already anchored at
//! the same seed.
//!
//! The float trace can emit an unmatched return arc from a seed back along the
//! curve another arc already covered. Its dangling exit is not settled to the
//! seed, so the arrangement splits the chart side a few ulps away from the
//! seed and leaves a one-sided sliver cell at R3. Such an arc carries no new
//! partition information: the anchored arc already supplies that 1-cell.

use std::collections::BTreeSet;

use super::float_trace::{FaceKey, SeedId, TraceArc};

/// The `(left, right, seed)` anchors of the arcs that reached a seed at an end.
pub(super) type Anchors = BTreeSet<(FaceKey, FaceKey, SeedId)>;

/// Collects every seed an arc already reached, in either direction.
pub(super) fn seeded_anchors(arcs: &[TraceArc]) -> Anchors {
    let mut anchors = Anchors::new();
    for arc in arcs {
        if arc.unmatched {
            continue;
        }
        if let Some(start) = arc.start {
            anchors.insert((arc.pair.0, arc.pair.1, start));
        }
        if let Some(end) = arc.end {
            anchors.insert((arc.pair.0, arc.pair.1, end));
        }
    }
    anchors
}

/// Whether `arc` is an unmatched return trace whose start seed is already an
/// anchor of another arc on the same face pair.
pub(super) fn retraces_an_anchored_arc(arc: &TraceArc, anchors: &Anchors) -> bool {
    let Some(start) = arc.start else {
        return false;
    };
    arc.unmatched && anchors.contains(&(arc.pair.0, arc.pair.1, start))
}
