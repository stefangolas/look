//! BO-050 required suite — SEAM-2: trimmed spline faces become
//! classifier-ready fragments.
//!
//! Coverage (PACKET.md Task 3 / Done-when 3):
//!
//! - the traced spline pair splits each touched face into >= 2 fragments on the
//!   production dispatch `split_fragments_spline`;
//! - every emitted fragment wire is closed and simple (`Wire::is_closed` /
//!   `Wire::is_simple`);
//! - the fabricated `FragmentMesh::adjacency` follows the BO-020 pin (`Flip`
//!   across a trace arc);
//! - an analytic pair's `FragmentMesh` is unchanged vs the pre-packet
//!   `split_fragments` (the spline seam is strictly add-before-change) and its
//!   non-trace adjacencies stay `Same`.
//!
//! The worker tier is synthetic (`SplineTrace` input; the real pair's traces
//! run at the integration sweep). Every float comparison carries `// H-3` on
//! the same line.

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

use truck_base::cgmath64::{Matrix4, Point2, Point3, Vector4};
use truck_base::evidence::Budget;
use truck_geometry::arrange::{arrange, Arrangement};
use truck_geometry::nurbs::{BSplineSurface, KnotVec};
use truck_geometry::prelude::*;
use truck_geometry::specifieds::{Line, UnitCircle};
use truck_geometry::spline_carrier::{Periodicity, SplineFaceCarrier};
use truck_geotrait::ParametricSurface;
use truck_modeling::extrude::extrude_profile;
use truck_shapeops::boolean::split::{
    split_fragments, split_fragments_spline, AdjacencyParity, FragmentMesh, FragmentOrigin,
    SolidRef, SplineFaceTrace, SplineTrace,
};
use truck_topology::{Edge, Face, Shell, Vertex, Wire};

/// The insertion tolerance class (H-3: dimensionless relative to the
/// unit-scale witnesses).
const TOL: f64 = 1.0e-2; // H-3: fixture tolerance class
/// The REP-CRV-001 representation tolerance (bc050_trim convention, H-3).
const TAU_REP: f64 = 5.0e-2; // H-3: dimensionless representation tolerance
/// The self-separation parameter gap (bc050_trim convention, H-3).
const ARC_GAP: f64 = 5.0e-2; // H-3: dimensionless self-separation gap
/// The carrier tolerance of the hand-built patches (H-3: dimensionless).
const SURF_TOL: f64 = 1.0e-9; // H-3: dimensionless carrier tolerance

// ---------------------------------------------------------------------------
// The traced spline pair fixture: two real bicubic patches with an open trace.
// ---------------------------------------------------------------------------

/// A homogeneous control point at weight one.
fn v4(x: f64, y: f64, z: f64) -> Vector4 {
    Vector4::new(x, y, z, 1.0)
}

/// The interior height field of the bicubic fixture (zero on the whole u/v
/// boundary, so the boundary edges are straight and only the interior trace is
/// genuinely curved).
fn bump(u: f64, v: f64) -> f64 {
    0.5 * (std::f64::consts::PI * u).sin() * (std::f64::consts::PI * v).sin()
}

/// A finite, non-rational bicubic Bézier patch on `[0, 1] x [0, 1]`.
fn bicubic_carrier() -> SplineFaceCarrier {
    let kv = KnotVec::bezier_knot(3);
    let mut net = Vec::new();
    for i in 0..4 {
        let mut row = Vec::new();
        for j in 0..4 {
            let u = i as f64 / 3.0;
            let v = j as f64 / 3.0;
            row.push(v4(u, v, bump(u, v)));
        }
        net.push(row);
    }
    SplineFaceCarrier::try_new(
        BSplineSurface::new((kv.clone(), kv), net),
        Periodicity::Open,
        SURF_TOL,
    )
    .expect("the hand-built net is finite with a positive tolerance")
}

