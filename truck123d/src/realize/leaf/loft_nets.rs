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
) -> (Vec<SegmentNet>, Vec<EdgeGeom>) {
    let recorded = recorded_spans(edges);
    let line_pairs = recorded_line_pairs(edges);
    let spline_pairs = recorded_spline_pairs(edges);
    let m = pts.len();
    let mut out = Vec::with_capacity(m);
    let mut carriers = Vec::with_capacity(m);
    for i in 0..m {
        let j = (i + 1) % m;
        let a = pts[i];
        let b = pts[j];
        let wrap = j == 0;
        let authored_chord = wrap && (!closed || section_has_line_wrap(edges, pts));
        let (net, carrier) = if authored_chord {
            // The authored straight closing chord is exact by construction.
            (SegmentNet::Line([a, b]), EdgeGeom::Line)
        } else if pair_matches(&line_pairs, a, b) {
            (SegmentNet::Line([a, b]), EdgeGeom::Line)
        } else if pair_matches(&spline_pairs, a, b) {
            let curve = recorded
                .iter()
                .find(|(from, to, _)| *from == a && *to == b)
                .map(|(_, _, curve)| curve.clone())
                .or_else(|| {
                    recorded
                        .iter()
                        .find(|(from, to, _)| *from == b && *to == a)
                        .map(|(_, _, curve)| curve.reversed())
                });
            let net = match curve {
                Some(curve) => SegmentNet::Curve(curve),
                None => SegmentNet::Missing,
            };
            (net, EdgeGeom::Spline)
        } else {
            // A derived/inserted point joins no recorded sample pair. Its
            // parameter is not authored, so the segment stays Missing (D9);
            // the recorded run class is kept for the face's incidence type.
            (SegmentNet::Missing, geoms[i])
        };
        out.push(net);
        carriers.push(carrier);
    }
    (out, carriers)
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

/// Whether `(a, b)` is one of the recorded directed pairs, in either traversal.
fn pair_matches(pairs: &[(P3, P3)], a: P3, b: P3) -> bool {
    pairs
        .iter()
        .any(|(from, to)| (*from == a && *to == b) || (*from == b && *to == a))
}
