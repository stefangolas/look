//! BO-060 required suite (truck-shapeops side): the D1 classify wiring.
//!
//! Coverage (PACKET.md D1 / L-decision-trace):
//! - [`spline_decision_trace`] lifts a real two-node C3 component into a
//!   [`SplineDecisionTrace`]: one certified seed per mesh parity-graph
//!   component (the leading node's enclosure), the remaining certified node
//!   enclosures as trace boxes, and one per-adjacency contact order;
//! - the produced trace drives [`classify_spline_pair`]: the `Flip` arc flips
//!   the propagated membership bit and every decision is graded in the C1
//!   ledger;
//! - [`classify_pair`] routes a spline-origin mesh through the graded route and
//!   unwraps the `Delivered` into the `FragmentClassification`
//!   `decide_and_assemble` consumes;
//! - the empty-trace input still refuses typed (the BO-020 pin) with the frozen
//!   located vocabulary, never a panic.
//!
//! Every float comparison carries `// H-3` on the same line.

#![deny(clippy::unwrap_used)]

use truck_base::cgmath64::Point3;
use truck_epistemics::{P2Grade, Policy, PropertyId, RefusalKind};
use truck_evidence::{SplineCertifiedBox, SplinePairComponent, SplinePairNode, SplinePairTerminal};
use truck_geometry::canonical::{Curve, Surface};
use truck_geometry::specifieds::{Line, Plane};
use truck_shapeops::boolean::classify::{
    classify_pair, classify_spline_pair, spline_decision_trace,
};
use truck_shapeops::boolean::split::{
    AdjacencyParity, Fragment, FragmentAdjacency, FragmentMesh, FragmentOrigin,
};
use truck_topology::{Edge, Face, Shell, Vertex, Wire};

/// The insertion tolerance class (H-3: dimensionless relative to the
/// witnesses).
const TOL: f64 = 1.0e-2; // H-3: fixture tolerance class

/// A unit-square planar face at height `z` (a real carrier, four shared-vertex
/// line edges).
fn unit_square_face(z: f64) -> Face<Point3, Curve, Surface> {
    let p00 = Point3::new(0.0, 0.0, z);
    let p10 = Point3::new(1.0, 0.0, z);
    let p11 = Point3::new(1.0, 1.0, z);
    let p01 = Point3::new(0.0, 1.0, z);
    let v00 = Vertex::new(p00);
    let v10 = Vertex::new(p10);
    let v11 = Vertex::new(p11);
    let v01 = Vertex::new(p01);
    let e0 = Edge::new_unchecked(&v00, &v10, Curve::Line(Line(p00, p10)));
    let e1 = Edge::new_unchecked(&v10, &v11, Curve::Line(Line(p10, p11)));
    let e2 = Edge::new_unchecked(&v11, &v01, Curve::Line(Line(p11, p01)));
    let e3 = Edge::new_unchecked(&v01, &v00, Curve::Line(Line(p01, p00)));
    let wire = Wire::from(vec![e0, e1, e2, e3]);
    Face::try_new(vec![wire], Surface::Plane(Plane::new(p00, p10, p11)))
        .expect("the square face admits")
}

/// A two-fragment mesh over the given adjacency parity.
fn two_fragment_mesh(parity: AdjacencyParity) -> FragmentMesh {
    FragmentMesh {
        fragments: vec![
            Fragment {
                face: unit_square_face(0.0),
                origin: FragmentOrigin::A { parent: 0 },
            },
            Fragment {
                face: unit_square_face(0.5),
                origin: FragmentOrigin::B { parent: 0 },
            },
        ],
        adjacency: vec![FragmentAdjacency {
            lhs: 0,
            rhs: 1,
            parity,
        }],
        coincident: Vec::new(),
    }
}

/// The small entry enclosure carried by the leading node of the C3 component.
fn seed_box() -> SplineCertifiedBox {
    SplineCertifiedBox {
        a: ((0.45, 0.55), (0.45, 0.55)),
        b: ((0.25, 0.35), (0.6, 0.7)),
    }
}

