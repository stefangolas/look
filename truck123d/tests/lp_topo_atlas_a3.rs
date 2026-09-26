//! TOPO-ATLAS-A3 required suite -- certified regular arc boxes and the
//! projected arrangement (contact-atlas Parts IV-VI, Theorems 7-9, Cor 8.1,
//! 9.1).
//!
//! Theorem 8 certifies a unique contact graph through a parameter box: for the
//! split `x = (u, v, s)`, `tau = t`, the parametric Krawczyk inclusion
//! `K(Y,T) subset int Y` proves exactly one `x = phi(tau)` in `Y` for every
//! `tau in T` (a certified regular arc box). Corollary 8.1 gives the no-branching
//! assertion; Theorem 17's continuation stitches adjacent segments; the landed
//! `arrangement` machinery certifies the projected face structure and its Euler
//! self-check.
//!
//! The fixtures pin the packet's four done-when properties:
//!
//! 1. `transversal_pair_certifies_as_graph` -- the analytic oracle
//!    `F = (u - 1/2, v - 1/2, s - t)` certifies as a graph over `tau = t`, and a
//!    graph box that cannot strictly contain the image refuses typed.
//! 2. `continuation_across_two_segments_matches_endpoints` -- two `tau`-adjacent
//!    arc boxes stitch with matching certified graph intervals (canonically
//!    ordered); a non-adjacent pair refuses.
//! 3. `no_branching_on_known_simple_box` -- the certified inclusion is the Cor
//!    8.1 no-branching assertion; a malformed record whose image is not strictly
//!    interior fails it.
//! 4. `arrangement_euler_check_on_two_arcs` -- a synthetic two-trace
//!    configuration builds an arrangement whose `V - E + F = 1 + c` holds and
//!    whose bounded faces are the `arrangement_faces_certified` count.
//!
//! `characteristic`/`arrangement` are leaves of the (private) `bd_bridge` module
//! tree, so this suite compiles them directly with `#[path]` under an `atlas`
//! alias (the LP-TOPO-LOCAL-DE / atlas_arrangement precedent).

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::redundant_closure,
    clippy::approx_constant,
    dead_code,
    unused_imports
)]

#[path = "../src/atlas/contract.rs"]
pub mod contract;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod chart_inclusion;

#[path = "../src/atlas/margin.rs"]
pub mod margin;

#[path = "../src/atlas/characteristic.rs"]
pub mod characteristic;

#[path = "../src/atlas/arrangement.rs"]
pub mod arrangement;

mod atlas {
    pub use crate::{arrangement, characteristic, chart_inclusion, contract, margin};

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the `arrangement` module's `AtlasRefusal` mapping.
    pub mod refusal {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
            TransversalityUncertified,
            TraceAdjacencyUncertified,
            ArrangementUncertified,
        }
    }
}

use atlas::arrangement::{Arrangement, ChartProjection, ProjectedTrace, certify_arc_arrangement};
use atlas::characteristic::{
    ArcRefusal, Box4, CharacteristicPair, Point4, RegularArc, arc_atlas_census,
    certify_regular_arc, continue_arcs, format_arc_atlas_diag, record_arrangement_faces_certified,
    reset_arc_atlas_census,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};

// ---------------------------------------------------------------------------
// Interval helpers (mirrors of the leaf's outward-rounded operators).
// ---------------------------------------------------------------------------

fn deg(x: f64) -> Interval {
    [x, x]
}

fn iv_sub(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] - b[1]), next_up(a[1] - b[0])]
}

// ---------------------------------------------------------------------------
// The analytic oracle: `F(u,v,s,t) = (u - 1/2, v - 1/2, s - t)`.
//
// Its zero set is the graph `u = 1/2`, `v = 1/2`, `s = t`; `D_xF` (x = u,v,s)
// is the identity, so the parametric Krawczyk certificate closes exactly. The
// other trait methods are unused by the graph certificate and return zeros.
// ---------------------------------------------------------------------------

