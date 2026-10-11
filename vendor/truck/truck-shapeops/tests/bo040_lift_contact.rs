//! BO-040 required suite: SEAM-0/1 — splines enter the shapeops boolean.
//!
//! Coverage (PACKET.md Task 3 / Done-when 3):
//!
//! - two spline-face solids lift (SEAM-0, `recognize_spline_surface`) and trace
//!   through `assemble::boolean`'s production spline sub-pipeline (SEAM-1,
//!   `dispatch_spline_spline_ssi`), with the registry set explicitly per the
//!   BC-030 test pattern and the traced components mapped to per-side
//!   `SplineTrace`s;
//! - a mixed spline × analytic pair refuses typed with a named site;
//! - an analytic pair's outcome is pinned unchanged vs the pre-packet path
//!   (regression pin: the seam is strictly add-before-refuse);
//! - the empty-registry baseline is the typed `Unresolved`, never a panic.
//!
//! The tracer here is a synthetic shim backend (the worker tier of the
//! two-tier real-data doctrine): `truck-shapeops` cannot depend on `truck123d`,
//! so the door crate's real tracer is stood in for by a deterministic,
//! invocation-counted fixture. The seam wiring — lift, screen, dispatch, adapter
//! — is what this suite pins.
//!
//! Every float comparison carries `// H-3` on the same line.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Test-only allow: H-1 bans unwrap/expect/panic on paths reachable from
// untrusted geometry. This file is integration-test assertions on hand-built
// witnesses — not such a path.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::f64::consts::TAU;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use truck_base::cgmath64::{Matrix4, Point2, Point3, Vector4};
use truck_base::evidence::{Budget, EnvelopeCase, Refusal};
use truck_evidence::{
    set_spline_spline_ssi_entry, take_spline_spline_ssi_entry, SplineFaceCarrier,
    SplinePairComponent, SplinePairNode, SplinePairOutcome, SplinePairTerminal,
    SplineSplineSsiEntry,
};
use truck_geometry::arrange::{arrange, Arrangement};
use truck_geometry::nurbs::{BSplineSurface, KnotVec};
use truck_geometry::prelude::*;
use truck_geometry::specifieds::{Line, UnitCircle};
use truck_geotrait::ParametricSurface;
use truck_modeling::extrude::extrude_profile;
use truck_shapeops::boolean::assemble::{boolean, sweep_spline_contacts, SplineSweepOutcome};
use truck_shapeops::boolean::BoolOp;
use truck_topology::{Edge, Face, Shell, Solid, Vertex, Wire};

/// The insertion tolerance class (H-3: dimensionless relative to the unit-scale
/// witnesses).
const TOL: f64 = 1.0e-2; // H-3: fixture tolerance class

/// Serializes the registry tests (the seam registry is process-global).
static REGISTRY_LOCK: Mutex<()> = Mutex::new(());

/// The number of tracer dispatches the fixture backend has served (L3).
static DISPATCHES: AtomicUsize = AtomicUsize::new(0);

/// The fixture spline × spline tracer: one deterministic open component on both
/// charts, invocation-counted.
struct FixtureTracer;

impl SplineSplineSsiEntry for FixtureTracer {
    fn intersect_pair(
        &self,
        _a: &SplineFaceCarrier,
        _b: &SplineFaceCarrier,
        _budget: &mut Budget,
    ) -> SplinePairOutcome {
        DISPATCHES.fetch_add(1, Ordering::SeqCst);
        let nodes = vec![
            SplinePairNode {
                a: (0.25, 0.0),
                b: (0.25, 0.0),
                certified_box: None,
            },
            SplinePairNode {
                a: (0.5, 0.5),
                b: (0.5, 0.5),
                certified_box: None,
            },
            SplinePairNode {
                a: (0.25, 1.0),
                b: (0.25, 1.0),
                certified_box: None,
            },
        ];
        let terminals = vec![
            SplinePairTerminal {
                a: (0.25, 0.0),
                b: (0.25, 0.0),
            },
            SplinePairTerminal {
                a: (0.25, 1.0),
                b: (0.25, 1.0),
            },
        ];
        SplinePairOutcome::Curves(vec![SplinePairComponent {
            nodes,
            closed: false,
            terminals,
        }])
    }
}

// ---------------------------------------------------------------------------
// Fixtures: real bicubic tensor patches over [0, 1]^2 and their solids.
// ---------------------------------------------------------------------------

/// A degree-3 × degree-3 tensor Bézier patch sampling the affine map `f` at the
/// 4 × 4 Bernstein grid. An affine map is reproduced exactly by its Bernstein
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

/// The spline face P: `P(u, v) = (u, 0, 0.1 − 0.3 v)` (the BC-030/BC-060
/// transversal fixture).
fn spline_face_p() -> Face<Point3, Curve, Surface> {
    patch_face(affine_bicubic(|u, v| Point3::new(u, 0.0, 0.1 - 0.3 * v)))
}

