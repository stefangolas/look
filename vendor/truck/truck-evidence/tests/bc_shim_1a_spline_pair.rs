//! BC-SHIM-1A contract tests: the spline × spline carrier's refusing
//! constructors, the set-once registry semantics, the empty-slot typed
//! baseline, and a `SplinePairComponent` serde fixture round-trip.
//!
//! No tracer is called: the seam is exercised as the frozen contract only (the
//! impl lives outside `truck-evidence`; BC-030 implements it).
#![deny(clippy::unwrap_used)]

use std::sync::Mutex;

use serde_json::{from_str, to_string};
use truck_base::cgmath64::Vector4;
use truck_evidence::contact::spline_pair::{
    self, Periodicity, SplineCertifiedBox, SplineFaceCarrier, SplineFaceCarrierDefect,
    SplinePairComponent, SplinePairNode, SplinePairOutcome, SplinePairTerminal,
    SplineSplineSsiEntry,
};
use truck_evidence::{set_spline_spline_ssi_entry, take_spline_spline_ssi_entry, Budget};
use truck_geometry::nurbs::{BSplineSurface, KnotVec};

/// Serializes the registry tests (the registry is process-global).
static REGISTRY_LOCK: Mutex<()> = Mutex::new(());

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
    let carrier = SplineFaceCarrier::try_new(flat_patch(), Periodicity::Open, 1e-6)
        .expect("a finite bilinear patch with a positive tolerance is admitted");
    assert_eq!(carrier.periodicity, Periodicity::Open);
    assert_eq!(carrier.tolerance, 1e-6); // H-3: dyadic-exact literal round-trip

    // A non-finite control point refuses, naming the defect and the index
    // (the flattened row-major index of the point at net position (1, 1)).
    let mut bad = flat_patch();
    *bad.control_point_mut(1, 1) = Vector4::new(f64::NAN, 0.0, 0.0, 1.0);
    assert!(matches!(
        SplineFaceCarrier::try_new(bad, Periodicity::Open, 1e-6),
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

/// A minimal registered entry, used only to prove the registry's semantics.
struct DummyEntry;

impl SplineSplineSsiEntry for DummyEntry {
    fn intersect_pair(
        &self,
        _a: &SplineFaceCarrier,
        _b: &SplineFaceCarrier,
        _budget: &mut Budget,
    ) -> SplinePairOutcome {
        SplinePairOutcome::Unresolved {
            witness: "dummy".to_string(),
            location: "bc_shim_1a_spline_pair::DummyEntry".to_string(),
        }
    }
}

#[test]
fn registry_is_set_once_and_take_then_set_works() {
    let _guard = REGISTRY_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let _ = take_spline_spline_ssi_entry();

    assert!(
        set_spline_spline_ssi_entry(DummyEntry).is_ok(),
        "the empty slot admits the first registration"
    );
    assert!(
        set_spline_spline_ssi_entry(DummyEntry).is_err(),
        "a second registration while occupied refuses"
    );
    assert!(
        take_spline_spline_ssi_entry(),
        "take reports the registered entry"
    );
    assert!(
        set_spline_spline_ssi_entry(DummyEntry).is_ok(),
        "take-then-set works (set-once is per occupancy, not per process)"
    );
    let _ = take_spline_spline_ssi_entry();
}

#[test]
fn empty_slot_reads_none_and_dispatches_typed_unresolved() {
    let _guard = REGISTRY_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let _ = take_spline_spline_ssi_entry();

    assert!(
        spline_pair::spline_spline_ssi_entry().is_none(),
        "an empty slot reads None (the accessor never panics)"
    );

    let a = SplineFaceCarrier::try_new(flat_patch(), Periodicity::Open, 1e-6)
        .expect("admitted fixture");
    let b = SplineFaceCarrier::try_new(flat_patch(), Periodicity::Open, 1e-6)
        .expect("admitted fixture");
    let mut budget = Budget::new(10, 10, 10);
    assert!(
        matches!(
            spline_pair::dispatch_spline_spline_ssi(&a, &b, &mut budget),
            SplinePairOutcome::Unresolved { .. }
        ),
        "an empty slot dispatches the typed Unresolved, never a panic"
    );
}

#[test]
fn spline_pair_component_round_trips() {
    let component = SplinePairComponent {
        nodes: vec![
            SplinePairNode {
                a: (0.25, 0.5),
                b: (0.5, 0.75),
                certified_box: Some(SplineCertifiedBox {
                    a: ((0.125, 0.375), (0.375, 0.625)),
                    b: ((0.375, 0.625), (0.625, 0.875)),
                }),
            },
            SplinePairNode {
                a: (0.75, 0.5),
                b: (0.5, 0.25),
                certified_box: Some(SplineCertifiedBox {
                    a: ((0.625, 0.875), (0.375, 0.625)),
                    b: ((0.375, 0.625), (0.125, 0.375)),
                }),
            },
        ],
        closed: false,
        terminals: vec![
            SplinePairTerminal {
                a: (0.25, 0.5),
                b: (0.5, 0.75),
            },
            SplinePairTerminal {
                a: (0.75, 0.5),
                b: (0.5, 0.25),
            },
        ],
    };

    let text = to_string(&component).expect("the component serializes");
    let again: SplinePairComponent = from_str(&text).expect("the component deserializes");
    assert_eq!(component, again); // H-3: exact round-trip equality on dyadic fixtures
}