struct GraphPair;

impl CharacteristicPair for GraphPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        [x[0] - 0.5, x[1] - 0.5, x[2] - x[3]]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        [
            iv_sub(b[0], deg(0.5)),
            iv_sub(b[1], deg(0.5)),
            iv_sub(b[2], b[3]),
        ]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        [
            [deg(1.0), deg(0.0), deg(0.0), deg(0.0)],
            [deg(0.0), deg(1.0), deg(0.0), deg(0.0)],
            [deg(0.0), deg(0.0), deg(1.0), deg(-1.0)],
        ]
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }
}

/// A box with the graph coordinates `u, v, s` at their intervals and the
/// marching coordinate `tau = t` at `[tau_lo, tau_hi]`.
fn graph_domain(u: Interval, v: Interval, s: Interval, tau: Interval) -> Box4 {
    [u, v, s, tau]
}

/// The standard arc box: `u, v` tight about `1/2`, `s` in `[0.1, 0.9]`, `t`
/// in `[tau_lo, tau_hi]`.
fn standard_domain(tau_lo: f64, tau_hi: f64) -> Box4 {
    graph_domain([0.4, 0.6], [0.4, 0.6], [0.1, 0.9], [tau_lo, tau_hi])
}

// ---------------------------------------------------------------------------
// (1) The synthetic transversal pair certifies as a graph (the analytic oracle).
// ---------------------------------------------------------------------------

#[test]
fn transversal_pair_certifies_as_graph() {
    reset_arc_atlas_census();
    let pair = GraphPair;
    let domain = standard_domain(0.2, 0.8);

    let arc = certify_regular_arc(&pair, &domain).expect("the oracle must certify");
    assert_eq!(arc.tau, 3, "the packet split is x=(u,v,s), tau=t");
    assert_eq!(arc.graph_axes, [0, 1, 2]);
    assert_eq!(arc.graph[0], [0.4, 0.6]);
    assert_eq!(arc.graph[2], [0.1, 0.9]);
    // The image is the graph `(1/2, 1/2, t)` enclosed by the box.
    assert!(arc.image[0][0] <= 0.5 && arc.image[0][1] >= 0.5);
    assert!(arc.image[2][0] <= 0.2 && arc.image[2][1] >= 0.8);
    assert!(arc.image[2][0] > arc.graph[2][0] && arc.image[2][1] < arc.graph[2][1]);
    assert!(arc.minor_margin > 0.0, "the graph minor is nonsingular");
    assert!(arc.no_branching(), "Cor 8.1: exactly one strand");
    assert_eq!(arc_atlas_census().arc_boxes, 1);

    // A graph box that cannot strictly contain the image refuses typed, never a
    // default certificate (Theorem 8's inclusion is the certificate).
    let too_tight = graph_domain([0.4, 0.6], [0.4, 0.6], [0.2, 0.8], [0.2, 0.8]);
    assert_eq!(
        certify_regular_arc(&pair, &too_tight),
        Err(ArcRefusal::NoGraphCertificate)
    );
    assert_eq!(
        ArcRefusal::NoGraphCertificate.code(),
        "no_graph_certificate"
    );
    assert_eq!(
        arc_atlas_census().arc_boxes,
        1,
        "a refusal is not an arc box"
    );
}

// ---------------------------------------------------------------------------
// (2) Continuation across two segments with matching endpoints (Theorem 17).
// ---------------------------------------------------------------------------

