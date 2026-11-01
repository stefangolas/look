//! LP-W2-G2-HULL-HISTOGRAM required suite -- the G2' hull-separation depth
//! histogram counter.
//!
//! The A1 identity makes the exclusion test 3D control-hull separation; the
//! certified device is `truck_certified::bvh::separation_certificate` (float
//! direction search, exact `Expansion` sign row, outward-rounded). This leaf
//! wires it as a per-candidate-pair counter: subdivide the Euclidean control
//! nets adaptively and record the depth at which a complete cover certifies
//! separation, or the never-separates marker.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) unit-weight fixture pairs with KNOWN ground truth: a separated pair
//!     certifies at its exact adaptive depth (`2` for the arch fixture), an
//!     intersecting pair never separates, and a root-separated pair certifies
//!     at depth `0`;
//! (b) heredity: a parent that separates at depth `0` has every subdivided
//!     child histogram consistent (each child certifies at depth `0`);
//! (c) the trace emission carries the aggregate keys and the per-pair line in
//!     the frozen shapes, and the production bridge is wired to them;
//! (d) determinism: identical input gives an identical census.
//!
//! `hull_gate` names only `truck_certified::bvh::separation_certificate`, so the
//! suite compiles it directly with `#[path]` (the LP-DIAG-1 / LP-L3 precedent).

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments
)]

pub use truck123d::test_internals::hull_gate as atlas_hull_gate;

use atlas_hull_gate::{
    HULL_SEP_MAX_DEPTH, HullControlNet, HullControlPair, HullSeparationCensus,
    format_hull_sep_diag, format_hull_sep_hist, separation_depth_histogram,
};
use truck_certified::bvh::separation_certificate;

// ---------------------------------------------------------------------------
// Control-net fixtures.
// ---------------------------------------------------------------------------

fn net(rows: usize, cols: usize, points: Vec<[f64; 3]>) -> HullControlNet {
    HullControlNet::new(rows, cols, points).expect("a well-formed control net")
}

/// A flat `2 x 2` bilinear quad in the `z = 0` plane, translated by `dx`.
fn quad(dx: f64) -> HullControlNet {
    net(
        2,
        2,
        vec![
            [dx, 0.0, 0.0],
            [dx + 1.0, 0.0, 0.0],
            [dx, 1.0, 0.0],
            [dx + 1.0, 1.0, 0.0],
        ],
    )
}

/// The `2 x 1` horizontal segment `x in [x0, x1]` at `y = y0` (a control curve).
fn segment(x0: f64, x1: f64, y0: f64) -> HullControlNet {
    net(2, 1, vec![[x0, y0, 0.0], [x1, y0, 0.0]])
}

/// The `3 x 1` quadratic arch `(0,0) -> (0.5,2) -> (1,0)`: the control hull is
/// the triangle that straddles the mid-height segment while the curve itself
/// passes to either side of it.
fn arch() -> HullControlNet {
    net(
        3,
        1,
        vec![[0.0, 0.0, 0.0], [0.5, 2.0, 0.0], [1.0, 0.0, 0.0]],
    )
}

// ---------------------------------------------------------------------------
// (a) Known ground truth: depth 0, exact positive depth, and never.
// ---------------------------------------------------------------------------

#[test]
fn root_separated_pair_certifies_at_depth_zero() {
    let pair = HullControlPair::new(quad(0.0), quad(5.0));
    let census = separation_depth_histogram(&pair);
    assert_eq!(census.pairs, 1);
    assert_eq!(census.never, 0);
    assert_eq!(census.nodes, 1, "the root certificate fires immediately");
    assert_eq!(
        census.depths.get(&0).copied(),
        Some(1),
        "a root-separated pair certifies at depth 0"
    );
}

#[test]
fn intersecting_pair_never_separates() {
    // The two diagonals cross at the shared point (1, 1, 0): no subdivision of
    // either net can ever separate a cell pair that still contains the contact.
    let a = net(2, 1, vec![[0.0, 0.0, 0.0], [2.0, 2.0, 0.0]]);
    let b = net(2, 1, vec![[0.0, 2.0, 0.0], [2.0, 0.0, 0.0]]);
    let pair = HullControlPair::new(a, b);
    assert!(
        separation_certificate(pair.a().points(), pair.b().points()).is_none(),
        "the coarse hulls must overlap at the root"
    );
    let census = separation_depth_histogram(&pair);
    assert_eq!(census.never, 1, "an intersecting pair never separates");
    assert!(
        census.depths.is_empty(),
        "no depth is recorded for a never-separated pair"
    );
    assert!(census.nodes >= 1);
}