/// The spline face Q: `Q(s, t) = (0.5, 0.3 − s, 0.6 − t)`, transversal to P.
fn spline_face_q() -> Face<Point3, Curve, Surface> {
    patch_face(affine_bicubic(|s, t| Point3::new(0.5, 0.3 - s, 0.6 - t)))
}

/// A one-face spline solid (the shim-kit spline-face solid). The single-shell
/// guard of `boolean` is satisfied; the seam never reads the shell condition.
fn spline_solid(face: Face<Point3, Curve, Surface>) -> Solid<Point3, Curve, Surface> {
    Solid::new_unchecked(vec![Shell::from(vec![face])])
}

/// A single planar face at `x = 0.5` spanning `[0, 1]` in `y, z` — the analytic
/// side of a mixed spline × analytic pair, screened against P's patch.
fn plane_face_x_half() -> Face<Point3, Curve, Surface> {
    let p00 = Point3::new(0.5, 0.0, 0.0);
    let p10 = Point3::new(0.5, 1.0, 0.0);
    let p11 = Point3::new(0.5, 1.0, 1.0);
    let p01 = Point3::new(0.5, 0.0, 1.0);
    let v00 = Vertex::new(p00);
    let v10 = Vertex::new(p10);
    let v11 = Vertex::new(p11);
    let v01 = Vertex::new(p01);
    let e0 = Edge::new_unchecked(&v00, &v10, Curve::Line(Line(p00, p10)));
    let e1 = Edge::new_unchecked(&v10, &v11, Curve::Line(Line(p10, p11)));
    let e2 = Edge::new_unchecked(&v11, &v01, Curve::Line(Line(p11, p01)));
    let e3 = Edge::new_unchecked(&v01, &v00, Curve::Line(Line(p01, p00)));
    let wire = Wire::from(vec![e0, e1, e2, e3]);
    Face::try_new(vec![wire], Surface::Plane(Plane::new(p00, p10, p11))).expect("the plane admits")
}

/// A placed full-period unit circle at `center` with radius `r` (the flagship's
/// disk-profile carrier).
fn placed_circle(center: Point2, r: f64) -> Processor<TrimmedCurve<UnitCircle<Point3>>, Matrix4> {
    Processor::with_transform(
        TrimmedCurve::new(UnitCircle::<Point3>::new(), (0.0, TAU)),
        Matrix4 {
            x: Vector4::new(r, 0.0, 0.0, 0.0),
            y: Vector4::new(0.0, r, 0.0, 0.0),
            z: Vector4::new(0.0, 0.0, 1.0, 0.0),
            w: Vector4::new(center.x, center.y, 0.0, 1.0),
        },
    )
}

/// The 4 × 4 block profile: four `Curve::Line`s, CCW (the flagship operand A).
fn block_profile() -> (Vec<Curve>, Arrangement) {
    let profile = vec![
        Curve::Line(Line(Point3::new(0.0, 0.0, 0.0), Point3::new(4.0, 0.0, 0.0))),
        Curve::Line(Line(Point3::new(4.0, 0.0, 0.0), Point3::new(4.0, 4.0, 0.0))),
        Curve::Line(Line(Point3::new(4.0, 4.0, 0.0), Point3::new(0.0, 4.0, 0.0))),
        Curve::Line(Line(Point3::new(0.0, 4.0, 0.0), Point3::new(0.0, 0.0, 0.0))),
    ];
    let arrangement = arrange(&profile, None)
        .expect("the block profile arranges")
        .value;
    (profile, arrangement)
}

/// A pure-disk profile: one full circle of radius `r` at `center` (operand B).
fn disk_profile(center: Point2, r: f64) -> (Vec<Curve>, Arrangement) {
    let circle = Curve::Circle(placed_circle(center, r));
    let profile = vec![circle];
    let arrangement = arrange(&profile, None)
        .expect("the disk profile arranges")
        .value;
    (profile, arrangement)
}

/// The shell of the `height`-extrude of a profile.
fn extrude_shell(
    profile: &[Curve],
    arrangement: &Arrangement,
    height: f64,
) -> Shell<Point3, Curve, Surface> {
    let solid = extrude_profile(profile, arrangement, height)
        .expect("the profile extrudes")
        .value;
    solid.boundaries().first().expect("one shell").clone()
}

// ---------------------------------------------------------------------------
// (1) SEAM-0/1: a spline pair lifts and traces on the production path.
// ---------------------------------------------------------------------------

