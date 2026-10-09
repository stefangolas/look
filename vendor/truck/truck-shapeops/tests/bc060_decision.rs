//! BC-060 required suite: the spline-pair decision route.
//!
//! Coverage (PACKET.md Task 8 / Done-when 3). The fixtures are small REAL
//! bicubic Bernstein patches built in this file (the BC-030 lesson: policy-only
//! fixtures carry no spline geometry), wrapped as faces of a [`FragmentMesh`]:
//!
//! - a transversal crossing (a certified seed by interval separation; the
//!   contact order flips membership);
//! - a seed admitted by the transversal-minor test when the trace carries no
//!   boxes;
//! - a tangential touch within `tau_in` (a snapped grade with eta recorded and
//!   charged);
//! - a near-tangency above `tau_in` (`SnapExceedsBackwardBudget` located);
//! - an injected classification cycle (`Contradictory` naming the arc);
//! - a tangential arc that must NOT flip membership;
//! - a component with no admissible seed (`NumericallyUnresolved` located);
//! - the FS §13.1 material-state selection primitive.
//!
//! Every float comparison carries `// H-3` on the same line.

#![deny(clippy::unwrap_used)]

use truck_base::cgmath64::{Point3, Vector3};
use truck_epistemics::{OperandSide, P2Grade, Policy, PropertyId, RefusalKind};
use truck_evidence::SplineCertifiedBox;
use truck_geometry::canonical::{Curve, Surface};
use truck_geometry::prelude::*;
use truck_geotrait::{ParametricSurface, ParametricSurface3D};
use truck_shapeops::boolean::classify::{
    classify_spline_pair, joint_snap_cluster, material_state_keep, seed_admissibility,
    transversal_minor, CertifiedSeed, ContactOrder, MaterialState, SeedCertificate, SnapPair,
    SnapVerdict, SplineDecisionTrace,
};
use truck_shapeops::boolean::split::{
    AdjacencyParity, Fragment, FragmentAdjacency, FragmentMesh, FragmentOrigin,
};
use truck_topology::{Edge, Face, Vertex, Wire};

/// The insertion tolerance class (H-3: dimensionless relative to the witnesses).
const TOL: f64 = 1.0e-2; // H-3: fixture tolerance class

// ---------------------------------------------------------------------------
// Real bicubic fixtures over [0, 1]^2.
// ---------------------------------------------------------------------------

/// A degree-3 x degree-3 tensor Bezier patch sampling the affine map `f` at the
/// `4 x 4` Bernstein grid. An affine map is reproduced exactly by its Bernstein
/// control net (partition of unity + linear reproduction), so the surface is
/// `f(u, v)` verbatim.
fn affine_bicubic(f: impl Fn(f64, f64) -> Point3) -> BSplineSurface<Point3> {
    let knot = KnotVec::bezier_knot(3);
    let mut ctrl: Vec<Vec<Point3>> = Vec::with_capacity(4);
    for i in 0..4 {
        let mut row: Vec<Point3> = Vec::with_capacity(4);
        for j in 0..4 {
            row.push(f(i as f64 / 3.0, j as f64 / 3.0));
        }
        ctrl.push(row);
    }
    BSplineSurface::new((knot.clone(), knot), ctrl)
}

/// The rectangular boundary face of a patch over `[0, 1]^2` (four shared-vertex
/// line edges; the affine patch boundary is exactly a line).
fn patch_face(surface: BSplineSurface<Point3>) -> Face<Point3, Curve, Surface> {
    let p00 = surface.subs(0.0, 0.0);
    let p10 = surface.subs(1.0, 0.0);
    let p11 = surface.subs(1.0, 1.0);
    let p01 = surface.subs(0.0, 1.0);
    let v00 = Vertex::new(p00);
    let v10 = Vertex::new(p10);
    let v11 = Vertex::new(p11);
    let v01 = Vertex::new(p01);
    let e0 = Edge::new_unchecked(&v00, &v10, Curve::Line(Line(p00, p10)));
    let e1 = Edge::new_unchecked(&v10, &v11, Curve::Line(Line(p10, p11)));
    let e2 = Edge::new_unchecked(&v11, &v01, Curve::Line(Line(p11, p01)));
    let e3 = Edge::new_unchecked(&v01, &v00, Curve::Line(Line(p01, p00)));
    let wire = Wire::from(vec![e0, e1, e2, e3]);
    Face::try_new(vec![wire], Surface::BSplineSurface(surface)).expect("the patch face admits")
}

