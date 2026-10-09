//! BC-050 — the trim stage: traced spline intersection curves become trimmed
//! B-spline faces (REP-CRV-001 + REP-SRF-001).
//!
//! The fixture kit builds REAL bicubic `BSplineSurface` witnesses (not the
//! BC-SHIM-1 policy fixtures, which carry no spline geometry) and drives the
//! `split.rs` spline arm through the three admitted loci:
//!
//! - a transversal cut across one patch (two fragments straddling the cut);
//! - a closed-section seam pair (the seam edge is reported TWICE, FS §8);
//! - a closed interior trace (a two-fragment split with known topology).
//!
//! Every emitted edge is certified through two independent observables: the
//! BG-CE-002 same-parameter certificate (invariant 4, the certificate
//! `check_edge` wraps) over the whole span, and the REP-CRV-001 tube bound
//! containing the exact composed curve.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing
)]
// Test-only allow: H-1 bans unwrap/expect/panic on paths reachable from
// untrusted geometry. This file is integration-test assertions on hand-built
// witnesses — not such a path.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use truck_base::cgmath64::{InnerSpace, Point2, Vector4};
use truck_base::evidence::{Budget, Prop, Truth};
use truck_geometry::nurbs::{BSplineSurface, KnotVec};
use truck_geometry::spline_carrier::{Periodicity, SplineFaceCarrier};
use truck_geotrait::ParametricCurve;
use truck_shapeops::boolean::split::{
    trim_spline_face, SplineTrace, SplineTrimEdge, SplineTrimmedFace,
};

/// The carrier tolerance of the hand-built patches (H-3: dimensionless).
const SURF_TOL: f64 = 1.0e-9; // H-3: dimensionless carrier tolerance
/// The REP-CRV-001 representation tolerance (H-3: dimensionless).
const TAU_REP: f64 = 5.0e-2; // H-3: dimensionless representation tolerance
/// The self-separation parameter gap (H-3: dimensionless).
const ARC_GAP: f64 = 5.0e-2; // H-3: dimensionless self-separation gap

/// A homogeneous control point at weight one.
fn v4(x: f64, y: f64, z: f64) -> Vector4 {
    Vector4::new(x, y, z, 1.0)
}

/// The interior height field of the bicubic fixture (zero on the whole u/v
/// boundary, so the boundary edges are straight and only the interior traces
/// are genuinely curved).
fn bump(u: f64, v: f64) -> f64 {
    0.5 * (std::f64::consts::PI * u).sin() * (std::f64::consts::PI * v).sin()
}

