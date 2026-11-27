//! G-6: one ring segment's exact recorded net and its carrier class, derived
//! together from the recorded edge list (split out of `loft.rs`, which is over
//! the G9 size cap).

#![deny(clippy::unwrap_used)]

use super::*;
/// One authored ring segment's net, aligned with `ring.pts`, together with the
/// carrier class of that same segment. The net and the carrier MUST be aligned:
/// the ring builder stores one carrier per point, so a run boundary shifts the
/// class array by one relative to the segment array it is read against. The
/// recorded edge list is the authority here: a segment is a line exactly when
/// its endpoints are a recorded line edge, and a spline exactly when they are a
/// consecutive sample pair of a recorded spline, whichever slot that run's
/// trailing carrier landed in.
///
/// The wrap segment is the authored closing chord for an open ring and the
/// recorded last edge for a closed one (the same rule [`wrap_geom`] applies to
/// the carrier class).
///
/// A recorded spline edge is decomposed into its exact Bezier spans (the
/// span-wise Bernstein form over the recorded clamped knot vector). A ring
/// segment is that span whose two recorded sample endpoints it joins; a
/// reversal is the same span traversed backwards. Inserted/derived points
/// (which join no consecutive recorded sample pair) stay `Missing`: no net is
/// re-derived from samples (D9).
pub(super) fn segment_nets(
    edges: &[ProfileEdge],
    pts: &[P3],
    geoms: &[EdgeGeom],
    closed: bool,
) -> (Vec<SegmentNet>, Vec<EdgeGeom>, Vec<Option<u32>>) {
    let recorded = recorded_spans(edges);
    let line_pairs = recorded_line_pairs(edges);
    let spline_pairs = recorded_spline_pairs(edges);
    let m = pts.len();
    let mut out = Vec::with_capacity(m);
    let mut carriers = Vec::with_capacity(m);
    let mut smooth_groups = Vec::with_capacity(m);
    for i in 0..m {
        let j = (i + 1) % m;
        let a = pts[i];
        let b = pts[j];
        let wrap = j == 0;
        let authored_chord = wrap && (!closed || section_has_line_wrap(edges, pts));
        let (net, carrier, group) = if authored_chord {
            // The authored straight closing chord is exact by construction.
            (SegmentNet::Line([a, b]), EdgeGeom::Line, None)
        } else if pair_matches(&line_pairs, a, b) {
            (SegmentNet::Line([a, b]), EdgeGeom::Line, None)
        } else if pair_matches(&spline_pairs, a, b) {
            let found = recorded
                .iter()
                .find(|(from, to, _, _)| *from == a && *to == b)
                .map(|(_, _, curve, g)| (curve.clone(), *g))
                .or_else(|| {
                    recorded
                        .iter()
                        .find(|(from, to, _, _)| *from == b && *to == a)
                        .map(|(_, _, curve, g)| (curve.reversed(), *g))
                });
            match found {
                Some((curve, g)) => (SegmentNet::Curve(curve), EdgeGeom::Spline, Some(g)),
                None => (SegmentNet::Missing, EdgeGeom::Spline, None),
            }
        } else if on_recorded_chord(&spline_pairs, a, b) {
            // Reconciliation inserts a point by linear interpolation on the
            // chord between two recorded samples (`split_run`), so the leaf's
            // edge there IS that straight chord piece: its exact net is the
            // line, nothing is re-derived from samples.
            truck_shapeops::boolean::witness::event("leaf", "loft_inserted_chord_segment"); // @witness(leaf.loft_inserted_chord_segment)
            (SegmentNet::Line([a, b]), EdgeGeom::Line, None)
        } else {
            // A derived/inserted point joins no recorded sample pair. Its
            // parameter is not authored, so the segment stays Missing (D9);
            // the recorded run class is kept for the face's incidence type.
            (SegmentNet::Missing, geoms[i], None)
        };
        out.push(net);
        carriers.push(carrier);
        smooth_groups.push(group);
    }
    (out, carriers, smooth_groups)
}

/// The directed endpoint pairs of every recorded straight edge.
fn recorded_line_pairs(edges: &[ProfileEdge]) -> Vec<(P3, P3)> {
    edges
        .iter()
        .filter_map(|edge| match edge {
            ProfileEdge::Line { a, b } => Some((*a, *b)),
            ProfileEdge::Spline { .. }
            | ProfileEdge::Circle { .. }
            | ProfileEdge::Ellipse { .. }
            | ProfileEdge::Arc { .. } => None,
        })
        .collect()
}

/// Every consecutive sample pair of every recorded spline edge, whether or not
/// the edge records a rational net.
fn recorded_spline_pairs(edges: &[ProfileEdge]) -> Vec<(P3, P3)> {
    let mut out = Vec::new();
    for edge in edges {
        let ProfileEdge::Spline { points, .. } = edge else {
            continue;
        };
        for pair in points.windows(2) {
            out.push((pair[0], pair[1]));
        }
    }
    out
}

/// Whether `a` and `b` both lie on the chord of one recorded sample pair (an
/// inserted chord point and a sample, or two inserted points), within a
/// rounding band of the chord length.
fn on_recorded_chord(pairs: &[(P3, P3)], a: P3, b: P3) -> bool {
    pairs.iter().any(|(from, to)| {
        let chord = sub(*to, *from);
        let length2 = dot(chord, chord);
        if !(length2 > 0.0) {
            return false;
        }
        let band = 1.0e-9 * length2.sqrt();
        [a, b].iter().all(|point| {
            let offset = sub(*point, *from);
            let t = dot(offset, chord) / length2;
            if !(-1.0e-12..=1.0 + 1.0e-12).contains(&t) {
                return false;
            }
            let foot = sub(offset, [chord[0] * t, chord[1] * t, chord[2] * t]);
            dot(foot, foot).sqrt() <= band
        })
    })
}

/// Whether `(a, b)` is one of the recorded directed pairs, in either traversal.
fn pair_matches(pairs: &[(P3, P3)], a: P3, b: P3) -> bool {
    pairs
        .iter()
        .any(|(from, to)| (*from == a && *to == b) || (*from == b && *to == a))
}