/// The transversal fixture face P: `P(u, v) = (u, 0, 0.1 - 0.3 v)`.
fn face_p() -> Face<Point3, Curve, Surface> {
    patch_face(affine_bicubic(|u, v| Point3::new(u, 0.0, 0.1 - 0.3 * v)))
}

/// The transversal fixture face Q: `Q(s, t) = (0.5, 0.3 - s, 0.6 - t)`.
fn face_q() -> Face<Point3, Curve, Surface> {
    patch_face(affine_bicubic(|s, t| Point3::new(0.5, 0.3 - s, 0.6 - t)))
}

/// The unit normal of a face's carrier at `(u, v)`.
fn normal_at(face: &Face<Point3, Curve, Surface>, u: f64, v: f64) -> Vector3 {
    face.surface().normal(u, v)
}

/// A fragment mesh from a list of real faces (origin alternates A/B) and the
/// given adjacency.
fn mesh_of(
    faces: Vec<Face<Point3, Curve, Surface>>,
    adjacency: Vec<FragmentAdjacency>,
) -> FragmentMesh {
    let fragments = faces
        .into_iter()
        .enumerate()
        .map(|(index, face)| {
            let origin = if index % 2 == 0 {
                FragmentOrigin::A { parent: index }
            } else {
                FragmentOrigin::B { parent: index }
            };
            Fragment { face, origin }
        })
        .collect();
    FragmentMesh {
        fragments,
        adjacency,
        coincident: Vec::new(),
    }
}

/// A certified seed box on fragment 0 (small on both charts).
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

/// A certified seed on fragment 0, admitted by interval separation.
fn certified_seed(bit: bool) -> CertifiedSeed {
    CertifiedSeed {
        fragment: 0,
        bit,
        margin: 0.5,
        box_: Some(seed_box()),
        normals: None,
    }
}

// ---------------------------------------------------------------------------
// (1) The certified transversal crossing.
// ---------------------------------------------------------------------------

#[test]
fn transversal_crossing_is_certified_and_flips_membership() {
    let policy = Policy::default_construction();
    let mesh = mesh_of(
        vec![face_p(), face_q()],
        vec![FragmentAdjacency {
            lhs: 0,
            rhs: 1,
            parity: AdjacencyParity::Flip,
        }],
    );
    let trace = SplineDecisionTrace {
        seeds: vec![certified_seed(false)],
        trace_boxes: vec![far_box()],
        contact_orders: vec![ContactOrder::Transversal { multiplicity: 1 }],
        snaps: Vec::new(),
        snap_cluster_admissible: false,
    };

    let delivered = classify_spline_pair(&mesh, &trace, &policy, TOL)
        .expect("the certified crossing classifies");

    // The odd-order crossing flips membership: the propagated fragment differs.
    assert_eq!(delivered.value.inside_other, vec![false, true]);
    // Every decision (fragment + arc) is graded and located.
    assert_eq!(
        delivered.ledger.decisions.len(),
        mesh.fragments.len() + mesh.adjacency.len()
    );
    assert!(delivered
        .ledger
        .decisions
        .iter()
        .any(|decision| decision.grade == P2Grade::Certified));
    assert!(delivered
        .ledger
        .decisions
        .iter()
        .all(|decision| matches!(decision.location.side, OperandSide::A | OperandSide::B)));
    assert_eq!(delivered.ledger.tau_in_charged, 0.0); // H-3: no snap was charged
}

// ---------------------------------------------------------------------------
// (2) The transversal-minor admissibility fallback (no trace boxes).
// ---------------------------------------------------------------------------

#[test]
fn seed_admits_by_transversal_minor_without_boxes() {
    let n_a = normal_at(&face_p(), 0.5, 0.5);
    let n_b = normal_at(&face_q(), 0.3, 0.65);
    // The real bicubic carriers are transversal: the minor is ~unit.
    assert!(transversal_minor(n_a, n_b) > 0.5); // H-3: transversal minor of unit normals

    let seed = CertifiedSeed {
        fragment: 0,
        bit: true,
        margin: 0.0,
        box_: None,
        normals: Some((n_a, n_b)),
    };
    let cert = seed_admissibility(&seed, &[]).expect("transversal normals admit the seed");
    assert!(matches!(cert, SeedCertificate::TransversalMinor { .. }));

    // Parallel normals are inadmissible (no certified contact).
    let parallel = CertifiedSeed {
        normals: Some((n_a, n_a)),
        ..seed
    };
    assert!(seed_admissibility(&parallel, &[]).is_none());
}

