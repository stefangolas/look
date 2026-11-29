//! A circular tube swept around a 90-degree bend, as the door records it: an
//! open loft of whole-circle stations whose normals follow the path tangent.
//!
//! Known answer: the realized tube is the 32-gon section times the
//! centreline length, the bend chorded at 11.25 degrees (8 chords). Before
//! the circle stations shared a transported angle-zero direction, each
//! circle's seam followed its own normal and the twisted ruling lost about
//! 1.4 % of the volume.

use serde_json::json;
use truck123d::TreeNode;

const R_TUBE: f64 = 5.0;
const R_BEND: f64 = 20.0;
const LEG: f64 = 80.0;

fn bend_tree() -> TreeNode {
    let circle = |c: [f64; 3], n: [f64; 3]| json!([{ "kind": "circle", "center": c, "radius": R_TUBE, "normal": n }]);
    let mut sections = vec![circle([0.0, 0.0, 0.0], [1.0, 0.0, 0.0])];
    // The bend: centre (LEG, R_BEND), from angle -90 to 0 degrees.
    for k in 0..=8 {
        let t = (-90.0 + 11.25 * k as f64).to_radians();
        let c = [LEG + R_BEND * t.cos(), R_BEND + R_BEND * t.sin(), 0.0];
        let n = [-t.sin(), t.cos(), 0.0];
        sections.push(circle(c, n));
    }
    sections.push(circle([LEG + R_BEND, R_BEND + LEG, 0.0], [0.0, 1.0, 0.0]));
    serde_json::from_value(json!({ "part": {
        "solid": { "kind": "loft", "sections": sections, "closed": false },
        "x": 0.0, "y": 0.0, "z": 0.0, "rz": 0.0
    } }))
    .expect("the bend loft parses")
}

#[test]
fn the_bend_tube_is_not_pinched() {
    let set = truck123d::realize::realize_tree(&bend_tree()).expect("the bend tube realizes");
    let boundary = set.assembled().expect("one boundary");
    let vertices = boundary.vertices();
    let mut volume = 0.0;
    for face in boundary.faces() {
        for [i, j, k] in truck_shapeops::boolean::nassemble::triangulate_leaf_face(vertices, face) {
            let (a, b, c) = (vertices[i], vertices[j], vertices[k]);
            volume += (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0;
        }
    }
    let pi = std::f64::consts::PI;
    let area = 16.0 * R_TUBE * R_TUBE * (pi / 16.0).sin();
    let centreline = 2.0 * LEG + 8.0 * 2.0 * R_BEND * (pi / 32.0).sin();
    let faceted = area * centreline;
    let rel = (volume - faceted) / faceted;
    assert!(
        rel.abs() < 3.0e-3,
        "volume {volume} faceted {faceted} rel {rel}"
    );
}
