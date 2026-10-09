//! BC-SHIM-1B contract tests: the spline face carrier's refusing constructors,
//! moved here from `truck-evidence` with the carrier itself (the dependency
//! cycle BC-020 caught: evidence depends on geometry, so the geometry type
//! lives at the bottom of the spline stack).
//!
//! The seam / registry tests (`SplineSplineSsiEntry`, the set-once registry,
//! the empty-slot typed baseline, the `SplinePairComponent` serde round-trip)
//! stay in `truck-evidence/tests/bc_shim_1a_spline_pair.rs`; only the carrier
//! constructor test moves.
#![deny(clippy::unwrap_used)]

use truck_base::cgmath64::Vector4;
use truck_geometry::nurbs::{BSplineSurface, KnotVec};
use truck_geometry::spline_carrier::{Periodicity, SplineFaceCarrier, SplineFaceCarrierDefect};

/// The flat bilinear patch `S(u, v) = (u, v, 0)`, as the corpus loft's
/// homogeneous carrier form.
fn flat_patch() -> BSplineSurface<Vector4> {
    BSplineSurface::new(
        (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
        vec![
            vec![
                Vector4::new(0.0, 0.0, 0.0, 1.0),
                Vector4::new(0.0, 1.0, 0.0, 1.0),
            ],
            vec![
                Vector4::new(1.0, 0.0, 0.0, 1.0),
                Vector4::new(1.0, 1.0, 0.0, 1.0),
            ],
        ],
    )
}

#[test]
fn spline_face_carrier_refusing_constructors() {
    // A finite patch with a strictly positive tolerance is admitted.
    let carrier = SplineFaceCarrier::try_new(flat_patch(), Periodicity::Open, 1e-6) // H-3
        .expect("a finite bilinear patch with a positive tolerance is admitted");
    assert_eq!(carrier.periodicity, Periodicity::Open);
    assert_eq!(carrier.tolerance, 1e-6); // H-3: dyadic-exact literal round-trip

    // A non-finite control point refuses, naming the defect and the index
    // (the flattened row-major index of the point at net position (1, 1)).
    let mut bad = flat_patch();
    *bad.control_point_mut(1, 1) = Vector4::new(f64::NAN, 0.0, 0.0, 1.0);
    assert!(matches!(
        SplineFaceCarrier::try_new(bad, Periodicity::Open, 1e-6), // H-3
        Err(SplineFaceCarrierDefect::NonFiniteControlPoint { index: 3 })
    ));

    // A non-positive tolerance refuses, naming the defect.
    assert!(matches!(
        SplineFaceCarrier::try_new(flat_patch(), Periodicity::ClosedU, 0.0),
        Err(SplineFaceCarrierDefect::NonPositiveTolerance { .. })
    ));
    assert!(matches!(
        SplineFaceCarrier::try_new(flat_patch(), Periodicity::ClosedUV, -1.0),
        Err(SplineFaceCarrierDefect::NonPositiveTolerance { .. })
    ));
}
