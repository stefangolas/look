//! BC-020 contract tests: the spline recognition lift.
//!
//! `recognize_spline_surface` reboxes a stored `BSplineSurface`/`NurbsSurface`
//! into the BC-SHIM-1A `SplineFaceCarrier` without approximation, classifies
//! periodicity from the surface's own knot structure, and refuses degenerate
//! inputs typed. `CanonicalCarrier` and the existing `recognize_surface` are
//! UNTOUCHED; the last test pins that regression bar.
#![deny(clippy::unwrap_used)]

use truck_base::evidence::{EnvelopeCase, Refusal};
use truck_geometry::prelude::*;
use truck_geometry::recognize::{
    recognize_spline_surface, recognize_surface, CanonicalCarrierWitness,
};
use truck_geometry::spline_carrier::Periodicity;

/// A flat bilinear patch `S(u, v) = (u, v, 0)`, an open (neither direction
/// wraps) B-spline surface.
fn planar_patch() -> BSplineSurface<Point3> {
    BSplineSurface::new(
        (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
        vec![
            vec![Point3::new(0.0, 0.0, 0.0), Point3::new(0.0, 1.0, 0.0)],
            vec![Point3::new(1.0, 0.0, 0.0), Point3::new(1.0, 1.0, 0.0)],
        ],
    )
}

/// A surface whose `v` section is clamped but seam-closed: every row's first
/// and last control point coincide, so the `v` direction wraps.
fn closed_section_patch() -> BSplineSurface<Point3> {
    BSplineSurface::new(
        (KnotVec::bezier_knot(1), KnotVec::uniform_knot(1, 2)),
        vec![
            vec![
                Point3::new(0.0, 0.0, 0.0),
                Point3::new(1.0, 0.0, 0.0),
                Point3::new(0.0, 0.0, 0.0),
            ],
            vec![
                Point3::new(0.0, 1.0, 0.0),
                Point3::new(1.0, 1.0, 0.0),
                Point3::new(0.0, 1.0, 0.0),
            ],
        ],
    )
}

/// A surface whose `u` knot vector is unclamped (a periodic representation):
/// the periodicity is read straight off the knot structure.
fn periodic_u_patch() -> BSplineSurface<Point3> {
    let uknot = KnotVec::from(vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
    let vknot = KnotVec::bezier_knot(1);
    let mut rows = Vec::new();
    for i in 0..4 {
        rows.push(vec![
            Point3::new(i as f64, 0.0, 0.0),
            Point3::new(i as f64, 1.0, 0.0),
        ]);
    }
    BSplineSurface::new((uknot, vknot), rows)
}

/// The unit-weight homogeneous lift of [`planar_patch`] as a NURBS surface,
/// with one non-trivial weight (`w = 2`) to observe the "weights absorbed"
/// conversion.
fn nurbs_patch() -> NurbsSurface<Vector4> {
    NurbsSurface::new(BSplineSurface::new(
        (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
        vec![
            vec![
                Vector4::new(0.0, 0.0, 0.0, 1.0),
                Vector4::new(0.0, 1.0, 0.0, 2.0),
            ],
            vec![
                Vector4::new(1.0, 0.0, 0.0, 1.0),
                Vector4::new(1.0, 1.0, 0.0, 1.0),
            ],
        ],
    ))
}

#[test]
fn planar_bspline_face_recognizes_open() {
    let surface = Surface::BSplineSurface(planar_patch());
    let carrier = recognize_spline_surface(&surface).expect("a finite planar patch recognizes");
    assert_eq!(carrier.periodicity, Periodicity::Open);
    assert!(carrier.tolerance > 0.0);
    // The reboxing is the identity: the homogeneous control net is preserved.
    assert_eq!(carrier.surface.control_points().len(), 2);
    assert_eq!(
        *carrier.surface.control_point(1, 1),
        Vector4::new(1.0, 1.0, 0.0, 1.0)
    );
}

#[test]
fn closed_section_recognizes_closed_v() {
    let surface = Surface::BSplineSurface(closed_section_patch());
    let carrier = recognize_spline_surface(&surface).expect("a seam-closed section recognizes");
    assert_eq!(carrier.periodicity, Periodicity::ClosedV);
}

#[test]
fn periodic_knot_structure_recognizes_closed_u() {
    let surface = Surface::BSplineSurface(periodic_u_patch());
    let carrier =
        recognize_spline_surface(&surface).expect("an unclamped u knot vector recognizes");
    assert_eq!(carrier.periodicity, Periodicity::ClosedU);
}

#[test]
fn non_finite_control_point_refuses_typed() {
    let mut patch = planar_patch();
    *patch.control_point_mut(1, 1) = Point3::new(f64::NAN, 0.0, 0.0);
    let surface = Surface::BSplineSurface(patch);
    assert!(matches!(
        recognize_spline_surface(&surface),
        Err(Refusal::UnsupportedEnvelope(
            EnvelopeCase::NonCanonicalCarrier
        ))
    ));
}

#[test]
fn zero_length_knot_span_refuses_typed() {
    // A collapsed u knot vector (no positive active span). `new_unchecked`
    // admits it so the recognition, not the constructor, is under test.
    let patch = BSplineSurface::new_unchecked(
        (
            KnotVec::from(vec![0.0, 0.0, 0.0, 0.0]),
            KnotVec::bezier_knot(1),
        ),
        vec![
            vec![Point3::new(0.0, 0.0, 0.0), Point3::new(0.0, 1.0, 0.0)],
            vec![Point3::new(1.0, 0.0, 0.0), Point3::new(1.0, 1.0, 0.0)],
        ],
    );
    let surface = Surface::BSplineSurface(patch);
    assert!(matches!(
        recognize_spline_surface(&surface),
        Err(Refusal::UnsupportedEnvelope(EnvelopeCase::ChartDegenerate))
    ));
}

#[test]
fn non_spline_surface_refuses_typed() {
    let surface = Surface::Plane(Plane::xy());
    assert!(matches!(
        recognize_spline_surface(&surface),
        Err(Refusal::UnsupportedEnvelope(
            EnvelopeCase::NonCanonicalCarrier
        ))
    ));
}

#[test]
fn nurbs_input_converts_and_absorbs_weights() {
    let surface = Surface::NurbsSurface(nurbs_patch());
    let carrier = recognize_spline_surface(&surface).expect("a NURBS surface recognizes");
    assert_eq!(carrier.periodicity, Periodicity::Open);
    // The homogeneous `w` component is carried through verbatim (weight 2 is
    // absorbed into the clamped homogeneous control net, not dropped).
    assert_eq!(
        *carrier.surface.control_point(0, 1),
        Vector4::new(0.0, 1.0, 0.0, 2.0)
    );
}

#[test]
fn existing_recognition_battery_is_unchanged() {
    // `recognize_surface` still leaves splines `Unrecognized` (the phase-0
    // scope), and the analytic arms are still exact canonical.
    let spline = Surface::BSplineSurface(planar_patch());
    assert!(matches!(
        recognize_surface(&spline),
        CanonicalCarrierWitness::Unrecognized
    ));
    let plane = Surface::Plane(Plane::xy());
    let witness = recognize_surface(&plane);
    assert!(matches!(
        witness,
        CanonicalCarrierWitness::ExactCanonical { .. }
    ));
}
