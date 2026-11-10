//! CAP-1: a loft's end cap is one flat face, not a fan of triangles.
//!
//! The loft's end ring is one authored closed loop. When the ring is planar,
//! simple and every authored rim curve's chord replacement is within
//! `tau_in`, R1 authors ONE planar face whose loop is the whole ring and whose
//! surface carrier is the ring's plane; its boundary cites the same authored
//! edge objects the adjacent band walks. A ring that fails a premise keeps
//! today's ear-clipped triangles and is counted by the R1 cap-route census.
//!
//! Each test below names one premise P1-P5 from the packet:
//!
//! * P1 `cap1_nonplanar_ring_keeps_triangles`: a ring whose rim control point
//!   leaves the ring plane by more than `tau_in` keeps triangles.
//! * P2 `cap1_self_intersecting_ring_keeps_triangles`: a ring whose projected
//!   control ring self-intersects keeps triangles.
//! * P3 `cap1_cap_edges_are_the_band_edges`: every cap loop edge is also a band
//!   loop edge (the same authored vertex pair).
//! * P4 `cap1_chord_over_tau_keeps_triangles`: a rim curve whose chord sag
//!   exceeds `tau_in` keeps triangles.
//! * P5 `cap1_cap_faces_outward`: the capped leaf's signed volume is positive
//!   and each cap faces away from the opposite station.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::{Value, json};
use truck123d::realize::leaf::cap_route_census;
use truck123d::test_internals::csg::{self, Csg};
use truck123d::test_internals::leaf::{LeafSolid, build_leaf};

fn regular_hexagon(z: f64, radius: f64) -> Vec<Value> {
    let mut points = Vec::new();
    for index in 0..6 {
        let angle = std::f64::consts::TAU * (index as f64) / 6.0;
        points.push([radius * angle.cos(), radius * angle.sin(), z]);
    }
    let mut edges = Vec::new();
    for index in 0..6 {
        edges.push(json!({
            "kind": "line",
            "a": points[index],
            "b": points[(index + 1) % 6],
        }));
    }
    edges
}

fn hexagon_from_points(points: &[[f64; 3]]) -> Vec<Value> {
    let mut edges = Vec::new();
    for index in 0..points.len() {
        edges.push(json!({
            "kind": "line",
            "a": points[index],
            "b": points[(index + 1) % points.len()],
        }));
    }
    edges
}

fn line(value: [f64; 3], next: [f64; 3]) -> Value {
    json!({"kind": "line", "a": value, "b": next})
}

fn loft_leaf(sections: Vec<Vec<Value>>) -> LeafSolid {
    let tree: truck123d::TreeNode = serde_json::from_value(json!({
        "part": {
            "solid": {
                "kind": "loft",
                "closed": false,
                "sections": sections,
            },
            "x": 0.0,
            "y": 0.0,
            "z": 0.0,
        }
    }))
    .expect("the synthetic loft tree parses");
    let normalized = csg::normalize_tree(&tree).expect("the synthetic loft normalizes");
    match normalized {
        Csg::Leaf { recipe, place, .. } => build_leaf(&recipe, &place).expect("the leaf builds"),
        _ => panic!("a single-part tree normalizes to one leaf"),
    }
}

fn cap_faces(leaf: &LeafSolid, ring_len: usize) -> Vec<&truck_shapeops::boolean::nary::LeafFace> {
    leaf.boundary()
        .faces()
        .iter()
        .filter(|face| face.loop_().len() == ring_len)
        .collect()
}

fn face_vertices(
    leaf: &LeafSolid,
    face: &truck_shapeops::boolean::nary::LeafFace,
) -> Vec<[f64; 3]> {
    face.loop_()
        .iter()
        .filter_map(|index| leaf.boundary().vertices().get(*index).copied())
        .collect()
}

fn signed_volume(leaf: &LeafSolid) -> f64 {
    let mut six = 0.0;
    for face in leaf.boundary().faces() {
        let points = face_vertices(leaf, face);
        if points.len() < 3 {
            continue;
        }
        let a = points[0];
        for k in 1..points.len() - 1 {
            let b = points[k];
            let c = points[k + 1];
            six += a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0]);
        }
    }
    six / 6.0
}

fn newell(points: &[[f64; 3]]) -> [f64; 3] {
    let mut normal = [0.0; 3];
    let count = points.len();
    for index in 0..count {
        let p = points[index];
        let q = points[(index + 1) % count];
        normal[0] += (p[1] - q[1]) * (p[2] + q[2]);
        normal[1] += (p[2] - q[2]) * (p[0] + q[0]);
        normal[2] += (p[0] - q[0]) * (p[1] + q[1]);
    }
    normal
}

fn dot(left: [f64; 3], right: [f64; 3]) -> f64 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

#[test]
fn cap1_planar_line_ring_cap_is_one_face() {
    let leaf = loft_leaf(vec![
        regular_hexagon(0.0, 10.0),
        regular_hexagon(20.0, 10.0),
    ]);
    let caps = cap_faces(&leaf, 6);
    assert_eq!(
        caps.len(),
        2,
        "both line-ring caps are one six-sided face each, not a fan"
    );
    // Six band faces plus two cap faces. The old cap added four triangles per
    // end, for fourteen faces.
    assert_eq!(leaf.boundary().faces().len(), 8);
}

