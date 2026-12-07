#![deny(clippy::unwrap_used)]

//! RIMBEAD-1: a dangling trace that only retraces an arc already anchored at
//! the same seed.
//!
//! The float trace can emit an unmatched return arc from a seed back along the
//! curve another arc already covered. Its dangling exit is not settled to the
//! seed, so the arrangement splits the chart side a few ulps away from the
//! seed and leaves a one-sided sliver cell at R3. Such an arc carries no new
//! partition information: the anchored arc already supplies that 1-cell.
//!
//! The decision is float-decided, never certified. An arc is dropped only when
//! its points really lie along the anchored arc in both faces' uv; a branch
//! leaving the seed in another direction, or an arc on another face pair, is
//! kept.

use std::collections::BTreeMap;

use super::float_trace::{FaceKey, SeedId, TraceArc};

/// The matched-point bound, in uv. Measured on arc 53 against arc 54: the
/// largest distance over the 126 points before the far seed is 1.95e-7 uv on
/// the right face and 1.39e-8 on the left face; the march step is 8.3e-3 uv.
pub(super) const RETRACE_UV_BOUND: f64 = 1.0e-6; // H-3: measured max 1.95e-7 uv, ~1e-4 of the 8.3e-3 march step

/// The allowed deviation of a tail point past the far seed, in uv. Measured
/// overshoot on arc 53: 1.83e-3 uv, less than one 8.3e-3 march step.
const RETRACE_TAIL_DEVIATION: f64 = 1.0e-2; // H-3: measured 1.83e-3 uv, one short march step

/// The allowed tail span from the anchored far seed, in uv. Measured far-seed
/// gap on arc 53: 1.38e-3 uv.
const RETRACE_TAIL_SPAN: f64 = 1.0e-2; // H-3: measured 1.38e-3 uv, one short march step

/// The arcs that reached each point class at an end, per face pair. A seed is
/// looked up through its class, so a curve traced to one member of a seed
/// class and retraced to another is one curve at one model point. Lookups
/// that compare the seed itself (the far end of an unmatched return trace)
/// test exact equality on the anchored arc.
#[derive(Debug, Default)]
pub struct Anchors {
    arcs: BTreeMap<(FaceKey, FaceKey, SeedId), Vec<usize>>,
    /// Each seed's class representative (its lowest member); a seed absent
    /// here is its own class.
    class: BTreeMap<SeedId, SeedId>,
}

impl Anchors {
    fn class_of(&self, seed: SeedId) -> SeedId {
        self.class.get(&seed).copied().unwrap_or(seed)
    }

    /// The arcs anchored at `seed`'s class on the face pair, in arc order.
    pub fn get(&self, key: &(FaceKey, FaceKey, SeedId)) -> Option<&Vec<usize>> {
        self.arcs.get(&(key.0, key.1, self.class_of(key.2)))
    }

    /// Whether any arc is anchored at `seed`'s class on the face pair.
    pub fn contains_key(&self, key: &(FaceKey, FaceKey, SeedId)) -> bool {
        self.get(key).is_some()
    }
}

/// Every seed an arc reached, in either direction, each its own class.
pub fn seeded_anchors(arcs: &[TraceArc]) -> Anchors {
    seeded_anchors_in_classes(arcs, &BTreeMap::new())
}

/// Every seed class an arc reached, in either direction, with the arc indices
/// that name it; `ids` is the identity table's class of each seed.
pub fn seeded_anchors_in_classes(arcs: &[TraceArc], ids: &BTreeMap<SeedId, u64>) -> Anchors {
    let mut anchors = Anchors::default();
    let mut first: BTreeMap<u64, SeedId> = BTreeMap::new();
    for (seed, id) in ids {
        let rep = *first.entry(*id).or_insert(*seed);
        anchors.class.insert(*seed, rep);
    }
    for (index, arc) in arcs.iter().enumerate() {
        if arc.unmatched {
            continue;
        }
        for reached in [arc.start, arc.end].into_iter().flatten() {
            // @allow(R2-if-let-drop): an end that reached no seed contributes no anchor; the arc keeps its typed stop
            let key = (arc.pair.0, arc.pair.1, anchors.class_of(reached));
            let slot = anchors.arcs.entry(key).or_default();
            if slot.contains(&index) {
                continue;
            }
            crate::boolean::witness::event_if("cover", "anchor_reused", !slot.is_empty()); // @witness(cover.anchor_reused)
            slot.push(index);
        }
    }
    anchors
}