#[test]
fn spline_pair_lifts_and_traces_through_the_production_seam() {
    let _guard = REGISTRY_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let _ = take_spline_spline_ssi_entry();
    set_spline_spline_ssi_entry(FixtureTracer).expect("the empty slot admits the fixture tracer");

    let a = spline_solid(spline_face_p());
    let b = spline_solid(spline_face_q());

    // L4: the traced component maps to one per-side `SplineTrace` (node counts
    // recorded).
    DISPATCHES.store(0, Ordering::SeqCst);
    let mut budget = Budget::new(1 << 12, 0, 0);
    let contacts = match sweep_spline_contacts(&a, &b, TOL, &mut budget) {
        SplineSweepOutcome::Traces(contacts) => contacts,
        other => panic!("the spline pair must trace, got {other:?}"),
    };
    assert_eq!(contacts.len(), 1, "one traced component");
    let contact = contacts.first().expect("one traced contact");
    assert_eq!(contact.trace_a.nodes.len(), 3, "face-a trace nodes");
    assert_eq!(contact.trace_b.nodes.len(), 3, "face-b trace nodes");
    assert!(!contact.trace_a.closed, "the fixture component is open");
    assert_eq!(DISPATCHES.load(Ordering::SeqCst), 1, "L3: one dispatch");

    // L1/L2/L3: the same pair reaches the tracer through `assemble::boolean`
    // (the old lift refusal is gone), not the canonical `contact()` funnel.
    // Splitting/classifying spline faces is BO-050/BO-060, so the seam answers
    // its typed deferred envelope after tracing.
    DISPATCHES.store(0, Ordering::SeqCst);
    let mut budget = Budget::new(1 << 12, 0, 0);
    let assembled = boolean(&a, BoolOp::Union, &b, &mut budget);
    assert!(
        matches!(
            assembled,
            Err(Refusal::UnsupportedEnvelope(
                EnvelopeCase::ContactReductionDeferred
            ))
        ),
        "a traced spline pair defers the assembly, got {assembled:?}"
    );
    assert_eq!(
        DISPATCHES.load(Ordering::SeqCst),
        1,
        "boolean dispatches the tracer once"
    );

    let _ = take_spline_spline_ssi_entry();
}

// ---------------------------------------------------------------------------
// (2) L5: a mixed spline × analytic pair refuses typed with a named site.
// ---------------------------------------------------------------------------

#[test]
fn mixed_spline_analytic_pair_refuses_typed() {
    let _guard = REGISTRY_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let _ = take_spline_spline_ssi_entry();
    set_spline_spline_ssi_entry(FixtureTracer).expect("the empty slot admits the fixture tracer");

    let a = spline_solid(spline_face_p());
    let b = Solid::new_unchecked(vec![Shell::from(vec![plane_face_x_half()])]);

    let mut budget = Budget::new(1 << 12, 0, 0);
    match sweep_spline_contacts(&a, &b, TOL, &mut budget) {
        SplineSweepOutcome::Mixed { site } => {
            assert!(
                site.contains("mixed_spline_analytic"),
                "the mixed refusal names its site: {site}"
            );
        }
        other => panic!("a mixed spline × analytic pair must refuse typed, got {other:?}"),
    }

    let _ = take_spline_spline_ssi_entry();
}

// ---------------------------------------------------------------------------
// (3) Regression pin: an analytic pair's outcome is unchanged.
// ---------------------------------------------------------------------------

#[test]
fn analytic_pair_outcome_is_unchanged() {
    // The spline sub-pipeline is strictly add-before-refuse: a canonical pair
    // reports `Canonical` (no spline face was diverted) and the boolean
    // assembles exactly as before.
    let (profile_a, arr_a) = block_profile();
    let shell_a = extrude_shell(&profile_a, &arr_a, 2.0);
    let (profile_b, arr_b) = disk_profile(Point2::new(2.0, 2.0), 1.0);
    let shell_b = extrude_shell(&profile_b, &arr_b, 2.0);
    let a = Solid::try_new(vec![shell_a]).expect("the block solid admits");
    let b = Solid::try_new(vec![shell_b]).expect("the disk solid admits");

    let mut budget = Budget::new(1 << 12, 0, 0);
    assert!(
        matches!(
            sweep_spline_contacts(&a, &b, TOL, &mut budget),
            SplineSweepOutcome::Canonical
        ),
        "neither flagship operand carries a spline face"
    );

    let mut budget = Budget::new(0, 0, 0);
    let result = boolean(&a, BoolOp::Difference, &b, &mut budget)
        .expect("the Difference flagship assembles");
    let faces = result
        .value
        .boundaries()
        .first()
        .expect("one shell")
        .face_iter()
        .count();
    // Decision 4's measured set: 7 faces (2 annuli, 4 sides, 1 hole wall).
    assert_eq!(faces, 7, "the analytic flagship is bit-unchanged");
}

// ---------------------------------------------------------------------------
// (4) The engine-absent baseline is the typed `Unresolved`.
// ---------------------------------------------------------------------------

#[test]
fn empty_registry_is_the_typed_unresolved_baseline() {
    let _guard = REGISTRY_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let _ = take_spline_spline_ssi_entry();

    let a = spline_solid(spline_face_p());
    let b = spline_solid(spline_face_q());

    let mut budget = Budget::new(1 << 12, 0, 0);
    match sweep_spline_contacts(&a, &b, TOL, &mut budget) {
        SplineSweepOutcome::Unresolved { witness, location } => {
            assert!(
                !witness.is_empty(),
                "the tracer names its witness: {witness}"
            );
            assert!(
                location.contains("dispatch_spline_spline_ssi"),
                "the tracer names its site: {location}"
            );
        }
        other => panic!("the engine-absent baseline is typed Unresolved, got {other:?}"),
    }
}
