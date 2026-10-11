//! BO-020 required suite (truck-shapeops side): the adjacency-parity pin and
//! the refusing `spline_decision_trace` stub.
//!
//! Coverage:
//! - a two-fragment [`FragmentMesh`] asserting the frozen propagation
//!   contract: a `Flip` adjacency across a trace arc inverts the propagated
//!   membership bit, a `Same` adjacency preserves it;
//! - the BC-060 `spline_decision_trace` stub refuses with the frozen located
//!   refusal vocabulary (stage `"spline_decision_trace::not_wired"`, property
//!   P2, naming BO-060), never panicking.
//!
//! Every float comparison carries `// H-3` on the same line.

#![deny(clippy::unwrap_used)]

use truck_base::cgmath64::Point3;
use truck_epistemics::{Policy, PropertyId, RefusalKind};
use truck_evidence::{SplineCertifiedBox, SplinePairComponent};
use truck_geometry::canonical::{Curve, Surface};
use truck_geometry::specifieds::{Line, Plane};
use truck_shapeops::boolean::classify::{
    classify_spline_pair, spline_decision_trace, CertifiedSeed, ContactOrder, SplineDecisionTrace,
};
use truck_shapeops::boolean::split::{
    AdjacencyParity, Fragment, FragmentAdjacency, FragmentMesh, FragmentOrigin,
};
use truck_topology::{Edge, Face, Vertex, Wire};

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

/// A trace with one certified seed and one transversal contact order.
fn trace() -> SplineDecisionTrace {
    let seed_box = SplineCertifiedBox {
        a: ((0.45, 0.55), (0.45, 0.55)),
        b: ((0.25, 0.35), (0.6, 0.7)),
    };
    let far_box = SplineCertifiedBox {
        a: ((1.5, 1.6), (1.5, 1.6)),
        b: ((1.5, 1.6), (1.5, 1.6)),
    };
    SplineDecisionTrace {
        seeds: vec![CertifiedSeed {
            fragment: 0,
            bit: false,
            margin: 0.5,
            box_: Some(seed_box),
            normals: None,
        }],
        trace_boxes: vec![far_box],
        contact_orders: vec![ContactOrder::Transversal { multiplicity: 1 }],
        snaps: Vec::new(),
        snap_cluster_admissible: false,
    }
}

#[test]
fn adjacency_flip_inverts_and_same_preserves_the_propagated_bit() {
    let policy = Policy::default_construction();

    // Flip across a trace arc: the propagated bit inverts.
    let flip = classify_spline_pair(
        &two_fragment_mesh(AdjacencyParity::Flip),
        &trace(),
        &policy,
        TOL,
    )
    .expect("the flip pair classifies");
    assert_eq!(flip.value.inside_other, vec![false, true]);

    // Same elsewhere (the pinned default): the propagated bit is preserved.
    let same = classify_spline_pair(
        &two_fragment_mesh(AdjacencyParity::Same),
        &trace(),
        &policy,
        TOL,
    )
    .expect("the same pair classifies");
    assert_eq!(same.value.inside_other, vec![false, false]);
}

#[test]
fn spline_decision_trace_stub_refuses_naming_bo060() {
    let mesh = FragmentMesh {
        fragments: Vec::new(),
        adjacency: Vec::new(),
        coincident: Vec::new(),
    };
    let components: Vec<SplinePairComponent> = Vec::new();

    let err = spline_decision_trace(&components, &mesh).expect_err("the stub must refuse");
    assert_eq!(err.property, PropertyId::P2);
    match &err.kind {
        RefusalKind::NumericallyUnresolved { witness } => {
            assert_eq!(witness.stage, "spline_decision_trace::not_wired");
        }
        other => panic!("expected NumericallyUnresolved, got {other:?}"),
    }
    assert!(
        err.resolution.contains("BO-060"),
        "the refusal names BO-060: {}",
        err.resolution
    );
}