#[test]
fn disjoint_with_overlapping_hulls_separates_at_its_exact_depth() {
    // The arch's control hull straddles the mid-height segment, so the root
    // cannot separate; the adaptive cover first certifies at exactly depth 2.
    let pair = HullControlPair::new(arch(), segment(0.3, 0.7, 0.5));
    assert!(
        separation_certificate(pair.a().points(), pair.b().points()).is_none(),
        "the arch fixture must require subdivision at the root"
    );
    let census = separation_depth_histogram(&pair);
    assert_eq!(census.never, 0);
    assert_eq!(
        census.depths.keys().copied().collect::<Vec<_>>(),
        vec![2],
        "the separated arch pair certifies at its exact adaptive depth"
    );
    assert_eq!(census.depths.get(&2).copied(), Some(1));
    assert!(
        census.nodes > 1,
        "the adaptive cover visited more than the root"
    );
    assert!(
        (census.depths.keys().next().copied().unwrap_or(0)) <= HULL_SEP_MAX_DEPTH,
        "the recorded depth respects the ceiling"
    );
}

// ---------------------------------------------------------------------------
// (b) Heredity: a parent certificate inherits to the subdivided children.
// ---------------------------------------------------------------------------

#[test]
fn separation_inherits_to_the_subdivided_children() {
    let a = quad(0.0);
    let b = quad(5.0);
    let pair = HullControlPair::new(a.clone(), b.clone());
    let parent = separation_depth_histogram(&pair);
    assert_eq!(
        parent.depths.get(&0).copied(),
        Some(1),
        "the parent certifies at depth 0"
    );

    // Every child pair of the split parent certifies at depth 0 too: a child's
    // control hull is contained in its parent's, so the parent certificate
    // inherits (the histogram stays consistent).
    let (a0, a1) = a.split();
    let (b0, b1) = b.split();
    for child in [
        HullControlPair::new(a0.clone(), b.clone()),
        HullControlPair::new(a1.clone(), b.clone()),
        HullControlPair::new(a.clone(), b0.clone()),
        HullControlPair::new(a.clone(), b1.clone()),
        HullControlPair::new(a0.clone(), b0.clone()),
        HullControlPair::new(a1.clone(), b1.clone()),
    ] {
        let census = separation_depth_histogram(&child);
        assert_eq!(
            census.depths.get(&0).copied(),
            Some(1),
            "a child of a separated parent certifies at depth 0"
        );
        assert_eq!(census.never, 0);
    }
}

// ---------------------------------------------------------------------------
// (c) The trace emission shapes and the production wiring.
// ---------------------------------------------------------------------------

#[test]
fn per_pair_diag_trace_body_has_the_frozen_shape() {
    assert_eq!(
        format_hull_sep_diag(3, Some(2), 17),
        "hull_sep_diag candidate=3 depth=2 nodes=17"
    );
    assert_eq!(
        format_hull_sep_diag(4, None, 31),
        "hull_sep_diag candidate=4 depth=never nodes=31"
    );
}

#[test]
fn aggregate_trace_body_has_the_frozen_shape() {
    let mut census = HullSeparationCensus::default();
    census.depths.insert(0, 5);
    census.depths.insert(1, 3);
    census.depths.insert(2, 1);
    census.never = 2;
    assert_eq!(
        census.format_aggregate(),
        "hull_sep_hist=0:5,1:3,2:1 hull_sep_never=2"
    );

    let mut histogram = std::collections::BTreeMap::new();
    histogram.insert(4, 7);
    assert_eq!(format_hull_sep_hist(&histogram), "4:7");
    assert_eq!(format_hull_sep_hist(&std::collections::BTreeMap::new()), "");
}

#[test]
fn the_counter_is_wired_into_the_bridge_census() {
    let bridge = include_str!("../src/bd_bridge.rs");
    for present in [
        "mod atlas_hull_gate",
        "record_hull_separation",
        "hull_control_net_of",
        "hull_sep_depths",
        "hull_sep_never",
        "hull_sep_nodes",
        "hull_sep_pairs",
        "format_hull_sep_diag",
        "format_hull_sep_hist",
    ] {
        assert!(
            bridge.contains(present),
            "the LP-W2-G2-HULL-HISTOGRAM wiring `{present}` must appear in bd_bridge"
        );
    }
    let line = bridge
        .lines()
        .find(|line| line.contains("trace_projection candidate_pairs="))
        .expect("the trace_projection format string must be present");
    for field in ["hull_sep_hist={}", "hull_sep_never={}"] {
        assert!(
            line.contains(field),
            "trace_projection must carry the appended `{field}`"
        );
    }
}

// ---------------------------------------------------------------------------
// (d) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn the_histogram_is_deterministic() {
    let pair = HullControlPair::new(arch(), segment(0.3, 0.7, 0.5));
    assert_eq!(
        separation_depth_histogram(&pair),
        separation_depth_histogram(&pair)
    );

    let intersecting = HullControlPair::new(
        net(2, 1, vec![[0.0, 0.0, 0.0], [2.0, 2.0, 0.0]]),
        net(2, 1, vec![[0.0, 2.0, 0.0], [2.0, 0.0, 0.0]]),
    );
    assert_eq!(
        separation_depth_histogram(&intersecting),
        separation_depth_histogram(&intersecting)
    );
}
