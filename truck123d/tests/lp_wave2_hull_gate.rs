//! LP-WAVE2-HULL-GATE required suite -- the certified control-hull no-curve
//! exit (Wave II.1 of `docs/EXCLUSION_FIRST_BUILD_SPEC.md`).
//!
//! W2 landed the G2' hull-separation depth histogram as a counter-only trace
//! instrument. This packet promotes the same device to control flow: a pair
//! whose adaptive complete cover certifies separation carries no characteristic
//! curve, so its seed stage exits before the leaf cover and the dovetail. The
//! verdict is the exact `Expansion` sign row inside `separation_certificate`
//! (vendor truck-certified/src/bvh.rs); the float direction search only proposes
//! candidate directions.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) a separated-net fixture pair (known ground truth: no curve) exits at the
//!     gate with the census recording the first-fires depth, and an
//!     adaptive-depth pair exits too;
//! (b) an intersecting fixture pair does NOT exit -- it falls through to the
//!     same never-separates verdict as the pre-packet counter;
//! (c) the L2/L3/RES-POLY batteries' curve-bearing fixture family is never
//!     exited (certified set equal), while a disjoint-by-sign pair is exited
//!     (certified set grown);
//! (d) the trace keys appear in the frozen append-only positions and the landed
//!     per-pair line shape is byte-identical with `gate=` appended last;
//! (e) the production bridge is wired to the gate;
//! (f) determinism: identical input gives an identical verdict.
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
    HullControlNet, HullControlPair, format_hull_sep_diag, format_hull_sep_diag_gate,
    hull_gate_exit, hull_gate_exit_from_census, separation_depth_histogram,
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
/// passes to either side of it (the W2 exact-depth fixture).
fn arch() -> HullControlNet {
    net(
        3,
        1,
        vec![[0.0, 0.0, 0.0], [0.5, 2.0, 0.0], [1.0, 0.0, 0.0]],
    )
}

/// The two crossing diagonals: a pair with a certified contact point, so no
/// subdivision can ever separate a cell pair that still contains the contact.
fn intersecting() -> HullControlPair {
    HullControlPair::new(
        net(2, 1, vec![[0.0, 0.0, 0.0], [2.0, 2.0, 0.0]]),
        net(2, 1, vec![[0.0, 2.0, 0.0], [2.0, 0.0, 0.0]]),
    )
}

/// The RES-POLY / L2 / L3 transversal fixture's dehomogenized control nets
/// (`transversal_homogeneous` at unit weight): the pair carries the contact
/// curve `u = 0.5`, `s = 0.3`, `t = 0.5 + 0.3 v`, so the certified seed set
/// must stay untouched.
fn transversal_nets() -> HullControlPair {
    let p = net(
        2,
        2,
        vec![
            [0.0, 0.0, 0.1],
            [0.0, 0.0, -0.2],
            [1.0, 0.0, 0.1],
            [1.0, 0.0, -0.2],
        ],
    );
    let q = net(
        2,
        2,
        vec![
            [0.5, 0.3, 0.6],
            [0.5, 0.3, -0.4],
            [0.5, -0.7, 0.6],
            [0.5, -0.7, -0.4],
        ],
    );
    HullControlPair::new(p, q)
}

/// The L3 disjoint-by-sign fixture's dehomogenized control nets: the raw
/// numerator hulls overlap on every axis, yet the rational control points are
/// separated in `x` (`p_x in [5, 6]` against `q_x in [5/1.3, 5.5/1.3]`), so the
/// gate certifies the pair no-curve at the root.
fn disjoint_by_sign_nets() -> HullControlPair {
    let p = net(
        2,
        2,
        vec![
            [5.0, 0.0, 0.0],
            [6.0, 1.0, 0.0],
            [6.0, 0.0, 1.0],
            [5.0, 1.0, 1.0],
        ],
    );
    let weight = 1.3;
    let q = net(
        2,
        2,
        vec![
            [5.0 / weight, 0.0, 0.0],
            [5.5 / weight, 1.0, 0.0],
            [5.5 / weight, 0.0, 1.0],
            [5.0 / weight, 1.0, 1.0],
        ],
    );
    HullControlPair::new(p, q)
}

// ---------------------------------------------------------------------------
// (a) A separated-net pair exits at the gate, the census recording it.
// ---------------------------------------------------------------------------

#[test]
fn separated_pair_exits_at_the_gate_with_the_census_recording_it() {
    let pair = HullControlPair::new(quad(0.0), quad(5.0));
    assert!(hull_gate_exit(&pair), "a separated pair must exit the gate");

    let census = separation_depth_histogram(&pair);
    assert_eq!(census.pairs, 1);
    assert_eq!(census.never, 0, "the cover certified separation");
    assert_eq!(
        census.depths.get(&0).copied(),
        Some(1),
        "a root-separated pair certifies at depth 0"
    );
    assert!(hull_gate_exit_from_census(&census));
}

#[test]
fn adaptive_depth_pair_exits_at_the_gate() {
    // The arch's control hull straddles the mid-height segment, so the root
    // cannot separate; the adaptive cover certifies at depth 2 and the gate
    // exits all the same.
    let pair = HullControlPair::new(arch(), segment(0.3, 0.7, 0.5));
    assert!(
        separation_certificate(pair.a().points(), pair.b().points()).is_none(),
        "the arch fixture must require subdivision at the root"
    );
    let census = separation_depth_histogram(&pair);
    assert_eq!(census.never, 0);
    assert_eq!(census.depths.keys().copied().collect::<Vec<_>>(), vec![2]);
    assert!(
        hull_gate_exit(&pair),
        "the adaptive complete cover is a certified no-curve exit"
    );
}

