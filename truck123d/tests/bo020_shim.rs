//! BO-020 required suite (truck123d side): the fixture kit for the contract
//! shim's frozen seam types.
//!
//! Coverage:
//! - a hand-built valid box [`Solid`] (six planar faces, shared vertex/edge
//!   handles; the `truck-topology::solid::cube` pattern, built with real
//!   `Curve`/`Surface` carriers);
//! - [`StitchedSolid::try_new`] ACCEPTS the closed box and REFUSES an open
//!   shell (one face dropped) with `UnsupportedEnvelope(NonCanonicalCarrier)`;
//! - [`ResultGeometry`] wraps the box with a trivial 12-triangle soup and
//!   refuses an empty soup or empty boundaries;
//! - the BC-060 refusing stub's error constructs (`spline_decision_trace`
//!   returns a located refusal) and the refusal vocabulary round-trips through
//!   `truck123d`'s marshal table.
//!
//! Every float comparison carries `// H-3` on the same line.

#![deny(clippy::unwrap_used)]

use truck_base::cgmath64::Point3;
use truck_base::evidence::{EnvelopeCase, Refusal};
use truck_epistemics::RefusalKind;
use truck_evidence::SplinePairComponent;
use truck_geometry::canonical::{Curve, Surface};
use truck_geometry::specifieds::{Line, Plane};
use truck_shapeops::boolean::classify::spline_decision_trace;
use truck_shapeops::boolean::split::FragmentMesh;
use truck_topology::{Edge, Face, Shell, Solid, Vertex, Wire};
use truck123d::{
    ExceptionClass, Marshaled, ResultFacts, ResultGeometry, StitchProvenance, StitchedSolid,
};

/// The six faces of the unit cube `[0, 1]^3`, with shared vertex and edge
/// handles (each edge is one instance reused by the two faces that meet on it,
/// so the shell certifies `Closed`).
fn cube_faces() -> Vec<Face<Point3, Curve, Surface>> {
    let p = [
        Point3::new(0.0, 0.0, 0.0),
        Point3::new(1.0, 0.0, 0.0),
        Point3::new(1.0, 1.0, 0.0),
        Point3::new(0.0, 1.0, 0.0),
        Point3::new(0.0, 0.0, 1.0),
        Point3::new(1.0, 0.0, 1.0),
        Point3::new(1.0, 1.0, 1.0),
        Point3::new(0.0, 1.0, 1.0),
    ];
    let v: Vec<Vertex<Point3>> = p.iter().map(|q| Vertex::new(*q)).collect();
    let edge = |a: usize, b: usize| Edge::new(&v[a], &v[b], Curve::Line(Line(p[a], p[b])));
    let e = [
        edge(0, 1),
        edge(1, 2),
        edge(2, 3),
        edge(3, 0),
        edge(0, 4),
        edge(1, 5),
        edge(2, 6),
        edge(3, 7),
        edge(4, 5),
        edge(5, 6),
        edge(6, 7),
        edge(7, 4),
    ];
    let plane = |a: usize, b: usize, c: usize| Surface::Plane(Plane::new(p[a], p[b], p[c]));
    let face = |w: Vec<Edge<Point3, Curve>>, s: Surface| {
        Face::try_new(vec![Wire::from(w)], s).expect("a planar quad face admits")
    };
    // The `truck-topology::solid::cube` wiring, indexed identically.
    vec![
        face(
            vec![e[0].clone(), e[1].clone(), e[2].clone(), e[3].clone()],
            plane(0, 1, 2),
        ),
        face(
            vec![e[4].clone(), e[8].clone(), e[5].inverse(), e[0].inverse()],
            plane(0, 4, 5),
        ),
        face(
            vec![e[5].clone(), e[9].clone(), e[6].inverse(), e[1].inverse()],
            plane(1, 5, 6),
        ),
        face(
            vec![e[6].clone(), e[10].clone(), e[7].inverse(), e[2].inverse()],
            plane(2, 6, 7),
        ),
        face(
            vec![e[7].clone(), e[11].clone(), e[4].inverse(), e[3].inverse()],
            plane(3, 7, 4),
        ),
        face(
            vec![
                e[11].inverse(),
                e[10].inverse(),
                e[9].inverse(),
                e[8].inverse(),
            ],
            plane(4, 7, 5),
        ),
    ]
}

/// The valid closed unit-cube solid.
fn cube_solid() -> Solid<Point3, Curve, Surface> {
    let shell: Shell<Point3, Curve, Surface> = cube_faces().into();
    Solid::try_new(vec![shell]).expect("the hand-built cube is a valid solid")
}

/// The open shell from dropping one face of the cube.
fn open_cube_shell() -> Shell<Point3, Curve, Surface> {
    let mut faces = cube_faces();
    faces.pop();
    faces.into()
}

#[test]
fn stitched_solid_accepts_closed_box_and_refuses_open_shell() {
    let provenance = StitchProvenance {
        consumed_edges: vec![(0, 0, 0, 0)],
        orientation_decisions: vec![(0, true)],
    };
    let stitched = StitchedSolid::try_new(cube_solid(), provenance).expect("the closed box admits");
    assert_eq!(stitched.solid.boundaries().len(), 1);
    assert_eq!(stitched.provenance.consumed_edges.len(), 1);

    let open = Solid::new_unchecked(vec![open_cube_shell()]);
    let err = StitchedSolid::try_new(open, StitchProvenance::default())
        .expect_err("the open shell must refuse");
    assert!(matches!(
        err,
        Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier)
    ));
}

#[test]
fn result_geometry_wraps_the_box_with_a_triangle_soup() {
    let triangles = vec![[0.0_f64; 9]; 12];
    let geometry = ResultGeometry::try_new(cube_solid(), triangles).expect("non-empty admits");
    assert_eq!(geometry.triangles.len(), 12);
    assert_eq!(geometry.solid.boundaries().len(), 1);

    let facts = ResultFacts {
        faces: 6,
        valid: true,
        volume_p4: Some(1.0),
        bbox: [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]],
    };
    assert!(facts.valid);
    assert_eq!(facts.faces, 6);
}

#[test]
fn result_geometry_refuses_empty_soup_or_empty_boundaries() {
    assert!(ResultGeometry::try_new(cube_solid(), Vec::new()).is_err());

    let empty = Solid::new_unchecked(Vec::new());
    assert!(ResultGeometry::try_new(empty, vec![[0.0_f64; 9]; 12]).is_err());
}

#[test]
fn refusing_stub_error_constructs_and_marshals() {
    // The BO-060 refusing stub constructs its located refusal.
    let mesh = FragmentMesh {
        fragments: Vec::new(),
        adjacency: Vec::new(),
        coincident: Vec::new(),
    };
    let components: Vec<SplinePairComponent> = Vec::new();
    let located = spline_decision_trace(&components, &mesh).expect_err("the stub must refuse");
    match &located.kind {
        RefusalKind::NumericallyUnresolved { witness } => {
            assert_eq!(witness.stage, "spline_decision_trace::not_wired");
        }
        other => panic!("expected NumericallyUnresolved, got {other:?}"),
    }

    // The refusal vocabulary round-trips through the marshal table.
    let refusal = Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier);
    let marshaled = Marshaled::from_refusal(&refusal);
    assert_eq!(marshaled.class, ExceptionClass::Refused);
    assert_eq!(
        truck123d::envelope_case_name(EnvelopeCase::NonCanonicalCarrier),
        "non_canonical_carrier"
    );
}