/// The measurement carried by one dropped retrace.
#[derive(Debug)]
pub struct RetraceDrop {
    /// The largest point-to-anchored-polyline distance, over both faces.
    pub largest_distance: f64,
}

/// Whether `arc` is an unmatched return trace that really follows an anchored
/// arc on the same face pair. Returns the drop measurement when it does.
pub fn retrace_drop(arc: &TraceArc, arcs: &[TraceArc], anchors: &Anchors) -> Option<RetraceDrop> {
    if !arc.unmatched {
        return None;
    }
    let start = arc.start?;
    let candidates = anchors.get(&(arc.pair.0, arc.pair.1, start))?;
    for &index in candidates {
        let Some(anchored) = arcs.get(index) else {
            continue;
        };
        if anchored.unmatched || anchored.pair != arc.pair {
            continue;
        }
        let start_class = anchors.class_of(start);
        let far_at_start = if anchored.end.map(|s| anchors.class_of(s)) == Some(start_class) {
            true
        } else if anchored.start.map(|s| anchors.class_of(s)) == Some(start_class) {
            false
        } else {
            continue;
        };
        if let Some(largest_distance) = matches_retrace(arc, anchored, far_at_start) {
            return Some(RetraceDrop { largest_distance });
        }
    }
    None
}

fn matches_retrace(arc: &TraceArc, anchored: &TraceArc, far_at_start: bool) -> Option<f64> {
    let left = match_points(&arc.left_points, &anchored.left_points, far_at_start)?;
    let right = match_points(&arc.right_points, &anchored.right_points, far_at_start)?;
    Some(left.max(right))
}

fn match_points(candidate: &[[f64; 2]], anchored: &[[f64; 2]], far_at_start: bool) -> Option<f64> {
    if candidate.is_empty() || anchored.len() < 2 {
        return None;
    }
    let mut largest: f64 = 0.0; // H-3: initial largest distance
    let mut prefix = 0usize;
    while prefix < candidate.len() {
        // @allow(R2-silent-loss): prefix < candidate.len() is the loop guard; this break is the loop exit, not a dropped entity
        let Some(point) = candidate.get(prefix) else {
            break;
        };
        let distance = polyline_distance(*point, anchored);
        if distance > RETRACE_UV_BOUND {
            break;
        }
        largest = largest.max(distance);
        prefix += 1;
    }
    // A single common point is only the shared seed; it is not a retrace.
    if prefix < 2 {
        return None;
    }
    let far_uv = if far_at_start {
        anchored.first().copied()
    } else {
        anchored.last().copied()
    };
    let far_uv = far_uv?;
    if prefix == candidate.len() {
        return Some(largest);
    }
    let last_matched = prefix
        .checked_sub(1)
        .and_then(|index| candidate.get(index))?;
    // The matched prefix must reach the anchored far seed; only then is the
    // remainder a tail past it.
    if point_distance(*last_matched, far_uv) > RETRACE_TAIL_SPAN {
        return None;
    }
    for point in candidate.get(prefix..).unwrap_or(&[]) {
        let distance = polyline_distance(*point, anchored);
        if distance > RETRACE_TAIL_DEVIATION {
            return None;
        }
        if point_distance(*point, far_uv) > RETRACE_TAIL_SPAN {
            return None;
        }
        largest = largest.max(distance);
    }
    Some(largest)
}

fn polyline_distance(point: [f64; 2], polyline: &[[f64; 2]]) -> f64 {
    let mut best = f64::INFINITY;
    for pair in polyline.windows(2) {
        let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) else {
            // @allow(R2-silent-loss): windows(2) yields exactly two elements, so this else is unreachable
            continue;
        };
        best = best.min(segment_distance(point, a, b));
    }
    best
}

fn segment_distance(point: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let length = dx * dx + dy * dy;
    if length == 0.0 {
        // H-3: zero-length segment
        return point_distance(point, a);
    }
    let t = ((point[0] - a[0]) * dx + (point[1] - a[1]) * dy) / length;
    let t = t.clamp(0.0, 1.0); // H-3: clamp to the segment
    point_distance(point, [a[0] + t * dx, a[1] + t * dy])
}

fn point_distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    (dx * dx + dy * dy).sqrt()
}