#[test]
fn continuation_across_two_segments_matches_endpoints() {
    reset_arc_atlas_census();
    let pair = GraphPair;
    let left = certify_regular_arc(&pair, &standard_domain(0.2, 0.5)).expect("left segment");
    let right = certify_regular_arc(&pair, &standard_domain(0.5, 0.8)).expect("right segment");
    assert_eq!(arc_atlas_census().arc_boxes, 2);

    // Supplied in reverse order: the chain is ordered by ascending tau.
    let chain = continue_arcs(&[right, left.clone()]).expect("the segments stitch");
    assert_eq!(chain.continuation_steps, 1);
    assert_eq!(chain.arcs.len(), 2);
    assert_eq!(chain.arcs[0].tau_interval(), [0.2, 0.5]);
    assert_eq!(chain.arcs[1].tau_interval(), [0.5, 0.8]);
    assert_eq!(arc_atlas_census().arc_continuation_steps, 1);

    // A non-face-adjacent pair refuses the continuation rather than guessing.
    let far = certify_regular_arc(&pair, &standard_domain(0.6, 0.85)).expect("far segment");
    assert_eq!(
        continue_arcs(&[left.clone(), far]),
        Err(ArcRefusal::NoGraphCertificate)
    );
}

// ---------------------------------------------------------------------------
// (3) The no-branching assertion on a known-simple box (Cor 8.1).
// ---------------------------------------------------------------------------

#[test]
fn no_branching_on_known_simple_box() {
    reset_arc_atlas_census();
    let arc = certify_regular_arc(&GraphPair, &standard_domain(0.2, 0.8)).expect("simple box");
    // The inclusion is strict on every graph axis.
    for axis in 0..3 {
        assert!(arc.image[axis][0] > arc.graph[axis][0]);
        assert!(arc.image[axis][1] < arc.graph[axis][1]);
    }
    assert!(arc.no_branching());

    // A malformed record whose image equals its graph box fails the assertion:
    // a non-strict inclusion proves existence only, not uniqueness.
    let mut malformed: RegularArc = arc;
    malformed.image = malformed.graph;
    assert!(!malformed.no_branching());
}

// ---------------------------------------------------------------------------
// (4) The projected arrangement's Euler check on a synthetic two-arc
//     configuration.
// ---------------------------------------------------------------------------

fn square_loop(id: u64, x0: f64, y0: f64, x1: f64, y1: f64, half_width: f64) -> ProjectedTrace {
    ProjectedTrace::new(
        id,
        vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
        true,
        half_width,
    )
}

#[test]
fn arrangement_euler_check_on_two_arcs() {
    reset_arc_atlas_census();
    // Box A projects to `[0, 2]^2`, box B to `[1, 3]^2`; they cross at `(2, 1)`
    // and `(1, 2)`. Hand-derived: V = 10, E = 12, F = 4 (A n B, A \ B, B \ A and
    // the unbounded cell), c = 1, so V - E + F = 2 = 1 + c.
    let projection = ChartProjection {
        lo: [0.0, 0.0],
        hi: [3.0, 3.0],
        traces: vec![
            square_loop(1, 0.0, 0.0, 2.0, 2.0, 1.0e-6),
            square_loop(2, 1.0, 1.0, 3.0, 3.0, 1.0e-6),
        ],
    };
    let certified = certify_arc_arrangement(&projection).expect("the two arcs must build");
    assert_eq!(certified.euler_table(), (10, 12, 4, 1, true));
    assert!(certified.euler_satisfied);
    assert_eq!(certified.faces_certified, 3, "three bounded cells");

    record_arrangement_faces_certified(certified.faces_certified as u64);
    assert_eq!(arc_atlas_census().arrangement_faces_certified, 3);
}

// ---------------------------------------------------------------------------
// (5) The diag line carries every packet counter.
// ---------------------------------------------------------------------------

#[test]
fn arc_atlas_diag_has_the_required_keys() {
    reset_arc_atlas_census();
    let diag = format_arc_atlas_diag(&arc_atlas_census());
    assert!(diag.starts_with("arc_atlas_diag "));
    for key in [
        "arc_boxes=0",
        "arc_continuation_steps=0",
        "arrangement_faces_certified=0",
    ] {
        assert!(diag.contains(key), "missing key {key} in {diag:?}");
    }
}