/// The rectangular boundary face of a carrier over `[0, 1]^2` (four
/// shared-vertex line edges; the affine boundary of the fixture is exactly a
/// line).
fn carrier_face(carrier: &SplineFaceCarrier) -> Face<Point3, Curve, Surface> {
    let surface = carrier.to_point_surface();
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

/// A one-face spline shell (the single-shell guard's input shape).
fn spline_shell(carrier: &SplineFaceCarrier) -> Shell<Point3, Curve, Surface> {
    Shell::from(vec![carrier_face(carrier)])
}

/// The open trace across the patch: the parameter segment `u = 1/2`, bottom to
/// top (BC-050's admitted open envelope).
fn cut_trace() -> SplineTrace {
    SplineTrace::new(vec![Point2::new(0.5, 0.0), Point2::new(0.5, 1.0)], false)
}

/// Runs the production dispatch on the traced spline pair and returns the mesh.
fn spline_pair_mesh() -> FragmentMesh {
    let carrier_a = bicubic_carrier();
    let carrier_b = bicubic_carrier();
    let shell_a = spline_shell(&carrier_a);
    let shell_b = spline_shell(&carrier_b);
    let inputs = vec![
        SplineFaceTrace {
            solid: SolidRef::A,
            face: 0,
            carrier: carrier_a,
            traces: vec![cut_trace()],
        },
        SplineFaceTrace {
            solid: SolidRef::B,
            face: 0,
            carrier: carrier_b,
            traces: vec![cut_trace()],
        },
    ];
    let mut budget = Budget::new(1 << 12, 0, 0);
    split_fragments_spline(
        &shell_a,
        &shell_b,
        &inputs,
        &[],
        TOL,
        TAU_REP,
        ARC_GAP,
        &mut budget,
    )
    .expect("the traced spline pair must split")
    .value
}

/// The fragment indices whose origin is `(solid, parent)`.
fn fragments_of_origin(mesh: &FragmentMesh, solid: SolidRef, parent: usize) -> Vec<usize> {
    mesh.fragments
        .iter()
        .enumerate()
        .filter(|(_, fragment)| match (fragment.origin, solid) {
            (FragmentOrigin::A { parent: p }, SolidRef::A)
            | (FragmentOrigin::B { parent: p }, SolidRef::B) => p == parent,
            _ => false,
        })
        .map(|(i, _)| i)
        .collect()
}

// ---------------------------------------------------------------------------
// The analytic pair fixture (the regression pin).
// ---------------------------------------------------------------------------

/// A placed full-period unit circle at `center` with radius `r`.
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

/// The 4x4 block profile: four `Curve::Line`s, CCW.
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

/// A pure-disk profile: one full circle of radius `r` at `center`.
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

/// The structural signature of a mesh (fragment count, per-fragment wire
/// counts, adjacency pairs with their parity bit): the analytic bit-compat
/// observable, id-free.
fn mesh_signature(mesh: &FragmentMesh) -> (usize, Vec<usize>, Vec<(usize, usize, u8)>) {
    let fragments = mesh.fragments.len();
    let wires: Vec<usize> = mesh
        .fragments
        .iter()
        .map(|fragment| fragment.face.absolute_boundaries().len())
        .collect();
    let adjacency: Vec<(usize, usize, u8)> = mesh
        .adjacency
        .iter()
        .map(|entry| {
            let bit = match entry.parity {
                AdjacencyParity::Flip => 1,
                AdjacencyParity::Same => 0,
            };
            (entry.lhs, entry.rhs, bit)
        })
        .collect();
    (fragments, wires, adjacency)
}

// ---------------------------------------------------------------------------
// (1) The traced pair splits each touched face into >= 2 fragments.
// ---------------------------------------------------------------------------

#[test]
fn traced_spline_pair_splits_each_touched_face_into_at_least_two_fragments() {
    let mesh = spline_pair_mesh();
    assert_eq!(mesh.fragments.len(), 4, "two fragments per face, two faces");
    let a_frags = fragments_of_origin(&mesh, SolidRef::A, 0);
    let b_frags = fragments_of_origin(&mesh, SolidRef::B, 0);
    assert!(
        a_frags.len() >= 2,
        "solid A's touched face splits into >= 2 fragments: {a_frags:?}"
    );
    assert!(
        b_frags.len() >= 2,
        "solid B's touched face splits into >= 2 fragments: {b_frags:?}"
    );
    // The fragments of one face are distinct.
    assert_ne!(a_frags.first(), a_frags.last());
}

// ---------------------------------------------------------------------------
// (2) Every fragment wire is closed and simple.
// ---------------------------------------------------------------------------

#[test]
fn fragment_wires_are_closed_and_simple() {
    let mesh = spline_pair_mesh();
    let mut wires_seen = 0usize;
    for fragment in &mesh.fragments {
        for wire in fragment.face.absolute_boundaries() {
            assert!(wire.is_closed(), "every fragment wire is closed");
            assert!(wire.is_simple(), "every fragment wire is simple");
            assert!(!wire.is_empty(), "no empty fragment wire");
            wires_seen += 1;
        }
    }
    assert!(wires_seen >= 4, "one boundary wire per fragment");
}

// ---------------------------------------------------------------------------
// (3) The fabricated adjacency parity follows the BO-020 pin.
// ---------------------------------------------------------------------------

#[test]
fn fabricated_adjacency_parity_follows_the_pin() {
    let mesh = spline_pair_mesh();
    // One trace arc per touched face -> one Flip adjacency per solid.
    assert_eq!(mesh.adjacency.len(), 2, "one shared trace edge per face");
    for entry in &mesh.adjacency {
        assert_eq!(
            entry.parity,
            AdjacencyParity::Flip,
            "a shared trace arc carries Flip"
        );
        // The adjacency is same-solid (cross-solid trace edges are sewing).
        let lhs_solid = match mesh.fragments[entry.lhs].origin {
            FragmentOrigin::A { .. } => SolidRef::A,
            FragmentOrigin::B { .. } => SolidRef::B,
        };
        let rhs_solid = match mesh.fragments[entry.rhs].origin {
            FragmentOrigin::A { .. } => SolidRef::A,
            FragmentOrigin::B { .. } => SolidRef::B,
        };
        assert_eq!(lhs_solid, rhs_solid, "adjacency is same-solid only");
    }
}

// ---------------------------------------------------------------------------
// (4) The analytic pair's FragmentMesh is unchanged (bit-compat pin) and its
// non-trace adjacencies stay Same.
// ---------------------------------------------------------------------------

#[test]
fn analytic_pair_fragment_mesh_is_unchanged() {
    let (profile_a, arr_a) = block_profile();
    let shell_a = extrude_shell(&profile_a, &arr_a, 2.0);
    let (profile_b, arr_b) = disk_profile(Point2::new(2.0, 2.0), 1.0);
    let shell_b = extrude_shell(&profile_b, &arr_b, 2.0);

    let pre = split_fragments(&shell_a, &shell_b, &[], TOL)
        .expect("the analytic pair splits")
        .value;
    let mut budget = Budget::new(0, 0, 0);
    let post = split_fragments_spline(
        &shell_a,
        &shell_b,
        &[],
        &[],
        TOL,
        TAU_REP,
        ARC_GAP,
        &mut budget,
    )
    .expect("the analytic pair rides the spline entry unchanged")
    .value;

    assert_eq!(
        mesh_signature(&pre),
        mesh_signature(&post),
        "the spline entry leaves the analytic mesh unchanged"
    );
    assert_eq!(
        pre.fragments.len(),
        9,
        "block(6) + disk(3) single fragments"
    );
    assert!(!pre.adjacency.is_empty(), "adjacent faces share edges");
    assert!(
        pre.adjacency
            .iter()
            .all(|entry| entry.parity == AdjacencyParity::Same),
        "an analytic pair has no trace arcs: every adjacency is Same"
    );
}

// ---------------------------------------------------------------------------
// (5) The mesh carries no spline input when the entry is the plain splitter.
// ---------------------------------------------------------------------------

#[test]
fn plain_splitter_carries_no_fabricated_trace_edges() {
    // A no-trace spline face rides the analytic core as a single fragment: the
    // dispatch must not fabricate a Flip adjacency without a trace.
    let carrier = bicubic_carrier();
    let shell_a = spline_shell(&carrier);
    let shell_b = spline_shell(&carrier);
    let base = split_fragments(&shell_a, &shell_b, &[], TOL)
        .expect("the untraced pair splits")
        .value;
    assert!(
        base.adjacency
            .iter()
            .all(|entry| entry.parity == AdjacencyParity::Same),
        "no trace arc means no Flip"
    );
}