// ---------------------------------------------------------------------------
// (b) An intersecting pair does NOT exit: identical to the pre-packet verdict.
// ---------------------------------------------------------------------------

#[test]
fn intersecting_pair_does_not_exit_and_falls_through() {
    let pair = intersecting();
    assert!(
        separation_certificate(pair.a().points(), pair.b().points()).is_none(),
        "the coarse hulls must overlap at the root"
    );
    assert!(
        !hull_gate_exit(&pair),
        "an intersecting pair must fall through, not exit"
    );

    let census = separation_depth_histogram(&pair);
    assert_eq!(census.never, 1, "an intersecting pair never separates");
    assert!(census.depths.is_empty());
    assert!(!hull_gate_exit_from_census(&census));
}

// ---------------------------------------------------------------------------
// (c) Certified sets on the L2/L3/RES-POLY batteries are equal-or-grown.
// ---------------------------------------------------------------------------

#[test]
fn certified_sets_on_the_batteries_are_equal_or_grown() {
    // The batteries' curve-bearing transversal family: the gate must NOT exit,
    // so the landed seed path runs unchanged and the certified set is equal.
    let curve_bearing = transversal_nets();
    assert!(
        !hull_gate_exit(&curve_bearing),
        "a curve-bearing battery fixture must never exit the gate"
    );
    let census = separation_depth_histogram(&curve_bearing);
    assert_eq!(
        census.never, 1,
        "the curve-bearing pair never certifies a complete cover"
    );

    // The L3 disjoint-by-sign family: the gate exits it as no-curve (the sign
    // route also closes it at depth 0), so the certified set is equal-or-grown.
    let disjoint = disjoint_by_sign_nets();
    assert!(
        hull_gate_exit(&disjoint),
        "the disjoint-by-sign pair is a certified no-curve exit"
    );
    let census = separation_depth_histogram(&disjoint);
    assert_eq!(census.never, 0);
    assert_eq!(
        census.depths.get(&0).copied(),
        Some(1),
        "the separated rational control points certify at the root"
    );
}

// ---------------------------------------------------------------------------
// (d) The trace keys are appended in the frozen positions.
// ---------------------------------------------------------------------------

#[test]
fn trace_keys_are_appended_in_the_frozen_positions() {
    // The landed per-pair shape is byte-identical, with `gate=` appended LAST.
    assert_eq!(
        format_hull_sep_diag(3, Some(2), 17),
        "hull_sep_diag candidate=3 depth=2 nodes=17"
    );
    assert_eq!(
        format_hull_sep_diag_gate(3, Some(2), 17, true),
        "hull_sep_diag candidate=3 depth=2 nodes=17 gate=true"
    );
    assert_eq!(
        format_hull_sep_diag_gate(4, None, 31, false),
        "hull_sep_diag candidate=4 depth=never nodes=31 gate=false"
    );

    // The aggregate trace carries `hull_gate_exits` after the landed W2 keys.
    let bridge = include_str!("../src/bd_bridge.rs");
    let line = bridge
        .lines()
        .find(|line| line.contains("trace_projection candidate_pairs="))
        .expect("the trace_projection format string must be present");
    assert!(
        line.contains("hull_sep_hist={} hull_sep_never={} hull_gate_exits={}"),
        "hull_gate_exits must be appended after the landed W2 keys"
    );
}

// ---------------------------------------------------------------------------
// (e) The production bridge is wired to the gate.
// ---------------------------------------------------------------------------

#[test]
fn the_gate_is_wired_into_the_bridge_census() {
    let bridge = include_str!("../src/bd_bridge.rs");
    for present in [
        "hull_gate_exits",
        "hull_gate_exit_from_census",
        "format_hull_sep_diag_gate",
    ] {
        assert!(
            bridge.contains(present),
            "the LP-WAVE2-HULL-GATE wiring `{present}` must appear in bd_bridge"
        );
    }

    let gate = include_str!("../src/atlas/hull_gate.rs");
    for present in [
        "pub fn hull_gate_exit(",
        "pub fn hull_gate_exit_from_census(",
        "pub fn format_hull_sep_diag_gate(",
    ] {
        assert!(
            gate.contains(present),
            "the LP-WAVE2-HULL-GATE surface `{present}` must appear in hull_gate"
        );
    }
}

// ---------------------------------------------------------------------------
// (f) Determinism and the frozen census rule.
// ---------------------------------------------------------------------------

#[test]
fn the_gate_verdict_is_the_frozen_census_rule() {
    for pair in [
        HullControlPair::new(quad(0.0), quad(5.0)),
        HullControlPair::new(arch(), segment(0.3, 0.7, 0.5)),
        intersecting(),
        transversal_nets(),
        disjoint_by_sign_nets(),
    ] {
        let census = separation_depth_histogram(&pair);
        let rule = census.never == 0;
        assert_eq!(hull_gate_exit(&pair), rule);
        assert_eq!(hull_gate_exit_from_census(&census), rule);
    }
}

#[test]
fn the_gate_is_deterministic() {
    for pair in [intersecting(), transversal_nets(), disjoint_by_sign_nets()] {
        assert_eq!(hull_gate_exit(&pair), hull_gate_exit(&pair));
        assert_eq!(
            separation_depth_histogram(&pair),
            separation_depth_histogram(&pair)
        );
    }
}