// ---------------------------------------------------------------------------
// (3) A tangency within tau_in snaps as ONE cluster with eta charged.
// ---------------------------------------------------------------------------

#[test]
fn tangency_within_tau_in_snaps_with_eta() {
    let policy = Policy::default_construction();
    let mesh = mesh_of(
        vec![face_p(), face_q()],
        vec![FragmentAdjacency {
            lhs: 0,
            rhs: 1,
            parity: AdjacencyParity::Flip,
        }],
    );
    let trace = SplineDecisionTrace {
        seeds: vec![certified_seed(false)],
        trace_boxes: vec![far_box()],
        contact_orders: vec![ContactOrder::Tangential],
        snaps: vec![SnapPair {
            lhs: 0,
            rhs: 1,
            eta: 0.05,
        }],
        snap_cluster_admissible: true,
    };

    let delivered = classify_spline_pair(&mesh, &trace, &policy, TOL)
        .expect("the within-budget tangency snaps");

    // The snap is charged and the whole cluster is graded `Snapped`.
    assert!((delivered.ledger.tau_in_charged - 0.05).abs() < 1.0e-12); // H-3: charged eta
    assert!(delivered.ledger.decisions.iter().any(|decision| matches!(
        decision.grade,
        P2Grade::Snapped { eta } if (eta - 0.05).abs() < 1.0e-12 // H-3: recorded eta
    )));
    // A tangential contact never flips: both fragments agree.
    assert_eq!(delivered.value.inside_other, vec![false, false]);
}

// ---------------------------------------------------------------------------
// (4) A near-tangency above tau_in refuses `SnapExceedsBackwardBudget`.
// ---------------------------------------------------------------------------

#[test]
fn above_tau_in_snap_refuses_located() {
    let policy = Policy::default_construction();
    let mesh = mesh_of(
        vec![face_p(), face_q()],
        vec![FragmentAdjacency {
            lhs: 0,
            rhs: 1,
            parity: AdjacencyParity::Flip,
        }],
    );
    let trace = SplineDecisionTrace {
        seeds: vec![certified_seed(false)],
        trace_boxes: vec![far_box()],
        contact_orders: vec![ContactOrder::Transversal { multiplicity: 1 }],
        snaps: vec![SnapPair {
            lhs: 0,
            rhs: 1,
            eta: 0.5,
        }],
        snap_cluster_admissible: true,
    };

    let err = classify_spline_pair(&mesh, &trace, &policy, TOL)
        .expect_err("a snap above tau_in must refuse");
    assert_eq!(err.property, PropertyId::P2);
    match err.kind {
        RefusalKind::SnapExceedsBackwardBudget { eta } => {
            assert!((eta - 0.5).abs() < 1.0e-12); // H-3: the offending gap
        }
        other => panic!("expected SnapExceedsBackwardBudget, got {other:?}"),
    }
    assert_eq!(err.required, Some(policy.tau_in));
}

// ---------------------------------------------------------------------------
// (5) An injected classification cycle refuses `Contradictory` naming the arc.
// ---------------------------------------------------------------------------

#[test]
fn injected_cycle_refuses_contradictory_naming_the_arc() {
    let policy = Policy::default_construction();
    // A three-fragment cycle of odd total flip parity: no consistent labeling.
    let mesh = mesh_of(
        vec![face_p(), face_q(), face_p()],
        vec![
            FragmentAdjacency {
                lhs: 0,
                rhs: 1,
                parity: AdjacencyParity::Flip,
            },
            FragmentAdjacency {
                lhs: 1,
                rhs: 2,
                parity: AdjacencyParity::Flip,
            },
            FragmentAdjacency {
                lhs: 0,
                rhs: 2,
                parity: AdjacencyParity::Flip,
            },
        ],
    );
    let trace = SplineDecisionTrace {
        seeds: vec![certified_seed(false)],
        trace_boxes: vec![far_box()],
        contact_orders: vec![ContactOrder::Transversal { multiplicity: 1 }; 3],
        snaps: Vec::new(),
        snap_cluster_admissible: false,
    };

    let err = classify_spline_pair(&mesh, &trace, &policy, TOL)
        .expect_err("an inconsistent cycle must refuse");
    assert_eq!(err.property, PropertyId::P2);
    match &err.kind {
        RefusalKind::Contradictory { witness } => {
            assert!(
                witness.contains("1 -> 2"),
                "names the offending arc: {witness}"
            );
        }
        other => panic!("expected Contradictory, got {other:?}"),
    }
    assert_eq!(err.where_.patch_pair, Some((1, 2)));
}