#[test]
fn cap1_cap_edges_are_the_band_edges() {
    let leaf = loft_leaf(vec![
        regular_hexagon(0.0, 10.0),
        regular_hexagon(20.0, 10.0),
    ]);
    let cap = cap_faces(&leaf, 6)
        .into_iter()
        .next()
        .expect("the line ring has a one-face cap");
    let cap_loop = cap.loop_();
    let mut found = vec![false; cap_loop.len()];
    for band in leaf
        .boundary()
        .faces()
        .iter()
        .filter(|face| face.loop_().len() == 4)
    {
        let band_loop = band.loop_();
        for index in 0..band_loop.len() {
            let a = band_loop[index];
            let b = band_loop[(index + 1) % band_loop.len()];
            for slot in 0..cap_loop.len() {
                let c = cap_loop[slot];
                let d = cap_loop[(slot + 1) % cap_loop.len()];
                if (a == c && b == d) || (a == d && b == c) {
                    found[slot] = true;
                }
            }
        }
    }
    assert!(
        found.iter().all(|used| *used),
        "every cap boundary edge is an authored band edge"
    );
}

#[test]
fn cap1_nonplanar_ring_keeps_triangles() {
    // Lift one rim vertex by 1.0 model unit, far above `tau_in = 0.1`. Both
    // incident edges are updated, so the recorded ring still chains.
    let mut points = Vec::new();
    for index in 0..6 {
        let angle = std::f64::consts::TAU * (index as f64) / 6.0;
        let z = if index == 0 { 1.0 } else { 0.0 };
        points.push([10.0 * angle.cos(), 10.0 * angle.sin(), z]);
    }
    let first = hexagon_from_points(&points);
    let leaf = loft_leaf(vec![first, regular_hexagon(20.0, 10.0)]);
    // One end is non-planar (4 triangles) and the other is one face: six bands
    // + four + one.
    assert_eq!(leaf.boundary().faces().len(), 11);
    assert!(
        cap_faces(&leaf, 6).len() == 1,
        "the planar end keeps a one-face cap while the non-planar end fans"
    );
}

#[test]
fn cap1_self_intersecting_ring_keeps_triangles() {
    // The vertex ring is a simple hexagon; the first rim edge's spline control
    // polygon jumps outside it and properly crosses the p4 -> p5 edge, so the
    // projected control ring is not simple even though the vertices are.
    let ring = [
        [10.0, 0.0, 0.0],
        [5.0, 8.660_254_037_844_387, 0.0],
        [-5.0, 8.660_254_037_844_387, 0.0],
        [-10.0, 0.0, 0.0],
        [-5.0, -8.660_254_037_844_387, 0.0],
        [5.0, -8.660_254_037_844_387, 0.0],
    ];
    let section = |z: f64| -> Vec<Value> {
        let point = |index: usize| [ring[index][0], ring[index][1], z];
        let mut edges = Vec::new();
        edges.push(json!({
            "kind": "spline",
            "points": [point(0), point(1)],
            "net": {
                "degree": 2,
                "control_points": [point(0), [-2.0, -20.0, z], point(1)],
                "weights": [1.0, 1.0, 1.0],
                "knots": [0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            }
        }));
        for index in 1..ring.len() {
            edges.push(line(point(index), point((index + 1) % ring.len())));
        }
        edges
    };
    let leaf = loft_leaf(vec![section(0.0), section(20.0)]);
    assert!(
        cap_faces(&leaf, ring.len()).is_empty(),
        "a self-intersecting projected control ring keeps its triangulated caps"
    );
    assert!(
        cap_route_census()[2] >= 1,
        "the simplicity refusal is counted"
    );
}

#[test]
fn cap1_chord_over_tau_keeps_triangles() {
    // One rim edge is a genuine curved spline span whose middle control point
    // is 1.0 model unit from its chord, above `tau_in = 0.1`.
    let ring = [
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [12.0, 6.0, 0.0],
        [7.0, 12.0, 0.0],
        [0.0, 12.0, 0.0],
        [-4.0, 6.0, 0.0],
    ];
    let section = |z: f64| -> Vec<Value> {
        let point = |index: usize| [ring[index][0], ring[index][1], z];
        let mut edges = Vec::new();
        // The first edge bulges inward/outward by one unit: its chord p0 -> p1
        // is replaced only with a `Snapped` sag, which this one exceeds.
        edges.push(json!({
            "kind": "spline",
            "points": [point(0), point(1)],
            "net": {
                "degree": 2,
                "control_points": [point(0), [5.0, 5.0, z], point(1)],
                "weights": [1.0, 1.0, 1.0],
                "knots": [0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            }
        }));
        for index in 1..ring.len() {
            edges.push(line(point(index), point((index + 1) % ring.len())));
        }
        edges
    };
    let leaf = loft_leaf(vec![section(0.0), section(20.0)]);
    assert!(
        cap_faces(&leaf, ring.len()).is_empty(),
        "a rim segment over the chord-sag bound keeps its triangulated caps"
    );
    assert!(
        cap_route_census()[3] >= 1,
        "the chord-sag refusal is counted"
    );
}

#[test]
fn cap1_cap_faces_outward() {
    let leaf = loft_leaf(vec![
        regular_hexagon(0.0, 10.0),
        regular_hexagon(20.0, 10.0),
    ]);
    assert!(signed_volume(&leaf) > 0.0, "the capped leaf is outward");
    for cap in cap_faces(&leaf, 6) {
        let points = face_vertices(&leaf, cap);
        let normal = newell(&points);
        let centroid = [
            points.iter().map(|p| p[0]).sum::<f64>() / points.len() as f64,
            points.iter().map(|p| p[1]).sum::<f64>() / points.len() as f64,
            points.iter().map(|p| p[2]).sum::<f64>() / points.len() as f64,
        ];
        // The solid's centroid lies between the stations at z = 10, so each
        // cap normal must point away from it.
        let away = [
            centroid[0] - centroid[0],
            centroid[1] - centroid[1],
            centroid[2] - 10.0,
        ];
        assert!(
            dot(normal, away) > 0.0,
            "the cap normal points away from the body"
        );
    }
}