/// A finite, non-rational bicubic Bézier patch on `[0, 1] x [0, 1]`.
fn bicubic_patch() -> SplineFaceCarrier {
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

/// A bicubic patch whose two u-boundaries coincide (row 3 := row 0), the
/// closed-section seam witness: `S(0, v) == S(1, v)` exactly.
fn closed_u_patch() -> SplineFaceCarrier {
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
    net[3] = net[0].clone();
    SplineFaceCarrier::try_new(
        BSplineSurface::new((kv.clone(), kv), net),
        Periodicity::ClosedU,
        SURF_TOL,
    )
    .expect("the hand-built seam net is finite with a positive tolerance")
}

/// L5: an emitted edge certifies same-parameter over its whole span by
/// BG-CE-002 (invariant 4), never by assertion.
fn assert_same_parameter(edge: &SplineTrimEdge, tau: f64) {
    let mut budget = Budget::new(1 << 12, 0, 0);
    let out = match edge.certify_same_parameter(tau, &mut budget) {
        Ok(certified) => certified,
        Err(e) => unreachable!("the emitted edge must certify same-parameter: {e:?}"),
    };
    assert_eq!(out.cert.props.get(Prop::SameParameter), Truth::True);
}

/// Every loop of a face is closed with a non-empty coedge cycle.
fn assert_loops_well_formed(face: &SplineTrimmedFace) {
    assert!(!face.loops.is_empty(), "a trimmed face has a boundary");
    for lp in &face.loops {
        assert!(lp.closed, "every emitted trim loop is closed");
        assert!(!lp.edges.is_empty(), "no empty trim loop");
        for e in &lp.edges {
            assert_same_parameter(e, TAU_REP);
        }
    }
}

/// The trace edge (the two-node parameter span from the cut fixture).
fn trace_edge(faces: &[SplineTrimmedFace]) -> &SplineTrimEdge {
    for f in faces {
        for lp in &f.loops {
            for e in &lp.edges {
                if e.uv.len() == 2
                    && e.uv[0] == Point2::new(0.5, 0.0)
                    && e.uv[1] == Point2::new(0.5, 1.0)
                {
                    return e;
                }
            }
        }
    }
    unreachable!("the transversal fixture emits the traced cut edge");
}

#[test]
fn transversal_cut_splits_patch_into_two_fragments() {
    let carrier = bicubic_patch();
    let trace = SplineTrace::new(vec![Point2::new(0.5, 0.0), Point2::new(0.5, 1.0)], false);
    let mut budget = Budget::new(1 << 12, 0, 0);
    let faces = match trim_spline_face(&carrier, &[trace], TAU_REP, ARC_GAP, &mut budget) {
        Ok(f) => f,
        Err(e) => unreachable!("the transversal fixture must trim: {e:?}"),
    };
    assert_eq!(faces.len(), 2, "one cut divides one patch into two");
    let a = faces[0].representative;
    let b = faces[1].representative;
    // H-3: the two representatives straddle the cut at u = 1/2
    assert!(
        (a.x - 0.5) * (b.x - 0.5) < 0.0,
        "fragments straddle the cut: {a:?} {b:?}"
    );
    for face in &faces {
        assert_loops_well_formed(face);
        assert!(face.same_parameter.is_some());
        assert!(face.one_sheet_discharged);
        assert!(face.arrangement_labels_preserved);
    }
}

#[test]
fn emitted_edge_tube_bound_contains_the_exact_curve() {
    let carrier = bicubic_patch();
    let trace = SplineTrace::new(vec![Point2::new(0.5, 0.0), Point2::new(0.5, 1.0)], false);
    let mut budget = Budget::new(1 << 12, 0, 0);
    let faces = match trim_spline_face(&carrier, &[trace], TAU_REP, ARC_GAP, &mut budget) {
        Ok(f) => f,
        Err(e) => unreachable!("the transversal fixture must trim: {e:?}"),
    };
    let edge = trace_edge(&faces);
    // The emitted edge and the exact composed trace share the [0, 1]
    // parameterization; the certified tube bound must contain the exact curve.
    let mut worst = 0.0_f64;
    for i in 0..=64 {
        let t = i as f64 / 64.0;
        worst = worst.max((edge.exact.subs(t) - edge.world.subs(t)).magnitude());
    }
    // H-3: the certified tube bound must contain the exact curve at every sample
    assert!(
        worst <= edge.tube_bound + 1.0e-9,
        "tube bound {} must contain the exact curve (worst sample {worst})",
        edge.tube_bound
    );
    assert_same_parameter(edge, TAU_REP);
}

#[test]
fn closed_section_seam_reports_each_seam_edge_twice() {
    let carrier = closed_u_patch();
    let mut budget = Budget::new(1 << 12, 0, 0);
    let faces = match trim_spline_face(&carrier, &[], TAU_REP, ARC_GAP, &mut budget) {
        Ok(f) => f,
        Err(e) => unreachable!("the closed fixture must emit its fragment: {e:?}"),
    };
    assert_eq!(faces.len(), 1);
    let face = &faces[0];
    assert_loops_well_formed(face);
    assert!(
        !face.seam_pairs.is_empty(),
        "the closed fixture must report a seam pair"
    );
    let flat: Vec<&SplineTrimEdge> = face.loops.iter().flat_map(|l| l.edges.iter()).collect();
    let total = flat.len();
    for (first, second) in &face.seam_pairs {
        assert_ne!(first, second, "a seam edge is traversed by two coedges");
        assert!(
            *first < total && *second < total,
            "seam indices are in range"
        );
        let pa = flat[*first].world.subs(0.5);
        let pb = flat[*second].world.subs(0.5);
        // H-3: the doubled coedges are the same physical seam
        assert!(
            (pa - pb).magnitude() <= 1.0e-6,
            "seam coedges coincide: {pa:?} {pb:?}"
        );
    }
}

#[test]
fn interior_closed_trace_splits_into_known_two_fragment_topology() {
    let carrier = bicubic_patch();
    let polygon = vec![
        Point2::new(0.3, 0.3),
        Point2::new(0.7, 0.3),
        Point2::new(0.7, 0.7),
        Point2::new(0.3, 0.7),
    ];
    let trace = SplineTrace::new(polygon, true);
    let mut budget = Budget::new(1 << 12, 0, 0);
    let faces = match trim_spline_face(&carrier, &[trace], TAU_REP, ARC_GAP, &mut budget) {
        Ok(f) => f,
        Err(e) => unreachable!("the interior fixture must split: {e:?}"),
    };
    assert_eq!(
        faces.len(),
        2,
        "a closed interior loop splits one patch into two"
    );
    let interior: Vec<&SplineTrimmedFace> = faces.iter().filter(|f| f.loops.len() == 1).collect();
    let exterior: Vec<&SplineTrimmedFace> = faces.iter().filter(|f| f.loops.len() == 2).collect();
    assert_eq!(interior.len(), 1, "one disk fragment");
    assert_eq!(
        exterior.len(),
        1,
        "one annular fragment (outer loop + hole)"
    );
    // H-3: the disk fragment's representative is the polygon centroid
    let ri = interior[0].representative;
    assert!((ri.x - 0.5).abs() <= 1.0e-9 && (ri.y - 0.5).abs() <= 1.0e-9);
    for face in &faces {
        assert_loops_well_formed(face);
    }
    assert!(faces
        .iter()
        .all(|f| f.arrangement_labels_preserved && f.one_sheet_discharged));
}