// ---------------------------------------------------------------------------
// (6) A tangential arc never flips membership.
// ---------------------------------------------------------------------------

#[test]
fn tangential_arc_never_flips_membership() {
    // The order axis: odd crossings flip, even tangential contacts never do.
    assert!(ContactOrder::Transversal { multiplicity: 1 }.flips_membership());
    assert!(ContactOrder::Transversal { multiplicity: 3 }.flips_membership());
    assert!(!ContactOrder::Transversal { multiplicity: 2 }.flips_membership());
    assert!(!ContactOrder::Tangential.flips_membership());

    let policy = Policy::default_construction();
    let mesh = mesh_of(
        vec![face_p(), face_q()],
        vec![FragmentAdjacency {
            lhs: 0,
            rhs: 1,
            parity: AdjacencyParity::Flip,
        }],
    );
    let trace = SplineDecisionTrace {
        seeds: vec![certified_seed(false)],
        trace_boxes: vec![far_box()],
        contact_orders: vec![ContactOrder::Tangential],
        snaps: Vec::new(),
        snap_cluster_admissible: false,
    };

    let delivered =
        classify_spline_pair(&mesh, &trace, &policy, TOL).expect("the tangential pair classifies");
    assert_eq!(delivered.value.inside_other, vec![false, false]);
}

// ---------------------------------------------------------------------------
// (7) A component with no admissible seed refuses `NumericallyUnresolved`.
// ---------------------------------------------------------------------------

#[test]
fn no_admissible_seed_refuses_numerically_unresolved_located() {
    let policy = Policy::default_construction();
    let mesh = mesh_of(vec![face_p()], vec![]);
    let seed = CertifiedSeed {
        fragment: 0,
        bit: false,
        margin: 0.0,
        box_: None,
        normals: None,
    };
    let trace = SplineDecisionTrace {
        seeds: vec![seed],
        ..SplineDecisionTrace::default()
    };

    let err = classify_spline_pair(&mesh, &trace, &policy, TOL)
        .expect_err("no admissible seed must refuse");
    assert_eq!(err.property, PropertyId::P2);
    match &err.kind {
        RefusalKind::NumericallyUnresolved { witness } => {
            assert_eq!(witness.stage, "classify_spline_pair::seed");
        }
        other => panic!("expected NumericallyUnresolved, got {other:?}"),
    }
    assert_eq!(err.where_.side, OperandSide::A);
}

// ---------------------------------------------------------------------------
// (8) The joint snap gate and the material-state selection primitive.
// ---------------------------------------------------------------------------

#[test]
fn joint_snap_cluster_snaps_the_whole_set_at_the_max_eta() {
    let verdict = joint_snap_cluster(
        &[
            SnapPair {
                lhs: 0,
                rhs: 1,
                eta: 0.03,
            },
            SnapPair {
                lhs: 1,
                rhs: 2,
                eta: 0.05,
            },
        ],
        0.1,
        true,
    );
    assert_eq!(
        verdict,
        SnapVerdict::Snapped {
            eta: 0.05,
            members: vec![0, 1, 2],
        }
    );
    assert_eq!(joint_snap_cluster(&[], 0.1, true), SnapVerdict::NotRequired);
    assert_eq!(
        joint_snap_cluster(
            &[SnapPair {
                lhs: 0,
                rhs: 1,
                eta: 0.2,
            }],
            0.1,
            true,
        ),
        SnapVerdict::ExceedsBudget { eta: 0.2 }
    );
    assert_eq!(
        joint_snap_cluster(
            &[SnapPair {
                lhs: 0,
                rhs: 1,
                eta: 0.05,
            }],
            0.1,
            false,
        ),
        SnapVerdict::Inadmissible
    );
}

#[test]
fn material_state_selection_keeps_on_state_change() {
    // Keep iff the two sides differ; orient toward `m_R = 0`.
    assert_eq!(
        material_state_keep(MaterialState { minus: 0, plus: 1 }),
        Some(false)
    );
    assert_eq!(
        material_state_keep(MaterialState { minus: 1, plus: 0 }),
        Some(true)
    );
    assert_eq!(
        material_state_keep(MaterialState { minus: 1, plus: 1 }),
        None
    );
    assert_eq!(
        material_state_keep(MaterialState { minus: 0, plus: 0 }),
        None
    );
}