/// A certified trace box far from [`seed_box`] on both charts.
fn far_box() -> SplineCertifiedBox {
    SplineCertifiedBox {
        a: ((1.5, 1.6), (1.5, 1.6)),
        b: ((1.5, 1.6), (1.5, 1.6)),
    }
}

/// One real two-node C3 component: the leading node encloses the seed, the
/// trailing node the far contact.
fn two_node_component() -> SplinePairComponent {
    SplinePairComponent {
        nodes: vec![
            SplinePairNode {
                a: (0.5, 0.5),
                b: (0.3, 0.65),
                certified_box: Some(seed_box()),
            },
            SplinePairNode {
                a: (1.55, 1.55),
                b: (1.55, 1.55),
                certified_box: Some(far_box()),
            },
        ],
        closed: false,
        terminals: vec![
            SplinePairTerminal {
                a: (0.5, 0.5),
                b: (0.3, 0.65),
            },
            SplinePairTerminal {
                a: (1.55, 1.55),
                b: (1.55, 1.55),
            },
        ],
    }
}

fn policy() -> Policy {
    Policy::default_construction()
}

#[test]
fn producer_lifts_a_component_into_seeds_boxes_and_orders() {
    let components = vec![two_node_component()];
    let mesh = two_fragment_mesh(AdjacencyParity::Flip);

    let trace = spline_decision_trace(&components, &mesh).expect("the trace lifts");

    // One certified seed per mesh parity-graph component, anchored on the
    // component's leading node enclosure.
    assert_eq!(trace.seeds.len(), 1);
    assert_eq!(trace.seeds[0].fragment, 0);
    assert_eq!(trace.seeds[0].box_, Some(seed_box()));
    // The trailing node enclosure is the trace box the seed separates from.
    assert_eq!(trace.trace_boxes, vec![far_box()]);
    // One contact order per adjacency.
    assert_eq!(trace.contact_orders.len(), 1);
    assert!(!trace.snap_cluster_admissible);
}

#[test]
fn produced_trace_delivers_grades_and_flips_across_the_arc() {
    let components = vec![two_node_component()];
    let mesh = two_fragment_mesh(AdjacencyParity::Flip);

    let trace = spline_decision_trace(&components, &mesh).expect("the trace lifts");
    let delivered =
        classify_spline_pair(&mesh, &trace, &policy(), TOL).expect("the produced trace classifies");

    // The odd-order crossing flips the propagated membership bit.
    assert_eq!(delivered.value.inside_other, vec![false, true]);
    // Every decision (fragment + arc) is graded in the C1 ledger.
    assert_eq!(
        delivered.ledger.decisions.len(),
        mesh.fragments.len() + mesh.adjacency.len()
    );
    assert!(
        delivered
            .ledger
            .decisions
            .iter()
            .any(|decision| decision.grade == P2Grade::Certified),
        "the certified seed/arc decisions are ledgered"
    );
}

#[test]
fn classify_pair_routes_the_spline_origin_mesh_and_unwraps_the_delivery() {
    let components = vec![two_node_component()];
    let mesh = two_fragment_mesh(AdjacencyParity::Flip);
    let empty_shell: Shell<Point3, Curve, Surface> = Shell::from(Vec::new());

    let classified = classify_pair(
        &empty_shell,
        &empty_shell,
        &mesh,
        &components,
        &policy(),
        TOL,
    )
    .expect("the spline route classifies");

    // `decide_and_assemble` consumes exactly this index-aligned bit vector.
    assert_eq!(classified.value.inside_other, vec![false, true]);
}

#[test]
fn empty_trace_refuses_typed_naming_the_producer() {
    let mesh = FragmentMesh {
        fragments: Vec::new(),
        adjacency: Vec::new(),
        coincident: Vec::new(),
    };
    let err = spline_decision_trace(&[], &mesh).expect_err("the empty trace refuses");
    assert_eq!(err.property, PropertyId::P2);
    match &err.kind {
        RefusalKind::NumericallyUnresolved { witness } => {
            assert_eq!(witness.stage, "spline_decision_trace::not_wired");
        }
        other => panic!("expected NumericallyUnresolved, got {other:?}"),
    }
    assert!(err.resolution.contains("BC-030"));
}
